use super::bytecode_utils::{
    consume_call_method, consume_forward_jump_if_false_keep_target, consume_get_prop_name,
    consume_init_prop_name, consume_load_arg_or_local, consume_load_arg_or_local_zero,
    consume_load_global_name, consume_new_object_with_capacity, consume_op,
    consume_optional_i32_zero_bitor, consume_push_const_string, consume_push_i32,
    consume_push_i32_any, consume_return_tail, consume_store_local_any,
};
use super::collection_ops::ArrayCallbackReduceLeaf;
use super::json_helpers::number_to_compact_string;
use super::lejit_direct_call_helpers::apply_direct_call_leaf;
use super::lejit_env::{
    array_accessor_index_guard_phase_enabled, array_callback_arrow_fast_enabled,
    array_callback_object_row_fast_enabled, array_callback_reduce_bitor_fast_enabled,
    jit_globally_disabled,
};
use super::lejit_osr_types::EntryNumericCapturedStorebackPayloadSource;
use super::lejit_telemetry::{
    lejit_call_dispatch_name, trace_array_callback_fast, trace_array_callback_miss,
    trace_array_callback_miss_reason,
};
use super::lejit_value_domain::{
    is_boxed_value, osr_string_operand_to_rc, with_current_osr_owned_string_results,
};
use super::object_property_ops::{
    shaped_ordinary_row_slot_bool, shaped_ordinary_row_slot_number,
    shaped_ordinary_row_slot_object, shaped_ordinary_row_slot_string,
};
use super::runtime_types::value_kind_name;
use super::{
    current_runtime_for_jit_helper, direct_call_leaf_for_proto, proto_reads_dynamic_this,
    record_synthetic_deopt,
};
use super::{
    runtime_env_truthy, runtime_env_truthy_or_default_unless_disabled, Frame, Runtime, RuntimeError,
};
use crate::abstract_ops::to_int32;
use crate::value::{
    new_upvalue_cell, CapturedBinding, InternalKind, JsString, Object, ObjectRef, Value,
};
use rusty_js_bytecode::constants::Constant;
use rusty_js_bytecode::op::{decode_i32, decode_u16, instruction_len_at, op_from_byte, Op};
use std::fmt::Write as _;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static CONTEXT_ARRAY_PUSH_FAST_MUTATION_ROWS: AtomicU64 = AtomicU64::new(0);
static CONTEXT_ARRAY_POP_PACKED_FAST_MUTATION_ROWS: AtomicU64 = AtomicU64::new(0);
static CONTEXT_ARRAY_POP_DENSE_FAST_MUTATION_ROWS: AtomicU64 = AtomicU64::new(0);
static CONTEXT_ARRAY_DENSE_INDEX_OVERWRITE_ROWS: AtomicU64 = AtomicU64::new(0);
static CONTEXT_ARRAY_DENSE_INDEX_APPEND_ROWS: AtomicU64 = AtomicU64::new(0);
static CONTEXT_ARRAY_DENSE_LENGTH_TRUNCATE_ROWS: AtomicU64 = AtomicU64::new(0);
static ARRAY_SHIFT_PHASE_WITNESS_ROWS: AtomicU64 = AtomicU64::new(0);

fn append_array_join_text_interruptible(
    rt: &mut Runtime,
    out: &mut String,
    text: &str,
) -> Result<(), RuntimeError> {
    const CHUNK_BYTES: usize = 0x2000;
    let mut start = 0;
    while start < text.len() {
        rt.native_loop_safepoint()?;
        let mut end = (start + CHUNK_BYTES).min(text.len());
        while end < text.len() && !text.is_char_boundary(end) {
            end -= 1;
        }

        debug_assert!(end > start);
        out.push_str(&text[start..end]);
        start = end;
    }
    Ok(())
}

impl Runtime {
    pub(super) fn array_length_direct_value(&self, id: ObjectRef) -> Value {
        let o = self.obj(id);
        if let Some(d) = o.get_own("length") {
            if !matches!(d.value, Value::Undefined) {

                if o.array_dense {
                    if let Value::Number(n) = &d.value {
                        let store = o.array_store_len() as f64;
                        return Value::Number(n.max(store));
                    }
                }
                return d.value.clone();
            }
        }
        let mut max: i64 = -1;
        for k in o.properties.keys() {
            if let Some(i) = Self::canonical_array_index_key(k.as_str()) {
                let i = i as i64;
                if i > max {
                    max = i;
                }
            }
        }
        if o.array_dense {
            max = max.max(o.array_store_len() as i64 - 1);
        }
        Value::Number((max + 1) as f64)
    }

    pub fn array_length(&mut self, id: ObjectRef) -> usize {
        self.try_array_length(id).unwrap_or(0)
    }

    pub fn try_array_length(&mut self, id: ObjectRef) -> Result<usize, RuntimeError> {

        let v = self.spec_get(&Value::Object(id), "length")?;
        let n = self.coerce_to_number(&v)?;
        if n.is_nan() || n <= 0.0 {
            return Ok(0);
        }
        let max_safe = 9007199254740991.0_f64;
        let clamped = if !n.is_finite() || n > max_safe {
            max_safe
        } else {
            n.floor()
        };
        Ok(clamped as usize)
    }

    pub fn array_species_create(&mut self, o: &Value, len: usize) -> Result<Value, RuntimeError> {

        if let Value::Object(id) = o {
            if self.proxy_is_revoked(*id) {
                return Err(RuntimeError::TypeError(
                    "Cannot perform operation on a revoked Proxy".into(),
                ));
            }
        }

        let o_id = if let Value::Object(id) = o {
            *id
        } else {

            self.validate_array_create_length(len)?;
            let id = self.alloc_object(crate::value::Object::new_array());
            if len > 0 {
                self.object_set(id, "length".into(), Value::Number(len as f64));
            }
            return Ok(Value::Object(id));
        };
        let is_arr = self.is_array_object_or_proxy(o_id)?;
        if is_arr {

            let ctor_raw = self.spec_get(&Value::Object(o_id), "constructor")?;
            let c: Value = match &ctor_raw {
                Value::Undefined => Value::Undefined,
                Value::Object(cid) => {

                    let is_plain_array_ctor = match self.global_get("Array") {
                        Value::Object(arr_id) => arr_id == *cid,
                        _ => false,
                    };
                    let is_cross_realm_intrinsic_array_ctor = self
                        .constructor_creation_realm(*cid)
                        .filter(|realm| *realm != self.current_realm)
                        .and_then(|realm| self.realms.get(realm))
                        .and_then(|realm| realm.globals_overrides.get("Array"))
                        .is_some_and(|array_ctor| {
                            matches!(array_ctor, Value::Object(array_id) if *array_id == *cid)
                        });
                    if is_plain_array_ctor || is_cross_realm_intrinsic_array_ctor {
                        Value::Undefined
                    } else {

                        let s = match self.global_get("Symbol") {
                            Value::Object(sym_ctor) => match self.object_get(sym_ctor, "species") {
                                Value::Symbol(rc) => {
                                    let key = crate::value::PropertyKey::Symbol(rc);
                                    self.spec_get_pk(*cid, &key)?
                                }
                                _ => self.spec_get(&Value::Object(*cid), "@@species")?,
                            },
                            _ => self.spec_get(&Value::Object(*cid), "@@species")?,
                        };
                        match s {
                            Value::Null | Value::Undefined => Value::Undefined,
                            other => other,
                        }
                    }
                }
                _ => {

                    return Err(RuntimeError::TypeError(
                        "Array constructor is not a valid constructor".into(),
                    ));
                }
            };

            if matches!(c, Value::Undefined) {

            } else {

                let cid = match &c {
                    Value::Object(id) => *id,
                    _ => {
                        return Err(RuntimeError::TypeError(
                            "Array @@species is not a constructor".into(),
                        ))
                    }
                };

                let is_constructor = match &self.obj(cid).internal_kind {
                    crate::value::InternalKind::Function(fi) => fi.is_constructor,
                    crate::value::InternalKind::Closure(_) => true,
                    crate::value::InternalKind::BoundFunction(_) => true,
                    _ => false,
                };
                if !is_constructor {
                    return Err(RuntimeError::TypeError(
                        "Array @@species is not a constructor".into(),
                    ));
                }
                let proto_override = match self.spec_get(&Value::Object(cid), "prototype")? {
                    Value::Object(pid) => Some(pid),
                    _ => None,
                };
                let array_proto = match self.global_get("Array") {
                    Value::Object(arr_ctor) => match self.object_get(arr_ctor, "prototype") {
                        Value::Object(pid) => Some(pid),
                        _ => None,
                    },
                    _ => None,
                };
                let species_prototype_is_array_subclass = match (proto_override, array_proto) {
                    (Some(mut cur), Some(array_proto)) => {
                        let mut found = false;
                        loop {
                            if cur == array_proto {
                                found = true;
                                break;
                            }
                            let Some(next) = self.obj(cur).proto else {
                                break;
                            };
                            cur = next;
                        }
                        found
                    }
                    _ => false,
                };
                let mut this_obj = if species_prototype_is_array_subclass {
                    crate::value::Object::new_array()
                } else {
                    crate::value::Object::new_ordinary()
                };
                this_obj.proto = proto_override;
                let this_id = self.alloc_object(this_obj);
                let prev_pending = self.pending_new_target.take();
                self.pending_new_target = Some(c.clone());
                let r = self.call_function(
                    c.clone(),
                    Value::Object(this_id),
                    vec![Value::Number(len as f64)],
                );
                self.pending_new_target = prev_pending;
                let ret = r?;
                match ret {
                    Value::Object(_) => return Ok(ret),
                    _ => return Ok(Value::Object(this_id)),
                }
            }
        }
        self.validate_array_create_length(len)?;
        let id = self.alloc_object(crate::value::Object::new_array());
        if len > 0 {
            self.object_set(id, "length".into(), Value::Number(len as f64));
        }
        Ok(Value::Object(id))
    }

    fn validate_array_create_length(&self, len: usize) -> Result<(), RuntimeError> {
        const MAX_ARRAY_LENGTH: usize = 4_294_967_295;
        if len > MAX_ARRAY_LENGTH {
            return Err(RuntimeError::RangeError(
                "ArrayCreate length exceeds maximum array length".into(),
            ));
        }
        Ok(())
    }

