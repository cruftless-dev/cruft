use super::{FrameSnapshot, Runtime};
use crate::value::{InternalKind, ObjectRef, PropertyDescriptor, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default, Clone)]
pub struct RealmRecord {
    pub object_prototype: Option<rusty_js_gc::ObjectId>,
    pub array_prototype: Option<rusty_js_gc::ObjectId>,
    pub function_prototype: Option<rusty_js_gc::ObjectId>,
    pub async_function_prototype: Option<rusty_js_gc::ObjectId>,
    pub promise_prototype: Option<rusty_js_gc::ObjectId>,
    pub promise_prototype_then: Option<rusty_js_gc::ObjectId>,
    pub string_prototype: Option<rusty_js_gc::ObjectId>,
    pub number_prototype: Option<rusty_js_gc::ObjectId>,
    pub boolean_prototype: Option<rusty_js_gc::ObjectId>,
    pub bigint_prototype: Option<rusty_js_gc::ObjectId>,
    pub symbol_prototype: Option<rusty_js_gc::ObjectId>,
    pub regexp_prototype: Option<rusty_js_gc::ObjectId>,
    pub iterator_prototype: Option<rusty_js_gc::ObjectId>,
    pub array_iterator_prototype: Option<rusty_js_gc::ObjectId>,
    pub string_iterator_prototype: Option<rusty_js_gc::ObjectId>,
    pub regexp_string_iterator_prototype: Option<rusty_js_gc::ObjectId>,
    pub generator_prototype: Option<rusty_js_gc::ObjectId>,
    pub generator_function_prototype: Option<rusty_js_gc::ObjectId>,
    pub async_iterator_prototype: Option<rusty_js_gc::ObjectId>,
    pub async_generator_prototype: Option<rusty_js_gc::ObjectId>,
    pub async_generator_function_prototype: Option<rusty_js_gc::ObjectId>,
    pub global: Option<rusty_js_gc::ObjectId>,

    pub vm_context: Option<rusty_js_gc::ObjectId>,

    pub vm_global_baseline: HashMap<String, Value>,
    pub globals_overrides: HashMap<String, Value>,

    pub membrane_roots: Vec<Value>,
    pub global_lexical_bindings: HashMap<String, Value>,
    pub global_immutable_lexical_bindings: HashSet<String>,
    pub global_var_names: HashSet<String>,
    pub primordial_snapshot: Vec<HashMap<String, Value>>,
    pub ambient_denied: bool,
    pub independent_gc_allowed: bool,

    pub primordial_full_snapshot: Vec<HashMap<String, PropertyDescriptor>>,
    pub capability_mode: crate::caps::CapMode,
    pub intl_fallback_symbol: Option<std::rc::Rc<String>>,

    pub microtask_mode_after_evaluate: bool,

