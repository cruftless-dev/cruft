use super::lejit_telemetry::record_map_proto_storage_churn;
use super::{Runtime, RuntimeError};
use crate::value::{ObjectRef, PropertyDescriptor, PropertyKey, Value};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    OnceLock,
};
use std::time::Instant;

#[derive(Clone, Copy)]
pub(crate) enum ArrayCallbackReduceLeaf {
    Arg0PlusArg1,
    Arg0PlusArg1BitOrZero,
}

pub(crate) fn canonicalize_collection_key(v: Value) -> Value {
    match v {
        Value::Number(n) if n == 0.0 && n.is_sign_negative() => Value::Number(0.0),
        other => other,
    }
}

pub(crate) fn map_storage_key(key: &Value) -> String {
    match key {
        Value::Object(oid) => format!("__objkey@{}", oid.0),
        Value::Symbol(s) => {
            if s.starts_with("@@") {
                (**s).clone()
            } else {
                format!("@@sym:{}", s)
            }
        }
        Value::String(s) => (**s).to_string(),
        Value::Number(_) => format!("__num:{}", crate::abstract_ops::to_string(key).as_str()),
        Value::BigInt(_) => format!("__big:{}", crate::abstract_ops::to_string(key).as_str()),
        Value::Boolean(b) => {
            if *b {
                "__bool:true".to_string()
            } else {
                "__bool:false".to_string()
            }
        }
        Value::Null => "__null".to_string(),
        Value::Undefined => "__undef".to_string(),
    }
}

fn knucleotide_map_proto_set_producer_witness_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("CRUFT_LEJIT_KNUCLEOTIDE_COUNTFRAMES_MAP_PROTO_SET_PRODUCER_WITNESS")
            .is_some()
    })
}

fn map_proto_phase_timing_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("CRUFT_MAP_PROTO_PHASE_TIMING").is_some())
}

struct MapProtoPhaseCounters {
    calls: AtomicU64,
    key_ns: AtomicU64,
    lookup_ns: AtomicU64,
    body_ns: AtomicU64,
    metadata_ns: AtomicU64,
    hits: AtomicU64,
}

impl MapProtoPhaseCounters {
    const fn new() -> Self {
        Self {
            calls: AtomicU64::new(0),
            key_ns: AtomicU64::new(0),
            lookup_ns: AtomicU64::new(0),
            body_ns: AtomicU64::new(0),
            metadata_ns: AtomicU64::new(0),
            hits: AtomicU64::new(0),
        }
    }
}

fn record_map_proto_phase_timing(
    kind: &'static str,
    key_ns: u64,
    lookup_ns: u64,
    body_ns: u64,
    metadata_ns: u64,
    existed: bool,
) {
    static GET: MapProtoPhaseCounters = MapProtoPhaseCounters::new();
    static SET: MapProtoPhaseCounters = MapProtoPhaseCounters::new();
    let counters = match kind {
        "get" => &GET,
        "set" => &SET,
        _ => return,
    };
    let calls = counters.calls.fetch_add(1, Ordering::Relaxed) + 1;
    counters.key_ns.fetch_add(key_ns, Ordering::Relaxed);
    counters.lookup_ns.fetch_add(lookup_ns, Ordering::Relaxed);
    counters.body_ns.fetch_add(body_ns, Ordering::Relaxed);
    counters
        .metadata_ns
        .fetch_add(metadata_ns, Ordering::Relaxed);
    if existed {
        counters.hits.fetch_add(1, Ordering::Relaxed);
    }
    if calls <= 16 || calls % 100_000 == 0 {
        eprintln!(
            "[map-proto-phase] kind={kind} calls={calls} hits={} key_ns={} lookup_ns={} body_ns={} metadata_ns={}",
            counters.hits.load(Ordering::Relaxed),
            counters.key_ns.load(Ordering::Relaxed),
            counters.lookup_ns.load(Ordering::Relaxed),
            counters.body_ns.load(Ordering::Relaxed),
            counters.metadata_ns.load(Ordering::Relaxed),
        );
    }
}

impl Runtime {
    pub(super) fn record_map_inserted_key_metadata(
        &mut self,
        map_id: ObjectRef,
        storage_id: ObjectRef,
        key_s: &str,
        key: &Value,
    ) {

        if matches!(key, Value::String(_)) {
            return;
        }
        let is_weak_map = matches!(
            self.object_get(map_id, "__is_weakmap"),
            Value::Boolean(true)
        );
        if is_weak_map {
            if let Value::Symbol(symbol) = key {
                self.register_weak_collection_symbol_key(
                    map_id,
                    storage_id,
                    key_s.to_string(),
                    symbol,
                );
            }
        }

        if !is_weak_map && !matches!(key, Value::String(_)) {
            let orig_id = match self.object_get(map_id, "__map_orig_keys") {
                Value::Object(id) => id,
                _ => {
                    let id = self.alloc_object(crate::value::Object::new_ordinary());
                    self.set_engine_sentinel(map_id, "__map_orig_keys", Value::Object(id));
                    id
                }
            };
            self.object_set(orig_id, key_s.to_string(), key.clone());
        }
    }