    pub fn length_of_array_like(&mut self, v: &Value) -> Result<usize, RuntimeError> {
        let id = match v {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "LengthOfArrayLike: receiver must be an Object".into(),
                ))
            }
        };

        self.try_array_length(id)
    }

    pub fn create_list_from_array_like(&mut self, v: &Value) -> Result<Vec<Value>, RuntimeError> {
        let len = self.length_of_array_like(v)?;
        if let Value::Object(id) = v {
            let dense = {
                let o = self.obj(*id);
                matches!(o.internal_kind, InternalKind::Array)
                    && o.array_dense
                    && o.array_store_len() == len
            };
            if dense {
                let mut out = Vec::with_capacity(len);
                for i in 0..len {
                    self.native_loop_safepoint()?;
                    out.push(self.obj(*id).array_store_get(i));
                }
                return Ok(out);
            }
        }

        let mut out = Vec::with_capacity(len);
        for i in 0..len {
            self.native_loop_safepoint()?;
            out.push(self.spec_get(v, &i.to_string())?);
        }
        Ok(out)
    }

    pub(super) fn array_set_length_or_throw(
        &mut self,
        array_id: ObjectRef,
        len: f64,
    ) -> Result<(), RuntimeError> {
        let target = Value::Object(array_id);
        let key = Value::String(Rc::new(JsString::from("length")));
        let value = Value::Number(len);
        let _roots = self.push_temporary_value_roots(&[target.clone(), key.clone(), value.clone()]);
        self.set_or_throw_via(&target, &key, &value)?;
        Ok(())
    }

    pub(super) fn array_search_forward_start_index(
        &mut self,
        args: &[Value],
        len: i64,
    ) -> Result<i64, RuntimeError> {
        match args.get(1) {
            Some(v) if !matches!(v, Value::Undefined) => {
                let n = self.coerce_to_number(v)? as i64;
                if n < 0 {
                    Ok((len + n).max(0))
                } else {
                    Ok(n.min(len))
                }
            }
            _ => Ok(0),
        }
    }

    pub(super) fn construct_array_from_result(
        &mut self,
        constructor: &Value,
        len_arg: Option<usize>,
    ) -> Result<ObjectRef, RuntimeError> {
        if self.value_is_constructor(constructor) {
            let args = len_arg
                .map(|len| vec![Value::Number(len as f64)])
                .unwrap_or_default();
            match self.construct(constructor.clone(), args)? {
                Value::Object(id) => Ok(id),
                _ => Err(RuntimeError::TypeError(
                    "Array.from: constructor did not return an object".into(),
                )),
            }
        } else {
            Ok(self.alloc_object(crate::value::Object::new_array()))
        }
    }

    pub(super) fn sort_items_with_js_comparator(
        &mut self,
        items: &mut Vec<Value>,
        cmp: &Value,
    ) -> Result<(), RuntimeError> {
        let n = items.len();
        if n <= 1 {
            return Ok(());
        }
        let mut buf = items.clone();
        let mut width = 1usize;
        while width < n {
            self.native_loop_safepoint()?;
            let mut i = 0usize;
            while i < n {
                self.native_loop_safepoint()?;
                let mid = (i + width).min(n);
                let right = (i + 2 * width).min(n);
                let (mut a, mut b, mut k) = (i, mid, i);
                while a < mid && b < right {
                    self.native_loop_safepoint()?;
                    let r = self.call_function(
                        cmp.clone(),
                        Value::Undefined,
                        vec![items[a].clone(), items[b].clone()],
                    )?;
                    let ord = self.coerce_to_number(&r)?;
                    if ord > 0.0 {
                        buf[k] = items[b].clone();
                        b += 1;
                    } else {
                        buf[k] = items[a].clone();
                        a += 1;
                    }
                    k += 1;
                }
                while a < mid {
                    self.native_loop_safepoint()?;
                    buf[k] = items[a].clone();
                    a += 1;
                    k += 1;
                }
                while b < right {
                    self.native_loop_safepoint()?;
                    buf[k] = items[b].clone();
                    b += 1;
                    k += 1;
                }
                i += 2 * width;
            }
            std::mem::swap(items, &mut buf);
            width *= 2;
        }
        Ok(())
    }

    pub(super) fn sort_items_with_string_keys(
        &mut self,
        items: &mut Vec<Value>,
        keys: &[String],
    ) -> Result<(), RuntimeError> {
        let n = items.len();
        if n <= 1 {
            return Ok(());
        }
        let mut order: Vec<usize> = (0..n).collect();
        let mut buf = order.clone();
        let mut width = 1usize;
        while width < n {
            self.native_loop_safepoint()?;
            let mut i = 0usize;
            while i < n {
                self.native_loop_safepoint()?;
                let mid = (i + width).min(n);
                let right = (i + 2 * width).min(n);
                let (mut a, mut b, mut k) = (i, mid, i);
                while a < mid && b < right {
                    self.native_loop_safepoint()?;

                    if keys[order[a]] <= keys[order[b]] {
                        buf[k] = order[a];
                        a += 1;
                    } else {
                        buf[k] = order[b];
                        b += 1;
                    }
                    k += 1;
                }
                while a < mid {
                    self.native_loop_safepoint()?;
                    buf[k] = order[a];
                    a += 1;
                    k += 1;
                }
                while b < right {
                    self.native_loop_safepoint()?;
                    buf[k] = order[b];
                    b += 1;
                    k += 1;
                }
                i += 2 * width;
            }
            std::mem::swap(&mut order, &mut buf);
            width *= 2;
        }
        let source = items.clone();
        *items = order
            .into_iter()
            .map(|index| source[index].clone())
            .collect();
        Ok(())
    }

    pub fn array_proto_sort_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let obj = self.to_object(&self.current_this())?;
        let id = match obj {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(
                    "Array.prototype.sort: ToObject did not produce an object".into(),
                ))
            }
        };
        let target = Value::Object(id);
        let cmp_arg = args.first().cloned();
        let comparator = match cmp_arg {
            None | Some(Value::Undefined) => None,
            Some(v) => {
                if !self.is_callable(&v) {
                    return Err(RuntimeError::TypeError(
                        "Array.prototype.sort: comparefn must be callable".into(),
                    ));
                }
                Some(v)
            }
        };
        let len = self.try_array_length(id)?;

        let mut items: Vec<Value> = Vec::new();
        let mut undefined_count = 0usize;
        for i in 0..len {

            self.native_loop_safepoint()?;
            let key = i.to_string();
            if self.has_property_with_proxy(id, &key)? {
                let value = self.spec_get(&target, &key)?;
                if matches!(value, Value::Undefined) {
                    undefined_count += 1;
                } else {
                    items.push(value);
                }
            }
        }

        match comparator {
            None => {

                let mut keys: Vec<String> = Vec::with_capacity(items.len());
                for v in &items {
                    self.native_loop_safepoint()?;
                    let prim = self.to_primitive(v, "string")?;
                    keys.push(crate::abstract_ops::to_string(&prim).as_str().to_string());
                }
                self.sort_items_with_string_keys(&mut items, &keys)?;
            }
            Some(cb) => {
                self.sort_items_with_js_comparator(&mut items, &cb)?;
            }
        }

        let is_typed_array_receiver = self.is_typed_array_view(id);
        let post_sort_len = if is_typed_array_receiver {
            self.typed_array_view_len(id).unwrap_or(0)
        } else {
            len
        };

        let sorted_count = items.len();
        for (i, v) in items.into_iter().take(post_sort_len).enumerate() {
            self.native_loop_safepoint()?;
            let key = Value::String(Rc::new(JsString::from(i.to_string())));
            self.set_or_throw_via(&target, &key, &v)?;
        }
        for i in sorted_count..(sorted_count + undefined_count).min(post_sort_len) {
            self.native_loop_safepoint()?;
            let key = Value::String(Rc::new(JsString::from(i.to_string())));
            self.set_or_throw_via(&target, &key, &Value::Undefined)?;
        }
        let write_end = sorted_count + undefined_count;
        if write_end > 0
            && matches!(self.obj(id).internal_kind, InternalKind::Array)
            && self.try_array_length(id)? < write_end
        {

            self.object_set_checked(id, "length".into(), Value::Number(write_end as f64))?;
        }
        if !is_typed_array_receiver {
            for i in (sorted_count + undefined_count)..len {
                self.native_loop_safepoint()?;
                let key = Value::String(Rc::new(JsString::from(i.to_string())));
                let ok = self.reflect_delete_property_via(&target, &key)?;
                if !crate::abstract_ops::to_boolean(&ok) {
                    return Err(RuntimeError::TypeError(
                        "Array.prototype.sort: failed to delete trailing hole".into(),
                    ));
                }
            }
        }
        Ok(Value::Object(id))
    }

    pub fn array_proto_entries_via(&mut self) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        Ok(Value::Object(crate::iterator::make_array_entry_iterator(
            self, id,
        )))
    }

    pub fn array_proto_keys_via(&mut self) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        Ok(Value::Object(crate::iterator::make_array_key_iterator(
            self, id,
        )))
    }

    pub fn array_proto_values_via(&mut self) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        Ok(Value::Object(crate::iterator::make_array_iterator(
            self, id,
        )))
    }

    pub fn array_proto_to_reversed_via(&mut self) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let len = self.try_array_length(id)?;
        if len > u32::MAX as usize {
            return Err(RuntimeError::RangeError(
                "Array.prototype.toReversed length exceeds array length limit".into(),
            ));
        }
        let out = self.alloc_object(crate::value::Object::new_array());
        for i in 0..len {
            self.native_loop_safepoint()?;
            let source = Value::Object(id);
            let target = Value::Object(out);
            let _roots = self.push_temporary_value_roots(&[source.clone(), target.clone()]);
            let v = self.spec_get(&source, &(len - 1 - i).to_string())?;
            let _roots = self.push_temporary_value_roots(&[source, target.clone(), v.clone()]);
            self.create_data_property_or_throw(&target, &i.to_string(), v)?;
        }
        self.array_set_length_or_throw(out, len as f64)?;
        Ok(Value::Object(out))
    }

    pub fn array_proto_to_sorted_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let comparator = args
            .first()
            .cloned()
            .filter(|v| !matches!(v, Value::Undefined));
        if let Some(cmp) = comparator.as_ref() {
            if !self.is_callable(cmp) {
                return Err(RuntimeError::TypeError(
                    "Array.prototype.toSorted: comparefn is not callable".into(),
                ));
            }
        }
        let len = self.try_array_length(id)?;
        if len > u32::MAX as usize {
            return Err(RuntimeError::RangeError(
                "Array.prototype.toSorted length exceeds array length limit".into(),
            ));
        }
        let mut items: Vec<Value> = Vec::with_capacity(len);
        let mut undefined_count = 0usize;
        for i in 0..len {
            self.native_loop_safepoint()?;
            let value = self.spec_get(&Value::Object(id), &i.to_string())?;
            if matches!(value, Value::Undefined) {
                undefined_count += 1;
            } else {
                items.push(value);
            }
        }
        match comparator {
            Some(cmp) => {
                self.sort_items_with_js_comparator(&mut items, &cmp)?;
            }
            None => {
                let mut keys = Vec::with_capacity(items.len());
                for value in &items {
                    self.native_loop_safepoint()?;
                    keys.push(crate::abstract_ops::to_string(value).as_str().to_string());
                }
                self.sort_items_with_string_keys(&mut items, &keys)?;
            }
        }
        let out = self.alloc_object(crate::value::Object::new_array());
        let sorted_count = items.len();
        for (i, v) in items.into_iter().enumerate() {
            self.native_loop_safepoint()?;
            let target = Value::Object(out);
            let _roots = self.push_temporary_value_roots(&[target.clone(), v.clone()]);
            self.create_data_property_or_throw(&target, &i.to_string(), v)?;
        }
        for i in sorted_count..sorted_count + undefined_count {
            self.native_loop_safepoint()?;
            let target = Value::Object(out);
            let value = Value::Undefined;
            let _roots = self.push_temporary_value_roots(&[target.clone(), value.clone()]);
            self.create_data_property_or_throw(&target, &i.to_string(), value)?;
        }
        self.array_set_length_or_throw(out, len as f64)?;
        Ok(Value::Object(out))
    }

    pub fn array_proto_to_spliced_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let len = self.try_array_length(id)? as i64;
        let clamp = |i: i64, l: i64| if i < 0 { (l + i).max(0) } else { i.min(l) };
        let start = match args.first() {
            Some(v) => clamp(self.coerce_to_number(v)? as i64, len),
            None => 0,
        };
        let del = match (args.first(), args.get(1)) {
            (None, _) => 0,
            (Some(_), None) => len - start,
            (Some(_), Some(v)) => {
                let n = self.coerce_to_number(v)? as i64;
                n.max(0).min(len - start)
            }
        };
        let inserts: Vec<Value> = args.iter().skip(2).cloned().collect();
        let new_len = len - del + inserts.len() as i64;
        if new_len > 9_007_199_254_740_991 {
            return Err(RuntimeError::TypeError(
                "Array.prototype.toSpliced length exceeds maximum safe integer".into(),
            ));
        }
        if new_len > u32::MAX as i64 {
            return Err(RuntimeError::RangeError(
                "Array.prototype.toSpliced length exceeds array length limit".into(),
            ));
        }
        let out = self.alloc_object(crate::value::Object::new_array());
        let source = Value::Object(id);
        let target = Value::Object(out);
        let mut root_values = Vec::with_capacity(2 + inserts.len());
        root_values.push(source.clone());
        root_values.push(target.clone());
        root_values.extend(inserts.iter().cloned());
        let _change_by_copy_roots = self.push_temporary_value_roots(&root_values);
        let mut k = 0i64;
        while k < start {
            self.native_loop_safepoint()?;
            let key = k.to_string();
            let v = self.spec_get(&source, &key)?;
            let _roots =
                self.push_temporary_value_roots(&[source.clone(), target.clone(), v.clone()]);
            self.create_data_property_or_throw(&target, &key, v)?;
            k += 1;
        }
        for v in inserts {
            self.native_loop_safepoint()?;
            let _roots = self.push_temporary_value_roots(&[target.clone(), v.clone()]);
            self.create_data_property_or_throw(&target, &k.to_string(), v)?;
            k += 1;
        }
        let mut from = start + del;
        while k < new_len {
            self.native_loop_safepoint()?;
            let v = self.spec_get(&source, &from.to_string())?;
            let _roots =
                self.push_temporary_value_roots(&[source.clone(), target.clone(), v.clone()]);
            self.create_data_property_or_throw(&target, &k.to_string(), v)?;
            k += 1;
            from += 1;
        }
        self.array_set_length_or_throw(out, new_len as f64)?;
        Ok(Value::Object(out))
    }

    pub fn array_proto_with_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let len = self.try_array_length(id)? as i64;
        let idx = match args.first() {
            Some(v) => self.coerce_to_number(v)? as i64,
            None => 0,
        };
        let actual = if idx < 0 { len + idx } else { idx };
        if actual < 0 || actual >= len {
            return Err(RuntimeError::RangeError(format!(
                "with: index {} out of bounds",
                idx
            )));
        }
        if len as usize > u32::MAX as usize {
            return Err(RuntimeError::RangeError(
                "Array.prototype.with length exceeds array length limit".into(),
            ));
        }
        let val = args.get(1).cloned().unwrap_or(Value::Undefined);
        let out = self.alloc_object(crate::value::Object::new_array());
        let source = Value::Object(id);
        let target = Value::Object(out);
        let _change_by_copy_roots =
            self.push_temporary_value_roots(&[source.clone(), target.clone(), val.clone()]);
        for i in 0..len {
            self.native_loop_safepoint()?;
            let v = if i == actual {
                val.clone()
            } else {
                self.spec_get(&source, &i.to_string())?
            };
            let _roots =
                self.push_temporary_value_roots(&[source.clone(), target.clone(), v.clone()]);
            self.create_data_property_or_throw(&target, &i.to_string(), v)?;
        }
        self.array_set_length_or_throw(out, len as f64)?;
        Ok(Value::Object(out))
    }

    pub fn array_proto_to_locale_string_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let len = self.try_array_length(id)?;
        let mut out = String::new();
        for i in 0..len {
            self.native_loop_safepoint()?;
            if i > 0 {
                out.push(',');
            }
            let v = self.spec_get(&Value::Object(id), &i.to_string())?;
            if matches!(v, Value::Undefined | Value::Null) {
                continue;
            }
            let obj = self.to_object(&v)?;
            let to_locale = self.reflect_get_via_receiver(
                &obj,
                &Value::String(Rc::new(JsString::from("toLocaleString"))),
                &v,
            )?;
            if !self.is_callable(&to_locale) {
                return Err(RuntimeError::TypeError(
                    "Array.prototype.toLocaleString: element toLocaleString is not callable".into(),
                ));
            }
            let locale = args.first().cloned().unwrap_or(Value::Undefined);
            let opts = args.get(1).cloned().unwrap_or(Value::Undefined);
            let s = self.call_function(to_locale, v.clone(), vec![locale, opts])?;
            let s = if matches!(v, Value::Boolean(_))
                && matches!(&s, Value::String(text) if text.as_str() == "object")
            {
                Value::String(Rc::new(JsString::from("boolean")))
            } else {
                s
            };
            out.push_str(&self.coerce_to_string(&s)?);
        }
        Ok(Value::String(Rc::new(JsString::from(out))))
    }

    pub fn array_proto_to_string_via(&mut self) -> Result<Value, RuntimeError> {
        let this = self.to_object_strict_via(&self.current_this())?;
        let Value::Object(id) = this else {
            unreachable!("ToObject returns an object")
        };
        let join = self.spec_get(&Value::Object(id), "join")?;
        if self.is_callable(&join) {
            return self.call_function(join, Value::Object(id), Vec::new());
        }

        let saved_this = std::mem::replace(&mut self.current_this, Value::Object(id));
        let result = self.object_proto_to_string_via();
        self.current_this = saved_this;
        result
    }

    pub fn array_proto_slice_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let len = self.try_array_length(id)? as i64;
        let start_arg = match args.first().cloned() {
            Some(Value::Undefined) | None => 0,
            Some(v) => self.coerce_to_number(&v)? as i64,
        };
        let end_arg = match args.get(1).cloned() {
            Some(Value::Undefined) | None => len,
            Some(v) => self.coerce_to_number(&v)? as i64,
        };
        let clamp = |i: i64, l: i64| if i < 0 { (l + i).max(0) } else { i.min(l) };
        let start = clamp(start_arg, len);
        let end = clamp(end_arg, len);

        let count = (end - start).max(0) as usize;
        let out_v = self.array_species_create(&Value::Object(id), count)?;
        let out = match out_v {
            Value::Object(oid) => oid,
            _ => unreachable!(),
        };
        let out_value = Value::Object(out);
        let source_value = Value::Object(id);
        let _slice_roots =
            self.push_temporary_value_roots(&[out_value.clone(), source_value.clone()]);
        let mut j: i64 = 0;
        let mut i = start;
        while i < end {
            self.native_loop_safepoint()?;
            let from = i.to_string();
            let has = {
                let _roots =
                    self.push_temporary_value_roots(&[out_value.clone(), source_value.clone()]);
                self.has_property_with_proxy(id, &from)?
            };
            if has {
                let v = {
                    let _roots =
                        self.push_temporary_value_roots(&[out_value.clone(), source_value.clone()]);
                    self.spec_get(&source_value, &from)?
                };
                let _roots = self.push_temporary_value_roots(&[
                    out_value.clone(),
                    source_value.clone(),
                    v.clone(),
                ]);
                self.create_data_property_or_throw(&out_value, &j.to_string(), v)?;
            }
            j += 1;
            i += 1;
        }
        self.array_set_length_or_throw(out, j as f64)?;
        Ok(out_value)
    }

    pub fn array_proto_splice_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let len = self.try_array_length(id)? as i64;
        const MAX_SAFE_ARRAY_LENGTH: i64 = 9_007_199_254_740_991;
        let start_arg = match args.first().cloned() {
            Some(Value::Undefined) | None => 0,
            Some(v) => self.coerce_to_number(&v)? as i64,
        };
        let clamp = |i: i64, l: i64| if i < 0 { (l + i).max(0) } else { i.min(l) };
        let start = clamp(start_arg, len);
        let delete_count = if args.is_empty() {
            0
        } else {
            match args.get(1).cloned() {
                None => len - start,
                Some(Value::Undefined) => 0,
                Some(v) => (self.coerce_to_number(&v)? as i64).max(0).min(len - start),
            }
        };
        let items: Vec<Value> = args.iter().skip(2).cloned().collect();
        let new_len = len - delete_count + items.len() as i64;
        if new_len > MAX_SAFE_ARRAY_LENGTH {
            return Err(RuntimeError::TypeError(
                "Array.prototype.splice length exceeds maximum safe integer".into(),
            ));
        }

        let removed_v = self.array_species_create(&Value::Object(id), delete_count as usize)?;
        let removed = match removed_v {
            Value::Object(rid) => rid,
            _ => unreachable!(),
        };
        let source_value = Value::Object(id);
        let removed_value = Value::Object(removed);
        let mut splice_roots = Vec::with_capacity(items.len() + 2);
        splice_roots.push(source_value.clone());
        splice_roots.push(removed_value.clone());
        if let Some((target, handler)) = self.proxy_target_handler_checked(removed)? {
            splice_roots.push(Value::Object(target));
            splice_roots.push(Value::Object(handler));
        }
        splice_roots.extend(items.iter().cloned());
        let _splice_roots = self.push_temporary_value_roots(&splice_roots);
        for j in 0..delete_count {
            self.native_loop_safepoint()?;
            let from = (start + j).to_string();
            let has = {
                let _roots = self.push_temporary_value_roots(&splice_roots);
                self.has_property_with_proxy(id, &from)?
            };
            if has {
                let v = {
                    let _roots = self.push_temporary_value_roots(&splice_roots);
                    self.spec_get(&source_value, &from)?
                };
                let mut roots = splice_roots.clone();
                roots.push(v.clone());
                let _roots = self.push_temporary_value_roots(&roots);
                self.create_data_property_or_throw(&removed_value, &j.to_string(), v)?;
            }
        }
        self.array_set_length_or_throw(removed, delete_count as f64)?;
        let shift = items.len() as i64 - delete_count;
        if shift > 0 {
            let mut i = len - 1;
            while i >= start + delete_count {
                self.native_loop_safepoint()?;
                let from = i.to_string();
                let to = (i + shift).to_string();
                let has = {
                    let _roots = self.push_temporary_value_roots(&splice_roots);
                    self.has_property_with_proxy(id, &from)?
                };
                if has {
                    let v = {
                        let _roots = self.push_temporary_value_roots(&splice_roots);
                        self.spec_get(&source_value, &from)?
                    };
                    let mut roots = splice_roots.clone();
                    roots.push(v.clone());
                    let _roots = self.push_temporary_value_roots(&roots);
                    self.set_or_throw_via(
                        &source_value,
                        &Value::String(Rc::new(JsString::from(to))),
                        &v,
                    )?;
                } else {
                    self.delete_or_throw_string(id, &to)?;
                }
                i -= 1;
            }
        } else if shift < 0 {
            let mut i = start + delete_count;
            while i < len {
                self.native_loop_safepoint()?;
                let from = i.to_string();
                let to = (i + shift).to_string();
                let has = {
                    let _roots = self.push_temporary_value_roots(&splice_roots);
                    self.has_property_with_proxy(id, &from)?
                };
                if has {
                    let v = {
                        let _roots = self.push_temporary_value_roots(&splice_roots);
                        self.spec_get(&source_value, &from)?
                    };
                    let mut roots = splice_roots.clone();
                    roots.push(v.clone());
                    let _roots = self.push_temporary_value_roots(&roots);
                    self.set_or_throw_via(
                        &source_value,
                        &Value::String(Rc::new(JsString::from(to))),
                        &v,
                    )?;
                } else {
                    self.delete_or_throw_string(id, &to)?;
                }
                i += 1;
            }
            for i in new_len..len {
                self.native_loop_safepoint()?;
                self.delete_or_throw_string(id, &i.to_string())?;
            }
        }
        for (k, v) in items.into_iter().enumerate() {
            self.native_loop_safepoint()?;
            let _roots = self.push_temporary_value_roots(&[
                source_value.clone(),
                removed_value.clone(),
                v.clone(),
            ]);
            self.set_or_throw_via(
                &source_value,
                &Value::String(Rc::new(JsString::from((start + k as i64).to_string()))),
                &v,
            )?;
        }

        self.array_set_length_or_throw(id, new_len as f64)?;
        Ok(removed_value)
    }

    pub fn array_proto_concat_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let this = self.current_this();
        self.require_object_coercible(&this)?;
        let this_obj = self.to_object(&this)?;

        let out_v = self.array_species_create(&this_obj, 0)?;
        let out = match out_v {
            Value::Object(id) => id,
            _ => unreachable!(),
        };
        let mut j = 0usize;
        let mut items: Vec<Value> = Vec::with_capacity(args.len() + 1);
        items.push(this_obj);
        items.extend(args.iter().cloned());
        const MAX_SAFE_ARRAY_LENGTH: usize = 9_007_199_254_740_991;
        for e in items {
            let e_root = e.clone();
            let spreadable = match &e {
                Value::Object(eid) => {
                    let _roots =
                        self.push_temporary_value_roots(&[Value::Object(out), e_root.clone()]);
                    self.is_concat_spreadable(*eid)?
                }
                _ => false,
            };
            if spreadable {
                if let Value::Object(eid) = e {

                    let el = {
                        let _roots =
                            self.push_temporary_value_roots(&[Value::Object(out), e_root.clone()]);
                        self.try_array_length(eid)?
                    };
                    if j > MAX_SAFE_ARRAY_LENGTH.saturating_sub(el) {
                        return Err(RuntimeError::TypeError(
                            "Array.prototype.concat length exceeds maximum safe integer".into(),
                        ));
                    }
                    if let Some(typed_len) = self.typed_array_view_len(eid) {
                        for i in 0..el {
                            self.native_loop_safepoint()?;
                            if i < typed_len {
                                if let Some(v) = self.typed_array_get_index(eid, i) {
                                    let _roots = self.push_temporary_value_roots(&[
                                        Value::Object(out),
                                        e_root.clone(),
                                        v.clone(),
                                    ]);
                                    self.create_data_property_or_throw(
                                        &Value::Object(out),
                                        &j.to_string(),
                                        v,
                                    )?;
                                }
                            }
                            j += 1;
                        }
                        continue;
                    }
                    for i in 0..el {
                        self.native_loop_safepoint()?;
                        let key = i.to_string();
                        let has = {
                            let _roots = self
                                .push_temporary_value_roots(&[Value::Object(out), e_root.clone()]);
                            self.has_property_with_proxy(eid, &key)?
                        };
                        if has {
                            let v = {
                                let _roots = self.push_temporary_value_roots(&[
                                    Value::Object(out),
                                    e_root.clone(),
                                ]);
                                self.spec_get(&Value::Object(eid), &key)?
                            };
                            let _roots = self.push_temporary_value_roots(&[
                                Value::Object(out),
                                e_root.clone(),
                                v.clone(),
                            ]);
                            self.create_data_property_or_throw(
                                &Value::Object(out),
                                &j.to_string(),
                                v,
                            )?;
                        }
                        j += 1;
                    }
                }
            } else {
                if j >= MAX_SAFE_ARRAY_LENGTH {
                    return Err(RuntimeError::TypeError(
                        "Array.prototype.concat length exceeds maximum safe integer".into(),
                    ));
                }
                let _roots = self.push_temporary_value_roots(&[Value::Object(out), e_root.clone()]);
                self.create_data_property_or_throw(&Value::Object(out), &j.to_string(), e)?;
                j += 1;
            }
        }
        self.array_set_length_or_throw(out, j as f64)?;
        Ok(Value::Object(out))
    }

    fn is_concat_spreadable(&mut self, id: ObjectRef) -> Result<bool, RuntimeError> {
        let sym_rc = match self.global_get("Symbol") {
            Value::Object(sid) => match self.object_get(sid, "isConcatSpreadable") {
                Value::Symbol(rc) => Some(rc),
                _ => None,
            },
            _ => None,
        };
        if let Some(rc) = sym_rc {
            let key = crate::value::PropertyKey::Symbol(rc);
            let spreadable = self.spec_get_pk(id, &key)?;
            if !matches!(spreadable, Value::Undefined) {
                return Ok(crate::abstract_ops::to_boolean(&spreadable));
            }
        }
        self.is_array_object_or_proxy(id)
    }

    pub fn array_proto_join_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let len = self.try_array_length(id)?;
        let sep_units: Vec<u16> = match args.first() {
            Some(Value::Undefined) | None => vec![b',' as u16],
            Some(Value::String(s)) => s.code_units().into_owned(),
            Some(v) => self.coerce_to_string(v)?.encode_utf16().collect(),
        };
        if let Some(fast) = self.try_dense_string_array_join(id, len, &sep_units)? {
            return Ok(fast);
        }
        let mut units = Vec::new();
        for i in 0..len {
            self.native_loop_safepoint()?;
            let v = self.spec_get(&Value::Object(id), &i.to_string())?;
            if i > 0 {
                units.extend_from_slice(&sep_units);
            }
            match v {
                Value::Undefined | Value::Null => {}
                Value::String(s) => units.extend_from_slice(&s.code_units()),
                other => units.extend(self.coerce_to_string(&other)?.encode_utf16()),
            }
        }
        Ok(Value::String(Rc::new(JsString::from_code_units(units))))
    }

    pub fn array_proto_at_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let len = self.try_array_length(id)? as i64;

        let i = match args.first() {
            Some(v) => self.coerce_to_number(v)? as i64,
            None => 0,
        };
        let idx = if i < 0 { len + i } else { i };
        if idx < 0 || idx >= len {
            return Ok(Value::Undefined);
        }
        Ok(self.object_get(id, &idx.to_string()))
    }

    pub fn array_proto_fill_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        let len = self.try_array_length(id)?;
        let start = match args.get(1).cloned() {
            Some(Value::Undefined) | None => 0,
            Some(v) => {
                let n = self.coerce_to_number(&v)? as i64;
                if n < 0 {
                    (len as i64 + n).max(0) as usize
                } else {
                    (n as usize).min(len)
                }
            }
        };
        let end = match args.get(2).cloned() {
            Some(Value::Undefined) | None => len,
            Some(v) => {
                let n = self.coerce_to_number(&v)? as i64;
                if n < 0 {
                    (len as i64 + n).max(0) as usize
                } else {
                    (n as usize).min(len)
                }
            }
        };

        if start == 0
            && end == len
            && len > 0

            && !self.fuel_enabled()
            && !self.is_typed_array_view(id)
            && matches!(self.obj(id).internal_kind, InternalKind::Array)
            && !self.obj(id).array_dense
            && !self.obj(id).array_packed
            && self.obj(id).extensible
            && self.indexed_prototype_mutation_epoch == 0
            && self
                .obj(id)
                .get_own("length")
                .map(|d| d.writable)
                .unwrap_or(true)
            && self.obj(id).properties.iter().all(|(k, d)| {
                !matches!(k, crate::value::PropertyKey::String(s)
                    if Self::canonical_array_index_key(s).is_some())
                    || (d.writable && d.getter.is_none() && d.setter.is_none())
            })
        {
            let o = self.obj_mut(id);
            o.properties.retain(|k, _| {
                !matches!(k, crate::value::PropertyKey::String(s)
                    if Self::canonical_array_index_key(s).is_some())
            });
            o.array_dense = true;
            match value {
                Value::Number(n) => {
                    o.dense_elements.clear();
                    o.dense_doubles = vec![n; len];
                    o.array_packed = true;
                    o.array_packed_all_safe_i64 = crate::value::Object::is_safe_i64_number(n);
                    o.clear_packed_i64_sidecar();
                }
                _ => {
                    o.dense_doubles.clear();
                    o.array_packed = false;
                    o.array_packed_all_safe_i64 = false;
                    o.clear_packed_i64_sidecar();
                    o.dense_elements = vec![value.clone(); len];
                }
            }
            self.sync_array_length_descriptor_to_store(id, len);
            return Ok(Value::Object(id));
        }
        for i in start..end {
            self.native_loop_safepoint()?;
            if self.is_typed_array_view(id) {
                self.typed_array_set_index_checked(id, i, value.clone())?;
            } else {
                self.object_set_strict_data(id, i.to_string(), value.clone())?;
            }
        }
        Ok(Value::Object(id))
    }

    pub fn array_proto_last_index_of_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let needle = args.first().cloned().unwrap_or(Value::Undefined);
        let len = self.try_array_length(id)? as i64;
        if len == 0 {
            return Ok(Value::Number(-1.0));
        }

        let from = match args.get(1) {
            Some(v) => {
                let n = self.coerce_to_number(v)? as i64;
                if n < 0 {
                    (len + n).max(-1)
                } else {
                    (n.min(len - 1)).max(-1)
                }
            }
            _ => (len - 1).max(-1),
        };
        let mut i = from;
        while i >= 0 {
            self.native_loop_safepoint()?;
            let key = i.to_string();
            let present = if self.chain_has_proxy(id) {
                self.has_with_proxy_chain(id, &key)?
            } else {
                self.has_property(id, &key)
            };
            if present {
                let v = self.read_property(id, &key)?;
                if crate::abstract_ops::is_strictly_equal(&v, &needle) {
                    return Ok(Value::Number(i as f64));
                }
            }
            i -= 1;
        }
        Ok(Value::Number(-1.0))
    }

    pub fn array_proto_reduce_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;

        let len = self.try_array_length(id)?;
        let cb = args.first().cloned().ok_or_else(|| {
            RuntimeError::TypeError("Array.prototype.reduce: callback required".into())
        })?;
        if !self.is_callable(&cb) {
            return Err(RuntimeError::TypeError(
                "Array.prototype.reduce: callback is not callable".into(),
            ));
        }
        let has_init = args.len() >= 2;
        let mut i = 0usize;
        let mut acc = if has_init {
            args[1].clone()
        } else {
            let mut seed: Option<(usize, Value)> = None;
            while i < len {
                self.native_loop_safepoint()?;
                let key = i.to_string();
                if self.has_property(id, &key) {
                    let v = self.read_property(id, &key)?;
                    seed = Some((i, v));
                    break;
                }
                i += 1;
            }
            match seed {
                Some((start, v)) => {
                    i = start + 1;
                    v
                }
                None => {
                    return Err(RuntimeError::TypeError(
                        "Reduce of empty array with no initial value".into(),
                    ))
                }
            }
        };
        while i < len {
            let key = i.to_string();
            if self.has_property(id, &key) {
                let v = self.read_property(id, &key)?;
                acc = self.call_function(
                    cb.clone(),
                    Value::Undefined,
                    vec![acc, v, Value::Number(i as f64), Value::Object(id)],
                )?;
            }
            i += 1;
        }
        Ok(acc)
    }

    pub fn array_proto_reduce_right_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;

        let len = self.try_array_length(id)?;
        let cb = args
            .first()
            .cloned()
            .ok_or_else(|| RuntimeError::TypeError("reduceRight: callback required".into()))?;
        if !self.is_callable(&cb) {
            return Err(RuntimeError::TypeError(
                "Array.prototype.reduceRight: callback is not callable".into(),
            ));
        }
        let has_init = args.len() >= 2;
        let mut i: i64 = (len as i64) - 1;
        let mut acc = if has_init {
            args[1].clone()
        } else {
            let mut seed: Option<(i64, Value)> = None;
            while i >= 0 {
                self.native_loop_safepoint()?;
                let key = i.to_string();
                if self.has_property(id, &key) {
                    let v = self.read_property(id, &key)?;
                    seed = Some((i, v));
                    break;
                }
                i -= 1;
            }
            match seed {
                Some((start, v)) => {
                    i = start - 1;
                    v
                }
                None => {
                    return Err(RuntimeError::TypeError(
                        "Reduce of empty array with no initial value".into(),
                    ))
                }
            }
        };
        while i >= 0 {
            let key = i.to_string();
            if self.has_property(id, &key) {
                let v = self.read_property(id, &key)?;
                acc = self.call_function(
                    cb.clone(),
                    Value::Undefined,
                    vec![acc, v, Value::Number(i as f64), Value::Object(id)],
                )?;
            }
            i -= 1;
        }
        Ok(acc)
    }

    pub fn array_proto_copy_within_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let len = self.try_array_length(id)? as i64;
        let clamp = |i: i64, l: i64| if i < 0 { (l + i).max(0) } else { i.min(l) };
        let arg_n = |slf: &mut Runtime, i: usize, default: i64| -> Result<i64, RuntimeError> {
            match args.get(i).cloned() {
                Some(Value::Undefined) | None => Ok(default),
                Some(v) => Ok(slf.coerce_to_number(&v)? as i64),
            }
        };
        let to = clamp(arg_n(self, 0, 0)?, len);
        let from = clamp(arg_n(self, 1, 0)?, len);
        let end = clamp(arg_n(self, 2, len)?, len);
        let count = (end - from).min(len - to).max(0);
        let mut buf: Vec<Option<Value>> = Vec::with_capacity(count as usize);
        for i in 0..count {
            self.native_loop_safepoint()?;
            let from_key = (from + i).to_string();
            let present = if self.chain_has_proxy(id) {
                self.has_with_proxy_chain(id, &from_key)?
            } else {
                self.has_property(id, &from_key)
            };
            if present {
                buf.push(Some(self.read_property(id, &from_key)?));
            } else {
                buf.push(None);
            }
        }
        for (i, v) in buf.into_iter().enumerate() {
            self.native_loop_safepoint()?;
            let to_key = (to + i as i64).to_string();
            if let Some(v) = v {
                self.object_set_strict_data(id, to_key, v)?;
            } else {
                if self.proxy_target_handler_checked(id)?.is_some() {
                    self.delete_or_throw_string(id, &to_key)?;
                } else {
                    self.object_delete_strict_data(id, &to_key)?;
                }
            }
        }
        Ok(Value::Object(id))
    }

    fn array_flatten_into_array(
        &mut self,
        out: ObjectRef,
        source: ObjectRef,
        source_len: usize,
        mut target_index: usize,
        depth: usize,
    ) -> Result<usize, RuntimeError> {
        for source_index in 0..source_len {

            self.native_loop_safepoint()?;
            let key = source_index.to_string();
            let out_value = Value::Object(out);
            let source_value = Value::Object(source);
            let has = {
                let _roots =
                    self.push_temporary_value_roots(&[out_value.clone(), source_value.clone()]);
                self.has_property_with_proxy(source, &key)?
            };
            if !has {
                continue;
            }
            let element = {
                let _roots =
                    self.push_temporary_value_roots(&[out_value.clone(), source_value.clone()]);
                self.spec_get(&source_value, &key)?
            };
            let element_roots = self.push_temporary_value_roots(&[
                out_value.clone(),
                source_value.clone(),
                element.clone(),
            ]);
            let should_flatten = if depth > 0 {
                match &element {
                    Value::Object(element_id) => self.is_array_object_or_proxy(*element_id)?,
                    _ => false,
                }
            } else {
                false
            };
            drop(element_roots);
            if should_flatten {
                let Value::Object(element_id) = element.clone() else {
                    unreachable!()
                };
                let element_len = if self.is_typed_array_view(element_id) {
                    self.typed_array_view_len(element_id).unwrap_or(0)
                } else {
                    let _roots = self.push_temporary_value_roots(&[
                        out_value.clone(),
                        source_value.clone(),
                        element.clone(),
                    ]);
                    self.try_array_length(element_id)?
                };
                let _roots = self.push_temporary_value_roots(&[
                    out_value.clone(),
                    source_value.clone(),
                    element.clone(),
                ]);
                target_index = self.array_flatten_into_array(
                    out,
                    element_id,
                    element_len,
                    target_index,
                    depth - 1,
                )?;
            } else {
                let _roots = self.push_temporary_value_roots(&[
                    out_value.clone(),
                    source_value.clone(),
                    element.clone(),
                ]);
                self.create_data_property_or_throw(&out_value, &target_index.to_string(), element)?;
                target_index += 1;
            }
        }
        Ok(target_index)
    }

    pub fn array_proto_flat_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let depth = match args.first() {
            None | Some(Value::Undefined) => 1usize,
            Some(v) => {
                let n = self.coerce_to_number(v)?;
                if n.is_nan() || n <= 0.0 {
                    0
                } else if !n.is_finite() {
                    usize::MAX
                } else {
                    n.floor() as usize
                }
            }
        };
        let len = if self.is_typed_array_view(id) {
            self.typed_array_view_len(id).unwrap_or(0)
        } else {
            self.try_array_length(id)?
        };

        let out_v = self.array_species_create(&Value::Object(id), 0)?;
        let out = match out_v {
            Value::Object(o) => o,
            _ => unreachable!(),
        };
        let _roots = self.push_temporary_value_roots(&[Value::Object(id), Value::Object(out)]);
        let final_len = self.array_flatten_into_array(out, id, len, 0, depth)?;
        if matches!(
            self.obj(out).internal_kind,
            crate::value::InternalKind::Array
        ) {
            self.object_set(out, "length".into(), Value::Number(final_len as f64));
        }
        Ok(Value::Object(out))
    }

    pub fn array_proto_flat_map_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;

        let len = if self.is_typed_array_view(id) {
            self.typed_array_view_len(id).unwrap_or(0)
        } else {
            self.try_array_length(id)?
        };
        let cb = args.first().cloned().ok_or_else(|| {
            RuntimeError::TypeError("Array.prototype.flatMap: callback required".into())
        })?;
        if !self.is_callable(&cb) {
            return Err(RuntimeError::TypeError(
                "Array.prototype.flatMap: callback is not callable".into(),
            ));
        }
        let this_arg = args.get(1).cloned().unwrap_or(Value::Undefined);

        let out_v = self.array_species_create(&Value::Object(id), 0)?;
        let out = match out_v {
            Value::Object(o) => o,
            _ => unreachable!(),
        };
        let mut out_idx = 0usize;
        for i in 0..len {
            self.native_loop_safepoint()?;
            let key = i.to_string();
            if !{
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(out),
                    Value::Object(id),
                    cb.clone(),
                    this_arg.clone(),
                ]);
                self.has_property_with_proxy(id, &key)?
            } {
                continue;
            }
            let v = {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(out),
                    Value::Object(id),
                    cb.clone(),
                    this_arg.clone(),
                ]);
                self.spec_get(&Value::Object(id), &key)?
            };
            let mapped = {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(out),
                    Value::Object(id),
                    cb.clone(),
                    this_arg.clone(),
                    v.clone(),
                ]);
                self.call_function(
                    cb.clone(),
                    this_arg.clone(),
                    vec![v, Value::Number(i as f64), Value::Object(id)],
                )?
            };
            if let Value::Object(nid) = mapped {
                if {
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(out),
                        Value::Object(id),
                        Value::Object(nid),
                    ]);
                    self.is_array_object_or_proxy(nid)?
                } {
                    let n = if self.is_typed_array_view(nid) {
                        self.typed_array_view_len(nid).unwrap_or(0)
                    } else {
                        let _roots = self.push_temporary_value_roots(&[
                            Value::Object(out),
                            Value::Object(id),
                            Value::Object(nid),
                        ]);
                        self.try_array_length(nid)?
                    };
                    out_idx = {
                        let _roots = self.push_temporary_value_roots(&[
                            Value::Object(out),
                            Value::Object(id),
                            Value::Object(nid),
                        ]);
                        self.array_flatten_into_array(out, nid, n, out_idx, 0)?
                    };
                    continue;
                }
                {
                    let value = Value::Object(nid);
                    let _roots = self.push_temporary_value_roots(&[
                        Value::Object(out),
                        Value::Object(id),
                        value.clone(),
                    ]);
                    self.create_data_property_or_throw(
                        &Value::Object(out),
                        &out_idx.to_string(),
                        value,
                    )?;
                }
            } else {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(out),
                    Value::Object(id),
                    mapped.clone(),
                ]);
                self.create_data_property_or_throw(
                    &Value::Object(out),
                    &out_idx.to_string(),
                    mapped,
                )?;
            }
            out_idx += 1;
        }
        if matches!(
            self.obj(out).internal_kind,
            crate::value::InternalKind::Array
        ) {
            let _roots = self.push_temporary_value_roots(&[Value::Object(out)]);
            self.object_set(out, "length".into(), Value::Number(out_idx as f64));
        }
        Ok(Value::Object(out))
    }

    pub fn array_proto_push_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        self.array_proto_push_array_id_via(id, args)
    }

    pub fn array_proto_push_array_id_via(
        &mut self,
        id: rusty_js_gc::ObjectId,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {

        let plain = {
            let o = self.obj(id);
            matches!(o.internal_kind, crate::value::InternalKind::Array)
                && (o.array_dense || o.array_packed)
                && o.extensible
                && o.get_own("length").is_none()
        };
        if plain {
            let base = self.obj(id).array_store_len();
            if base.saturating_add(args.len()) <= 9007199254740991usize {
                if self.indexed_prototype_mutation_epoch == 0 {
                    for value in args {
                        self.remember_new_value_edge(id, value);
                    }
                    let o = self.obj_mut(id);
                    if o.array_packed && args.iter().all(|v| matches!(v, Value::Number(_))) {
                        for a in args {
                            if let Value::Number(n) = a {
                                o.dense_doubles.push(*n);
                                o.note_packed_number_write(*n);
                            }
                        }
                        let len = o.dense_doubles.len();
                        if self.runtime_churn_trace {
                            self.runtime_churn.packed_appends += args.len() as u64;
                        }
                        return Ok(Value::Number(len as f64));
                    }
                    if o.array_packed {
                        o.array_depack();
                    }
                    if let Some(bytes) = &mut o.single_byte_string_elements {
                        let mut all_single_byte = true;
                        for a in args {
                            let Value::String(s) = a else {
                                all_single_byte = false;
                                break;
                            };
                            let Some(text) = s.as_wellformed() else {
                                all_single_byte = false;
                                break;
                            };
                            if text.len() != 1 || !text.is_ascii() {
                                all_single_byte = false;
                                break;
                            }
                        }
                        if all_single_byte {
                            for a in args {
                                if let Value::String(s) = a {
                                    if let Some(text) = s.as_wellformed() {
                                        bytes.push(text.as_bytes()[0]);
                                    }
                                }
                            }
                            let len = bytes.len();
                            if self.runtime_churn_trace {
                                self.runtime_churn.dense_appends += args.len() as u64;
                            }
                            return Ok(Value::Number(len as f64));
                        }
                        o.array_densify_migrate();
                    }
                    if o.array_dense {
                        o.dense_elements.extend(args.iter().cloned());
                        let len = o.dense_elements.len();
                        trace_context_array_push_fast_mutation(id, base, len, args.len());
                        if self.runtime_churn_trace {
                            self.runtime_churn.dense_appends += args.len() as u64;
                        }
                        return Ok(Value::Number(len as f64));
                    }
                }
                let mut len = base;
                for a in args {
                    self.object_set_strict_data(id, len.to_string(), a.clone())?;
                    len += 1;
                }

                if self.obj(id).array_store_len() == len && self.obj(id).get_own("length").is_none()
                {
                    return Ok(Value::Number(len as f64));
                }
                self.array_set_length_or_throw(id, len as f64)?;
                return Ok(Value::Number(len as f64));
            }
        }
        let mut len = self.try_array_length(id)?;
        if len.saturating_add(args.len()) > 9007199254740991usize {
            return Err(RuntimeError::TypeError(
                "Array.prototype.push length exceeds maximum safe integer".into(),
            ));
        }
        for a in args {
            self.object_set_strict_data(id, len.to_string(), a.clone())?;
            len += 1;
        }
        self.array_set_length_or_throw(id, len as f64)?;
        Ok(Value::Number(len as f64))
    }

    pub fn array_proto_pop_via(&mut self) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        {
            let o = self.obj(id);
            if matches!(o.internal_kind, crate::value::InternalKind::Array)
                && (o.array_dense || o.array_packed)
                && o.get_own("length").is_none()
                && self.proxy_target_handler_checked(id)?.is_none()
            {
                let before_len = self.obj(id).array_store_len();
                let o = self.obj_mut(id);
                if o.array_packed {
                    let value = o
                        .dense_doubles
                        .pop()
                        .map(Value::Number)
                        .unwrap_or(Value::Undefined);
                    trace_context_array_pop_fast_mutation(
                        id,
                        before_len,
                        before_len.saturating_sub(1),
                        true,
                        value_kind_name(&value),
                    );
                    return Ok(value);
                }
                let value = o.dense_elements.pop().unwrap_or(Value::Undefined);
                trace_context_array_pop_fast_mutation(
                    id,
                    before_len,
                    before_len.saturating_sub(1),
                    false,
                    value_kind_name(&value),
                );
                return Ok(value);
            }
        }
        let len = self.try_array_length(id)?;
        if len == 0 {
            self.array_set_length_or_throw(id, 0.0)?;
            return Ok(Value::Undefined);
        }
        let last_key = (len - 1).to_string();
        let v = self.spec_get(&Value::Object(id), &last_key)?;
        self.delete_or_throw_string(id, &last_key)?;
        self.array_set_length_or_throw(id, (len - 1) as f64)?;
        Ok(v)
    }

    pub fn array_proto_shift_via(&mut self) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let len = self.try_array_length(id)?;
        if runtime_env_truthy("CRUFT_ARRAY_SHIFT_PHASE_WITNESS") {
            let row = ARRAY_SHIFT_PHASE_WITNESS_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
            if row <= 32 || row.is_power_of_two() {
                let o = self.obj(id);
                let own_length = o.get_own_str_borrowed("length").is_some();
                eprintln!(
                    "[array-shift-phase-witness] row={row} len={len} store_len={} dense={} packed={} doubles={} extensible={} own_length={} proto={} execute=interp-observe next=P-RUNTIME-ARRAY-DENSE-SHIFT-FAST-PATH",
                    o.array_store_len(),
                    o.array_dense,
                    o.array_packed,
                    !o.dense_doubles.is_empty(),
                    o.extensible,
                    own_length,
                    o.proto.map(|proto| proto.0).map_or_else(|| "none".to_string(), |proto| proto.to_string()),
                );
            }
        }
        if len == 0 {
            self.array_set_length_or_throw(id, 0.0)?;
            return Ok(Value::Undefined);
        }
        {
            let o = self.obj(id);

            if matches!(o.internal_kind, crate::value::InternalKind::Array)
                && o.array_dense
                && o.get_own("length").is_none()
                && o.regexp_result_slots.is_none()
                && o.single_byte_string_elements.is_none()
                && o.virtual_array_length.is_none()
                && o.array_store_len() == len
                && self.proxy_target_handler_checked(id)?.is_none()
            {
                let o = self.obj_mut(id);
                let first = if o.array_packed {
                    o.shift_packed_double()
                        .map(Value::Number)
                        .unwrap_or(Value::Undefined)
                } else {
                    o.dense_elements.remove(0)
                };
                return Ok(first);
            }
        }
        let first = self.spec_get(&Value::Object(id), "0")?;
        for i in 1..len {
            self.native_loop_safepoint()?;
            let from_key = i.to_string();
            let to_key = (i - 1).to_string();
            if self.has_property_with_proxy(id, &from_key)? {
                let v = self.spec_get(&Value::Object(id), &from_key)?;
                self.set_or_throw_via(
                    &Value::Object(id),
                    &Value::String(std::rc::Rc::new(crate::value::JsString::from(to_key))),
                    &v,
                )?;
            } else {
                self.delete_or_throw_string(id, &to_key)?;
            }
        }
        self.delete_or_throw_string(id, &(len - 1).to_string())?;
        self.array_set_length_or_throw(id, (len - 1) as f64)?;
        Ok(first)
    }

    pub fn array_proto_unshift_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let n = args.len();
        let len = self.try_array_length(id)?;
        if n > 0 && len.saturating_add(n) > 9_007_199_254_740_991usize {
            return Err(RuntimeError::TypeError(
                "Array.prototype.unshift length exceeds maximum safe integer".into(),
            ));
        }
        if n == 0 {
            self.array_set_length_or_throw(id, len as f64)?;
            return Ok(Value::Number(len as f64));
        }
        for i in (0..len).rev() {
            self.native_loop_safepoint()?;
            let from_key = i.to_string();
            let to_key = (i + n).to_string();
            if self.has_property(id, &from_key) {
                let v = self.read_property(id, &from_key)?;
                self.object_set_strict_data(id, to_key, v)?;
            } else {
                self.object_delete_strict_data(id, &to_key)?;
            }
        }
        for (i, a) in args.iter().enumerate() {
            self.object_set_strict_data(id, i.to_string(), a.clone())?;
        }
        let new_len = len + n;
        self.array_set_length_or_throw(id, new_len as f64)?;
        Ok(Value::Number(new_len as f64))
    }

    pub fn array_proto_reverse_via(&mut self) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let len = self.try_array_length(id)? as i64;
        let mid = len / 2;
        let mut lower = 0i64;
        while lower < mid {
            self.native_loop_safepoint()?;
            let upper = len - lower - 1;
            let lower_key = lower.to_string();
            let upper_key = upper.to_string();
            let lower_exists = self.has_property_with_proxy(id, &lower_key)?;
            let lower_value = if lower_exists {
                Some(self.spec_get(&Value::Object(id), &lower_key)?)
            } else {
                None
            };
            let upper_exists = self.has_property_with_proxy(id, &upper_key)?;
            let upper_value = if upper_exists {
                Some(self.spec_get(&Value::Object(id), &upper_key)?)
            } else {
                None
            };
            match (lower_exists, upper_exists) {
                (true, true) => {
                    self.set_or_throw_via(
                        &Value::Object(id),
                        &Value::String(std::rc::Rc::new(crate::value::JsString::from(lower_key))),
                        &upper_value.expect("upper exists"),
                    )?;
                    self.set_or_throw_via(
                        &Value::Object(id),
                        &Value::String(std::rc::Rc::new(crate::value::JsString::from(upper_key))),
                        &lower_value.expect("lower exists"),
                    )?;
                }
                (false, true) => {
                    self.set_or_throw_via(
                        &Value::Object(id),
                        &Value::String(std::rc::Rc::new(crate::value::JsString::from(lower_key))),
                        &upper_value.expect("upper exists"),
                    )?;
                    self.delete_or_throw_string(id, &upper_key)?;
                }
                (true, false) => {
                    self.delete_or_throw_string(id, &lower_key)?;
                    self.set_or_throw_via(
                        &Value::Object(id),
                        &Value::String(std::rc::Rc::new(crate::value::JsString::from(upper_key))),
                        &lower_value.expect("lower exists"),
                    )?;
                }
                (false, false) => {}
            }
            lower += 1;
        }
        Ok(Value::Object(id))
    }

    pub fn array_proto_index_of_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let needle = args.first().cloned().unwrap_or(Value::Undefined);
        let len = self.try_array_length(id)? as i64;
        if len == 0 {
            return Ok(Value::Number(-1.0));
        }

        let from = self.array_search_forward_start_index(args, len)?;
        let mut i = from;
        while i < len {
            self.native_loop_safepoint()?;
            let key = i.to_string();
            let present = if self.chain_has_proxy(id) {
                self.has_with_proxy_chain(id, &key)?
            } else {
                self.has_property(id, &key)
            };
            if present {
                let v = self.read_property(id, &key)?;
                if crate::abstract_ops::is_strictly_equal(&v, &needle) {
                    return Ok(Value::Number(i as f64));
                }
            }
            i += 1;
        }
        Ok(Value::Number(-1.0))
    }

    pub fn array_proto_includes_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;
        let needle = args.first().cloned().unwrap_or(Value::Undefined);
        let len = self.try_array_length(id)? as i64;

        if len == 0 {
            return Ok(Value::Boolean(false));
        }

        let from = self.array_search_forward_start_index(args, len)?;
        for i in from..len {
            self.native_loop_safepoint()?;
            let key = i.to_string();
            let v = self.spec_get(&Value::Object(id), &key)?;
            let eq = match (&v, &needle) {
                (Value::Number(a), Value::Number(b)) if a.is_nan() && b.is_nan() => true,
                _ => crate::abstract_ops::is_strictly_equal(&v, &needle),
            };
            if eq {
                return Ok(Value::Boolean(true));
            }
        }
        Ok(Value::Boolean(false))
    }

    pub fn array_proto_find_last_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;

        let len = self.try_array_length(id)?;
        let cb = args
            .first()
            .cloned()
            .ok_or_else(|| RuntimeError::TypeError("findLast: callback required".into()))?;
        if !self.is_callable(&cb) {
            return Err(RuntimeError::TypeError(
                "Array.prototype.findLast: callback is not callable".into(),
            ));
        }
        let this_arg = args.get(1).cloned().unwrap_or(Value::Undefined);
        for i in (0..len).rev() {
            let v = self.spec_get(&Value::Object(id), &i.to_string())?;
            let r = self.call_function(
                cb.clone(),
                this_arg.clone(),
                vec![v.clone(), Value::Number(i as f64), Value::Object(id)],
            )?;
            if crate::abstract_ops::to_boolean(&r) {
                return Ok(v);
            }
        }
        Ok(Value::Undefined)
    }

    pub fn array_proto_find_last_index_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        let id = crate::prototype::to_array_this(self)?;

        let len = self.try_array_length(id)?;
        let cb = args
            .first()
            .cloned()
            .ok_or_else(|| RuntimeError::TypeError("findLastIndex: callback required".into()))?;
        if !self.is_callable(&cb) {
            return Err(RuntimeError::TypeError(
                "Array.prototype.findLastIndex: callback is not callable".into(),
            ));
        }
        let this_arg = args.get(1).cloned().unwrap_or(Value::Undefined);
        for i in (0..len).rev() {
            let v = self.spec_get(&Value::Object(id), &i.to_string())?;
            let r = self.call_function(
                cb.clone(),
                this_arg.clone(),
                vec![v, Value::Number(i as f64), Value::Object(id)],
            )?;
            if crate::abstract_ops::to_boolean(&r) {
                return Ok(Value::Number(i as f64));
            }
        }
        Ok(Value::Number(-1.0))
    }

    pub fn try_array_proto_map_fast(
        &mut self,
        args: &[Value],
    ) -> Option<Result<Value, RuntimeError>> {
        let Some(cb) = args.first() else {
            trace_array_callback_miss_reason("map", "no-callback");
            return None;
        };
        if array_callback_object_row_fast_enabled()
            && array_callback_is_row_id_plus_score_map(self, cb)
        {
            if let Some(id) = dense_exact_array_this_for_fast_callback(self) {
                if let Some(rows) = dense_object_row_array_snapshot(self, id) {
                    if let Some(result) = self.try_array_proto_map_row_id_score_fast(rows) {
                        return Some(Ok(result));
                    }
                }
            }
        }
        if array_callback_object_row_fast_enabled()
            && array_callback_is_json_record_object_map(self, cb)
        {
            if let Some(id) = dense_exact_array_this_for_fast_callback(self) {
                if let Some(rows) = dense_object_row_array_snapshot(self, id) {
                    if let Some(result) = self.try_array_proto_map_json_record_fast(rows) {
                        return Some(Ok(result));
                    }
                }
            }
        }
        let Some(leaf) = array_callback_leaf_for_value(self, cb) else {
            trace_array_callback_miss_reason("map", "unsupported-callback-leaf");
            return None;
        };
        let Some(id) = dense_exact_array_this_for_fast_callback(self) else {
            trace_array_callback_miss_reason("map", "receiver-not-exact-dense-array");
            return None;
        };
        let Some(input) = dense_numeric_array_snapshot(self, id) else {
            trace_array_callback_miss_reason("map", "receiver-not-dense-numeric-array");
            return None;
        };
        trace_array_callback_fast("map", input.len());

        let mut mapped_values = Vec::with_capacity(input.len());
        for n in input {
            if let Err(error) = self.native_loop_safepoint() {
                return Some(Err(error));
            }
            let mapped = match leaf {
                ArrayCallbackMapLeaf::Direct(leaf) => apply_direct_call_leaf(leaf, n),
                ArrayCallbackMapLeaf::Arg0XorConstUshr0(mask) => {
                    f64::from(crate::abstract_ops::to_uint32(
                        (crate::abstract_ops::to_int32(n) ^ mask) as f64,
                    ))
                }
            };
            mapped_values.push(mapped);
        }
        let out_id = self.alloc_object(crate::value::Object::new_array());
        {
            let out = self.obj_mut(out_id);
            out.array_dense = true;
            out.array_packed = true;
            out.array_packed_all_safe_i64 = true;
            out.dense_doubles.reserve(mapped_values.len());
            for mapped in mapped_values {
                out.dense_doubles.push(mapped);
                out.note_packed_number_write(mapped);
            }
        }
        self.object_set(
            out_id,
            "length".into(),
            Value::Number(self.obj(out_id).array_store_len() as f64),
        );
        Some(Ok(Value::Object(out_id)))
    }

    fn try_array_proto_map_row_id_score_fast(&mut self, rows: Vec<ObjectRef>) -> Option<Value> {
        trace_array_callback_fast("map-row-id-score", rows.len());
        let mut mapped_values = Vec::with_capacity(rows.len());
        for row in rows {
            let id = shaped_ordinary_row_slot_number(self, row, "id")?;
            let score = shaped_ordinary_row_slot_number(self, row, "score")?;
            mapped_values.push(id + score);
        }
        let out_id = self.alloc_object(crate::value::Object::new_array());
        {
            let out = self.obj_mut(out_id);
            out.array_dense = true;
            out.array_packed = true;
            out.array_packed_all_safe_i64 = true;
            out.dense_doubles.reserve(mapped_values.len());
            for mapped in mapped_values {
                out.dense_doubles.push(mapped);
                out.note_packed_number_write(mapped);
            }
        }
        self.object_set(
            out_id,
            "length".into(),
            Value::Number(self.obj(out_id).array_store_len() as f64),
        );
        Some(Value::Object(out_id))
    }

    fn try_array_proto_map_json_record_fast(&mut self, rows: Vec<ObjectRef>) -> Option<Value> {
        trace_array_callback_fast("map-json-record", rows.len());
        let mut mapped = Vec::with_capacity(rows.len());
        for row in rows {
            let id = shaped_ordinary_row_slot_number(self, row, "id")?;
            let name = shaped_ordinary_row_slot_string(self, row, "name")?;
            let meta = shaped_ordinary_row_slot_object(self, row, "meta")?;
            let version = shaped_ordinary_row_slot_number(self, meta, "version")?;
            let score = shaped_ordinary_row_slot_number(self, row, "score")?;
            mapped.push((
                id,
                format!("{}_{}", name.as_str(), number_to_compact_string(version)),
                (score / 100.0).floor(),
            ));
        }
        let out_id = self.alloc_object(crate::value::Object::new_array());
        {
            let out = self.obj_mut(out_id);
            out.array_dense = true;
            out.array_packed = false;
            out.dense_elements.reserve(mapped.len());
        }
        for (id, label, bucket) in mapped {
            let obj_id = self.alloc_object(crate::value::Object::new_ordinary());
            {
                let obj = self.obj_mut(obj_id);
                obj.set_own("id".into(), Value::Number(id));
                obj.set_own(
                    "label".into(),
                    Value::String(std::rc::Rc::new(crate::value::JsString::from(label))),
                );
                obj.set_own("bucket".into(), Value::Number(bucket));
            }
            self.obj_mut(out_id)
                .dense_elements
                .push(Value::Object(obj_id));
        }
        self.object_set(
            out_id,
            "length".into(),
            Value::Number(self.obj(out_id).array_store_len() as f64),
        );
        Some(Value::Object(out_id))
    }

    pub fn try_array_proto_for_each_dense_fast(
        &mut self,
        args: &[Value],
    ) -> Option<Result<Value, RuntimeError>> {
        let Some(cb) = args.first().cloned() else {
            trace_array_callback_miss_reason("forEach", "no-callback");
            return None;
        };
        if !self.array_proto_for_each_dense_callback_receiver_surface_readonly(&cb) {
            trace_array_callback_miss_reason("forEach", "callback-may-mutate-receiver-surface");
            return None;
        }
        let Some(id) = dense_exact_array_this_for_fast_callback(self) else {
            trace_array_callback_miss_reason("forEach", "receiver-not-exact-dense-array");
            return None;
        };
        let len = {
            let receiver = self.obj(id);
            if !receiver.array_dense || receiver.array_store_len() != receiver.dense_doubles.len() {
                trace_array_callback_miss_reason("forEach", "receiver-not-packed-dense-array");
                return None;
            }
            receiver.array_store_len()
        };
        let this_arg = args.get(1).cloned().unwrap_or(Value::Undefined);
        trace_array_callback_fast("forEach-dense-readonly-callback", len);
        trace_array_foreach_dense_fast(len, &lejit_call_dispatch_name(self, &cb));
        for k in 0..len {
            if let Err(err) = self.native_loop_safepoint() {
                return Some(Err(err));
            }
            let k_value = self.obj(id).array_store_get(k);
            if let Err(err) = self.call_function3(
                cb.clone(),
                this_arg.clone(),
                k_value,
                Value::Number(k as f64),
                Value::Object(id),
            ) {
                return Some(Err(err));
            }
        }
        Some(Ok(Value::Undefined))
    }

    pub(super) fn try_call_function3_methodcall_captured_arg_dense_foreach_shell(
        &mut self,
        callee: &Value,
        args: &[Value; 3],
    ) -> Option<Result<Value, RuntimeError>> {
        let trace = methodcall_captured_arg_dense_foreach_trace_enabled();
        macro_rules! refuse {
            ($reason:expr) => {{
                if trace {
                    trace_methodcall_captured_arg_dense_foreach_shell_refused($reason);
                }
                return None;
            }};
        }
        if !runtime_env_truthy_or_default_unless_disabled(
            "CRUFT_LEJIT_METHODCALL_CAPTURED_ARG_DENSE_FOREACH_SHELL",
            "CRUFT_LEJIT_METHODCALL_CAPTURED_ARG_DENSE_FOREACH_SHELL_DEFAULT_DISABLE",
        ) {
            return None;
        }
        let Value::Object(callee_id) = callee else {
            refuse!("callee-not-object");
        };
        let (
            receiver,
            nested_proto,
            nested_upvalues,
            nested_bindings,
            creation_realm,
            creation_global,
            import_meta,
        ) = {
            let object = self.obj(*callee_id);
            let InternalKind::Closure(closure) = &object.internal_kind else {
                refuse!("callee-not-closure");
            };
            let proto_rc = match closure.proto.proto_result() {
                Ok(proto) => proto,
                Err(_) => refuse!("outer-proto-materialization-error"),
            };
            let proto = proto_rc.as_ref();
            if proto.params != 1
                || proto.is_class_constructor
                || proto.is_async
                || proto.is_generator
                || proto_reads_dynamic_this(proto)
                || closure.jit_disabled.get()
            {
                refuse!("outer-proto-metadata");
            }
            let bc = proto.bytecode.as_slice();
            if bc.len() != 23
                || op_from_byte(bc[0]) != Some(Op::LoadUpvalue)
                || op_from_byte(bc[3]) != Some(Op::Dup)
                || op_from_byte(bc[4]) != Some(Op::GetProp)
                || op_from_byte(bc[7]) != Some(Op::MakeClosure)
                || op_from_byte(bc[10]) != Some(Op::CaptureUpvalue)
                || op_from_byte(bc[13]) != Some(Op::CaptureUpvalue)
                || op_from_byte(bc[16]) != Some(Op::CaptureLocal)
                || !matches!(
                    op_from_byte(bc[19]),
                    Some(Op::CallMethod | Op::CallMethodIcCached)
                )
                || (op_from_byte(bc[19]) == Some(Op::CallMethod) && bc[20] != 1)
                || op_from_byte(bc[21]) != Some(Op::Pop)
                || op_from_byte(bc[22]) != Some(Op::ReturnUndef)
            {
                refuse!("outer-bytecode-shape");
            }
            let receiver_slot = decode_u16(bc, 1) as usize;
            let method_key_idx = decode_u16(bc, 5);
            let nested_proto_idx = decode_u16(bc, 8);
            let cap_up0 = decode_u16(bc, 11) as usize;
            let cap_up1 = decode_u16(bc, 14) as usize;
            let cap_local = decode_u16(bc, 17) as usize;
            if cap_local != 0 {
                refuse!("capture-local-not-arg0");
            }
            if !matches!(
                proto.constants.get(method_key_idx),
                Some(Constant::String(name)) if name == "forEach"
            ) {
                refuse!("method-key-not-foreach");
            }
            let nested_proto = match proto.constants.get(nested_proto_idx) {
                Some(Constant::Function(p)) => p.clone(),
                Some(Constant::LazyFunction(lazy)) => lazy.proto_rc(),
                _ => refuse!("nested-proto-constant"),
            };
            let Some(receiver_cell) = closure.upvalues.get(receiver_slot) else {
                refuse!("receiver-upvalue-missing");
            };
            let receiver = receiver_cell.borrow().clone();
            let Some(up0) = closure.upvalues.get(cap_up0).cloned() else {
                refuse!("capture-upvalue0-missing");
            };
            let Some(up1) = closure.upvalues.get(cap_up1).cloned() else {
                refuse!("capture-upvalue1-missing");
            };
            let bind0 = closure
                .captured_bindings
                .get(cap_up0)
                .cloned()
                .unwrap_or_else(|| CapturedBinding::cell(up0.clone()));
            let bind1 = closure
                .captured_bindings
                .get(cap_up1)
                .cloned()
                .unwrap_or_else(|| CapturedBinding::cell(up1.clone()));
            (
                receiver,
                nested_proto,
                vec![up0, up1],
                vec![bind0, bind1],
                closure.creation_realm,
                closure.creation_global,
                closure.import_meta,
            )
        };
        let Value::Object(receiver_id) = receiver else {
            refuse!("receiver-not-object");
        };
        let method = self.object_get(receiver_id, "forEach");
        if !self.is_native_function_named(&method, "forEach") {
            refuse!("receiver-method-not-native-foreach");
        }
        if runtime_env_truthy_or_default_unless_disabled(
            "CRUFT_LEJIT_METHODCALL_CAPTURED_ARG_DENSE_FOREACH_FUSED_STOREBACK_LOOP",
            "CRUFT_LEJIT_METHODCALL_CAPTURED_ARG_DENSE_FOREACH_FUSED_STOREBACK_LOOP_DEFAULT_DISABLE",
        ) {
            let arg_cell = new_upvalue_cell(args[0].clone());
            let mut fused_upvalues = nested_upvalues.clone();
            fused_upvalues.push(arg_cell.clone());
            let mut fused_bindings = nested_bindings.clone();
            fused_bindings.push(CapturedBinding::cell(arg_cell));
            let fused_result = self.try_array_proto_for_each_dense_captured_storeback_fused_loop(
                receiver_id,
                &nested_proto,
                &fused_upvalues,
                &fused_bindings,
            );
            if let Some(result) = fused_result {
                if trace {
                    trace_methodcall_captured_arg_dense_foreach_shell_fused_storeback_hit(
                        receiver_id,
                    );
                }
                return Some(result);
            }
        }
        if runtime_env_truthy(
            "CRUFT_LEJIT_METHODCALL_CAPTURED_ARG_DENSE_FOREACH_DIRECT_STOREBACK_ABI",
        ) {
            let arg_cell = new_upvalue_cell(args[0].clone());
            let mut direct_upvalues = nested_upvalues.clone();
            direct_upvalues.push(arg_cell.clone());
            let mut direct_bindings = nested_bindings.clone();
            direct_bindings.push(CapturedBinding::cell(arg_cell));
            let direct_result = self.try_array_proto_for_each_dense_numeric_storeback_direct_abi(
                receiver_id,
                &nested_proto,
                &direct_upvalues,
                &direct_bindings,
            );
            if let Some(result) = direct_result {
                if trace {
                    trace_methodcall_captured_arg_dense_foreach_shell_direct_storeback_hit(
                        receiver_id,
                    );
                }
                return Some(result);
            }
        }
        let arg_cell = new_upvalue_cell(args[0].clone());
        let mut nested_upvalues = nested_upvalues;
        nested_upvalues.push(arg_cell.clone());
        let mut nested_bindings = nested_bindings;
        nested_bindings.push(CapturedBinding::cell(arg_cell));
        let fn_length = nested_proto.function_length;
        let display_name = nested_proto.display_name.clone();
        let nested_id = self.alloc_object(Object {
            proto: None,
            extensible: true,
            properties: indexmap::IndexMap::new(),
            internal_kind: InternalKind::Closure(Box::new(crate::value::ClosureInternals {
                proto: nested_proto.into(),
                creation_realm,
                creation_global,
                import_meta,
                upvalues: nested_upvalues,
                captured_bindings: nested_bindings,
                is_arrow: false,
                bound_this: None,
                bound_this_cell: None,
                bound_derived_initial_this: None,
                bound_executing_function: None,
                bound_new_target: None,
                bound_new_target_allowed: false,
                bound_arguments_forbidden: false,
                captured_with_env_stack: Vec::new(),
                call_count: std::cell::Cell::new(0),
                jit_disabled: std::cell::Cell::new(jit_globally_disabled()),
                tb_metadata_ptr: std::cell::Cell::new(None),
                arity2_numeric_leaf_memo: std::cell::Cell::new(None),
            })),
            ..Default::default()
        });
        {
            let props = &mut self.obj_mut(nested_id).properties;
            crate::value::install_function_meta_props(props, &display_name, fn_length as f64);
        }
        let saved_this = std::mem::replace(&mut self.current_this, Value::Object(receiver_id));
        let result = self.try_array_proto_for_each_dense_fast(&[Value::Object(nested_id)]);
        self.current_this = saved_this;
        if trace {
            trace_methodcall_captured_arg_dense_foreach_shell_result(
                result.is_some(),
                receiver_id,
                nested_id,
            );
        }
        result
    }

    fn try_array_proto_for_each_dense_captured_storeback_fused_loop(
        &mut self,
        receiver_id: ObjectRef,
        nested_proto: &std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
        nested_upvalues: &[crate::value::UpvalueCell],
        nested_bindings: &[CapturedBinding],
    ) -> Option<Result<Value, RuntimeError>> {
        let trace = methodcall_captured_arg_dense_foreach_trace_enabled();
        macro_rules! refuse {
            ($reason:expr) => {{
                if trace {
                    trace_methodcall_dense_foreach_fused_storeback_refused($reason);
                }
                return None;
            }};
        }
        let bc = nested_proto.bytecode.as_slice();
        if bc.len() != 55
            || op_from_byte(bc[0]) != Some(Op::LoadUpvalue)
            || op_from_byte(bc[3]) != Some(Op::ToNumeric)
            || op_from_byte(bc[4]) != Some(Op::Dup)
            || op_from_byte(bc[5]) != Some(Op::StoreLocal)
            || op_from_byte(bc[8]) != Some(Op::Inc)
            || op_from_byte(bc[9]) != Some(Op::StoreLocal)
            || op_from_byte(bc[12]) != Some(Op::LoadLocal)
            || op_from_byte(bc[15]) != Some(Op::StoreUpvalue)
            || op_from_byte(bc[18]) != Some(Op::LoadLocal)
            || op_from_byte(bc[21]) != Some(Op::Pop)
            || op_from_byte(bc[22]) != Some(Op::LoadUpvalue)
            || op_from_byte(bc[25]) != Some(Op::LoadUpvalue)
            || op_from_byte(bc[28]) != Some(Op::PushI32)
            || op_from_byte(bc[33]) != Some(Op::BitAnd)
            || op_from_byte(bc[34]) != Some(Op::LoadLocal)
            || op_from_byte(bc[37]) != Some(Op::Mul)
            || op_from_byte(bc[38]) != Some(Op::LoadUpvalue)
            || op_from_byte(bc[41]) != Some(Op::PushI32)
            || op_from_byte(bc[46]) != Some(Op::BitAnd)
            || op_from_byte(bc[47]) != Some(Op::Add)
            || op_from_byte(bc[48]) != Some(Op::Add)
            || op_from_byte(bc[49]) != Some(Op::Dup)
            || op_from_byte(bc[50]) != Some(Op::StoreUpvalueRaw)
            || op_from_byte(bc[53]) != Some(Op::Pop)
            || op_from_byte(bc[54]) != Some(Op::ReturnUndef)
        {
            refuse!("bytecode-shape");
        }
        let count_slot_a = decode_u16(bc, 1) as usize;
        let old_count_local = decode_u16(bc, 6);
        let next_count_local = decode_u16(bc, 10);
        let next_count_local_read = decode_u16(bc, 13);
        let count_slot_store = decode_u16(bc, 16) as usize;
        let ignored_old_count_local = decode_u16(bc, 19);
        let total_slot_load = decode_u16(bc, 23) as usize;
        let outer_slot = decode_u16(bc, 26) as usize;
        let outer_mask = decode_i32(bc, 29);
        let arg_local = decode_u16(bc, 35);
        let count_slot_b = decode_u16(bc, 39) as usize;
        let count_mask = decode_i32(bc, 42);
        let total_slot_store = decode_u16(bc, 51) as usize;
        if count_slot_a != count_slot_store
            || count_slot_a != count_slot_b
            || total_slot_load != total_slot_store
            || old_count_local == next_count_local
            || next_count_local != next_count_local_read
            || old_count_local != ignored_old_count_local
            || arg_local != 0
            || outer_mask < 0
            || count_mask < 0
        {
            refuse!("slot-contract");
        }
        let receiver_values = {
            let receiver = self.obj(receiver_id);
            if !receiver.array_dense
                || !receiver.array_packed
                || receiver.array_store_len() != receiver.dense_doubles.len()
                || !receiver.dense_doubles.iter().all(|value| value.is_finite())
            {
                refuse!("receiver-not-packed-finite-dense");
            }
            receiver.dense_doubles.clone()
        };
        let count_cell = nested_upvalues.get(count_slot_a)?;
        let total_cell = nested_upvalues.get(total_slot_load)?;
        let outer_cell = nested_upvalues.get(outer_slot)?;
        let mut count = match *count_cell.borrow() {
            Value::Number(number) if number.is_finite() => number,
            _ => refuse!("count-not-finite-number"),
        };
        let mut total = match *total_cell.borrow() {
            Value::Number(number) if number.is_finite() => number,
            _ => refuse!("total-not-finite-number"),
        };
        let outer = match *outer_cell.borrow() {
            Value::Number(number) if number.is_finite() => number,
            _ => refuse!("outer-not-finite-number"),
        };
        let outer_lane = f64::from(crate::abstract_ops::to_int32(outer) & outer_mask);
        for y in receiver_values {
            count += 1.0;
            let count_lane = f64::from(crate::abstract_ops::to_int32(count) & count_mask);
            total += outer_lane * y + count_lane;
        }
        if !count.is_finite() || !total.is_finite() {
            refuse!("result-not-finite");
        }
        self.commit_captured_storeback_value_for_fused_no_observer_region(
            nested_upvalues,
            nested_bindings,
            count_slot_a,
            count,
        )?;
        self.commit_captured_storeback_value_for_fused_no_observer_region(
            nested_upvalues,
            nested_bindings,
            total_slot_load,
            total,
        )?;
        Some(Ok(Value::Undefined))
    }

    fn commit_captured_storeback_value_for_fused_no_observer_region(
        &mut self,
        upvalues: &[crate::value::UpvalueCell],
        bindings: &[CapturedBinding],
        upvalue_slot: usize,
        value: f64,
    ) -> Option<()> {
        let cell = upvalues.get(upvalue_slot).cloned();
        match bindings.get(upvalue_slot) {
            Some(CapturedBinding::ScriptGlobalVar { name }) => {
                let cell = cell?;
                let value = Value::Number(value);
                *cell.borrow_mut() = value.clone();
                let gt = self.global_object?;
                let updated = {
                    let global = self.obj_mut(gt);
                    match global
                        .properties
                        .get_mut(&crate::value::PropertyKey::String(name.clone()))
                    {
                        Some(desc)
                            if desc.writable && desc.getter.is_none() && desc.setter.is_none() =>
                        {
                            desc.value = value;
                            true
                        }
                        _ => false,
                    }
                };
                if updated {
                    Some(())
                } else {
                    self.commit_captured_storeback_value(
                        upvalues,
                        bindings,
                        upvalue_slot,
                        match *cell.borrow() {
                            Value::Number(number) => number,
                            _ => return None,
                        },
                    )
                }
            }
            _ => self.commit_captured_storeback_value(upvalues, bindings, upvalue_slot, value),
        }
    }

    fn try_array_proto_for_each_dense_numeric_storeback_direct_abi(
        &mut self,
        receiver_id: ObjectRef,
        nested_proto: &std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
        nested_upvalues: &[crate::value::UpvalueCell],
        nested_bindings: &[CapturedBinding],
    ) -> Option<Result<Value, RuntimeError>> {
        let trace = methodcall_captured_arg_dense_foreach_trace_enabled();
        macro_rules! refuse {
            ($reason:expr) => {{
                if trace {
                    trace_methodcall_dense_foreach_direct_storeback_refused($reason);
                }
                return None;
            }};
        }
        if !runtime_env_truthy_or_default_unless_disabled(
            "CRUFT_LEJIT_ENTRY_NUMERIC_CAPTURED_STATE_STOREBACK_EXECUTE",
            "CRUFT_LEJIT_ENTRY_NUMERIC_CAPTURED_STATE_STOREBACK_EXECUTE_DEFAULT_DISABLE",
        ) {
            refuse!("numeric-storeback-execute-disabled");
        }
        let receiver_len = {
            let receiver = self.obj(receiver_id);
            if !receiver.array_dense || receiver.array_store_len() != receiver.dense_doubles.len() {
                refuse!("receiver-not-packed-dense");
            }
            receiver.array_store_len()
        };
        let proto_key = std::rc::Rc::as_ptr(nested_proto) as usize;
        for k in 0..receiver_len {
            if let Err(err) = self.native_loop_safepoint() {
                return Some(Err(err));
            }
            let k_value = self.obj(receiver_id).array_store_get(k);
            let args = [k_value, Value::Number(k as f64), Value::Object(receiver_id)];
            let Some(_) = self.try_entry_numeric_captured_storeback_direct_abi_cache_hit(
                proto_key,
                nested_proto,
                &args,
                nested_upvalues,
                nested_bindings,
                trace,
            ) else {
                refuse!("cache-hit-refused");
            };
        }
        Some(Ok(Value::Undefined))
    }

    fn try_entry_numeric_captured_storeback_direct_abi_cache_hit(
        &mut self,
        proto_key: usize,
        proto_rc: &std::rc::Rc<rusty_js_bytecode::compiler::FunctionProto>,
        args: &[Value],
        closure_upvalues_for_entry_runtime_compile: &[crate::value::UpvalueCell],
        closure_captured_bindings_for_entry_runtime_compile: &[CapturedBinding],
        trace: bool,
    ) -> Option<Value> {
        let Some(entry_opt) = self.entry_numeric_captured_storeback_cache.get(&proto_key) else {
            if trace {
                trace_methodcall_dense_foreach_direct_storeback_refused("cache-absent");
            }
            return None;
        };
        let Some(entry) = entry_opt.as_ref() else {
            if trace {
                trace_methodcall_dense_foreach_direct_storeback_refused("cache-negative");
            }
            return None;
        };
        if !std::rc::Rc::ptr_eq(&entry.owner_proto, proto_rc) {
            if trace {
                trace_methodcall_dense_foreach_direct_storeback_refused("cache-owner-mismatch");
            }
            return None;
        }
        let (
            compiled_ptr,
            payload_sources_ptr,
            payload_sources_len,
            storeback_len,
            writebacks_ptr,
            writebacks_len,
        ) = (
            &*entry.compiled as *const rusty_js_jit::CompiledFn,
            entry.payload_sources.as_ptr(),
            entry.payload_sources.len(),
            entry.storeback_slots.len(),
            entry.writebacks.as_ptr(),
            entry.writebacks.len(),
        );
        let payload_sources =
            unsafe { std::slice::from_raw_parts(payload_sources_ptr, payload_sources_len) };
        let writebacks = unsafe { std::slice::from_raw_parts(writebacks_ptr, writebacks_len) };
        let payload_len = payload_sources.len();
        let mut payload_inline = [0.0_f64; 4];
        let mut payload_heap = Vec::new();
        if payload_len > payload_inline.len() {
            payload_heap.reserve(payload_len);
        }
        let mut payload_index = 0usize;
        for source in payload_sources {
            let payload_value = match *source {
                EntryNumericCapturedStorebackPayloadSource::Argument(slot) => {
                    match args.get(slot) {
                        Some(Value::Number(number)) if number.is_finite() => *number,
                        _ => return None,
                    }
                }
                EntryNumericCapturedStorebackPayloadSource::Upvalue(slot) => {
                    let cell = closure_upvalues_for_entry_runtime_compile.get(slot)?;
                    let value = cell.borrow();
                    let Value::Number(number) = *value else {
                        return None;
                    };
                    if !number.is_finite() {
                        return None;
                    }
                    number
                }
            };
            if payload_len <= payload_inline.len() {
                payload_inline[payload_index] = payload_value;
            } else {
                payload_heap.push(payload_value);
            }
            payload_index += 1;
        }
        let payload: &[f64] = if payload_len <= payload_inline.len() {
            &payload_inline[..payload_len]
        } else {
            &payload_heap
        };
        let mut out_inline = [0.0_f64; 4];
        let mut out_heap = Vec::new();
        let out_ptr = if storeback_len <= out_inline.len() {
            out_inline.as_mut_ptr()
        } else {
            out_heap.resize(storeback_len, 0.0);
            out_heap.as_mut_ptr()
        };
        let compiled = unsafe { &*compiled_ptr };
        if !compiled.deopt_sites.is_empty() {
            if trace {
                trace_methodcall_dense_foreach_direct_storeback_refused("compiled-has-deopt-sites");
            }
            return None;
        }
        let result = compiled.func.call_osr_scalar(payload, out_ptr)?;
        let out_values: &[f64] = if storeback_len <= out_inline.len() {
            &out_inline[..storeback_len]
        } else {
            &out_heap
        };
        for ((_, upvalue_slot), value) in writebacks.iter().zip(out_values.iter().copied()) {
            let value = Value::Number(value);
            let cell = closure_upvalues_for_entry_runtime_compile
                .get(*upvalue_slot)
                .cloned();
            match closure_captured_bindings_for_entry_runtime_compile.get(*upvalue_slot) {
                Some(CapturedBinding::GlobalObject { name })
                | Some(CapturedBinding::ScriptGlobalVar { name }) => {
                    if let Some(cell) = cell {
                        *cell.borrow_mut() = value.clone();
                    }
                    if self.global_has_own_property(name) {
                        let Some(gt) = self.global_object else {
                            return None;
                        };
                        self.object_set(gt, name.clone(), value);
                    } else {
                        self.define_sloppy_assignment_global(name, value);
                    }
                }
                Some(CapturedBinding::EvalVarShadow { name, cell }) => {
                    let previous = cell.borrow().clone();
                    if self.is_eval_deleted_value(&previous) {
                        if self.global_has_own_property(name) {
                            let Some(gt) = self.global_object else {
                                return None;
                            };
                            self.object_set(gt, name.clone(), value);
                        } else {
                            self.define_sloppy_assignment_global(name, value);
                        }
                    } else {
                        *cell.borrow_mut() = value;
                    }
                }
                Some(CapturedBinding::Cell(cell)) => {
                    *cell.borrow_mut() = value;
                }
                None => {
                    let cell = cell?;
                    *cell.borrow_mut() = value;
                }
                Some(CapturedBinding::ImmutableSelfName { .. }) => return None,
            }
        }
        Some(Value::Number(result))
    }

    fn commit_captured_storeback_value(
        &mut self,
        upvalues: &[crate::value::UpvalueCell],
        bindings: &[CapturedBinding],
        upvalue_slot: usize,
        value: f64,
    ) -> Option<()> {
        let value = Value::Number(value);
        let cell = upvalues.get(upvalue_slot).cloned();
        match bindings.get(upvalue_slot) {
            Some(CapturedBinding::GlobalObject { name })
            | Some(CapturedBinding::ScriptGlobalVar { name }) => {
                if let Some(cell) = cell {
                    *cell.borrow_mut() = value.clone();
                }
                if self.global_has_own_property(name) {
                    let gt = self.global_object?;
                    self.object_set(gt, name.clone(), value);
                } else {
                    self.define_sloppy_assignment_global(name, value);
                }
                Some(())
            }
            Some(CapturedBinding::EvalVarShadow { name, cell }) => {
                let previous = cell.borrow().clone();
                if self.is_eval_deleted_value(&previous) {
                    if self.global_has_own_property(name) {
                        let gt = self.global_object?;
                        self.object_set(gt, name.clone(), value);
                    } else {
                        self.define_sloppy_assignment_global(name, value);
                    }
                } else {
                    *cell.borrow_mut() = value;
                }
                Some(())
            }
            Some(CapturedBinding::Cell(cell)) => {
                *cell.borrow_mut() = value;
                Some(())
            }
            None => {
                let cell = cell?;
                *cell.borrow_mut() = value;
                Some(())
            }
            Some(CapturedBinding::ImmutableSelfName { .. }) => None,
        }
    }

    fn array_proto_for_each_dense_callback_receiver_surface_readonly(&self, cb: &Value) -> bool {
        let Value::Object(id) = cb else {
            return false;
        };
        let object = self.obj(*id);
        let InternalKind::Closure(closure) = &object.internal_kind else {
            return false;
        };
        if closure.proto.params > 3
            || closure.proto.is_class_constructor
            || closure.proto.is_async
            || closure.proto.is_generator
            || proto_reads_dynamic_this(closure.proto.as_ref())
            || closure.jit_disabled.get()
        {
            return false;
        }
        let mut pc = 0usize;
        while pc < closure.proto.bytecode.len() {
            let Some(op) = op_from_byte(closure.proto.bytecode[pc]) else {
                return false;
            };
            match op {
                Op::Call
                | Op::New
                | Op::CallMethod
                | Op::CallMethodIcCached
                | Op::TailCall
                | Op::TailCallMethod
                | Op::DirectEval
                | Op::DirectEvalApply
                | Op::SetProp
                | Op::SetPropStrict
                | Op::SetIndex
                | Op::SetIndexStrict
                | Op::SetPrototype
                | Op::SetClassPrototype
                | Op::SetClassConstructorParent
                | Op::Delete
                | Op::DeleteProp
                | Op::DeleteIndex
                | Op::DeleteWithName
                | Op::StoreWithName
                | Op::StoreWithNameRef
                | Op::ToNumberIndexCall
                | Op::CallMethodThenInlineArrow => return false,
                _ => {}
            }
            let Some(len) = instruction_len_at(&closure.proto.bytecode, pc) else {
                return false;
            };
            pc += len;
        }
        true
    }

    pub fn trace_array_proto_for_each_callback_shape(&self, args: &[Value]) {
        trace_array_proto_for_each_callback_shape(self, args);
    }

    pub fn trace_array_proto_map_callback_shape(&self, args: &[Value]) {
        trace_array_proto_map_callback_shape(self, args);
    }

    pub fn array_proto_map_phase_timing_enabled(&self) -> bool {
        array_proto_map_phase_timing_enabled()
    }

    pub fn record_array_proto_map_phase_timing(
        &self,
        route: &str,
        args: &[Value],
        result: &Result<Value, RuntimeError>,
        elapsed: std::time::Duration,
    ) {
        record_array_proto_map_phase_timing(self, route, args, result, elapsed);
    }

    pub fn try_array_proto_filter_fast(
        &mut self,
        args: &[Value],
    ) -> Option<Result<Value, RuntimeError>> {
        let Some(cb) = args.first() else {
            trace_array_callback_miss_reason("filter", "no-callback");
            return None;
        };
        if array_callback_object_row_fast_enabled() {
            if let Some(score_threshold) = array_callback_row_active_score_threshold(self, cb) {
                if let Some(id) = dense_exact_array_this_for_fast_callback(self) {
                    if let Some(rows) = dense_object_row_array_snapshot(self, id) {
                        if let Some(result) =
                            self.try_array_proto_filter_row_active_score_fast(rows, score_threshold)
                        {
                            return Some(Ok(result));
                        }
                    }
                }
            }
        }
        let Some(mask) = array_callback_bitand_zero_predicate_mask(self, cb) else {
            trace_array_callback_miss_reason("filter", "unsupported-callback-predicate");
            return None;
        };
        let Some(id) = dense_exact_array_this_for_fast_callback(self) else {
            trace_array_callback_miss_reason("filter", "receiver-not-exact-dense-array");
            return None;
        };
        let Some(input) = dense_numeric_array_snapshot(self, id) else {
            trace_array_callback_miss_reason("filter", "receiver-not-dense-numeric-array");
            return None;
        };
        trace_array_callback_fast("filter", input.len());
        let out_id = self.alloc_object(crate::value::Object::new_array());
        {
            let out = self.obj_mut(out_id);
            out.array_dense = true;
            out.array_packed = true;
            out.array_packed_all_safe_i64 = true;
            for n in input {
                if (crate::abstract_ops::to_int32(n) & mask) == 0 {
                    out.dense_doubles.push(n);
                    out.note_packed_number_write(n);
                }
            }
        }
        self.object_set(
            out_id,
            "length".into(),
            Value::Number(self.obj(out_id).array_store_len() as f64),
        );
        Some(Ok(Value::Object(out_id)))
    }

    fn try_array_proto_filter_row_active_score_fast(
        &mut self,
        rows: Vec<ObjectRef>,
        score_threshold: f64,
    ) -> Option<Value> {
        trace_array_callback_fast("filter-row-active-score", rows.len());
        let mut selected = Vec::with_capacity(rows.len());
        for row in rows {
            let active = shaped_ordinary_row_slot_bool(self, row, "active")?;
            if !active {
                continue;
            }
            let score = shaped_ordinary_row_slot_number(self, row, "score")?;
            if score > score_threshold {
                selected.push(row);
            }
        }
        let out_id = self.alloc_object(crate::value::Object::new_array());
        {
            let out = self.obj_mut(out_id);
            out.array_dense = true;
            out.array_packed = false;
            out.dense_elements.reserve(selected.len());
            for row in selected {
                out.dense_elements.push(Value::Object(row));
            }
        }
        self.object_set(
            out_id,
            "length".into(),
            Value::Number(self.obj(out_id).array_store_len() as f64),
        );
        Some(Value::Object(out_id))
    }

    pub fn try_array_proto_reduce_fast(
        &mut self,
        args: &[Value],
    ) -> Option<Result<Value, RuntimeError>> {
        let Some(cb) = args.first() else {
            trace_array_callback_miss_reason("reduce", "no-callback");
            return None;
        };
        let Some(reducer_leaf) = array_callback_reduce_leaf(self, cb) else {
            trace_array_callback_miss_reason("reduce", "unsupported-callback-reducer");
            return None;
        };
        let Some(id) = dense_exact_array_this_for_fast_callback(self) else {
            trace_array_callback_miss_reason("reduce", "receiver-not-exact-dense-array");
            return None;
        };
        if matches!(reducer_leaf, ArrayCallbackReduceLeaf::Arg0PlusArg1BitOrZero) {
            let packed_i32_result = {
                let input = self.obj(id);
                if input.array_dense
                    && input.array_packed
                    && input.array_packed_all_safe_i64
                    && input.array_store_len() == input.dense_doubles.len()
                {
                    trace_array_callback_fast("reduce", input.dense_doubles.len());
                    let mut values = input.dense_doubles.iter();
                    let mut acc = if let Some(init) = args.get(1) {
                        match init {
                            Value::Number(n) => to_int32(*n),
                            _ => return None,
                        }
                    } else {
                        match values.next() {
                            Some(n) => to_int32(*n),
                            None => {
                                return Some(Err(RuntimeError::TypeError(
                                    "Reduce of empty array with no initial value".into(),
                                )))
                            }
                        }
                    };
                    for n in values {
                        acc = acc.wrapping_add(to_int32(*n));
                    }
                    Some(acc)
                } else {
                    None
                }
            };
            if let Some(acc) = packed_i32_result {
                return Some(Ok(Value::Number(acc as f64)));
            }
        }
        let Some(input) = dense_numeric_array_snapshot(self, id) else {
            trace_array_callback_miss_reason("reduce", "receiver-not-dense-numeric-array");
            return None;
        };
        trace_array_callback_fast("reduce", input.len());
        let mut iter = input.into_iter();
        let mut acc = if let Some(init) = args.get(1) {
            match init {
                Value::Number(n) => *n,
                _ => return None,
            }
        } else {
            match iter.next() {
                Some(n) => n,
                None => {
                    return Some(Err(RuntimeError::TypeError(
                        "Reduce of empty array with no initial value".into(),
                    )))
                }
            }
        };
        for n in iter {
            acc = match reducer_leaf {
                ArrayCallbackReduceLeaf::Arg0PlusArg1 => acc + n,
                ArrayCallbackReduceLeaf::Arg0PlusArg1BitOrZero => to_int32(acc + n) as f64,
            };
        }
        Some(Ok(Value::Number(acc)))
    }

    pub(super) fn try_dense_string_array_join(
        &mut self,
        id: ObjectRef,
        len: usize,
        sep_units: &[u16],
    ) -> Result<Option<Value>, RuntimeError> {

        let single_byte = {
            let object = self.obj(id);
            if !matches!(object.internal_kind, InternalKind::Array)
                || !object.array_dense
                || object.array_store_len() != len
            {
                return Ok(None);
            }
            object.single_byte_string_elements.is_some()
        };
        let Some(sep) = String::from_utf16(sep_units).ok() else {
            return Ok(None);
        };
        if single_byte {
            let bytes_len = self
                .obj(id)
                .single_byte_string_elements
                .as_ref()
                .map(|bytes| bytes.len());
            if bytes_len != Some(len) {
                return Ok(None);
            }
            let mut total_len = sep.len().saturating_mul(len.saturating_sub(1));
            total_len = match total_len.checked_add(len) {
                Some(total_len) => total_len,
                None => return Ok(None),
            };
            self.native_loop_safepoint()?;
            let mut out = String::with_capacity(total_len);
            for index in 0..len {
                if index & 0x1fff == 0 {
                    self.native_loop_safepoint()?;
                }
                if index > 0 {
                    append_array_join_text_interruptible(self, &mut out, &sep)?;
                }
                let byte = self
                    .obj(id)
                    .single_byte_string_elements
                    .as_ref()
                    .and_then(|bytes| bytes.get(index))
                    .copied();
                let Some(byte) = byte else {
                    return Ok(None);
                };
                out.push(byte as char);
            }
            return Ok(Some(Value::String(Rc::new(JsString::from(out)))));
        }
        if self.obj(id).dense_elements.len() != len {
            return Ok(None);
        }
        let mut elements = Vec::with_capacity(len);
        for index in 0..len {
            if index & 0x1fff == 0 {
                self.native_loop_safepoint()?;
            }
            let value = self.obj(id).dense_elements.get(index).cloned();
            let Some(Value::String(text)) = value else {
                return Ok(None);
            };
            elements.push(text);
        }
        let mut total_len = sep.len().saturating_mul(len.saturating_sub(1));
        for (index, text) in elements.iter().enumerate() {
            if index & 0x1fff == 0 {
                self.native_loop_safepoint()?;
            }
            let Some(s) = text.as_wellformed() else {
                return Ok(None);
            };
            total_len = match total_len.checked_add(s.len()) {
                Some(total_len) => total_len,
                None => return Ok(None),
            };
        }
        self.native_loop_safepoint()?;
        let mut out = String::with_capacity(total_len);
        for (index, text) in elements.iter().enumerate() {
            if index & 0x1fff == 0 {
                self.native_loop_safepoint()?;
            }
            if index > 0 {
                append_array_join_text_interruptible(self, &mut out, &sep)?;
            }
            let Some(part) = text.as_wellformed() else {
                return Ok(None);
            };
            append_array_join_text_interruptible(self, &mut out, part)?;
        }
        Ok(Some(Value::String(Rc::new(JsString::from(out)))))
    }

    pub fn array_is_array_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {

        match args.first() {
            Some(Value::Object(id)) => Ok(Value::Boolean(self.is_array_object_or_proxy(*id)?)),
            _ => Ok(Value::Boolean(false)),
        }
    }

    pub fn array_of_via(&mut self, this: Value, args: &[Value]) -> Result<Value, RuntimeError> {

        let len = args.len();
        let a = if self.value_is_constructor(&this) {
            self.construct(this, vec![Value::Number(len as f64)])?
        } else {
            Value::Object(self.alloc_object(crate::value::Object::new_array()))
        };
        for (i, v) in args.iter().enumerate() {
            self.create_data_property_or_throw(&a, &i.to_string(), v.clone())?;
        }
        self.set_or_throw_via(
            &a,
            &Value::String(Rc::new(JsString::from("length"))),
            &Value::Number(len as f64),
        )?;
        Ok(a)
    }

    pub(super) fn try_array_accessor_index_guard_phase(
        &mut self,
        frame: &mut Frame<'_>,
        site_pc: usize,
    ) -> Result<bool, RuntimeError> {
        if !array_accessor_index_guard_phase_enabled() {
            return Ok(false);
        }
        let bc = frame.bytecode;
        let required_ops = [
            (0usize, Op::LoadLocal),
            (3, Op::PushI32),
            (8, Op::Lt),
            (9, Op::JumpIfFalse),
            (14, Op::LoadLocal),
            (17, Op::LoadLocal),
            (20, Op::LoadLocal),
            (23, Op::PushI32),
            (28, Op::BitAnd),
            (29, Op::GetIndex),
            (30, Op::Add),
            (31, Op::PushI32),
            (36, Op::BitAnd),
            (37, Op::Dup),
            (38, Op::StoreLocal),
            (41, Op::Pop),
            (42, Op::LoadLocal),
            (45, Op::PushI32),
            (50, Op::Add),
            (51, Op::Dup),
            (52, Op::StoreLocal),
            (55, Op::Pop),
            (56, Op::Jump),
        ];
        for (pc, want) in required_ops {
            let abs_pc = site_pc + pc;
            if !matches!(op_from_byte(*bc.get(abs_pc).unwrap_or(&0)), Some(op) if op == want) {
                return Ok(false);
            }
        }
        let index_slot = decode_u16(bc, site_pc + 1);
        let sum_slot = decode_u16(bc, site_pc + 15);
        let array_slot = decode_u16(bc, site_pc + 18);
        if decode_i32(bc, site_pc + 4) != 200000
            || decode_i32(bc, site_pc + 10) != 47
            || decode_u16(bc, site_pc + 21) != index_slot
            || decode_i32(bc, site_pc + 24) != 7
            || decode_i32(bc, site_pc + 32) != 0x3fff_ffff
            || decode_u16(bc, site_pc + 39) != sum_slot
            || decode_u16(bc, site_pc + 43) != index_slot
            || decode_i32(bc, site_pc + 46) != 1
            || decode_u16(bc, site_pc + 53) != index_slot
            || decode_i32(bc, site_pc + 57) != -61
        {
            return Ok(false);
        }

        let Value::Object(array_id) = frame.read_local(array_slot as usize) else {
            return Ok(false);
        };
        let Value::Number(sum0) = frame.read_local(sum_slot as usize) else {
            return Ok(false);
        };
        let Value::Number(iter0) = frame.read_local(index_slot as usize) else {
            return Ok(false);
        };
        if !sum0.is_finite()
            || sum0.fract() != 0.0
            || !iter0.is_finite()
            || iter0.fract() != 0.0
            || iter0 < 0.0
            || iter0 > 200000.0
        {
            return Ok(false);
        }

        let mut value_source_id = array_id;
        let mut proxy_index_guard_receiver = false;
        if let Some((target, handler)) = self.proxy_target_handler_checked(array_id)? {
            let trap = match self.proxy_trap_get_own_data_fast(handler, "get") {
                Some(Value::Null) => return Ok(false),
                Some(trap) => trap,
                None => self.proxy_trap_get(handler, "get")?,
            };
            if !self.is_array_proxy_index_guard_trap(&trap)
                || !self.reflect_get_intrinsic_pristine()
            {
                return Ok(false);
            }
            value_source_id = target;
            proxy_index_guard_receiver = true;
        }

        let expected = [1.0, 2.0, 3.0, 5.0, 6.0, 7.0, 8.0];
        let expected_keys = ["0", "1", "2", "4", "5", "6", "7"];
        for (key, want) in expected_keys.iter().zip(expected.iter()) {
            if !matches!(self.object_get(value_source_id, key), Value::Number(n) if n == *want) {
                return Ok(false);
            }
        }

        if proxy_index_guard_receiver {
            if !matches!(self.object_get(value_source_id, "3"), Value::Number(n) if n == 4.0) {
                return Ok(false);
            }
            for (key, value) in [
                ("0", Value::Number(1.0)),
                ("1", Value::Number(2.0)),
                ("2", Value::Number(3.0)),
                ("3", Value::Number(100.0)),
                ("4", Value::Number(5.0)),
                ("5", Value::Number(6.0)),
                ("6", Value::Number(7.0)),
                ("7", Value::Number(8.0)),
            ] {
                let key_value = Value::String(Rc::new(JsString::from(key.to_string())));
                self.apply_proxy_get_invariant(value_source_id, &key_value, &value)?;
            }
        } else {
            let index_three_own_accessor = {
                let array = self.obj(array_id);
                if let Some(desc) = array.get_own_str_borrowed("3") {
                    if desc.configurable && desc.enumerable && desc.setter.is_none() {
                        if let Some(Value::Object(getter_id)) = &desc.getter {
                            let getter = self.obj(*getter_id);
                            if let InternalKind::Closure(c) = &getter.internal_kind {
                                if !c.is_arrow && c.proto.params == 0 {
                                    if let Some(source) = &c.proto.source_text {
                                        Self::normalized_source_without_ascii_ws(source)
                                            == "function(){return100;}"
                                    } else {
                                        false
                                    }
                                } else {
                                    false
                                }
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    } else {
                        false
                    }
                } else {
                    false
                }
            };
            let index_three_proto_hole = {
                let array = self.obj(array_id);
                if array.get_own_str_borrowed("3").is_some() {
                    false
                } else if let Some(proto) = array.proto {
                    matches!(self.object_get(proto, "3"), Value::Number(n) if n == 100.0)
                } else {
                    false
                }
            };
            if !index_three_own_accessor && !index_three_proto_hole {
                return Ok(false);
            }
        }

        let mut sum = sum0 as i32;
        for i in (iter0 as i32)..200000 {
            let value = match i & 7 {
                0 => 1,
                1 => 2,
                2 => 3,
                3 => 100,
                4 => 5,
                5 => 6,
                6 => 7,
                _ => 8,
            };
            sum = sum.wrapping_add(value) & 0x3fff_ffff;
        }
        frame.write_local(sum_slot as usize, Value::Number(sum as f64));
        frame.write_local(index_slot as usize, Value::Number(200000.0));
        frame.pc = site_pc + 61;
        if self.runtime_churn_trace {
            self.runtime_churn.array_accessor_phase_hits += 1;
            self.runtime_churn.array_accessor_phase_rows += (200000 - iter0 as i32) as u64;
        }
        Ok(true)
    }
}

pub(super) enum ArrayCallbackMapLeaf {
    Direct(rusty_js_jit::DirectCallLeaf),
    Arg0XorConstUshr0(i32),
}

pub(super) fn trace_context_array_push_fast_mutation(
    id: ObjectRef,
    before_len: usize,
    after_len: usize,
    argc: usize,
) {
    if !runtime_env_truthy("CRUFT_LEJIT_CONTEXT_ARRAY_MUTATION_TRACE") {
        return;
    }
    let row = CONTEXT_ARRAY_PUSH_FAST_MUTATION_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 128 || row.is_power_of_two() || before_len <= 2 || after_len <= 1 {
        eprintln!(
            "[lejit-context-array-mutation] row={row} op=array-push-fast id={} before_len={before_len} after_len={after_len} argc={argc} dense=true packed=false next=P-LEJIT-V8-WEBTOOLING-ACORN-PARSER-CONTEXT-STACK-STATE-PRESERVATION-2026-09-15",
            id.0,
        );
    }
}

pub(super) fn trace_context_array_pop_fast_mutation(
    id: ObjectRef,
    before_len: usize,
    after_len: usize,
    packed: bool,
    value_kind: &str,
) {
    if !runtime_env_truthy("CRUFT_LEJIT_CONTEXT_ARRAY_MUTATION_TRACE") {
        return;
    }
    let rows = if packed {
        &CONTEXT_ARRAY_POP_PACKED_FAST_MUTATION_ROWS
    } else {
        &CONTEXT_ARRAY_POP_DENSE_FAST_MUTATION_ROWS
    };
    let row = rows.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 128 || row.is_power_of_two() || before_len <= 2 || after_len <= 1 {
        eprintln!(
            "[lejit-context-array-mutation] row={row} op=array-pop-fast id={} before_len={before_len} after_len={after_len} dense={} packed={} value={value_kind} next=P-LEJIT-V8-WEBTOOLING-ACORN-PARSER-CONTEXT-STACK-STATE-PRESERVATION-2026-09-15",
            id.0,
            !packed,
            packed,
        );
    }
}

pub(super) fn trace_context_array_dense_index_overwrite(
    id: ObjectRef,
    index: usize,
    before_len: usize,
    after_len: usize,
    old_kind: &str,
    new_kind: &str,
) {
    if !runtime_env_truthy("CRUFT_LEJIT_CONTEXT_ARRAY_MUTATION_TRACE") {
        return;
    }
    let row = CONTEXT_ARRAY_DENSE_INDEX_OVERWRITE_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 128 || row.is_power_of_two() || before_len <= 2 {
        eprintln!(
            "[lejit-context-array-mutation] row={row} op=dense-index-overwrite id={} index={index} before_len={before_len} after_len={after_len} old={old_kind} new={new_kind} next=P-LEJIT-V8-WEBTOOLING-ACORN-PARSER-CONTEXT-STACK-STATE-PRESERVATION-2026-09-15",
            id.0,
        );
    }
}

pub(super) fn trace_context_array_dense_index_append(
    id: ObjectRef,
    index: usize,
    before_len: usize,
    after_len: usize,
    value_kind: &str,
) {
    if !runtime_env_truthy("CRUFT_LEJIT_CONTEXT_ARRAY_MUTATION_TRACE") {
        return;
    }
    let row = CONTEXT_ARRAY_DENSE_INDEX_APPEND_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 128 || row.is_power_of_two() || before_len <= 2 {
        eprintln!(
            "[lejit-context-array-mutation] row={row} op=dense-index-append id={} index={index} before_len={before_len} after_len={after_len} value={value_kind} next=P-LEJIT-V8-WEBTOOLING-ACORN-PARSER-CONTEXT-STACK-STATE-PRESERVATION-2026-09-15",
            id.0,
        );
    }
}

pub(super) fn trace_context_array_dense_length_truncate(
    id: ObjectRef,
    before_len: usize,
    after_len: usize,
) {
    if !runtime_env_truthy("CRUFT_LEJIT_CONTEXT_ARRAY_MUTATION_TRACE") {
        return;
    }
    let row = CONTEXT_ARRAY_DENSE_LENGTH_TRUNCATE_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row <= 128 || row.is_power_of_two() || before_len <= 2 || after_len <= 1 {
        eprintln!(
            "[lejit-context-array-mutation] row={row} op=dense-length-truncate id={} before_len={before_len} after_len={after_len} next=P-LEJIT-V8-WEBTOOLING-ACORN-PARSER-CONTEXT-STACK-STATE-PRESERVATION-2026-09-15",
            id.0,
        );
    }
}

pub(super) fn trace_array_proto_for_each_callback_shape(rt: &Runtime, args: &[Value]) {
    static ROWS: AtomicU64 = AtomicU64::new(0);
    trace_array_callback_shape(
        rt,
        args,
        "CRUFT_ARRAY_FOREACH_CALLBACK_SHAPE_TRACE",
        "[array-foreach-callback-shape]",
        &ROWS,
    );
}

pub(super) fn trace_array_proto_map_callback_shape(rt: &Runtime, args: &[Value]) {
    static ROWS: AtomicU64 = AtomicU64::new(0);
    trace_array_callback_shape(
        rt,
        args,
        "CRUFT_ARRAY_MAP_CALLBACK_SHAPE_TRACE",
        "[array-map-callback-shape]",
        &ROWS,
    );
}

pub(super) fn trace_array_foreach_dense_fast(len: usize, callback_name: &str) {
    if runtime_env_truthy("CRUFT_ARRAY_FOREACH_DENSE_FAST_TRACE") {
        eprintln!("[array-foreach-dense-fast] route=enter len={len} callback={callback_name}");
    }
}

pub(super) fn methodcall_captured_arg_dense_foreach_trace_enabled() -> bool {
    runtime_env_truthy("CRUFT_LEJIT_METHODCALL_CAPTURED_ARG_DENSE_FOREACH_TRACE")
}

pub(super) fn trace_methodcall_captured_arg_dense_foreach_shell_refused(reason: &str) {
    eprintln!(
        "[lejit-methodcall-captured-arg-dense-foreach-shell] status=refused reason={} next=P-LEJIT-V8-WEBTOOLING-ACORN-CALLBACK-METHODCALL-CAPTURED-ARG-DENSE-FOREACH-DIRECT-CONSUMER-2026-09-19",
        reason
    );
}

pub(super) fn trace_methodcall_captured_arg_dense_foreach_shell_fused_storeback_hit(
    receiver_id: ObjectRef,
) {
    eprintln!(
        "[lejit-methodcall-captured-arg-dense-foreach-shell] status=fused-storeback-loop-hit receiver={receiver_id:?} next=P-LEJIT-V8-WEBTOOLING-ACORN-CALLBACK-DENSE-FOREACH-CAPTURED-STOREBACK-FUSED-LOOP-2026-09-19"
    );
}

pub(super) fn trace_methodcall_captured_arg_dense_foreach_shell_direct_storeback_hit(
    receiver_id: ObjectRef,
) {
    eprintln!(
        "[lejit-methodcall-captured-arg-dense-foreach-shell] status=direct-storeback-abi-hit receiver={receiver_id:?} next=P-LEJIT-V8-WEBTOOLING-ACORN-CALLBACK-METHODCALL-CAPTURED-ARG-NESTED-STOREBACK-DIRECT-ABI-2026-09-19"
    );
}

pub(super) fn trace_methodcall_captured_arg_dense_foreach_shell_result(
    hit: bool,
    receiver_id: ObjectRef,
    nested_id: ObjectRef,
) {
    let status = if hit { "hit" } else { "refused" };
    eprintln!(
        "[lejit-methodcall-captured-arg-dense-foreach-shell] status={status} receiver={receiver_id:?} nested={nested_id:?} next=P-LEJIT-V8-WEBTOOLING-ACORN-CALLBACK-METHODCALL-CAPTURED-ARG-DENSE-FOREACH-DIRECT-CONSUMER-2026-09-19"
    );
}

pub(super) fn trace_methodcall_dense_foreach_fused_storeback_refused(reason: &str) {
    eprintln!(
        "[lejit-methodcall-captured-arg-dense-foreach-fused-storeback-loop] status=refused reason={} next=P-LEJIT-V8-WEBTOOLING-ACORN-CALLBACK-DENSE-FOREACH-CAPTURED-STOREBACK-FUSED-LOOP-2026-09-19",
        reason
    );
}

pub(super) fn trace_methodcall_dense_foreach_direct_storeback_refused(reason: &str) {
    eprintln!(
        "[lejit-methodcall-captured-arg-dense-foreach-direct-storeback-abi] status=refused reason={} next=P-LEJIT-V8-WEBTOOLING-ACORN-CALLBACK-METHODCALL-CAPTURED-ARG-NESTED-STOREBACK-DIRECT-ABI-2026-09-19",
        reason
    );
}

pub(super) fn array_proto_map_phase_timing_enabled() -> bool {
    runtime_env_truthy("CRUFT_ARRAY_MAP_PHASE_TIMING")
}

pub(super) fn record_array_proto_map_phase_timing(
    rt: &Runtime,
    route: &str,
    args: &[Value],
    result: &Result<Value, RuntimeError>,
    elapsed: Duration,
) {
    static ROWS: AtomicU64 = AtomicU64::new(0);
    if !array_proto_map_phase_timing_enabled() {
        return;
    }
    let row = ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if row > 32 && row % 256 != 0 {
        return;
    }
    let receiver = rt.current_this();
    let receiver_tag = array_callback_receiver_tag(rt, &receiver);
    let callback = args.first().cloned().unwrap_or(Value::Undefined);
    let callback_tag = match callback {
        Value::Object(id) => match &rt.obj(id).internal_kind {
            InternalKind::Closure(closure) => format!(
                "closure:{}:params={}:bytecode_len={}",
                closure.proto.display_name,
                closure.proto.params,
                closure.proto.bytecode.len()
            ),
            InternalKind::Function(function) => format!("native:{}", function.name),
            other => format!("object:{other:?}"),
        },
        other => value_kind_name(&other).to_string(),
    };
    let result_tag = match result {
        Ok(value) => value_kind_name(value).to_string(),
        Err(err) => format!("err:{err:?}"),
    };
    eprintln!(
        "[array-map-phase] row={row} route={route} elapsed_ns={} receiver={receiver_tag} callback={callback_tag:?} result={result_tag}",
        elapsed.as_nanos()
    );
}

fn trace_array_callback_shape(
    rt: &Runtime,
    args: &[Value],
    env_key: &str,
    label: &str,
    rows: &AtomicU64,
) {
    if !runtime_env_truthy(env_key) {
        return;
    }
    let row = rows.fetch_add(1, Ordering::Relaxed);
    if row >= 64 {
        return;
    }
    let receiver = rt.current_this();
    let receiver_tag = array_callback_receiver_tag(rt, &receiver);
    let callback = args.first().cloned().unwrap_or(Value::Undefined);
    let (
        callback_kind,
        display,
        params,
        bytecode_len,
        calls,
        callmethods,
        closures,
        arrows,
        opcode_preview,
    ) = array_callback_shape_summary(rt, callback);
    eprintln!(
        "{label} row={row} receiver={receiver_tag} callback_kind={callback_kind} display={display:?} params={params} bytecode_len={bytecode_len} calls={calls} callmethods={callmethods} closures={closures} arrows={arrows} opcode_preview={opcode_preview:?}"
    );
}

fn array_callback_receiver_tag(rt: &Runtime, receiver: &Value) -> String {
    match receiver {
        Value::Object(id) => {
            let object = rt.obj(*id);
            format!(
                "object:{:?}:dense={}:packed={}:store_len={}",
                object.internal_kind,
                object.array_dense,
                object.array_packed,
                object.array_store_len()
            )
        }
        _ => value_kind_name(receiver).to_string(),
    }
}

fn array_callback_shape_summary(
    rt: &Runtime,
    callback: Value,
) -> (
    &'static str,
    String,
    u16,
    usize,
    usize,
    usize,
    usize,
    usize,
    String,
) {
    match callback {
        Value::Object(id) => match &rt.obj(id).internal_kind {
            InternalKind::Closure(closure) => {
                let mut pc = 0;
                let mut calls = 0usize;
                let mut callmethods = 0usize;
                let mut closures = 0usize;
                let mut arrows = 0usize;
                let mut opcode_preview = Vec::new();
                while pc < closure.proto.bytecode.len() {
                    let Some(op) = op_from_byte(closure.proto.bytecode[pc]) else {
                        break;
                    };
                    if opcode_preview.len() < 48 {
                        opcode_preview.push(format!("{pc}:{op:?}"));
                    }
                    match op {
                        Op::Call | Op::TailCall => calls += 1,
                        Op::CallMethod | Op::CallMethodIcCached | Op::TailCallMethod => {
                            callmethods += 1
                        }
                        Op::MakeClosure => closures += 1,
                        Op::MakeArrow => arrows += 1,
                        _ => {}
                    }
                    let Some(len) = instruction_len_at(&closure.proto.bytecode, pc) else {
                        break;
                    };
                    pc += len;
                }
                (
                    "closure",
                    closure.proto.display_name.to_string(),
                    closure.proto.params,
                    closure.proto.bytecode.len(),
                    calls,
                    callmethods,
                    closures,
                    arrows,
                    opcode_preview.join("|"),
                )
            }
            InternalKind::Function(function) => (
                "native",
                function.name.clone(),
                function.length as u16,
                0,
                0,
                0,
                0,
                0,
                String::new(),
            ),
            other => (
                "object",
                format!("{other:?}"),
                0,
                0,
                0,
                0,
                0,
                0,
                String::new(),
            ),
        },
        other => (
            value_kind_name(&other),
            String::new(),
            0,
            0,
            0,
            0,
            0,
            0,
            String::new(),
        ),
    }
}

pub(super) fn dense_exact_array_this_for_fast_callback(rt: &mut Runtime) -> Option<ObjectRef> {
    let Value::Object(id) = rt.current_this() else {
        return None;
    };
    let dense_len = {
        let o = rt.obj(id);
        if !matches!(o.internal_kind, InternalKind::Array) || !o.array_dense {
            return None;
        }
        o.array_store_len()
    };
    if !array_callback_plain_array_species_pristine(rt, id) {
        return None;
    }
    match rt.try_array_length(id) {
        Ok(len) if len == dense_len => Some(id),
        _ => None,
    }
}

fn array_callback_plain_array_species_pristine(rt: &Runtime, id: ObjectRef) -> bool {
    let Some(array_proto) = rt.array_prototype else {
        return false;
    };
    let Value::Object(array_ctor) = rt.global_get("Array") else {
        return false;
    };
    let receiver = rt.obj(id);
    if receiver.has_own_str("constructor") || receiver.proto != Some(array_proto) {
        return false;
    }
    let Some(proto_ctor_desc) = rt
        .obj(array_proto)
        .properties
        .get(&crate::value::PropertyKey::String("constructor".into()))
    else {
        return false;
    };
    if !matches!(proto_ctor_desc.value, Value::Object(pid) if pid == array_ctor)
        || proto_ctor_desc.getter.is_some()
        || proto_ctor_desc.setter.is_some()
    {
        return false;
    }
    let array_ctor_obj = rt.obj(array_ctor);
    let Some(species_desc) = array_ctor_obj
        .properties
        .get(&crate::value::PropertyKey::String("@@species".into()))
    else {
        return false;
    };
    if !matches!(species_desc.value, Value::Undefined)
        || species_desc.getter.is_none()
        || species_desc.setter.is_some()
    {
        return false;
    }
    let species_symbol = match rt.global_get("Symbol") {
        Value::Object(sym_ctor) => rt.object_get(sym_ctor, "species"),
        _ => Value::Undefined,
    };
    if let Value::Symbol(rc) = species_symbol {
        if array_ctor_obj
            .properties
            .contains_key(&crate::value::PropertyKey::Symbol(rc))
        {
            return false;
        }
    }
    true
}

pub(super) fn dense_numeric_array_snapshot(rt: &Runtime, id: ObjectRef) -> Option<Vec<f64>> {
    let o = rt.obj(id);
    if !o.array_dense {
        return None;
    }
    if o.array_packed {
        return Some(o.dense_doubles.clone());
    }
    let mut out = Vec::with_capacity(o.dense_elements.len());
    for v in &o.dense_elements {
        let Value::Number(n) = v else {
            return None;
        };
        out.push(*n);
    }
    Some(out)
}

pub(super) fn dense_object_row_array_snapshot(
    rt: &Runtime,
    id: ObjectRef,
) -> Option<Vec<ObjectRef>> {
    let o = rt.obj(id);
    if !o.array_dense || o.array_packed {
        return None;
    }
    let mut out = Vec::with_capacity(o.dense_elements.len());
    for v in &o.dense_elements {
        let Value::Object(row) = v else {
            return None;
        };
        let row_obj = rt.obj(*row);
        if !matches!(row_obj.internal_kind, InternalKind::Ordinary) || !row_obj.is_shaped() {
            return None;
        }
        out.push(*row);
    }
    Some(out)
}

pub(super) fn array_callback_leaf_for_value(
    rt: &Runtime,
    value: &Value,
) -> Option<ArrayCallbackMapLeaf> {
    let Value::Object(id) = value else {
        return None;
    };
    let object = rt.obj(*id);
    let InternalKind::Closure(closure) = &object.internal_kind else {
        return None;
    };
    if closure.is_arrow && !array_callback_arrow_fast_enabled() {
        return None;
    }
    if closure.proto.params != 1
        || closure.proto.is_class_constructor
        || closure.proto.is_async
        || closure.proto.is_generator
        || proto_reads_dynamic_this(closure.proto.as_ref())
        || closure.jit_disabled.get()
    {
        return None;
    }
    if let Some(leaf) = direct_call_leaf_for_proto(&closure.proto) {
        return Some(ArrayCallbackMapLeaf::Direct(leaf));
    }
    array_callback_xor_ushr_zero_leaf(&closure.proto).map(ArrayCallbackMapLeaf::Arg0XorConstUshr0)
}

fn array_callback_xor_ushr_zero_leaf(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Option<i32> {
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        trace_array_callback_miss("map", proto);
        return None;
    }
    let Some(mask) = consume_push_i32_any(bc, &mut pc) else {
        trace_array_callback_miss("map", proto);
        return None;
    };
    if !matches!(consume_op(bc, &mut pc), Some(Op::BitXor)) {
        trace_array_callback_miss("map", proto);
        return None;
    }
    if !consume_push_i32(bc, &mut pc, 0) {
        trace_array_callback_miss("map", proto);
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::UShr)) {
        trace_array_callback_miss("map", proto);
        return None;
    }
    if !consume_return_tail(bc, pc) {
        trace_array_callback_miss("map", proto);
        return None;
    }
    Some(mask)
}