    pub code_generation_strings_disallowed: bool,
    pub code_generation_wasm_disallowed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LejitRelationalBoundaryStatus {
    PrimitiveBoolean,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LejitRelationalOperator {
    Lt,
    Gt,
    Le,
    Ge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LejitRelationalBoundaryResult {
    pub status: LejitRelationalBoundaryStatus,
    pub value: bool,
}

pub fn value_kind_name(value: &Value) -> &'static str {
    match value {
        Value::Undefined => "undefined",
        Value::Null => "null",
        Value::Boolean(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Object(_) => "object",
        Value::Symbol(_) => "symbol",
        Value::BigInt(_) => "bigint",
    }
}

impl Runtime {

    pub fn type_of_value(&self, v: &Value) -> &'static str {
        match v {
            Value::Object(id) => {
                let o = self.obj(*id);
                if matches!(o.internal_kind, InternalKind::IsHtmlDda) {
                    return "undefined";
                }
                if matches!(
                    o.internal_kind,
                    InternalKind::Function(_)
                        | InternalKind::Closure(_)
                        | InternalKind::BoundFunction(_)
                ) {
                    "function"
                } else if let InternalKind::Proxy(p) = &o.internal_kind {

                    self.type_of_value(&Value::Object(p.target))
                } else {
                    "object"
                }
            }
            other => other.type_of(),
        }
    }

    pub fn is_callable(&self, v: &Value) -> bool {
        if let Value::Object(id) = v {
            return self.is_callable_object(*id);
        }
        false
    }

    pub(crate) fn is_callable_object(&self, id: ObjectRef) -> bool {
        match &self.obj(id).internal_kind {
            crate::value::InternalKind::Function(_)
            | crate::value::InternalKind::Closure(_)
            | crate::value::InternalKind::BoundFunction(_)
            | crate::value::InternalKind::IsHtmlDda => true,
            crate::value::InternalKind::Proxy(p) if !p.revoked => self.is_callable_object(p.target),
            _ => false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct FinalizationCell {
    pub id: u64,
    pub registry: rusty_js_gc::ObjectId,
    pub target: FinalizationTarget,
    pub held_value: Value,
    pub unregister_token: Option<Value>,
    pub enqueued: bool,
}

#[derive(Clone, Debug)]
pub enum FinalizationTarget {
    Object(rusty_js_gc::ObjectId),
    Symbol(std::rc::Weak<String>),
}

#[derive(Clone, Debug)]
pub struct AsyncResourceDestroyCell {
    pub target: rusty_js_gc::ObjectId,
    pub async_id: f64,
    pub enqueued: bool,
}

#[derive(Clone, Debug)]
pub struct WeakCollectionSymbolKey {
    pub collection: rusty_js_gc::ObjectId,
    pub storage: rusty_js_gc::ObjectId,
    pub key: String,
    pub symbol: std::rc::Weak<String>,
}

#[derive(Debug, Clone)]
pub struct CtorRegistration {
    pub ctor: ObjectRef,
    pub mode: CtorRegistrationMode,
    pub reconstruct: ObjectRef,
    pub shape_hash: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CtorRegistrationMode {
    Clone,
    Transfer,
}

impl CtorRegistrationMode {
    pub fn parse(raw: &str) -> Result<Self, RuntimeError> {
        match raw {
            "clone" | "cloneAs" => Ok(Self::Clone),
            "transfer" | "transferAs" => Ok(Self::Transfer),
            _ => Err(RuntimeError::TypeError(
                "Ctor_id registration mode must be clone or transfer".into(),
            )),
        }
    }

    pub fn symbol_key(self) -> &'static str {
        match self {
            Self::Clone => "@@cloneAs",
            Self::Transfer => "@@transferAs",
        }
    }

    pub fn error(self, msg: impl Into<String>) -> RuntimeError {
        match self {
            Self::Clone => RuntimeError::TypeError(format!("DataCloneError: {}", msg.into())),
            Self::Transfer => RuntimeError::TypeError(format!("TransferError: {}", msg.into())),
        }
    }

    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Clone => "clone",
            Self::Transfer => "transfer",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RealmCollectionError {
    CrossOwnerEdge(rusty_js_gc::CrossOwnerEdge),
    RealmNotIndependentlyCollectable { owner: usize },
}

#[derive(Debug, Clone)]
pub enum RuntimeError {
    CompileError(String),
    TypeError(String),
    ReferenceError(String),
    RangeError(String),

    SyntaxError(String),
    Unimplemented(String),

    Thrown(Value),

    AsyncHookFatal(Value),

    ModuleAwaitSuspended(FrameSnapshot, Value),

    AsyncAwaitSuspended(FrameSnapshot, Value),

    Interrupted,

    StepBudgetExceeded {
        limit: u64,
        attempted: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AgentId(u64);

impl AgentId {
    pub const DEFAULT: Self = Self(0);

    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u64 {
        self.0
    }
}

pub type HostCompletionJob = Box<dyn FnOnce(&mut Runtime) + Send>;
