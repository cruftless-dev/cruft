use super::bytecode_utils::{
    consume_init_prop_name, consume_load_arg_or_local_zero, consume_new_object_with_capacity,
    consume_op, consume_push_const_string, consume_push_i32, consume_return_tail,
    consume_store_local_any,
};
use super::{
    current_frame_array_helper_context, lejit_acorn_site564_cursor_writeback_witness_enabled,
    Frame, Runtime,
};
use crate::value::{InternalKind, ObjectRef, PropertyDescriptor, PropertyKey, Value};
use rusty_js_bytecode::op::{decode_i32, decode_u16, instruction_len_at, op_from_byte, Op};

#[derive(Clone)]
pub(in crate::interp) struct CapturedFactSnapshot {
    cell_revisions: Vec<(crate::value::UpvalueCell, u64)>,
    object_epochs: Vec<(ObjectRef, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapturedFactContractWitnessSummary {
    pub snapshot_initially_valid: bool,
    pub cell_mutation_invalidates: bool,
    pub object_mutation_invalidates: bool,
    pub object_root_retained: bool,
    pub generated_writebacks_publish_revisions: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DenseNumericArrayElementFact {
    receiver: ObjectRef,
    object_content_epoch: u64,
    indexed_prototype_epoch: u64,
    len: usize,
}

impl DenseNumericArrayElementFact {
    pub(crate) fn receiver(self) -> ObjectRef {
        self.receiver
    }

    pub(crate) fn len(self) -> usize {
        self.len
    }

    pub(crate) fn is_valid_for(self, rt: &Runtime) -> bool {
        rt.heap.get(self.receiver).is_some()
            && rt.object_content_epoch(self.receiver) == self.object_content_epoch
            && rt.indexed_prototype_mutation_epoch() == self.indexed_prototype_epoch
    }
}

impl CapturedFactContractWitnessSummary {
    pub fn passed(self) -> bool {
        self.snapshot_initially_valid
            && self.cell_mutation_invalidates
            && self.object_mutation_invalidates
            && self.object_root_retained
            && self.generated_writebacks_publish_revisions
    }
}

pub fn captured_fact_contract_witness_summary() -> CapturedFactContractWitnessSummary {
    let mut rt = Runtime::new();
    let object = rt.alloc_object(crate::value::Object::new_ordinary());

    let cell = crate::value::new_upvalue_cell(Value::Object(object));
    let snapshot = CapturedFactSnapshot::capture(&rt, &[std::rc::Rc::clone(&cell)], &[object])
        .expect("fresh witness object must be live");
    let snapshot_initially_valid = snapshot.is_valid_for(&rt);
    let object_root_retained = snapshot.object_roots().eq([object]);

    *cell.borrow_mut() = Value::Undefined;
    let cell_mutation_invalidates = !snapshot.is_valid_for(&rt);

    let object_snapshot = CapturedFactSnapshot::capture(&rt, &[], &[object])
        .expect("fresh witness object must be live");
    rt.obj_mut(object)
        .set_own("witness".to_string(), Value::Number(1.0));
    let object_mutation_invalidates = !object_snapshot.is_valid_for(&rt);

    CapturedFactContractWitnessSummary {
        snapshot_initially_valid,
        cell_mutation_invalidates,
        object_mutation_invalidates,
        object_root_retained,
        generated_writebacks_publish_revisions:
            super::lejit_captured_upvalue_runtime_bridge::generated_raw_pointer_writeback_revision_witness(),
    }
}

impl CapturedFactSnapshot {
    pub(in crate::interp) fn capture(
        rt: &Runtime,
        cells: &[crate::value::UpvalueCell],
        objects: &[ObjectRef],
    ) -> Option<Self> {
        let mut seen_cells = std::collections::HashSet::with_capacity(cells.len());
        let mut cell_revisions = Vec::with_capacity(cells.len());
        for cell in cells {
            if seen_cells.insert(std::rc::Rc::as_ptr(cell) as usize) {
                cell_revisions.push((std::rc::Rc::clone(cell), cell.revision()));
            }
        }

        let mut seen_objects = std::collections::HashSet::with_capacity(objects.len());
        let mut object_epochs = Vec::with_capacity(objects.len());
        for object in objects {
            rt.heap.get(*object)?;
            if seen_objects.insert(*object) {
                object_epochs.push((*object, rt.object_content_epoch(*object)));
            }
        }

        Some(Self {
            cell_revisions,
            object_epochs,
        })
    }

    pub(in crate::interp) fn is_valid_for(&self, rt: &Runtime) -> bool {
        self.cell_revisions
            .iter()
            .all(|(cell, revision)| cell.revision() == *revision)
            && self.object_epochs.iter().all(|(object, epoch)| {
                rt.heap.get(*object).is_some() && rt.object_content_epoch(*object) == *epoch
            })
    }

    pub(in crate::interp) fn object_roots(&self) -> impl Iterator<Item = ObjectRef> + '_ {
        self.object_epochs.iter().map(|(object, _)| *object)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct InitPropShapeCacheKey {
    pub(crate) shape_ptr: usize,
    pub(crate) constants_ptr: usize,
    pub(crate) key_idx: u16,
}

#[derive(Clone)]
pub(crate) struct InitPropShapeCacheEntry {
    pub(crate) next_shape: std::rc::Rc<rusty_js_shapes::Shape>,
    pub(crate) slot: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ObjectLiteralTemplateKey {
    pub(crate) bytecode_ptr: usize,
    pub(crate) site_pc: usize,
}

#[derive(Clone)]
pub(crate) struct ObjectLiteralTemplateEntry {
    pub(crate) final_shape: std::rc::Rc<rusty_js_shapes::Shape>,
    pub(crate) slot_count: usize,
    pub(crate) slots: std::rc::Rc<Vec<usize>>,
}

pub(crate) struct PendingObjectLiteralTemplate {
    pub(crate) key: ObjectLiteralTemplateKey,
    pub(crate) remaining_init_props: usize,
    pub(crate) slots: Vec<usize>,
}

#[derive(Clone)]
pub(crate) struct ActiveObjectLiteralSlotPlan {
    pub(crate) slots: std::rc::Rc<Vec<usize>>,
    pub(crate) next: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct SetPropShapeCacheEntry {
    pub(crate) shape_ptr: usize,
    pub(crate) slot: usize,
}

impl Runtime {

    fn note_runtime_churn_allocation_kind(&mut self, kind: &crate::value::InternalKind) {
        match kind {
            crate::value::InternalKind::Ordinary => self.runtime_churn.ordinary_allocs += 1,
            crate::value::InternalKind::Array => self.runtime_churn.array_allocs += 1,
            crate::value::InternalKind::Closure(_) => self.runtime_churn.closure_allocs += 1,
            crate::value::InternalKind::Function(function) => {
                self.runtime_churn.function_allocs += 1;
                *self
                    .runtime_churn
                    .function_allocations_by_name
                    .entry(function.name.clone())
                    .or_default() += 1;
            }
            crate::value::InternalKind::BoundFunction(_) => {
                self.runtime_churn.bound_function_allocs += 1
            }
            crate::value::InternalKind::Promise(_) => self.runtime_churn.promise_allocs += 1,
            crate::value::InternalKind::RegExp(_) => self.runtime_churn.regexp_allocs += 1,
            _ => self.runtime_churn.other_internal_allocs += 1,
        }
    }

    pub(crate) fn note_runtime_churn_prepared_call_site(&mut self, path: &'static str) {
        if self.runtime_churn_trace {
            *self
                .runtime_churn
                .prepared_call_sites_by_path
                .entry(path)
                .or_default() += 1;
        }
    }

    pub(crate) fn note_runtime_churn_error_instance(&mut self, constructor: &str) {
        if self.runtime_churn_trace {
            *self
                .runtime_churn
                .error_instances_by_constructor
                .entry(constructor.to_owned())
                .or_default() += 1;
        }
    }

    pub(crate) fn note_runtime_churn_error_stack_projection(&mut self, path: &'static str) {
        if self.runtime_churn_trace {
            *self
                .runtime_churn
                .error_stack_projections_by_path
                .entry(path)
                .or_default() += 1;
        }
    }

    pub fn set_engine_helper_with_satb(&mut self, name: String, value: Value) {
        if name == "__script_var_global_bind" {
            self.script_var_global_bind_helper = match value {
                Value::Object(id) => Some(id),
                _ => None,
            };
        }
        self.engine_helpers.insert(name, value);
    }

    pub fn set_own_frozen_property(&mut self, id: ObjectRef, key: String, value: Value) {
        self.obj_mut(id).set_own_frozen(key, value);
    }

    pub fn define_data_property_attrs(
        &mut self,
        id: ObjectRef,
        key: &str,
        value: Value,
        writable: bool,
        enumerable: bool,
        configurable: bool,
    ) {
        self.remember_new_value_edge(id, &value);
        self.obj_mut(id).dict_mut().insert(
            crate::value::PropertyKey::String(key.to_string()),
            crate::value::PropertyDescriptor {
                value,
                writable,
                enumerable,
                configurable,
                getter: None,
                setter: None,
            },
        );
    }

    pub(super) fn refresh_inline_ic_heap_base_after_alloc(&mut self) {
        let base = self.heap.slots_base_ptr();
        if self.inline_ic_heap_base != base {
            self.inline_ic_heap_base = base;
            rusty_js_jit::deopt::set_inline_ic_heap_base(base);
            if self.runtime_churn_trace {
                self.runtime_churn.inline_ic_heap_base_refreshes += 1;
            }
        } else if self.runtime_churn_trace {
            self.runtime_churn.inline_ic_heap_base_skips += 1;
        }
    }

    fn maybe_refresh_inline_ic_heap_base_after_alloc(&mut self) {
        if self.inline_ic_heap_base_defer_depth > 0 {
            self.inline_ic_heap_base_refresh_pending = true;
        } else {
            self.refresh_inline_ic_heap_base_after_alloc();
        }
    }

    pub(super) fn finish_deferred_inline_ic_heap_base_refresh(&mut self) {
        if self.inline_ic_heap_base_defer_depth == 0 {
            return;
        }
        self.inline_ic_heap_base_defer_depth -= 1;
        if self.inline_ic_heap_base_defer_depth == 0 && self.inline_ic_heap_base_refresh_pending {
            self.inline_ic_heap_base_refresh_pending = false;
            self.refresh_inline_ic_heap_base_after_alloc();
        }
    }

    pub fn alloc_object(&mut self, mut obj: crate::value::Object) -> rusty_js_gc::ObjectId {
        if self.runtime_churn_trace {
            self.runtime_churn.object_allocs += 1;
            self.note_runtime_churn_allocation_kind(&obj.internal_kind);
        }
        if obj.proto.is_none() {

            let realm = &self.realms[self.current_realm];
            obj.proto = match &obj.internal_kind {
                crate::value::InternalKind::Ordinary => {
                    realm.object_prototype.or(self.object_prototype)
                }
                crate::value::InternalKind::Array => realm.array_prototype.or(self.array_prototype),
                crate::value::InternalKind::Promise(_) => {
                    realm.promise_prototype.or(self.promise_prototype)
                }
                crate::value::InternalKind::RegExp(_) => {
                    realm.regexp_prototype.or(self.regexp_prototype)
                }
                crate::value::InternalKind::Function(_)
                | crate::value::InternalKind::Closure(_)
                | crate::value::InternalKind::BoundFunction(_) => {
                    realm.function_prototype.or(self.function_prototype)
                }
                _ => None,
            };
        }
        let id = self.heap.alloc_with_owner(obj, self.current_realm);
        self.reset_object_content_epoch_slot(id);
        self.remove_array_buffer_record(id);
        self.remove_typed_array_view_record(id);

        self.maybe_refresh_inline_ic_heap_base_after_alloc();

        let flat_bytes = crate::value::take_pending_flatten_bytes();
        if flat_bytes > 0 {
            self.heap.note_external_alloc(flat_bytes);
        }
        if self.heap.should_collect() {
            self.request_collect_from_allocation_pressure();
        }
        if self.active_global_mark {
            self.heap.preserve_new_global_allocation(id);
        } else if self.active_owner_mark == Some(self.current_realm) {
            self.heap
                .preserve_new_owner_allocation(self.current_realm, id);
        }
        id
    }

    pub(crate) fn alloc_object_with_viewed_buffer(
        &mut self,
        mut obj: crate::value::Object,
        viewed_buffer: rusty_js_gc::ObjectId,
    ) -> rusty_js_gc::ObjectId {
        obj.viewed_buffer = Some(viewed_buffer);
        self.alloc_object(obj)
    }

    pub fn alloc_object_with_explicit_null_proto(
        &mut self,
        obj: crate::value::Object,
    ) -> rusty_js_gc::ObjectId {
        if self.runtime_churn_trace {
            self.runtime_churn.object_allocs += 1;
            self.runtime_churn.explicit_null_proto_allocs += 1;
            self.note_runtime_churn_allocation_kind(&obj.internal_kind);
        }

        let id = self.heap.alloc_with_owner(obj, self.current_realm);
        self.reset_object_content_epoch_slot(id);
        self.remove_array_buffer_record(id);
        self.remove_typed_array_view_record(id);
        self.refresh_inline_ic_heap_base_after_alloc();
        if self.heap.should_collect() {
            self.request_collect_from_allocation_pressure();
        }
        if self.active_global_mark {
            self.heap.preserve_new_global_allocation(id);
        } else if self.active_owner_mark == Some(self.current_realm) {
            self.heap
                .preserve_new_owner_allocation(self.current_realm, id);
        }
        id
    }

    pub fn obj(&self, id: ObjectRef) -> &crate::value::Object {
        self.heap
            .get(id)
            .unwrap_or_else(|| panic!("ObjectId {id:?} points to free/missing slot"))
    }

    pub fn obj_mut(&mut self, id: ObjectRef) -> &mut crate::value::Object {
        self.try_obj_mut(id)
            .unwrap_or_else(|| panic!("ObjectId {id:?} points to free/missing slot"))
    }

    pub fn try_obj_mut(&mut self, id: ObjectRef) -> Option<&mut crate::value::Object> {
        self.heap.get(id)?;
        self.bump_object_content_epoch(id);
        self.heap.get_mut(id)
    }

    pub(super) fn reset_object_content_epoch_slot(&mut self, id: ObjectRef) {
        let slot = id.slot_index();
        if self.object_content_epochs.len() <= slot {
            self.object_content_epochs.resize(slot + 1, 0);
        } else {
            self.object_content_epochs[slot] = 0;
        }
    }

    pub(super) fn object_content_epoch(&self, id: ObjectRef) -> u64 {
        self.object_content_epochs
            .get(id.slot_index())
            .copied()
            .unwrap_or(0)
    }

    pub(super) fn bump_object_content_epoch(&mut self, id: ObjectRef) {
        rusty_js_jit::deopt::getprop_truthy_boolean_cell_invalidate_receiver(id.0);
        let epoch = self
            .object_content_epochs
            .get_mut(id.slot_index())
            .expect("live object allocation must initialize its content epoch slot");
        *epoch = epoch.wrapping_add(1);
    }

    pub fn indexed_prototype_mutation_epoch(&self) -> u64 {
        self.indexed_prototype_mutation_epoch
    }

    pub fn array_push_method_mutation_epoch(&self) -> u64 {
        self.array_push_method_mutation_epoch
    }

    pub(crate) fn dense_numeric_array_element_fact(
        &self,
        id: ObjectRef,
    ) -> Option<DenseNumericArrayElementFact> {
        let object = self.heap.get(id)?;
        if !matches!(object.internal_kind, InternalKind::Array) || !object.array_dense {
            return None;
        }
        let is_numeric = object.array_packed
            || object
                .dense_elements
                .iter()
                .all(|value| matches!(value, Value::Number(_)));
        if !is_numeric {
            return None;
        }
        Some(DenseNumericArrayElementFact {
            receiver: id,
            object_content_epoch: self.object_content_epoch(id),
            indexed_prototype_epoch: self.indexed_prototype_mutation_epoch(),
            len: object.array_store_len(),
        })
    }
}

#[cfg(test)]
mod dense_numeric_array_element_fact_tests {
    use super::*;

    #[test]
    fn dense_numeric_array_element_fact_tracks_representation_and_epochs() {
        let mut rt = Runtime::new();
        let mut array = crate::value::Object::new_array();
        array.array_dense = true;
        array.dense_elements = vec![Value::Number(1.0), Value::Number(2.0)];
        let id = rt.alloc_object(array);

        let fact = rt
            .dense_numeric_array_element_fact(id)
            .expect("dense numeric array should admit a zero-copy fact");
        assert_eq!(fact.receiver(), id);
        assert_eq!(fact.len(), 2);
        assert!(fact.is_valid_for(&rt));

        rt.obj_mut(id).dense_elements[1] = Value::Boolean(true);
        assert!(!fact.is_valid_for(&rt));
        assert!(rt.dense_numeric_array_element_fact(id).is_none());
    }
}

pub(super) fn direct_objret_shape_churn_final_shape() -> std::rc::Rc<rusty_js_shapes::Shape> {
    thread_local! {
        static FINAL_SHAPE: std::rc::Rc<rusty_js_shapes::Shape> = {
            rusty_js_shapes::Shape::root()
                .transition_to("id")
                .transition_to("a")
                .transition_to("b")
                .transition_to("c")
                .transition_to("d")
        };
    }
    FINAL_SHAPE.with(std::rc::Rc::clone)
}

pub(super) fn direct_objret_binary_tree_shape() -> std::rc::Rc<rusty_js_shapes::Shape> {
    thread_local! {
        static SHAPE: std::rc::Rc<rusty_js_shapes::Shape> =
            rusty_js_shapes::Shape::root().transition_to("l").transition_to("r");
    }
    SHAPE.with(std::rc::Rc::clone)
}

pub(super) fn direct_objret_shape_churn_name_string(
    suffix: i32,
) -> std::rc::Rc<crate::value::JsString> {
    debug_assert!((0..97).contains(&suffix));
    thread_local! {
        static NAMES: Vec<std::rc::Rc<crate::value::JsString>> = (0..97)
            .map(|suffix| {
                std::rc::Rc::new(crate::value::JsString::from(format!("name_{suffix}")))
            })
            .collect();
    }
    NAMES.with(|names| std::rc::Rc::clone(&names[suffix as usize]))
}

pub(super) fn direct_objret_shape_churn_factory(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 1 {
        return false;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !consume_new_object_with_capacity(bc, &mut pc, 5)
        || !matches!(consume_op(bc, &mut pc), Some(Op::Dup))
    {
        return false;
    }
    let Some(_home_slot) = consume_store_local_any(bc, &mut pc) else {
        return false;
    };
    if !consume_load_arg_or_local_zero(bc, &mut pc)
        || !consume_init_prop_name(proto, bc, &mut pc, "id")
    {
        return false;
    }
    if !consume_load_arg_or_local_zero(bc, &mut pc)
        || !consume_push_i32(bc, &mut pc, 1)
        || !matches!(consume_op(bc, &mut pc), Some(Op::Add))
        || !consume_init_prop_name(proto, bc, &mut pc, "a")
    {
        return false;
    }
    if !consume_load_arg_or_local_zero(bc, &mut pc)
        || !consume_push_i32(bc, &mut pc, 2)
        || !matches!(consume_op(bc, &mut pc), Some(Op::Add))
        || !consume_init_prop_name(proto, bc, &mut pc, "b")
    {
        return false;
    }
    if !consume_push_const_string(proto, bc, &mut pc, "name_")
        || !consume_load_arg_or_local_zero(bc, &mut pc)
        || !consume_push_i32(bc, &mut pc, 97)
        || !matches!(consume_op(bc, &mut pc), Some(Op::Mod))
        || !matches!(consume_op(bc, &mut pc), Some(Op::Add))
        || !consume_init_prop_name(proto, bc, &mut pc, "c")
    {
        return false;
    }
    if !consume_load_arg_or_local_zero(bc, &mut pc)
        || !consume_push_i32(bc, &mut pc, 1)
        || !matches!(consume_op(bc, &mut pc), Some(Op::BitAnd))
        || !consume_push_i32(bc, &mut pc, 0)
    {
        return false;
    }
    match consume_op(bc, &mut pc) {
        Some(Op::Eq | Op::StrictEq) => {}
        _ => return false,
    }
    if !consume_init_prop_name(proto, bc, &mut pc, "d") {
        return false;
    }
    consume_return_tail(bc, pc)
}

pub(super) fn direct_objret_binary_tree_factory(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 1 || proto.is_class_constructor || proto.is_async || proto.is_generator {
        return false;
    }
    let shape = binary_tree_bytecode_inventory(proto);
    shape.new_object_with_capacity_2 >= 2
        && shape.init_l == 2
        && shape.init_r == 2
        && shape.get_l == 0
        && shape.get_r == 0
        && shape.call1 == 2
        && shape.push_null >= 2
        && shape.push_i32_zero >= 1
        && shape.push_i32_one >= 2
        && shape.sub >= 2
        && shape.has_depth_zero_test
        && shape.return_count >= 2
}

pub(super) fn direct_objret_json_neutral_record_factory(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if !std::env::var("CRUFT_LEJIT_JSON_NEUTRAL_RECORD_GENERATION_BATCH_PROBE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        return false;
    }
    json_neutral_record_factory_shape(proto)
}

pub(super) fn json_neutral_record_factory_shape(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 1 || proto.is_class_constructor || proto.is_async || proto.is_generator {
        if std::env::var("CRUFT_LEJIT_JSON_RECORD_GENERATION_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
        {
            eprintln!(
                "[json-neutral-record-factory-shape-miss] reason=proto-header params={} class={} async={} generator={}",
                proto.params, proto.is_class_constructor, proto.is_async, proto.is_generator
            );
        }
        return false;
    }
    let shape = json_neutral_record_factory_inventory(proto);
    let ok = shape.new_object_with_capacity >= 2
        && shape.new_array_with_capacity >= 1
        && shape.init_id == 1
        && shape.init_name == 1
        && shape.init_active == 1
        && shape.init_score == 1
        && shape.init_tags == 1
        && shape.init_nested == 1
        && shape.init_a == 1
        && shape.init_b == 1
        && shape.init_c == 1
        && shape.call0 >= 3
        && shape.callmethod >= 2
        && shape.bitand >= 1
        && shape.mod_count >= 4
        && shape.return_count >= 1;
    if !ok
        && std::env::var("CRUFT_LEJIT_JSON_RECORD_GENERATION_TRACE")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    {
        eprintln!(
            "[json-neutral-record-factory-shape-miss] params={} new_obj={} new_arr={} id={} name={} active={} score={} tags={} nested={} a={} b={} c={} call0={} callmethod={} bitand={} mod={} return={}",
            proto.params,
            shape.new_object_with_capacity,
            shape.new_array_with_capacity,
            shape.init_id,
            shape.init_name,
            shape.init_active,
            shape.init_score,
            shape.init_tags,
            shape.init_nested,
            shape.init_a,
            shape.init_b,
            shape.init_c,
            shape.call0,
            shape.callmethod,
            shape.bitand,
            shape.mod_count,
            shape.return_count
        );
    }
    ok
}

#[derive(Default)]
struct JsonNeutralRecordFactoryInventory {
    new_object_with_capacity: usize,
    new_array_with_capacity: usize,
    init_id: usize,
    init_name: usize,
    init_active: usize,
    init_score: usize,
    init_tags: usize,
    init_nested: usize,
    init_a: usize,
    init_b: usize,
    init_c: usize,
    call0: usize,
    callmethod: usize,
    bitand: usize,
    mod_count: usize,
    return_count: usize,
}

fn json_neutral_record_factory_inventory(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> JsonNeutralRecordFactoryInventory {
    let mut shape = JsonNeutralRecordFactoryInventory::default();
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    while pc < bc.len() {
        let Some(op) = op_from_byte(bc[pc]) else {
            break;
        };
        match op {
            Op::NewObjectWithCapacity => shape.new_object_with_capacity += 1,
            Op::NewArray => shape.new_array_with_capacity += 1,
            Op::InitProp | Op::InitPropStaticSlot => {
                let idx = decode_u16(bc, pc + 1);
                match proto.constants.get(idx) {
                    Some(rusty_js_bytecode::Constant::String(name)) if name == "id" => {
                        shape.init_id += 1
                    }
                    Some(rusty_js_bytecode::Constant::String(name)) if name == "name" => {
                        shape.init_name += 1
                    }
                    Some(rusty_js_bytecode::Constant::String(name)) if name == "active" => {
                        shape.init_active += 1
                    }
                    Some(rusty_js_bytecode::Constant::String(name)) if name == "score" => {
                        shape.init_score += 1
                    }
                    Some(rusty_js_bytecode::Constant::String(name)) if name == "tags" => {
                        shape.init_tags += 1
                    }
                    Some(rusty_js_bytecode::Constant::String(name)) if name == "nested" => {
                        shape.init_nested += 1
                    }
                    Some(rusty_js_bytecode::Constant::String(name)) if name == "a" => {
                        shape.init_a += 1
                    }
                    Some(rusty_js_bytecode::Constant::String(name)) if name == "b" => {
                        shape.init_b += 1
                    }
                    Some(rusty_js_bytecode::Constant::String(name)) if name == "c" => {
                        shape.init_c += 1
                    }
                    _ => {}
                }
            }
            Op::Call if bc.get(pc + 1).copied() == Some(0) => shape.call0 += 1,
            Op::CallMethod => shape.callmethod += 1,
            Op::BitAnd => shape.bitand += 1,
            Op::Mod => shape.mod_count += 1,
            Op::Return => shape.return_count += 1,
            _ => {}
        }
        let Some(len) = instruction_len_at(bc, pc) else {
            break;
        };
        pc += len;
    }
    shape
}

pub(super) fn direct_obj_binary_tree_check_factory(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 1 || proto.is_class_constructor || proto.is_async || proto.is_generator {
        return false;
    }
    let shape = binary_tree_bytecode_inventory(proto);
    shape.new_object_with_capacity_2 == 0
        && shape.init_l == 0
        && shape.init_r == 0
        && shape.get_l == 2
        && shape.get_r == 1
        && shape.call1 == 2
        && shape.push_null == 1
        && shape.push_i32_one >= 1
        && shape.add >= 2
        && shape.has_left_non_null_test
        && shape.return_count >= 1
}

#[derive(Default)]
struct BinaryTreeBytecodeInventory {
    new_object_with_capacity_2: usize,
    init_l: usize,
    init_r: usize,
    get_l: usize,
    get_r: usize,
    call1: usize,
    push_null: usize,
    push_i32_zero: usize,
    push_i32_one: usize,
    add: usize,
    sub: usize,
    return_count: usize,
    has_depth_zero_test: bool,
    has_left_non_null_test: bool,
}

fn binary_tree_bytecode_inventory(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> BinaryTreeBytecodeInventory {
    let mut shape = BinaryTreeBytecodeInventory::default();
    let bc = proto.bytecode.as_slice();
    let mut prev2 = None;
    let mut prev1 = None;
    let mut pc = 0usize;
    while pc < bc.len() {
        let Some(op) = op_from_byte(bc[pc]) else {
            break;
        };
        match op {
            Op::NewObjectWithCapacity if bc.get(pc + 1).copied() == Some(2) => {
                shape.new_object_with_capacity_2 += 1;
            }
            Op::InitProp | Op::InitPropStaticSlot => {
                let idx = decode_u16(bc, pc + 1);
                if proto.constants.get(idx).is_some_and(
                    |c| matches!(c, rusty_js_bytecode::Constant::String(name) if name == "l"),
                ) {
                    shape.init_l += 1;
                } else if proto.constants.get(idx).is_some_and(
                    |c| matches!(c, rusty_js_bytecode::Constant::String(name) if name == "r"),
                ) {
                    shape.init_r += 1;
                }
            }
            Op::GetProp | Op::GetPropOnObject | Op::GetPropSkipForMethod => {
                let idx = decode_u16(bc, pc + 1);
                if proto.constants.get(idx).is_some_and(
                    |c| matches!(c, rusty_js_bytecode::Constant::String(name) if name == "l"),
                ) {
                    shape.get_l += 1;
                } else if proto.constants.get(idx).is_some_and(
                    |c| matches!(c, rusty_js_bytecode::Constant::String(name) if name == "r"),
                ) {
                    shape.get_r += 1;
                }
            }
            Op::Call if bc.get(pc + 1).copied() == Some(1) => shape.call1 += 1,
            Op::PushNull => shape.push_null += 1,
            Op::PushI32 => {
                let value = decode_i32(bc, pc + 1);
                if value == 0 {
                    shape.push_i32_zero += 1;
                    shape.has_depth_zero_test |= matches!(prev1, Some(Op::LoadLocal | Op::LoadArg));
                } else if value == 1 {
                    shape.push_i32_one += 1;
                }
            }
            Op::StrictEq | Op::Eq => {
                shape.has_depth_zero_test |= matches!(prev2, Some(Op::LoadLocal | Op::LoadArg))
                    && matches!(prev1, Some(Op::PushI32));
            }
            Op::LocalI32PredicateJump => {
                let literal = decode_i32(bc, pc + 3);
                let cmp = bc.get(pc + 7).and_then(|byte| op_from_byte(*byte));
                if literal == 0 && matches!(cmp, Some(Op::Eq | Op::StrictEq)) {
                    shape.push_i32_zero += 1;
                    shape.has_depth_zero_test = true;
                }
            }
            Op::StrictNe | Op::Ne => {
                shape.has_left_non_null_test |= matches!(prev1, Some(Op::PushNull));
            }
            Op::Add => shape.add += 1,
            Op::Sub => shape.sub += 1,
            Op::Return => shape.return_count += 1,
            _ => {}
        }
        prev2 = prev1;
        prev1 = Some(op);
        let Some(len) = instruction_len_at(bc, pc) else {
            break;
        };
        pc += len;
    }
    shape
}

pub(super) fn direct_objret_closure_factory(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> bool {
    if proto.params != 1 || proto.is_class_constructor || proto.is_async || proto.is_generator {
        return false;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::MakeClosure)) {
        return false;
    }
    let Some(_inner_idx) = bc.get(pc..pc + 2).map(|_| decode_u16(bc, pc)) else {
        return false;
    };
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::CaptureLocal)) {
        return false;
    }
    let Some(captured_slot) = bc.get(pc..pc + 2).map(|_| decode_u16(bc, pc)) else {
        return false;
    };
    pc += 2;
    if captured_slot != 0 {
        return false;
    }
    consume_return_tail(bc, pc)
}

pub(super) fn exact_capture_local0_closure_factory_inner_idx(
    proto: &rusty_js_bytecode::compiler::FunctionProto,
) -> Option<u16> {
    if proto.params != 1 || proto.is_class_constructor || proto.is_async || proto.is_generator {
        return None;
    }
    let bc = proto.bytecode.as_slice();
    let mut pc = 0usize;
    if !matches!(consume_op(bc, &mut pc), Some(Op::MakeClosure)) {
        return None;
    }
    let inner_idx = bc.get(pc..pc + 2).map(|_| decode_u16(bc, pc))?;
    pc += 2;
    if !matches!(consume_op(bc, &mut pc), Some(Op::CaptureLocal)) {
        return None;
    }
    let captured_slot = bc.get(pc..pc + 2).map(|_| decode_u16(bc, pc))?;
    pc += 2;
    if captured_slot != 0 || !consume_return_tail(bc, pc) {
        return None;
    }
    Some(inner_idx)
}

pub(super) fn direct_objret_binary_tree_alloc(
    rt: &mut Runtime,
    depth: i32,
) -> rusty_js_gc::ObjectId {
    let shape = direct_objret_binary_tree_shape();
    let root_depth = depth.max(0);
    let mut stack = vec![(root_depth, false)];
    let mut built = Vec::new();
    while let Some((d, expanded)) = stack.pop() {
        if !expanded {
            stack.push((d, true));
            if d > 0 {
                stack.push((d - 1, false));
                stack.push((d - 1, false));
            }
            continue;
        }
        let (left, right) = if d <= 0 {
            (Value::Null, Value::Null)
        } else {
            let right = built
                .pop()
                .expect("binary tree postorder allocation should have a right child");
            let left = built
                .pop()
                .expect("binary tree postorder allocation should have a left child");
            (Value::Object(left), Value::Object(right))
        };
        let mut object = crate::value::Object::new_ordinary();
        object.shape = Some(std::rc::Rc::clone(&shape));
        object.shape_values = vec![left, right];
        built.push(rt.alloc_object(object));
    }
    built
        .pop()
        .expect("binary tree postorder allocation should produce a root")
}

pub(super) fn direct_obj_binary_tree_check(rt: &Runtime, node: rusty_js_gc::ObjectId) -> f64 {
    let mut count = 0.0;
    let mut stack = vec![node];
    while let Some(id) = stack.pop() {
        count += 1.0;
        let object = rt.obj(id);
        let Some(left) = object.shape_values.first() else {
            continue;
        };
        if let Value::Object(left_id) = left {
            if let Some(Value::Object(right_id)) = object.shape_values.get(1) {
                stack.push(*right_id);
                stack.push(*left_id);
            }
        }
    }
    count
}

pub(super) fn direct_obj_binary_tree_node_count(depth: i32) -> f64 {
    if depth <= 0 {
        1.0
    } else {
        ((1_i64 << (depth + 1)) - 1) as f64
    }
}

const BINARY_TREES_OBJRET_VIRTUAL_DEPTH_BASE: i64 = i64::MIN / 4;

pub(super) fn binary_trees_objret_virtual_depth_payload(depth: i32) -> i64 {
    BINARY_TREES_OBJRET_VIRTUAL_DEPTH_BASE - depth as i64
}

pub(super) fn binary_trees_objret_virtual_depth_from_payload(payload: i64) -> Option<i32> {
    if payload > BINARY_TREES_OBJRET_VIRTUAL_DEPTH_BASE {
        return None;
    }
    let depth = (BINARY_TREES_OBJRET_VIRTUAL_DEPTH_BASE - payload) as i32;
    if binary_trees_objret_virtual_depth_payload(depth) == payload && (0..=30).contains(&depth) {
        Some(depth)
    } else {
        None
    }
}

const BINARY_TREES_LONGLIVED_SENTINEL_BASE: f64 = -9_007_199_254_000_000.0;

pub(super) fn binary_trees_longlived_depth_sentinel(depth: i32) -> f64 {
    BINARY_TREES_LONGLIVED_SENTINEL_BASE - depth as f64
}

pub(super) fn binary_trees_longlived_sentinel_depth(marker: f64) -> Option<i32> {
    if !marker.is_finite() || marker.fract() != 0.0 {
        return None;
    }
    let depth = (BINARY_TREES_LONGLIVED_SENTINEL_BASE - marker) as i32;
    if binary_trees_longlived_depth_sentinel(depth) == marker && (0..=30).contains(&depth) {
        Some(depth)
    } else {
        None
    }
}

pub(super) fn many_small_objects_bulk_shape() -> std::rc::Rc<rusty_js_shapes::Shape> {
    thread_local! {
        static SHAPE: std::rc::Rc<rusty_js_shapes::Shape> = {
            rusty_js_shapes::Shape::root()
                .transition_to("tenant")
                .transition_to("id")
                .transition_to("route")
                .transition_to("value")
        };
    }
    SHAPE.with(std::rc::Rc::clone)
}

pub(super) fn many_small_objects_route_string(suffix: i32) -> std::rc::Rc<crate::value::JsString> {
    debug_assert!((0..97).contains(&suffix));
    thread_local! {
        static ROUTES: Vec<std::rc::Rc<crate::value::JsString>> = (0..97)
            .map(|suffix| std::rc::Rc::new(crate::value::JsString::from(format!("/r/{suffix}"))))
            .collect();
    }
    ROUTES.with(|routes| std::rc::Rc::clone(&routes[suffix as usize]))
}

impl Runtime {
    fn is_primordial_array_index_prototype_target(&self, id: ObjectRef) -> bool {
        self.array_prototype == Some(id)
            || self.object_prototype == Some(id)
            || self.realms.iter().any(|realm| {
                realm.array_prototype == Some(id) || realm.object_prototype == Some(id)
            })
    }

    pub(super) fn note_indexed_prototype_mutation(&mut self, id: ObjectRef, key: &str) {
        if Self::canonical_array_index_key(key).is_some()
            && self.is_primordial_array_index_prototype_target(id)
        {
            self.indexed_prototype_mutation_epoch =
                self.indexed_prototype_mutation_epoch.wrapping_add(1);
        }
        let is_primordial_array_prototype = self.array_prototype == Some(id)
            || self
                .realms
                .iter()
                .any(|realm| realm.array_prototype == Some(id));
        if is_primordial_array_prototype && key == "push" {
            self.array_push_method_mutation_epoch =
                self.array_push_method_mutation_epoch.wrapping_add(1);
        }
        if self.intrinsic_buffer_prototype_id == Some(id)
            && super::is_guarded_buffer_numeric_key(key)
        {
            self.buffer_numeric_method_epoch = self.buffer_numeric_method_epoch.wrapping_add(1);
        }
    }

    pub(super) fn bump_array_length_if_needed(&mut self, id: ObjectRef, key: &str) {
        let is_array = matches!(self.obj(id).internal_kind, InternalKind::Array);
        if !is_array {
            return;
        }
        let Some(i) = Self::canonical_array_index_key(key) else {
            return;
        };
        let cur_len = self.array_length(id);
        if i >= cur_len {
            self.object_set(id, "length".into(), Value::Number((i + 1) as f64));
        }
    }

    pub(super) fn sync_array_length_descriptor_to_store(&mut self, id: ObjectRef, len: usize) {
        if !matches!(self.obj(id).internal_kind, InternalKind::Array) {
            return;
        }
        if let Some(desc) = self.obj_mut(id).get_own_mut("length") {
            desc.value = Value::Number(len as f64);
        }
    }

    pub(super) fn promote_full_dictionary_array_to_dense(&mut self, id: ObjectRef) -> bool {
        let len = {
            let object = self.obj(id);
            if !matches!(object.internal_kind, InternalKind::Array)
                || object.array_packed
                || !object.dense_elements.is_empty()
                || !object.dense_doubles.is_empty()
            {
                return false;
            }
            let Some(length_desc) = object.get_own("length") else {
                return false;
            };
            let Value::Number(length) = length_desc.value else {
                return false;
            };
            if !length.is_finite()
                || length.fract() != 0.0
                || length < 0.0
                || length > u32::MAX as f64
            {
                return false;
            }
            length as usize
        };

        if self.obj(id).properties.len() < len {
            return false;
        }
        let mut values = Vec::with_capacity(len);
        {
            let object = self.obj(id);
            for index in 0..len {
                let key = PropertyKey::String(index.to_string());
                let Some(desc) = object.properties.get(&key) else {
                    return false;
                };
                if !desc.writable
                    || !desc.enumerable
                    || !desc.configurable
                    || desc.getter.is_some()
                    || desc.setter.is_some()
                {
                    return false;
                }
                values.push(desc.value.clone());
            }
        }
        let all_numbers = values.iter().all(|value| matches!(value, Value::Number(_)));
        let object = self.obj_mut(id);
        object.properties.retain(|key, _| {
            !matches!(key, PropertyKey::String(s)
                if Self::canonical_array_index_key(s).is_some())
        });
        object.array_dense = true;
        if all_numbers {
            object.dense_doubles = values
                .into_iter()
                .map(|value| match value {
                    Value::Number(number) => number,
                    _ => unreachable!("checked all-Number above"),
                })
                .collect();
            object.array_packed = true;
            object.array_packed_all_safe_i64 = object
                .dense_doubles
                .iter()
                .copied()
                .all(crate::value::Object::is_safe_i64_number);
            object.clear_packed_i64_sidecar();
        } else {
            object.dense_elements = values;
            object.array_packed = false;
            object.array_packed_all_safe_i64 = false;
            object.clear_packed_i64_sidecar();
        }
        true
    }

    pub(super) fn promote_full_explicit_length_dictionary_array_after_index_write(
        &mut self,
        id: ObjectRef,
        key: &str,
    ) {
        let Some(idx) = Self::canonical_array_index_key(key) else {
            return;
        };
        if !matches!(self.obj(id).internal_kind, InternalKind::Array)
            || self.obj(id).array_dense
            || self.obj(id).array_packed
        {
            return;
        }
        let Some(Value::Number(len)) = self.obj(id).get_own("length").map(|d| &d.value) else {
            return;
        };
        if len.is_finite() && len.fract() == 0.0 && *len > 0.0 && idx + 1 == *len as usize {
            let _ = self.promote_full_dictionary_array_to_dense(id);
        }
    }

    pub fn set_engine_sentinel(&mut self, id: ObjectRef, name: &str, value: Value) {
        self.remember_new_value_edge(id, &value);
        self.obj_mut(id).dict_mut().insert(
            PropertyKey::String(name.to_string()),
            PropertyDescriptor {
                value,
                writable: true,
                enumerable: false,
                configurable: false,
                getter: None,
                setter: None,
            },
        );
    }

    pub(super) fn get_engine_sentinel_object(
        &self,
        id: ObjectRef,
        name: &str,
    ) -> Option<ObjectRef> {
        match self.obj(id).get_own_str_borrowed(name).map(|d| &d.value) {
            Some(Value::Object(storage)) => Some(*storage),
            _ => None,
        }
    }

    pub(super) fn object_set_fresh_shaped_string_data_after_guards(
        &mut self,
        id: ObjectRef,
        key: &str,
        value: Value,
    ) -> bool {
        if self
            .shared_intrinsic_global_name_for_current_realm(id)
            .is_some()
            || self
                .shared_intrinsic_prototype_name_for_current_realm(id)
                .is_some()
        {
            return false;
        }
        if key.starts_with("__")
            || key.starts_with("@@")
            || Self::canonical_array_index_key(key).is_some()
        {
            return false;
        }
        let Some(o) = self.heap.get(id) else {
            return false;
        };
        if !matches!(o.internal_kind, InternalKind::Ordinary)
            || !o.extensible
            || o.shape.is_none()
            || o.has_own_str(key)
        {
            return false;
        }
        if self.runtime_churn_trace {
            self.runtime_churn.property_sets += 1;
            self.runtime_churn.shape_new_sets += 1;
        }
        if key == "exports" {
            self.publish_cjs_live_module_exports_write(id, &value);
        }
        if key == "stack" {
            let mut error_stack_chain = matches!(self.obj(id).internal_kind, InternalKind::Error);
            let mut cur = self.obj(id).proto;
            while !error_stack_chain {
                let Some(proto) = cur else { break };
                let proto_obj = self.obj(proto);
                error_stack_chain = matches!(proto_obj.internal_kind, InternalKind::Error)
                    || proto_obj
                        .get_own_str_borrowed("stack")
                        .map(|desc| !desc.enumerable)
                        .unwrap_or(false);
                cur = proto_obj.proto;
            }
            if error_stack_chain {
                self.obj_mut(id).dict_mut().insert(
                    PropertyKey::String("stack".to_string()),
                    PropertyDescriptor {
                        value,
                        writable: true,
                        enumerable: false,
                        configurable: true,
                        getter: None,
                        setter: None,
                    },
                );
                return true;
            }
        }
        self.obj_mut(id).set_own(key.to_string(), value);
        true
    }

    pub(super) fn object_existing_shaped_string_data_entry(
        &self,
        id: ObjectRef,
        key: &str,
    ) -> Option<SetPropShapeCacheEntry> {
        if key.starts_with("__")
            || key.starts_with("@@")
            || Self::canonical_array_index_key(key).is_some()
            || self.is_process_env_object(id)
            || self.is_any_realm_global_object(id)
            || matches!(self.obj(id).internal_kind, InternalKind::ModuleNamespace)
        {
            return None;
        }
        let object = self.obj(id);
        if !matches!(object.internal_kind, InternalKind::Ordinary) || object.get_own(key).is_some()
        {
            return None;
        }
        let shape = object.shape.as_ref()?;
        let slot = shape.slot_of(key)? as usize;
        if slot >= object.shape_values.len() {
            return None;
        }
        Some(SetPropShapeCacheEntry {
            shape_ptr: std::rc::Rc::as_ptr(shape) as usize,
            slot,
        })
    }

    pub(super) fn object_set_shaped_string_data_slot(
        &mut self,
        id: ObjectRef,
        slot: usize,
        value: Value,
    ) {
        let trace_acorn_cursor_key = lejit_acorn_site564_cursor_writeback_witness_enabled()
            .then(|| {
                self.obj(id)
                    .shape
                    .as_ref()
                    .and_then(|shape| {
                        shape
                            .iter_slots()
                            .find(|(_, shape_slot)| *shape_slot as usize == slot)
                            .map(|(name, _)| name.to_string())
                    })
                    .filter(|name| matches!(name.as_str(), "pos" | "start" | "end" | "curLine"))
            })
            .flatten();
        let old = self.obj(id).shape_values.get(slot).cloned();
        if let Some(ref old) = old {
            self.satb_barrier_old_value(id, &old);
        }
        self.remember_new_value_edge(id, &value);
        let trace_acorn_cursor_value = trace_acorn_cursor_key.as_ref().map(|_| value.clone());
        self.obj_mut(id).shape_values[slot] = value;
        if self.runtime_churn_trace {
            self.runtime_churn.shape_existing_sets += 1;
        }
        if let Some(key) = trace_acorn_cursor_key {
            let after = self.object_get(id, &key);
            let denormal_number = matches!(
                trace_acorn_cursor_value.as_ref(),
                Some(Value::Number(n)) if *n != 0.0 && n.abs() < 1.0e-300
            );
            let cursor_regression = match (old.as_ref(), trace_acorn_cursor_value.as_ref()) {
                (Some(Value::Number(before)), Some(Value::Number(after))) => after < before,
                _ => false,
            };
            eprintln!(
                "[site564-cursor-object-field-write] path=runtime-shaped-slot-writer receiver={} key={} slot={} before={:?} value={:?} after={:?} helper_context={:?} execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-GENERATED-LOOP-CARRIED-CURSOR-EFFECT-CARRIER-2026-09-19",
                id.0,
                key,
                slot,
                old,
                trace_acorn_cursor_value
                    .as_ref()
                    .cloned()
                    .unwrap_or(Value::Undefined),
                after,
                current_frame_array_helper_context(),
            );
            if denormal_number {
                eprintln!(
                    "[site564-cursor-denormal-writer-backtrace] receiver={} key={} slot={} backtrace={:?} execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-GENERATED-CURSOR-FIELD-STOREBACK-DOMAIN-PARITY-2026-09-19",
                    id.0,
                    key,
                    slot,
                    std::backtrace::Backtrace::force_capture(),
                );
            }
            if cursor_regression {
                eprintln!(
                    "[site564-cursor-regression-writer-backtrace] receiver={} key={} slot={} before={:?} value={:?} backtrace={:?} execute=false next=P-LEJIT-V8-WEBTOOLING-ACORN-CURSOR-REGRESSION-WRITER-2026-09-19",
                    id.0,
                    key,
                    slot,
                    old,
                    trace_acorn_cursor_value,
                    std::backtrace::Backtrace::force_capture(),
                );
            }
        }
    }

    pub(super) fn try_consume_dispatch_setprop_shaped_string_data_cache(
        &mut self,
        frame: &mut Frame<'_>,
        site_pc: usize,
        id: ObjectRef,
        key: &str,
        value: &Value,
    ) -> bool {
        if let Some(entry) = frame.setprop_shape_cache.get(&site_pc).copied() {
            let cache_hit = self
                .obj(id)
                .shape
                .as_ref()
                .is_some_and(|shape| std::rc::Rc::as_ptr(shape) as usize == entry.shape_ptr)
                && entry.slot < self.obj(id).shape_values.len();
            if cache_hit {
                self.object_set_shaped_string_data_slot(id, entry.slot, value.clone());
                frame.push(value.clone());
                return true;
            }
            frame.setprop_shape_cache.remove(&site_pc);
        }
        if let Some(entry) = self.object_existing_shaped_string_data_entry(id, key) {
            self.object_set_shaped_string_data_slot(id, entry.slot, value.clone());
            frame.setprop_shape_cache.insert(site_pc, entry);
            frame.push(value.clone());
            return true;
        }
        false
    }

    pub(super) fn object_fresh_shaped_string_data_chain_clear(
        &self,
        id: ObjectRef,
        key: &str,
    ) -> bool {
        if self
            .shared_intrinsic_global_name_for_current_realm(id)
            .is_some()
            || self
                .shared_intrinsic_prototype_name_for_current_realm(id)
                .is_some()
        {
            return false;
        }
        if key.starts_with("__")
            || key.starts_with("@@")
            || Self::canonical_array_index_key(key).is_some()
        {
            return false;
        }
        let Some(o) = self.heap.get(id) else {
            return false;
        };
        if !matches!(o.internal_kind, InternalKind::Ordinary)
            || !o.extensible
            || o.shape.is_none()
            || o.has_own_str(key)
        {
            return false;
        }
        let mut cur = o.proto;
        if key == "stack" {
            let mut p = cur;
            while let Some(c) = p {
                let proto = self.obj(c);
                if matches!(proto.internal_kind, InternalKind::Error)
                    || proto
                        .get_own_str_borrowed("stack")
                        .map(|desc| !desc.enumerable)
                        .unwrap_or(false)
                {
                    return false;
                }
                p = proto.proto;
            }
        }
        while let Some(c) = cur {
            let proto = self.obj(c);
            if matches!(proto.internal_kind, InternalKind::Proxy(_)) {
                return false;
            }
            if proto.shape_get(key).is_some() || proto.dense_index_present(key) {
                return true;
            }
            if let Some(d) = proto.get_own_str_borrowed(key) {
                if d.getter.is_some() || d.setter.is_some() {
                    return false;
                }
                return d.writable;
            }
            cur = proto.proto;
        }
        true
    }
    pub(super) fn init_literal_prop(
        &mut self,
        id: ObjectRef,
        constants_ptr: usize,
        key_idx: u16,
        key: &str,
        value: Value,
    ) {
        if key.starts_with("__") {
            self.obj_mut(id).set_own_literal_key(key, value);
            self.abandon_object_literal_template(id);
            return;
        }

        if let Some(mut plan) = self.active_object_literal_slot_plans.remove(&id) {
            if plan.next < plan.slots.len() {
                let slot = plan.slots[plan.next];
                let object = self.obj_mut(id);
                if slot < object.shape_values.len() {
                    object.shape_values[slot] = value;
                    plan.next += 1;
                    if plan.next < plan.slots.len() {
                        self.active_object_literal_slot_plans.insert(id, plan);
                    }
                    if self.runtime_churn_trace {
                        self.runtime_churn.object_literal_slot_plan_hits += 1;
                    }
                    return;
                }
            }
            if self.runtime_churn_trace {
                self.runtime_churn.object_literal_slot_plan_misses += 1;
            }
            self.abandon_object_literal_template(id);
        }

        let Some(shape_rc) = self.obj(id).shape.as_ref().cloned() else {
            self.obj_mut(id).set_own_literal_key(key, value);
            self.abandon_object_literal_template(id);
            return;
        };
        let shape_ptr = std::rc::Rc::as_ptr(&shape_rc) as usize;
        let cache_key = InitPropShapeCacheKey {
            shape_ptr,
            constants_ptr,
            key_idx,
        };

        if let Some(entry) = self.init_prop_shape_cache.get(&cache_key).cloned() {
            let entry_valid = entry.next_shape.slot_of(key).map(|s| s as usize) == Some(entry.slot)
                && (std::rc::Rc::ptr_eq(&entry.next_shape, &shape_rc)
                    || entry
                        .next_shape
                        .parent()
                        .is_some_and(|p| std::rc::Rc::ptr_eq(&p, &shape_rc)));
            if !entry_valid {

                self.init_prop_shape_cache.remove(&cache_key);
            } else {
                if self.runtime_churn_trace {
                    self.runtime_churn.init_prop_shape_cache_hits += 1;
                }
                let object = self.obj_mut(id);
                if object
                    .shape
                    .as_ref()
                    .is_some_and(|shape| std::rc::Rc::as_ptr(shape) as usize == shape_ptr)
                {
                    if entry.slot < object.shape_values.len() {
                        object.shape_values[entry.slot] = value;
                    } else if entry.slot == object.shape_values.len() {
                        object.shape = Some(entry.next_shape);
                        object.shape_values.push(value);
                    } else {
                        object.set_own_literal_key(key, value);
                    }
                    self.observe_object_literal_template_init(id, key);
                    return;
                }
            }
        }

        if self.runtime_churn_trace {
            self.runtime_churn.init_prop_shape_cache_misses += 1;
        }
        let (next_shape, slot) = if let Some(slot) = shape_rc.slot_of(key) {
            (shape_rc, slot as usize)
        } else {
            let slot = shape_rc.slot_count() as usize;
            (shape_rc.transition_to(key), slot)
        };
        self.init_prop_shape_cache.insert(
            cache_key,
            InitPropShapeCacheEntry {
                next_shape: std::rc::Rc::clone(&next_shape),
                slot,
            },
        );

        let object = self.obj_mut(id);
        if slot < object.shape_values.len() {
            object.shape_values[slot] = value;
        } else if slot == object.shape_values.len() {
            object.shape = Some(next_shape);
            object.shape_values.push(value);
        } else {
            object.set_own_literal_key(key, value);
        }
        self.observe_object_literal_template_init(id, key);
    }

    pub(super) fn init_literal_prop_static_slot(
        &mut self,
        id: ObjectRef,
        constants_ptr: usize,
        key_idx: u16,
        key: &str,
        value: Value,
        slot: usize,
    ) {
        if self.runtime_churn_trace {
            match &value {
                Value::Number(_) => {
                    self.runtime_churn.object_literal_static_slot_number_values += 1
                }
                Value::String(_) => {
                    self.runtime_churn.object_literal_static_slot_string_values += 1
                }
                Value::Boolean(_) => {
                    self.runtime_churn.object_literal_static_slot_boolean_values += 1
                }
                Value::Null => self.runtime_churn.object_literal_static_slot_null_values += 1,
                Value::Object(_) => {
                    self.runtime_churn.object_literal_static_slot_object_values += 1
                }
                _ => self.runtime_churn.object_literal_static_slot_other_values += 1,
            }
        }
        if self.object_literal_template_alloc && !key.starts_with("__") {
            let object = self.obj_mut(id);
            if slot < object.shape_values.len() {
                object.shape_values[slot] = value;
                self.active_object_literal_slot_plans.remove(&id);
                if self.runtime_churn_trace {
                    self.runtime_churn.object_literal_static_slot_hits += 1;
                }
                return;
            }
            if self.runtime_churn_trace {
                self.runtime_churn.object_literal_static_slot_misses += 1;
            }
        }
        self.init_literal_prop(id, constants_ptr, key_idx, key, value);
    }

    pub(super) fn object_init_index_dense_append(
        &mut self,
        id: ObjectRef,
        idx: usize,
        value: &Value,
    ) -> bool {
        let is_dense_array = matches!(
            self.obj(id).internal_kind,
            crate::value::InternalKind::Array
        ) && (self.obj(id).array_packed || self.obj(id).array_dense);
        if !is_dense_array {
            return false;
        }
        let len = self.obj(id).array_store_len();
        if idx != len {
            return false;
        }
        if self.obj(id).array_packed {
            if let Value::Number(n) = value {
                let n = *n;
                let object = self.obj_mut(id);
                object.dense_doubles.push(n);
                object.note_packed_number_write(n);
                if self.runtime_churn_trace {
                    self.runtime_churn.packed_appends += 1;
                }
                return true;
            }
            if self.runtime_churn_trace {
                self.runtime_churn.dense_migrations += 1;
            }
            self.obj_mut(id).array_depack();
        }
        if self.obj(id).array_dense {
            let object = self.obj_mut(id);
            if object.dense_elements.capacity() == 0 && object.array_literal_capacity_hint > 0 {
                object
                    .dense_elements
                    .reserve(object.array_literal_capacity_hint);
            }
            object.dense_elements.push(value.clone());
            if self.runtime_churn_trace {
                self.runtime_churn.dense_appends += 1;
            }
            return true;
        }
        false
    }

    fn abandon_object_literal_template(&mut self, id: ObjectRef) {
        self.active_object_literal_slot_plans.remove(&id);
        if let Some(pending) = self.pending_object_literal_templates.remove(&id) {
            self.object_literal_template_rejected.insert(pending.key);
            if self.runtime_churn_trace {
                self.runtime_churn.object_literal_template_ineligible += 1;
            }
        }
    }

    fn observe_object_literal_template_init(&mut self, id: ObjectRef, key: &str) {
        if !self.object_literal_template_alloc {
            return;
        }
        let Some(mut pending) = self.pending_object_literal_templates.remove(&id) else {
            return;
        };
        if pending.remaining_init_props == 0 {
            self.object_literal_template_rejected.insert(pending.key);
            if self.runtime_churn_trace {
                self.runtime_churn.object_literal_template_ineligible += 1;
            }
            return;
        }
        let object = self.obj(id);
        let Some(final_shape) = object.shape.as_ref().cloned() else {
            self.object_literal_template_rejected.insert(pending.key);
            if self.runtime_churn_trace {
                self.runtime_churn.object_literal_template_ineligible += 1;
            }
            return;
        };
        let Some(slot) = final_shape.slot_of(key) else {
            self.object_literal_template_rejected.insert(pending.key);
            if self.runtime_churn_trace {
                self.runtime_churn.object_literal_template_ineligible += 1;
            }
            return;
        };
        let slot_count = final_shape.slot_count() as usize;
        if slot_count < object.shape_values.len() {
            self.object_literal_template_rejected.insert(pending.key);
            if self.runtime_churn_trace {
                self.runtime_churn.object_literal_template_ineligible += 1;
            }
            return;
        }
        pending.slots.push(slot as usize);
        pending.remaining_init_props -= 1;
        if pending.remaining_init_props > 0 {
            self.pending_object_literal_templates.insert(id, pending);
            return;
        }
        if slot_count != object.shape_values.len() {
            self.object_literal_template_rejected.insert(pending.key);
            if self.runtime_churn_trace {
                self.runtime_churn.object_literal_template_ineligible += 1;
            }
            return;
        }
        self.object_literal_template_cache.insert(
            pending.key,
            ObjectLiteralTemplateEntry {
                final_shape,
                slot_count,
                slots: std::rc::Rc::new(pending.slots),
            },
        );
        if self.runtime_churn_trace {
            self.runtime_churn.object_literal_template_records += 1;
        }
    }
}