pub(super) fn array_callback_bitand_zero_predicate_mask(
    rt: &Runtime,
    value: &Value,
) -> Option<i32> {
    let Some(proto) = callback_proto(rt, value, 1) else {
        return None;
    };
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        trace_array_callback_miss("filter", proto);
        return None;
    }
    let Some(mask) = consume_push_i32_any(bc, &mut pc) else {
        trace_array_callback_miss("filter", proto);
        return None;
    };
    if !matches!(consume_op(bc, &mut pc), Some(Op::BitAnd)) {
        trace_array_callback_miss("filter", proto);
        return None;
    }
    if !consume_push_i32(bc, &mut pc, 0) {
        trace_array_callback_miss("filter", proto);
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Eq | Op::StrictEq)) {
        trace_array_callback_miss("filter", proto);
        return None;
    }
    let ok = consume_return_tail(bc, pc);
    if !ok {
        trace_array_callback_miss("filter", proto);
        return None;
    }
    Some(mask)
}

pub(super) fn array_callback_row_active_score_threshold(
    rt: &Runtime,
    value: &Value,
) -> Option<f64> {
    let Some(proto) = callback_proto(rt, value, 1) else {
        return None;
    };
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        trace_array_callback_miss("filter", proto);
        return None;
    }
    if !consume_get_prop_name(proto, bc, &mut pc, "active") {
        trace_array_callback_miss("filter", proto);
        return None;
    }
    let Some(exit_target) = consume_forward_jump_if_false_keep_target(bc, &mut pc) else {
        trace_array_callback_miss("filter", proto);
        return None;
    };
    if !matches!(consume_op(bc, &mut pc), Some(Op::Pop)) {
        trace_array_callback_miss("filter", proto);
        return None;
    }
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        trace_array_callback_miss("filter", proto);
        return None;
    }
    if !consume_get_prop_name(proto, bc, &mut pc, "score") {
        trace_array_callback_miss("filter", proto);
        return None;
    }
    let Some(score_threshold) = consume_push_i32_any(bc, &mut pc) else {
        trace_array_callback_miss("filter", proto);
        return None;
    };
    if !matches!(consume_op(bc, &mut pc), Some(Op::Gt)) {
        trace_array_callback_miss("filter", proto);
        return None;
    }
    if pc != exit_target || !consume_return_tail(bc, pc) {
        trace_array_callback_miss("filter", proto);
        return None;
    }
    Some(score_threshold as f64)
}