    pub(super) fn require_set_brand(
        &self,
        this: Value,
        method: &str,
    ) -> Result<ObjectRef, RuntimeError> {
        let id = match this {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(format!(
                    "Set.prototype.{}: this is not a Set object",
                    method
                )))
            }
        };
        if !matches!(self.object_get(id, "__set_data"), Value::Object(_)) {
            return Err(RuntimeError::TypeError(format!(
                "Set.prototype.{}: this does not have [[SetData]]",
                method
            )));
        }

        if matches!(self.object_get(id, "__is_weakset"), Value::Boolean(true)) {
            return Err(RuntimeError::TypeError(format!(
                "Set.prototype.{}: this is a WeakSet (does not have [[SetData]])",
                method
            )));
        }
        Ok(id)
    }

    pub(super) fn set_storage_size_number(&self, set_id: ObjectRef) -> f64 {
        match self.object_get(set_id, "__set_data") {
            Value::Object(storage) => self.obj(storage).properties.len() as f64,
            _ => 0.0,
        }
    }

    pub(super) fn set_this_and_storage(
        &mut self,
        who: &str,
    ) -> Result<(ObjectRef, ObjectRef), RuntimeError> {
        let this = match self.current_this() {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(format!(
                    "Set.prototype.{}: this is not a Set object",
                    who
                )))
            }
        };
        let storage = match self.object_get(this, "__set_data") {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(format!(
                    "Set.prototype.{}: this is not a Set object",
                    who
                )))
            }
        };

        let _ = "weakset-rejection-relocated-to-per-proto-wrappers";
        Ok((this, storage))
    }

    pub(super) fn new_empty_set(&mut self) -> (ObjectRef, ObjectRef) {

        let out_proto = match self.global_get("Set") {
            Value::Object(cid) => match self.object_get(cid, "prototype") {
                Value::Object(p) => Some(p),
                _ => None,
            },
            _ => None,
        };
        let mut o = crate::value::Object::new_ordinary();
        o.proto = out_proto;
        let new_set = self.alloc_object(o);

        let storage = self.alloc_object(crate::value::Object::new_dictionary());
        self.set_engine_sentinel(new_set, "__set_data", Value::Object(storage));
        (new_set, storage)
    }

    pub fn new_process_allowed_flag_set(&mut self, flags: &[&str]) -> Value {
        let (set, storage) = self.new_empty_set();
        for flag in flags {
            let value = Value::String(std::rc::Rc::new(crate::value::JsString::from(*flag)));

            self.obj_mut(storage).dict_mut().insert(
                PropertyKey::String(map_storage_key(&value)),
                PropertyDescriptor {
                    value,
                    writable: true,
                    enumerable: true,
                    configurable: true,
                    getter: None,
                    setter: None,
                },
            );
        }
        self.set_engine_sentinel(
            set,
            "__process_allowed_node_environment_flags__",
            Value::Boolean(true),
        );
        Value::Object(set)
    }

    fn set_storage_keys(&self, set_id: ObjectRef) -> Vec<String> {
        match self.object_get(set_id, "__set_data") {
            Value::Object(storage) => self
                .obj(storage)
                .properties
                .iter()
                .map(|(k, _)| k.to_string_content())
                .collect(),
            _ => Vec::new(),
        }
    }

    fn set_storage_value(&self, set_id: ObjectRef, key: &str) -> Option<Value> {
        match self.object_get(set_id, "__set_data") {
            Value::Object(storage) if self.obj(storage).has_own_str(key) => {
                Some(self.object_get(storage, key))
            }
            _ => None,
        }
    }

    fn set_storage_snapshot(&self, set_id: ObjectRef) -> Vec<Value> {
        self.set_storage_keys(set_id)
            .iter()
            .filter_map(|k| self.set_storage_value(set_id, k))
            .collect()
    }

    fn refresh_live_set_iteration_keys(
        &self,
        set_id: ObjectRef,
        live_keys: &mut Vec<String>,
        just_index: usize,
        just_key: &str,
    ) {
        for (storage_index, key) in self.set_storage_keys(set_id).into_iter().enumerate() {
            let known = live_keys.iter().any(|existing| existing == &key);
            if !known {
                live_keys.push(key);
            } else if key == just_key && storage_index > just_index {
                let already_queued = live_keys
                    .iter()
                    .enumerate()
                    .any(|(i, existing)| i > just_index && existing == &key);
                if !already_queued {
                    live_keys.push(key);
                }
            }
        }
    }

    pub fn set_proto_add_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let (this, storage) = self.set_this_and_storage("add")?;

        if matches!(
            self.object_get(this, "__process_allowed_node_environment_flags__"),
            Value::Boolean(true)
        ) {
            return Ok(Value::Object(this));
        }
        let v = args.first().cloned().unwrap_or(Value::Undefined);

        let v = canonicalize_collection_key(v);

        let key_s = map_storage_key(&v);
        let is_weak_set = matches!(self.object_get(this, "__is_weakset"), Value::Boolean(true));
        let stored = if is_weak_set {
            if let Value::Symbol(symbol) = &v {
                self.register_weak_collection_symbol_key(this, storage, key_s.clone(), symbol);
            }
            Value::Boolean(true)
        } else {
            v
        };
        self.object_set(storage, key_s, stored);
        Ok(Value::Object(this))
    }

    pub fn set_proto_has_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let (this, storage) = self.set_this_and_storage("has")?;
        let v = args.first().cloned().unwrap_or(Value::Undefined);
        let key_s = map_storage_key(&v);
        if matches!(
            self.object_get(this, "__process_allowed_node_environment_flags__"),
            Value::Boolean(true)
        ) {
            if self.obj(storage).has_own_str(&key_s) {
                return Ok(Value::Boolean(true));
            }

            if let Value::String(flag) = v {
                let flag = flag.as_str();
                let long = if let Some(rest) = flag.strip_prefix("--") {
                    Some(rest)
                } else if !flag.starts_with('-') && flag.len() > 1 {
                    Some(flag)
                } else {
                    None
                };
                if let Some(long) = long {
                    let canonical = long
                        .split_once('=')
                        .map(|(name, _)| name)
                        .unwrap_or(long)
                        .replace('_', "-");
                    let canonical_key = format!("--{canonical}");
                    return Ok(Value::Boolean(
                        self.obj(storage).has_own_str(&canonical_key),
                    ));
                }
                if flag.len() == 1 {
                    return Ok(Value::Boolean(
                        self.obj(storage).has_own_str(&format!("-{flag}")),
                    ));
                }
            }
        }
        Ok(Value::Boolean(self.obj(storage).has_own_str(&key_s)))
    }

    pub fn set_proto_delete_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let (this, storage) = self.set_this_and_storage("delete")?;
        if matches!(
            self.object_get(this, "__process_allowed_node_environment_flags__"),
            Value::Boolean(true)
        ) {
            return Ok(Value::Boolean(false));
        }
        let v = args.first().cloned().unwrap_or(Value::Undefined);
        let key_s = map_storage_key(&v);
        let position = self.collection_storage_position(storage, &key_s);
        let existed = self.obj_mut(storage).remove_str(&key_s).is_some();
        if existed {
            self.collection_rebase_iterators(this, position);
        }
        if matches!(self.object_get(this, "__is_weakset"), Value::Boolean(true)) {
            self.unregister_weak_collection_symbol_key(this, storage, &key_s);
        }
        Ok(Value::Boolean(existed))
    }

    pub fn set_proto_clear_via(&mut self) -> Result<Value, RuntimeError> {
        let (this, _storage) = self.set_this_and_storage("clear")?;
        if matches!(
            self.object_get(this, "__process_allowed_node_environment_flags__"),
            Value::Boolean(true)
        ) {
            return Ok(Value::Undefined);
        }
        let fresh = self.alloc_object(crate::value::Object::new_ordinary());
        self.object_set(this, "__set_data".into(), Value::Object(fresh));
        self.collection_rebase_iterators(this, None);
        Ok(Value::Undefined)
    }

    pub fn set_proto_union_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let this = self.require_set_brand(self.current_this(), "union")?;
        let other = args.first().cloned().unwrap_or(Value::Undefined);
        let (_size_n, _has_fn, keys_fn) = self.get_set_record(&other, "union")?;
        let (new_set, storage) = self.new_empty_set();
        let mut size = 0.0;
        let _roots = self.push_temporary_value_roots(&[
            Value::Object(new_set),
            Value::Object(storage),
            Value::Object(this),
            other.clone(),
            keys_fn.clone(),
        ]);
        let (iter_id, next_fn) = self.set_record_iter_open(&other, &keys_fn, "union")?;
        for v in self.set_storage_snapshot(this) {
            let k = map_storage_key(&v);
            if !self.obj(storage).has_own_str(&k) {
                self.object_set(storage, k, v);
                size += 1.0;
            }
        }
        loop {
            let _roots = self.push_temporary_value_roots(&[
                Value::Object(new_set),
                Value::Object(storage),
                Value::Object(this),
                other.clone(),
                keys_fn.clone(),
                Value::Object(iter_id),
                next_fn.clone(),
            ]);
            let Some(v) = self.set_record_iter_step(iter_id, &next_fn, "union")? else {
                break;
            };
            let k = map_storage_key(&v);
            if !self.obj(storage).has_own_str(&k) {
                self.object_set(storage, k, v);
                size += 1.0;
            }
        }
        Ok(Value::Object(new_set))
    }

    pub fn set_proto_intersection_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let this = self.require_set_brand(self.current_this(), "intersection")?;
        let other = args.first().cloned().unwrap_or(Value::Undefined);
        let (other_size, has_fn, keys_fn) = self.get_set_record(&other, "intersection")?;
        let this_size = self.set_storage_size_number(this);
        let (new_set, storage) = self.new_empty_set();
        let mut size = 0.0;
        if this_size <= other_size {
            let mut live_keys = self.set_storage_keys(this);
            let mut index = 0usize;
            while index < live_keys.len() {
                let key = live_keys[index].clone();
                let Some(v) = self.set_storage_value(this, &key) else {
                    index += 1;
                    self.refresh_live_set_iteration_keys(this, &mut live_keys, index, &key);
                    continue;
                };
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(new_set),
                    Value::Object(storage),
                    Value::Object(this),
                    other.clone(),
                    has_fn.clone(),
                    keys_fn.clone(),
                    v.clone(),
                ]);
                let in_other = crate::abstract_ops::to_boolean(&self.call_function(
                    has_fn.clone(),
                    other.clone(),
                    vec![v.clone()],
                )?);
                if in_other {
                    self.object_set(storage, key.clone(), v);
                    size += 1.0;
                }
                index += 1;
                self.refresh_live_set_iteration_keys(this, &mut live_keys, index - 1, &key);
            }
        } else {
            let this_keys: std::collections::HashSet<String> =
                match self.object_get(this, "__set_data") {
                    Value::Object(s) => self
                        .obj(s)
                        .properties
                        .iter()
                        .map(|(k, _)| k.to_string_content())
                        .collect(),
                    _ => std::collections::HashSet::new(),
                };
            let _roots = self.push_temporary_value_roots(&[
                Value::Object(new_set),
                Value::Object(storage),
                Value::Object(this),
                other.clone(),
                has_fn.clone(),
                keys_fn.clone(),
            ]);
            let (iter_id, next_fn) = self.set_record_iter_open(&other, &keys_fn, "intersection")?;
            loop {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(new_set),
                    Value::Object(storage),
                    Value::Object(this),
                    other.clone(),
                    has_fn.clone(),
                    keys_fn.clone(),
                    Value::Object(iter_id),
                    next_fn.clone(),
                ]);
                match self.set_record_iter_step(iter_id, &next_fn, "intersection")? {
                    None => break,
                    Some(v) => {
                        let _roots = self.push_temporary_value_roots(&[
                            Value::Object(new_set),
                            Value::Object(storage),
                            Value::Object(this),
                            other.clone(),
                            has_fn.clone(),
                            keys_fn.clone(),
                            Value::Object(iter_id),
                            next_fn.clone(),
                            v.clone(),
                        ]);
                        let k = map_storage_key(&v);
                        if this_keys.contains(&k) {
                            self.object_set(storage, k, v);
                            size += 1.0;
                        }
                    }
                }
            }
        }
        let _roots =
            self.push_temporary_value_roots(&[Value::Object(new_set), Value::Object(storage)]);
        Ok(Value::Object(new_set))
    }

    pub fn set_proto_difference_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let this = self.require_set_brand(self.current_this(), "difference")?;
        let other = args.first().cloned().unwrap_or(Value::Undefined);
        let (other_size, has_fn, keys_fn) = self.get_set_record(&other, "difference")?;
        let (new_set, storage) = self.new_empty_set();
        let mut this_size = 0.0;
        if let Value::Object(s) = self.object_get(this, "__set_data") {
            let kvs: Vec<(String, Value)> = self
                .obj(s)
                .properties
                .iter()
                .map(|(k, d)| (k.to_string_content(), d.value.clone()))
                .collect();
            for (k, v) in kvs {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(new_set),
                    Value::Object(storage),
                    Value::Object(this),
                    other.clone(),
                    has_fn.clone(),
                    keys_fn.clone(),
                    v.clone(),
                ]);
                self.object_set(storage, k, v);
                this_size += 1.0;
            }
        }
        if this_size <= other_size {
            let entries: Vec<(String, Value)> = self
                .obj(storage)
                .properties
                .iter()
                .map(|(k, d)| (k.to_string_content(), d.value.clone()))
                .collect();
            for (k, v) in entries {
                let _roots = self.push_temporary_value_roots(&[
                    Value::Object(new_set),
                    Value::Object(storage),
                    Value::Object(this),
                    other.clone(),
                    has_fn.clone(),
                    keys_fn.clone(),
                    v.clone(),
                ]);
                let r = self.call_function(has_fn.clone(), other.clone(), vec![v])?;
                if crate::abstract_ops::to_boolean(&r) {
                    self.obj_mut(storage).remove_str(&k);
                }
            }
        } else {
            let _roots = self.push_temporary_value_roots(&[
                Value::Object(new_set),
                Value::Object(storage),
                Value::Object(this),
                other.clone(),
                has_fn.clone(),
                keys_fn.clone(),
            ]);
            let other_vals = self.set_record_keys(&other, &keys_fn, "difference")?;
            for v in other_vals {
                let k = map_storage_key(&v);
                self.obj_mut(storage).remove_str(&k);
            }
        }
        let final_size = self.obj(storage).properties.len() as f64;
        let _roots =
            self.push_temporary_value_roots(&[Value::Object(new_set), Value::Object(storage)]);
        Ok(Value::Object(new_set))
    }

    pub fn set_proto_symmetric_difference_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        let this = self.require_set_brand(self.current_this(), "symmetricDifference")?;
        let other = args.first().cloned().unwrap_or(Value::Undefined);
        let (_size_n, _has_fn, keys_fn) = self.get_set_record(&other, "symmetricDifference")?;
        let (new_set, storage) = self.new_empty_set();
        let mut size = 0.0;
        let _roots = self.push_temporary_value_roots(&[
            Value::Object(new_set),
            Value::Object(storage),
            Value::Object(this),
            other.clone(),
            keys_fn.clone(),
        ]);
        let (iter_id, next_fn) =
            self.set_record_iter_open(&other, &keys_fn, "symmetricDifference")?;
        let this_keys = self.set_storage_keys(this);
        let this_kvs: Vec<(String, Value)> = this_keys
            .iter()
            .filter_map(|k| self.set_storage_value(this, k).map(|v| (k.clone(), v)))
            .collect();
        for (k, v) in this_kvs {
            self.object_set(storage, k, v);
            size += 1.0;
        }
        loop {
            let _roots = self.push_temporary_value_roots(&[
                Value::Object(new_set),
                Value::Object(storage),
                Value::Object(this),
                other.clone(),
                keys_fn.clone(),
                Value::Object(iter_id),
                next_fn.clone(),
            ]);
            let Some(v) = self.set_record_iter_step(iter_id, &next_fn, "symmetricDifference")?
            else {
                break;
            };
            let k = map_storage_key(&v);
            let in_o = self.set_storage_value(this, &k).is_some();
            let in_result = self.obj(storage).has_own_str(&k);
            if in_o {
                if in_result {
                    self.obj_mut(storage).remove_str(&k);
                    size -= 1.0;
                }
            } else if !in_result {
                self.object_set(storage, k, v);
                size += 1.0;
            }
        }
        Ok(Value::Object(new_set))
    }

    pub fn set_proto_is_subset_of_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let this = self.require_set_brand(self.current_this(), "isSubsetOf")?;
        let other = args.first().cloned().unwrap_or(Value::Undefined);
        let (other_size, has_fn, _keys_fn) = self.get_set_record(&other, "isSubsetOf")?;
        let this_size = self.set_storage_size_number(this);
        if this_size > other_size {
            return Ok(Value::Boolean(false));
        }
        let mut live_keys = self.set_storage_keys(this);
        let mut index: usize = 0;
        while index < live_keys.len() {
            let key = live_keys[index].clone();
            let Some(v) = self.set_storage_value(this, &key) else {
                index += 1;
                self.refresh_live_set_iteration_keys(this, &mut live_keys, index, &key);
                continue;
            };
            let mut roots = vec![
                Value::Object(this),
                other.clone(),
                has_fn.clone(),
                v.clone(),
            ];
            if let Value::Object(s) = self.object_get(this, "__set_data") {
                roots.push(Value::Object(s));
            }
            let _roots = self.push_temporary_value_roots(&roots);
            let r = self.call_function(has_fn.clone(), other.clone(), vec![v])?;
            if !crate::abstract_ops::to_boolean(&r) {
                return Ok(Value::Boolean(false));
            }
            index += 1;
            self.refresh_live_set_iteration_keys(this, &mut live_keys, index - 1, &key);
        }
        Ok(Value::Boolean(true))
    }

    pub fn set_proto_is_superset_of_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let this = self.require_set_brand(self.current_this(), "isSupersetOf")?;
        let other = args.first().cloned().unwrap_or(Value::Undefined);
        let (other_size, _has_fn, keys_fn) = self.get_set_record(&other, "isSupersetOf")?;
        let this_size = self.set_storage_size_number(this);
        if this_size < other_size {
            return Ok(Value::Boolean(false));
        }
        let this_storage = match self.object_get(this, "__set_data") {
            Value::Object(id) => Some(id),
            _ => None,
        };
        let (iter_id, next_fn) = self.set_record_iter_open(&other, &keys_fn, "isSupersetOf")?;
        loop {
            match self.set_record_iter_step(iter_id, &next_fn, "isSupersetOf")? {
                None => break,
                Some(v) => {
                    let k = map_storage_key(&v);
                    let in_this = this_storage
                        .map(|s| self.obj(s).has_own_str(&k))
                        .unwrap_or(false);
                    if !in_this {
                        let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                        return Ok(Value::Boolean(false));
                    }
                }
            }
        }
        Ok(Value::Boolean(true))
    }

    pub fn set_proto_is_disjoint_from_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        let this = self.require_set_brand(self.current_this(), "isDisjointFrom")?;
        let other = args.first().cloned().unwrap_or(Value::Undefined);
        let (other_size, has_fn, keys_fn) = self.get_set_record(&other, "isDisjointFrom")?;
        let this_size = self.set_storage_size_number(this);
        if this_size <= other_size {
            let this_storage = match self.object_get(this, "__set_data") {
                Value::Object(id) => Some(id),
                _ => None,
            };
            let mut index: usize = 0;
            loop {
                let v = match this_storage {
                    Some(s) => self
                        .obj(s)
                        .properties
                        .iter()
                        .nth(index)
                        .map(|(_, d)| d.value.clone()),
                    None => None,
                };
                let Some(v) = v else { break };
                index += 1;
                let mut roots = vec![
                    Value::Object(this),
                    other.clone(),
                    has_fn.clone(),
                    v.clone(),
                ];
                if let Some(s) = this_storage {
                    roots.push(Value::Object(s));
                }
                let _roots = self.push_temporary_value_roots(&roots);
                let r = self.call_function(has_fn.clone(), other.clone(), vec![v])?;
                if crate::abstract_ops::to_boolean(&r) {
                    return Ok(Value::Boolean(false));
                }
            }
        } else {
            let this_storage = match self.object_get(this, "__set_data") {
                Value::Object(id) => Some(id),
                _ => None,
            };
            let (iter_id, next_fn) =
                self.set_record_iter_open(&other, &keys_fn, "isDisjointFrom")?;
            loop {
                match self.set_record_iter_step(iter_id, &next_fn, "isDisjointFrom")? {
                    None => break,
                    Some(v) => {
                        let k = map_storage_key(&v);
                        let in_this = this_storage
                            .map(|s| self.obj(s).has_own_str(&k))
                            .unwrap_or(false);
                        if in_this {
                            let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                            return Ok(Value::Boolean(false));
                        }
                    }
                }
            }
        }
        Ok(Value::Boolean(true))
    }

    pub fn set_proto_for_each_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let (this, storage) = self.set_this_and_storage("forEach")?;
        let cb = args.first().cloned().unwrap_or(Value::Undefined);
        if !self.is_callable(&cb) {
            return Err(RuntimeError::TypeError(
                "Set.prototype.forEach: callback is not callable".into(),
            ));
        }
        let this_arg = args.get(1).cloned().unwrap_or(Value::Undefined);
        let mut entries: Vec<(String, bool)> = {
            let o = self.obj(storage);
            o.properties
                .iter()
                .map(|(k, _)| (k.to_string_content(), true))
                .collect()
        };
        let mut idx: usize = 0;
        while idx < entries.len() {
            let (key, present) = entries[idx].clone();
            if !present || !self.obj(storage).has_own_str(&key) {
                entries[idx].1 = false;
                idx += 1;
                continue;
            }
            let before_keys: Vec<String> = {
                let o = self.obj(storage);
                o.properties
                    .iter()
                    .map(|(k, _)| k.to_string_content())
                    .collect()
            };
            let v = self.object_get(storage, &key);
            self.call_function(
                cb.clone(),
                this_arg.clone(),
                vec![v.clone(), v, Value::Object(this)],
            )?;
            let after_keys: Vec<String> = {
                let o = self.obj(storage);
                o.properties
                    .iter()
                    .map(|(k, _)| k.to_string_content())
                    .collect()
            };
            for j in 0..entries.len() {
                if !entries[j].1 {
                    continue;
                }
                let k = entries[j].0.clone();
                let before_pos = before_keys.iter().position(|x| x == &k);
                let after_pos = after_keys.iter().position(|x| x == &k);
                match (before_pos, after_pos) {
                    (_, None) => entries[j].1 = false,
                    (Some(b), Some(a)) if a > b => {
                        entries[j].1 = false;
                    }
                    _ => {}
                }
            }
            for k in after_keys {
                let live_entry_exists = entries.iter().any(|(ek, live)| *live && *ek == k);
                if !live_entry_exists {
                    entries.push((k, true));
                }
            }
            idx += 1;
        }
        Ok(Value::Undefined)
    }

    pub fn set_record_iter_open(
        &mut self,
        other: &Value,
        keys_fn: &Value,
        op: &str,
    ) -> Result<(ObjectRef, Value), RuntimeError> {
        let other_id = match other {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(format!(
                    "Set.prototype.{}: argument is not an object",
                    op
                )))
            }
        };
        let _roots = self.push_temporary_value_roots(&[Value::Object(other_id), keys_fn.clone()]);
        let iter = self.call_function(keys_fn.clone(), Value::Object(other_id), Vec::new())?;
        let iter_id = match iter {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(format!(
                    "Set.prototype.{}: keys() did not return an object",
                    op
                )))
            }
        };
        let _roots = self.push_temporary_value_roots(&[
            Value::Object(other_id),
            keys_fn.clone(),
            Value::Object(iter_id),
        ]);
        let next_fn = self.spec_get(&Value::Object(iter_id), "next")?;
        if !self.is_callable(&next_fn) {
            return Err(RuntimeError::TypeError(format!(
                "Set.prototype.{}: keys() iterator has no callable next",
                op
            )));
        }
        Ok((iter_id, next_fn))
    }

    pub fn set_record_iter_step(
        &mut self,
        iter_id: ObjectRef,
        next_fn: &Value,
        op: &str,
    ) -> Result<Option<Value>, RuntimeError> {
        let _roots = self.push_temporary_value_roots(&[Value::Object(iter_id), next_fn.clone()]);
        let result = self.call_function(next_fn.clone(), Value::Object(iter_id), Vec::new())?;
        let rid = match result {
            Value::Object(id) => id,
            _ => {
                let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                return Err(RuntimeError::TypeError(format!(
                    "Set.prototype.{}: keys() next did not return an object",
                    op
                )));
            }
        };
        let _roots = self.push_temporary_value_roots(&[
            Value::Object(iter_id),
            next_fn.clone(),
            Value::Object(rid),
        ]);
        let done_v = self.spec_get(&Value::Object(rid), "done")?;
        if crate::abstract_ops::to_boolean(&done_v) {
            return Ok(None);
        }
        let _roots = self.push_temporary_value_roots(&[
            Value::Object(iter_id),
            next_fn.clone(),
            Value::Object(rid),
            done_v,
        ]);
        let mut v = self.spec_get(&Value::Object(rid), "value")?;
        if let Value::Number(n) = &v {
            if *n == 0.0 && n.is_sign_negative() {
                v = Value::Number(0.0);
            }
        }
        Ok(Some(v))
    }

    pub fn set_record_keys(
        &mut self,
        other: &Value,
        keys_fn: &Value,
        op: &str,
    ) -> Result<Vec<Value>, RuntimeError> {
        let other_id = match other {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(format!(
                    "Set.prototype.{}: argument is not an object",
                    op
                )))
            }
        };
        let _roots = self.push_temporary_value_roots(&[Value::Object(other_id), keys_fn.clone()]);
        let iter = self.call_function(keys_fn.clone(), Value::Object(other_id), Vec::new())?;
        let iter_id = match iter {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(format!(
                    "Set.prototype.{}: keys() did not return an object",
                    op
                )))
            }
        };
        let _roots = self.push_temporary_value_roots(&[
            Value::Object(other_id),
            keys_fn.clone(),
            Value::Object(iter_id),
        ]);
        let next_fn = self.spec_get(&Value::Object(iter_id), "next")?;
        if !self.is_callable(&next_fn) {
            return Err(RuntimeError::TypeError(format!(
                "Set.prototype.{}: keys() iterator has no callable next",
                op
            )));
        }
        let mut out = Vec::new();
        loop {
            let mut roots = vec![
                Value::Object(other_id),
                Value::Object(iter_id),
                next_fn.clone(),
            ];
            roots.extend(out.iter().cloned());
            let _roots = self.push_temporary_value_roots(&roots);
            let result = self.call_function(next_fn.clone(), Value::Object(iter_id), Vec::new())?;
            let rid = match result {
                Value::Object(id) => id,
                _ => {
                    let _ = crate::intrinsics::iter_close_rt(self, iter_id);
                    return Err(RuntimeError::TypeError(format!(
                        "Set.prototype.{}: keys() next did not return an object",
                        op
                    )));
                }
            };
            let mut roots = vec![
                Value::Object(other_id),
                Value::Object(iter_id),
                next_fn.clone(),
                Value::Object(rid),
            ];
            roots.extend(out.iter().cloned());
            let _roots = self.push_temporary_value_roots(&roots);
            let done_v = self.spec_get(&Value::Object(rid), "done")?;
            if crate::abstract_ops::to_boolean(&done_v) {
                break;
            }
            let mut roots = vec![
                Value::Object(other_id),
                Value::Object(iter_id),
                next_fn.clone(),
                Value::Object(rid),
                done_v,
            ];
            roots.extend(out.iter().cloned());
            let _roots = self.push_temporary_value_roots(&roots);
            let mut v = self.spec_get(&Value::Object(rid), "value")?;
            if let Value::Number(n) = &v {
                if *n == 0.0 && n.is_sign_negative() {
                    v = Value::Number(0.0);
                }
            }
            out.push(v);
        }
        Ok(out)
    }

    pub fn get_set_record(
        &mut self,
        other: &Value,
        op: &str,
    ) -> Result<(f64, Value, Value), RuntimeError> {
        let id = match other {
            Value::Object(id) => *id,
            _ => {
                return Err(RuntimeError::TypeError(format!(
                    "Set.prototype.{}: argument is not an object",
                    op
                )))
            }
        };
        let other_v = Value::Object(id);
        let size = self.spec_get(&other_v, "size")?;
        if matches!(size, Value::BigInt(_)) {
            return Err(RuntimeError::TypeError(format!(
                "Set.prototype.{}: argument's size is a BigInt",
                op
            )));
        }
        let size_n = self.coerce_to_number(&size)?;
        if size_n.is_nan() {
            return Err(RuntimeError::TypeError(format!(
                "Set.prototype.{}: argument has invalid size",
                op
            )));
        }
        let has = self.spec_get(&other_v, "has")?;
        if !self.is_callable(&has) {
            return Err(RuntimeError::TypeError(format!(
                "Set.prototype.{}: argument's has property is not callable",
                op
            )));
        }
        let keys = self.spec_get(&other_v, "keys")?;
        if !self.is_callable(&keys) {
            return Err(RuntimeError::TypeError(format!(
                "Set.prototype.{}: argument's keys property is not callable",
                op
            )));
        }
        Ok((size_n, has, keys))
    }

    pub fn validate_set_like(&mut self, other: &Value, op: &str) -> Result<(), RuntimeError> {
        self.get_set_record(other, op).map(|_| ())
    }

    pub(super) fn map_this_and_storage(
        &mut self,
        who: &str,
    ) -> Result<(ObjectRef, ObjectRef), RuntimeError> {
        let this = match self.current_this() {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(format!(
                    "Map.prototype.{}: this is not a Map object",
                    who
                )))
            }
        };
        let map_only = matches!(
            who,
            "clear" | "forEach" | "values" | "keys" | "entries" | "@@iterator"
        );
        if map_only && matches!(self.object_get(this, "__is_weakmap"), Value::Boolean(true)) {
            return Err(RuntimeError::TypeError(format!(
                "Map.prototype.{}: this is a WeakMap, not a Map",
                who
            )));
        }
        let storage = match self.object_get(this, "__map_data") {
            Value::Object(id) => id,
            _ => {
                return Err(RuntimeError::TypeError(format!(
                    "Map.prototype.{}: this is not a Map object",
                    who
                )))
            }
        };
        Ok((this, storage))
    }

    pub(super) fn map_decode_key(&mut self, this: ObjectRef, k: &str) -> Value {
        if k.starts_with("__objkey@") || k.starts_with("@@sym:") {
            if let Value::Object(orig_id) = self.object_get(this, "__map_orig_keys") {
                let v = self.object_get(orig_id, k);
                if !matches!(v, Value::Undefined) {
                    return v;
                }
            }
        }
        if let Value::Object(orig_id) = self.object_get(this, "__map_orig_keys") {
            let v = self.object_get(orig_id, k);
            if !matches!(v, Value::Undefined) {
                return v;
            }
        }
        Value::String(std::rc::Rc::new(crate::value::JsString::from(
            k.to_string(),
        )))
    }

    pub fn map_proto_get_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let (_this, storage) = self.map_this_and_storage("get")?;
        let key = args.first().cloned().unwrap_or(Value::Undefined);
        let timing = map_proto_phase_timing_enabled();
        let phase_start = timing.then(Instant::now);
        let key_s = map_storage_key(&key);
        let key_ns = phase_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let lookup_start = timing.then(Instant::now);

        let existed = self.obj(storage).has_own_str(&key_s);
        let lookup_ns = lookup_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        record_map_proto_storage_churn("get", key_s.len(), existed);
        if !existed {
            if timing {
                record_map_proto_phase_timing("get", key_ns, lookup_ns, 0, 0, false);
            }
            return Ok(Value::Undefined);
        }

        let read_start = timing.then(Instant::now);
        let value = self
            .obj(storage)
            .get_own_str_borrowed(&key_s)
            .map(|descriptor| descriptor.value.clone())
            .unwrap_or(Value::Undefined);
        if timing {
            record_map_proto_phase_timing(
                "get",
                key_ns,
                lookup_ns,
                read_start
                    .map(|start| start.elapsed().as_nanos() as u64)
                    .unwrap_or(0),
                0,
                true,
            );
        }
        Ok(value)
    }

    pub fn map_proto_set_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let (this, storage) = self.map_this_and_storage("set")?;
        let key = args.first().cloned().unwrap_or(Value::Undefined);

        let key = canonicalize_collection_key(key);
        let val = args.get(1).cloned().unwrap_or(Value::Undefined);
        let timing = map_proto_phase_timing_enabled();
        let phase_start = timing.then(Instant::now);
        let key_s = map_storage_key(&key);
        let key_is_string = matches!(key, Value::String(_));
        let producer_witness = knucleotide_map_proto_set_producer_witness_enabled();
        let key_ns = phase_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        let lookup_start = timing.then(Instant::now);
        let existed = self.obj(storage).has_own_str(&key_s);
        let lookup_ns = lookup_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        record_map_proto_storage_churn("set", key_s.len(), existed);
        if key_is_string && !producer_witness {
            let mutation_start = timing.then(Instant::now);
            self.object_set_map_storage_data(storage, key_s, val.clone());
            self.record_global_ephemeron_mutation(this, &key, &val);
            if timing {
                record_map_proto_phase_timing(
                    "set",
                    key_ns,
                    lookup_ns,
                    mutation_start
                        .map(|start| start.elapsed().as_nanos() as u64)
                        .unwrap_or(0),
                    0,
                    existed,
                );
            }
            return Ok(Value::Object(this));
        }
        let mutation_start = timing.then(Instant::now);
        self.object_set_map_storage_data(storage, key_s.clone(), val.clone());
        self.record_global_ephemeron_mutation(this, &key, &val);
        let mutation_ns = mutation_start
            .map(|start| start.elapsed().as_nanos() as u64)
            .unwrap_or(0);
        if producer_witness {
            rusty_js_jit::deopt::record_knucleotide_map_proto_set_storage_publish(
                key_s.len(),
                !existed,
                key_is_string,
                matches!(self.object_get(storage, &key_s), Value::Number(_)),
            );
        }
        let metadata_start = timing.then(Instant::now);
        if !key_is_string {
            self.record_map_inserted_key_metadata(this, storage, &key_s, &key);
        }
        if timing {
            record_map_proto_phase_timing(
                "set",
                key_ns,
                lookup_ns,
                mutation_ns,
                metadata_start
                    .map(|start| start.elapsed().as_nanos() as u64)
                    .unwrap_or(0),
                existed,
            );
        }
        Ok(Value::Object(this))
    }

    pub fn map_proto_get_or_insert_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let (this, storage) = self.map_this_and_storage("getOrInsert")?;
        let key = args.first().cloned().unwrap_or(Value::Undefined);

        let key = canonicalize_collection_key(key);
        let val = args.get(1).cloned().unwrap_or(Value::Undefined);
        let key_s = map_storage_key(&key);
        if self.obj(storage).has_own_str(&key_s) {
            return Ok(self.object_get(storage, &key_s));
        }
        self.object_set_map_storage_data(storage, key_s.clone(), val.clone());
        self.record_map_inserted_key_metadata(this, storage, &key_s, &key);
        Ok(val)
    }

    pub fn map_proto_has_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let (_this, storage) = self.map_this_and_storage("has")?;
        let key = args.first().cloned().unwrap_or(Value::Undefined);
        let key_s = map_storage_key(&key);
        let existed = self.obj(storage).has_own_str(&key_s);
        record_map_proto_storage_churn("has", key_s.len(), existed);
        Ok(Value::Boolean(existed))
    }

    pub fn map_proto_delete_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let (this, storage) = self.map_this_and_storage("delete")?;
        let key = args.first().cloned().unwrap_or(Value::Undefined);
        let key_s = map_storage_key(&key);
        let position = self.collection_storage_position(storage, &key_s);
        let existed = self.obj_mut(storage).remove_str(&key_s).is_some();
        if existed {
            self.collection_rebase_iterators(this, position);
        }
        record_map_proto_storage_churn("delete", key_s.len(), existed);
        if matches!(self.object_get(this, "__is_weakmap"), Value::Boolean(true)) {
            self.unregister_weak_collection_symbol_key(this, storage, &key_s);
        }
        Ok(Value::Boolean(existed))
    }

    pub fn map_proto_clear_via(&mut self) -> Result<Value, RuntimeError> {
        let (this, _storage) = self.map_this_and_storage("clear")?;
        let fresh = self.alloc_object(crate::value::Object::new_ordinary());
        self.object_set(this, "__map_data".into(), Value::Object(fresh));
        self.collection_rebase_iterators(this, None);
        Ok(Value::Undefined)
    }

    pub fn map_proto_get_or_insert_computed_via(
        &mut self,
        args: &[Value],
    ) -> Result<Value, RuntimeError> {
        let (this, storage) = self.map_this_and_storage("getOrInsertComputed")?;
        let key = args.first().cloned().unwrap_or(Value::Undefined);
        let cb = args.get(1).cloned().unwrap_or(Value::Undefined);
        if !self.is_callable(&cb) {
            return Err(RuntimeError::TypeError(
                "Map.prototype.getOrInsertComputed: callbackfn is not callable".into(),
            ));
        }
        let key_s = map_storage_key(&key);

        let canon_key = match &key {
            Value::Number(n) if *n == 0.0 && n.is_sign_negative() => Value::Number(0.0),
            other => other.clone(),
        };

        if self.obj(storage).has_own_str(&key_s) {
            return Ok(self.object_get(storage, &key_s));
        }
        let val = self.call_function(cb, Value::Undefined, vec![canon_key.clone()])?;

        let present_after = self.obj(storage).has_own_str(&key_s);
        self.object_set_map_storage_data(storage, key_s.clone(), val.clone());
        if !present_after {
            self.record_map_inserted_key_metadata(this, storage, &key_s, &canon_key);
        }
        Ok(val)
    }

    pub fn map_proto_for_each_via(&mut self, args: &[Value]) -> Result<Value, RuntimeError> {
        let (this, storage) = self.map_this_and_storage("forEach")?;
        let cb = args.first().cloned().unwrap_or(Value::Undefined);

        if !self.is_callable(&cb) {
            return Err(RuntimeError::TypeError(
                "Map.prototype.forEach: callback is not callable".into(),
            ));
        }
        let this_arg = args.get(1).cloned().unwrap_or(Value::Undefined);
        let mut entries: Vec<(String, bool)> = {
            let o = self.obj(storage);
            o.properties
                .iter()
                .map(|(k, _)| (k.to_string_content(), true))
                .collect()
        };
        let mut idx: usize = 0;
        while idx < entries.len() {
            let (key, present) = entries[idx].clone();
            if !present || !self.obj(storage).has_own_str(&key) {
                entries[idx].1 = false;
                idx += 1;
                continue;
            }
            let before_keys: Vec<String> = {
                let o = self.obj(storage);
                o.properties
                    .iter()
                    .map(|(k, _)| k.to_string_content())
                    .collect()
            };
            let v = self.object_get(storage, &key);
            let key_v = self.map_decode_key(this, &key);
            self.call_function(
                cb.clone(),
                this_arg.clone(),
                vec![v, key_v, Value::Object(this)],
            )?;
            let after_keys: Vec<String> = {
                let o = self.obj(storage);
                o.properties
                    .iter()
                    .map(|(k, _)| k.to_string_content())
                    .collect()
            };
            for j in 0..entries.len() {
                if !entries[j].1 {
                    continue;
                }
                let k = entries[j].0.clone();
                let before_pos = before_keys.iter().position(|x| x == &k);
                let after_pos = after_keys.iter().position(|x| x == &k);
                match (before_pos, after_pos) {
                    (_, None) => entries[j].1 = false,
                    (Some(b), Some(a)) if a > b => {
                        entries[j].1 = false;
                    }
                    _ => {}
                }
            }
            for k in after_keys {
                let live_entry_exists = entries.iter().any(|(ek, live)| *live && *ek == k);
                if !live_entry_exists {
                    entries.push((k, true));
                }
            }
            idx += 1;
        }
        Ok(Value::Undefined)
    }

    pub fn map_proto_values_via(&mut self) -> Result<Value, RuntimeError> {

        let (this, _storage) = self.map_this_and_storage("values")?;
        Ok(Value::Object(crate::iterator::make_map_iterator(
            self, this, "value",
        )))
    }

    pub fn map_proto_keys_via(&mut self) -> Result<Value, RuntimeError> {

        let (this, _storage) = self.map_this_and_storage("keys")?;
        Ok(Value::Object(crate::iterator::make_map_iterator(
            self, this, "key",
        )))
    }

    pub fn map_proto_entries_via(&mut self) -> Result<Value, RuntimeError> {

        let (this, _storage) = self.map_this_and_storage("entries")?;
        Ok(Value::Object(crate::iterator::make_map_iterator(
            self, this, "entry",
        )))
    }
}