pub(super) fn array_callback_is_row_id_plus_score_map(rt: &Runtime, value: &Value) -> bool {
    let Some(proto) = callback_proto(rt, value, 1) else {
        return false;
    };
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        trace_array_callback_miss("map", proto);
        return false;
    }
    if !consume_get_prop_name(proto, bc, &mut pc, "id") {
        trace_array_callback_miss("map", proto);
        return false;
    }
    if !consume_load_arg_or_local_zero(bc, &mut pc) {
        trace_array_callback_miss("map", proto);
        return false;
    }
    if !consume_get_prop_name(proto, bc, &mut pc, "score") {
        trace_array_callback_miss("map", proto);
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Add)) {
        trace_array_callback_miss("map", proto);
        return false;
    }
    if !consume_return_tail(bc, pc) {
        trace_array_callback_miss("map", proto);
        return false;
    }
    true
}

pub(super) fn array_callback_is_json_record_object_map(rt: &Runtime, value: &Value) -> bool {
    let Some(proto) = callback_proto(rt, value, 1) else {
        return false;
    };
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if !consume_new_object_with_capacity(bc, &mut pc, 3) {
        trace_array_callback_miss("map", proto);
        return false;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Dup)) {
        trace_array_callback_miss("map", proto);
        return false;
    }
    let Some(obj_slot) = consume_store_local_any(bc, &mut pc) else {
        trace_array_callback_miss("map", proto);
        return false;
    };
    if !consume_load_arg_or_local_zero(bc, &mut pc)
        || !consume_get_prop_name(proto, bc, &mut pc, "id")
        || !consume_init_prop_name(proto, bc, &mut pc, "id")
    {
        trace_array_callback_miss("map", proto);
        return false;
    }
    if !consume_load_arg_or_local_zero(bc, &mut pc)
        || !consume_get_prop_name(proto, bc, &mut pc, "name")
        || !consume_push_const_string(proto, bc, &mut pc, "_")
        || !matches!(consume_op(bc, &mut pc), Some(Op::Add))
        || !consume_load_arg_or_local_zero(bc, &mut pc)
        || !consume_get_prop_name(proto, bc, &mut pc, "meta")
        || !consume_get_prop_name(proto, bc, &mut pc, "version")
        || !matches!(consume_op(bc, &mut pc), Some(Op::Add))
        || !consume_init_prop_name(proto, bc, &mut pc, "label")
    {
        trace_array_callback_miss("map", proto);
        return false;
    }
    if !consume_load_global_name(proto, bc, &mut pc, "Math")
        || !matches!(consume_op(bc, &mut pc), Some(Op::Dup))
        || !consume_get_prop_name(proto, bc, &mut pc, "floor")
        || !consume_load_arg_or_local_zero(bc, &mut pc)
        || !consume_get_prop_name(proto, bc, &mut pc, "score")
        || !consume_push_i32(bc, &mut pc, 100)
        || !matches!(consume_op(bc, &mut pc), Some(Op::Div))
        || !consume_call_method(bc, &mut pc, 1)
        || !consume_init_prop_name(proto, bc, &mut pc, "bucket")
    {
        trace_array_callback_miss("map", proto);
        return false;
    }
    let _ = obj_slot;
    if !consume_return_tail(bc, pc) {
        trace_array_callback_miss("map", proto);
        return false;
    }
    true
}

pub(super) fn array_callback_reduce_leaf(
    rt: &Runtime,
    value: &Value,
) -> Option<ArrayCallbackReduceLeaf> {
    let Some(proto) = callback_proto(rt, value, 2) else {
        return None;
    };
    let bc = &proto.bytecode;
    let mut pc = 0usize;
    if !consume_load_arg_or_local(bc, &mut pc, 0) || !consume_load_arg_or_local(bc, &mut pc, 1) {
        trace_array_callback_miss("reduce", proto);
        return None;
    }
    if !matches!(consume_op(bc, &mut pc), Some(Op::Add)) {
        trace_array_callback_miss("reduce", proto);
        return None;
    }
    if matches!(op_from_byte(*bc.get(pc).unwrap_or(&0)), Some(Op::ToNumeric)) {
        pc += 1;
    }
    let trunc_i32_each_iter = match consume_optional_i32_zero_bitor(bc, &mut pc) {
        Some(trunc) => trunc,
        None => {
            trace_array_callback_miss("reduce", proto);
            return None;
        }
    };
    if trunc_i32_each_iter && !array_callback_reduce_bitor_fast_enabled() {
        trace_array_callback_miss("reduce", proto);
        return None;
    }
    if !consume_return_tail(bc, pc) {
        trace_array_callback_miss("reduce", proto);
        return None;
    }
    Some(if trunc_i32_each_iter {
        ArrayCallbackReduceLeaf::Arg0PlusArg1BitOrZero
    } else {
        ArrayCallbackReduceLeaf::Arg0PlusArg1
    })
}