impl Runtime {
    pub(crate) fn collection_register_iterator(&mut self, target: ObjectRef, iterator: ObjectRef) {
        let registry = match self.object_get(target, "__coll_live_iterators") {
            Value::Object(registry) => registry,
            _ => {
                let registry = self.alloc_object(crate::value::Object::new_array());
                self.object_set(registry, "length".into(), Value::Number(0.0));
                self.set_engine_sentinel(target, "__coll_live_iterators", Value::Object(registry));
                registry
            }
        };
        let length = self.array_length(registry);
        self.object_set(registry, length.to_string(), Value::Object(iterator));
        self.object_set(
            registry,
            "length".into(),
            Value::Number((length + 1) as f64),
        );
    }

    pub(crate) fn collection_storage_position(
        &self,
        storage: ObjectRef,
        key: &str,
    ) -> Option<usize> {
        let key = crate::value::PropertyKey::String(key.to_string());
        self.obj(storage)
            .properties
            .position_by_hash_match(&key, |candidate| *candidate == key)
    }

    pub(crate) fn collection_rebase_iterators(
        &mut self,
        target: ObjectRef,
        removed: Option<usize>,
    ) {
        let Value::Object(registry) = self.object_get(target, "__coll_live_iterators") else {
            return;
        };
        let length = self.array_length(registry);
        let mut live = Vec::with_capacity(length);
        for index in 0..length {
            let Value::Object(iterator) = self.object_get(registry, &index.to_string()) else {
                continue;
            };
            if self.heap.get(iterator).is_none()
                || crate::abstract_ops::to_boolean(&self.object_get(iterator, "__coll_done"))
            {
                continue;
            }
            if let Some(desc) = self.obj_mut(iterator).get_own_mut("__coll_index") {
                if let Value::Number(position) = desc.value {
                    let position = position as usize;
                    let rebased = match removed {
                        Some(p) if position > p => position - 1,
                        Some(_) => position,
                        None => 0,
                    };
                    desc.value = Value::Number(rebased as f64);
                }
            }
            live.push(iterator);
        }
        let fresh = self.alloc_object(crate::value::Object::new_array());
        for (index, iterator) in live.iter().enumerate() {
            self.object_set(fresh, index.to_string(), Value::Object(*iterator));
        }
        self.object_set(fresh, "length".into(), Value::Number(live.len() as f64));
        self.set_engine_sentinel(target, "__coll_live_iterators", Value::Object(fresh));
    }
}