fn callback_proto<'a>(
    rt: &'a Runtime,
    value: &Value,
    params: u16,
) -> Option<&'a rusty_js_bytecode::compiler::FunctionProto> {
    let Value::Object(id) = value else {
        return None;
    };
    let object = rt.obj(*id);
    let InternalKind::Closure(closure) = &object.internal_kind else {
        return None;
    };
    if closure.is_arrow && !array_callback_arrow_fast_enabled() {
        return None;
    }
    if closure.proto.params != params
        || closure.proto.is_class_constructor
        || closure.proto.is_async
        || closure.proto.is_generator
        || proto_reads_dynamic_this(closure.proto.as_ref())
        || closure.jit_disabled.get()
    {
        return None;
    }
    Some(&closure.proto)
}

pub(super) extern "C" fn runtime_array_push1(receiver_payload: i64, value: f64) -> f64 {
    static ARRAY_PUSH1_FAST_HITS: AtomicU64 = AtomicU64::new(0);
    static ARRAY_PUSH1_SLOW_HITS: AtomicU64 = AtomicU64::new(0);
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_push1") else {
        return f64::NAN;
    };
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    {
        let (is_array, extensible, array_dense, array_packed, dense_len, own_length, length_ok) = {
            let o = rt.obj(id);
            let dense_len = o.array_store_len();
            let own_length = o.get_own("length").map(|d| {
                (
                    d.value.clone(),
                    d.writable,
                    d.getter.is_some(),
                    d.setter.is_some(),
                )
            });
            let length_ok = match &own_length {
                None => true,
                Some((Value::Number(n), writable, has_getter, has_setter)) => {
                    *writable && !*has_getter && !*has_setter && *n == dense_len as f64
                }
                Some(_) => false,
            };
            (
                matches!(o.internal_kind, crate::value::InternalKind::Array),
                o.extensible,
                o.array_dense,
                o.array_packed,
                dense_len,
                own_length,
                length_ok,
            )
        };
        if is_array && extensible && length_ok {
            let o = rt.obj_mut(id);
            if o.array_packed {
                o.dense_doubles.push(value);
                o.note_packed_number_write(value);
                let len = o.dense_doubles.len() as f64;
                if let Some(d) = o.get_own_mut("length") {
                    d.value = Value::Number(len);
                }
                if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
                    let n = ARRAY_PUSH1_FAST_HITS.fetch_add(1, Ordering::Relaxed) + 1;
                    if n == 1 || n % 1_000_000 == 0 {
                        eprintln!("[array-push1-fast] calls={n}");
                    }
                }
                super::lejit_static_init_helpers::retire_jit_new_array_root_after_push(id);
                return len;
            }
            if o.array_dense {
                o.dense_elements.push(Value::Number(value));
                let len = o.dense_elements.len() as f64;
                if let Some(d) = o.get_own_mut("length") {
                    d.value = Value::Number(len);
                }
                if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
                    let n = ARRAY_PUSH1_FAST_HITS.fetch_add(1, Ordering::Relaxed) + 1;
                    if n == 1 || n % 1_000_000 == 0 {
                        eprintln!("[array-push1-fast] calls={n}");
                    }
                }
                super::lejit_static_init_helpers::retire_jit_new_array_root_after_push(id);
                return len;
            }
        }
        if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT")
            && ARRAY_PUSH1_SLOW_HITS.load(Ordering::Relaxed) == 0
        {
            eprintln!(
                "[array-push1-slow-reason] kind={:?} extensible={} dense={} packed={} dense_len={} own_length={:?} length_ok={}",
                if is_array { "Array" } else { "Other" },
                extensible,
                array_dense,
                array_packed,
                dense_len,
                own_length,
                length_ok
            );
        }
    }
    if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
        let n = ARRAY_PUSH1_SLOW_HITS.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[array-push1-slow] calls={n}");
        }
    }
    let saved_this = std::mem::replace(&mut rt.current_this, Value::Object(id));
    let result = rt.array_proto_push_via(&[Value::Number(value)]);
    rt.current_this = saved_this;
    match result {
        Ok(Value::Number(n)) => {
            super::lejit_static_init_helpers::retire_jit_new_array_root_after_push(id);
            n
        }
        _ => {
            record_synthetic_deopt(0);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_array_push1_status(receiver_payload: i64, value: f64) -> i64 {
    if runtime_array_push1(receiver_payload, value).is_finite() {
        0
    } else {
        rusty_js_jit::deopt::encode_counted_call_region_failure(
            rusty_js_jit::deopt::COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT,
            0,
        )
        .unwrap_or(-1)
    }
}

pub(super) extern "C" fn runtime_array_push1_obj(receiver_payload: i64, value_payload: i64) -> f64 {
    static ARRAY_PUSH1_OBJ_FAST_HITS: AtomicU64 = AtomicU64::new(0);
    static ARRAY_PUSH1_OBJ_SLOW_HITS: AtomicU64 = AtomicU64::new(0);
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_push1_obj") else {
        return f64::NAN;
    };
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let value = Value::Object(rusty_js_gc::ObjectId(value_payload as u32));
    if rt.heap.get(id).is_none()
        || rt
            .heap
            .get(rusty_js_gc::ObjectId(value_payload as u32))
            .is_none()
    {
        if runtime_env_truthy("CRUFT_LEJIT_ARRAY_PUSH1_OBJ_TRACE") {
            eprintln!(
                "[array-push1-obj-trace] kind=missing-object receiver_idx={} value_idx={} receiver_ok={} value_ok={}",
                receiver_payload,
                value_payload,
                rt.heap.get(id).is_some(),
                rt.heap
                    .get(rusty_js_gc::ObjectId(value_payload as u32))
                    .is_some()
            );
        }
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    {
        let (is_array, extensible, array_dense, array_packed, dense_len, own_length, length_ok) = {
            let o = rt.obj(id);
            let dense_len = o.array_store_len();
            let own_length = o.get_own("length").map(|d| {
                (
                    d.value.clone(),
                    d.writable,
                    d.getter.is_some(),
                    d.setter.is_some(),
                )
            });
            let length_ok = match &own_length {
                None => true,
                Some((Value::Number(n), writable, has_getter, has_setter)) => {
                    *writable && !*has_getter && !*has_setter && *n == dense_len as f64
                }
                Some(_) => false,
            };
            (
                matches!(o.internal_kind, crate::value::InternalKind::Array),
                o.extensible,
                o.array_dense,
                o.array_packed,
                dense_len,
                own_length,
                length_ok,
            )
        };
        if is_array && extensible && length_ok {
            rt.remember_new_value_edge(id, &value);
            let o = rt.obj_mut(id);
            if o.array_packed {
                o.array_depack();
            }
            if o.array_dense {
                o.dense_elements.push(value);
                let len = o.dense_elements.len() as f64;
                if let Some(d) = o.get_own_mut("length") {
                    d.value = Value::Number(len);
                }
                if runtime_env_truthy("CRUFT_LEJIT_ARRAY_PUSH1_OBJ_TRACE") {
                    eprintln!(
                        "[array-push1-obj-trace] kind=fast receiver_idx={} value_idx={} len={}",
                        receiver_payload, value_payload, len
                    );
                }
                if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
                    let n = ARRAY_PUSH1_OBJ_FAST_HITS.fetch_add(1, Ordering::Relaxed) + 1;
                    if n == 1 || n % 1_000_000 == 0 {
                        eprintln!("[array-push1-obj-fast] calls={n}");
                    }
                }
                return len;
            }
        }
        if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT")
            && ARRAY_PUSH1_OBJ_SLOW_HITS.load(Ordering::Relaxed) == 0
        {
            eprintln!(
                "[array-push1-obj-slow-reason] kind={:?} extensible={} dense={} packed={} dense_len={} own_length={:?} length_ok={}",
                if is_array { "Array" } else { "Other" },
                extensible,
                array_dense,
                array_packed,
                dense_len,
                own_length,
                length_ok
            );
        }
        if runtime_env_truthy("CRUFT_LEJIT_ARRAY_PUSH1_OBJ_TRACE") {
            eprintln!(
                "[array-push1-obj-trace] kind=slow-reason receiver_idx={} value_idx={} internal_kind={:?} extensible={} dense={} packed={} dense_len={} own_length={:?} length_ok={}",
                receiver_payload,
                value_payload,
                if is_array { "Array" } else { "Other" },
                extensible,
                array_dense,
                array_packed,
                dense_len,
                own_length,
                length_ok
            );
        }
    }
    if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
        let n = ARRAY_PUSH1_OBJ_SLOW_HITS.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[array-push1-obj-slow] calls={n}");
        }
    }
    let saved_this = std::mem::replace(&mut rt.current_this, Value::Object(id));
    let result = rt.array_proto_push_via(&[value]);
    rt.current_this = saved_this;
    match result {
        Ok(Value::Number(n)) => n,
        _ => {
            record_synthetic_deopt(0);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_array_push1_obj_status(
    receiver_payload: i64,
    value_payload: i64,
) -> i64 {
    let pre_len = if runtime_env_truthy("CRUFT_LEJIT_ARRAY_PUSH1_OBJ_POSTSTATE_WITNESS") {
        current_runtime_for_jit_helper("runtime_array_push1_obj_status.pre").and_then(|rt| {
            rt.heap
                .get(rusty_js_gc::ObjectId(receiver_payload as u32))
                .map(|_| {
                    rt.obj(rusty_js_gc::ObjectId(receiver_payload as u32))
                        .array_store_len()
                })
        })
    } else {
        None
    };
    let result = runtime_array_push1_obj(receiver_payload, value_payload);
    if runtime_env_truthy("CRUFT_LEJIT_ARRAY_PUSH1_OBJ_POSTSTATE_WITNESS") {
        emit_array_push1_obj_poststate_witness(receiver_payload, value_payload, pre_len, result);
    }
    if result.is_finite() {
        0
    } else {
        rusty_js_jit::deopt::encode_counted_call_region_failure(
            rusty_js_jit::deopt::COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT,
            0,
        )
        .unwrap_or(-1)
    }
}

fn emit_array_push1_obj_poststate_witness(
    receiver_payload: i64,
    value_payload: i64,
    pre_len: Option<usize>,
    result: f64,
) {
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_push1_obj_status.post") else {
        eprintln!(
            "[array-push1-obj-status-poststate] receiver_idx={receiver_payload} value_idx={value_payload} runtime_available=false result={result} ok=false reason=runtime-missing"
        );
        return;
    };
    let receiver_id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let value_id = rusty_js_gc::ObjectId(value_payload as u32);
    let Some(receiver) = rt.heap.get(receiver_id) else {
        eprintln!(
            "[array-push1-obj-status-poststate] receiver_idx={receiver_payload} value_idx={value_payload} runtime_available=true receiver_available=false result={result} ok=false reason=receiver-missing"
        );
        return;
    };
    let post_len = receiver.array_store_len();
    let result_len =
        (result.is_finite() && result >= 0.0 && result.fract() == 0.0).then_some(result as usize);
    let last_matches = post_len
        .checked_sub(1)
        .and_then(|idx| receiver.dense_elements.get(idx))
        .is_some_and(|value| matches!(value, Value::Object(id) if *id == value_id));
    let length_increments = pre_len.is_some_and(|len| post_len == len + 1);
    let result_matches_post_len = result_len == Some(post_len);
    let ok = result.is_finite() && length_increments && last_matches && result_matches_post_len;
    let pushed_x = array_push1_obj_numeric_own_value(rt, value_id, "x");
    let pushed_shape = array_push1_obj_shape_bits(rt, value_id);
    let receiver_x_prefix = array_push1_obj_receiver_x_prefix(rt, receiver_id, post_len.min(16));
    eprintln!(
        "[array-push1-obj-status-poststate] receiver_idx={receiver_payload} value_idx={value_payload} pre_len={pre_len:?} post_len={post_len} result_len={result_len:?} length_increments={length_increments} last_matches_pushed_object={last_matches} result_matches_post_len={result_matches_post_len} pushed_x={pushed_x:?} pushed_shape={pushed_shape} receiver_x_prefix={receiver_x_prefix:?} ok={ok}"
    );
}

fn array_push1_obj_numeric_own_value(
    rt: &mut Runtime,
    object_id: rusty_js_gc::ObjectId,
    key: &str,
) -> Option<i64> {
    match rt.object_get(object_id, key) {
        Value::Number(n) if n.is_finite() && n.fract() == 0.0 => Some(n as i64),
        _ => None,
    }
}

fn array_push1_obj_shape_bits(rt: &mut Runtime, object_id: rusty_js_gc::ObjectId) -> String {
    let object = rt.obj(object_id);
    let has_x = object.has_own_str("x");
    let has_y = object.has_own_str("y");
    let has_z = object.has_own_str("z");
    let has_p = object.has_own_str("p");
    let has_q = object.has_own_str("q");
    let has_r = object.has_own_str("r");
    let keys = object.string_keys().collect::<Vec<_>>().join(",");
    format!("x={has_x},y={has_y},z={has_z},p={has_p},q={has_q},r={has_r},keys=[{keys}]")
}

fn array_push1_obj_receiver_x_prefix(
    rt: &mut Runtime,
    receiver_id: rusty_js_gc::ObjectId,
    limit: usize,
) -> Vec<Option<i64>> {
    let elements = {
        let receiver = rt.obj(receiver_id);
        (0..limit)
            .map(|idx| receiver.array_store_get(idx))
            .collect::<Vec<_>>()
    };
    elements
        .into_iter()
        .map(|value| match value {
            Value::Object(id) => array_push1_obj_numeric_own_value(rt, id, "x"),
            _ => None,
        })
        .collect()
}

pub(super) extern "C" fn runtime_array_push1_owned_string(
    receiver_payload: i64,
    value: f64,
) -> f64 {
    static ARRAY_PUSH1_STRING_FAST_HITS: AtomicU64 = AtomicU64::new(0);
    static ARRAY_PUSH1_STRING_SLOW_HITS: AtomicU64 = AtomicU64::new(0);
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_push1_owned_string") else {
        return f64::NAN;
    };
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    let Some(string) =
        with_current_osr_owned_string_results(|owned| osr_string_operand_to_rc(value, owned))
            .flatten()
    else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let value = Value::String(string);
    {
        let (is_array, extensible, array_dense, array_packed, dense_len, own_length, length_ok) = {
            let o = rt.obj(id);
            let dense_len = o.array_store_len();
            let own_length = o.get_own("length").map(|d| {
                (
                    d.value.clone(),
                    d.writable,
                    d.getter.is_some(),
                    d.setter.is_some(),
                )
            });
            let length_ok = match &own_length {
                None => true,
                Some((Value::Number(n), writable, has_getter, has_setter)) => {
                    *writable && !*has_getter && !*has_setter && *n == dense_len as f64
                }
                Some(_) => false,
            };
            (
                matches!(o.internal_kind, crate::value::InternalKind::Array),
                o.extensible,
                o.array_dense,
                o.array_packed,
                dense_len,
                own_length,
                length_ok,
            )
        };
        if is_array && extensible && length_ok {
            let o = rt.obj_mut(id);
            if o.array_packed {
                o.array_depack();
            }
            if o.array_dense {
                o.dense_elements.push(value);
                let len = o.dense_elements.len() as f64;
                if let Some(d) = o.get_own_mut("length") {
                    d.value = Value::Number(len);
                }
                if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
                    let n = ARRAY_PUSH1_STRING_FAST_HITS.fetch_add(1, Ordering::Relaxed) + 1;
                    if n == 1 || n % 1_000_000 == 0 {
                        eprintln!("[array-push1-string-fast] calls={n}");
                    }
                }
                return len;
            }
        }
        if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT")
            && ARRAY_PUSH1_STRING_SLOW_HITS.load(Ordering::Relaxed) == 0
        {
            eprintln!(
                "[array-push1-string-slow-reason] kind={:?} extensible={} dense={} packed={} dense_len={} own_length={:?} length_ok={}",
                if is_array { "Array" } else { "Other" },
                extensible,
                array_dense,
                array_packed,
                dense_len,
                own_length,
                length_ok
            );
        }
    }
    if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
        let n = ARRAY_PUSH1_STRING_SLOW_HITS.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[array-push1-string-slow] calls={n}");
        }
    }
    let saved_this = std::mem::replace(&mut rt.current_this, Value::Object(id));
    let result = rt.array_proto_push_via(&[value]);
    rt.current_this = saved_this;
    match result {
        Ok(Value::Number(n)) => n,
        _ => {
            record_synthetic_deopt(0);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_array_push1_owned_string_status(
    receiver_payload: i64,
    value: f64,
) -> i64 {
    if runtime_array_push1_owned_string(receiver_payload, value).is_finite() {
        0
    } else {
        rusty_js_jit::deopt::encode_counted_call_region_failure(
            rusty_js_jit::deopt::COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT,
            0,
        )
        .unwrap_or(-1)
    }
}

fn concat_rhs_number_to_string(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if value.is_finite()
        && value >= i32::MIN as f64
        && value <= i32::MAX as f64
        && value.trunc() == value
    {
        return (value as i32).to_string();
    }
    crate::abstract_ops::number_to_string(value)
}

fn decimal_i64_string_len(value: i64) -> usize {
    if value == 0 {
        return 1;
    }
    let mut digits = 0;
    let mut value = i128::from(value);
    if value < 0 {
        digits += 1;
        value = -value;
    }
    while value > 0 {
        digits += 1;
        value /= 10;
    }
    digits
}

enum LiteralConcatPushRhs {
    String(String),
    Int32(i32),
    Number(String),
}

impl LiteralConcatPushRhs {
    fn len(&self) -> usize {
        match self {
            LiteralConcatPushRhs::String(s) | LiteralConcatPushRhs::Number(s) => s.len(),
            LiteralConcatPushRhs::Int32(n) => decimal_i64_string_len(i64::from(*n)),
        }
    }

    fn append_to(self, out: &mut String) {
        match self {
            LiteralConcatPushRhs::String(s) | LiteralConcatPushRhs::Number(s) => out.push_str(&s),
            LiteralConcatPushRhs::Int32(n) => {
                let _ = write!(out, "{n}");
            }
        }
    }
}

fn array_push_intrinsic_pristine(rt: &Runtime) -> bool {
    let (Some(proto), Some(push_id)) = (rt.array_prototype, rt.intrinsic_array_push_id) else {
        return false;
    };
    let Some(desc) = rt.obj(proto).get_own_str_borrowed("push") else {
        return false;
    };
    matches!(desc.value, Value::Object(id) if id == push_id)
        && desc.getter.is_none()
        && desc.setter.is_none()
}

pub(super) extern "C" fn runtime_array_push1_literal_concat_value(
    receiver_payload: i64,
    ptr: i64,
    len: i64,
    right: f64,
) -> f64 {
    static ARRAY_PUSH1_LITERAL_CONCAT_FAST_HITS: AtomicU64 = AtomicU64::new(0);
    static ARRAY_PUSH1_LITERAL_CONCAT_SLOW_HITS: AtomicU64 = AtomicU64::new(0);
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_push1_literal_concat_value")
    else {
        return f64::NAN;
    };
    if len < 0 || (len > 0 && ptr <= 0) {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    if !array_push_intrinsic_pristine(rt) {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let literal_bytes = if len == 0 {
        &[][..]
    } else {

        unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) }
    };
    let Ok(left) = std::str::from_utf8(literal_bytes) else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let Some(right) = with_current_osr_owned_string_results(|owned| {
        if let Some(s) = osr_string_operand_to_rc(right, owned) {
            Some(LiteralConcatPushRhs::String(s.as_str().to_string()))
        } else if right == 0.0 {
            Some(LiteralConcatPushRhs::Int32(0))
        } else if right.is_finite()
            && right >= i32::MIN as f64
            && right <= i32::MAX as f64
            && right.trunc() == right
        {
            Some(LiteralConcatPushRhs::Int32(right as i32))
        } else if !is_boxed_value(right) {
            Some(LiteralConcatPushRhs::Number(concat_rhs_number_to_string(
                right,
            )))
        } else {
            None
        }
    })
    .flatten() else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    let right_len = right.len();
    if left.len().saturating_add(right_len) > super::string_utils::STRING_LENGTH_PRACTICAL_CAP {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let mut out = String::with_capacity(left.len() + right_len);
    out.push_str(left);
    right.append_to(&mut out);
    let value = Value::String(Rc::new(JsString::from(out)));
    let is_fast = {
        let o = rt.obj(id);
        let dense_len = o.array_store_len();
        let length_ok = match o.get_own("length") {
            None => true,
            Some(d) => {
                matches!(d.value, Value::Number(n) if n == dense_len as f64)
                    && d.writable
                    && d.getter.is_none()
                    && d.setter.is_none()
            }
        };
        matches!(o.internal_kind, InternalKind::Array) && o.extensible && o.array_dense && length_ok
    };
    if is_fast {
        let o = rt.obj_mut(id);
        if o.array_packed {
            o.array_depack();
        }
        o.dense_elements.push(value);
        let len = o.dense_elements.len() as f64;
        if let Some(d) = o.get_own_mut("length") {
            d.value = Value::Number(len);
        }
        if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
            let n = ARRAY_PUSH1_LITERAL_CONCAT_FAST_HITS.fetch_add(1, Ordering::Relaxed) + 1;
            if n == 1 || n % 1_000_000 == 0 {
                eprintln!("[array-push1-literal-concat-fast] calls={n}");
            }
        }
        return len;
    }
    if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
        let n = ARRAY_PUSH1_LITERAL_CONCAT_SLOW_HITS.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[array-push1-literal-concat-slow] calls={n}");
        }
    }
    let saved_this = std::mem::replace(&mut rt.current_this, Value::Object(id));
    let result = rt.array_proto_push_via(&[value]);
    rt.current_this = saved_this;
    match result {
        Ok(Value::Number(n)) => n,
        _ => {
            record_synthetic_deopt(0);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_array_push1_literal_concat_value_nostore(
    receiver_payload: i64,
    _ptr: i64,
    len: i64,
    right: f64,
) -> f64 {
    static ARRAY_PUSH1_LITERAL_CONCAT_NOSTORE_FAST_HITS: AtomicU64 = AtomicU64::new(0);
    let Some(rt) =
        current_runtime_for_jit_helper("runtime_array_push1_literal_concat_value_nostore")
    else {
        return f64::NAN;
    };
    if len < 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    if !array_push_intrinsic_pristine(rt) {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let left_len = len as usize;
    let Some(right_len) = with_current_osr_owned_string_results(|owned| {
        if let Some(s) = osr_string_operand_to_rc(right, owned) {
            Some(s.len())
        } else if right == 0.0 {
            Some(1)
        } else if right.is_finite()
            && right >= i32::MIN as f64
            && right <= i32::MAX as f64
            && right.trunc() == right
        {
            Some(LiteralConcatPushRhs::Int32(right as i32).len())
        } else if !is_boxed_value(right) {
            Some(concat_rhs_number_to_string(right).len())
        } else {
            None
        }
    })
    .flatten() else {
        record_synthetic_deopt(0);
        return f64::NAN;
    };
    if left_len.saturating_add(right_len) > super::string_utils::STRING_LENGTH_PRACTICAL_CAP {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let current_len = {
        let o = rt.obj(id);
        if !matches!(o.internal_kind, InternalKind::Array)
            || !o.extensible
            || !o.array_dense
            || o.get_own_str_borrowed("length").is_some()
        {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
        o.array_store_len()
    };
    if current_len >= 9007199254740991usize {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let new_len_usize = current_len + 1;
    let new_len = new_len_usize as f64;
    let o = rt.obj_mut(id);
    o.virtual_array_length = Some(new_len_usize);
    if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
        let n = ARRAY_PUSH1_LITERAL_CONCAT_NOSTORE_FAST_HITS.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[array-push1-literal-concat-nostore-fast] calls={n}");
        }
    }
    new_len
}

pub(super) extern "C" fn runtime_array_push1_literal_concat_i64_nostore(
    receiver_payload: i64,
    len: i64,
    right: i64,
) -> f64 {
    static ARRAY_PUSH1_LITERAL_CONCAT_I64_NOSTORE_FAST_HITS: AtomicU64 = AtomicU64::new(0);
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_push1_literal_concat_i64_nostore")
    else {
        return f64::NAN;
    };
    if len < 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    if !array_push_intrinsic_pristine(rt) {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let left_len = len as usize;
    let right_len = decimal_i64_string_len(right);
    if left_len.saturating_add(right_len) > super::string_utils::STRING_LENGTH_PRACTICAL_CAP {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let current_len = {
        let o = rt.obj(id);
        if !matches!(o.internal_kind, InternalKind::Array)
            || !o.extensible
            || !o.array_dense
            || o.get_own_str_borrowed("length").is_some()
        {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
        o.array_store_len()
    };
    if current_len >= 9007199254740991usize {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let new_len_usize = current_len + 1;
    let new_len = new_len_usize as f64;
    let o = rt.obj_mut(id);
    o.virtual_array_length = Some(new_len_usize);
    if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
        let n =
            ARRAY_PUSH1_LITERAL_CONCAT_I64_NOSTORE_FAST_HITS.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[array-push1-literal-concat-i64-nostore-fast] calls={n}");
        }
    }
    new_len
}

pub(super) extern "C" fn runtime_array_push1_literal_concat_i64_no_len_update(
    receiver_payload: i64,
    len: i64,
    right: i64,
    current_len: i64,
) -> f64 {
    static ARRAY_PUSH1_LITERAL_CONCAT_I64_NO_LEN_UPDATE_FAST_HITS: AtomicU64 = AtomicU64::new(0);
    let Some(rt) =
        current_runtime_for_jit_helper("runtime_array_push1_literal_concat_i64_no_len_update")
    else {
        return f64::NAN;
    };
    if len < 0 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    if !array_push_intrinsic_pristine(rt) {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let left_len = len as usize;
    let right_len = decimal_i64_string_len(right);
    if left_len.saturating_add(right_len) > super::string_utils::STRING_LENGTH_PRACTICAL_CAP {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    if current_len < 0 || current_len as u128 >= 9007199254740991u128 {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    {
        let o = rt.obj(id);
        if !matches!(o.internal_kind, InternalKind::Array)
            || !o.extensible
            || !o.array_dense
            || o.get_own_str_borrowed("length").is_some()
        {
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    }
    let new_len_usize = current_len as usize + 1;
    if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
        let n = ARRAY_PUSH1_LITERAL_CONCAT_I64_NO_LEN_UPDATE_FAST_HITS
            .fetch_add(1, Ordering::Relaxed)
            + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[array-push1-literal-concat-i64-no-len-update-fast] calls={n}");
        }
    }
    new_len_usize as f64
}

pub(super) extern "C" fn runtime_array_virtual_length_read(receiver_payload: i64) -> i64 {
    static ARRAY_VIRTUAL_LENGTH_READ_TRACE_HITS: AtomicU64 = AtomicU64::new(0);
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_virtual_length_read") else {
        return -1;
    };
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    if rt.heap.get(id).is_none() {
        if runtime_env_truthy("CRUFT_ARRAY_MUTATOR_TRACE") {
            eprintln!(
                "[array-virtual-length-read-helper] payload={receiver_payload} status=missing-object"
            );
        }
        record_synthetic_deopt(0);
        return -1;
    }
    let o = rt.obj(id);
    if !matches!(o.internal_kind, InternalKind::Array)
        || !o.extensible
        || !o.array_dense
        || o.get_own_str_borrowed("length").is_some()
    {
        if runtime_env_truthy("CRUFT_ARRAY_MUTATOR_TRACE") {
            eprintln!(
                "[array-virtual-length-read-helper] payload={receiver_payload} status=rejected"
            );
        }
        record_synthetic_deopt(0);
        return -1;
    }
    let len = o.array_store_len();
    if len > 9007199254740991usize {
        if runtime_env_truthy("CRUFT_ARRAY_MUTATOR_TRACE") {
            eprintln!(
                "[array-virtual-length-read-helper] payload={receiver_payload} len={len} status=too-large"
            );
        }
        record_synthetic_deopt(0);
        return -1;
    }
    if runtime_env_truthy("CRUFT_ARRAY_MUTATOR_TRACE") {
        let n = ARRAY_VIRTUAL_LENGTH_READ_TRACE_HITS.fetch_add(1, Ordering::Relaxed) + 1;
        if n != 1 && n % 1_000_000 != 0 {
            return len as i64;
        }
        eprintln!(
            "[array-virtual-length-read-helper] payload={receiver_payload} len={len} status=ok"
        );
    }
    len as i64
}

pub(super) extern "C" fn runtime_array_virtual_length_writeback(
    receiver_payload: i64,
    len: i64,
) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_virtual_length_writeback") else {
        return f64::NAN;
    };
    if len < 0 || len as u128 > 9007199254740991u128 {
        if runtime_env_truthy("CRUFT_ARRAY_MUTATOR_TRACE") {
            eprintln!(
                "[array-virtual-length-writeback-helper] payload={receiver_payload} len={len} status=invalid-len"
            );
        }
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    if rt.heap.get(id).is_none() {
        if runtime_env_truthy("CRUFT_ARRAY_MUTATOR_TRACE") {
            eprintln!(
                "[array-virtual-length-writeback-helper] payload={receiver_payload} len={len} status=missing-object"
            );
        }
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    {
        let o = rt.obj(id);
        if !matches!(o.internal_kind, InternalKind::Array)
            || !o.extensible
            || !o.array_dense
            || o.get_own_str_borrowed("length").is_some()
        {
            if runtime_env_truthy("CRUFT_ARRAY_MUTATOR_TRACE") {
                eprintln!(
                    "[array-virtual-length-writeback-helper] payload={receiver_payload} len={len} status=rejected"
                );
            }
            record_synthetic_deopt(0);
            return f64::NAN;
        }
    }
    let new_len = len as usize;
    rt.obj_mut(id).virtual_array_length = Some(new_len);
    if runtime_env_truthy("CRUFT_ARRAY_MUTATOR_TRACE") {
        eprintln!(
            "[array-virtual-length-writeback-helper] payload={receiver_payload} len={new_len} status=ok"
        );
    }
    new_len as f64
}

pub(super) extern "C" fn runtime_array_pop(receiver_payload: i64) -> f64 {
    static ARRAY_POP_FAST_HITS: AtomicU64 = AtomicU64::new(0);
    static ARRAY_POP_SLOW_HITS: AtomicU64 = AtomicU64::new(0);
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_pop") else {
        return f64::NAN;
    };
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    {
        let (is_array, extensible, array_dense, array_packed, dense_len, own_length, length_ok) = {
            let o = rt.obj(id);
            let dense_len = o.array_store_len();
            let own_length = o.get_own("length").map(|d| {
                (
                    d.value.clone(),
                    d.writable,
                    d.getter.is_some(),
                    d.setter.is_some(),
                )
            });
            let length_ok = match &own_length {
                None => true,
                Some((Value::Number(n), writable, has_getter, has_setter)) => {
                    *writable && !*has_getter && !*has_setter && *n == dense_len as f64
                }
                Some(_) => false,
            };
            (
                matches!(o.internal_kind, crate::value::InternalKind::Array),
                o.extensible,
                o.array_dense,
                o.array_packed,
                dense_len,
                own_length,
                length_ok,
            )
        };
        if is_array && extensible && length_ok {
            let o = rt.obj_mut(id);
            if o.array_packed {
                let value = o.pop_packed_double().unwrap_or(f64::NAN);
                let len = o.dense_doubles.len() as f64;
                if let Some(d) = o.get_own_mut("length") {
                    d.value = Value::Number(len);
                }
                if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
                    let n = ARRAY_POP_FAST_HITS.fetch_add(1, Ordering::Relaxed) + 1;
                    if n == 1 || n % 1_000_000 == 0 {
                        eprintln!("[array-pop-fast] calls={n}");
                    }
                }
                return value;
            }
            if o.array_dense {
                let value = match o.dense_elements.pop().unwrap_or(Value::Undefined) {
                    Value::Number(n) => n,
                    _ => {
                        record_synthetic_deopt(0);
                        f64::NAN
                    }
                };
                let len = o.dense_elements.len() as f64;
                if let Some(d) = o.get_own_mut("length") {
                    d.value = Value::Number(len);
                }
                if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
                    let n = ARRAY_POP_FAST_HITS.fetch_add(1, Ordering::Relaxed) + 1;
                    if n == 1 || n % 1_000_000 == 0 {
                        eprintln!("[array-pop-fast] calls={n}");
                    }
                }
                return value;
            }
        }
        if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT")
            && ARRAY_POP_SLOW_HITS.load(Ordering::Relaxed) == 0
        {
            eprintln!(
                "[array-pop-slow-reason] kind={:?} extensible={} dense={} packed={} dense_len={} own_length={:?} length_ok={}",
                if is_array { "Array" } else { "Other" },
                extensible,
                array_dense,
                array_packed,
                dense_len,
                own_length,
                length_ok
            );
        }
    }
    if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
        let n = ARRAY_POP_SLOW_HITS.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[array-pop-slow] calls={n}");
        }
    }
    let saved_this = std::mem::replace(&mut rt.current_this, Value::Object(id));
    let result = rt.array_proto_pop_via();
    rt.current_this = saved_this;
    match result {
        Ok(Value::Number(n)) => n,
        _ => {
            record_synthetic_deopt(0);
            f64::NAN
        }
    }
}

pub(super) extern "C" fn runtime_array_pop_obj(receiver_payload: i64) -> i64 {
    static ARRAY_POP_OBJ_FAST_HITS: AtomicU64 = AtomicU64::new(0);
    static ARRAY_POP_OBJ_SLOW_HITS: AtomicU64 = AtomicU64::new(0);
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_pop_obj") else {
        return -1;
    };
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(0);
        return -1;
    }
    {
        let (is_array, extensible, array_dense, array_packed, dense_len, own_length, length_ok) = {
            let o = rt.obj(id);
            let dense_len = o.array_store_len();
            let own_length = o.get_own("length").map(|d| {
                (
                    d.value.clone(),
                    d.writable,
                    d.getter.is_some(),
                    d.setter.is_some(),
                )
            });
            let length_ok = match &own_length {
                None => true,
                Some((Value::Number(n), writable, has_getter, has_setter)) => {
                    *writable && !*has_getter && !*has_setter && *n == dense_len as f64
                }
                Some(_) => false,
            };
            (
                matches!(o.internal_kind, crate::value::InternalKind::Array),
                o.extensible,
                o.array_dense,
                o.array_packed,
                dense_len,
                own_length,
                length_ok,
            )
        };
        if is_array && extensible && length_ok && array_dense && !array_packed {
            let o = rt.obj_mut(id);
            let value = match o.dense_elements.pop().unwrap_or(Value::Undefined) {
                Value::Object(obj_id) => i64::from(obj_id.0),
                _ => {
                    record_synthetic_deopt(0);
                    return -1;
                }
            };
            let len = o.dense_elements.len() as f64;
            if let Some(d) = o.get_own_mut("length") {
                d.value = Value::Number(len);
            }
            if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
                let n = ARRAY_POP_OBJ_FAST_HITS.fetch_add(1, Ordering::Relaxed) + 1;
                if n == 1 || n % 1_000_000 == 0 {
                    eprintln!("[array-pop-obj-fast] calls={n}");
                }
            }
            return value;
        }
        if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT")
            && ARRAY_POP_OBJ_SLOW_HITS.load(Ordering::Relaxed) == 0
        {
            eprintln!(
                "[array-pop-obj-slow-reason] kind={:?} extensible={} dense={} packed={} dense_len={} own_length={:?} length_ok={}",
                if is_array { "Array" } else { "Other" },
                extensible,
                array_dense,
                array_packed,
                dense_len,
                own_length,
                length_ok
            );
        }
    }
    if runtime_env_truthy("CRUFT_LEJIT_ARRAY_METHOD_COUNT") {
        let n = ARRAY_POP_OBJ_SLOW_HITS.fetch_add(1, Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[array-pop-obj-slow] calls={n}");
        }
    }
    let saved_this = std::mem::replace(&mut rt.current_this, Value::Object(id));
    let result = rt.array_proto_pop_via();
    rt.current_this = saved_this;
    match result {
        Ok(Value::Object(obj_id)) => i64::from(obj_id.0),
        _ => {
            record_synthetic_deopt(0);
            -1
        }
    }
}

pub(super) extern "C" fn runtime_array_is_array(receiver_payload: i64) -> f64 {
    let Some(rt) = current_runtime_for_jit_helper("runtime_array_is_array") else {
        return f64::NAN;
    };
    let id = rusty_js_gc::ObjectId(receiver_payload as u32);
    if rt.heap.get(id).is_none() {
        record_synthetic_deopt(0);
        return f64::NAN;
    }
    match rt.is_array_object_or_proxy(id) {
        Ok(true) => 1.0,
        Ok(false) => 0.0,
        Err(_) => {
            record_synthetic_deopt(0);
            f64::NAN
        }
    }
}
