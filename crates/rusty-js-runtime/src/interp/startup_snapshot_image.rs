use super::Runtime;
use crate::value::{
    new_upvalue_cell, CapturedBinding, FunctionProtoCarrier, InternalKind, JsString, Object,
    ObjectRef, PropertyDescriptor, PropertyKey, Value,
};
use crate::RuntimeError;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

pub const STARTUP_SNAPSHOT_MAGIC: [u8; 8] = *b"CRFTSNP1";

pub const STARTUP_SNAPSHOT_SCHEMA_VERSION: u16 = 5;
pub const STARTUP_SNAPSHOT_FRAME_HEADER_LEN: usize = 26;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotFrameError {
    TooLarge,
    Truncated,
    BadMagic,
    UnsupportedSchema,
    ForeignRuntime,
    LengthMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotCodecError {
    Truncated,
    InvalidTag,
    InvalidUtf8,
    TooLarge,
}

pub fn encode_startup_snapshot_data(value: &StartupSnapshotDataValue, out: &mut Vec<u8>) {
    match value {
        StartupSnapshotDataValue::Undefined => out.push(0),
        StartupSnapshotDataValue::Null => out.push(1),
        StartupSnapshotDataValue::Boolean(v) => {
            out.push(2);
            out.push(u8::from(*v));
        }
        StartupSnapshotDataValue::Number(v) => {
            out.push(3);
            out.extend_from_slice(&v.to_le_bytes());
        }
        StartupSnapshotDataValue::String(v) | StartupSnapshotDataValue::BigInt(v) => {
            out.push(if matches!(value, StartupSnapshotDataValue::String(_)) {
                4
            } else {
                5
            });
            out.extend_from_slice(&(v.len() as u32).to_le_bytes());
            out.extend_from_slice(v.as_bytes());
        }
    }
}

pub fn decode_startup_snapshot_data(
    input: &mut &[u8],
    max_string_len: usize,
) -> Result<StartupSnapshotDataValue, StartupSnapshotCodecError> {
    let Some((&tag, rest)) = input.split_first() else {
        return Err(StartupSnapshotCodecError::Truncated);
    };
    *input = rest;
    let take = |input: &mut &[u8], len: usize| -> Result<Vec<u8>, StartupSnapshotCodecError> {
        if input.len() < len {
            return Err(StartupSnapshotCodecError::Truncated);
        }
        let bytes = input[..len].to_vec();
        *input = &input[len..];
        Ok(bytes)
    };
    match tag {
        0 => Ok(StartupSnapshotDataValue::Undefined),
        1 => Ok(StartupSnapshotDataValue::Null),
        2 => {
            let byte = take(input, 1)?[0];
            match byte {
                0 => Ok(StartupSnapshotDataValue::Boolean(false)),
                1 => Ok(StartupSnapshotDataValue::Boolean(true)),
                _ => Err(StartupSnapshotCodecError::InvalidTag),
            }
        }
        3 => {
            let bytes = take(input, 8)?;
            Ok(StartupSnapshotDataValue::Number(u64::from_le_bytes(
                bytes.try_into().unwrap(),
            )))
        }
        4 | 5 => {
            let bytes = take(input, 4)?;
            let len = u32::from_le_bytes(bytes.try_into().unwrap()) as usize;
            if len > max_string_len {
                return Err(StartupSnapshotCodecError::TooLarge);
            }
            let text = String::from_utf8(take(input, len)?)
                .map_err(|_| StartupSnapshotCodecError::InvalidUtf8)?;
            Ok(if tag == 4 {
                StartupSnapshotDataValue::String(text)
            } else {
                StartupSnapshotDataValue::BigInt(text)
            })
        }
        _ => Err(StartupSnapshotCodecError::InvalidTag),
    }
}

pub fn encode_startup_snapshot_value(value: &StartupSnapshotImageValue, out: &mut Vec<u8>) {
    match value {
        StartupSnapshotImageValue::Data(value) => {
            out.push(0);
            encode_startup_snapshot_data(value, out);
        }
        StartupSnapshotImageValue::Node(node) => {
            out.push(1);
            out.extend_from_slice(&node.to_le_bytes());
        }
    }
}

pub fn decode_startup_snapshot_value(
    input: &mut &[u8],
    max_string_len: usize,
) -> Result<StartupSnapshotImageValue, StartupSnapshotCodecError> {
    let Some((&tag, rest)) = input.split_first() else {
        return Err(StartupSnapshotCodecError::Truncated);
    };
    *input = rest;
    match tag {
        0 => {
            decode_startup_snapshot_data(input, max_string_len).map(StartupSnapshotImageValue::Data)
        }
        1 => {
            if input.len() < 4 {
                return Err(StartupSnapshotCodecError::Truncated);
            }
            let node = u32::from_le_bytes(input[..4].try_into().unwrap());
            *input = &input[4..];
            Ok(StartupSnapshotImageValue::Node(node))
        }
        _ => Err(StartupSnapshotCodecError::InvalidTag),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotGraphLimitError {
    TooManyNodes,
    TooManyProperties,
    TooManyElements,
}

pub fn validate_startup_snapshot_graph_limits(
    graph: &StartupSnapshotObjectGraph,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
) -> Result<(), StartupSnapshotGraphLimitError> {
    if graph.objects.len() > max_nodes {
        return Err(StartupSnapshotGraphLimitError::TooManyNodes);
    }
    let mut properties = 0usize;
    let mut elements = 0usize;
    for object in &graph.objects {
        properties = properties.saturating_add(object.properties.len());
        elements = elements
            .saturating_add(object.dense_elements.len())
            .saturating_add(object.map_entries.len().saturating_mul(2))
            .saturating_add(object.set_entries.len())
            .saturating_add(object.buffer_bytes.as_ref().map_or(0, Vec::len));
        if properties > max_properties {
            return Err(StartupSnapshotGraphLimitError::TooManyProperties);
        }
        if elements > max_elements {
            return Err(StartupSnapshotGraphLimitError::TooManyElements);
        }
    }
    Ok(())
}

pub fn frame_startup_snapshot_payload(
    payload: &[u8],
    runtime_fingerprint: u64,
    max_len: usize,
) -> Result<Vec<u8>, StartupSnapshotFrameError> {
    if payload.len() > max_len {
        return Err(StartupSnapshotFrameError::TooLarge);
    }
    let mut frame = Vec::with_capacity(STARTUP_SNAPSHOT_FRAME_HEADER_LEN + payload.len());
    frame.extend_from_slice(&STARTUP_SNAPSHOT_MAGIC);
    frame.extend_from_slice(&STARTUP_SNAPSHOT_SCHEMA_VERSION.to_le_bytes());
    frame.extend_from_slice(&runtime_fingerprint.to_le_bytes());
    frame.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    frame.extend_from_slice(payload);
    Ok(frame)
}

pub fn validate_startup_snapshot_frame<'a>(
    frame: &'a [u8],
    runtime_fingerprint: u64,
    max_len: usize,
) -> Result<&'a [u8], StartupSnapshotFrameError> {
    if frame.len() < STARTUP_SNAPSHOT_FRAME_HEADER_LEN {
        return Err(StartupSnapshotFrameError::Truncated);
    }
    if frame[..8] != STARTUP_SNAPSHOT_MAGIC {
        return Err(StartupSnapshotFrameError::BadMagic);
    }
    let schema = u16::from_le_bytes([frame[8], frame[9]]);
    if schema != STARTUP_SNAPSHOT_SCHEMA_VERSION {
        return Err(StartupSnapshotFrameError::UnsupportedSchema);
    }
    let fingerprint = u64::from_le_bytes(frame[10..18].try_into().unwrap());
    if fingerprint != runtime_fingerprint {
        return Err(StartupSnapshotFrameError::ForeignRuntime);
    }
    let declared = u64::from_le_bytes(frame[18..26].try_into().unwrap());
    let Ok(declared) = usize::try_from(declared) else {
        return Err(StartupSnapshotFrameError::TooLarge);
    };
    if declared > max_len {
        return Err(StartupSnapshotFrameError::TooLarge);
    }
    let Some(end) = STARTUP_SNAPSHOT_FRAME_HEADER_LEN.checked_add(declared) else {
        return Err(StartupSnapshotFrameError::TooLarge);
    };
    if end != frame.len() {
        return Err(StartupSnapshotFrameError::LengthMismatch);
    }
    Ok(&frame[STARTUP_SNAPSHOT_FRAME_HEADER_LEN..])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotDataValue {
    Undefined,
    Null,
    Boolean(bool),
    Number(u64),
    String(String),
    BigInt(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotValueRejection {
    Symbol,
    Object,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotImageDecodeError {
    InvalidBigInt,
    UnknownNode,
    InvalidLayout,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotImageValue {
    Data(StartupSnapshotDataValue),
    Node(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotImagePrototype {
    DefaultOrdinary,
    Null,
    Node(u32),
    Class(StartupSnapshotSourceClass),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotImageProperty {
    pub key: String,
    pub value: StartupSnapshotImageValue,
    pub writable: bool,
    pub enumerable: bool,
    pub configurable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotMapEntry {
    pub key: StartupSnapshotImageValue,
    pub value: StartupSnapshotImageValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotSetEntry {
    pub value: StartupSnapshotImageValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotOrdinaryObject {
    pub is_array: bool,
    pub is_map: bool,
    pub is_set: bool,
    pub prototype: StartupSnapshotImagePrototype,
    pub extensible: bool,
    pub dense_elements: Vec<StartupSnapshotImageValue>,
    pub map_entries: Vec<StartupSnapshotMapEntry>,
    pub set_entries: Vec<StartupSnapshotSetEntry>,

    pub buffer_bytes: Option<Vec<u8>>,
    pub properties: Vec<StartupSnapshotImageProperty>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotObjectGraph {
    pub root: StartupSnapshotImageValue,
    pub objects: Vec<StartupSnapshotOrdinaryObject>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotSourceClosure {
    pub source: String,

    pub display_name: String,
    pub capture_names: Vec<String>,
    pub captures: StartupSnapshotObjectGraph,

    pub scope_bindings: Vec<StartupSnapshotSourceClassScopeBinding>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotClosureCellGroupClosure {
    pub source: String,
    pub display_name: String,

    pub declaration_origin: Option<rusty_js_bytecode::BindingOrigin>,
    pub capture_names: Vec<String>,
    pub capture_cells: Vec<usize>,

    pub capture_bindings: Vec<StartupSnapshotClosureCaptureBinding>,

    pub capture_origins: Vec<rusty_js_bytecode::BindingOrigin>,
    pub properties: Vec<StartupSnapshotUnifiedRootClosureProperty>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotClosureCaptureBinding {
    Lexical,
    ScriptGlobal,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotClosureCellGroupCell {

    Ordinary(usize),
    Closure(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotClosureCellGroup {
    pub ordinary_graph: StartupSnapshotObjectGraph,
    pub closures: Vec<StartupSnapshotClosureCellGroupClosure>,
    pub cells: Vec<StartupSnapshotClosureCellGroupCell>,
    pub root_closure: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotRootValue {
    Data(StartupSnapshotDataValue),
    OrdinaryNode(usize),
    Closure(usize),
    RegExpNode(usize),
    Scope(StartupSnapshotSourceClassScopeBindingKind),

    BootstrapExport {
        module_name: String,
        export_name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotRegExpValue {
    pub source: String,
    pub flags: String,
    pub last_index: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotPerfObserverValue {
    pub ordinary_node: usize,
    pub callback_closure: usize,
    pub entry_types: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotWeakRefValue {
    pub ordinary_node: usize,
    pub target_node: usize,

    pub internal_facade: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotRootBinding {
    pub global_name: String,
    pub value: StartupSnapshotRootValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotUnifiedRootImageProperty {
    pub key: String,
    pub value: StartupSnapshotRootValue,
    pub writable: bool,
    pub enumerable: bool,
    pub configurable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotUnifiedRootClosureProperty {
    Data(StartupSnapshotUnifiedRootImageProperty),
    Accessor {
        key: String,
        getter: Option<StartupSnapshotRootValue>,
        setter: Option<StartupSnapshotRootValue>,
        enumerable: bool,
        configurable: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotUnifiedRootMapEntry {
    pub key: StartupSnapshotRootValue,
    pub value: StartupSnapshotRootValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotUnifiedRootOrdinaryObject {
    pub is_array: bool,
    pub is_map: bool,
    pub is_set: bool,
    pub prototype: StartupSnapshotImagePrototype,
    pub extensible: bool,
    pub dense_elements: Vec<StartupSnapshotRootValue>,
    pub map_entries: Vec<StartupSnapshotUnifiedRootMapEntry>,
    pub set_entries: Vec<StartupSnapshotRootValue>,
    pub buffer_bytes: Option<Vec<u8>>,
    pub properties: Vec<StartupSnapshotUnifiedRootImageProperty>,
}

const STARTUP_SNAPSHOT_UNBOUND_NET_SERVER_MARKER: &str =
    "__cruft_startup_snapshot_unbound_net_server";
const STARTUP_SNAPSHOT_FIXED_UINT8_ARRAY_MARKER: &str =
    "__cruft_startup_snapshot_fixed_uint8_array";

fn startup_snapshot_is_unbound_net_server(runtime: &Runtime, id: ObjectRef) -> bool {
    matches!(
        runtime.object_get(id, STARTUP_SNAPSHOT_UNBOUND_NET_SERVER_MARKER),
        Value::Boolean(true)
    )
}

fn startup_snapshot_native_function(value: &Value, runtime: &Runtime) -> bool {
    matches!(
        value,
        Value::Object(id) if matches!(runtime.obj(*id).internal_kind, InternalKind::Function(_))
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotUnifiedRootValueGraph {
    pub roots: Vec<StartupSnapshotRootBinding>,
    pub ordinary_nodes: Vec<StartupSnapshotUnifiedRootOrdinaryObject>,
    pub closures: Vec<StartupSnapshotClosureCellGroupClosure>,
    pub cells: Vec<StartupSnapshotRootValue>,
    pub regexps: Vec<StartupSnapshotRegExpValue>,
    pub perf_observers: Vec<StartupSnapshotPerfObserverValue>,
    pub weak_refs: Vec<StartupSnapshotWeakRefValue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotUnifiedRootValueGraphError {
    EmptyRootName,
    DuplicateRootName,
    UnknownOrdinaryNode,
    UnknownClosure,
    UnknownRegExp,
    UnknownCell,
    InvalidData,
    InvalidClosure,
    InvalidObjectLayout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotUnifiedRootOrdinaryProjectionError {
    InvalidGraph(StartupSnapshotUnifiedRootValueGraphError),
    ClosureEdge,
    IndexOverflow,
    InvalidLayout,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotUnifiedRootRestoreError {
    NotQuiescent(Vec<StartupSnapshotQuiescenceBlocker>),
    InvalidGraph(StartupSnapshotUnifiedRootValueGraphError),
    Projection(StartupSnapshotUnifiedRootOrdinaryProjectionError),
    Restore(StartupSnapshotSourceClosureRestoreError),
    RootMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotUnifiedRootPublishError {
    Restore(StartupSnapshotUnifiedRootRestoreError),
    GlobalCollision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotUnifiedRootPublishArtifactError {
    Artifact(StartupSnapshotUnifiedRootValueGraphArtifactError),
    Publish(StartupSnapshotUnifiedRootPublishError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotUnifiedRootValueGraphCodecError {
    Codec(StartupSnapshotCodecError),
    TooManyRoots,
    TooManyClosures,
    TooManyCells,
    TooManyNodes,
    TooManyProperties,
    TooManyElements,
    InvalidGraph(StartupSnapshotUnifiedRootValueGraphError),
    InvalidTag,
    UnsupportedSchema,
    TrailingBytes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotUnifiedRootValueGraphArtifactError {
    Frame(StartupSnapshotFrameError),
    Graph(StartupSnapshotUnifiedRootValueGraphCodecError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotSourceClass {
    pub source: String,
    pub display_name: String,

    pub scope_bindings: Vec<StartupSnapshotSourceClassScopeBinding>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotSourceClassScopeBinding {
    pub binding_name: String,
    pub kind: StartupSnapshotSourceClassScopeBindingKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotSourceClassScopeBindingKind {
    NamedBootstrapModule {
        module_name: String,
    },
    FreshProcess,

    FreshBootstrapGlobal {
        property_name: String,
    },
}

fn deny_startup_snapshot_source_class_scope(
    _: &str,
    _: &Value,
) -> Option<StartupSnapshotSourceClassScopeBindingKind> {
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotSourceClosureRejection {
    NotClosure,
    LazyProtoMaterializer,
    MissingSource,
    UnsupportedFunctionForm,
    MissingBindingName,
    InvalidBindingName,
    InvalidCaptureBindingName,
    LexicalRuntimeState,
    LiveJitState,
    CaptureArity,
    CaptureBinding,

    NestedClosureCapture,
    InvalidScopeBinding,
    ConflictingScopeBinding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotSourceClassRejection {
    NotClassConstructor,
    LazyProtoMaterializer,
    MissingSource,
    MissingBindingName,
    InvalidBindingName,
    LexicalRuntimeState,
    LiveJitState,
    CapturedMemberState,
    InvalidScopeBinding,
    ConflictingScopeBinding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotSourceClassRestoreError {
    StagingCollision,
    Execution,
    MissingMaterializedClass,
    InvalidMaterializedClass,
    StagingCleanup,
    MissingScopeBinding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotGraphCodecError {
    Codec(StartupSnapshotCodecError),
    TooManyNodes,
    TooManyProperties,
    TooManyElements,
    InvalidReference,
    DuplicateProperty,
    InvalidObjectLayout,
    TrailingBytes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotArtifactError {
    Frame(StartupSnapshotFrameError),
    Graph(StartupSnapshotGraphCodecError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotSourceClosureArtifactError {
    Frame(StartupSnapshotFrameError),
    Closure(StartupSnapshotSourceClosureCodecError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotClosureCellGroupCodecError {
    InvalidTag,
    UnsupportedSchema,
    InvalidGroup,
    TooManyClosures,
    TooManyCells,
    TooManyCaptures,
    Codec(StartupSnapshotCodecError),
    Graph(StartupSnapshotGraphCodecError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotClosureCellGroupArtifactError {
    Frame(StartupSnapshotFrameError),
    Group(StartupSnapshotClosureCellGroupCodecError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotClosureCellGroupCaptureArtifactError {
    NotQuiescent(Vec<StartupSnapshotQuiescenceBlocker>),
    Capture(StartupSnapshotSourceClosureRejection),
    Artifact(StartupSnapshotClosureCellGroupArtifactError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotClosureCellGroupRestoreArtifactError {
    NotQuiescent(Vec<StartupSnapshotQuiescenceBlocker>),
    Artifact(StartupSnapshotClosureCellGroupArtifactError),
    Restore(StartupSnapshotSourceClosureRestoreError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotSourceClassArtifactError {
    Frame(StartupSnapshotFrameError),
    Class(StartupSnapshotSourceClassCodecError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotSourceClosureCodecError {
    InvalidTag,
    UnsupportedSchema,
    MissingBindingName,
    InvalidBindingName,
    InvalidCaptureBindingName,
    InvalidCaptureGraph,
    TooManyCaptures,
    InvalidScopeBinding,
    TooManyScopeBindings,
    Codec(StartupSnapshotCodecError),
    Graph(StartupSnapshotGraphCodecError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotSourceClassCodecError {
    InvalidTag,
    UnsupportedSchema,
    MissingBindingName,
    InvalidBindingName,
    EmptySource,
    InvalidScopeBinding,
    TooManyScopeBindings,
    Codec(StartupSnapshotGraphCodecError),
    TrailingBytes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotCaptureArtifactError {
    NotQuiescent(Vec<StartupSnapshotQuiescenceBlocker>),
    Graph(StartupSnapshotGraphRejection),
    Artifact(StartupSnapshotArtifactError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotRestoreArtifactError {
    NotQuiescent(Vec<StartupSnapshotQuiescenceBlocker>),
    Artifact(StartupSnapshotArtifactError),
    Restore(StartupSnapshotImageDecodeError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotSourceClosureRestoreError {
    NotQuiescent(Vec<StartupSnapshotQuiescenceBlocker>),
    InvalidClosure(StartupSnapshotSourceClosureCodecError),
    Restore(StartupSnapshotImageDecodeError),
    StagingCollision,
    Execution,
    MissingMaterializedClosure,
    InvalidMaterializedClosure,
    StagingCleanup,
    MissingScopeBinding,
    GroupMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotSourceClosureRestoreArtifactError {
    NotQuiescent(Vec<StartupSnapshotQuiescenceBlocker>),
    Artifact(StartupSnapshotSourceClosureArtifactError),
    Restore(StartupSnapshotSourceClosureRestoreError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotSourceClosureCaptureArtifactError {
    NotQuiescent(Vec<StartupSnapshotQuiescenceBlocker>),
    Capture(StartupSnapshotSourceClosureRejection),
    Artifact(StartupSnapshotSourceClosureArtifactError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotSourceClassCaptureArtifactError {
    NotQuiescent(Vec<StartupSnapshotQuiescenceBlocker>),
    Capture(StartupSnapshotSourceClassRejection),
    Artifact(StartupSnapshotSourceClassArtifactError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotSourceClassRestoreArtifactError {
    NotQuiescent(Vec<StartupSnapshotQuiescenceBlocker>),
    Artifact(StartupSnapshotSourceClassArtifactError),
    Restore(StartupSnapshotSourceClassRestoreError),
}

fn snapshot_codec_u32(input: &mut &[u8]) -> Result<u32, StartupSnapshotCodecError> {
    if input.len() < 4 {
        return Err(StartupSnapshotCodecError::Truncated);
    }
    let value = u32::from_le_bytes(input[..4].try_into().expect("length checked"));
    *input = &input[4..];
    Ok(value)
}

fn encode_snapshot_codec_string(
    value: &str,
    out: &mut Vec<u8>,
    max_string_len: usize,
) -> Result<(), StartupSnapshotGraphCodecError> {
    if value.len() > max_string_len || value.len() > u32::MAX as usize {
        return Err(StartupSnapshotGraphCodecError::Codec(
            StartupSnapshotCodecError::TooLarge,
        ));
    }
    out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    out.extend_from_slice(value.as_bytes());
    Ok(())
}

fn decode_snapshot_codec_string(
    input: &mut &[u8],
    max_string_len: usize,
) -> Result<String, StartupSnapshotGraphCodecError> {
    let len = snapshot_codec_u32(input).map_err(StartupSnapshotGraphCodecError::Codec)? as usize;
    if len > max_string_len {
        return Err(StartupSnapshotGraphCodecError::Codec(
            StartupSnapshotCodecError::TooLarge,
        ));
    }
    if input.len() < len {
        return Err(StartupSnapshotGraphCodecError::Codec(
            StartupSnapshotCodecError::Truncated,
        ));
    }
    let value = String::from_utf8(input[..len].to_vec()).map_err(|_| {
        StartupSnapshotGraphCodecError::Codec(StartupSnapshotCodecError::InvalidUtf8)
    })?;
    *input = &input[len..];
    Ok(value)
}

fn encode_startup_snapshot_binding_origin(
    origin: &rusty_js_bytecode::BindingOrigin,
    out: &mut Vec<u8>,
    max_string_len: usize,
) -> Result<(), StartupSnapshotGraphCodecError> {
    use rusty_js_bytecode::BindingOriginKind;
    if origin.owner_source_fingerprint == 0
        || origin.owner_source_length == 0
        || origin.owner_source.len() != origin.owner_source_length as usize
        || origin.start >= origin.end
        || origin.end > origin.owner_source_length
        || origin.lexical_path.len() > u16::MAX as usize
    {
        return Err(StartupSnapshotGraphCodecError::Codec(
            StartupSnapshotCodecError::InvalidTag,
        ));
    }
    let kind = match origin.kind {
        BindingOriginKind::Parameter => 0,
        BindingOriginKind::Var => 1,
        BindingOriginKind::Let => 2,
        BindingOriginKind::Const => 3,
        BindingOriginKind::Using => 4,
        BindingOriginKind::AwaitUsing => 5,
        BindingOriginKind::Function => 6,
        BindingOriginKind::Class => 7,
        BindingOriginKind::Import => 8,
        BindingOriginKind::SelfName => 9,
    };
    out.extend_from_slice(&origin.owner_source_fingerprint.to_le_bytes());
    out.extend_from_slice(&origin.owner_source_length.to_le_bytes());
    encode_snapshot_codec_string(&origin.owner_source, out, max_string_len)?;
    out.extend_from_slice(&origin.start.to_le_bytes());
    out.extend_from_slice(&origin.end.to_le_bytes());
    out.push(kind);
    out.extend_from_slice(&(origin.lexical_path.len() as u16).to_le_bytes());
    for segment in &origin.lexical_path {
        out.extend_from_slice(&segment.to_le_bytes());
    }
    encode_snapshot_codec_string(&origin.name, out, max_string_len)
}

fn decode_startup_snapshot_binding_origin(
    input: &mut &[u8],
    max_string_len: usize,
) -> Result<rusty_js_bytecode::BindingOrigin, StartupSnapshotGraphCodecError> {
    use rusty_js_bytecode::BindingOriginKind;
    let take = |input: &mut &[u8], len: usize| -> Result<Vec<u8>, StartupSnapshotGraphCodecError> {
        if input.len() < len {
            return Err(StartupSnapshotGraphCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        }
        let bytes = input[..len].to_vec();
        *input = &input[len..];
        Ok(bytes)
    };
    let owner_source_fingerprint =
        u64::from_le_bytes(take(input, 8)?.try_into().expect("fixed width"));
    let owner_source_length = u32::from_le_bytes(take(input, 4)?.try_into().expect("fixed width"));
    let owner_source = decode_snapshot_codec_string(input, max_string_len)?;
    let start = u32::from_le_bytes(take(input, 4)?.try_into().expect("fixed width"));
    let end = u32::from_le_bytes(take(input, 4)?.try_into().expect("fixed width"));
    let kind = match take(input, 1)?[0] {
        0 => BindingOriginKind::Parameter,
        1 => BindingOriginKind::Var,
        2 => BindingOriginKind::Let,
        3 => BindingOriginKind::Const,
        4 => BindingOriginKind::Using,
        5 => BindingOriginKind::AwaitUsing,
        6 => BindingOriginKind::Function,
        7 => BindingOriginKind::Class,
        8 => BindingOriginKind::Import,
        9 => BindingOriginKind::SelfName,
        _ => {
            return Err(StartupSnapshotGraphCodecError::Codec(
                StartupSnapshotCodecError::InvalidTag,
            ))
        }
    };
    let lexical_len = u16::from_le_bytes(take(input, 2)?.try_into().expect("fixed width")) as usize;
    let mut lexical_path = Vec::with_capacity(lexical_len);
    for _ in 0..lexical_len {
        lexical_path.push(u16::from_le_bytes(
            take(input, 2)?.try_into().expect("fixed width"),
        ));
    }
    let name = decode_snapshot_codec_string(input, max_string_len)?;
    if owner_source_fingerprint == 0
        || owner_source_length == 0
        || owner_source.len() != owner_source_length as usize
        || start >= end
        || end > owner_source_length
        || name.is_empty()
        || rusty_js_bytecode::lazy_function_source_fingerprint(Some(&owner_source)).0
            != owner_source_fingerprint
    {
        return Err(StartupSnapshotGraphCodecError::Codec(
            StartupSnapshotCodecError::InvalidTag,
        ));
    }
    Ok(rusty_js_bytecode::BindingOrigin {
        name,
        owner_source_fingerprint,
        owner_source_length,
        owner_source: std::rc::Rc::new(owner_source),
        start,
        end,
        kind,
        lexical_path,
    })
}

fn encode_snapshot_codec_value(
    value: &StartupSnapshotImageValue,
    out: &mut Vec<u8>,
    max_string_len: usize,
) -> Result<(), StartupSnapshotGraphCodecError> {
    match value {
        StartupSnapshotImageValue::Data(StartupSnapshotDataValue::String(value))
        | StartupSnapshotImageValue::Data(StartupSnapshotDataValue::BigInt(value)) => {
            if value.len() > max_string_len || value.len() > u32::MAX as usize {
                return Err(StartupSnapshotGraphCodecError::Codec(
                    StartupSnapshotCodecError::TooLarge,
                ));
            }
        }
        _ => {}
    }
    encode_startup_snapshot_value(value, out);
    Ok(())
}

fn decode_snapshot_codec_value(
    input: &mut &[u8],
    max_string_len: usize,
) -> Result<StartupSnapshotImageValue, StartupSnapshotGraphCodecError> {
    decode_startup_snapshot_value(input, max_string_len)
        .map_err(StartupSnapshotGraphCodecError::Codec)
}

fn snapshot_graph_has_only_known_references(graph: &StartupSnapshotObjectGraph) -> bool {
    let node_count = graph.objects.len() as u32;
    let known_value = |value: &StartupSnapshotImageValue| !matches!(value, StartupSnapshotImageValue::Node(node) if *node >= node_count);
    known_value(&graph.root) && graph.objects.iter().all(|object| {
        !matches!(object.prototype, StartupSnapshotImagePrototype::Node(node) if node >= node_count)
            && object.dense_elements.iter().all(&known_value)
            && object
                .map_entries
                .iter()
                .all(|entry| known_value(&entry.key) && known_value(&entry.value))
            && object
                .set_entries
                .iter()
                .all(|entry| known_value(&entry.value))
            && object
                .properties
                .iter()
                .all(|property| known_value(&property.value))
    })
}

fn validate_snapshot_graph_layout(
    graph: &StartupSnapshotObjectGraph,
) -> Result<(), StartupSnapshotGraphCodecError> {
    for object in &graph.objects {
        if (u8::from(object.is_array)
            + u8::from(object.is_map)
            + u8::from(object.is_set)
            + u8::from(object.buffer_bytes.is_some()))
            > 1
        {
            return Err(StartupSnapshotGraphCodecError::InvalidObjectLayout);
        }
        if !object.is_array && !object.dense_elements.is_empty() {
            return Err(StartupSnapshotGraphCodecError::InvalidObjectLayout);
        }
        if !object.is_map && !object.map_entries.is_empty() {
            return Err(StartupSnapshotGraphCodecError::InvalidObjectLayout);
        }
        if !object.is_set && !object.set_entries.is_empty() {
            return Err(StartupSnapshotGraphCodecError::InvalidObjectLayout);
        }
        if object.is_map
            && !matches!(
                object.prototype,
                StartupSnapshotImagePrototype::DefaultOrdinary
            )
        {
            return Err(StartupSnapshotGraphCodecError::InvalidObjectLayout);
        }
        if object.is_set
            && !matches!(
                object.prototype,
                StartupSnapshotImagePrototype::DefaultOrdinary
            )
        {
            return Err(StartupSnapshotGraphCodecError::InvalidObjectLayout);
        }
        if object.buffer_bytes.is_some()
            && !matches!(
                object.prototype,
                StartupSnapshotImagePrototype::DefaultOrdinary
            )
        {
            return Err(StartupSnapshotGraphCodecError::InvalidObjectLayout);
        }
        if matches!(object.prototype, StartupSnapshotImagePrototype::Class(_))
            && (object.is_array || object.is_map || object.is_set || object.buffer_bytes.is_some())
        {
            return Err(StartupSnapshotGraphCodecError::InvalidObjectLayout);
        }
        let mut keys = HashSet::with_capacity(object.properties.len());
        for property in &object.properties {
            if !keys.insert(property.key.as_str()) {
                return Err(StartupSnapshotGraphCodecError::DuplicateProperty);
            }

            if object.is_array && property.key == "length" {
                return Err(StartupSnapshotGraphCodecError::InvalidObjectLayout);
            }
        }
    }
    Ok(())
}

fn validate_snapshot_restore_value(
    value: &StartupSnapshotImageValue,
    node_count: usize,
) -> Result<(), StartupSnapshotImageDecodeError> {
    match value {
        StartupSnapshotImageValue::Node(node) if *node as usize >= node_count => {
            Err(StartupSnapshotImageDecodeError::UnknownNode)
        }
        StartupSnapshotImageValue::Data(StartupSnapshotDataValue::BigInt(value))
            if crate::bigint::JsBigInt::from_decimal(value).is_none() =>
        {
            Err(StartupSnapshotImageDecodeError::InvalidBigInt)
        }
        _ => Ok(()),
    }
}

fn validate_snapshot_graph_for_restore(
    graph: &StartupSnapshotObjectGraph,
) -> Result<(), StartupSnapshotImageDecodeError> {
    validate_snapshot_graph_layout(graph)
        .map_err(|_| StartupSnapshotImageDecodeError::InvalidLayout)?;
    let node_count = graph.objects.len();
    validate_snapshot_restore_value(&graph.root, node_count)?;
    for object in &graph.objects {
        if let StartupSnapshotImagePrototype::Class(class) = &object.prototype {
            validate_startup_snapshot_source_class(class)
                .map_err(|_| StartupSnapshotImageDecodeError::InvalidLayout)?;
        }
        if matches!(object.prototype, StartupSnapshotImagePrototype::Node(node) if node as usize >= node_count)
        {
            return Err(StartupSnapshotImageDecodeError::UnknownNode);
        }
        for value in &object.dense_elements {
            validate_snapshot_restore_value(value, node_count)?;
        }
        for entry in &object.map_entries {
            validate_snapshot_restore_value(&entry.key, node_count)?;
            validate_snapshot_restore_value(&entry.value, node_count)?;
        }
        for entry in &object.set_entries {
            validate_snapshot_restore_value(&entry.value, node_count)?;
        }
        for property in &object.properties {
            validate_snapshot_restore_value(&property.value, node_count)?;
        }
    }
    Ok(())
}

pub fn encode_startup_snapshot_graph(
    graph: &StartupSnapshotObjectGraph,
    out: &mut Vec<u8>,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<(), StartupSnapshotGraphCodecError> {
    let mut encoded = Vec::new();
    encode_startup_snapshot_graph_into(
        graph,
        &mut encoded,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
    )?;
    out.extend_from_slice(&encoded);
    Ok(())
}

fn encode_startup_snapshot_graph_into(
    graph: &StartupSnapshotObjectGraph,
    out: &mut Vec<u8>,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<(), StartupSnapshotGraphCodecError> {
    match validate_startup_snapshot_graph_limits(graph, max_nodes, max_properties, max_elements) {
        Ok(()) => {}
        Err(StartupSnapshotGraphLimitError::TooManyNodes) => {
            return Err(StartupSnapshotGraphCodecError::TooManyNodes)
        }
        Err(StartupSnapshotGraphLimitError::TooManyProperties) => {
            return Err(StartupSnapshotGraphCodecError::TooManyProperties)
        }
        Err(StartupSnapshotGraphLimitError::TooManyElements) => {
            return Err(StartupSnapshotGraphCodecError::TooManyElements)
        }
    }
    if graph.objects.len() > u32::MAX as usize || !snapshot_graph_has_only_known_references(graph) {
        return Err(StartupSnapshotGraphCodecError::InvalidReference);
    }
    validate_snapshot_graph_layout(graph)?;
    encode_snapshot_codec_value(&graph.root, out, max_string_len)?;
    out.extend_from_slice(&(graph.objects.len() as u32).to_le_bytes());
    for object in &graph.objects {
        out.push(
            u8::from(object.is_array)
                | (u8::from(object.is_map) << 1)
                | (u8::from(object.is_set) << 2)
                | (u8::from(object.buffer_bytes.is_some()) << 3),
        );
        match &object.prototype {
            StartupSnapshotImagePrototype::DefaultOrdinary => out.push(0),
            StartupSnapshotImagePrototype::Null => out.push(1),
            StartupSnapshotImagePrototype::Node(node) => {
                out.push(2);
                out.extend_from_slice(&node.to_le_bytes());
            }
            StartupSnapshotImagePrototype::Class(class) => {
                out.push(3);
                encode_startup_snapshot_source_class_payload(class, out, max_string_len).map_err(
                    |error| match error {
                        StartupSnapshotSourceClassCodecError::Codec(error) => error,
                        _ => StartupSnapshotGraphCodecError::InvalidObjectLayout,
                    },
                )?;
            }
        }
        out.push(u8::from(object.extensible));
        out.extend_from_slice(&(object.dense_elements.len() as u32).to_le_bytes());
        for value in &object.dense_elements {
            encode_snapshot_codec_value(value, out, max_string_len)?;
        }
        out.extend_from_slice(&(object.map_entries.len() as u32).to_le_bytes());
        for entry in &object.map_entries {
            encode_snapshot_codec_value(&entry.key, out, max_string_len)?;
            encode_snapshot_codec_value(&entry.value, out, max_string_len)?;
        }
        out.extend_from_slice(&(object.set_entries.len() as u32).to_le_bytes());
        for entry in &object.set_entries {
            encode_snapshot_codec_value(&entry.value, out, max_string_len)?;
        }
        let bytes = object.buffer_bytes.as_deref().unwrap_or_default();
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
        out.extend_from_slice(&(object.properties.len() as u32).to_le_bytes());
        for property in &object.properties {
            encode_snapshot_codec_string(&property.key, out, max_string_len)?;
            encode_snapshot_codec_value(&property.value, out, max_string_len)?;
            out.push(
                u8::from(property.writable)
                    | (u8::from(property.enumerable) << 1)
                    | (u8::from(property.configurable) << 2),
            );
        }
    }
    Ok(())
}

pub fn decode_startup_snapshot_graph(
    bytes: &[u8],
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<StartupSnapshotObjectGraph, StartupSnapshotGraphCodecError> {
    let mut input = bytes;
    let root = decode_snapshot_codec_value(&mut input, max_string_len)?;
    let node_count =
        snapshot_codec_u32(&mut input).map_err(StartupSnapshotGraphCodecError::Codec)? as usize;
    if node_count > max_nodes {
        return Err(StartupSnapshotGraphCodecError::TooManyNodes);
    }
    let mut properties = 0usize;
    let mut elements = 0usize;
    let mut objects = Vec::with_capacity(node_count);
    for _ in 0..node_count {
        let Some((&array_flag, rest)) = input.split_first() else {
            return Err(StartupSnapshotGraphCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        };
        input = rest;
        let (is_array, is_map, is_set, is_buffer) = match array_flag {
            0 => (false, false, false, false),
            1 => (true, false, false, false),
            2 => (false, true, false, false),
            4 => (false, false, true, false),
            8 => (false, false, false, true),
            _ => {
                return Err(StartupSnapshotGraphCodecError::Codec(
                    StartupSnapshotCodecError::InvalidTag,
                ))
            }
        };
        let Some((&prototype_tag, rest)) = input.split_first() else {
            return Err(StartupSnapshotGraphCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        };
        input = rest;
        let prototype = match prototype_tag {
            0 => StartupSnapshotImagePrototype::DefaultOrdinary,
            1 => StartupSnapshotImagePrototype::Null,
            2 => StartupSnapshotImagePrototype::Node(
                snapshot_codec_u32(&mut input).map_err(StartupSnapshotGraphCodecError::Codec)?,
            ),
            3 => StartupSnapshotImagePrototype::Class(
                decode_startup_snapshot_source_class_payload(&mut input, max_string_len).map_err(
                    |error| match error {
                        StartupSnapshotSourceClassCodecError::Codec(error) => error,
                        _ => StartupSnapshotGraphCodecError::InvalidObjectLayout,
                    },
                )?,
            ),
            _ => {
                return Err(StartupSnapshotGraphCodecError::Codec(
                    StartupSnapshotCodecError::InvalidTag,
                ))
            }
        };
        let Some((&extensible_flag, rest)) = input.split_first() else {
            return Err(StartupSnapshotGraphCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        };
        input = rest;
        let extensible = match extensible_flag {
            0 => false,
            1 => true,
            _ => {
                return Err(StartupSnapshotGraphCodecError::Codec(
                    StartupSnapshotCodecError::InvalidTag,
                ))
            }
        };
        let dense_count =
            snapshot_codec_u32(&mut input).map_err(StartupSnapshotGraphCodecError::Codec)? as usize;
        elements = elements
            .checked_add(dense_count)
            .ok_or(StartupSnapshotGraphCodecError::TooManyElements)?;
        if elements > max_elements {
            return Err(StartupSnapshotGraphCodecError::TooManyElements);
        }
        let mut dense_elements = Vec::with_capacity(dense_count);
        for _ in 0..dense_count {
            dense_elements.push(decode_snapshot_codec_value(&mut input, max_string_len)?);
        }
        let map_entry_count =
            snapshot_codec_u32(&mut input).map_err(StartupSnapshotGraphCodecError::Codec)? as usize;
        let map_value_count = map_entry_count
            .checked_mul(2)
            .ok_or(StartupSnapshotGraphCodecError::TooManyElements)?;
        elements = elements
            .checked_add(map_value_count)
            .ok_or(StartupSnapshotGraphCodecError::TooManyElements)?;
        if elements > max_elements {
            return Err(StartupSnapshotGraphCodecError::TooManyElements);
        }
        let mut map_entries = Vec::with_capacity(map_entry_count);
        for _ in 0..map_entry_count {
            map_entries.push(StartupSnapshotMapEntry {
                key: decode_snapshot_codec_value(&mut input, max_string_len)?,
                value: decode_snapshot_codec_value(&mut input, max_string_len)?,
            });
        }
        let set_entry_count =
            snapshot_codec_u32(&mut input).map_err(StartupSnapshotGraphCodecError::Codec)? as usize;
        elements = elements
            .checked_add(set_entry_count)
            .ok_or(StartupSnapshotGraphCodecError::TooManyElements)?;
        if elements > max_elements {
            return Err(StartupSnapshotGraphCodecError::TooManyElements);
        }
        let mut set_entries = Vec::with_capacity(set_entry_count);
        for _ in 0..set_entry_count {
            set_entries.push(StartupSnapshotSetEntry {
                value: decode_snapshot_codec_value(&mut input, max_string_len)?,
            });
        }
        let buffer_byte_count =
            snapshot_codec_u32(&mut input).map_err(StartupSnapshotGraphCodecError::Codec)? as usize;
        elements = elements
            .checked_add(buffer_byte_count)
            .ok_or(StartupSnapshotGraphCodecError::TooManyElements)?;
        if elements > max_elements || input.len() < buffer_byte_count {
            return Err(if elements > max_elements {
                StartupSnapshotGraphCodecError::TooManyElements
            } else {
                StartupSnapshotGraphCodecError::Codec(StartupSnapshotCodecError::Truncated)
            });
        }
        let buffer_bytes = if is_buffer {
            let bytes = input[..buffer_byte_count].to_vec();
            input = &input[buffer_byte_count..];
            Some(bytes)
        } else {
            if buffer_byte_count != 0 {
                return Err(StartupSnapshotGraphCodecError::InvalidObjectLayout);
            }
            None
        };
        let property_count =
            snapshot_codec_u32(&mut input).map_err(StartupSnapshotGraphCodecError::Codec)? as usize;
        properties = properties
            .checked_add(property_count)
            .ok_or(StartupSnapshotGraphCodecError::TooManyProperties)?;
        if properties > max_properties {
            return Err(StartupSnapshotGraphCodecError::TooManyProperties);
        }
        let mut object_properties = Vec::with_capacity(property_count);
        for _ in 0..property_count {
            let key = decode_snapshot_codec_string(&mut input, max_string_len)?;
            let value = decode_snapshot_codec_value(&mut input, max_string_len)?;
            let Some((&attributes, rest)) = input.split_first() else {
                return Err(StartupSnapshotGraphCodecError::Codec(
                    StartupSnapshotCodecError::Truncated,
                ));
            };
            input = rest;
            if attributes & !0b111 != 0 {
                return Err(StartupSnapshotGraphCodecError::Codec(
                    StartupSnapshotCodecError::InvalidTag,
                ));
            }
            object_properties.push(StartupSnapshotImageProperty {
                key,
                value,
                writable: attributes & 1 != 0,
                enumerable: attributes & 2 != 0,
                configurable: attributes & 4 != 0,
            });
        }
        objects.push(StartupSnapshotOrdinaryObject {
            is_array,
            is_map,
            is_set,
            prototype,
            extensible,
            dense_elements,
            map_entries,
            set_entries,
            buffer_bytes,
            properties: object_properties,
        });
    }
    if !input.is_empty() {
        return Err(StartupSnapshotGraphCodecError::TrailingBytes);
    }
    let graph = StartupSnapshotObjectGraph { root, objects };
    if !snapshot_graph_has_only_known_references(&graph) {
        return Err(StartupSnapshotGraphCodecError::InvalidReference);
    }
    validate_snapshot_graph_layout(&graph)?;
    Ok(graph)
}

pub fn build_startup_snapshot_graph_artifact(
    graph: &StartupSnapshotObjectGraph,
    runtime_fingerprint: u64,
    max_frame_len: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<Vec<u8>, StartupSnapshotArtifactError> {
    let mut payload = Vec::new();
    encode_startup_snapshot_graph(
        graph,
        &mut payload,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
    )
    .map_err(StartupSnapshotArtifactError::Graph)?;
    frame_startup_snapshot_payload(&payload, runtime_fingerprint, max_frame_len)
        .map_err(StartupSnapshotArtifactError::Frame)
}

pub fn decode_startup_snapshot_graph_artifact(
    artifact: &[u8],
    runtime_fingerprint: u64,
    max_frame_len: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<StartupSnapshotObjectGraph, StartupSnapshotArtifactError> {
    let payload = validate_startup_snapshot_frame(artifact, runtime_fingerprint, max_frame_len)
        .map_err(StartupSnapshotArtifactError::Frame)?;
    decode_startup_snapshot_graph(
        payload,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
    )
    .map_err(StartupSnapshotArtifactError::Graph)
}

const STARTUP_SNAPSHOT_SOURCE_CLOSURE_TAG: u8 = 0x53;

const STARTUP_SNAPSHOT_SOURCE_CLOSURE_SCHEMA_VERSION: u8 = 3;

fn is_snapshot_capture_binding_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some((&first, rest)) = bytes.split_first() else {
        return false;
    };
    let is_start = |byte: u8| byte.is_ascii_alphabetic() || matches!(byte, b'_' | b'$');
    let is_continue = |byte: u8| is_start(byte) || byte.is_ascii_digit();
    if !is_start(first) || !rest.iter().copied().all(is_continue) {
        return false;
    }
    !matches!(
        name,
        "await"
            | "break"
            | "case"
            | "catch"
            | "class"
            | "const"
            | "continue"
            | "debugger"
            | "default"
            | "delete"
            | "do"
            | "else"
            | "enum"
            | "export"
            | "extends"
            | "false"
            | "finally"
            | "for"
            | "function"
            | "if"
            | "import"
            | "in"
            | "instanceof"
            | "let"
            | "new"
            | "null"
            | "return"
            | "super"
            | "switch"
            | "this"
            | "throw"
            | "true"
            | "try"
            | "typeof"
            | "var"
            | "void"
            | "while"
            | "with"
            | "yield"
            | "arguments"
            | "eval"
    )
}

fn validate_snapshot_capture_binding_names(
    names: &[String],
) -> Result<(), StartupSnapshotSourceClosureCodecError> {
    let mut seen = HashSet::with_capacity(names.len());
    if names
        .iter()
        .any(|name| !is_snapshot_capture_binding_name(name) || !seen.insert(name))
    {
        return Err(StartupSnapshotSourceClosureCodecError::InvalidCaptureBindingName);
    }
    Ok(())
}

fn startup_snapshot_zero_capture_source_expression(
    source: &str,
    display_name: &str,
) -> Option<String> {
    let source = source.trim();
    if source.starts_with("function") {
        return Some(format!("({source})"));
    }
    let prefix = format!("const {display_name} = ");
    let expression = source.strip_prefix(&prefix)?.strip_suffix(';')?.trim();
    Some(expression.to_owned())
}

fn startup_snapshot_direct_source_expression(
    closure: &StartupSnapshotSourceClosure,
) -> Option<String> {
    if closure.capture_names.is_empty() {
        return startup_snapshot_zero_capture_source_expression(
            &closure.source,
            &closure.display_name,
        );
    }
    if closure.capture_names.len() != closure.scope_bindings.len()
        || closure
            .capture_names
            .iter()
            .zip(&closure.scope_bindings)
            .any(|(name, binding)| match &binding.kind {
                StartupSnapshotSourceClassScopeBindingKind::FreshProcess => {
                    name != "process" || binding.binding_name != "process"
                }
                StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule { .. } => true,
                StartupSnapshotSourceClassScopeBindingKind::FreshBootstrapGlobal { .. } => true,
            })
    {
        return None;
    }
    startup_snapshot_zero_capture_source_expression(&closure.source, &closure.display_name)
}

fn startup_snapshot_is_synthetic_anonymous_callback(
    closure: &StartupSnapshotSourceClosure,
) -> bool {
    let Some(suffix) = closure
        .display_name
        .strip_prefix("__cruft_startup_snapshot_callback_")
    else {
        return false;
    };
    let prefix = format!("const {} =", closure.display_name);
    let Some(expression) = closure
        .source
        .trim_start()
        .strip_prefix(&prefix)
        .and_then(|expression| expression.trim().strip_suffix(';'))
    else {
        return false;
    };
    let Some(after_function) = expression
        .trim_start()
        .strip_prefix('(')
        .and_then(|expression| expression.trim_start().strip_prefix("function"))
    else {
        return false;
    };
    !suffix.is_empty()
        && suffix.bytes().all(|byte| byte.is_ascii_digit())
        && after_function.trim_start().starts_with('(')
}

fn validate_startup_snapshot_source_closure(
    closure: &StartupSnapshotSourceClosure,
) -> Result<(), StartupSnapshotSourceClosureCodecError> {
    if closure.display_name.is_empty() {
        return Err(StartupSnapshotSourceClosureCodecError::MissingBindingName);
    }
    if !is_snapshot_capture_binding_name(&closure.display_name) {
        return Err(StartupSnapshotSourceClosureCodecError::InvalidBindingName);
    }
    validate_snapshot_capture_binding_names(&closure.capture_names)?;
    if closure.scope_bindings.len() > STARTUP_SNAPSHOT_SOURCE_CLASS_MAX_SCOPE_BINDINGS {
        return Err(StartupSnapshotSourceClosureCodecError::TooManyScopeBindings);
    }
    let capture_names = closure.capture_names.iter().collect::<HashSet<_>>();
    let mut scope_names = HashSet::new();
    for binding in &closure.scope_bindings {
        if !capture_names.contains(&binding.binding_name)
            || !scope_names.insert(&binding.binding_name)
            || matches!(
                &binding.kind,
                StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule { module_name }
                    if module_name.is_empty()
            )
            || matches!(
                &binding.kind,
                StartupSnapshotSourceClassScopeBindingKind::FreshBootstrapGlobal { property_name }
                    if property_name.is_empty() || !is_snapshot_capture_binding_name(property_name)
            )
        {
            return Err(StartupSnapshotSourceClosureCodecError::InvalidScopeBinding);
        }
    }
    validate_snapshot_graph_for_restore(&closure.captures)
        .map_err(|_| StartupSnapshotSourceClosureCodecError::InvalidCaptureGraph)?;
    let Some(tuple) = closure.captures.objects.first() else {
        return Err(StartupSnapshotSourceClosureCodecError::InvalidCaptureGraph);
    };
    if !matches!(closure.captures.root, StartupSnapshotImageValue::Node(0))
        || !tuple.is_array
        || tuple.dense_elements.len() != closure.capture_names.len()
        || !tuple.properties.is_empty()
        || !tuple.extensible
        || !matches!(
            tuple.prototype,
            StartupSnapshotImagePrototype::DefaultOrdinary
        )
    {
        return Err(StartupSnapshotSourceClosureCodecError::InvalidCaptureGraph);
    }
    Ok(())
}

fn startup_snapshot_owner_source_units(
    closures: &[StartupSnapshotClosureCellGroupClosure],
) -> Result<BTreeMap<(u64, u32), String>, ()> {
    let mut units: BTreeMap<(u64, u32), String> = BTreeMap::new();
    for origin in closures.iter().flat_map(|closure| {
        closure
            .declaration_origin
            .iter()
            .chain(closure.capture_origins.iter())
    }) {
        if origin.owner_source_fingerprint == 0
            || origin.owner_source_length == 0
            || origin.owner_source.len() != origin.owner_source_length as usize
            || rusty_js_bytecode::lazy_function_source_fingerprint(Some(&origin.owner_source)).0
                != origin.owner_source_fingerprint
        {
            return Err(());
        }
        let key = (origin.owner_source_fingerprint, origin.owner_source_length);
        match units.get(&key) {
            Some(source) if source.as_str() != origin.owner_source.as_str() => return Err(()),
            Some(_) => {}
            None => {
                units.insert(key, origin.owner_source.as_str().to_owned());
            }
        }
    }
    Ok(units)
}

fn validate_startup_snapshot_closure_cell_group(
    group: &StartupSnapshotClosureCellGroup,
) -> Result<(), ()> {
    validate_snapshot_graph_for_restore(&group.ordinary_graph).map_err(|_| ())?;
    if group.closures.is_empty() || group.root_closure >= group.closures.len() {
        return Err(());
    }
    startup_snapshot_owner_source_units(&group.closures)?;
    let mut display_names = HashSet::with_capacity(group.closures.len());
    let mut declaration_origins = HashMap::with_capacity(group.closures.len());
    for closure in &group.closures {
        if closure.source.is_empty()
            || !is_snapshot_capture_binding_name(&closure.display_name)
            || !display_names.insert(closure.display_name.as_str())
            || closure.capture_names.len() != closure.capture_cells.len()
            || closure.capture_names.len() != closure.capture_bindings.len()
            || closure.capture_names.len() != closure.capture_origins.len()
            || validate_snapshot_capture_binding_names(&closure.capture_names).is_err()
            || closure
                .capture_origins
                .iter()
                .zip(&closure.capture_names)
                .any(|(origin, name)| {
                    origin.name != *name
                        || origin.owner_source_fingerprint == 0
                        || origin.owner_source_length == 0
                        || origin.owner_source.len() != origin.owner_source_length as usize
                        || origin.start >= origin.end
                        || origin.end > origin.owner_source_length
                        || rusty_js_bytecode::lazy_function_source_fingerprint(Some(
                            &origin.owner_source,
                        ))
                        .0 != origin.owner_source_fingerprint
                })
            || closure
                .capture_cells
                .iter()
                .any(|cell| *cell >= group.cells.len())
        {
            return Err(());
        }
        if let Some(origin) = &closure.declaration_origin {
            if origin.kind != rusty_js_bytecode::BindingOriginKind::Function
                || origin.name.is_empty()
                || origin.start >= origin.end
                || origin.end > origin.owner_source_length
            {
                return Err(());
            }
            match declaration_origins.get(&origin.name) {
                Some(previous) if *previous != origin => return Err(()),
                Some(_) => return Err(()),
                None => {
                    declaration_origins.insert(origin.name.clone(), origin);
                }
            }
        }
    }
    let tuple_len = group
        .ordinary_graph
        .objects
        .first()
        .filter(|object| object.is_array)
        .map_or(0, |object| object.dense_elements.len());
    if group.cells.iter().any(|cell| match cell {
        StartupSnapshotClosureCellGroupCell::Ordinary(index) => *index >= tuple_len,
        StartupSnapshotClosureCellGroupCell::Closure(index) => *index >= group.closures.len(),
    }) {
        return Err(());
    }
    Ok(())
}

pub fn validate_startup_snapshot_unified_root_value_graph(
    graph: &StartupSnapshotUnifiedRootValueGraph,
) -> Result<(), StartupSnapshotUnifiedRootValueGraphError> {
    let node_count = graph.ordinary_nodes.len();
    let closure_count = graph.closures.len();
    let regexp_count = graph.regexps.len();
    let cell_count = graph.cells.len();
    startup_snapshot_owner_source_units(&graph.closures)
        .map_err(|_| StartupSnapshotUnifiedRootValueGraphError::InvalidClosure)?;
    let validate_value = |value: &StartupSnapshotRootValue| match value {
        StartupSnapshotRootValue::Data(StartupSnapshotDataValue::BigInt(value))
            if crate::bigint::JsBigInt::from_decimal(value).is_none() =>
        {
            Err(StartupSnapshotUnifiedRootValueGraphError::InvalidData)
        }
        StartupSnapshotRootValue::OrdinaryNode(index) if *index >= node_count => {
            Err(StartupSnapshotUnifiedRootValueGraphError::UnknownOrdinaryNode)
        }
        StartupSnapshotRootValue::Closure(index) if *index >= closure_count => {
            Err(StartupSnapshotUnifiedRootValueGraphError::UnknownClosure)
        }
        StartupSnapshotRootValue::RegExpNode(index) if *index >= regexp_count => {
            Err(StartupSnapshotUnifiedRootValueGraphError::UnknownRegExp)
        }
        StartupSnapshotRootValue::Scope(
            StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule { module_name },
        ) if module_name.is_empty() => Err(StartupSnapshotUnifiedRootValueGraphError::InvalidData),
        StartupSnapshotRootValue::Scope(
            StartupSnapshotSourceClassScopeBindingKind::FreshBootstrapGlobal { property_name },
        ) if property_name.is_empty() || !is_snapshot_capture_binding_name(property_name) => {
            Err(StartupSnapshotUnifiedRootValueGraphError::InvalidData)
        }
        StartupSnapshotRootValue::BootstrapExport {
            module_name,
            export_name,
        } if module_name.is_empty()
            || export_name.is_empty()
            || !is_snapshot_capture_binding_name(export_name) =>
        {
            Err(StartupSnapshotUnifiedRootValueGraphError::InvalidData)
        }
        _ => Ok(()),
    };

    let mut roots = HashSet::with_capacity(graph.roots.len());
    for root in &graph.roots {
        if root.global_name.is_empty() {
            return Err(StartupSnapshotUnifiedRootValueGraphError::EmptyRootName);
        }
        if !roots.insert(root.global_name.as_str()) {
            return Err(StartupSnapshotUnifiedRootValueGraphError::DuplicateRootName);
        }
        validate_value(&root.value)?;
    }
    for cell in &graph.cells {
        validate_value(cell)?;
    }
    let mut perf_nodes = HashSet::with_capacity(graph.perf_observers.len());
    for observer in &graph.perf_observers {
        if observer.ordinary_node >= node_count
            || observer.callback_closure >= closure_count
            || observer.entry_types.is_empty()
            || !perf_nodes.insert(observer.ordinary_node)
            || observer
                .entry_types
                .iter()
                .any(|entry_type| entry_type.is_empty())
            || observer
                .entry_types
                .windows(2)
                .any(|pair| pair[0] >= pair[1])
        {
            return Err(StartupSnapshotUnifiedRootValueGraphError::InvalidData);
        }
    }
    let mut weak_nodes = HashSet::new();
    for weak_ref in &graph.weak_refs {
        if weak_ref.ordinary_node >= node_count
            || weak_ref.target_node >= node_count
            || weak_ref.ordinary_node == weak_ref.target_node
            || !weak_nodes.insert(weak_ref.ordinary_node)
        {
            return Err(StartupSnapshotUnifiedRootValueGraphError::InvalidData);
        }
        let source = &graph.ordinary_nodes[weak_ref.ordinary_node];
        if source.is_array
            || source.is_map
            || source.is_set
            || source.buffer_bytes.is_some()
            || !matches!(
                source.prototype,
                StartupSnapshotImagePrototype::DefaultOrdinary
            )
            || !source.extensible
            || !source.dense_elements.is_empty()
            || !source.map_entries.is_empty()
            || !source.set_entries.is_empty()
            || !source.properties.is_empty()
        {
            return Err(StartupSnapshotUnifiedRootValueGraphError::InvalidObjectLayout);
        }
    }
    for closure in &graph.closures {
        if closure.source.is_empty()
            || !is_snapshot_capture_binding_name(&closure.display_name)
            || closure.capture_names.len() != closure.capture_cells.len()
            || closure.capture_names.len() != closure.capture_bindings.len()
            || closure.capture_names.len() != closure.capture_origins.len()
            || validate_snapshot_capture_binding_names(&closure.capture_names).is_err()
            || closure
                .capture_origins
                .iter()
                .zip(&closure.capture_names)
                .any(|(origin, name)| {
                    origin.name != *name
                        || origin.owner_source_fingerprint == 0
                        || origin.owner_source_length == 0
                        || origin.owner_source.len() != origin.owner_source_length as usize
                        || origin.start >= origin.end
                        || origin.end > origin.owner_source_length
                        || rusty_js_bytecode::lazy_function_source_fingerprint(Some(
                            &origin.owner_source,
                        ))
                        .0 != origin.owner_source_fingerprint
                })
            || closure.capture_cells.iter().any(|cell| *cell >= cell_count)
        {
            return Err(StartupSnapshotUnifiedRootValueGraphError::InvalidClosure);
        }
        let mut properties = HashSet::with_capacity(closure.properties.len());
        for property in &closure.properties {
            let (key, values, accessors) = match property {
                StartupSnapshotUnifiedRootClosureProperty::Data(property) => {
                    (&property.key, vec![&property.value], false)
                }
                StartupSnapshotUnifiedRootClosureProperty::Accessor {
                    key,
                    getter,
                    setter,
                    ..
                } => {
                    if getter.is_none() && setter.is_none() {
                        return Err(StartupSnapshotUnifiedRootValueGraphError::InvalidClosure);
                    }
                    let mut values = Vec::new();
                    if let Some(value) = getter {
                        values.push(value);
                    }
                    if let Some(value) = setter {
                        values.push(value);
                    }
                    (key, values, true)
                }
            };
            if key.is_empty() || !properties.insert(key.as_str()) {
                return Err(StartupSnapshotUnifiedRootValueGraphError::InvalidClosure);
            }
            if key == "prototype"
                && !matches!(
                    property,
                    StartupSnapshotUnifiedRootClosureProperty::Data(
                        StartupSnapshotUnifiedRootImageProperty {
                            value: StartupSnapshotRootValue::OrdinaryNode(_),
                            ..
                        }
                    )
                )
            {
                return Err(StartupSnapshotUnifiedRootValueGraphError::InvalidClosure);
            }
            for value in values {
                if accessors && !matches!(value, StartupSnapshotRootValue::Closure(_)) {
                    return Err(StartupSnapshotUnifiedRootValueGraphError::InvalidClosure);
                }
                validate_value(value)?;
            }
        }
    }
    for object in &graph.ordinary_nodes {
        if object.is_map && object.is_set
            || object.buffer_bytes.is_some() && (object.is_array || object.is_map || object.is_set)
        {
            return Err(StartupSnapshotUnifiedRootValueGraphError::InvalidObjectLayout);
        }
        if matches!(object.prototype, StartupSnapshotImagePrototype::Node(index) if index as usize >= node_count)
        {
            return Err(StartupSnapshotUnifiedRootValueGraphError::UnknownOrdinaryNode);
        }
        let mut properties = HashSet::with_capacity(object.properties.len());
        for property in &object.properties {
            if property.key.is_empty()
                || (object.is_array && property.key == "length")
                || !properties.insert(property.key.as_str())
            {
                return Err(StartupSnapshotUnifiedRootValueGraphError::InvalidObjectLayout);
            }
            validate_value(&property.value)?;
        }
        let is_unbound_net_server = object.properties.iter().any(|property| {
            property.key == STARTUP_SNAPSHOT_UNBOUND_NET_SERVER_MARKER
                && matches!(
                    property.value,
                    StartupSnapshotRootValue::Data(StartupSnapshotDataValue::Boolean(true))
                )
        });
        if is_unbound_net_server
            && (object.is_array
                || object.is_map
                || object.is_set
                || object.buffer_bytes.is_some()
                || !object.extensible
                || !matches!(
                    object.prototype,
                    StartupSnapshotImagePrototype::DefaultOrdinary
                )
                || !object.properties.iter().any(|property| {
                    property.key == "listening"
                        && matches!(
                            property.value,
                            StartupSnapshotRootValue::Data(StartupSnapshotDataValue::Boolean(
                                false
                            ))
                        )
                })
                || object.properties.iter().any(|property| {
                    matches!(
                        property.key.as_str(),
                        "_handle"
                            | "__net_bound_addr"
                            | "__net_close_pending"
                            | "__net_close_callback"
                    )
                }))
        {
            return Err(StartupSnapshotUnifiedRootValueGraphError::InvalidObjectLayout);
        }
        for value in &object.dense_elements {
            validate_value(value)?;
        }
        for entry in &object.map_entries {
            validate_value(&entry.key)?;
            validate_value(&entry.value)?;
        }
        for value in &object.set_entries {
            validate_value(value)?;
        }
    }
    Ok(())
}

pub fn startup_snapshot_project_unified_root_ordinary_tuple(
    graph: &StartupSnapshotUnifiedRootValueGraph,
) -> Result<StartupSnapshotObjectGraph, StartupSnapshotUnifiedRootOrdinaryProjectionError> {
    startup_snapshot_project_unified_root_ordinary_tuple_inner(graph, false)
}

fn startup_snapshot_project_unified_root_ordinary_tuple_with_closure_placeholders(
    graph: &StartupSnapshotUnifiedRootValueGraph,
) -> Result<StartupSnapshotObjectGraph, StartupSnapshotUnifiedRootOrdinaryProjectionError> {
    startup_snapshot_project_unified_root_ordinary_tuple_inner(graph, true)
}

fn startup_snapshot_project_unified_root_ordinary_tuple_inner(
    graph: &StartupSnapshotUnifiedRootValueGraph,
    closure_placeholders: bool,
) -> Result<StartupSnapshotObjectGraph, StartupSnapshotUnifiedRootOrdinaryProjectionError> {
    validate_startup_snapshot_unified_root_value_graph(graph)
        .map_err(StartupSnapshotUnifiedRootOrdinaryProjectionError::InvalidGraph)?;

    let shift_index = |index: usize| {
        index
            .checked_add(1)
            .and_then(|index| u32::try_from(index).ok())
            .ok_or(StartupSnapshotUnifiedRootOrdinaryProjectionError::IndexOverflow)
    };
    let lower_value = |value: &StartupSnapshotRootValue| match value {
        StartupSnapshotRootValue::Data(value) => Ok(StartupSnapshotImageValue::Data(value.clone())),
        StartupSnapshotRootValue::OrdinaryNode(index) => {
            shift_index(*index).map(StartupSnapshotImageValue::Node)
        }
        StartupSnapshotRootValue::Closure(_) | StartupSnapshotRootValue::RegExpNode(_)
            if closure_placeholders =>
        {
            Ok(StartupSnapshotImageValue::Data(
                StartupSnapshotDataValue::Undefined,
            ))
        }
        StartupSnapshotRootValue::Closure(_) | StartupSnapshotRootValue::RegExpNode(_) => {
            Err(StartupSnapshotUnifiedRootOrdinaryProjectionError::ClosureEdge)
        }
        StartupSnapshotRootValue::Scope(_) | StartupSnapshotRootValue::BootstrapExport { .. } => {
            Err(StartupSnapshotUnifiedRootOrdinaryProjectionError::ClosureEdge)
        }
    };
    let lower_prototype = |prototype: &StartupSnapshotImagePrototype| match prototype {
        StartupSnapshotImagePrototype::Node(index) => {
            shift_index(*index as usize).map(StartupSnapshotImagePrototype::Node)
        }
        prototype => Ok(prototype.clone()),
    };

    let mut objects = Vec::with_capacity(
        graph
            .ordinary_nodes
            .len()
            .checked_add(1)
            .ok_or(StartupSnapshotUnifiedRootOrdinaryProjectionError::IndexOverflow)?,
    );
    let tuple_elements = (0..graph.ordinary_nodes.len())
        .map(|index| shift_index(index).map(StartupSnapshotImageValue::Node))
        .collect::<Result<Vec<_>, _>>()?;
    objects.push(StartupSnapshotOrdinaryObject {
        is_array: true,
        is_map: false,
        is_set: false,
        prototype: StartupSnapshotImagePrototype::DefaultOrdinary,
        extensible: true,
        dense_elements: tuple_elements,
        map_entries: vec![],
        set_entries: vec![],
        buffer_bytes: None,
        properties: vec![],
    });
    for object in &graph.ordinary_nodes {
        objects.push(StartupSnapshotOrdinaryObject {
            is_array: object.is_array,
            is_map: object.is_map,
            is_set: object.is_set,
            prototype: lower_prototype(&object.prototype)?,
            extensible: object.extensible,
            dense_elements: object
                .dense_elements
                .iter()
                .map(lower_value)
                .collect::<Result<Vec<_>, _>>()?,
            map_entries: object
                .map_entries
                .iter()
                .map(|entry| {
                    Ok(StartupSnapshotMapEntry {
                        key: lower_value(&entry.key)?,
                        value: lower_value(&entry.value)?,
                    })
                })
                .collect::<Result<Vec<_>, StartupSnapshotUnifiedRootOrdinaryProjectionError>>()?,
            set_entries: object
                .set_entries
                .iter()
                .map(|value| lower_value(value).map(|value| StartupSnapshotSetEntry { value }))
                .collect::<Result<Vec<_>, _>>()?,
            buffer_bytes: object.buffer_bytes.clone(),
            properties: object
                .properties
                .iter()
                .map(|property| {
                    Ok(StartupSnapshotImageProperty {
                        key: property.key.clone(),
                        value: lower_value(&property.value)?,
                        writable: property.writable,
                        enumerable: property.enumerable,
                        configurable: property.configurable,
                    })
                })
                .collect::<Result<Vec<_>, StartupSnapshotUnifiedRootOrdinaryProjectionError>>()?,
        });
    }
    let graph = StartupSnapshotObjectGraph {
        root: StartupSnapshotImageValue::Node(0),
        objects,
    };
    validate_snapshot_graph_for_restore(&graph)
        .map_err(|_| StartupSnapshotUnifiedRootOrdinaryProjectionError::InvalidLayout)?;
    Ok(graph)
}

const STARTUP_SNAPSHOT_UNIFIED_ROOT_VALUE_GRAPH_TAG: u8 = 0x52;
const STARTUP_SNAPSHOT_UNIFIED_ROOT_VALUE_GRAPH_SCHEMA_VERSION: u8 = 11;

#[derive(Clone)]
struct StartupSnapshotOwnerSourceUnit {
    fingerprint: u64,
    length: u32,
    source: std::rc::Rc<String>,
}

fn startup_snapshot_unified_owner_source_units(
    closures: &[StartupSnapshotClosureCellGroupClosure],
    max_owner_source_len: usize,
) -> Result<Vec<StartupSnapshotOwnerSourceUnit>, StartupSnapshotUnifiedRootValueGraphCodecError> {
    let units = startup_snapshot_owner_source_units(closures)
        .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
    let mut total = 0usize;
    let mut result = Vec::with_capacity(units.len());
    for ((fingerprint, length), source) in units {
        if source.len() > max_owner_source_len {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                StartupSnapshotCodecError::TooLarge,
            ));
        }
        total = total.checked_add(source.len()).ok_or(
            StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                StartupSnapshotCodecError::TooLarge,
            ),
        )?;
        if total > max_owner_source_len {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                StartupSnapshotCodecError::TooLarge,
            ));
        }
        result.push(StartupSnapshotOwnerSourceUnit {
            fingerprint,
            length,
            source: std::rc::Rc::new(source),
        });
    }
    Ok(result)
}

fn encode_startup_snapshot_unified_binding_origin(
    origin: &rusty_js_bytecode::BindingOrigin,
    source_indices: &BTreeMap<(u64, u32), usize>,
    out: &mut Vec<u8>,
    max_string_len: usize,
) -> Result<(), StartupSnapshotGraphCodecError> {
    if origin.owner_source_fingerprint == 0
        || origin.owner_source_length == 0
        || origin.owner_source.len() != origin.owner_source_length as usize
        || origin.start >= origin.end
        || origin.end > origin.owner_source_length
        || origin.lexical_path.len() > u16::MAX as usize
    {
        return Err(StartupSnapshotGraphCodecError::Codec(
            StartupSnapshotCodecError::InvalidTag,
        ));
    }
    let index = source_indices
        .get(&(origin.owner_source_fingerprint, origin.owner_source_length))
        .copied()
        .ok_or(StartupSnapshotGraphCodecError::Codec(
            StartupSnapshotCodecError::InvalidTag,
        ))?;
    if index > u32::MAX as usize {
        return Err(StartupSnapshotGraphCodecError::Codec(
            StartupSnapshotCodecError::TooLarge,
        ));
    }
    out.extend_from_slice(&(index as u32).to_le_bytes());
    out.extend_from_slice(&origin.start.to_le_bytes());
    out.extend_from_slice(&origin.end.to_le_bytes());
    out.push(match origin.kind {
        rusty_js_bytecode::BindingOriginKind::Parameter => 0,
        rusty_js_bytecode::BindingOriginKind::Var => 1,
        rusty_js_bytecode::BindingOriginKind::Let => 2,
        rusty_js_bytecode::BindingOriginKind::Const => 3,
        rusty_js_bytecode::BindingOriginKind::Using => 4,
        rusty_js_bytecode::BindingOriginKind::AwaitUsing => 5,
        rusty_js_bytecode::BindingOriginKind::Function => 6,
        rusty_js_bytecode::BindingOriginKind::Class => 7,
        rusty_js_bytecode::BindingOriginKind::Import => 8,
        rusty_js_bytecode::BindingOriginKind::SelfName => 9,
    });
    out.extend_from_slice(&(origin.lexical_path.len() as u16).to_le_bytes());
    for segment in &origin.lexical_path {
        out.extend_from_slice(&segment.to_le_bytes());
    }
    encode_snapshot_codec_string(&origin.name, out, max_string_len)
}

fn decode_startup_snapshot_unified_binding_origin(
    input: &mut &[u8],
    source_units: &[StartupSnapshotOwnerSourceUnit],
    max_string_len: usize,
) -> Result<rusty_js_bytecode::BindingOrigin, StartupSnapshotGraphCodecError> {
    use rusty_js_bytecode::BindingOriginKind;
    let take = |input: &mut &[u8], len: usize| -> Result<Vec<u8>, StartupSnapshotGraphCodecError> {
        if input.len() < len {
            return Err(StartupSnapshotGraphCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        }
        let bytes = input[..len].to_vec();
        *input = &input[len..];
        Ok(bytes)
    };
    let source_index =
        u32::from_le_bytes(take(input, 4)?.try_into().expect("fixed width")) as usize;
    let unit = source_units
        .get(source_index)
        .ok_or(StartupSnapshotGraphCodecError::Codec(
            StartupSnapshotCodecError::InvalidTag,
        ))?;
    let start = u32::from_le_bytes(take(input, 4)?.try_into().expect("fixed width"));
    let end = u32::from_le_bytes(take(input, 4)?.try_into().expect("fixed width"));
    let kind = match take(input, 1)?[0] {
        0 => BindingOriginKind::Parameter,
        1 => BindingOriginKind::Var,
        2 => BindingOriginKind::Let,
        3 => BindingOriginKind::Const,
        4 => BindingOriginKind::Using,
        5 => BindingOriginKind::AwaitUsing,
        6 => BindingOriginKind::Function,
        7 => BindingOriginKind::Class,
        8 => BindingOriginKind::Import,
        9 => BindingOriginKind::SelfName,
        _ => {
            return Err(StartupSnapshotGraphCodecError::Codec(
                StartupSnapshotCodecError::InvalidTag,
            ))
        }
    };
    let lexical_len = u16::from_le_bytes(take(input, 2)?.try_into().expect("fixed width")) as usize;
    let mut lexical_path = Vec::with_capacity(lexical_len);
    for _ in 0..lexical_len {
        lexical_path.push(u16::from_le_bytes(
            take(input, 2)?.try_into().expect("fixed width"),
        ));
    }
    let name = decode_snapshot_codec_string(input, max_string_len)?;
    if start >= end || end > unit.length || name.is_empty() {
        return Err(StartupSnapshotGraphCodecError::Codec(
            StartupSnapshotCodecError::InvalidTag,
        ));
    }
    Ok(rusty_js_bytecode::BindingOrigin {
        name,
        owner_source_fingerprint: unit.fingerprint,
        owner_source_length: unit.length,
        owner_source: unit.source.clone(),
        start,
        end,
        kind,
        lexical_path,
    })
}

fn encode_startup_snapshot_root_value(
    value: &StartupSnapshotRootValue,
    out: &mut Vec<u8>,
    max_string_len: usize,
) -> Result<(), StartupSnapshotUnifiedRootValueGraphCodecError> {
    match value {
        StartupSnapshotRootValue::Data(value) => {
            if matches!(value, StartupSnapshotDataValue::String(text) | StartupSnapshotDataValue::BigInt(text) if text.len() > max_string_len)
            {
                return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                    StartupSnapshotCodecError::TooLarge,
                ));
            }
            out.push(0);
            encode_startup_snapshot_data(value, out);
        }
        StartupSnapshotRootValue::OrdinaryNode(index) => {
            if *index > u32::MAX as usize {
                return Err(
                    StartupSnapshotUnifiedRootValueGraphCodecError::InvalidGraph(
                        StartupSnapshotUnifiedRootValueGraphError::UnknownOrdinaryNode,
                    ),
                );
            }
            out.push(1);
            out.extend_from_slice(&(*index as u32).to_le_bytes());
        }
        StartupSnapshotRootValue::Closure(index) => {
            if *index > u32::MAX as usize {
                return Err(
                    StartupSnapshotUnifiedRootValueGraphCodecError::InvalidGraph(
                        StartupSnapshotUnifiedRootValueGraphError::UnknownClosure,
                    ),
                );
            }
            out.push(2);
            out.extend_from_slice(&(*index as u32).to_le_bytes());
        }
        StartupSnapshotRootValue::RegExpNode(index) => {
            if *index > u32::MAX as usize {
                return Err(
                    StartupSnapshotUnifiedRootValueGraphCodecError::InvalidGraph(
                        StartupSnapshotUnifiedRootValueGraphError::UnknownRegExp,
                    ),
                );
            }
            out.push(3);
            out.extend_from_slice(&(*index as u32).to_le_bytes());
        }
        StartupSnapshotRootValue::Scope(kind) => match kind {
            StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule { module_name } => {
                out.push(4);
                out.push(0);
                encode_snapshot_codec_string(module_name, out, max_string_len)
                    .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
            }
            StartupSnapshotSourceClassScopeBindingKind::FreshProcess => {
                out.push(4);
                out.push(1);
            }
            StartupSnapshotSourceClassScopeBindingKind::FreshBootstrapGlobal { property_name } => {
                out.push(4);
                out.push(2);
                encode_snapshot_codec_string(property_name, out, max_string_len)
                    .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
            }
        },
        StartupSnapshotRootValue::BootstrapExport {
            module_name,
            export_name,
        } => {
            out.push(5);
            encode_snapshot_codec_string(module_name, out, max_string_len)
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
            encode_snapshot_codec_string(export_name, out, max_string_len)
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
        }
    }
    Ok(())
}

fn decode_startup_snapshot_root_value(
    input: &mut &[u8],
    max_string_len: usize,
) -> Result<StartupSnapshotRootValue, StartupSnapshotUnifiedRootValueGraphCodecError> {
    let Some((&tag, rest)) = input.split_first() else {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
            StartupSnapshotCodecError::Truncated,
        ));
    };
    *input = rest;
    match tag {
        0 => decode_startup_snapshot_data(input, max_string_len)
            .map(StartupSnapshotRootValue::Data)
            .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec),
        1 => snapshot_codec_u32(input)
            .map(|index| StartupSnapshotRootValue::OrdinaryNode(index as usize))
            .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec),
        2 => snapshot_codec_u32(input)
            .map(|index| StartupSnapshotRootValue::Closure(index as usize))
            .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec),
        3 => snapshot_codec_u32(input)
            .map(|index| StartupSnapshotRootValue::RegExpNode(index as usize))
            .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec),
        4 => {
            let Some((&kind, rest)) = input.split_first() else {
                return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                    StartupSnapshotCodecError::Truncated,
                ));
            };
            *input = rest;
            match kind {
                0 => decode_snapshot_codec_string(input, max_string_len)
                    .map(|module_name| {
                        StartupSnapshotRootValue::Scope(
                            StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule {
                                module_name,
                            },
                        )
                    })
                    .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag),
                1 => Ok(StartupSnapshotRootValue::Scope(
                    StartupSnapshotSourceClassScopeBindingKind::FreshProcess,
                )),
                2 => decode_snapshot_codec_string(input, max_string_len)
                    .map(|property_name| {
                        StartupSnapshotRootValue::Scope(
                            StartupSnapshotSourceClassScopeBindingKind::FreshBootstrapGlobal {
                                property_name,
                            },
                        )
                    })
                    .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag),
                _ => Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag),
            }
        }
        5 => {
            let module_name = decode_snapshot_codec_string(input, max_string_len)
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
            let export_name = decode_snapshot_codec_string(input, max_string_len)
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
            Ok(StartupSnapshotRootValue::BootstrapExport {
                module_name,
                export_name,
            })
        }
        _ => Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag),
    }
}

pub fn encode_startup_snapshot_unified_root_value_graph(
    graph: &StartupSnapshotUnifiedRootValueGraph,
    out: &mut Vec<u8>,
    max_roots: usize,
    max_closures: usize,
    max_cells: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<(), StartupSnapshotUnifiedRootValueGraphCodecError> {
    encode_startup_snapshot_unified_root_value_graph_with_owner_source_limit(
        graph,
        out,
        max_roots,
        max_closures,
        max_cells,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
        max_string_len,
    )
}

fn encode_startup_snapshot_unified_root_value_graph_with_owner_source_limit(
    graph: &StartupSnapshotUnifiedRootValueGraph,
    out: &mut Vec<u8>,
    max_roots: usize,
    max_closures: usize,
    max_cells: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
    max_owner_source_len: usize,
) -> Result<(), StartupSnapshotUnifiedRootValueGraphCodecError> {
    validate_startup_snapshot_unified_root_value_graph(graph)
        .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidGraph)?;
    if graph.roots.len() > max_roots || graph.roots.len() > u32::MAX as usize {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyRoots);
    }
    if graph.closures.len() > max_closures || graph.closures.len() > u32::MAX as usize {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyClosures);
    }
    if graph.cells.len() > max_cells || graph.cells.len() > u32::MAX as usize {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyCells);
    }
    if graph.ordinary_nodes.len() > max_nodes || graph.ordinary_nodes.len() > u32::MAX as usize {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyNodes);
    }
    if graph.regexps.len() > max_nodes || graph.regexps.len() > u32::MAX as usize {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyNodes);
    }
    let mut properties = 0usize;
    let mut elements = 0usize;
    let mut staged = vec![
        STARTUP_SNAPSHOT_UNIFIED_ROOT_VALUE_GRAPH_TAG,
        STARTUP_SNAPSHOT_UNIFIED_ROOT_VALUE_GRAPH_SCHEMA_VERSION,
    ];
    let owner_source_units =
        startup_snapshot_unified_owner_source_units(&graph.closures, max_owner_source_len)?;
    if owner_source_units.len() > max_closures || owner_source_units.len() > u32::MAX as usize {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyClosures);
    }
    let source_indices = owner_source_units
        .iter()
        .enumerate()
        .map(|(index, unit)| ((unit.fingerprint, unit.length), index))
        .collect::<BTreeMap<_, _>>();
    staged.extend_from_slice(&(owner_source_units.len() as u32).to_le_bytes());
    for unit in &owner_source_units {
        staged.extend_from_slice(&unit.fingerprint.to_le_bytes());
        staged.extend_from_slice(&unit.length.to_le_bytes());
        encode_snapshot_codec_string(&unit.source, &mut staged, max_owner_source_len)
            .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
    }
    staged.extend_from_slice(&(graph.roots.len() as u32).to_le_bytes());
    for root in &graph.roots {
        encode_snapshot_codec_string(&root.global_name, &mut staged, max_string_len).map_err(
            |error| match error {
                StartupSnapshotGraphCodecError::Codec(error) => {
                    StartupSnapshotUnifiedRootValueGraphCodecError::Codec(error)
                }
                _ => StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag,
            },
        )?;
        encode_startup_snapshot_root_value(&root.value, &mut staged, max_string_len)?;
    }
    staged.extend_from_slice(&(graph.closures.len() as u32).to_le_bytes());
    for closure in &graph.closures {
        properties = properties
            .checked_add(closure.properties.len())
            .ok_or(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyProperties)?;
        if properties > max_properties {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyProperties);
        }
        encode_snapshot_codec_string(&closure.source, &mut staged, max_string_len)
            .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
        encode_snapshot_codec_string(&closure.display_name, &mut staged, max_string_len)
            .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
        match &closure.declaration_origin {
            Some(origin) => {
                staged.push(1);
                encode_startup_snapshot_unified_binding_origin(
                    origin,
                    &source_indices,
                    &mut staged,
                    max_string_len,
                )
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
            }
            None => staged.push(0),
        }
        staged.extend_from_slice(&(closure.capture_names.len() as u32).to_le_bytes());
        for (((name, cell), binding), origin) in closure
            .capture_names
            .iter()
            .zip(&closure.capture_cells)
            .zip(&closure.capture_bindings)
            .zip(&closure.capture_origins)
        {
            encode_snapshot_codec_string(name, &mut staged, max_string_len)
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
            staged.extend_from_slice(&(*cell as u32).to_le_bytes());
            staged.push(match binding {
                StartupSnapshotClosureCaptureBinding::Lexical => 0,
                StartupSnapshotClosureCaptureBinding::ScriptGlobal => 1,
            });
            encode_startup_snapshot_unified_binding_origin(
                origin,
                &source_indices,
                &mut staged,
                max_string_len,
            )
            .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
        }
        staged.extend_from_slice(&(closure.properties.len() as u32).to_le_bytes());
        for property in &closure.properties {
            match property {
                StartupSnapshotUnifiedRootClosureProperty::Data(property) => {
                    staged.push(0);
                    encode_snapshot_codec_string(&property.key, &mut staged, max_string_len)
                        .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
                    encode_startup_snapshot_root_value(
                        &property.value,
                        &mut staged,
                        max_string_len,
                    )?;
                    staged.push(
                        u8::from(property.writable)
                            | (u8::from(property.enumerable) << 1)
                            | (u8::from(property.configurable) << 2),
                    );
                }
                StartupSnapshotUnifiedRootClosureProperty::Accessor {
                    key,
                    getter,
                    setter,
                    enumerable,
                    configurable,
                } => {
                    staged.push(1);
                    encode_snapshot_codec_string(key, &mut staged, max_string_len)
                        .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
                    staged.push(u8::from(getter.is_some()) | (u8::from(setter.is_some()) << 1));
                    if let Some(value) = getter {
                        encode_startup_snapshot_root_value(value, &mut staged, max_string_len)?;
                    }
                    if let Some(value) = setter {
                        encode_startup_snapshot_root_value(value, &mut staged, max_string_len)?;
                    }
                    staged.push((u8::from(*enumerable) << 1) | (u8::from(*configurable) << 2));
                }
            }
        }
    }
    staged.extend_from_slice(&(graph.cells.len() as u32).to_le_bytes());
    for cell in &graph.cells {
        encode_startup_snapshot_root_value(cell, &mut staged, max_string_len)?;
    }
    staged.extend_from_slice(&(graph.regexps.len() as u32).to_le_bytes());
    for regexp in &graph.regexps {
        encode_snapshot_codec_string(&regexp.source, &mut staged, max_string_len)
            .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
        encode_snapshot_codec_string(&regexp.flags, &mut staged, max_string_len)
            .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
        staged.extend_from_slice(&regexp.last_index.to_le_bytes());
    }
    staged.extend_from_slice(&(graph.perf_observers.len() as u32).to_le_bytes());
    for observer in &graph.perf_observers {
        staged.extend_from_slice(&(observer.ordinary_node as u32).to_le_bytes());
        staged.extend_from_slice(&(observer.callback_closure as u32).to_le_bytes());
        staged.extend_from_slice(&(observer.entry_types.len() as u32).to_le_bytes());
        for entry_type in &observer.entry_types {
            encode_snapshot_codec_string(entry_type, &mut staged, max_string_len)
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
        }
    }
    if graph.weak_refs.len() > max_nodes || graph.weak_refs.len() > u32::MAX as usize {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyNodes);
    }
    staged.extend_from_slice(&(graph.weak_refs.len() as u32).to_le_bytes());
    for weak_ref in &graph.weak_refs {
        staged.extend_from_slice(&(weak_ref.ordinary_node as u32).to_le_bytes());
        staged.extend_from_slice(&(weak_ref.target_node as u32).to_le_bytes());
        staged.push(u8::from(weak_ref.internal_facade));
    }
    staged.extend_from_slice(&(graph.ordinary_nodes.len() as u32).to_le_bytes());
    for object in &graph.ordinary_nodes {
        properties = properties
            .checked_add(object.properties.len())
            .ok_or(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyProperties)?;
        elements = elements
            .checked_add(object.dense_elements.len())
            .and_then(|count| count.checked_add(object.map_entries.len().checked_mul(2)?))
            .and_then(|count| count.checked_add(object.set_entries.len()))
            .and_then(|count| count.checked_add(object.buffer_bytes.as_ref().map_or(0, Vec::len)))
            .ok_or(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyElements)?;
        if properties > max_properties {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyProperties);
        }
        if elements > max_elements {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyElements);
        }
        staged.push(
            u8::from(object.is_array)
                | (u8::from(object.is_map) << 1)
                | (u8::from(object.is_set) << 2)
                | (u8::from(object.buffer_bytes.is_some()) << 3),
        );
        match &object.prototype {
            StartupSnapshotImagePrototype::DefaultOrdinary => staged.push(0),
            StartupSnapshotImagePrototype::Null => staged.push(1),
            StartupSnapshotImagePrototype::Node(index) => {
                staged.push(2);
                staged.extend_from_slice(&index.to_le_bytes());
            }
            StartupSnapshotImagePrototype::Class(class) => {
                staged.push(3);
                encode_startup_snapshot_source_class_payload(class, &mut staged, max_string_len)
                    .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
            }
        }
        staged.push(u8::from(object.extensible));
        staged.extend_from_slice(&(object.dense_elements.len() as u32).to_le_bytes());
        for value in &object.dense_elements {
            encode_startup_snapshot_root_value(value, &mut staged, max_string_len)?;
        }
        staged.extend_from_slice(&(object.map_entries.len() as u32).to_le_bytes());
        for entry in &object.map_entries {
            encode_startup_snapshot_root_value(&entry.key, &mut staged, max_string_len)?;
            encode_startup_snapshot_root_value(&entry.value, &mut staged, max_string_len)?;
        }
        staged.extend_from_slice(&(object.set_entries.len() as u32).to_le_bytes());
        for value in &object.set_entries {
            encode_startup_snapshot_root_value(value, &mut staged, max_string_len)?;
        }
        let bytes = object.buffer_bytes.as_deref().unwrap_or_default();
        staged.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        staged.extend_from_slice(bytes);
        staged.extend_from_slice(&(object.properties.len() as u32).to_le_bytes());
        for property in &object.properties {
            encode_snapshot_codec_string(&property.key, &mut staged, max_string_len)
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
            encode_startup_snapshot_root_value(&property.value, &mut staged, max_string_len)?;
            staged.push(
                u8::from(property.writable)
                    | (u8::from(property.enumerable) << 1)
                    | (u8::from(property.configurable) << 2),
            );
        }
    }
    out.extend_from_slice(&staged);
    Ok(())
}

pub fn decode_startup_snapshot_unified_root_value_graph(
    bytes: &[u8],
    max_roots: usize,
    max_closures: usize,
    max_cells: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<StartupSnapshotUnifiedRootValueGraph, StartupSnapshotUnifiedRootValueGraphCodecError> {
    decode_startup_snapshot_unified_root_value_graph_with_owner_source_limit(
        bytes,
        max_roots,
        max_closures,
        max_cells,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
        max_string_len,
    )
}

fn decode_startup_snapshot_unified_root_value_graph_with_owner_source_limit(
    bytes: &[u8],
    max_roots: usize,
    max_closures: usize,
    max_cells: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
    max_owner_source_len: usize,
) -> Result<StartupSnapshotUnifiedRootValueGraph, StartupSnapshotUnifiedRootValueGraphCodecError> {
    let Some((&tag, mut input)) = bytes.split_first() else {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
            StartupSnapshotCodecError::Truncated,
        ));
    };
    if tag != STARTUP_SNAPSHOT_UNIFIED_ROOT_VALUE_GRAPH_TAG {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag);
    }
    let Some((&schema, rest)) = input.split_first() else {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
            StartupSnapshotCodecError::Truncated,
        ));
    };
    if schema != STARTUP_SNAPSHOT_UNIFIED_ROOT_VALUE_GRAPH_SCHEMA_VERSION {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::UnsupportedSchema);
    }
    input = rest;
    let decode_count = |input: &mut &[u8], maximum: usize, error| {
        let count = snapshot_codec_u32(input)
            .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec)?
            as usize;
        if count > maximum {
            return Err(error);
        }
        Ok(count)
    };
    let owner_source_len = decode_count(
        &mut input,
        max_closures,
        StartupSnapshotUnifiedRootValueGraphCodecError::TooManyClosures,
    )?;
    let mut owner_source_total = 0usize;
    let mut owner_source_keys = BTreeMap::new();
    let mut owner_source_units = Vec::with_capacity(owner_source_len);
    for _ in 0..owner_source_len {
        if input.len() < 12 {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        }
        let fingerprint = u64::from_le_bytes(input[..8].try_into().expect("fixed width"));
        let length = u32::from_le_bytes(input[8..12].try_into().expect("fixed width"));
        input = &input[12..];
        let source = decode_snapshot_codec_string(&mut input, max_owner_source_len)
            .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
        owner_source_total = owner_source_total.checked_add(source.len()).ok_or(
            StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                StartupSnapshotCodecError::TooLarge,
            ),
        )?;
        if fingerprint == 0
            || length == 0
            || source.len() != length as usize
            || owner_source_total > max_owner_source_len
            || rusty_js_bytecode::lazy_function_source_fingerprint(Some(&source)).0 != fingerprint
            || owner_source_keys
                .insert((fingerprint, length), ())
                .is_some()
        {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag);
        }
        owner_source_units.push(StartupSnapshotOwnerSourceUnit {
            fingerprint,
            length,
            source: std::rc::Rc::new(source),
        });
    }
    let root_len = decode_count(
        &mut input,
        max_roots,
        StartupSnapshotUnifiedRootValueGraphCodecError::TooManyRoots,
    )?;
    let mut roots = Vec::with_capacity(root_len);
    for _ in 0..root_len {
        roots.push(StartupSnapshotRootBinding {
            global_name: decode_snapshot_codec_string(&mut input, max_string_len)
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?,
            value: decode_startup_snapshot_root_value(&mut input, max_string_len)?,
        });
    }
    let closure_len = decode_count(
        &mut input,
        max_closures,
        StartupSnapshotUnifiedRootValueGraphCodecError::TooManyClosures,
    )?;
    let mut closures = Vec::with_capacity(closure_len);
    for _ in 0..closure_len {
        let source = decode_snapshot_codec_string(&mut input, max_string_len)
            .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
        let display_name = decode_snapshot_codec_string(&mut input, max_string_len)
            .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
        let Some((&origin_present, rest)) = input.split_first() else {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        };
        input = rest;
        let declaration_origin = match origin_present {
            0 => None,
            1 => Some(
                decode_startup_snapshot_unified_binding_origin(
                    &mut input,
                    &owner_source_units,
                    max_string_len,
                )
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?,
            ),
            _ => return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag),
        };
        let capture_len = decode_count(
            &mut input,
            max_cells,
            StartupSnapshotUnifiedRootValueGraphCodecError::TooManyCells,
        )?;
        let mut capture_names = Vec::with_capacity(capture_len);
        let mut capture_cells = Vec::with_capacity(capture_len);
        let mut capture_bindings = Vec::with_capacity(capture_len);
        let mut capture_origins = Vec::with_capacity(capture_len);
        for _ in 0..capture_len {
            capture_names.push(
                decode_snapshot_codec_string(&mut input, max_string_len)
                    .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?,
            );
            capture_cells.push(
                snapshot_codec_u32(&mut input)
                    .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec)?
                    as usize,
            );
            let Some((&binding, rest)) = input.split_first() else {
                return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                    StartupSnapshotCodecError::Truncated,
                ));
            };
            input = rest;
            capture_bindings.push(match binding {
                0 => StartupSnapshotClosureCaptureBinding::Lexical,
                1 => StartupSnapshotClosureCaptureBinding::ScriptGlobal,
                _ => return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag),
            });
            capture_origins.push(
                decode_startup_snapshot_unified_binding_origin(
                    &mut input,
                    &owner_source_units,
                    max_string_len,
                )
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?,
            );
        }
        let property_len = decode_count(
            &mut input,
            max_properties,
            StartupSnapshotUnifiedRootValueGraphCodecError::TooManyProperties,
        )?;
        let mut properties = Vec::with_capacity(property_len);
        for _ in 0..property_len {
            let Some((&kind, rest)) = input.split_first() else {
                return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                    StartupSnapshotCodecError::Truncated,
                ));
            };
            input = rest;
            let key = decode_snapshot_codec_string(&mut input, max_string_len)
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
            let property = match kind {
                0 => {
                    let value = decode_startup_snapshot_root_value(&mut input, max_string_len)?;
                    let Some((&attributes, rest)) = input.split_first() else {
                        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                            StartupSnapshotCodecError::Truncated,
                        ));
                    };
                    input = rest;
                    if attributes & !0b111 != 0 {
                        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag);
                    }
                    StartupSnapshotUnifiedRootClosureProperty::Data(
                        StartupSnapshotUnifiedRootImageProperty {
                            key,
                            value,
                            writable: attributes & 1 != 0,
                            enumerable: attributes & 2 != 0,
                            configurable: attributes & 4 != 0,
                        },
                    )
                }
                1 => {
                    let Some((&presence, rest)) = input.split_first() else {
                        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                            StartupSnapshotCodecError::Truncated,
                        ));
                    };
                    input = rest;
                    if presence & !0b11 != 0 || presence == 0 {
                        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag);
                    }
                    let getter = (presence & 1 != 0)
                        .then(|| decode_startup_snapshot_root_value(&mut input, max_string_len))
                        .transpose()?;
                    let setter = (presence & 2 != 0)
                        .then(|| decode_startup_snapshot_root_value(&mut input, max_string_len))
                        .transpose()?;
                    let Some((&attributes, rest)) = input.split_first() else {
                        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                            StartupSnapshotCodecError::Truncated,
                        ));
                    };
                    input = rest;
                    if attributes & !0b110 != 0 {
                        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag);
                    }
                    StartupSnapshotUnifiedRootClosureProperty::Accessor {
                        key,
                        getter,
                        setter,
                        enumerable: attributes & 2 != 0,
                        configurable: attributes & 4 != 0,
                    }
                }
                _ => return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag),
            };
            properties.push(property);
        }
        closures.push(StartupSnapshotClosureCellGroupClosure {
            source,
            display_name,
            declaration_origin,
            capture_names,
            capture_cells,
            capture_bindings,
            capture_origins,
            properties,
        });
    }
    let cell_len = decode_count(
        &mut input,
        max_cells,
        StartupSnapshotUnifiedRootValueGraphCodecError::TooManyCells,
    )?;
    let mut cells = Vec::with_capacity(cell_len);
    for _ in 0..cell_len {
        cells.push(decode_startup_snapshot_root_value(
            &mut input,
            max_string_len,
        )?);
    }
    let regexp_len = decode_count(
        &mut input,
        max_nodes,
        StartupSnapshotUnifiedRootValueGraphCodecError::TooManyNodes,
    )?;
    let mut regexps = Vec::with_capacity(regexp_len);
    for _ in 0..regexp_len {
        let source = decode_snapshot_codec_string(&mut input, max_string_len)
            .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
        let flags = decode_snapshot_codec_string(&mut input, max_string_len)
            .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
        let last_index = snapshot_codec_u32(&mut input)
            .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec)?;
        regexps.push(StartupSnapshotRegExpValue {
            source,
            flags,
            last_index,
        });
    }
    let perf_observer_len = decode_count(
        &mut input,
        max_nodes,
        StartupSnapshotUnifiedRootValueGraphCodecError::TooManyNodes,
    )?;
    let mut perf_observers = Vec::with_capacity(perf_observer_len);
    for _ in 0..perf_observer_len {
        let ordinary_node = snapshot_codec_u32(&mut input)
            .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec)?
            as usize;
        let callback_closure = snapshot_codec_u32(&mut input)
            .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec)?
            as usize;
        let type_len = decode_count(
            &mut input,
            max_elements,
            StartupSnapshotUnifiedRootValueGraphCodecError::TooManyElements,
        )?;
        let mut entry_types = Vec::with_capacity(type_len);
        for _ in 0..type_len {
            entry_types.push(
                decode_snapshot_codec_string(&mut input, max_string_len)
                    .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?,
            );
        }
        perf_observers.push(StartupSnapshotPerfObserverValue {
            ordinary_node,
            callback_closure,
            entry_types,
        });
    }
    let weak_ref_len = decode_count(
        &mut input,
        max_nodes,
        StartupSnapshotUnifiedRootValueGraphCodecError::TooManyNodes,
    )?;
    let mut weak_refs = Vec::with_capacity(weak_ref_len);
    for _ in 0..weak_ref_len {
        let ordinary_node = snapshot_codec_u32(&mut input)
            .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec)?
            as usize;
        let target_node = snapshot_codec_u32(&mut input)
            .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec)?
            as usize;
        let Some((&facade, rest)) = input.split_first() else {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        };
        input = rest;
        if facade > 1 {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag);
        }
        weak_refs.push(StartupSnapshotWeakRefValue {
            ordinary_node,
            target_node,
            internal_facade: facade != 0,
        });
    }
    let node_len = decode_count(
        &mut input,
        max_nodes,
        StartupSnapshotUnifiedRootValueGraphCodecError::TooManyNodes,
    )?;
    let mut ordinary_nodes = Vec::with_capacity(node_len);
    let mut properties = 0usize;
    let mut elements = 0usize;
    for _ in 0..node_len {
        let Some((&flags, rest)) = input.split_first() else {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        };
        input = rest;
        let (is_array, is_map, is_set, is_buffer) = match flags {
            0 => (false, false, false, false),
            1 => (true, false, false, false),
            2 => (false, true, false, false),
            4 => (false, false, true, false),
            8 => (false, false, false, true),
            _ => return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag),
        };
        let Some((&prototype_tag, rest)) = input.split_first() else {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        };
        input = rest;
        let prototype = match prototype_tag {
            0 => StartupSnapshotImagePrototype::DefaultOrdinary,
            1 => StartupSnapshotImagePrototype::Null,
            2 => StartupSnapshotImagePrototype::Node(
                snapshot_codec_u32(&mut input)
                    .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec)?,
            ),
            3 => StartupSnapshotImagePrototype::Class(
                decode_startup_snapshot_source_class_payload(&mut input, max_string_len)
                    .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?,
            ),
            _ => return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag),
        };
        let Some((&extensible, rest)) = input.split_first() else {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        };
        input = rest;
        if extensible > 1 {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag);
        }
        let dense_len = decode_count(
            &mut input,
            max_elements.saturating_sub(elements),
            StartupSnapshotUnifiedRootValueGraphCodecError::TooManyElements,
        )?;
        elements += dense_len;
        let mut dense_elements = Vec::with_capacity(dense_len);
        for _ in 0..dense_len {
            dense_elements.push(decode_startup_snapshot_root_value(
                &mut input,
                max_string_len,
            )?);
        }
        let map_len = decode_count(
            &mut input,
            max_elements.saturating_sub(elements) / 2,
            StartupSnapshotUnifiedRootValueGraphCodecError::TooManyElements,
        )?;
        elements = elements
            .checked_add(
                map_len
                    .checked_mul(2)
                    .ok_or(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyElements)?,
            )
            .ok_or(StartupSnapshotUnifiedRootValueGraphCodecError::TooManyElements)?;
        let mut map_entries = Vec::with_capacity(map_len);
        for _ in 0..map_len {
            map_entries.push(StartupSnapshotUnifiedRootMapEntry {
                key: decode_startup_snapshot_root_value(&mut input, max_string_len)?,
                value: decode_startup_snapshot_root_value(&mut input, max_string_len)?,
            });
        }
        let set_len = decode_count(
            &mut input,
            max_elements.saturating_sub(elements),
            StartupSnapshotUnifiedRootValueGraphCodecError::TooManyElements,
        )?;
        elements += set_len;
        let mut set_entries = Vec::with_capacity(set_len);
        for _ in 0..set_len {
            set_entries.push(decode_startup_snapshot_root_value(
                &mut input,
                max_string_len,
            )?);
        }
        let buffer_len = decode_count(
            &mut input,
            max_elements.saturating_sub(elements),
            StartupSnapshotUnifiedRootValueGraphCodecError::TooManyElements,
        )?;
        elements += buffer_len;
        if input.len() < buffer_len {
            return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        }
        let buffer_bytes = if is_buffer {
            let bytes = input[..buffer_len].to_vec();
            input = &input[buffer_len..];
            Some(bytes)
        } else {
            if buffer_len != 0 {
                return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag);
            }
            None
        };
        let property_len = decode_count(
            &mut input,
            max_properties.saturating_sub(properties),
            StartupSnapshotUnifiedRootValueGraphCodecError::TooManyProperties,
        )?;
        properties += property_len;
        let mut object_properties = Vec::with_capacity(property_len);
        for _ in 0..property_len {
            let key = decode_snapshot_codec_string(&mut input, max_string_len)
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag)?;
            let value = decode_startup_snapshot_root_value(&mut input, max_string_len)?;
            let Some((&attributes, rest)) = input.split_first() else {
                return Err(StartupSnapshotUnifiedRootValueGraphCodecError::Codec(
                    StartupSnapshotCodecError::Truncated,
                ));
            };
            input = rest;
            if attributes & !0b111 != 0 {
                return Err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidTag);
            }
            object_properties.push(StartupSnapshotUnifiedRootImageProperty {
                key,
                value,
                writable: attributes & 1 != 0,
                enumerable: attributes & 2 != 0,
                configurable: attributes & 4 != 0,
            });
        }
        ordinary_nodes.push(StartupSnapshotUnifiedRootOrdinaryObject {
            is_array,
            is_map,
            is_set,
            prototype,
            extensible: extensible != 0,
            dense_elements,
            map_entries,
            set_entries,
            buffer_bytes,
            properties: object_properties,
        });
    }
    if !input.is_empty() {
        return Err(StartupSnapshotUnifiedRootValueGraphCodecError::TrailingBytes);
    }
    let graph = StartupSnapshotUnifiedRootValueGraph {
        roots,
        ordinary_nodes,
        closures,
        cells,
        regexps,
        perf_observers,
        weak_refs,
    };
    validate_startup_snapshot_unified_root_value_graph(&graph)
        .map_err(StartupSnapshotUnifiedRootValueGraphCodecError::InvalidGraph)?;
    Ok(graph)
}

pub fn build_startup_snapshot_unified_root_value_graph_artifact(
    graph: &StartupSnapshotUnifiedRootValueGraph,
    runtime_fingerprint: u64,
    max_frame_len: usize,
    max_roots: usize,
    max_closures: usize,
    max_cells: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<Vec<u8>, StartupSnapshotUnifiedRootValueGraphArtifactError> {
    let mut payload = Vec::new();
    encode_startup_snapshot_unified_root_value_graph_with_owner_source_limit(
        graph,
        &mut payload,
        max_roots,
        max_closures,
        max_cells,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
        max_frame_len,
    )
    .map_err(StartupSnapshotUnifiedRootValueGraphArtifactError::Graph)?;
    frame_startup_snapshot_payload(&payload, runtime_fingerprint, max_frame_len)
        .map_err(StartupSnapshotUnifiedRootValueGraphArtifactError::Frame)
}

pub fn decode_startup_snapshot_unified_root_value_graph_artifact(
    artifact: &[u8],
    runtime_fingerprint: u64,
    max_frame_len: usize,
    max_roots: usize,
    max_closures: usize,
    max_cells: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<StartupSnapshotUnifiedRootValueGraph, StartupSnapshotUnifiedRootValueGraphArtifactError>
{
    let payload = validate_startup_snapshot_frame(artifact, runtime_fingerprint, max_frame_len)
        .map_err(StartupSnapshotUnifiedRootValueGraphArtifactError::Frame)?;
    decode_startup_snapshot_unified_root_value_graph_with_owner_source_limit(
        payload,
        max_roots,
        max_closures,
        max_cells,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
        max_frame_len,
    )
    .map_err(StartupSnapshotUnifiedRootValueGraphArtifactError::Graph)
}

pub fn encode_startup_snapshot_source_closure(
    closure: &StartupSnapshotSourceClosure,
    out: &mut Vec<u8>,
    max_captures: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<(), StartupSnapshotSourceClosureCodecError> {
    validate_startup_snapshot_source_closure(closure)?;
    if closure.capture_names.len() > max_captures || closure.capture_names.len() > u32::MAX as usize
    {
        return Err(StartupSnapshotSourceClosureCodecError::TooManyCaptures);
    }
    let mut staged = Vec::new();
    staged.push(STARTUP_SNAPSHOT_SOURCE_CLOSURE_TAG);
    staged.push(STARTUP_SNAPSHOT_SOURCE_CLOSURE_SCHEMA_VERSION);
    encode_snapshot_codec_string(&closure.source, &mut staged, max_string_len).map_err(
        |error| match error {
            StartupSnapshotGraphCodecError::Codec(error) => {
                StartupSnapshotSourceClosureCodecError::Codec(error)
            }
            _ => StartupSnapshotSourceClosureCodecError::Graph(error),
        },
    )?;
    encode_snapshot_codec_string(&closure.display_name, &mut staged, max_string_len).map_err(
        |error| match error {
            StartupSnapshotGraphCodecError::Codec(error) => {
                StartupSnapshotSourceClosureCodecError::Codec(error)
            }
            _ => StartupSnapshotSourceClosureCodecError::Graph(error),
        },
    )?;
    staged.extend_from_slice(&(closure.capture_names.len() as u32).to_le_bytes());
    for name in &closure.capture_names {
        encode_snapshot_codec_string(name, &mut staged, max_string_len).map_err(
            |error| match error {
                StartupSnapshotGraphCodecError::Codec(error) => {
                    StartupSnapshotSourceClosureCodecError::Codec(error)
                }
                _ => StartupSnapshotSourceClosureCodecError::Graph(error),
            },
        )?;
    }
    staged.extend_from_slice(&(closure.scope_bindings.len() as u32).to_le_bytes());
    for binding in &closure.scope_bindings {
        encode_snapshot_codec_string(&binding.binding_name, &mut staged, max_string_len)
            .map_err(StartupSnapshotSourceClosureCodecError::Graph)?;
        match &binding.kind {
            StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule { module_name } => {
                staged.push(0);
                encode_snapshot_codec_string(module_name, &mut staged, max_string_len)
                    .map_err(StartupSnapshotSourceClosureCodecError::Graph)?;
            }
            StartupSnapshotSourceClassScopeBindingKind::FreshProcess => staged.push(1),
            StartupSnapshotSourceClassScopeBindingKind::FreshBootstrapGlobal { property_name } => {
                staged.push(2);
                encode_snapshot_codec_string(property_name, &mut staged, max_string_len)
                    .map_err(StartupSnapshotSourceClosureCodecError::Graph)?;
            }
        }
    }
    encode_startup_snapshot_graph(
        &closure.captures,
        &mut staged,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
    )
    .map_err(StartupSnapshotSourceClosureCodecError::Graph)?;
    out.extend_from_slice(&staged);
    Ok(())
}

pub fn decode_startup_snapshot_source_closure(
    bytes: &[u8],
    max_captures: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<StartupSnapshotSourceClosure, StartupSnapshotSourceClosureCodecError> {
    let Some((&tag, mut input)) = bytes.split_first() else {
        return Err(StartupSnapshotSourceClosureCodecError::Codec(
            StartupSnapshotCodecError::Truncated,
        ));
    };
    if tag != STARTUP_SNAPSHOT_SOURCE_CLOSURE_TAG {
        return Err(StartupSnapshotSourceClosureCodecError::InvalidTag);
    }
    let Some((&schema_version, remaining)) = input.split_first() else {
        return Err(StartupSnapshotSourceClosureCodecError::Codec(
            StartupSnapshotCodecError::Truncated,
        ));
    };
    if schema_version != STARTUP_SNAPSHOT_SOURCE_CLOSURE_SCHEMA_VERSION {
        return Err(StartupSnapshotSourceClosureCodecError::UnsupportedSchema);
    }
    input = remaining;
    let source = decode_snapshot_codec_string(&mut input, max_string_len)
        .map_err(StartupSnapshotSourceClosureCodecError::Graph)?;
    let display_name = decode_snapshot_codec_string(&mut input, max_string_len)
        .map_err(StartupSnapshotSourceClosureCodecError::Graph)?;
    let captures = snapshot_codec_u32(&mut input)
        .map_err(StartupSnapshotSourceClosureCodecError::Codec)? as usize;
    if captures > max_captures {
        return Err(StartupSnapshotSourceClosureCodecError::TooManyCaptures);
    }
    let mut capture_names = Vec::with_capacity(captures);
    for _ in 0..captures {
        capture_names.push(
            decode_snapshot_codec_string(&mut input, max_string_len)
                .map_err(StartupSnapshotSourceClosureCodecError::Graph)?,
        );
    }
    let scope_len = snapshot_codec_u32(&mut input)
        .map_err(StartupSnapshotSourceClosureCodecError::Codec)? as usize;
    if scope_len > STARTUP_SNAPSHOT_SOURCE_CLASS_MAX_SCOPE_BINDINGS {
        return Err(StartupSnapshotSourceClosureCodecError::TooManyScopeBindings);
    }
    let mut scope_bindings = Vec::with_capacity(scope_len);
    for _ in 0..scope_len {
        let binding_name = decode_snapshot_codec_string(&mut input, max_string_len)
            .map_err(StartupSnapshotSourceClosureCodecError::Graph)?;
        let Some((&tag, rest)) = input.split_first() else {
            return Err(StartupSnapshotSourceClosureCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        };
        input = rest;
        let kind = match tag {
            0 => StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule {
                module_name: decode_snapshot_codec_string(&mut input, max_string_len)
                    .map_err(StartupSnapshotSourceClosureCodecError::Graph)?,
            },
            1 => StartupSnapshotSourceClassScopeBindingKind::FreshProcess,
            2 => StartupSnapshotSourceClassScopeBindingKind::FreshBootstrapGlobal {
                property_name: decode_snapshot_codec_string(&mut input, max_string_len)
                    .map_err(StartupSnapshotSourceClosureCodecError::Graph)?,
            },
            _ => return Err(StartupSnapshotSourceClosureCodecError::InvalidScopeBinding),
        };
        scope_bindings.push(StartupSnapshotSourceClassScopeBinding { binding_name, kind });
    }
    let captures = decode_startup_snapshot_graph(
        input,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
    )
    .map_err(StartupSnapshotSourceClosureCodecError::Graph)?;
    let closure = StartupSnapshotSourceClosure {
        source,
        display_name,
        capture_names,
        captures,
        scope_bindings,
    };
    validate_startup_snapshot_source_closure(&closure)?;
    Ok(closure)
}

pub fn build_startup_snapshot_source_closure_artifact(
    closure: &StartupSnapshotSourceClosure,
    runtime_fingerprint: u64,
    max_frame_len: usize,
    max_captures: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<Vec<u8>, StartupSnapshotSourceClosureArtifactError> {
    let mut payload = Vec::new();
    encode_startup_snapshot_source_closure(
        closure,
        &mut payload,
        max_captures,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
    )
    .map_err(StartupSnapshotSourceClosureArtifactError::Closure)?;
    frame_startup_snapshot_payload(&payload, runtime_fingerprint, max_frame_len)
        .map_err(StartupSnapshotSourceClosureArtifactError::Frame)
}

pub fn decode_startup_snapshot_source_closure_artifact(
    artifact: &[u8],
    runtime_fingerprint: u64,
    max_frame_len: usize,
    max_captures: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<StartupSnapshotSourceClosure, StartupSnapshotSourceClosureArtifactError> {
    let payload = validate_startup_snapshot_frame(artifact, runtime_fingerprint, max_frame_len)
        .map_err(StartupSnapshotSourceClosureArtifactError::Frame)?;
    decode_startup_snapshot_source_closure(
        payload,
        max_captures,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
    )
    .map_err(StartupSnapshotSourceClosureArtifactError::Closure)
}

const STARTUP_SNAPSHOT_CLOSURE_CELL_GROUP_TAG: u8 = 0x47;
const STARTUP_SNAPSHOT_CLOSURE_CELL_GROUP_SCHEMA_VERSION: u8 = 4;

pub fn encode_startup_snapshot_closure_cell_group(
    group: &StartupSnapshotClosureCellGroup,
    out: &mut Vec<u8>,
    max_closures: usize,
    max_cells: usize,
    max_captures: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<(), StartupSnapshotClosureCellGroupCodecError> {
    validate_startup_snapshot_closure_cell_group(group)
        .map_err(|_| StartupSnapshotClosureCellGroupCodecError::InvalidGroup)?;
    if group.closures.len() > max_closures || group.closures.len() > u32::MAX as usize {
        return Err(StartupSnapshotClosureCellGroupCodecError::TooManyClosures);
    }
    if group.cells.len() > max_cells || group.cells.len() > u32::MAX as usize {
        return Err(StartupSnapshotClosureCellGroupCodecError::TooManyCells);
    }
    let mut staged = vec![
        STARTUP_SNAPSHOT_CLOSURE_CELL_GROUP_TAG,
        STARTUP_SNAPSHOT_CLOSURE_CELL_GROUP_SCHEMA_VERSION,
    ];
    staged.extend_from_slice(&(group.root_closure as u32).to_le_bytes());
    staged.extend_from_slice(&(group.closures.len() as u32).to_le_bytes());
    for closure in &group.closures {
        if closure.capture_names.len() > max_captures
            || closure.capture_names.len() > u32::MAX as usize
        {
            return Err(StartupSnapshotClosureCellGroupCodecError::TooManyCaptures);
        }
        encode_snapshot_codec_string(&closure.source, &mut staged, max_string_len)
            .map_err(StartupSnapshotClosureCellGroupCodecError::Graph)?;
        encode_snapshot_codec_string(&closure.display_name, &mut staged, max_string_len)
            .map_err(StartupSnapshotClosureCellGroupCodecError::Graph)?;
        match &closure.declaration_origin {
            Some(origin) => {
                staged.push(1);
                encode_startup_snapshot_binding_origin(origin, &mut staged, max_string_len)
                    .map_err(StartupSnapshotClosureCellGroupCodecError::Graph)?;
            }
            None => staged.push(0),
        }
        staged.extend_from_slice(&(closure.capture_names.len() as u32).to_le_bytes());
        for (((name, cell), binding), origin) in closure
            .capture_names
            .iter()
            .zip(&closure.capture_cells)
            .zip(&closure.capture_bindings)
            .zip(&closure.capture_origins)
        {
            encode_snapshot_codec_string(name, &mut staged, max_string_len)
                .map_err(StartupSnapshotClosureCellGroupCodecError::Graph)?;
            staged.extend_from_slice(&(*cell as u32).to_le_bytes());
            staged.push(match binding {
                StartupSnapshotClosureCaptureBinding::Lexical => 0,
                StartupSnapshotClosureCaptureBinding::ScriptGlobal => 1,
            });
            encode_startup_snapshot_binding_origin(origin, &mut staged, max_string_len)
                .map_err(StartupSnapshotClosureCellGroupCodecError::Graph)?;
        }
    }
    staged.extend_from_slice(&(group.cells.len() as u32).to_le_bytes());
    for cell in &group.cells {
        match cell {
            StartupSnapshotClosureCellGroupCell::Ordinary(index) => {
                staged.push(0);
                staged.extend_from_slice(&(*index as u32).to_le_bytes());
            }
            StartupSnapshotClosureCellGroupCell::Closure(index) => {
                staged.push(1);
                staged.extend_from_slice(&(*index as u32).to_le_bytes());
            }
        }
    }
    encode_startup_snapshot_graph(
        &group.ordinary_graph,
        &mut staged,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
    )
    .map_err(StartupSnapshotClosureCellGroupCodecError::Graph)?;
    out.extend_from_slice(&staged);
    Ok(())
}

pub fn decode_startup_snapshot_closure_cell_group(
    bytes: &[u8],
    max_closures: usize,
    max_cells: usize,
    max_captures: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<StartupSnapshotClosureCellGroup, StartupSnapshotClosureCellGroupCodecError> {
    let Some((&tag, mut input)) = bytes.split_first() else {
        return Err(StartupSnapshotClosureCellGroupCodecError::Codec(
            StartupSnapshotCodecError::Truncated,
        ));
    };
    if tag != STARTUP_SNAPSHOT_CLOSURE_CELL_GROUP_TAG {
        return Err(StartupSnapshotClosureCellGroupCodecError::InvalidTag);
    }
    let Some((&schema, rest)) = input.split_first() else {
        return Err(StartupSnapshotClosureCellGroupCodecError::Codec(
            StartupSnapshotCodecError::Truncated,
        ));
    };
    if schema != STARTUP_SNAPSHOT_CLOSURE_CELL_GROUP_SCHEMA_VERSION {
        return Err(StartupSnapshotClosureCellGroupCodecError::UnsupportedSchema);
    }
    input = rest;
    let root_closure = snapshot_codec_u32(&mut input)
        .map_err(StartupSnapshotClosureCellGroupCodecError::Codec)? as usize;
    let closure_len = snapshot_codec_u32(&mut input)
        .map_err(StartupSnapshotClosureCellGroupCodecError::Codec)? as usize;
    if closure_len > max_closures {
        return Err(StartupSnapshotClosureCellGroupCodecError::TooManyClosures);
    }
    let mut closures = Vec::with_capacity(closure_len);
    for _ in 0..closure_len {
        let source = decode_snapshot_codec_string(&mut input, max_string_len)
            .map_err(StartupSnapshotClosureCellGroupCodecError::Graph)?;
        let display_name = decode_snapshot_codec_string(&mut input, max_string_len)
            .map_err(StartupSnapshotClosureCellGroupCodecError::Graph)?;
        let Some((&origin_present, rest)) = input.split_first() else {
            return Err(StartupSnapshotClosureCellGroupCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        };
        input = rest;
        let declaration_origin = match origin_present {
            0 => None,
            1 => Some(
                decode_startup_snapshot_binding_origin(&mut input, max_string_len)
                    .map_err(StartupSnapshotClosureCellGroupCodecError::Graph)?,
            ),
            _ => return Err(StartupSnapshotClosureCellGroupCodecError::InvalidTag),
        };
        let capture_len = snapshot_codec_u32(&mut input)
            .map_err(StartupSnapshotClosureCellGroupCodecError::Codec)?
            as usize;
        if capture_len > max_captures {
            return Err(StartupSnapshotClosureCellGroupCodecError::TooManyCaptures);
        }
        let mut capture_names = Vec::with_capacity(capture_len);
        let mut capture_cells = Vec::with_capacity(capture_len);
        let mut capture_bindings = Vec::with_capacity(capture_len);
        let mut capture_origins = Vec::with_capacity(capture_len);
        for _ in 0..capture_len {
            capture_names.push(
                decode_snapshot_codec_string(&mut input, max_string_len)
                    .map_err(StartupSnapshotClosureCellGroupCodecError::Graph)?,
            );
            capture_cells.push(
                snapshot_codec_u32(&mut input)
                    .map_err(StartupSnapshotClosureCellGroupCodecError::Codec)?
                    as usize,
            );
            let Some((&binding, rest)) = input.split_first() else {
                return Err(StartupSnapshotClosureCellGroupCodecError::Codec(
                    StartupSnapshotCodecError::Truncated,
                ));
            };
            input = rest;
            capture_bindings.push(match binding {
                0 => StartupSnapshotClosureCaptureBinding::Lexical,
                1 => StartupSnapshotClosureCaptureBinding::ScriptGlobal,
                _ => return Err(StartupSnapshotClosureCellGroupCodecError::InvalidTag),
            });
            capture_origins.push(
                decode_startup_snapshot_binding_origin(&mut input, max_string_len)
                    .map_err(StartupSnapshotClosureCellGroupCodecError::Graph)?,
            );
        }
        closures.push(StartupSnapshotClosureCellGroupClosure {
            source,
            display_name,
            declaration_origin,
            capture_names,
            capture_cells,
            capture_bindings,
            capture_origins,
            properties: Vec::new(),
        });
    }
    let cell_len = snapshot_codec_u32(&mut input)
        .map_err(StartupSnapshotClosureCellGroupCodecError::Codec)? as usize;
    if cell_len > max_cells {
        return Err(StartupSnapshotClosureCellGroupCodecError::TooManyCells);
    }
    let mut cells = Vec::with_capacity(cell_len);
    for _ in 0..cell_len {
        let Some((&tag, rest)) = input.split_first() else {
            return Err(StartupSnapshotClosureCellGroupCodecError::Codec(
                StartupSnapshotCodecError::Truncated,
            ));
        };
        input = rest;
        let index = snapshot_codec_u32(&mut input)
            .map_err(StartupSnapshotClosureCellGroupCodecError::Codec)?
            as usize;
        cells.push(match tag {
            0 => StartupSnapshotClosureCellGroupCell::Ordinary(index),
            1 => StartupSnapshotClosureCellGroupCell::Closure(index),
            _ => return Err(StartupSnapshotClosureCellGroupCodecError::InvalidGroup),
        });
    }
    let ordinary_graph = decode_startup_snapshot_graph(
        input,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
    )
    .map_err(StartupSnapshotClosureCellGroupCodecError::Graph)?;
    let group = StartupSnapshotClosureCellGroup {
        ordinary_graph,
        closures,
        cells,
        root_closure,
    };
    validate_startup_snapshot_closure_cell_group(&group)
        .map_err(|_| StartupSnapshotClosureCellGroupCodecError::InvalidGroup)?;
    Ok(group)
}

pub fn build_startup_snapshot_closure_cell_group_artifact(
    group: &StartupSnapshotClosureCellGroup,
    runtime_fingerprint: u64,
    max_frame_len: usize,
    max_closures: usize,
    max_cells: usize,
    max_captures: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<Vec<u8>, StartupSnapshotClosureCellGroupArtifactError> {
    let mut payload = Vec::new();
    encode_startup_snapshot_closure_cell_group(
        group,
        &mut payload,
        max_closures,
        max_cells,
        max_captures,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
    )
    .map_err(StartupSnapshotClosureCellGroupArtifactError::Group)?;
    frame_startup_snapshot_payload(&payload, runtime_fingerprint, max_frame_len)
        .map_err(StartupSnapshotClosureCellGroupArtifactError::Frame)
}

pub fn decode_startup_snapshot_closure_cell_group_artifact(
    artifact: &[u8],
    runtime_fingerprint: u64,
    max_frame_len: usize,
    max_closures: usize,
    max_cells: usize,
    max_captures: usize,
    max_nodes: usize,
    max_properties: usize,
    max_elements: usize,
    max_string_len: usize,
) -> Result<StartupSnapshotClosureCellGroup, StartupSnapshotClosureCellGroupArtifactError> {
    let payload = validate_startup_snapshot_frame(artifact, runtime_fingerprint, max_frame_len)
        .map_err(StartupSnapshotClosureCellGroupArtifactError::Frame)?;
    decode_startup_snapshot_closure_cell_group(
        payload,
        max_closures,
        max_cells,
        max_captures,
        max_nodes,
        max_properties,
        max_elements,
        max_string_len,
    )
    .map_err(StartupSnapshotClosureCellGroupArtifactError::Group)
}

const STARTUP_SNAPSHOT_SOURCE_CLASS_TAG: u8 = 0x43;
const STARTUP_SNAPSHOT_SOURCE_CLASS_SCHEMA_VERSION: u8 = 2;
const STARTUP_SNAPSHOT_SOURCE_CLASS_MAX_SCOPE_BINDINGS: usize = 1024;

fn validate_startup_snapshot_source_class(
    class: &StartupSnapshotSourceClass,
) -> Result<(), StartupSnapshotSourceClassCodecError> {
    if class.source.is_empty() {
        return Err(StartupSnapshotSourceClassCodecError::EmptySource);
    }
    if class.display_name.is_empty() {
        return Err(StartupSnapshotSourceClassCodecError::MissingBindingName);
    }
    if !is_snapshot_capture_binding_name(&class.display_name) {
        return Err(StartupSnapshotSourceClassCodecError::InvalidBindingName);
    }
    let mut names = HashSet::new();
    for binding in &class.scope_bindings {
        if !is_snapshot_capture_binding_name(&binding.binding_name)
            || !names.insert(&binding.binding_name)
            || matches!(
                &binding.kind,
                StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule { module_name }
                    if module_name.is_empty()
            )
            || matches!(
                &binding.kind,
                StartupSnapshotSourceClassScopeBindingKind::FreshBootstrapGlobal { property_name }
                    if property_name.is_empty() || !is_snapshot_capture_binding_name(property_name)
            )
        {
            return Err(StartupSnapshotSourceClassCodecError::InvalidScopeBinding);
        }
    }
    Ok(())
}

fn encode_startup_snapshot_source_class_payload(
    class: &StartupSnapshotSourceClass,
    out: &mut Vec<u8>,
    max_string_len: usize,
) -> Result<(), StartupSnapshotSourceClassCodecError> {
    validate_startup_snapshot_source_class(class)?;
    if class.scope_bindings.len() > STARTUP_SNAPSHOT_SOURCE_CLASS_MAX_SCOPE_BINDINGS {
        return Err(StartupSnapshotSourceClassCodecError::TooManyScopeBindings);
    }
    encode_snapshot_codec_string(&class.source, out, max_string_len)
        .map_err(StartupSnapshotSourceClassCodecError::Codec)?;
    encode_snapshot_codec_string(&class.display_name, out, max_string_len)
        .map_err(StartupSnapshotSourceClassCodecError::Codec)?;
    out.extend_from_slice(&(class.scope_bindings.len() as u32).to_le_bytes());
    for binding in &class.scope_bindings {
        encode_snapshot_codec_string(&binding.binding_name, out, max_string_len)
            .map_err(StartupSnapshotSourceClassCodecError::Codec)?;
        match &binding.kind {
            StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule { module_name } => {
                out.push(0);
                encode_snapshot_codec_string(module_name, out, max_string_len)
                    .map_err(StartupSnapshotSourceClassCodecError::Codec)?;
            }
            StartupSnapshotSourceClassScopeBindingKind::FreshProcess => out.push(1),
            StartupSnapshotSourceClassScopeBindingKind::FreshBootstrapGlobal { property_name } => {
                out.push(2);
                encode_snapshot_codec_string(property_name, out, max_string_len)
                    .map_err(StartupSnapshotSourceClassCodecError::Codec)?;
            }
        }
    }
    Ok(())
}

fn decode_startup_snapshot_source_class_payload(
    input: &mut &[u8],
    max_string_len: usize,
) -> Result<StartupSnapshotSourceClass, StartupSnapshotSourceClassCodecError> {
    let source = decode_snapshot_codec_string(input, max_string_len)
        .map_err(StartupSnapshotSourceClassCodecError::Codec)?;
    let display_name = decode_snapshot_codec_string(input, max_string_len)
        .map_err(StartupSnapshotSourceClassCodecError::Codec)?;
    let scope_len = snapshot_codec_u32(input).map_err(|error| {
        StartupSnapshotSourceClassCodecError::Codec(StartupSnapshotGraphCodecError::Codec(error))
    })? as usize;
    if scope_len > STARTUP_SNAPSHOT_SOURCE_CLASS_MAX_SCOPE_BINDINGS {
        return Err(StartupSnapshotSourceClassCodecError::TooManyScopeBindings);
    }
    let mut scope_bindings = Vec::with_capacity(scope_len);
    for _ in 0..scope_len {
        let binding_name = decode_snapshot_codec_string(input, max_string_len)
            .map_err(StartupSnapshotSourceClassCodecError::Codec)?;
        let Some((&tag, rest)) = input.split_first() else {
            return Err(StartupSnapshotSourceClassCodecError::Codec(
                StartupSnapshotGraphCodecError::Codec(StartupSnapshotCodecError::Truncated),
            ));
        };
        *input = rest;
        let kind = match tag {
            0 => StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule {
                module_name: decode_snapshot_codec_string(input, max_string_len)
                    .map_err(StartupSnapshotSourceClassCodecError::Codec)?,
            },
            1 => StartupSnapshotSourceClassScopeBindingKind::FreshProcess,
            2 => StartupSnapshotSourceClassScopeBindingKind::FreshBootstrapGlobal {
                property_name: decode_snapshot_codec_string(input, max_string_len)
                    .map_err(StartupSnapshotSourceClassCodecError::Codec)?,
            },
            _ => return Err(StartupSnapshotSourceClassCodecError::InvalidScopeBinding),
        };
        scope_bindings.push(StartupSnapshotSourceClassScopeBinding { binding_name, kind });
    }
    let class = StartupSnapshotSourceClass {
        source,
        display_name,
        scope_bindings,
    };
    validate_startup_snapshot_source_class(&class)?;
    Ok(class)
}

pub fn encode_startup_snapshot_source_class(
    class: &StartupSnapshotSourceClass,
    out: &mut Vec<u8>,
    max_string_len: usize,
) -> Result<(), StartupSnapshotSourceClassCodecError> {
    validate_startup_snapshot_source_class(class)?;
    let mut staged = vec![
        STARTUP_SNAPSHOT_SOURCE_CLASS_TAG,
        STARTUP_SNAPSHOT_SOURCE_CLASS_SCHEMA_VERSION,
    ];
    encode_startup_snapshot_source_class_payload(class, &mut staged, max_string_len)?;
    out.extend_from_slice(&staged);
    Ok(())
}

pub fn decode_startup_snapshot_source_class(
    bytes: &[u8],
    max_string_len: usize,
) -> Result<StartupSnapshotSourceClass, StartupSnapshotSourceClassCodecError> {
    let Some((&tag, input)) = bytes.split_first() else {
        return Err(StartupSnapshotSourceClassCodecError::Codec(
            StartupSnapshotGraphCodecError::Codec(StartupSnapshotCodecError::Truncated),
        ));
    };
    if tag != STARTUP_SNAPSHOT_SOURCE_CLASS_TAG {
        return Err(StartupSnapshotSourceClassCodecError::InvalidTag);
    }
    let Some((&schema, mut input)) = input.split_first() else {
        return Err(StartupSnapshotSourceClassCodecError::Codec(
            StartupSnapshotGraphCodecError::Codec(StartupSnapshotCodecError::Truncated),
        ));
    };
    if schema != STARTUP_SNAPSHOT_SOURCE_CLASS_SCHEMA_VERSION {
        return Err(StartupSnapshotSourceClassCodecError::UnsupportedSchema);
    }
    let class = decode_startup_snapshot_source_class_payload(&mut input, max_string_len)?;
    if !input.is_empty() {
        return Err(StartupSnapshotSourceClassCodecError::TrailingBytes);
    }
    Ok(class)
}

pub fn build_startup_snapshot_source_class_artifact(
    class: &StartupSnapshotSourceClass,
    runtime_fingerprint: u64,
    max_frame_len: usize,
    max_string_len: usize,
) -> Result<Vec<u8>, StartupSnapshotSourceClassArtifactError> {
    let mut payload = Vec::new();
    encode_startup_snapshot_source_class(class, &mut payload, max_string_len)
        .map_err(StartupSnapshotSourceClassArtifactError::Class)?;
    frame_startup_snapshot_payload(&payload, runtime_fingerprint, max_frame_len)
        .map_err(StartupSnapshotSourceClassArtifactError::Frame)
}

pub fn decode_startup_snapshot_source_class_artifact(
    artifact: &[u8],
    runtime_fingerprint: u64,
    max_frame_len: usize,
    max_string_len: usize,
) -> Result<StartupSnapshotSourceClass, StartupSnapshotSourceClassArtifactError> {
    let payload = validate_startup_snapshot_frame(artifact, runtime_fingerprint, max_frame_len)
        .map_err(StartupSnapshotSourceClassArtifactError::Frame)?;
    decode_startup_snapshot_source_class(payload, max_string_len)
        .map_err(StartupSnapshotSourceClassArtifactError::Class)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotGraphRejection {
    SymbolKey,
    Accessor,
    ClassPrototypeRequiresImageRecord,
    UnsupportedObjectKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotUnifiedRootValueGraphCaptureError {
    NotQuiescent(Vec<StartupSnapshotQuiescenceBlocker>),
    EmptyRootName,
    DuplicateRootName,
    Value(StartupSnapshotValueRejection),
}

fn startup_snapshot_root_value_from_image_value(
    value: StartupSnapshotImageValue,
) -> StartupSnapshotRootValue {
    match value {
        StartupSnapshotImageValue::Data(value) => StartupSnapshotRootValue::Data(value),
        StartupSnapshotImageValue::Node(index) => {
            StartupSnapshotRootValue::OrdinaryNode(index as usize)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotCallableRejection {
    NativeFunction,
    BoundFunction,
    LazyProtoMaterializer,
    CapturedBindings,
    LexicalRuntimeState,
    LiveJitState,
    EagerProtoRequiresRecompile,
    NonCallable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotQuiescenceBlocker {
    ActiveCall,
    QueuedJob,
    ActiveJobRoots,
    HostCompletion,
    DynamicImport,
    ModuleEvaluation,
    PendingUnhandledRejection,
    PendingAsyncHookFatal,
    IncrementalCollection,
    WeakState,
    FinalizationState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSnapshotBootstrapWeakState {
    weak_collection_objects: Vec<ObjectRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotBootstrapWeakStateError {
    WeakReferenceState,
    WeakCollectionRegistry,
    WeakCollectionSymbolKey,
    InvalidWeakCollection,
    NonEmptyWeakCollection,
    BuilderWeakCollectionDelta,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupSnapshotEagerClosureRestoreError {
    ArrowLexicalState,
    CaptureArity,
    InvalidClosure,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotPortableEagerClosureRestoreError {
    Record(rusty_js_bytecode::StartupSnapshotFunctionRecordError),
    Closure(StartupSnapshotEagerClosureRestoreError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotPortableFamilyProtoRestoreError {
    Record(rusty_js_bytecode::StartupSnapshotFunctionRecordError),
    Closure(StartupSnapshotEagerClosureRestoreError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotPortableFrameClosureRestoreError {
    Record(rusty_js_bytecode::StartupSnapshotFunctionRecordError),
    Closure(StartupSnapshotEagerClosureRestoreError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotPortableGroupClosureRestoreError {
    Record(rusty_js_bytecode::StartupSnapshotFunctionRecordError),
    Group(StartupSnapshotSourceClosureRestoreError),
    GroupMismatch,
    Closure(StartupSnapshotEagerClosureRestoreError),
}

#[derive(Debug)]
pub enum StartupSnapshotPortableScriptRestoreError {
    Record(rusty_js_bytecode::StartupSnapshotScriptRecordError),
    Execute(RuntimeError),
}

impl Runtime {

    pub fn startup_snapshot_install_bootstrap_artifact(
        &mut self,
        owner: &str,
        bytes: Vec<u8>,
    ) -> Result<(), &'static str> {
        if owner.is_empty() || bytes.is_empty() || bytes.len() > 1024 * 1024 {
            return Err("invalid bootstrap artifact");
        }
        if self
            .startup_snapshot_bootstrap_artifacts
            .contains_key(owner)
        {
            return Err("duplicate bootstrap artifact");
        }
        self.startup_snapshot_bootstrap_artifacts
            .insert(owner.to_owned(), bytes);
        Ok(())
    }

    pub fn startup_snapshot_take_bootstrap_artifact(&mut self, owner: &str) -> Option<Vec<u8>> {
        self.startup_snapshot_bootstrap_artifacts.remove(owner)
    }

    pub fn startup_snapshot_install_bootstrap_factory_artifact(
        &mut self,
        owner: &str,
        record: rusty_js_bytecode::StartupSnapshotScriptFactoryRecord,
    ) -> Result<(), &'static str> {
        if owner.is_empty()
            || self
                .startup_snapshot_bootstrap_artifacts
                .contains_key(owner)
            || self
                .startup_snapshot_bootstrap_factory_artifacts
                .contains_key(owner)
        {
            return Err("duplicate or invalid bootstrap artifact");
        }
        self.startup_snapshot_bootstrap_factory_artifacts
            .insert(owner.to_owned(), record);
        Ok(())
    }

    pub fn startup_snapshot_take_bootstrap_factory_artifact(
        &mut self,
        owner: &str,
    ) -> Option<rusty_js_bytecode::StartupSnapshotScriptFactoryRecord> {
        self.startup_snapshot_bootstrap_factory_artifacts
            .remove(owner)
    }

    pub fn startup_snapshot_run_portable_script_record(
        &mut self,
        record_bytes: &[u8],
        url: &str,
    ) -> Result<Value, StartupSnapshotPortableScriptRestoreError> {
        let module = rusty_js_bytecode::StartupSnapshotScriptRecord::decode(record_bytes)
            .map_err(StartupSnapshotPortableScriptRestoreError::Record)?
            .materialize()
            .map_err(StartupSnapshotPortableScriptRestoreError::Record)?;
        self.run_compiled_script(&module, url)
            .map_err(StartupSnapshotPortableScriptRestoreError::Execute)
    }

    pub fn startup_snapshot_materialize_portable_eager_closure(
        &mut self,
        record_bytes: &[u8],
        capture_cells: Vec<crate::value::UpvalueCell>,
        is_arrow: bool,
    ) -> Result<Value, StartupSnapshotPortableEagerClosureRestoreError> {
        let proto = rusty_js_bytecode::StartupSnapshotFunctionRecord::decode(record_bytes)
            .map_err(StartupSnapshotPortableEagerClosureRestoreError::Record)?
            .materialize()
            .map_err(StartupSnapshotPortableEagerClosureRestoreError::Record)?;
        self.startup_snapshot_materialize_eager_closure(proto, capture_cells, is_arrow)
            .map_err(StartupSnapshotPortableEagerClosureRestoreError::Closure)
    }

    pub fn startup_snapshot_materialize_portable_family_proto_closure(
        &mut self,
        record_bytes: &[u8],
        capture_cells: Vec<crate::value::UpvalueCell>,
        is_arrow: bool,
    ) -> Result<Value, StartupSnapshotPortableFamilyProtoRestoreError> {
        let proto =
            rusty_js_bytecode::StartupSnapshotClosureFamilyProtoRecord::decode(record_bytes)
                .map_err(StartupSnapshotPortableFamilyProtoRestoreError::Record)?
                .materialize()
                .map_err(StartupSnapshotPortableFamilyProtoRestoreError::Record)?;
        self.startup_snapshot_materialize_eager_closure(proto, capture_cells, is_arrow)
            .map_err(StartupSnapshotPortableFamilyProtoRestoreError::Closure)
    }

    pub fn startup_snapshot_materialize_portable_frame_closure(
        &mut self,
        record: rusty_js_bytecode::StartupSnapshotFunctionFrameRecord,
    ) -> Result<Value, StartupSnapshotPortableFrameClosureRestoreError> {
        let proto = record
            .materialize()
            .map_err(StartupSnapshotPortableFrameClosureRestoreError::Record)?;
        self.startup_snapshot_materialize_eager_closure(proto, Vec::new(), false)
            .map_err(StartupSnapshotPortableFrameClosureRestoreError::Closure)
    }

    pub fn startup_snapshot_materialize_portable_frame_closure_record(
        &mut self,
        record_bytes: &[u8],
    ) -> Result<Value, StartupSnapshotPortableFrameClosureRestoreError> {
        let record = rusty_js_bytecode::StartupSnapshotFunctionFrameRecord::decode(record_bytes)
            .map_err(StartupSnapshotPortableFrameClosureRestoreError::Record)?;
        self.startup_snapshot_materialize_portable_frame_closure(record)
    }

    pub fn startup_snapshot_materialize_portable_group_closure(
        &mut self,
        record_bytes: &[u8],
        group: &StartupSnapshotClosureCellGroup,
        closure_index: usize,
        is_arrow: bool,
    ) -> Result<Value, StartupSnapshotPortableGroupClosureRestoreError> {
        let record = rusty_js_bytecode::StartupSnapshotFunctionRecord::decode(record_bytes)
            .map_err(StartupSnapshotPortableGroupClosureRestoreError::Record)?;
        let group_closure = group
            .closures
            .get(closure_index)
            .ok_or(StartupSnapshotPortableGroupClosureRestoreError::GroupMismatch)?;
        if group_closure.capture_cells.len() != record.upvalues.len()
            || group_closure
                .capture_cells
                .iter()
                .any(|index| *index >= group.cells.len())
        {
            return Err(StartupSnapshotPortableGroupClosureRestoreError::GroupMismatch);
        }
        let cells = self
            .startup_snapshot_materialize_ordinary_capture_cells(group)
            .map_err(StartupSnapshotPortableGroupClosureRestoreError::Group)?;
        let proto = record
            .materialize()
            .map_err(StartupSnapshotPortableGroupClosureRestoreError::Record)?;
        let captures = group_closure
            .capture_cells
            .iter()
            .map(|index| cells.get(*index).cloned())
            .collect::<Option<Vec<_>>>()
            .ok_or(StartupSnapshotPortableGroupClosureRestoreError::GroupMismatch)?;
        self.startup_snapshot_materialize_eager_closure(proto, captures, is_arrow)
            .map_err(StartupSnapshotPortableGroupClosureRestoreError::Closure)
    }

    pub fn startup_snapshot_materialize_eager_closure(
        &mut self,
        proto: Rc<rusty_js_bytecode::FunctionProto>,
        capture_cells: Vec<crate::value::UpvalueCell>,
        is_arrow: bool,
    ) -> Result<Value, StartupSnapshotEagerClosureRestoreError> {
        if is_arrow {
            return Err(StartupSnapshotEagerClosureRestoreError::ArrowLexicalState);
        }
        if proto.upvalues.len() != capture_cells.len() {
            return Err(StartupSnapshotEagerClosureRestoreError::CaptureArity);
        }

        let empty = rusty_js_bytecode::CompiledModule {
            bytecode: Vec::new(),
            constants: Default::default(),
            locals: Vec::new(),
            binding_origins: Vec::new(),
            catch_param_names: Vec::new(),
            source_map: Vec::new(),
            call_method_sites: Vec::new(),
            source_text: None,
            strict: false,
            eval_outer_locals: Vec::new(),
            module_hoisted_functions: Vec::new(),
            imports: Vec::new(),
            module_requests: Vec::new(),
            exports: Vec::new(),
            reexport_sources: Vec::new(),
            side_effect_imports: Vec::new(),
            construct_tags: Vec::new(),
            line_starts: Vec::new(),
            eval_var_env_is_global: false,
            global_env_alias: false,
            script_var_deletable: false,
            eval_expression_completion_return: false,
        };
        let mut frame = crate::interp::Frame::new_module(&empty);
        let id = self.make_closure_object_from_proto(&mut frame, proto, false);
        let InternalKind::Closure(closure) = &mut self.obj_mut(id).internal_kind else {
            return Err(StartupSnapshotEagerClosureRestoreError::InvalidClosure);
        };
        closure.upvalues = capture_cells.clone();
        closure.captured_bindings = capture_cells
            .into_iter()
            .map(CapturedBinding::cell)
            .collect();
        Ok(Value::Object(id))
    }

    pub fn startup_snapshot_callable_admission(
        &self,
        value: &Value,
    ) -> Result<(), StartupSnapshotCallableRejection> {
        let Value::Object(id) = value else {
            return Err(StartupSnapshotCallableRejection::NonCallable);
        };
        match &self.obj(*id).internal_kind {
            InternalKind::Function(_) => Err(StartupSnapshotCallableRejection::NativeFunction),
            InternalKind::BoundFunction(_) => Err(StartupSnapshotCallableRejection::BoundFunction),
            InternalKind::Closure(closure) => {
                if matches!(closure.proto, FunctionProtoCarrier::Lazy { .. }) {
                    return Err(StartupSnapshotCallableRejection::LazyProtoMaterializer);
                }
                if !closure.upvalues.is_empty() || !closure.captured_bindings.is_empty() {
                    return Err(StartupSnapshotCallableRejection::CapturedBindings);
                }
                if closure.creation_global.is_some()
                    || closure.import_meta.is_some()
                    || closure.bound_this.is_some()
                    || closure.bound_this_cell.is_some()
                    || closure.bound_derived_initial_this.is_some()
                    || closure.bound_executing_function.is_some()
                    || closure.bound_new_target.is_some()
                    || !closure.captured_with_env_stack.is_empty()
                {
                    return Err(StartupSnapshotCallableRejection::LexicalRuntimeState);
                }
                if closure.call_count.get() != 0
                    || closure.jit_disabled.get()
                    || closure.tb_metadata_ptr.get().is_some()
                {
                    return Err(StartupSnapshotCallableRejection::LiveJitState);
                }
                Err(StartupSnapshotCallableRejection::EagerProtoRequiresRecompile)
            }
            _ => Err(StartupSnapshotCallableRejection::NonCallable),
        }
    }

    pub fn startup_snapshot_capture_source_closure(
        &self,
        value: &Value,
    ) -> Result<StartupSnapshotSourceClosure, StartupSnapshotSourceClosureRejection> {
        self.startup_snapshot_capture_source_closure_with_scope(
            value,
            deny_startup_snapshot_source_class_scope,
        )
    }

    pub fn startup_snapshot_source_closure_capture_cell_identities(
        &self,
        value: &Value,
    ) -> Result<Vec<usize>, StartupSnapshotSourceClosureRejection> {
        self.startup_snapshot_source_closure_capture_cell_identities_with_scope(value, |_, _| None)
    }

    pub fn startup_snapshot_source_closure_capture_cell_identities_with_scope<F>(
        &self,
        value: &Value,
        mut resolve_scope: F,
    ) -> Result<Vec<usize>, StartupSnapshotSourceClosureRejection>
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
    {

        self.startup_snapshot_capture_source_closure_with_scope(value, |name, captured| {
            resolve_scope(name, captured)
        })?;
        let Value::Object(id) = value else {
            return Err(StartupSnapshotSourceClosureRejection::NotClosure);
        };
        let InternalKind::Closure(closure) = &self.obj(*id).internal_kind else {
            return Err(StartupSnapshotSourceClosureRejection::NotClosure);
        };
        Ok(closure
            .logical_capture_cells()
            .iter()
            .map(|cell| Rc::as_ptr(cell) as usize)
            .collect())
    }

    pub fn startup_snapshot_capture_closure_cell_group(
        &self,
        value: &Value,
    ) -> Result<StartupSnapshotClosureCellGroup, StartupSnapshotSourceClosureRejection> {
        let mut object_ids = HashMap::new();

        let mut objects = vec![StartupSnapshotOrdinaryObject {
            is_array: true,
            is_map: false,
            is_set: false,
            prototype: StartupSnapshotImagePrototype::DefaultOrdinary,
            extensible: true,
            dense_elements: Vec::new(),
            map_entries: Vec::new(),
            set_entries: Vec::new(),
            buffer_bytes: None,
            properties: Vec::new(),
        }];
        let mut closure_ids = HashMap::new();
        let mut cell_ids = HashMap::new();
        let mut closures = Vec::new();
        let mut cells = Vec::new();
        let root_closure = self.capture_closure_cell_group_member(
            value,
            &mut object_ids,
            &mut objects,
            &mut closure_ids,
            &mut cell_ids,
            &mut closures,
            &mut cells,
        )?;
        Ok(StartupSnapshotClosureCellGroup {
            ordinary_graph: StartupSnapshotObjectGraph {
                root: StartupSnapshotImageValue::Node(0),
                objects,
            },
            closures,
            cells,
            root_closure,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn capture_closure_cell_group_member(
        &self,
        value: &Value,
        object_ids: &mut HashMap<crate::value::ObjectRef, u32>,
        objects: &mut Vec<StartupSnapshotOrdinaryObject>,
        closure_ids: &mut HashMap<crate::value::ObjectRef, usize>,
        cell_ids: &mut HashMap<usize, usize>,
        closures: &mut Vec<StartupSnapshotClosureCellGroupClosure>,
        cells: &mut Vec<StartupSnapshotClosureCellGroupCell>,
    ) -> Result<usize, StartupSnapshotSourceClosureRejection> {
        let Value::Object(id) = value else {
            return Err(StartupSnapshotSourceClosureRejection::NotClosure);
        };
        if let Some(index) = closure_ids.get(id) {
            return Ok(*index);
        }
        let InternalKind::Closure(closure) = &self.obj(*id).internal_kind else {
            return Err(StartupSnapshotSourceClosureRejection::NotClosure);
        };
        let proto = closure
            .proto
            .proto_result()
            .map_err(|_| StartupSnapshotSourceClosureRejection::LazyProtoMaterializer)?;
        let Some(source) = proto.source_text.as_ref() else {
            return Err(StartupSnapshotSourceClosureRejection::MissingSource);
        };
        if proto.is_generator
            || proto.is_method
            || proto.arguments_forbidden
            || proto.is_class_constructor
        {
            return Err(StartupSnapshotSourceClosureRejection::UnsupportedFunctionForm);
        }
        let (source, display_name) = if proto.display_name.is_empty() {
            let display_name = format!("__cruft_startup_snapshot_callback_{}", id.0);
            (
                format!("const {display_name} = ({});", source.as_str()),
                display_name,
            )
        } else {
            (source.as_str().to_owned(), proto.display_name.clone())
        };
        if !is_snapshot_capture_binding_name(&display_name) {
            return Err(StartupSnapshotSourceClosureRejection::InvalidBindingName);
        }
        let fresh_global_arrow_this = closure.is_arrow
            && matches!(
                closure.bound_this.as_ref(),
                Some(Value::Object(value)) if Some(*value) == self.global_object
            )
            && matches!(
                closure.bound_this_cell.as_ref(),
                Some(cell)
                    if cell.revision() == 0
                        && matches!(
                            &*cell.borrow(),
                            Value::Object(value) if Some(*value) == self.global_object
                        )
            );
        if closure.creation_realm != self.current_realm
            || closure.creation_global != self.global_object
            || closure.import_meta.is_some()
            || (closure.bound_this.is_some() && !fresh_global_arrow_this)
            || (closure.bound_this_cell.is_some() && !fresh_global_arrow_this)
            || closure.bound_derived_initial_this.is_some()
            || closure.bound_executing_function.is_some()
            || closure.bound_new_target.is_some()
            || closure.bound_new_target_allowed
            || closure.bound_arguments_forbidden
            || !closure.captured_with_env_stack.is_empty()
        {
            return Err(StartupSnapshotSourceClosureRejection::LexicalRuntimeState);
        }

        let logical_cells = closure.logical_capture_cells();
        let bindings = closure.logical_capture_bindings();
        let origins = closure
            .logical_capture_binding_origins()
            .ok_or(StartupSnapshotSourceClosureRejection::CaptureArity)?;
        if logical_cells.len() != proto.upvalues.len()
            || bindings.len() != proto.upvalues.len()
            || origins.len() != proto.upvalues.len()
        {
            return Err(StartupSnapshotSourceClosureRejection::CaptureArity);
        }

        let closure_index = closures.len();
        closure_ids.insert(*id, closure_index);
        closures.push(StartupSnapshotClosureCellGroupClosure {
            source,
            display_name,
            declaration_origin: proto.declaration_binding_origin.clone(),
            capture_names: Vec::with_capacity(proto.upvalues.len()),
            capture_cells: Vec::with_capacity(proto.upvalues.len()),
            capture_bindings: Vec::with_capacity(proto.upvalues.len()),
            capture_origins: Vec::with_capacity(proto.upvalues.len()),
            properties: Vec::new(),
        });

        for (((descriptor, cell), binding), origin) in proto
            .upvalues
            .iter()
            .zip(logical_cells.iter())
            .zip(bindings.iter())
            .zip(origins.iter())
        {
            if !is_snapshot_capture_binding_name(&descriptor.name) {
                return Err(StartupSnapshotSourceClosureRejection::InvalidCaptureBindingName);
            }
            let origin = match origin
                .clone()
                .filter(|origin| origin.name == descriptor.name)
            {
                Some(origin) => origin,
                None => {
                    if matches!(
                        std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                        Ok("1")
                    ) {
                        eprintln!(
                            "CRUFT_STARTUP_SNAPSHOT_TRACE rejection=closure_cell_group.capture_origin closure={} capture={} origin={origin:?}",
                            proto.display_name,
                            descriptor.name,
                        );
                    }
                    return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
                }
            };
            if matches!(
                std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                Ok("1")
            ) {
                eprintln!(
                    "CRUFT_STARTUP_SNAPSHOT_TRACE unified_root.capture_binding name={} binding={binding:?}",
                    descriptor.name
                );
            }
            let capture_binding = if matches!(binding, CapturedBinding::ScriptGlobalVar { name } if name == &descriptor.name)
            {
                StartupSnapshotClosureCaptureBinding::ScriptGlobal
            } else {
                StartupSnapshotClosureCaptureBinding::Lexical
            };
            let capture_binding = if matches!(binding, CapturedBinding::ScriptGlobalVar { name } if name == &descriptor.name)
            {
                StartupSnapshotClosureCaptureBinding::ScriptGlobal
            } else {
                StartupSnapshotClosureCaptureBinding::Lexical
            };
            let (captured, source_cell_id) = match binding {
                CapturedBinding::Cell(binding_cell) if Rc::ptr_eq(binding_cell, cell) => {
                    (cell.borrow().clone(), Some(Rc::as_ptr(cell) as usize))
                }
                CapturedBinding::GlobalObject { name }
                | CapturedBinding::ScriptGlobalVar { name }
                    if name == &descriptor.name =>
                {
                    let global = self
                        .active_global_binding_object()
                        .or(self.global_object)
                        .ok_or(StartupSnapshotSourceClosureRejection::CaptureBinding)?;
                    (self.object_get(global, name), None)
                }
                _ => {
                    if matches!(
                        std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                        Ok("1")
                    ) {
                        eprintln!(
                            "CRUFT_STARTUP_SNAPSHOT_TRACE rejection=closure_cell_group.capture_binding name={} binding={binding:?}",
                            descriptor.name
                        );
                    }
                    return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
                }
            };
            let cell_index = if let Some(source_cell_id) = source_cell_id {
                if let Some(index) = cell_ids.get(&source_cell_id) {
                    *index
                } else {
                    let index = cells.len();
                    cell_ids.insert(source_cell_id, index);

                    cells.push(StartupSnapshotClosureCellGroupCell::Ordinary(usize::MAX));
                    let image_value = if matches!(&captured, Value::Object(member)
                        if matches!(self.obj(*member).internal_kind, InternalKind::Closure(_)))
                    {
                        StartupSnapshotClosureCellGroupCell::Closure(
                            self.capture_closure_cell_group_member(
                                &captured,
                                object_ids,
                                objects,
                                closure_ids,
                                cell_ids,
                                closures,
                                cells,
                            )?,
                        )
                    } else {
                        let value = self
                            .capture_snapshot_graph_value(&captured, object_ids, objects)
                            .map_err(|_| StartupSnapshotSourceClosureRejection::CaptureBinding)?;
                        let tuple_index = objects[0].dense_elements.len();
                        objects[0].dense_elements.push(value);
                        StartupSnapshotClosureCellGroupCell::Ordinary(tuple_index)
                    };
                    cells[index] = image_value;
                    index
                }
            } else {
                let index = cells.len();
                let image_value = self
                    .capture_snapshot_graph_value(&captured, object_ids, objects)
                    .map_err(|_| StartupSnapshotSourceClosureRejection::CaptureBinding)?;
                let tuple_index = objects[0].dense_elements.len();
                objects[0].dense_elements.push(image_value);
                cells.push(StartupSnapshotClosureCellGroupCell::Ordinary(tuple_index));
                index
            };
            let member = &mut closures[closure_index];
            member.capture_names.push(descriptor.name.clone());
            member.capture_cells.push(cell_index);
            member.capture_bindings.push(capture_binding);
            member.capture_origins.push(origin);
        }
        if validate_snapshot_capture_binding_names(&closures[closure_index].capture_names).is_err()
        {
            return Err(StartupSnapshotSourceClosureRejection::InvalidCaptureBindingName);
        }
        Ok(closure_index)
    }

    #[allow(clippy::too_many_arguments)]
    fn capture_unified_root_closure_member(
        &self,
        value: &Value,
        object_ids: &mut HashMap<crate::value::ObjectRef, usize>,
        objects: &mut Vec<StartupSnapshotUnifiedRootOrdinaryObject>,
        closure_ids: &mut HashMap<crate::value::ObjectRef, usize>,
        cell_ids: &mut HashMap<usize, usize>,
        closures: &mut Vec<StartupSnapshotClosureCellGroupClosure>,
        cells: &mut Vec<StartupSnapshotRootValue>,
        regexp_ids: &mut HashMap<crate::value::ObjectRef, usize>,
        regexps: &mut Vec<StartupSnapshotRegExpValue>,
        resolve_scope: &mut dyn FnMut(
            &str,
            &Value,
        )
            -> Option<StartupSnapshotSourceClassScopeBindingKind>,
        resolve_bootstrap_export: &mut dyn FnMut(&Value) -> Option<(String, String)>,
    ) -> Result<usize, StartupSnapshotSourceClosureRejection> {
        let Value::Object(id) = value else {
            return Err(StartupSnapshotSourceClosureRejection::NotClosure);
        };
        if let Some(index) = closure_ids.get(id) {
            return Ok(*index);
        }
        let InternalKind::Closure(closure) = &self.obj(*id).internal_kind else {
            return Err(StartupSnapshotSourceClosureRejection::NotClosure);
        };
        let proto = closure
            .proto
            .proto_result()
            .map_err(|_| StartupSnapshotSourceClosureRejection::LazyProtoMaterializer)?;
        let Some(source) = proto.source_text.as_ref() else {
            return Err(StartupSnapshotSourceClosureRejection::MissingSource);
        };
        if proto.is_generator
            || proto.is_method
            || proto.arguments_forbidden
            || proto.is_class_constructor
        {
            return Err(StartupSnapshotSourceClosureRejection::UnsupportedFunctionForm);
        }
        let (source, display_name) = if proto.display_name.is_empty() {
            let display_name = format!("__cruft_startup_snapshot_callback_{}", id.0);
            (
                format!("const {display_name} = ({});", source.as_str()),
                display_name,
            )
        } else {
            (source.as_str().to_owned(), proto.display_name.clone())
        };
        if !is_snapshot_capture_binding_name(&display_name) {
            return Err(StartupSnapshotSourceClosureRejection::InvalidBindingName);
        }
        let fresh_global_arrow_this = closure.is_arrow
            && matches!(
                closure.bound_this.as_ref(),
                Some(Value::Object(value)) if Some(*value) == self.global_object
            )
            && matches!(
                closure.bound_this_cell.as_ref(),
                Some(cell)
                    if cell.revision() == 0
                        && matches!(
                            &*cell.borrow(),
                            Value::Object(value) if Some(*value) == self.global_object
                        )
            );
        if closure.creation_realm != self.current_realm
            || closure.creation_global != self.global_object
            || closure.import_meta.is_some()
            || (closure.bound_this.is_some() && !fresh_global_arrow_this)
            || (closure.bound_this_cell.is_some() && !fresh_global_arrow_this)
            || closure.bound_derived_initial_this.is_some()
            || closure.bound_executing_function.is_some()
            || closure.bound_new_target.is_some()
            || closure.bound_new_target_allowed
            || closure.bound_arguments_forbidden
            || !closure.captured_with_env_stack.is_empty()
        {
            return Err(StartupSnapshotSourceClosureRejection::LexicalRuntimeState);
        }
        let logical_cells = closure.logical_capture_cells();
        let bindings = closure.logical_capture_bindings();
        let origins = closure
            .logical_capture_binding_origins()
            .ok_or(StartupSnapshotSourceClosureRejection::CaptureArity)?;
        if logical_cells.len() != proto.upvalues.len()
            || bindings.len() != proto.upvalues.len()
            || origins.len() != proto.upvalues.len()
        {
            return Err(StartupSnapshotSourceClosureRejection::CaptureArity);
        }

        let closure_index = closures.len();
        closure_ids.insert(*id, closure_index);
        closures.push(StartupSnapshotClosureCellGroupClosure {
            source,
            display_name,
            declaration_origin: proto.declaration_binding_origin.clone(),
            capture_names: Vec::with_capacity(proto.upvalues.len()),
            capture_cells: Vec::with_capacity(proto.upvalues.len()),
            capture_bindings: Vec::with_capacity(proto.upvalues.len()),
            capture_origins: Vec::with_capacity(proto.upvalues.len()),
            properties: Vec::new(),
        });
        for (((descriptor, cell), binding), origin) in proto
            .upvalues
            .iter()
            .zip(logical_cells.iter())
            .zip(bindings.iter())
            .zip(origins.iter())
        {
            if !is_snapshot_capture_binding_name(&descriptor.name) {
                return Err(StartupSnapshotSourceClosureRejection::InvalidCaptureBindingName);
            }
            let origin = match origin
                .clone()
                .filter(|origin| origin.name == descriptor.name)
            {
                Some(origin) => origin,
                None => {
                    if matches!(
                        std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                        Ok("1")
                    ) {
                        eprintln!(
                            "CRUFT_STARTUP_SNAPSHOT_TRACE rejection=unified_root.capture_origin closure={} capture={} origin={origin:?}",
                            proto.display_name,
                            descriptor.name,
                        );
                    }
                    return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
                }
            };
            if matches!(
                std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                Ok("1")
            ) {
                eprintln!(
                    "CRUFT_STARTUP_SNAPSHOT_TRACE unified_root.capture_member_binding name={} binding={binding:?}",
                    descriptor.name
                );
            }
            let capture_binding = if matches!(binding, CapturedBinding::ScriptGlobalVar { name } if name == &descriptor.name)
            {
                StartupSnapshotClosureCaptureBinding::ScriptGlobal
            } else {
                StartupSnapshotClosureCaptureBinding::Lexical
            };
            let (captured, source_cell_id) = match binding {
                CapturedBinding::Cell(binding_cell) if Rc::ptr_eq(binding_cell, cell) => {
                    (cell.borrow().clone(), Some(Rc::as_ptr(cell) as usize))
                }
                CapturedBinding::GlobalObject { name }
                | CapturedBinding::ScriptGlobalVar { name }
                    if name == &descriptor.name =>
                {
                    let global = self
                        .active_global_binding_object()
                        .or(self.global_object)
                        .ok_or(StartupSnapshotSourceClosureRejection::CaptureBinding)?;
                    (self.object_get(global, name), None)
                }
                _ => {
                    if matches!(
                        std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                        Ok("1")
                    ) {
                        eprintln!(
                            "CRUFT_STARTUP_SNAPSHOT_TRACE rejection=unified_root.capture_binding name={} binding={binding:?}",
                            descriptor.name
                        );
                    }
                    return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
                }
            };
            let cell_index = if let Some(source_cell_id) = source_cell_id {
                if let Some(index) = cell_ids.get(&source_cell_id) {
                    *index
                } else {
                    let index = cells.len();
                    cell_ids.insert(source_cell_id, index);
                    cells.push(StartupSnapshotRootValue::Data(
                        StartupSnapshotDataValue::Undefined,
                    ));
                    cells[index] = match self.capture_unified_root_value(
                        &captured,
                        object_ids,
                        objects,
                        closure_ids,
                        cell_ids,
                        closures,
                        cells,
                        regexp_ids,
                        regexps,
                        resolve_scope,
                        resolve_bootstrap_export,
                    ) {
                        Ok(value) => value,

                        Err(
                            StartupSnapshotSourceClosureRejection::CaptureBinding
                            | StartupSnapshotSourceClosureRejection::NestedClosureCapture,
                        ) if descriptor.name == "PerformanceObserver" => {
                            StartupSnapshotRootValue::Scope(
                                StartupSnapshotSourceClassScopeBindingKind::FreshBootstrapGlobal {
                                    property_name: descriptor.name.clone(),
                                },
                            )
                        }
                        Err(
                            StartupSnapshotSourceClosureRejection::CaptureBinding
                            | StartupSnapshotSourceClosureRejection::NestedClosureCapture,
                        ) => {
                            let Some(scope) = resolve_scope(&descriptor.name, &captured) else {
                                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
                            };
                            StartupSnapshotRootValue::Scope(scope)
                        }
                        Err(error) => return Err(error),
                    };
                    index
                }
            } else {
                let index = cells.len();
                let value = self.capture_unified_root_value(
                    &captured,
                    object_ids,
                    objects,
                    closure_ids,
                    cell_ids,
                    closures,
                    cells,
                    regexp_ids,
                    regexps,
                    resolve_scope,
                    resolve_bootstrap_export,
                ).map_err(|error| {
                    if matches!(std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(), Ok("1")) {
                        eprintln!("CRUFT_STARTUP_SNAPSHOT_TRACE rejection=unified_root.capture_value name={} detail={error:?}", descriptor.name);
                    }
                    error
                })?;
                cells.push(value);
                index
            };
            closures[closure_index]
                .capture_names
                .push(descriptor.name.clone());
            closures[closure_index].capture_cells.push(cell_index);
            closures[closure_index]
                .capture_bindings
                .push(capture_binding);
            closures[closure_index].capture_origins.push(origin);
        }
        if validate_snapshot_capture_binding_names(&closures[closure_index].capture_names).is_err()
        {
            return Err(StartupSnapshotSourceClosureRejection::InvalidCaptureBindingName);
        }
        if matches!(
            std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
            Ok("1")
        ) {
            eprintln!(
                "CRUFT_STARTUP_SNAPSHOT_TRACE unified_root.capture_closure name={} captures={:?} source_bytes={}",
                closures[closure_index].display_name,
                closures[closure_index].capture_names,
                closures[closure_index].source.len(),
            );
        }
        let mut properties = Vec::new();
        for (key, descriptor) in &self.obj(*id).properties {
            if key.is_symbol() {
                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
            }

            if matches!(key.as_str(), "length" | "name" | "arguments" | "caller") {
                continue;
            }
            if key.as_str() == "prototype" {
                let Value::Object(prototype) = &descriptor.value else {
                    return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
                };
                if self
                    .obj(*prototype)
                    .properties
                    .keys()
                    .all(|key| key.as_str() == "constructor")
                {
                    continue;
                }
            }
            let mut lower = |value: &Value| {
                self.capture_unified_root_value(
                    value,
                    object_ids,
                    objects,
                    closure_ids,
                    cell_ids,
                    closures,
                    cells,
                    regexp_ids,
                    regexps,
                    resolve_scope,
                    resolve_bootstrap_export,
                )
            };
            if descriptor.getter.is_some() || descriptor.setter.is_some() {
                let getter = match &descriptor.getter {
                    Some(value) => Some(lower(value)?),
                    None => None,
                };
                let setter = match &descriptor.setter {
                    Some(value) => Some(lower(value)?),
                    None => None,
                };
                if !matches!(getter, Some(StartupSnapshotRootValue::Closure(_)) | None)
                    || !matches!(setter, Some(StartupSnapshotRootValue::Closure(_)) | None)
                {
                    return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
                }
                properties.push(StartupSnapshotUnifiedRootClosureProperty::Accessor {
                    key: key.as_str().to_owned(),
                    getter,
                    setter,
                    enumerable: descriptor.enumerable,
                    configurable: descriptor.configurable,
                });
            } else {
                let value = lower(&descriptor.value)?;
                if key.as_str() == "prototype"
                    && !matches!(value, StartupSnapshotRootValue::OrdinaryNode(_))
                {
                    return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
                }
                properties.push(StartupSnapshotUnifiedRootClosureProperty::Data(
                    StartupSnapshotUnifiedRootImageProperty {
                        key: key.as_str().to_owned(),
                        value,
                        writable: descriptor.writable,
                        enumerable: descriptor.enumerable,
                        configurable: descriptor.configurable,
                    },
                ));
            }
        }
        closures[closure_index].properties = properties;
        Ok(closure_index)
    }

    #[allow(clippy::too_many_arguments)]
    fn capture_unified_root_value(
        &self,
        value: &Value,
        object_ids: &mut HashMap<crate::value::ObjectRef, usize>,
        objects: &mut Vec<StartupSnapshotUnifiedRootOrdinaryObject>,
        closure_ids: &mut HashMap<crate::value::ObjectRef, usize>,
        cell_ids: &mut HashMap<usize, usize>,
        closures: &mut Vec<StartupSnapshotClosureCellGroupClosure>,
        cells: &mut Vec<StartupSnapshotRootValue>,
        regexp_ids: &mut HashMap<crate::value::ObjectRef, usize>,
        regexps: &mut Vec<StartupSnapshotRegExpValue>,
        resolve_scope: &mut dyn FnMut(
            &str,
            &Value,
        )
            -> Option<StartupSnapshotSourceClassScopeBindingKind>,
        resolve_bootstrap_export: &mut dyn FnMut(&Value) -> Option<(String, String)>,
    ) -> Result<StartupSnapshotRootValue, StartupSnapshotSourceClosureRejection> {

        if let Some((module_name, export_name)) = resolve_bootstrap_export(value) {
            return Ok(StartupSnapshotRootValue::BootstrapExport {
                module_name,
                export_name,
            });
        }
        match value {
            Value::Object(id)
                if matches!(self.obj(*id).internal_kind, InternalKind::Closure(_)) =>
            {
                if let Some(index) = closure_ids.get(id) {
                    Ok(StartupSnapshotRootValue::Closure(*index))
                } else {
                    Ok(StartupSnapshotRootValue::Closure(
                        self.capture_unified_root_closure_member(
                            value,
                            object_ids,
                            objects,
                            closure_ids,
                            cell_ids,
                            closures,
                            cells,
                            regexp_ids,
                            regexps,
                            resolve_scope,
                            resolve_bootstrap_export,
                        )?,
                    ))
                }
            }
            Value::Object(id) if matches!(self.obj(*id).internal_kind, InternalKind::RegExp(_)) => {
                if let Some(index) = regexp_ids.get(id) {
                    return Ok(StartupSnapshotRootValue::RegExpNode(*index));
                }
                let InternalKind::RegExp(regexp) = &self.obj(*id).internal_kind else { unreachable!() };
                if self.obj(*id).properties.len() != 1 || !self.obj(*id).has_own_str("lastIndex") {
                    if matches!(std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(), Ok("1")) {
                        eprintln!("CRUFT_STARTUP_SNAPSHOT_TRACE rejection=unified_root.regexp_shape id={} properties={}", id.0, self.obj(*id).properties.len());
                    }
                    return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
                }
                let last_index = match self.object_get(*id, "lastIndex") {
                    Value::Number(value) if value.is_finite() && value >= 0.0 && value.fract() == 0.0 && value <= u32::MAX as f64 => value as u32,
                    _ => return Err(StartupSnapshotSourceClosureRejection::CaptureBinding),
                };
                let index = regexps.len();
                regexp_ids.insert(*id, index);
                regexps.push(StartupSnapshotRegExpValue {
                    source: regexp.source.as_str().to_owned(),
                    flags: regexp.flags.as_str().to_owned(),
                    last_index,
                });
                Ok(StartupSnapshotRootValue::RegExpNode(index))
            }
            Value::Object(id) => self.capture_unified_root_ordinary_object(
                *id,
                object_ids,
                objects,
                closure_ids,
                cell_ids,
                closures,
                cells,
                regexp_ids,
                regexps,
                resolve_scope,
                resolve_bootstrap_export,
            ),
            _ => self.startup_snapshot_data_value(value).map(StartupSnapshotRootValue::Data).map_err(|error| {
                if matches!(std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(), Ok("1")) {
                    eprintln!("CRUFT_STARTUP_SNAPSHOT_TRACE rejection=unified_root.value value={value:?} detail={error:?}");
                }
                StartupSnapshotSourceClosureRejection::CaptureBinding
            }),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn capture_unified_root_ordinary_object(
        &self,
        id: crate::value::ObjectRef,
        object_ids: &mut HashMap<crate::value::ObjectRef, usize>,
        objects: &mut Vec<StartupSnapshotUnifiedRootOrdinaryObject>,
        closure_ids: &mut HashMap<crate::value::ObjectRef, usize>,
        cell_ids: &mut HashMap<usize, usize>,
        closures: &mut Vec<StartupSnapshotClosureCellGroupClosure>,
        cells: &mut Vec<StartupSnapshotRootValue>,
        regexp_ids: &mut HashMap<crate::value::ObjectRef, usize>,
        regexps: &mut Vec<StartupSnapshotRegExpValue>,
        resolve_scope: &mut dyn FnMut(
            &str,
            &Value,
        )
            -> Option<StartupSnapshotSourceClassScopeBindingKind>,
        resolve_bootstrap_export: &mut dyn FnMut(&Value) -> Option<(String, String)>,
    ) -> Result<StartupSnapshotRootValue, StartupSnapshotSourceClosureRejection> {
        if let Some(index) = object_ids.get(&id) {
            return Ok(StartupSnapshotRootValue::OrdinaryNode(*index));
        }
        let index = objects.len();
        object_ids.insert(id, index);
        objects.push(StartupSnapshotUnifiedRootOrdinaryObject {
            is_array: false,
            is_map: false,
            is_set: false,
            prototype: StartupSnapshotImagePrototype::DefaultOrdinary,
            extensible: true,
            dense_elements: Vec::new(),
            map_entries: Vec::new(),
            set_entries: Vec::new(),
            buffer_bytes: None,
            properties: Vec::new(),
        });
        let object = self.obj(id);
        if self.weak_ref_objects.contains(&id) {
            let Value::Object(target) = self.object_get(id, "__weakref_target") else {
                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
            };
            if self.heap.get(target).is_none() {
                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
            }
            let weak_ref_proto = match self.global_get("WeakRef") {
                Value::Object(constructor) => match self.object_get(constructor, "prototype") {
                    Value::Object(prototype) => prototype,
                    _ => return Err(StartupSnapshotSourceClosureRejection::CaptureBinding),
                },
                _ => return Err(StartupSnapshotSourceClosureRejection::CaptureBinding),
            };
            let internal_facade_proto = match self.global_object {
                Some(global) => {
                    match self.object_get(global, "__cruft_internal_weak_reference_proto") {
                        Value::Object(prototype) => Some(prototype),
                        _ => None,
                    }
                }
                None => None,
            };
            if object.proto != Some(weak_ref_proto) && object.proto != internal_facade_proto {
                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
            }
            let target = self.capture_unified_root_ordinary_object(
                target,
                object_ids,
                objects,
                closure_ids,
                cell_ids,
                closures,
                cells,
                regexp_ids,
                regexps,
                resolve_scope,
                resolve_bootstrap_export,
            )?;
            if !matches!(target, StartupSnapshotRootValue::OrdinaryNode(_)) {
                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
            }
            objects[index] = StartupSnapshotUnifiedRootOrdinaryObject {
                is_array: false,
                is_map: false,
                is_set: false,
                prototype: StartupSnapshotImagePrototype::DefaultOrdinary,
                extensible: true,
                dense_elements: Vec::new(),
                map_entries: Vec::new(),
                set_entries: Vec::new(),
                buffer_bytes: None,
                properties: Vec::new(),
            };
            return Ok(StartupSnapshotRootValue::OrdinaryNode(index));
        }
        let is_unbound_net_server = startup_snapshot_is_unbound_net_server(self, id);

        if is_unbound_net_server
            && (!object.extensible
                || !matches!(self.object_get(id, "listening"), Value::Boolean(false))
                || !matches!(
                    self.object_get(id, "_handle"),
                    Value::Undefined | Value::Null
                )
                || !matches!(self.object_get(id, "__net_bound_addr"), Value::Undefined)
                || !matches!(self.object_get(id, "__net_close_pending"), Value::Undefined)
                || !matches!(
                    self.object_get(id, "__net_close_callback"),
                    Value::Undefined
                ))
        {
            return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
        }

        if let Value::Object(callback) = self.object_get(id, "__perf_callback") {
            if self.is_callable(&Value::Object(callback))
                && !matches!(
                    self.object_get(id, "__perf_delivery_queued"),
                    Value::Boolean(true)
                )
                && matches!(
                    self.object_get(id, "__perf_pending_records"),
                    Value::Undefined
                )
                && matches!(
                    self.object_get(id, "__perf_observe_types"),
                    Value::String(_)
                )
            {
                return Ok(StartupSnapshotRootValue::OrdinaryNode(index));
            }
        }
        if !matches!(
            object.internal_kind,
            InternalKind::Ordinary | InternalKind::Array
        ) || object.virtual_array_length.is_some()
            || object.regexp_result_slots.is_some()
            || matches!(self.object_get(id, "__is_weakmap"), Value::Boolean(true))
            || matches!(self.object_get(id, "__is_weakset"), Value::Boolean(true))
        {
            if matches!(
                std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                Ok("1")
            ) {
                eprintln!("CRUFT_STARTUP_SNAPSHOT_TRACE rejection=unified_root.ordinary_kind id={} kind={:?}", id.0, object.internal_kind);
            }
            return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
        }
        let is_array = matches!(object.internal_kind, InternalKind::Array);
        let map_proto = match self.global_get("Map") {
            Value::Object(map_ctor) => match self.object_get(map_ctor, "prototype") {
                Value::Object(proto) => Some(proto),
                _ => None,
            },
            _ => None,
        };
        let set_proto = match self.global_get("Set") {
            Value::Object(set_ctor) => match self.object_get(set_ctor, "prototype") {
                Value::Object(proto) => Some(proto),
                _ => None,
            },
            _ => None,
        };
        let raw_map_storage = self.object_get(id, "__map_data");
        let map_storage = match (map_proto, object.proto, &raw_map_storage) {
            (Some(proto), Some(object_proto), Value::Object(storage)) if proto == object_proto => {
                Some(*storage)
            }
            _ => None,
        };
        if matches!(raw_map_storage, Value::Object(_)) && map_storage.is_none() {
            return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
        }
        let raw_set_storage = self.object_get(id, "__set_data");
        let set_storage = match (set_proto, object.proto, &raw_set_storage) {
            (Some(proto), Some(object_proto), Value::Object(storage)) if proto == object_proto => {
                Some(*storage)
            }
            _ => None,
        };
        if matches!(raw_set_storage, Value::Object(_)) && set_storage.is_none() {
            return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
        }
        let is_map = map_storage.is_some();
        let is_set = set_storage.is_some();
        let buffer_proto = self.startup_snapshot_buffer_prototype();
        let uint8_array_proto = match self.global_get("Uint8Array") {
            Value::Object(constructor) => match self.object_get(constructor, "prototype") {
                Value::Object(proto) => Some(proto),
                _ => None,
            },
            _ => None,
        };
        let mut is_fixed_uint8_array = false;
        let buffer_bytes = if object.is_buffer {
            let Some(buffer_proto) = buffer_proto else {
                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
            };
            if object.proto != Some(buffer_proto) {
                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
            }
            let view = self
                .typed_array_view_record_cloned(id)
                .ok_or(StartupSnapshotSourceClosureRejection::CaptureBinding)?;
            let backing = self
                .array_buffer_record(view.buffer)
                .ok_or(StartupSnapshotSourceClosureRejection::CaptureBinding)?;
            let Some(length) = view.fixed_length else {
                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
            };
            let end = view
                .byte_offset
                .checked_add(length)
                .ok_or(StartupSnapshotSourceClosureRejection::CaptureBinding)?;
            if view.bytes_per_element != 1
                || view.element_kind.as_ref() != "Uint8Array"
                || backing.detached
                || backing.shared.is_some()
                || backing.byte_length != backing.max_byte_length
                || backing.immutable
                || end > backing.byte_length
            {
                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
            }
            Some(backing.read_bytes(view.byte_offset, end))
        } else if object.proto == uint8_array_proto {
            let view = self
                .typed_array_view_record_cloned(id)
                .ok_or(StartupSnapshotSourceClosureRejection::CaptureBinding)?;
            let backing = self
                .array_buffer_record(view.buffer)
                .ok_or(StartupSnapshotSourceClosureRejection::CaptureBinding)?;
            let Some(length) = view.fixed_length else {
                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
            };
            let end = view
                .byte_offset
                .checked_add(length)
                .ok_or(StartupSnapshotSourceClosureRejection::CaptureBinding)?;
            if view.bytes_per_element != 1
                || view.element_kind.as_ref() != "Uint8Array"
                || backing.detached
                || backing.shared.is_some()
                || backing.byte_length != backing.max_byte_length
                || backing.immutable
                || end > backing.byte_length
            {
                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
            }
            is_fixed_uint8_array = true;
            Some(backing.read_bytes(view.byte_offset, end))
        } else {
            None
        };
        let default_proto = if buffer_bytes.is_some() {
            buffer_proto
        } else if is_map {
            map_proto
        } else if is_set {
            set_proto
        } else if is_array {
            self.realms[self.current_realm]
                .array_prototype
                .or(self.array_prototype)
        } else {
            self.realms[self.current_realm]
                .object_prototype
                .or(self.object_prototype)
        };
        let prototype = if is_unbound_net_server || is_fixed_uint8_array {

            StartupSnapshotImagePrototype::DefaultOrdinary
        } else {
            match object.proto {
                None => StartupSnapshotImagePrototype::Null,
                Some(proto) if Some(proto) == default_proto => {
                    StartupSnapshotImagePrototype::DefaultOrdinary
                }
                Some(proto) if matches!(self.object_get(proto, "constructor"), Value::Object(ctor) if matches!(&self.obj(ctor).internal_kind, InternalKind::Closure(closure) if matches!(&closure.proto, FunctionProtoCarrier::Eager(function) if function.is_class_constructor))) =>
                {
                    let Value::Object(constructor) = self.object_get(proto, "constructor") else {
                        unreachable!();
                    };
                    StartupSnapshotImagePrototype::Class(
                        self.startup_snapshot_capture_source_class_with_scope(
                            &Value::Object(constructor),
                            &mut *resolve_scope,
                        )
                        .map_err(|_| StartupSnapshotSourceClosureRejection::CaptureBinding)?,
                    )
                }
                Some(proto) => {
                    match self.capture_unified_root_ordinary_object(
                        proto,
                        object_ids,
                        objects,
                        closure_ids,
                        cell_ids,
                        closures,
                        cells,
                        regexp_ids,
                        regexps,
                        resolve_scope,
                        resolve_bootstrap_export,
                    )? {
                        StartupSnapshotRootValue::OrdinaryNode(node) => {
                            StartupSnapshotImagePrototype::Node(u32::try_from(node).map_err(
                                |_| StartupSnapshotSourceClosureRejection::CaptureBinding,
                            )?)
                        }
                        _ => return Err(StartupSnapshotSourceClosureRejection::CaptureBinding),
                    }
                }
            }
        };
        let dense_elements = if is_array && object.array_dense {
            (0..object.array_store_len())
                .map(|slot| {
                    self.capture_unified_root_value(
                        &object.array_store_get(slot),
                        object_ids,
                        objects,
                        closure_ids,
                        cell_ids,
                        closures,
                        cells,
                        regexp_ids,
                        regexps,
                        resolve_scope,
                        resolve_bootstrap_export,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        };
        let mut map_entries = Vec::new();
        if let Some(storage) = map_storage {
            let originals = match self.object_get(id, "__map_orig_keys") {
                Value::Object(value) => Some(value),
                _ => None,
            };
            let entries = self
                .obj(storage)
                .properties
                .iter()
                .filter_map(|(key, value)| match key {
                    PropertyKey::String(key) => Some((key.clone(), value.value.clone())),
                    PropertyKey::Symbol(_) => None,
                })
                .collect::<Vec<_>>();
            for (storage_key, value) in entries {
                let key = originals
                    .and_then(|originals| {
                        self.obj(originals)
                            .get_own(&storage_key)
                            .map(|entry| entry.value.clone())
                    })
                    .unwrap_or_else(|| {
                        Value::String(Rc::new(JsString::from(storage_key.as_str())))
                    });
                map_entries.push(StartupSnapshotUnifiedRootMapEntry {
                    key: self.capture_unified_root_value(
                        &key,
                        object_ids,
                        objects,
                        closure_ids,
                        cell_ids,
                        closures,
                        cells,
                        regexp_ids,
                        regexps,
                        resolve_scope,
                        resolve_bootstrap_export,
                    )?,
                    value: self.capture_unified_root_value(
                        &value,
                        object_ids,
                        objects,
                        closure_ids,
                        cell_ids,
                        closures,
                        cells,
                        regexp_ids,
                        regexps,
                        resolve_scope,
                        resolve_bootstrap_export,
                    )?,
                });
            }
        }
        let mut set_entries = Vec::new();
        if let Some(storage) = set_storage {
            let values = self
                .obj(storage)
                .properties
                .values()
                .map(|entry| entry.value.clone())
                .collect::<Vec<_>>();
            for value in values {
                set_entries.push(self.capture_unified_root_value(
                    &value,
                    object_ids,
                    objects,
                    closure_ids,
                    cell_ids,
                    closures,
                    cells,
                    regexp_ids,
                    regexps,
                    resolve_scope,
                    resolve_bootstrap_export,
                )?);
            }
        }
        let mut properties = Vec::new();
        if let Some(shape) = &object.shape {
            for (name, slot) in shape.iter_slots() {
                let value = object
                    .shape_values
                    .get(slot as usize)
                    .ok_or(StartupSnapshotSourceClosureRejection::CaptureBinding)?;
                properties.push(StartupSnapshotUnifiedRootImageProperty {
                    key: name.to_string(),
                    value: self.capture_unified_root_value(
                        value,
                        object_ids,
                        objects,
                        closure_ids,
                        cell_ids,
                        closures,
                        cells,
                        regexp_ids,
                        regexps,
                        resolve_scope,
                        resolve_bootstrap_export,
                    )?,
                    writable: true,
                    enumerable: true,
                    configurable: true,
                });
            }
        }
        for (key, descriptor) in &object.properties {

            if is_array && key.as_str() == "length" {
                continue;
            }
            if is_unbound_net_server
                && ((key.is_symbol() && startup_snapshot_native_function(&descriptor.value, self))
                    || (!key.is_symbol()
                        && startup_snapshot_native_function(&descriptor.value, self)))
            {

                continue;
            }
            if (buffer_bytes.is_some()
                && matches!(
                    key.as_str(),
                    "__kind" | "__ta_kind" | "byteLength" | "byteOffset" | "buffer" | "__is_buffer"
                ))
                || is_map
                    && matches!(
                        key.as_str(),
                        "__map_data" | "__map_orig_keys" | "__is_weakmap" | "__coll_live_iterators"
                    )
                || is_set && matches!(key.as_str(), "__set_data" | "__is_weakset")
                || buffer_bytes.is_some()
                    && matches!(
                        key.as_str(),
                        "__kind"
                            | "__ta_kind"
                            | "byteLength"
                            | "byteOffset"
                            | "buffer"
                            | "__is_buffer"
                    )
            {
                continue;
            }
            if key.is_symbol() || descriptor.getter.is_some() || descriptor.setter.is_some() {
                if matches!(
                    std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                    Ok("1")
                ) {
                    eprintln!("CRUFT_STARTUP_SNAPSHOT_TRACE rejection=unified_root.descriptor id={} key={key:?} getter={} setter={}", id.0, descriptor.getter.is_some(), descriptor.setter.is_some());
                }
                return Err(StartupSnapshotSourceClosureRejection::CaptureBinding);
            }
            properties.push(StartupSnapshotUnifiedRootImageProperty {
                key: key.as_str().to_owned(),
                value: self.capture_unified_root_value(
                    &descriptor.value,
                    object_ids,
                    objects,
                    closure_ids,
                    cell_ids,
                    closures,
                    cells,
                    regexp_ids,
                    regexps,
                    resolve_scope,
                    resolve_bootstrap_export,
                )?,
                writable: descriptor.writable,
                enumerable: descriptor.enumerable,
                configurable: descriptor.configurable,
            });
        }
        if is_fixed_uint8_array {
            properties.push(StartupSnapshotUnifiedRootImageProperty {
                key: STARTUP_SNAPSHOT_FIXED_UINT8_ARRAY_MARKER.to_owned(),
                value: StartupSnapshotRootValue::Data(StartupSnapshotDataValue::Boolean(true)),
                writable: false,
                enumerable: false,
                configurable: false,
            });
        }
        objects[index] = StartupSnapshotUnifiedRootOrdinaryObject {
            is_array,
            is_map,
            is_set,
            prototype,
            extensible: object.extensible,
            dense_elements,
            map_entries,
            set_entries,
            buffer_bytes,
            properties,
        };
        Ok(StartupSnapshotRootValue::OrdinaryNode(index))
    }

    fn startup_snapshot_rebind_closure_cell_group_against_tuple(
        &mut self,
        group: &StartupSnapshotClosureCellGroup,
        tuple: ObjectRef,
        values: &[Value],
        target_cells_override: Option<&[crate::value::UpvalueCell]>,
    ) -> Result<(), StartupSnapshotSourceClosureRestoreError> {
        let target_cells = match target_cells_override {
            Some(cells) if cells.len() == group.cells.len() => cells.to_vec(),
            Some(_) => return Err(StartupSnapshotSourceClosureRestoreError::GroupMismatch),
            None => group
                .cells
                .iter()
                .map(|cell| match cell {
                    StartupSnapshotClosureCellGroupCell::Ordinary(index) => {
                        Ok(new_upvalue_cell(self.object_get(tuple, &index.to_string())))
                    }
                    StartupSnapshotClosureCellGroupCell::Closure(index) => values
                        .get(*index)
                        .cloned()
                        .map(new_upvalue_cell)
                        .ok_or(StartupSnapshotSourceClosureRestoreError::GroupMismatch),
                })
                .collect::<Result<Vec<_>, _>>()?,
        };
        for (record, value) in group.closures.iter().zip(values.iter()) {
            let Value::Object(id) = value else {
                return Err(StartupSnapshotSourceClosureRestoreError::InvalidMaterializedClosure);
            };
            let (compiled_names, logical_len, upvalue_len, binding_len) = {
                let InternalKind::Closure(closure) = &self.obj(*id).internal_kind else {
                    return Err(
                        StartupSnapshotSourceClosureRestoreError::InvalidMaterializedClosure,
                    );
                };
                (
                    closure
                        .proto
                        .upvalues
                        .iter()
                        .map(|descriptor| descriptor.name.clone())
                        .collect::<Vec<_>>(),
                    closure.proto.upvalues.len(),
                    closure.upvalues.len(),
                    closure.captured_bindings.len(),
                )
            };
            if matches!(
                std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                Ok("1")
            ) {
                eprintln!(
                    "CRUFT_STARTUP_SNAPSHOT_TRACE closure_group.rebind_record name={} recorded={:?} compiled={compiled_names:?}",
                    record.display_name,
                    record.capture_names,
                );
            }
            let Some(binding_prefix) = binding_len.checked_sub(upvalue_len) else {
                return Err(StartupSnapshotSourceClosureRestoreError::GroupMismatch);
            };
            if upvalue_len < logical_len || binding_prefix + logical_len > binding_len {
                return Err(StartupSnapshotSourceClosureRestoreError::GroupMismatch);
            }

            let mut assignments = Vec::with_capacity(logical_len);
            if logical_len == record.capture_cells.len() {
                for (slot, (name, cell_index)) in record
                    .capture_names
                    .iter()
                    .zip(&record.capture_cells)
                    .enumerate()
                {
                    if compiled_names.get(slot).map(String::as_str) != Some(name.as_str()) {
                        return Err(StartupSnapshotSourceClosureRestoreError::GroupMismatch);
                    }
                    let target_cell = target_cells
                        .get(*cell_index)
                        .cloned()
                        .ok_or(StartupSnapshotSourceClosureRestoreError::GroupMismatch)?;
                    assignments.push((slot, target_cell));
                }
            } else {
                for (slot, name) in compiled_names.iter().enumerate() {
                    let Some(record_slot) = record
                        .capture_names
                        .iter()
                        .position(|candidate| candidate == name)
                    else {
                        if group.closures.iter().any(|closure| {
                            closure
                                .declaration_origin
                                .as_ref()
                                .is_some_and(|origin| origin.name == *name)
                        }) {

                            continue;
                        }
                        return Err(StartupSnapshotSourceClosureRestoreError::GroupMismatch);
                    };
                    let cell_index = *record
                        .capture_cells
                        .get(record_slot)
                        .ok_or(StartupSnapshotSourceClosureRestoreError::GroupMismatch)?;
                    let target_cell = target_cells
                        .get(cell_index)
                        .cloned()
                        .ok_or(StartupSnapshotSourceClosureRestoreError::GroupMismatch)?;
                    assignments.push((slot, target_cell));
                }
                for (name, cell_index) in record.capture_names.iter().zip(&record.capture_cells) {
                    if compiled_names.iter().any(|candidate| candidate == name) {
                        continue;
                    }
                    let Some(StartupSnapshotClosureCellGroupCell::Closure(target)) =
                        group.cells.get(*cell_index)
                    else {
                        return Err(StartupSnapshotSourceClosureRestoreError::GroupMismatch);
                    };

                    if group.closures.get(*target).is_none() {
                        return Err(StartupSnapshotSourceClosureRestoreError::GroupMismatch);
                    }
                }
            }

            let script_globals = record
                .capture_names
                .iter()
                .zip(&record.capture_bindings)
                .filter_map(|(name, binding)| {
                    (*binding == StartupSnapshotClosureCaptureBinding::ScriptGlobal)
                        .then_some(name.as_str())
                })
                .map(|name| {
                    let slot = compiled_names
                        .iter()
                        .position(|candidate| candidate == name)
                        .ok_or(StartupSnapshotSourceClosureRestoreError::GroupMismatch)?;
                    let value = self
                        .global_has_own_property(name)
                        .then(|| self.global_get(name));
                    Ok((slot, name.to_owned(), value))
                })
                .collect::<Result<Vec<_>, StartupSnapshotSourceClosureRestoreError>>()?;
            let has_script_globals = !script_globals.is_empty();
            let InternalKind::Closure(closure) = &mut self.obj_mut(*id).internal_kind else {
                return Err(StartupSnapshotSourceClosureRestoreError::InvalidMaterializedClosure);
            };
            for (slot, target_cell) in assignments {
                closure.upvalues[slot] = target_cell.clone();
                closure.captured_bindings[binding_prefix + slot] =
                    CapturedBinding::cell(target_cell);
            }
            for (slot, name, value) in &script_globals {
                if let Some(value) = value {
                    closure.upvalues[*slot] = new_upvalue_cell(value.clone());
                }
                closure.captured_bindings[binding_prefix + *slot] =
                    CapturedBinding::ScriptGlobalVar { name: name.clone() };
            }
            if has_script_globals {
                self.record_script_global_var_capture();
            }
        }
        Ok(())
    }

    fn startup_snapshot_compile_closure_cell_group_against_tuple(
        &mut self,
        group: &StartupSnapshotClosureCellGroup,
        tuple: ObjectRef,
    ) -> Result<Vec<Value>, StartupSnapshotSourceClosureRestoreError> {
        let _tuple_root = self.push_temporary_value_roots(&[Value::Object(tuple)]);
        const RESULT: &str = "__cruft_startup_snapshot_materialized_closure_cell_group";
        let global = self
            .active_global_binding_object()
            .ok_or(StartupSnapshotSourceClosureRestoreError::StagingCollision)?;
        if self.obj(global).has_own_str(RESULT) {
            return Err(StartupSnapshotSourceClosureRestoreError::StagingCollision);
        }
        self.define_global_property(RESULT, Value::Undefined);

        let expressions = group
            .closures
            .iter()
            .map(|closure| {
                let name = closure
                    .declaration_origin
                    .as_ref()
                    .map_or(closure.display_name.as_str(), |origin| origin.name.as_str());
                let declarations = closure
                    .capture_names
                    .iter()
                    .zip(&closure.capture_origins)
                    .filter(|(_, origin)| {
                        origin.kind != rusty_js_bytecode::BindingOriginKind::SelfName
                            && origin.name != name
                    })
                    .map(|(capture, _)| format!("let {capture};"))
                    .collect::<String>();
                format!(
                    "(function() {{{declarations}{}return {name};}})()",
                    closure.source
                )
            })
            .collect::<Vec<_>>();
        let wrapper = format!("globalThis.{RESULT} = [{}];", expressions.join(","));
        let materialized = if self
            .run_script(
                &wrapper,
                "file:///startup-snapshot-materialize-cell-group.js",
            )
            .is_err()
        {
            Err(StartupSnapshotSourceClosureRestoreError::Execution)
        } else {
            let result = self.object_get(global, RESULT);
            let Value::Object(array) = result else {
                return Err(StartupSnapshotSourceClosureRestoreError::MissingMaterializedClosure);
            };
            let values = (0..group.closures.len())
                .map(|index| self.object_get(array, &index.to_string()))
                .collect::<Vec<_>>();
            if !values.iter().all(|value| self.is_callable(value)) {
                Err(StartupSnapshotSourceClosureRestoreError::InvalidMaterializedClosure)
            } else {
                self.startup_snapshot_rebind_closure_cell_group_against_tuple(
                    group, tuple, &values, None,
                )
                .map_err(|error| {
                    if matches!(
                        std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                        Ok("1")
                    ) {
                        eprintln!(
                            "CRUFT_STARTUP_SNAPSHOT_TRACE closure_group.rebind detail={error:?}"
                        );
                    }
                    error
                })?;
                Ok(values)
            }
        };
        let cleaned = matches!(
            self.delete_own_via(
                &Value::Object(global),
                &Value::String(Rc::new(JsString::from(RESULT)))
            ),
            Ok(Value::Boolean(true))
        );
        if !cleaned {
            return Err(StartupSnapshotSourceClosureRestoreError::StagingCleanup);
        }
        materialized
    }

    pub fn startup_snapshot_materialize_closure_cell_group(
        &mut self,
        group: &StartupSnapshotClosureCellGroup,
    ) -> Result<Value, StartupSnapshotSourceClosureRestoreError> {
        if !self.startup_snapshot_quiescence_blockers().is_empty() {
            return Err(StartupSnapshotSourceClosureRestoreError::NotQuiescent(
                self.startup_snapshot_quiescence_blockers(),
            ));
        }
        validate_startup_snapshot_closure_cell_group(group)
            .map_err(|_| StartupSnapshotSourceClosureRestoreError::GroupMismatch)?;
        let tuple = self
            .startup_snapshot_restore_ordinary_graph(&group.ordinary_graph)
            .map_err(StartupSnapshotSourceClosureRestoreError::Restore)?;
        let Value::Object(tuple) = tuple else {
            return Err(StartupSnapshotSourceClosureRestoreError::GroupMismatch);
        };
        let values =
            self.startup_snapshot_compile_closure_cell_group_against_tuple(group, tuple)?;
        values
            .get(group.root_closure)
            .cloned()
            .ok_or(StartupSnapshotSourceClosureRestoreError::GroupMismatch)
    }

    pub fn startup_snapshot_materialize_ordinary_capture_cells(
        &mut self,
        group: &StartupSnapshotClosureCellGroup,
    ) -> Result<Vec<crate::value::UpvalueCell>, StartupSnapshotSourceClosureRestoreError> {
        if !self.startup_snapshot_quiescence_blockers().is_empty() {
            return Err(StartupSnapshotSourceClosureRestoreError::NotQuiescent(
                self.startup_snapshot_quiescence_blockers(),
            ));
        }
        validate_startup_snapshot_closure_cell_group(group)
            .map_err(|_| StartupSnapshotSourceClosureRestoreError::GroupMismatch)?;
        if group
            .cells
            .iter()
            .any(|cell| matches!(cell, StartupSnapshotClosureCellGroupCell::Closure(_)))
        {
            return Err(StartupSnapshotSourceClosureRestoreError::GroupMismatch);
        }
        let tuple = self
            .startup_snapshot_restore_ordinary_graph(&group.ordinary_graph)
            .map_err(StartupSnapshotSourceClosureRestoreError::Restore)?;
        let Value::Object(tuple) = tuple else {
            return Err(StartupSnapshotSourceClosureRestoreError::GroupMismatch);
        };
        group
            .cells
            .iter()
            .map(|cell| match cell {
                StartupSnapshotClosureCellGroupCell::Ordinary(index) => {
                    Ok(new_upvalue_cell(self.object_get(tuple, &index.to_string())))
                }
                StartupSnapshotClosureCellGroupCell::Closure(_) => {
                    unreachable!("preflighted above")
                }
            })
            .collect()
    }

    pub fn startup_snapshot_capture_closure_cell_group_artifact(
        &self,
        value: &Value,
        runtime_fingerprint: u64,
        max_frame_len: usize,
        max_closures: usize,
        max_cells: usize,
        max_captures: usize,
        max_nodes: usize,
        max_properties: usize,
        max_elements: usize,
        max_string_len: usize,
    ) -> Result<Vec<u8>, StartupSnapshotClosureCellGroupCaptureArtifactError> {
        let blockers = self.startup_snapshot_quiescence_blockers();
        if !blockers.is_empty() {
            return Err(
                StartupSnapshotClosureCellGroupCaptureArtifactError::NotQuiescent(blockers),
            );
        }
        let group = self
            .startup_snapshot_capture_closure_cell_group(value)
            .map_err(StartupSnapshotClosureCellGroupCaptureArtifactError::Capture)?;
        build_startup_snapshot_closure_cell_group_artifact(
            &group,
            runtime_fingerprint,
            max_frame_len,
            max_closures,
            max_cells,
            max_captures,
            max_nodes,
            max_properties,
            max_elements,
            max_string_len,
        )
        .map_err(StartupSnapshotClosureCellGroupCaptureArtifactError::Artifact)
    }

    pub fn startup_snapshot_restore_closure_cell_group_artifact(
        &mut self,
        artifact: &[u8],
        runtime_fingerprint: u64,
        max_frame_len: usize,
        max_closures: usize,
        max_cells: usize,
        max_captures: usize,
        max_nodes: usize,
        max_properties: usize,
        max_elements: usize,
        max_string_len: usize,
    ) -> Result<Value, StartupSnapshotClosureCellGroupRestoreArtifactError> {
        let blockers = self.startup_snapshot_quiescence_blockers();
        if !blockers.is_empty() {
            return Err(
                StartupSnapshotClosureCellGroupRestoreArtifactError::NotQuiescent(blockers),
            );
        }
        let group = decode_startup_snapshot_closure_cell_group_artifact(
            artifact,
            runtime_fingerprint,
            max_frame_len,
            max_closures,
            max_cells,
            max_captures,
            max_nodes,
            max_properties,
            max_elements,
            max_string_len,
        )
        .map_err(StartupSnapshotClosureCellGroupRestoreArtifactError::Artifact)?;
        self.startup_snapshot_materialize_closure_cell_group(&group)
            .map_err(StartupSnapshotClosureCellGroupRestoreArtifactError::Restore)
    }

    pub fn startup_snapshot_capture_source_closure_with_scope<F>(
        &self,
        value: &Value,
        mut resolve_scope: F,
    ) -> Result<StartupSnapshotSourceClosure, StartupSnapshotSourceClosureRejection>
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
    {
        let Value::Object(id) = value else {
            return Err(StartupSnapshotSourceClosureRejection::NotClosure);
        };
        let InternalKind::Closure(closure) = &self.obj(*id).internal_kind else {
            return Err(StartupSnapshotSourceClosureRejection::NotClosure);
        };

        let proto = closure
            .proto
            .proto_result()
            .map_err(|_| StartupSnapshotSourceClosureRejection::LazyProtoMaterializer)?;
        let Some(source) = proto.source_text.as_ref() else {
            return Err(StartupSnapshotSourceClosureRejection::MissingSource);
        };
        if proto.is_generator
            || proto.is_method
            || proto.arguments_forbidden
            || proto.is_class_constructor
        {
            return Err(StartupSnapshotSourceClosureRejection::UnsupportedFunctionForm);
        }

        let (source, display_name) = if proto.display_name.is_empty() {
            let display_name = format!("__cruft_startup_snapshot_callback_{}", id.0);
            (
                format!("const {display_name} = ({});", source.as_str()),
                display_name,
            )
        } else {
            (source.as_str().to_owned(), proto.display_name.clone())
        };
        if !is_snapshot_capture_binding_name(&display_name) {
            return Err(StartupSnapshotSourceClosureRejection::InvalidBindingName);
        }

        let fresh_global_arrow_this = closure.is_arrow
            && matches!(
                closure.bound_this.as_ref(),
                Some(Value::Object(value)) if Some(*value) == self.global_object
            )
            && matches!(
                closure.bound_this_cell.as_ref(),
                Some(cell)
                    if cell.revision() == 0
                        && matches!(
                            &*cell.borrow(),
                            Value::Object(value) if Some(*value) == self.global_object
                        )
            );
        if closure.creation_realm != self.current_realm
            || closure.creation_global != self.global_object
            || closure.import_meta.is_some()
            || (closure.bound_this.is_some() && !fresh_global_arrow_this)
            || (closure.bound_this_cell.is_some() && !fresh_global_arrow_this)
            || closure.bound_derived_initial_this.is_some()
            || closure.bound_executing_function.is_some()
            || closure.bound_new_target.is_some()
            || closure.bound_new_target_allowed
            || closure.bound_arguments_forbidden
            || !closure.captured_with_env_stack.is_empty()
        {
            return Err(StartupSnapshotSourceClosureRejection::LexicalRuntimeState);
        }

        let cells = closure.logical_capture_cells();
        let bindings = closure.logical_capture_bindings();
        if cells.len() != proto.upvalues.len() || bindings.len() != proto.upvalues.len() {
            return Err(StartupSnapshotSourceClosureRejection::CaptureArity);
        }

        let mut object_ids = HashMap::new();
        let mut objects = vec![StartupSnapshotOrdinaryObject {
            is_array: true,
            is_map: false,
            is_set: false,
            prototype: StartupSnapshotImagePrototype::DefaultOrdinary,
            extensible: true,
            dense_elements: Vec::new(),
            map_entries: Vec::new(),
            set_entries: Vec::new(),
            buffer_bytes: None,
            properties: Vec::new(),
        }];
        let mut capture_names = Vec::with_capacity(proto.upvalues.len());
        let mut capture_values = Vec::with_capacity(proto.upvalues.len());
        let mut scope_bindings = Vec::new();
        for ((descriptor, cell), binding) in
            proto.upvalues.iter().zip(cells.iter()).zip(bindings.iter())
        {
            if !is_snapshot_capture_binding_name(&descriptor.name) {
                return Err(StartupSnapshotSourceClosureRejection::InvalidCaptureBindingName);
            }
            let captured = match binding {
                CapturedBinding::Cell(binding_cell) if Rc::ptr_eq(binding_cell, cell) => {
                    cell.borrow().clone()
                }
                CapturedBinding::GlobalObject { name }
                | CapturedBinding::ScriptGlobalVar { name }
                    if name == &descriptor.name =>
                {
                    let global = self
                        .active_global_binding_object()
                        .ok_or(StartupSnapshotSourceClosureRejection::CaptureBinding)?;
                    self.object_get(global, name)
                }
                _ => return Err(StartupSnapshotSourceClosureRejection::CaptureBinding),
            };
            capture_names.push(descriptor.name.clone());
            if let Some(kind) = resolve_scope(&descriptor.name, &captured) {
                if matches!(
                    &kind,
                    StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule { module_name }
                        if module_name.is_empty()
                ) {
                    return Err(StartupSnapshotSourceClosureRejection::InvalidScopeBinding);
                }
                scope_bindings.push(StartupSnapshotSourceClassScopeBinding {
                    binding_name: descriptor.name.clone(),
                    kind,
                });
                capture_values.push(StartupSnapshotImageValue::Data(
                    StartupSnapshotDataValue::Undefined,
                ));
            } else {
                if matches!(
                    &captured,
                    Value::Object(captured_id)
                        if matches!(self.obj(*captured_id).internal_kind, InternalKind::Closure(_))
                ) {
                    return Err(StartupSnapshotSourceClosureRejection::NestedClosureCapture);
                }
                capture_values.push(
                    self.capture_snapshot_graph_value(&captured, &mut object_ids, &mut objects)
                        .map_err(|_| StartupSnapshotSourceClosureRejection::CaptureBinding)?,
                );
            }
        }
        if validate_snapshot_capture_binding_names(&capture_names).is_err() {
            return Err(StartupSnapshotSourceClosureRejection::InvalidCaptureBindingName);
        }
        objects[0].dense_elements = capture_values;
        Ok(StartupSnapshotSourceClosure {
            source,
            display_name,
            capture_names,
            captures: StartupSnapshotObjectGraph {
                root: StartupSnapshotImageValue::Node(0),
                objects,
            },
            scope_bindings,
        })
    }

    pub fn startup_snapshot_capture_source_class(
        &self,
        value: &Value,
    ) -> Result<StartupSnapshotSourceClass, StartupSnapshotSourceClassRejection> {
        self.startup_snapshot_capture_source_class_with_scope(value, |_, _| None)
    }

    pub fn startup_snapshot_capture_source_class_with_scope<F>(
        &self,
        value: &Value,
        mut resolve_scope: F,
    ) -> Result<StartupSnapshotSourceClass, StartupSnapshotSourceClassRejection>
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
    {
        let Value::Object(id) = value else {
            return Err(StartupSnapshotSourceClassRejection::NotClassConstructor);
        };
        let InternalKind::Closure(closure) = &self.obj(*id).internal_kind else {
            return Err(StartupSnapshotSourceClassRejection::NotClassConstructor);
        };
        let FunctionProtoCarrier::Eager(proto) = &closure.proto else {
            return Err(StartupSnapshotSourceClassRejection::LazyProtoMaterializer);
        };
        if !proto.is_class_constructor {
            return Err(StartupSnapshotSourceClassRejection::NotClassConstructor);
        }
        let Some(source) = proto.source_text.as_ref() else {
            return Err(StartupSnapshotSourceClassRejection::MissingSource);
        };
        if proto.display_name.is_empty() {
            return Err(StartupSnapshotSourceClassRejection::MissingBindingName);
        }
        if !is_snapshot_capture_binding_name(&proto.display_name) {
            return Err(StartupSnapshotSourceClassRejection::InvalidBindingName);
        }
        if closure.creation_realm != self.current_realm
            || closure.creation_global != self.global_object
            || closure.import_meta.is_some()
            || closure.bound_this.is_some()
            || closure.bound_this_cell.is_some()
            || closure.bound_derived_initial_this.is_some()
            || closure.bound_executing_function.is_some()
            || closure.bound_new_target.is_some()
            || closure.bound_new_target_allowed
            || closure.bound_arguments_forbidden
            || !closure.captured_with_env_stack.is_empty()
        {
            return Err(StartupSnapshotSourceClassRejection::LexicalRuntimeState);
        }

        if closure.jit_disabled.get() || closure.tb_metadata_ptr.get().is_some() {
            return Err(StartupSnapshotSourceClassRejection::LiveJitState);
        }

        let prototype = self.object_get(*id, "prototype");
        let Value::Object(prototype) = prototype else {
            return Err(StartupSnapshotSourceClassRejection::CapturedMemberState);
        };
        let mut scope = BTreeMap::new();
        for owner in [*id, prototype] {
            for descriptor in self.obj(owner).properties.values() {
                let Value::Object(member) = &descriptor.value else {
                    continue;
                };
                if *member == *id {

                    continue;
                }
                let InternalKind::Closure(member) = &self.obj(*member).internal_kind else {
                    continue;
                };
                let FunctionProtoCarrier::Eager(member_proto) = &member.proto else {
                    return Err(StartupSnapshotSourceClassRejection::CapturedMemberState);
                };
                let cells = member.logical_capture_cells();
                let bindings = member.logical_capture_bindings();
                if cells.len() != member_proto.upvalues.len()
                    || bindings.len() != member_proto.upvalues.len()
                {
                    return Err(StartupSnapshotSourceClassRejection::CapturedMemberState);
                }
                for ((upvalue, cell), binding) in member_proto
                    .upvalues
                    .iter()
                    .zip(cells.iter())
                    .zip(bindings.iter())
                {
                    if !is_snapshot_capture_binding_name(&upvalue.name) {
                        return Err(StartupSnapshotSourceClassRejection::InvalidScopeBinding);
                    }
                    let CapturedBinding::Cell(binding_cell) = binding else {
                        return Err(StartupSnapshotSourceClassRejection::CapturedMemberState);
                    };
                    if !Rc::ptr_eq(binding_cell, cell) {
                        return Err(StartupSnapshotSourceClassRejection::CapturedMemberState);
                    }
                    let captured = cell.borrow().clone();
                    let kind = resolve_scope(&upvalue.name, &captured)
                        .ok_or(StartupSnapshotSourceClassRejection::CapturedMemberState)?;
                    if matches!(
                        &kind,
                        StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule { module_name }
                            if module_name.is_empty()
                    ) {
                        return Err(StartupSnapshotSourceClassRejection::InvalidScopeBinding);
                    }
                    match scope.get(&upvalue.name) {
                        Some((known_kind, known_value))
                            if known_kind != &kind || known_value != &captured =>
                        {
                            return Err(
                                StartupSnapshotSourceClassRejection::ConflictingScopeBinding,
                            )
                        }
                        Some(_) => {}
                        None => {
                            scope.insert(upvalue.name.clone(), (kind, captured));
                        }
                    }
                }
            }
        }
        Ok(StartupSnapshotSourceClass {
            source: source.as_str().to_owned(),
            display_name: proto.display_name.clone(),
            scope_bindings: scope
                .into_iter()
                .map(
                    |(binding_name, (kind, _))| StartupSnapshotSourceClassScopeBinding {
                        binding_name,
                        kind,
                    },
                )
                .collect(),
        })
    }

    pub fn startup_snapshot_materialize_source_class(
        &mut self,
        class: &StartupSnapshotSourceClass,
    ) -> Result<Value, StartupSnapshotSourceClassRestoreError> {
        self.startup_snapshot_materialize_source_class_with_scope(class, |_| None)
    }

    pub fn startup_snapshot_materialize_source_class_with_scope<F>(
        &mut self,
        class: &StartupSnapshotSourceClass,
        mut resolve_scope: F,
    ) -> Result<Value, StartupSnapshotSourceClassRestoreError>
    where
        F: FnMut(&StartupSnapshotSourceClassScopeBinding) -> Option<Value>,
    {
        const RESULT_KEY: &str = "__cruft_startup_snapshot_materialized_class";
        let trace_enabled = matches!(
            std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
            Ok("1")
        );
        let mut phase_start = Instant::now();
        macro_rules! trace_phase {
            ($phase:literal) => {
                if trace_enabled {
                    eprintln!(
                        "CRUFT_STARTUP_SNAPSHOT_TRACE phase={} elapsed_ns={}",
                        $phase,
                        phase_start.elapsed().as_nanos(),
                    );
                }
                phase_start = Instant::now();
            };
        }
        if validate_startup_snapshot_source_class(class).is_err() {
            return Err(StartupSnapshotSourceClassRestoreError::InvalidMaterializedClass);
        }
        let global = self
            .active_global_binding_object()
            .ok_or(StartupSnapshotSourceClassRestoreError::StagingCollision)?;
        if self.obj(global).has_own_str(RESULT_KEY) {
            return Err(StartupSnapshotSourceClassRestoreError::StagingCollision);
        }
        let mut resolved_scope = Vec::with_capacity(class.scope_bindings.len());
        for (index, binding) in class.scope_bindings.iter().enumerate() {
            let value = resolve_scope(binding)
                .ok_or(StartupSnapshotSourceClassRestoreError::MissingScopeBinding)?;
            let key = format!("__cruft_startup_snapshot_scope_{index}");
            if self.obj(global).has_own_str(&key) {
                return Err(StartupSnapshotSourceClassRestoreError::StagingCollision);
            }
            resolved_scope.push((binding, key, value));
        }
        trace_phase!("restore.source_class.scope");
        self.define_global_property(RESULT_KEY, Value::Undefined);
        for (_, key, value) in &resolved_scope {
            self.define_global_property(key, value.clone());
        }
        let declarations = resolved_scope
            .iter()
            .map(|(binding, key, _)| {
                format!("const {} = globalThis[{:?}];", binding.binding_name, key)
            })
            .collect::<String>();
        let wrapper = format!(
            "globalThis.{RESULT_KEY} = (function() {{{declarations}{}return {};}})();",
            class.source, class.display_name,
        );
        let execution = self.run_script(&wrapper, "file:///startup-snapshot-materialize-class.js");
        trace_phase!("restore.source_class.compile");
        let materialized = if execution.is_err() {
            Err(StartupSnapshotSourceClassRestoreError::Execution)
        } else {
            match self.object_get(global, RESULT_KEY) {
                Value::Object(id) => match &self.obj(id).internal_kind {
                    InternalKind::Closure(closure) if matches!(&closure.proto, FunctionProtoCarrier::Eager(proto) if proto.is_class_constructor && proto.display_name == class.display_name) => {
                        Ok(Value::Object(id))
                    }
                    _ => Err(StartupSnapshotSourceClassRestoreError::InvalidMaterializedClass),
                },
                _ => Err(StartupSnapshotSourceClassRestoreError::MissingMaterializedClass),
            }
        };
        let mut cleanup_keys = vec![RESULT_KEY.to_owned()];
        cleanup_keys.extend(resolved_scope.into_iter().map(|(_, key, _)| key));
        let cleanup_ok = cleanup_keys.into_iter().all(|key| {
            let key = Value::String(Rc::new(JsString::from(key.as_str())));
            matches!(
                self.delete_own_via(&Value::Object(global), &key),
                Ok(Value::Boolean(true))
            )
        });
        if !cleanup_ok {
            return Err(StartupSnapshotSourceClassRestoreError::StagingCleanup);
        }
        trace_phase!("restore.source_class.cleanup");
        materialized
    }

    pub fn startup_snapshot_capture_source_class_artifact(
        &self,
        value: &Value,
        runtime_fingerprint: u64,
        max_frame_len: usize,
        max_string_len: usize,
    ) -> Result<Vec<u8>, StartupSnapshotSourceClassCaptureArtifactError> {
        let blockers = self.startup_snapshot_quiescence_blockers();
        if !blockers.is_empty() {
            return Err(StartupSnapshotSourceClassCaptureArtifactError::NotQuiescent(blockers));
        }
        let class = self
            .startup_snapshot_capture_source_class(value)
            .map_err(StartupSnapshotSourceClassCaptureArtifactError::Capture)?;
        build_startup_snapshot_source_class_artifact(
            &class,
            runtime_fingerprint,
            max_frame_len,
            max_string_len,
        )
        .map_err(StartupSnapshotSourceClassCaptureArtifactError::Artifact)
    }

    pub fn startup_snapshot_restore_source_class_artifact(
        &mut self,
        artifact: &[u8],
        runtime_fingerprint: u64,
        max_frame_len: usize,
        max_string_len: usize,
    ) -> Result<Value, StartupSnapshotSourceClassRestoreArtifactError> {
        let blockers = self.startup_snapshot_quiescence_blockers();
        if !blockers.is_empty() {
            return Err(StartupSnapshotSourceClassRestoreArtifactError::NotQuiescent(blockers));
        }
        let class = decode_startup_snapshot_source_class_artifact(
            artifact,
            runtime_fingerprint,
            max_frame_len,
            max_string_len,
        )
        .map_err(StartupSnapshotSourceClassRestoreArtifactError::Artifact)?;
        self.startup_snapshot_materialize_source_class(&class)
            .map_err(StartupSnapshotSourceClassRestoreArtifactError::Restore)
    }

    pub fn startup_snapshot_materialize_source_closure(
        &mut self,
        closure: &StartupSnapshotSourceClosure,
    ) -> Result<Value, StartupSnapshotSourceClosureRestoreError> {
        self.startup_snapshot_materialize_source_closure_with_scope(closure, |_| None)
    }

    pub fn startup_snapshot_materialize_source_closure_group(
        &mut self,
        closures: &[StartupSnapshotSourceClosure],
    ) -> Result<Vec<Value>, StartupSnapshotSourceClosureRestoreError> {
        self.startup_snapshot_materialize_source_closure_group_with_scope(closures, |_| None)
    }

    pub fn startup_snapshot_materialize_source_closure_group_with_scope<F>(
        &mut self,
        closures: &[StartupSnapshotSourceClosure],
        mut resolve_scope: F,
    ) -> Result<Vec<Value>, StartupSnapshotSourceClosureRestoreError>
    where
        F: FnMut(&StartupSnapshotSourceClassScopeBinding) -> Option<Value>,
    {
        let Some(first) = closures.first() else {
            return Ok(Vec::new());
        };
        if !self.startup_snapshot_quiescence_blockers().is_empty() {
            return Err(StartupSnapshotSourceClosureRestoreError::NotQuiescent(
                self.startup_snapshot_quiescence_blockers(),
            ));
        }
        validate_startup_snapshot_source_closure(first)
            .map_err(StartupSnapshotSourceClosureRestoreError::InvalidClosure)?;
        if closures.iter().any(|closure| {
            validate_startup_snapshot_source_closure(closure).is_err()
                || closure.capture_names != first.capture_names
                || closure.captures != first.captures
                || closure.scope_bindings != first.scope_bindings
        }) {
            return Err(StartupSnapshotSourceClosureRestoreError::GroupMismatch);
        }
        let scope_values = first
            .scope_bindings
            .iter()
            .map(|binding| {
                resolve_scope(binding)
                    .map(|value| (binding.binding_name.as_str(), value))
                    .ok_or(StartupSnapshotSourceClosureRestoreError::MissingScopeBinding)
            })
            .collect::<Result<HashMap<_, _>, _>>()?;
        const PREFIX: &str = "__cruft_startup_snapshot_group_capture_";
        const RESULT: &str = "__cruft_startup_snapshot_materialized_group";
        let global = self
            .active_global_binding_object()
            .ok_or(StartupSnapshotSourceClosureRestoreError::StagingCollision)?;
        let keys = (0..first.capture_names.len())
            .map(|index| format!("{PREFIX}{index}"))
            .collect::<Vec<_>>();
        if self.obj(global).has_own_str(RESULT)
            || keys.iter().any(|key| self.obj(global).has_own_str(key))
        {
            return Err(StartupSnapshotSourceClosureRestoreError::StagingCollision);
        }
        let tuple = self
            .startup_snapshot_restore_ordinary_graph(&first.captures)
            .map_err(StartupSnapshotSourceClosureRestoreError::Restore)?;
        let Value::Object(tuple) = tuple else {
            return Err(StartupSnapshotSourceClosureRestoreError::GroupMismatch);
        };
        for (index, key) in keys.iter().enumerate() {
            let value = scope_values
                .get(first.capture_names[index].as_str())
                .cloned()
                .unwrap_or_else(|| self.object_get(tuple, &index.to_string()));
            self.define_global_property(key, value);
        }
        self.define_global_property(RESULT, Value::Undefined);
        let declarations = first
            .capture_names
            .iter()
            .zip(&keys)
            .map(|(name, key)| format!("let {name} = globalThis.{key};"))
            .collect::<String>();
        let sources = closures
            .iter()
            .map(|closure| closure.source.as_str())
            .collect::<String>();
        let names = closures
            .iter()
            .map(|closure| closure.display_name.as_str())
            .collect::<Vec<_>>()
            .join(",");

        let direct_expressions = if first.capture_names.is_empty() {
            closures
                .iter()
                .map(|closure| {
                    startup_snapshot_zero_capture_source_expression(
                        &closure.source,
                        &closure.display_name,
                    )
                })
                .collect::<Option<Vec<_>>>()
        } else {
            None
        };
        let wrapper = if let Some(expressions) = direct_expressions {
            format!("globalThis.{RESULT} = [{}];", expressions.join(","))
        } else {
            format!(
                "globalThis.{RESULT} = (function() {{{declarations}{sources}return [{names}];}})();"
            )
        };
        let execution = self.run_script(&wrapper, "file:///startup-snapshot-materialize-group.js");
        let values = if execution.is_err() {
            Err(StartupSnapshotSourceClosureRestoreError::Execution)
        } else {
            let result = self.object_get(global, RESULT);
            let Value::Object(array) = result else {
                return Err(StartupSnapshotSourceClosureRestoreError::MissingMaterializedClosure);
            };
            let values = (0..closures.len())
                .map(|index| self.object_get(array, &index.to_string()))
                .collect::<Vec<_>>();
            if values.iter().all(|value| self.is_callable(value)) {
                Ok(values)
            } else {
                Err(StartupSnapshotSourceClosureRestoreError::InvalidMaterializedClosure)
            }
        };
        let mut cleaned = true;
        for key in &keys {
            cleaned &= matches!(
                self.delete_own_via(
                    &Value::Object(global),
                    &Value::String(Rc::new(JsString::from(key.as_str())))
                ),
                Ok(Value::Boolean(true))
            );
        }
        cleaned &= matches!(
            self.delete_own_via(
                &Value::Object(global),
                &Value::String(Rc::new(JsString::from(RESULT)))
            ),
            Ok(Value::Boolean(true))
        );
        if !cleaned {
            return Err(StartupSnapshotSourceClosureRestoreError::StagingCleanup);
        }
        values
    }

    pub fn startup_snapshot_materialize_source_closure_with_scope<F>(
        &mut self,
        closure: &StartupSnapshotSourceClosure,
        mut resolve_scope: F,
    ) -> Result<Value, StartupSnapshotSourceClosureRestoreError>
    where
        F: FnMut(&StartupSnapshotSourceClassScopeBinding) -> Option<Value>,
    {
        let blockers = self.startup_snapshot_quiescence_blockers();
        if !blockers.is_empty() {
            return Err(StartupSnapshotSourceClosureRestoreError::NotQuiescent(
                blockers,
            ));
        }
        validate_startup_snapshot_source_closure(closure)
            .map_err(StartupSnapshotSourceClosureRestoreError::InvalidClosure)?;
        let scope_values = closure
            .scope_bindings
            .iter()
            .map(|binding| {
                resolve_scope(binding)
                    .map(|value| (binding.binding_name.as_str(), value))
                    .ok_or(StartupSnapshotSourceClosureRestoreError::MissingScopeBinding)
            })
            .collect::<Result<HashMap<_, _>, _>>()?;

        const CAPTURE_PREFIX: &str = "__cruft_startup_snapshot_capture_";
        const RESULT_KEY: &str = "__cruft_startup_snapshot_materialized_closure";
        let global = self
            .active_global_binding_object()
            .ok_or(StartupSnapshotSourceClosureRestoreError::StagingCollision)?;
        let capture_keys = (0..closure.capture_names.len())
            .map(|index| format!("{CAPTURE_PREFIX}{index}"))
            .collect::<Vec<_>>();
        if self.obj(global).has_own_str(RESULT_KEY)
            || capture_keys
                .iter()
                .any(|key| self.obj(global).has_own_str(key))
        {
            return Err(StartupSnapshotSourceClosureRestoreError::StagingCollision);
        }

        let tuple = self
            .startup_snapshot_restore_ordinary_graph(&closure.captures)
            .map_err(StartupSnapshotSourceClosureRestoreError::Restore)?;
        let Value::Object(tuple) = tuple else {
            return Err(StartupSnapshotSourceClosureRestoreError::InvalidClosure(
                StartupSnapshotSourceClosureCodecError::InvalidCaptureGraph,
            ));
        };
        let capture_values = closure
            .capture_names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                scope_values
                    .get(name.as_str())
                    .cloned()
                    .unwrap_or_else(|| self.object_get(tuple, &index.to_string()))
            })
            .collect::<Vec<_>>();
        for (key, value) in capture_keys.iter().zip(capture_values) {
            self.define_global_property(key, value);
        }
        self.define_global_property(RESULT_KEY, Value::Undefined);

        let capture_declarations = closure
            .capture_names
            .iter()
            .zip(capture_keys.iter())
            .map(|(name, key)| format!("let {name} = globalThis.{key};"))
            .collect::<String>();
        let direct_expression = startup_snapshot_direct_source_expression(closure);
        let wrapper = if let Some(expression) = &direct_expression {
            format!("globalThis.{RESULT_KEY} = {expression};")
        } else {
            format!(
                "globalThis.{RESULT_KEY} = (function() {{{capture_declarations}{}return {};}})();",
                closure.source, closure.display_name
            )
        };
        let execution = self.run_script(&wrapper, "file:///startup-snapshot-materialize.js");
        let materialized = if execution.is_err() {
            Err(StartupSnapshotSourceClosureRestoreError::Execution)
        } else {
            match self.object_get(global, RESULT_KEY) {
                Value::Object(id) => match &self.obj(id).internal_kind {
                    InternalKind::Closure(materialized)
                        if materialized.proto.proto_result().is_ok_and(|proto| {
                            proto.display_name == closure.display_name
                                || (direct_expression.is_some()
                                    && materialized.is_arrow
                                    && closure.source.starts_with(&format!(
                                        "const {} = (",
                                        closure.display_name
                                    )))
                                || (direct_expression.is_some()
                                    && !materialized.is_arrow
                                    && proto.display_name.is_empty()
                                    && startup_snapshot_is_synthetic_anonymous_callback(closure))
                        }) =>
                    {
                        Ok(Value::Object(id))
                    }
                    _ => Err(StartupSnapshotSourceClosureRestoreError::InvalidMaterializedClosure),
                },
                _ => Err(StartupSnapshotSourceClosureRestoreError::MissingMaterializedClosure),
            }
        };

        let mut cleaned = true;
        for key in &capture_keys {
            let key = Value::String(Rc::new(JsString::from(key.as_str())));
            cleaned &= matches!(
                self.delete_own_via(&Value::Object(global), &key),
                Ok(Value::Boolean(true))
            );
        }
        let result_key = Value::String(Rc::new(JsString::from(RESULT_KEY)));
        cleaned &= matches!(
            self.delete_own_via(&Value::Object(global), &result_key),
            Ok(Value::Boolean(true))
        );
        if !cleaned {
            return Err(StartupSnapshotSourceClosureRestoreError::StagingCleanup);
        }
        materialized
    }

    pub fn startup_snapshot_capture_source_closure_artifact(
        &self,
        value: &Value,
        runtime_fingerprint: u64,
        max_frame_len: usize,
        max_captures: usize,
        max_nodes: usize,
        max_properties: usize,
        max_elements: usize,
        max_string_len: usize,
    ) -> Result<Vec<u8>, StartupSnapshotSourceClosureCaptureArtifactError> {
        let blockers = self.startup_snapshot_quiescence_blockers();
        if !blockers.is_empty() {
            return Err(StartupSnapshotSourceClosureCaptureArtifactError::NotQuiescent(blockers));
        }
        let closure = self
            .startup_snapshot_capture_source_closure(value)
            .map_err(StartupSnapshotSourceClosureCaptureArtifactError::Capture)?;
        build_startup_snapshot_source_closure_artifact(
            &closure,
            runtime_fingerprint,
            max_frame_len,
            max_captures,
            max_nodes,
            max_properties,
            max_elements,
            max_string_len,
        )
        .map_err(StartupSnapshotSourceClosureCaptureArtifactError::Artifact)
    }

    pub fn startup_snapshot_restore_source_closure_artifact(
        &mut self,
        artifact: &[u8],
        runtime_fingerprint: u64,
        max_frame_len: usize,
        max_captures: usize,
        max_nodes: usize,
        max_properties: usize,
        max_elements: usize,
        max_string_len: usize,
    ) -> Result<Value, StartupSnapshotSourceClosureRestoreArtifactError> {
        let blockers = self.startup_snapshot_quiescence_blockers();
        if !blockers.is_empty() {
            return Err(StartupSnapshotSourceClosureRestoreArtifactError::NotQuiescent(blockers));
        }
        let closure = decode_startup_snapshot_source_closure_artifact(
            artifact,
            runtime_fingerprint,
            max_frame_len,
            max_captures,
            max_nodes,
            max_properties,
            max_elements,
            max_string_len,
        )
        .map_err(StartupSnapshotSourceClosureRestoreArtifactError::Artifact)?;
        self.startup_snapshot_materialize_source_closure(&closure)
            .map_err(StartupSnapshotSourceClosureRestoreArtifactError::Restore)
    }

    pub fn startup_snapshot_capture_unified_root_primitive_graph(
        &self,
        roots: &[(String, Value)],
    ) -> Result<
        StartupSnapshotUnifiedRootValueGraph,
        StartupSnapshotUnifiedRootValueGraphCaptureError,
    > {
        let blockers = self.startup_snapshot_quiescence_blockers();
        if !blockers.is_empty() {
            return Err(StartupSnapshotUnifiedRootValueGraphCaptureError::NotQuiescent(blockers));
        }
        let mut names = HashSet::with_capacity(roots.len());
        let mut bindings = Vec::with_capacity(roots.len());
        for (name, value) in roots {
            if name.is_empty() {
                return Err(StartupSnapshotUnifiedRootValueGraphCaptureError::EmptyRootName);
            }
            if !names.insert(name.as_str()) {
                return Err(StartupSnapshotUnifiedRootValueGraphCaptureError::DuplicateRootName);
            }
            bindings.push(StartupSnapshotRootBinding {
                global_name: name.clone(),
                value: StartupSnapshotRootValue::Data(
                    self.startup_snapshot_data_value(value)
                        .map_err(StartupSnapshotUnifiedRootValueGraphCaptureError::Value)?,
                ),
            });
        }
        Ok(StartupSnapshotUnifiedRootValueGraph {
            roots: bindings,
            ordinary_nodes: Vec::new(),
            closures: Vec::new(),
            cells: Vec::new(),
            regexps: Vec::new(),
            perf_observers: Vec::new(),
            weak_refs: Vec::new(),
        })
    }

    pub fn startup_snapshot_capture_unified_root_ordinary_graph(
        &self,
        roots: &[(String, Value)],
    ) -> Result<
        StartupSnapshotUnifiedRootValueGraph,
        StartupSnapshotUnifiedRootValueGraphCaptureError,
    > {
        self.startup_snapshot_capture_unified_root_graph_with_scope(roots, |_, _| None)
    }

    pub fn startup_snapshot_capture_unified_root_graph_with_scope<F>(
        &self,
        roots: &[(String, Value)],
        resolve_scope: F,
    ) -> Result<
        StartupSnapshotUnifiedRootValueGraph,
        StartupSnapshotUnifiedRootValueGraphCaptureError,
    >
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
    {
        self.startup_snapshot_capture_unified_root_graph_with_scope_impl(
            roots,
            resolve_scope,
            |_| None,
            false,
            false,
        )
    }

    pub fn startup_snapshot_capture_unified_root_graph_with_registered_weak_refs<F>(
        &self,
        roots: &[(String, Value)],
        resolve_scope: F,
    ) -> Result<
        StartupSnapshotUnifiedRootValueGraph,
        StartupSnapshotUnifiedRootValueGraphCaptureError,
    >
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
    {
        self.startup_snapshot_capture_unified_root_graph_with_scope_impl(
            roots,
            resolve_scope,
            |_| None,
            true,
            false,
        )
    }

    pub fn startup_snapshot_capture_unified_root_graph_with_registered_weak_refs_and_bootstrap_exports<
        F,
        G,
    >(
        &self,
        roots: &[(String, Value)],
        resolve_scope: F,
        resolve_bootstrap_export: G,
    ) -> Result<
        StartupSnapshotUnifiedRootValueGraph,
        StartupSnapshotUnifiedRootValueGraphCaptureError,
    >
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
        G: FnMut(&Value) -> Option<(String, String)>,
    {
        self.startup_snapshot_capture_unified_root_graph_with_scope_impl(
            roots,
            resolve_scope,
            resolve_bootstrap_export,
            true,
            false,
        )
    }

    pub fn startup_snapshot_capture_unified_root_graph_with_complete_registered_weak_refs<F>(
        &self,
        roots: &[(String, Value)],
        resolve_scope: F,
    ) -> Result<
        StartupSnapshotUnifiedRootValueGraph,
        StartupSnapshotUnifiedRootValueGraphCaptureError,
    >
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
    {
        self.startup_snapshot_capture_unified_root_graph_with_scope_impl(
            roots,
            resolve_scope,
            |_| None,
            true,
            true,
        )
    }

    pub fn startup_snapshot_capture_unified_root_graph_with_complete_registered_weak_refs_and_bootstrap_exports<
        F,
        G,
    >(
        &self,
        roots: &[(String, Value)],
        resolve_scope: F,
        resolve_bootstrap_export: G,
    ) -> Result<
        StartupSnapshotUnifiedRootValueGraph,
        StartupSnapshotUnifiedRootValueGraphCaptureError,
    >
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
        G: FnMut(&Value) -> Option<(String, String)>,
    {
        self.startup_snapshot_capture_unified_root_graph_with_scope_impl(
            roots,
            resolve_scope,
            resolve_bootstrap_export,
            true,
            true,
        )
    }

    fn startup_snapshot_capture_unified_root_graph_with_scope_impl<F, G>(
        &self,
        roots: &[(String, Value)],
        mut resolve_scope: F,
        mut resolve_bootstrap_export: G,
        admit_registered_weak_refs: bool,
        require_registered_weak_ref_coverage: bool,
    ) -> Result<
        StartupSnapshotUnifiedRootValueGraph,
        StartupSnapshotUnifiedRootValueGraphCaptureError,
    >
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
        G: FnMut(&Value) -> Option<(String, String)>,
    {
        let mut blockers = self.startup_snapshot_quiescence_blockers();
        if admit_registered_weak_refs
            && !self.has_weak_collections
            && self.startup_snapshot_registered_weak_refs_are_well_formed()
        {
            blockers.retain(|blocker| *blocker != StartupSnapshotQuiescenceBlocker::WeakState);
        }
        if !blockers.is_empty() {
            return Err(StartupSnapshotUnifiedRootValueGraphCaptureError::NotQuiescent(blockers));
        }
        let mut names = HashSet::with_capacity(roots.len());
        let mut object_ids = HashMap::new();
        let mut objects = Vec::new();
        let mut closure_ids = HashMap::new();
        let mut cell_ids = HashMap::new();
        let mut closures = Vec::new();
        let mut cells = Vec::new();
        let mut regexp_ids: HashMap<crate::value::ObjectRef, usize> = HashMap::new();
        let mut regexps = Vec::new();
        let mut bindings = Vec::with_capacity(roots.len());
        for (name, value) in roots {
            if name.is_empty() {
                return Err(StartupSnapshotUnifiedRootValueGraphCaptureError::EmptyRootName);
            }
            if !names.insert(name.as_str()) {
                return Err(StartupSnapshotUnifiedRootValueGraphCaptureError::DuplicateRootName);
            }
            let value = self
                .capture_unified_root_value(
                    value,
                    &mut object_ids,
                    &mut objects,
                    &mut closure_ids,
                    &mut cell_ids,
                    &mut closures,
                    &mut cells,
                    &mut regexp_ids,
                    &mut regexps,
                    &mut resolve_scope,
                    &mut resolve_bootstrap_export,
                )
                .map_err(|error| {
                    if matches!(std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(), Ok("1")) {
                        eprintln!("CRUFT_STARTUP_SNAPSHOT_TRACE rejection=unified_root.root name={name} detail={error:?}");
                    }
                    StartupSnapshotUnifiedRootValueGraphCaptureError::Value(
                        StartupSnapshotValueRejection::Object,
                    )
                })?;
            bindings.push(StartupSnapshotRootBinding {
                global_name: name.clone(),
                value,
            });
        }
        let mut perf_observers = Vec::new();
        let mut captured_objects = object_ids
            .iter()
            .map(|(object, index)| (*object, *index))
            .collect::<Vec<_>>();
        captured_objects.sort_by_key(|(_, index)| *index);
        for (object, ordinary_node) in captured_objects {
            let Value::Object(callback) = self.object_get(object, "__perf_callback") else {
                continue;
            };
            let Value::String(types) = self.object_get(object, "__perf_observe_types") else {
                continue;
            };
            if !self.is_callable(&Value::Object(callback))
                || matches!(
                    self.object_get(object, "__perf_delivery_queued"),
                    Value::Boolean(true)
                )
                || !matches!(
                    self.object_get(object, "__perf_pending_records"),
                    Value::Undefined
                )
            {
                continue;
            }
            let mut entry_types = types
                .as_str()
                .split(',')
                .filter(|entry_type| !entry_type.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>();
            entry_types.sort();
            entry_types.dedup();
            if entry_types.is_empty() {
                continue;
            }
            let callback_closure = self
                .capture_unified_root_closure_member(
                    &Value::Object(callback),
                    &mut object_ids,
                    &mut objects,
                    &mut closure_ids,
                    &mut cell_ids,
                    &mut closures,
                    &mut cells,
                    &mut regexp_ids,
                    &mut regexps,
                    &mut resolve_scope,
                    &mut resolve_bootstrap_export,
                )
                .map_err(|_| {
                    StartupSnapshotUnifiedRootValueGraphCaptureError::Value(
                        StartupSnapshotValueRejection::Object,
                    )
                })?;
            perf_observers.push(StartupSnapshotPerfObserverValue {
                ordinary_node,
                callback_closure,
                entry_types,
            });
        }
        let mut weak_refs = Vec::new();
        for weak_ref in &self.weak_ref_objects {
            let Some(&ordinary_node) = object_ids.get(weak_ref) else {
                continue;
            };
            let Value::Object(target) = self.object_get(*weak_ref, "__weakref_target") else {
                return Err(StartupSnapshotUnifiedRootValueGraphCaptureError::Value(
                    StartupSnapshotValueRejection::Object,
                ));
            };
            let Some(&target_node) = object_ids.get(&target) else {
                return Err(StartupSnapshotUnifiedRootValueGraphCaptureError::Value(
                    StartupSnapshotValueRejection::Object,
                ));
            };
            let internal_facade = self.global_object.is_some_and(|global| {
                matches!(
                    self.object_get(global, "__cruft_internal_weak_reference_proto"),
                    Value::Object(prototype) if self.obj(*weak_ref).proto == Some(prototype)
                )
            });
            weak_refs.push(StartupSnapshotWeakRefValue {
                ordinary_node,
                target_node,
                internal_facade,
            });
        }
        let graph = StartupSnapshotUnifiedRootValueGraph {
            roots: bindings,
            ordinary_nodes: objects,
            closures,
            cells,
            regexps,
            perf_observers,
            weak_refs,
        };
        if require_registered_weak_ref_coverage
            && graph.weak_refs.len() != self.weak_ref_objects.len()
        {
            return Err(StartupSnapshotUnifiedRootValueGraphCaptureError::Value(
                StartupSnapshotValueRejection::Object,
            ));
        }
        let has_unbound_net_server = graph.ordinary_nodes.iter().any(|object| {
            object.properties.iter().any(|property| {
                property.key == STARTUP_SNAPSHOT_UNBOUND_NET_SERVER_MARKER
                    && matches!(
                        property.value,
                        StartupSnapshotRootValue::Data(StartupSnapshotDataValue::Boolean(true))
                    )
            })
        });
        if !has_unbound_net_server && graph.closures.iter().any(|closure| {
            closure.properties.iter().any(|property| {
                matches!(property, StartupSnapshotUnifiedRootClosureProperty::Data(property) if property.key == "prototype")
            })
        }) {
            let mut fresh = Runtime::new();
            fresh
                .startup_snapshot_materialize_unified_root_graph(&graph)
                .map_err(|_| StartupSnapshotUnifiedRootValueGraphCaptureError::Value(
                    StartupSnapshotValueRejection::Object,
                ))?;
        }
        Ok(graph)
    }

    pub fn startup_snapshot_materialize_unified_root_graph(
        &mut self,
        graph: &StartupSnapshotUnifiedRootValueGraph,
    ) -> Result<Vec<(String, Value)>, StartupSnapshotUnifiedRootRestoreError> {
        self.startup_snapshot_materialize_unified_root_graph_with_scope(graph, |_| None)
    }

    pub fn startup_snapshot_materialize_unified_root_graph_with_scope<F>(
        &mut self,
        graph: &StartupSnapshotUnifiedRootValueGraph,
        resolve_scope: F,
    ) -> Result<Vec<(String, Value)>, StartupSnapshotUnifiedRootRestoreError>
    where
        F: FnMut(&StartupSnapshotSourceClassScopeBindingKind) -> Option<Value>,
    {
        self.startup_snapshot_materialize_unified_root_graph_with_scope_impl(
            graph,
            resolve_scope,
            |_, _| None,
            false,
        )
    }

    pub fn startup_snapshot_materialize_unified_root_graph_with_registered_weak_refs<F>(
        &mut self,
        graph: &StartupSnapshotUnifiedRootValueGraph,
        resolve_scope: F,
    ) -> Result<Vec<(String, Value)>, StartupSnapshotUnifiedRootRestoreError>
    where
        F: FnMut(&StartupSnapshotSourceClassScopeBindingKind) -> Option<Value>,
    {
        self.startup_snapshot_materialize_unified_root_graph_with_scope_impl(
            graph,
            resolve_scope,
            |_, _| None,
            true,
        )
    }

    pub fn startup_snapshot_materialize_unified_root_graph_with_registered_weak_refs_and_bootstrap_exports<
        F,
        G,
    >(
        &mut self,
        graph: &StartupSnapshotUnifiedRootValueGraph,
        resolve_scope: F,
        resolve_bootstrap_export: G,
    ) -> Result<Vec<(String, Value)>, StartupSnapshotUnifiedRootRestoreError>
    where
        F: FnMut(&StartupSnapshotSourceClassScopeBindingKind) -> Option<Value>,
        G: FnMut(&str, &str) -> Option<Value>,
    {
        self.startup_snapshot_materialize_unified_root_graph_with_scope_impl(
            graph,
            resolve_scope,
            resolve_bootstrap_export,
            true,
        )
    }

    fn startup_snapshot_materialize_unified_root_graph_with_scope_impl<F, G>(
        &mut self,
        graph: &StartupSnapshotUnifiedRootValueGraph,
        mut resolve_scope: F,
        mut resolve_bootstrap_export: G,
        admit_registered_weak_refs: bool,
    ) -> Result<Vec<(String, Value)>, StartupSnapshotUnifiedRootRestoreError>
    where
        F: FnMut(&StartupSnapshotSourceClassScopeBindingKind) -> Option<Value>,
        G: FnMut(&str, &str) -> Option<Value>,
    {
        let trace_enabled = matches!(
            std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
            Ok("1")
        );
        let mut phase_start = Instant::now();
        macro_rules! trace_phase {
            ($phase:literal) => {
                if trace_enabled {
                    eprintln!(
                        "CRUFT_STARTUP_SNAPSHOT_TRACE phase={} elapsed_ns={}",
                        $phase,
                        phase_start.elapsed().as_nanos(),
                    );
                }
                phase_start = Instant::now();
            };
        }
        let mut blockers = self.startup_snapshot_quiescence_blockers();
        if admit_registered_weak_refs
            && !self.has_weak_collections
            && self.startup_snapshot_registered_weak_refs_are_well_formed()
        {
            blockers.retain(|blocker| *blocker != StartupSnapshotQuiescenceBlocker::WeakState);
        }
        if !blockers.is_empty() {
            return Err(StartupSnapshotUnifiedRootRestoreError::NotQuiescent(
                blockers,
            ));
        }
        validate_startup_snapshot_unified_root_value_graph(graph)
            .map_err(StartupSnapshotUnifiedRootRestoreError::InvalidGraph)?;
        let scoped_values = graph
            .cells
            .iter()
            .map(|cell| match cell {
                StartupSnapshotRootValue::Scope(kind) => resolve_scope(kind)
                    .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch)
                    .map(Some),
                StartupSnapshotRootValue::BootstrapExport { .. } => Ok(None),
                _ => Ok(None),
            })
            .collect::<Result<Vec<_>, _>>()?;

        let mut bootstrap_export_values = HashMap::new();
        for value in graph
            .cells
            .iter()
            .chain(graph.roots.iter().map(|root| &root.value))
        {
            let StartupSnapshotRootValue::BootstrapExport {
                module_name,
                export_name,
            } = value
            else {
                continue;
            };
            let key = (module_name.clone(), export_name.clone());
            if !bootstrap_export_values.contains_key(&key) {
                let value = resolve_bootstrap_export(module_name, export_name)
                    .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch)?;
                bootstrap_export_values.insert(key, value);
            }
        }
        let bootstrap_export_roots = bootstrap_export_values
            .values()
            .cloned()
            .collect::<Vec<_>>();
        let _bootstrap_export_roots = self.push_temporary_value_roots(&bootstrap_export_roots);
        let mut ordinary_graph =
            startup_snapshot_project_unified_root_ordinary_tuple_with_closure_placeholders(graph)
                .map_err(StartupSnapshotUnifiedRootRestoreError::Projection)?;
        let mut cells = Vec::with_capacity(graph.cells.len());
        for cell in &graph.cells {
            match cell {
                StartupSnapshotRootValue::Data(value) => {
                    let slot = ordinary_graph.objects[0].dense_elements.len();
                    ordinary_graph.objects[0]
                        .dense_elements
                        .push(StartupSnapshotImageValue::Data(value.clone()));
                    cells.push(StartupSnapshotClosureCellGroupCell::Ordinary(slot));
                }
                StartupSnapshotRootValue::OrdinaryNode(index) => {
                    cells.push(StartupSnapshotClosureCellGroupCell::Ordinary(*index))
                }
                StartupSnapshotRootValue::Closure(index) => {
                    cells.push(StartupSnapshotClosureCellGroupCell::Closure(*index))
                }
                StartupSnapshotRootValue::RegExpNode(_) => {
                    let slot = ordinary_graph.objects[0].dense_elements.len();
                    ordinary_graph.objects[0]
                        .dense_elements
                        .push(StartupSnapshotImageValue::Data(
                            StartupSnapshotDataValue::Undefined,
                        ));
                    cells.push(StartupSnapshotClosureCellGroupCell::Ordinary(slot));
                }
                StartupSnapshotRootValue::Scope(_) => {
                    let slot = ordinary_graph.objects[0].dense_elements.len();
                    ordinary_graph.objects[0]
                        .dense_elements
                        .push(StartupSnapshotImageValue::Data(
                            StartupSnapshotDataValue::Undefined,
                        ));
                    cells.push(StartupSnapshotClosureCellGroupCell::Ordinary(slot));
                }
                StartupSnapshotRootValue::BootstrapExport { .. } => {
                    let slot = ordinary_graph.objects[0].dense_elements.len();
                    ordinary_graph.objects[0]
                        .dense_elements
                        .push(StartupSnapshotImageValue::Data(
                            StartupSnapshotDataValue::Undefined,
                        ));
                    cells.push(StartupSnapshotClosureCellGroupCell::Ordinary(slot));
                }
            }
        }
        let tuple = self
            .startup_snapshot_restore_ordinary_graph_with_scope(&ordinary_graph, |binding| {
                resolve_scope(&binding.kind)
            })
            .map_err(|error| {
                StartupSnapshotUnifiedRootRestoreError::Restore(
                    StartupSnapshotSourceClosureRestoreError::Restore(error),
                )
            })?;
        let Value::Object(tuple) = tuple else {
            return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
        };
        trace_phase!("restore.unified_root.ordinary_graph");

        let _tuple_root = self.push_temporary_value_roots(&[Value::Object(tuple)]);

        for weak_ref in &graph.weak_refs {
            let Value::Object(target) = self.object_get(tuple, &weak_ref.target_node.to_string())
            else {
                return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
            };
            let constructor = self.global_get("WeakRef");
            let Value::Object(instance) = self
                .construct(constructor, vec![Value::Object(target)])
                .map_err(|_| StartupSnapshotUnifiedRootRestoreError::RootMismatch)?
            else {
                return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
            };
            if weak_ref.internal_facade {
                let Some(global) = self.global_object else {
                    return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
                };
                let Value::Object(prototype) =
                    self.object_get(global, "__cruft_internal_weak_reference_proto")
                else {
                    return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
                };
                self.ordinary_set_prototype_of(instance, Some(prototype))
                    .map_err(|_| StartupSnapshotUnifiedRootRestoreError::RootMismatch)?;
            }
            self.object_set(
                tuple,
                weak_ref.ordinary_node.to_string(),
                Value::Object(instance),
            );
        }

        for (index, object) in graph.ordinary_nodes.iter().enumerate() {
            let is_unbound_net_server = object.properties.iter().any(|property| {
                property.key == STARTUP_SNAPSHOT_UNBOUND_NET_SERVER_MARKER
                    && matches!(
                        property.value,
                        StartupSnapshotRootValue::Data(StartupSnapshotDataValue::Boolean(true))
                    )
            });
            if !is_unbound_net_server {
                continue;
            }
            let constructor = match self.global_get("__cruft_net_server_proto") {
                Value::Object(prototype) => self.object_get(prototype, "constructor"),
                _ => match self.global_get("net") {
                    Value::Object(net) => self.object_get(net, "Server"),
                    _ => Value::Undefined,
                },
            };
            let constructed = self.call_function(constructor, Value::Undefined, Vec::new());
            let constructed = match constructed {
                Ok(value) => value,
                Err(error) => {
                    if matches!(
                        std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                        Ok("1")
                    ) {
                        eprintln!("CRUFT_STARTUP_SNAPSHOT_TRACE restore.unbound_net_server constructor_error={error:?}");
                    }
                    return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
                }
            };
            let Value::Object(server) = constructed else {
                if matches!(
                    std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                    Ok("1")
                ) {
                    eprintln!("CRUFT_STARTUP_SNAPSHOT_TRACE restore.unbound_net_server non_object_constructor_result");
                }
                return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
            };
            let placeholder = self.object_get(tuple, &index.to_string());
            let Value::Object(placeholder) = placeholder else {
                return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
            };
            for property in &object.properties {
                if property.key == STARTUP_SNAPSHOT_UNBOUND_NET_SERVER_MARKER
                    || matches!(
                        property.value,
                        StartupSnapshotRootValue::Closure(_)
                            | StartupSnapshotRootValue::RegExpNode(_)
                    )
                {
                    continue;
                }
                self.define_data_property_attrs(
                    server,
                    &property.key,
                    self.object_get(placeholder, &property.key),
                    property.writable,
                    property.enumerable,
                    property.configurable,
                );
            }
            self.object_set(tuple, index.to_string(), Value::Object(server));
        }
        for (index, object) in graph.ordinary_nodes.iter().enumerate() {
            let is_fixed_uint8_array = object.properties.iter().any(|property| {
                property.key == STARTUP_SNAPSHOT_FIXED_UINT8_ARRAY_MARKER
                    && matches!(
                        property.value,
                        StartupSnapshotRootValue::Data(StartupSnapshotDataValue::Boolean(true))
                    )
            });
            if !is_fixed_uint8_array {
                continue;
            }
            let bytes = object
                .buffer_bytes
                .as_ref()
                .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch)?;
            let constructor = self.global_get("Uint8Array");
            let Value::Object(array) = self
                .construct(constructor, vec![Value::Number(bytes.len() as f64)])
                .map_err(|_| StartupSnapshotUnifiedRootRestoreError::RootMismatch)?
            else {
                return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
            };
            for (offset, byte) in bytes.iter().copied().enumerate() {
                self.typed_array_set_index_checked(array, offset, Value::Number(byte as f64))
                    .map_err(|_| StartupSnapshotUnifiedRootRestoreError::RootMismatch)?;
            }
            self.object_set(tuple, index.to_string(), Value::Object(array));
        }
        let mut regexps = Vec::with_capacity(graph.regexps.len());
        let mut regexp_roots = Vec::with_capacity(graph.regexps.len());
        for regexp in &graph.regexps {
            let id = crate::regexp::new_regexp(self, &regexp.source, &regexp.flags)
                .map_err(|_| StartupSnapshotUnifiedRootRestoreError::RootMismatch)?;
            let root = self.push_temporary_value_roots(&[Value::Object(id)]);
            self.object_set(
                id,
                "lastIndex".into(),
                Value::Number(regexp.last_index as f64),
            );
            regexps.push(Value::Object(id));
            regexp_roots.push(root);
        }
        let _regexp_roots = regexp_roots;
        let closure_group = StartupSnapshotClosureCellGroup {
            ordinary_graph: ordinary_graph.clone(),
            closures: graph.closures.clone(),
            cells,
            root_closure: 0,
        };
        let values = if closure_group.closures.is_empty() {
            Vec::new()
        } else {
            self.startup_snapshot_compile_closure_cell_group_against_tuple(&closure_group, tuple)
                .map_err(StartupSnapshotUnifiedRootRestoreError::Restore)?
        };
        trace_phase!("restore.unified_root.closure_compile");
        for observer in &graph.perf_observers {
            let callback = values
                .get(observer.callback_closure)
                .cloned()
                .filter(|value| self.is_callable(value))
                .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch)?;
            let constructor = self.global_get("PerformanceObserver");
            let Value::Object(instance) = self
                .call_function(constructor, Value::Undefined, vec![callback])
                .map_err(|_| StartupSnapshotUnifiedRootRestoreError::RootMismatch)?
            else {
                return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
            };
            let entry_types = self.alloc_object(Object::new_array());
            for (index, entry_type) in observer.entry_types.iter().enumerate() {
                self.object_set(
                    entry_types,
                    index.to_string(),
                    Value::String(Rc::new(crate::value::JsString::from(entry_type.clone()))),
                );
            }
            self.object_set(
                entry_types,
                "length".into(),
                Value::Number(observer.entry_types.len() as f64),
            );
            let options = self.alloc_object(Object::new_ordinary());
            self.object_set(options, "entryTypes".into(), Value::Object(entry_types));
            let observe = self.object_get(instance, "observe");
            self.call_function(
                observe,
                Value::Object(instance),
                vec![Value::Object(options)],
            )
            .map_err(|_| StartupSnapshotUnifiedRootRestoreError::RootMismatch)?;
            self.object_set(
                tuple,
                observer.ordinary_node.to_string(),
                Value::Object(instance),
            );
        }
        let target_cells = graph
            .cells
            .iter()
            .zip(&closure_group.cells)
            .enumerate()
            .map(
                |(cell_index, (image_cell, group_cell))| match (image_cell, group_cell) {
                    (StartupSnapshotRootValue::Scope(_), _) => scoped_values[cell_index]
                        .clone()
                        .map(new_upvalue_cell)
                        .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch),
                    (
                        StartupSnapshotRootValue::BootstrapExport {
                            module_name,
                            export_name,
                        },
                        _,
                    ) => bootstrap_export_values
                        .get(&(module_name.clone(), export_name.clone()))
                        .cloned()
                        .map(new_upvalue_cell)
                        .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch),
                    (StartupSnapshotRootValue::RegExpNode(index), _) => regexps
                        .get(*index)
                        .cloned()
                        .map(new_upvalue_cell)
                        .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch),
                    (_, StartupSnapshotClosureCellGroupCell::Ordinary(index)) => {
                        Ok(new_upvalue_cell(self.object_get(tuple, &index.to_string())))
                    }
                    (_, StartupSnapshotClosureCellGroupCell::Closure(index)) => values
                        .get(*index)
                        .cloned()
                        .map(new_upvalue_cell)
                        .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch),
                },
            )
            .collect::<Result<Vec<_>, _>>()?;
        if !closure_group.closures.is_empty() {
            self.startup_snapshot_rebind_closure_cell_group_against_tuple(
                &closure_group,
                tuple,
                &values,
                Some(&target_cells),
            )
            .map_err(StartupSnapshotUnifiedRootRestoreError::Restore)?;
        }
        trace_phase!("restore.unified_root.closure_rebind");

        let mut materialized_roots = Vec::with_capacity(1 + values.len() + regexps.len());
        materialized_roots.push(Value::Object(tuple));
        materialized_roots.extend(values.iter().cloned());
        materialized_roots.extend(regexps.iter().cloned());
        let _materialized_roots = self.push_temporary_value_roots(&materialized_roots);
        for (index, closure) in graph.closures.iter().enumerate() {
            let Value::Object(target) = values
                .get(index)
                .cloned()
                .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch)?
            else {
                return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
            };
            for property in &closure.properties {
                match property {
                    StartupSnapshotUnifiedRootClosureProperty::Data(property) => {
                        if property.key == "prototype" {
                            continue;
                        }
                        let value = self.startup_snapshot_resolve_unified_root_value(
                            &property.value,
                            tuple,
                            &values,
                            &regexps,
                        )?;
                        self.define_data_property_attrs(
                            target,
                            &property.key,
                            value,
                            property.writable,
                            property.enumerable,
                            property.configurable,
                        );
                    }
                    StartupSnapshotUnifiedRootClosureProperty::Accessor {
                        key,
                        getter,
                        setter,
                        enumerable,
                        configurable,
                    } => {
                        let getter = getter
                            .as_ref()
                            .map(|value| {
                                self.startup_snapshot_resolve_unified_root_value(
                                    value, tuple, &values, &regexps,
                                )
                            })
                            .transpose()?;
                        let setter = setter
                            .as_ref()
                            .map(|value| {
                                self.startup_snapshot_resolve_unified_root_value(
                                    value, tuple, &values, &regexps,
                                )
                            })
                            .transpose()?;
                        if !getter.as_ref().is_none_or(|value| self.is_callable(value))
                            || !setter.as_ref().is_none_or(|value| self.is_callable(value))
                        {
                            return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
                        }
                        self.obj_mut(target).properties.insert(
                            PropertyKey::String(key.clone()),
                            PropertyDescriptor {
                                value: Value::Undefined,
                                writable: false,
                                enumerable: *enumerable,
                                configurable: *configurable,
                                getter,
                                setter,
                            },
                        );
                    }
                }
            }
        }
        for (index, object) in graph.ordinary_nodes.iter().enumerate() {
            let Value::Object(target) = self.object_get(tuple, &index.to_string()) else {
                return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
            };
            for property in &object.properties {
                if !matches!(
                    property.value,
                    StartupSnapshotRootValue::Closure(_) | StartupSnapshotRootValue::RegExpNode(_)
                ) {
                    continue;
                }
                let value = self.startup_snapshot_resolve_unified_root_value(
                    &property.value,
                    tuple,
                    &values,
                    &regexps,
                )?;
                self.define_data_property_attrs(
                    target,
                    &property.key,
                    value,
                    property.writable,
                    property.enumerable,
                    property.configurable,
                );
            }
            for (slot, value) in object.dense_elements.iter().enumerate() {
                if !matches!(
                    value,
                    StartupSnapshotRootValue::Closure(_) | StartupSnapshotRootValue::RegExpNode(_)
                ) {
                    continue;
                }
                let value = self
                    .startup_snapshot_resolve_unified_root_value(value, tuple, &values, &regexps)?;
                let Some(target_slot) = self.obj_mut(target).dense_elements.get_mut(slot) else {
                    return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
                };
                *target_slot = value;
            }
            if object.map_entries.iter().any(|entry| {
                matches!(
                    entry.key,
                    StartupSnapshotRootValue::Closure(_) | StartupSnapshotRootValue::RegExpNode(_)
                ) || matches!(
                    entry.value,
                    StartupSnapshotRootValue::Closure(_) | StartupSnapshotRootValue::RegExpNode(_)
                )
            }) {
                let clear = self.object_get(target, "clear");
                self.call_function(clear, Value::Object(target), vec![])
                    .map_err(|_| StartupSnapshotUnifiedRootRestoreError::RootMismatch)?;
                let set = self.object_get(target, "set");
                for entry in &object.map_entries {
                    let key = self.startup_snapshot_resolve_unified_root_value(
                        &entry.key, tuple, &values, &regexps,
                    )?;
                    let value = self.startup_snapshot_resolve_unified_root_value(
                        &entry.value,
                        tuple,
                        &values,
                        &regexps,
                    )?;
                    self.call_function(set.clone(), Value::Object(target), vec![key, value])
                        .map_err(|_| StartupSnapshotUnifiedRootRestoreError::RootMismatch)?;
                }
            }
            if object.set_entries.iter().any(|value| {
                matches!(
                    value,
                    StartupSnapshotRootValue::Closure(_) | StartupSnapshotRootValue::RegExpNode(_)
                )
            }) {
                let clear = self.object_get(target, "clear");
                self.call_function(clear, Value::Object(target), vec![])
                    .map_err(|_| StartupSnapshotUnifiedRootRestoreError::RootMismatch)?;
                let add = self.object_get(target, "add");
                for entry in &object.set_entries {
                    let value = self.startup_snapshot_resolve_unified_root_value(
                        entry, tuple, &values, &regexps,
                    )?;
                    self.call_function(add.clone(), Value::Object(target), vec![value])
                        .map_err(|_| StartupSnapshotUnifiedRootRestoreError::RootMismatch)?;
                }
            }
        }
        for (index, closure) in graph.closures.iter().enumerate() {
            let Value::Object(target) = values
                .get(index)
                .cloned()
                .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch)?
            else {
                return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
            };
            let Some(StartupSnapshotUnifiedRootClosureProperty::Data(source)) = closure
                .properties
                .iter()
                .find(|property| matches!(property, StartupSnapshotUnifiedRootClosureProperty::Data(property) if property.key == "prototype"))
            else {
                continue;
            };
            let StartupSnapshotRootValue::OrdinaryNode(source_index) = source.value else {
                return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
            };
            let Value::Object(prototype) = self.object_get(target, "prototype") else {
                return Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch);
            };
            let source_object = graph
                .ordinary_nodes
                .get(source_index)
                .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch)?;
            for property in &source_object.properties {
                if property.key == "constructor" {
                    continue;
                }
                let value = self.startup_snapshot_resolve_unified_root_value(
                    &property.value,
                    tuple,
                    &values,
                    &regexps,
                )?;
                self.define_data_property_attrs(
                    prototype,
                    &property.key,
                    value,
                    property.writable,
                    property.enumerable,
                    property.configurable,
                );
            }
        }
        let roots = graph
            .roots
            .iter()
            .map(|root| {
                let value = match &root.value {
                    StartupSnapshotRootValue::BootstrapExport {
                        module_name,
                        export_name,
                    } => bootstrap_export_values
                        .get(&(module_name.clone(), export_name.clone()))
                        .cloned()
                        .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch)?,
                    value => self.startup_snapshot_resolve_unified_root_value(
                        value, tuple, &values, &regexps,
                    )?,
                };
                Ok((root.global_name.clone(), value))
            })
            .collect();
        trace_phase!("restore.unified_root.publication");
        roots
    }

    fn startup_snapshot_resolve_unified_root_value(
        &self,
        value: &StartupSnapshotRootValue,
        tuple: ObjectRef,
        closures: &[Value],
        regexps: &[Value],
    ) -> Result<Value, StartupSnapshotUnifiedRootRestoreError> {
        match value {
            StartupSnapshotRootValue::Data(value) => self
                .startup_snapshot_restore_data_value(value)
                .map_err(|_| StartupSnapshotUnifiedRootRestoreError::RootMismatch),
            StartupSnapshotRootValue::OrdinaryNode(index) => {
                Ok(self.object_get(tuple, &index.to_string()))
            }
            StartupSnapshotRootValue::Closure(index) => closures
                .get(*index)
                .cloned()
                .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch),
            StartupSnapshotRootValue::RegExpNode(index) => regexps
                .get(*index)
                .cloned()
                .ok_or(StartupSnapshotUnifiedRootRestoreError::RootMismatch),
            StartupSnapshotRootValue::Scope(_)
            | StartupSnapshotRootValue::BootstrapExport { .. } => {
                Err(StartupSnapshotUnifiedRootRestoreError::RootMismatch)
            }
        }
    }

    pub fn startup_snapshot_publish_unified_root_graph(
        &mut self,
        graph: &StartupSnapshotUnifiedRootValueGraph,
    ) -> Result<(), StartupSnapshotUnifiedRootPublishError> {
        let roots = self
            .startup_snapshot_materialize_unified_root_graph(graph)
            .map_err(StartupSnapshotUnifiedRootPublishError::Restore)?;
        let global = self
            .active_global_binding_object()
            .ok_or(StartupSnapshotUnifiedRootPublishError::GlobalCollision)?;
        if roots
            .iter()
            .any(|(name, _)| self.obj(global).has_own_str(name))
        {
            return Err(StartupSnapshotUnifiedRootPublishError::GlobalCollision);
        }
        let root_values = roots
            .iter()
            .map(|(_, value)| value.clone())
            .collect::<Vec<_>>();
        let _root_values = self.push_temporary_value_roots(&root_values);
        for (name, value) in roots {
            self.define_global_property(&name, value);
        }
        Ok(())
    }

    pub fn startup_snapshot_publish_unified_root_graph_artifact(
        &mut self,
        artifact: &[u8],
        runtime_fingerprint: u64,
        max_frame_len: usize,
        max_roots: usize,
        max_closures: usize,
        max_cells: usize,
        max_nodes: usize,
        max_properties: usize,
        max_elements: usize,
        max_string_len: usize,
    ) -> Result<(), StartupSnapshotUnifiedRootPublishArtifactError> {
        let graph = decode_startup_snapshot_unified_root_value_graph_artifact(
            artifact,
            runtime_fingerprint,
            max_frame_len,
            max_roots,
            max_closures,
            max_cells,
            max_nodes,
            max_properties,
            max_elements,
            max_string_len,
        )
        .map_err(StartupSnapshotUnifiedRootPublishArtifactError::Artifact)?;
        self.startup_snapshot_publish_unified_root_graph(&graph)
            .map_err(StartupSnapshotUnifiedRootPublishArtifactError::Publish)
    }

    pub fn startup_snapshot_capture_ordinary_graph(
        &self,
        root: &Value,
    ) -> Result<StartupSnapshotObjectGraph, StartupSnapshotGraphRejection> {
        self.startup_snapshot_capture_ordinary_graph_with_scope(
            root,
            deny_startup_snapshot_source_class_scope,
        )
    }

    pub fn startup_snapshot_capture_ordinary_graph_with_scope<F>(
        &self,
        root: &Value,
        mut resolve_scope: F,
    ) -> Result<StartupSnapshotObjectGraph, StartupSnapshotGraphRejection>
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
    {
        let mut object_ids = HashMap::new();
        let mut objects = Vec::new();
        let root = self.capture_snapshot_graph_value_with_scope(
            root,
            &mut object_ids,
            &mut objects,
            &mut resolve_scope,
        )?;
        Ok(StartupSnapshotObjectGraph { root, objects })
    }

    pub fn startup_snapshot_capture_ordinary_artifact(
        &self,
        root: &Value,
        runtime_fingerprint: u64,
        max_frame_len: usize,
        max_nodes: usize,
        max_properties: usize,
        max_elements: usize,
        max_string_len: usize,
    ) -> Result<Vec<u8>, StartupSnapshotCaptureArtifactError> {
        let blockers = self.startup_snapshot_quiescence_blockers();
        if !blockers.is_empty() {
            return Err(StartupSnapshotCaptureArtifactError::NotQuiescent(blockers));
        }
        let graph = self
            .startup_snapshot_capture_ordinary_graph(root)
            .map_err(StartupSnapshotCaptureArtifactError::Graph)?;
        build_startup_snapshot_graph_artifact(
            &graph,
            runtime_fingerprint,
            max_frame_len,
            max_nodes,
            max_properties,
            max_elements,
            max_string_len,
        )
        .map_err(StartupSnapshotCaptureArtifactError::Artifact)
    }

    pub fn startup_snapshot_capture_ordinary_artifact_with_registered_weak_refs(
        &self,
        root: &Value,
        runtime_fingerprint: u64,
        max_frame_len: usize,
        max_nodes: usize,
        max_properties: usize,
        max_elements: usize,
        max_string_len: usize,
    ) -> Result<Vec<u8>, StartupSnapshotCaptureArtifactError> {
        let mut blockers = self.startup_snapshot_quiescence_blockers();
        if !self.has_weak_collections
            && self.startup_snapshot_registered_weak_refs_are_well_formed()
        {
            blockers.retain(|blocker| *blocker != StartupSnapshotQuiescenceBlocker::WeakState);
        }
        if !blockers.is_empty() {
            return Err(StartupSnapshotCaptureArtifactError::NotQuiescent(blockers));
        }
        let graph = self
            .startup_snapshot_capture_ordinary_graph(root)
            .map_err(StartupSnapshotCaptureArtifactError::Graph)?;
        build_startup_snapshot_graph_artifact(
            &graph,
            runtime_fingerprint,
            max_frame_len,
            max_nodes,
            max_properties,
            max_elements,
            max_string_len,
        )
        .map_err(StartupSnapshotCaptureArtifactError::Artifact)
    }

    pub fn startup_snapshot_capture_ordinary_artifact_with_scope<F>(
        &self,
        root: &Value,
        runtime_fingerprint: u64,
        max_frame_len: usize,
        max_nodes: usize,
        max_properties: usize,
        max_elements: usize,
        max_string_len: usize,
        resolve_scope: F,
    ) -> Result<Vec<u8>, StartupSnapshotCaptureArtifactError>
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
    {
        let blockers = self.startup_snapshot_quiescence_blockers();
        if !blockers.is_empty() {
            return Err(StartupSnapshotCaptureArtifactError::NotQuiescent(blockers));
        }
        let graph = self
            .startup_snapshot_capture_ordinary_graph_with_scope(root, resolve_scope)
            .map_err(StartupSnapshotCaptureArtifactError::Graph)?;
        build_startup_snapshot_graph_artifact(
            &graph,
            runtime_fingerprint,
            max_frame_len,
            max_nodes,
            max_properties,
            max_elements,
            max_string_len,
        )
        .map_err(StartupSnapshotCaptureArtifactError::Artifact)
    }

    pub fn startup_snapshot_restore_ordinary_artifact(
        &mut self,
        artifact: &[u8],
        runtime_fingerprint: u64,
        max_frame_len: usize,
        max_nodes: usize,
        max_properties: usize,
        max_elements: usize,
        max_string_len: usize,
    ) -> Result<Value, StartupSnapshotRestoreArtifactError> {
        let blockers = self.startup_snapshot_quiescence_blockers();
        if !blockers.is_empty() {
            return Err(StartupSnapshotRestoreArtifactError::NotQuiescent(blockers));
        }
        let graph = decode_startup_snapshot_graph_artifact(
            artifact,
            runtime_fingerprint,
            max_frame_len,
            max_nodes,
            max_properties,
            max_elements,
            max_string_len,
        )
        .map_err(StartupSnapshotRestoreArtifactError::Artifact)?;
        self.startup_snapshot_restore_ordinary_graph(&graph)
            .map_err(StartupSnapshotRestoreArtifactError::Restore)
    }

    pub fn startup_snapshot_restore_ordinary_artifact_with_scope<F>(
        &mut self,
        artifact: &[u8],
        runtime_fingerprint: u64,
        max_frame_len: usize,
        max_nodes: usize,
        max_properties: usize,
        max_elements: usize,
        max_string_len: usize,
        resolve_scope: F,
    ) -> Result<Value, StartupSnapshotRestoreArtifactError>
    where
        F: FnMut(&StartupSnapshotSourceClassScopeBinding) -> Option<Value>,
    {
        let blockers = self.startup_snapshot_quiescence_blockers();
        if !blockers.is_empty() {
            return Err(StartupSnapshotRestoreArtifactError::NotQuiescent(blockers));
        }
        let graph = decode_startup_snapshot_graph_artifact(
            artifact,
            runtime_fingerprint,
            max_frame_len,
            max_nodes,
            max_properties,
            max_elements,
            max_string_len,
        )
        .map_err(StartupSnapshotRestoreArtifactError::Artifact)?;
        self.startup_snapshot_restore_ordinary_graph_with_scope(&graph, resolve_scope)
            .map_err(StartupSnapshotRestoreArtifactError::Restore)
    }

    pub fn startup_snapshot_restore_ordinary_graph(
        &mut self,
        graph: &StartupSnapshotObjectGraph,
    ) -> Result<Value, StartupSnapshotImageDecodeError> {
        self.startup_snapshot_restore_ordinary_graph_with_scope(graph, |_| None)
    }

    pub fn startup_snapshot_restore_ordinary_graph_with_scope<F>(
        &mut self,
        graph: &StartupSnapshotObjectGraph,
        mut resolve_scope: F,
    ) -> Result<Value, StartupSnapshotImageDecodeError>
    where
        F: FnMut(&StartupSnapshotSourceClassScopeBinding) -> Option<Value>,
    {
        validate_snapshot_graph_for_restore(graph)?;
        let mut classes = HashMap::new();
        for object in &graph.objects {
            let StartupSnapshotImagePrototype::Class(class) = &object.prototype else {
                continue;
            };
            let key = (class.source.clone(), class.display_name.clone());
            if classes.contains_key(&key) {
                continue;
            }
            let Value::Object(constructor) = self
                .startup_snapshot_materialize_source_class_with_scope(class, &mut resolve_scope)
                .map_err(|_| StartupSnapshotImageDecodeError::InvalidLayout)?
            else {
                return Err(StartupSnapshotImageDecodeError::InvalidLayout);
            };
            let Value::Object(prototype) = self.object_get(constructor, "prototype") else {
                return Err(StartupSnapshotImageDecodeError::InvalidLayout);
            };
            classes.insert(key, (constructor, prototype));
        }
        let mut ids = Vec::with_capacity(graph.objects.len());
        for object in &graph.objects {
            let id = if object.is_map {
                self.alloc_plain_map_instance()
                    .ok_or(StartupSnapshotImageDecodeError::InvalidLayout)?
            } else if object.is_set {
                self.new_empty_set().0
            } else if let Some(bytes) = &object.buffer_bytes {
                self.startup_snapshot_make_buffer_from_bytes(bytes.clone())
                    .ok_or(StartupSnapshotImageDecodeError::InvalidLayout)?
            } else {
                match object.prototype {
                    StartupSnapshotImagePrototype::Null => self
                        .alloc_object_with_explicit_null_proto(if object.is_array {
                            Object::new_array()
                        } else {
                            Object::new_dictionary()
                        }),
                    StartupSnapshotImagePrototype::DefaultOrdinary
                    | StartupSnapshotImagePrototype::Node(_)
                    | StartupSnapshotImagePrototype::Class(_) => {
                        self.alloc_object(if object.is_array {
                            Object::new_array()
                        } else {
                            Object::new_dictionary()
                        })
                    }
                }
            };
            ids.push(id);
        }
        let mut roots = ids.iter().copied().map(Value::Object).collect::<Vec<_>>();
        roots.extend(
            classes
                .values()
                .map(|(constructor, _)| Value::Object(*constructor)),
        );
        let _roots = self.push_temporary_value_roots(&roots);
        for (index, object) in graph.objects.iter().enumerate() {
            let proto = match &object.prototype {
                StartupSnapshotImagePrototype::DefaultOrdinary => self.obj(ids[index]).proto,
                StartupSnapshotImagePrototype::Null => None,
                StartupSnapshotImagePrototype::Node(node) => Some(
                    *ids.get(*node as usize)
                        .ok_or(StartupSnapshotImageDecodeError::UnknownNode)?,
                ),
                StartupSnapshotImagePrototype::Class(class) => Some(
                    classes
                        .get(&(class.source.clone(), class.display_name.clone()))
                        .ok_or(StartupSnapshotImageDecodeError::InvalidLayout)?
                        .1,
                ),
            };
            let restored = object
                .properties
                .iter()
                .map(|property| {
                    Ok((
                        PropertyKey::String(property.key.clone()),
                        PropertyDescriptor {
                            value: self.restore_snapshot_graph_value(&property.value, &ids)?,
                            writable: property.writable,
                            enumerable: property.enumerable,
                            configurable: property.configurable,
                            getter: None,
                            setter: None,
                        },
                    ))
                })
                .collect::<Result<Vec<_>, StartupSnapshotImageDecodeError>>()?;
            let restored_elements = object
                .dense_elements
                .iter()
                .map(|value| self.restore_snapshot_graph_value(value, &ids))
                .collect::<Result<Vec<_>, StartupSnapshotImageDecodeError>>()?;
            let target = self.obj_mut(ids[index]);
            target.proto = proto;
            if object.is_array && !restored_elements.is_empty() {
                target.array_dense = true;
                target.dense_elements = restored_elements;
            }
            for (key, descriptor) in restored {
                target.properties.insert(key, descriptor);
            }
            target.extensible = object.extensible;
            if object.is_map {
                let set = self.object_get(ids[index], "set");
                for entry in &object.map_entries {
                    let key = self.restore_snapshot_graph_value(&entry.key, &ids)?;
                    let value = self.restore_snapshot_graph_value(&entry.value, &ids)?;
                    let call_roots = [
                        Value::Object(ids[index]),
                        set.clone(),
                        key.clone(),
                        value.clone(),
                    ];
                    let _call_roots = self.push_temporary_value_roots(&call_roots);
                    self.call_function(set.clone(), Value::Object(ids[index]), vec![key, value])
                        .map_err(|_| StartupSnapshotImageDecodeError::InvalidLayout)?;
                }
            }
            if object.is_set {
                let add = self.object_get(ids[index], "add");
                for entry in &object.set_entries {
                    let value = self.restore_snapshot_graph_value(&entry.value, &ids)?;
                    let call_roots = [Value::Object(ids[index]), add.clone(), value.clone()];
                    let _call_roots = self.push_temporary_value_roots(&call_roots);
                    self.call_function(add.clone(), Value::Object(ids[index]), vec![value])
                        .map_err(|_| StartupSnapshotImageDecodeError::InvalidLayout)?;
                }
            }
        }
        self.restore_snapshot_graph_value(&graph.root, &ids)
    }

    fn capture_snapshot_graph_value_with_scope<F>(
        &self,
        value: &Value,
        object_ids: &mut HashMap<crate::value::ObjectRef, u32>,
        objects: &mut Vec<StartupSnapshotOrdinaryObject>,
        resolve_scope: &mut F,
    ) -> Result<StartupSnapshotImageValue, StartupSnapshotGraphRejection>
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
    {
        match value {
            Value::Object(id) => self.capture_snapshot_ordinary_object_with_scope(
                *id,
                object_ids,
                objects,
                resolve_scope,
            ),
            _ => self
                .startup_snapshot_data_value(value)
                .map(StartupSnapshotImageValue::Data)
                .map_err(|_| StartupSnapshotGraphRejection::UnsupportedObjectKind),
        }
    }

    fn capture_snapshot_graph_value(
        &self,
        value: &Value,
        object_ids: &mut HashMap<crate::value::ObjectRef, u32>,
        objects: &mut Vec<StartupSnapshotOrdinaryObject>,
    ) -> Result<StartupSnapshotImageValue, StartupSnapshotGraphRejection> {
        let mut deny_scope = deny_startup_snapshot_source_class_scope;
        self.capture_snapshot_graph_value_with_scope(value, object_ids, objects, &mut deny_scope)
    }

    fn capture_snapshot_ordinary_object_with_scope<F>(
        &self,
        id: crate::value::ObjectRef,
        object_ids: &mut HashMap<crate::value::ObjectRef, u32>,
        objects: &mut Vec<StartupSnapshotOrdinaryObject>,
        resolve_scope: &mut F,
    ) -> Result<StartupSnapshotImageValue, StartupSnapshotGraphRejection>
    where
        F: FnMut(&str, &Value) -> Option<StartupSnapshotSourceClassScopeBindingKind>,
    {
        if self.weak_ref_objects.contains(&id) {
            return Err(StartupSnapshotGraphRejection::UnsupportedObjectKind);
        }
        if let Some(index) = object_ids.get(&id) {
            return Ok(StartupSnapshotImageValue::Node(*index));
        }
        let index = objects.len() as u32;
        object_ids.insert(id, index);
        objects.push(StartupSnapshotOrdinaryObject {
            is_array: false,
            is_map: false,
            is_set: false,
            prototype: StartupSnapshotImagePrototype::DefaultOrdinary,
            extensible: true,
            dense_elements: Vec::new(),
            map_entries: Vec::new(),
            set_entries: Vec::new(),
            buffer_bytes: None,
            properties: Vec::new(),
        });
        let object = self.obj(id);
        let is_array = matches!(object.internal_kind, InternalKind::Array);
        if !matches!(
            object.internal_kind,
            InternalKind::Ordinary | InternalKind::Array
        ) {
            return Err(StartupSnapshotGraphRejection::UnsupportedObjectKind);
        }
        if object.virtual_array_length.is_some() || object.regexp_result_slots.is_some() {
            return Err(StartupSnapshotGraphRejection::UnsupportedObjectKind);
        }
        let map_proto = match self.global_get("Map") {
            Value::Object(map_ctor) => match self.object_get(map_ctor, "prototype") {
                Value::Object(proto) => Some(proto),
                _ => None,
            },
            _ => None,
        };
        let set_proto = match self.global_get("Set") {
            Value::Object(set_ctor) => match self.object_get(set_ctor, "prototype") {
                Value::Object(proto) => Some(proto),
                _ => None,
            },
            _ => None,
        };
        let buffer_proto = self.startup_snapshot_buffer_prototype();
        if matches!(self.object_get(id, "__is_weakmap"), Value::Boolean(true)) {
            return Err(StartupSnapshotGraphRejection::UnsupportedObjectKind);
        }
        if matches!(self.object_get(id, "__is_weakset"), Value::Boolean(true)) {
            return Err(StartupSnapshotGraphRejection::UnsupportedObjectKind);
        }
        let raw_map_storage = self.object_get(id, "__map_data");
        let map_storage = match (map_proto, object.proto, &raw_map_storage) {
            (Some(proto), Some(object_proto), Value::Object(storage)) if proto == object_proto => {
                Some(*storage)
            }
            _ => None,
        };
        if matches!(raw_map_storage, Value::Object(_)) && map_storage.is_none() {
            return Err(StartupSnapshotGraphRejection::UnsupportedObjectKind);
        }
        let raw_set_storage = self.object_get(id, "__set_data");
        let set_storage = match (set_proto, object.proto, &raw_set_storage) {
            (Some(proto), Some(object_proto), Value::Object(storage)) if proto == object_proto => {
                Some(*storage)
            }
            _ => None,
        };
        if matches!(raw_set_storage, Value::Object(_)) && set_storage.is_none() {
            return Err(StartupSnapshotGraphRejection::UnsupportedObjectKind);
        }
        let is_map = map_storage.is_some();
        let is_set = set_storage.is_some();
        let buffer_bytes = if object.is_buffer {
            let Some(buffer_proto) = buffer_proto else {
                return Err(StartupSnapshotGraphRejection::UnsupportedObjectKind);
            };
            if object.proto != Some(buffer_proto) {
                return Err(StartupSnapshotGraphRejection::UnsupportedObjectKind);
            }
            let view = self
                .typed_array_view_record_cloned(id)
                .ok_or(StartupSnapshotGraphRejection::UnsupportedObjectKind)?;
            let backing = self
                .array_buffer_record(view.buffer)
                .ok_or(StartupSnapshotGraphRejection::UnsupportedObjectKind)?;
            let Some(length) = view.fixed_length else {
                return Err(StartupSnapshotGraphRejection::UnsupportedObjectKind);
            };
            let end = view
                .byte_offset
                .checked_add(length)
                .ok_or(StartupSnapshotGraphRejection::UnsupportedObjectKind)?;
            if view.bytes_per_element != 1
                || view.element_kind.as_ref() != "Uint8Array"
                || backing.detached
                || backing.shared.is_some()
                || backing.byte_length != backing.max_byte_length
                || backing.immutable
                || end > backing.byte_length
            {
                return Err(StartupSnapshotGraphRejection::UnsupportedObjectKind);
            }
            Some(backing.read_bytes(view.byte_offset, end))
        } else {
            None
        };
        let default_proto = if buffer_bytes.is_some() {
            buffer_proto
        } else if is_map {
            map_proto
        } else if is_set {
            set_proto
        } else if is_array {
            self.realms[self.current_realm]
                .array_prototype
                .or(self.array_prototype)
        } else {
            self.realms[self.current_realm]
                .object_prototype
                .or(self.object_prototype)
        };
        let prototype = match object.proto {
            None => StartupSnapshotImagePrototype::Null,
            Some(proto) if Some(proto) == default_proto => {
                StartupSnapshotImagePrototype::DefaultOrdinary
            }
            Some(proto)
                if matches!(
                    self.object_get(proto, "constructor"),
                    Value::Object(ctor) if matches!(&self.obj(ctor).internal_kind, InternalKind::Closure(closure) if matches!(&closure.proto, FunctionProtoCarrier::Eager(function) if function.is_class_constructor))
                ) =>
            {
                let Value::Object(constructor) = self.object_get(proto, "constructor") else {
                    unreachable!("class constructor was checked above");
                };
                StartupSnapshotImagePrototype::Class(
                    self.startup_snapshot_capture_source_class_with_scope(
                        &Value::Object(constructor),
                        &mut *resolve_scope,
                    )
                    .map_err(|_| {
                        StartupSnapshotGraphRejection::ClassPrototypeRequiresImageRecord
                    })?,
                )
            }
            Some(proto) => match self.capture_snapshot_ordinary_object_with_scope(
                proto,
                object_ids,
                objects,
                &mut *resolve_scope,
            )? {
                StartupSnapshotImageValue::Node(node) => StartupSnapshotImagePrototype::Node(node),
                StartupSnapshotImageValue::Data(_) => unreachable!(),
            },
        };
        let mut properties = Vec::new();
        let dense_elements = if is_array && object.array_dense {
            (0..object.array_store_len())
                .map(|index| {
                    self.capture_snapshot_graph_value_with_scope(
                        &object.array_store_get(index),
                        object_ids,
                        objects,
                        &mut *resolve_scope,
                    )
                })
                .collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        };
        let mut map_entries = Vec::new();
        if let Some(storage) = map_storage {
            let entries = self
                .obj(storage)
                .properties
                .iter()
                .filter_map(|(key, descriptor)| match key {
                    PropertyKey::String(key) => Some((key.clone(), descriptor.value.clone())),
                    PropertyKey::Symbol(_) => None,
                })
                .collect::<Vec<_>>();
            let originals = match self.object_get(id, "__map_orig_keys") {
                Value::Object(originals) => Some(originals),
                _ => None,
            };
            for (storage_key, value) in entries {
                let key = originals
                    .and_then(|originals| {
                        self.obj(originals)
                            .get_own(&storage_key)
                            .map(|descriptor| descriptor.value.clone())
                    })
                    .unwrap_or_else(|| {
                        Value::String(Rc::new(JsString::from(storage_key.as_str())))
                    });
                map_entries.push(StartupSnapshotMapEntry {
                    key: self.capture_snapshot_graph_value_with_scope(
                        &key,
                        object_ids,
                        objects,
                        &mut *resolve_scope,
                    )?,
                    value: self.capture_snapshot_graph_value_with_scope(
                        &value,
                        object_ids,
                        objects,
                        &mut *resolve_scope,
                    )?,
                });
            }
        }
        let mut set_entries = Vec::new();
        if let Some(storage) = set_storage {
            let entries = self
                .obj(storage)
                .properties
                .values()
                .map(|descriptor| descriptor.value.clone())
                .collect::<Vec<_>>();
            for value in entries {
                set_entries.push(StartupSnapshotSetEntry {
                    value: self.capture_snapshot_graph_value_with_scope(
                        &value,
                        object_ids,
                        objects,
                        &mut *resolve_scope,
                    )?,
                });
            }
        }
        if let Some(shape) = &object.shape {
            for (name, slot) in shape.iter_slots() {
                let value = object
                    .shape_values
                    .get(slot as usize)
                    .ok_or(StartupSnapshotGraphRejection::UnsupportedObjectKind)?;
                properties.push(StartupSnapshotImageProperty {
                    key: name.to_string(),
                    value: self.capture_snapshot_graph_value_with_scope(
                        value,
                        object_ids,
                        objects,
                        &mut *resolve_scope,
                    )?,
                    writable: true,
                    enumerable: true,
                    configurable: true,
                });
            }
        }
        for (key, descriptor) in &object.properties {
            if is_map
                && matches!(
                    key.as_str(),
                    "__map_data" | "__map_orig_keys" | "__is_weakmap"
                )
            {
                continue;
            }
            if is_set && matches!(key.as_str(), "__set_data" | "__is_weakset") {
                continue;
            }
            if buffer_bytes.is_some()
                && matches!(
                    key.as_str(),
                    "__kind" | "__ta_kind" | "byteLength" | "byteOffset" | "buffer" | "__is_buffer"
                )
            {
                continue;
            }
            if key.is_symbol() {
                return Err(StartupSnapshotGraphRejection::SymbolKey);
            }
            if descriptor.getter.is_some() || descriptor.setter.is_some() {
                return Err(StartupSnapshotGraphRejection::Accessor);
            }
            properties.push(StartupSnapshotImageProperty {
                key: key.as_str().to_owned(),
                value: self.capture_snapshot_graph_value_with_scope(
                    &descriptor.value,
                    object_ids,
                    objects,
                    &mut *resolve_scope,
                )?,
                writable: descriptor.writable,
                enumerable: descriptor.enumerable,
                configurable: descriptor.configurable,
            });
        }
        objects[index as usize] = StartupSnapshotOrdinaryObject {
            is_array,
            is_map,
            is_set,
            prototype,
            extensible: object.extensible,
            dense_elements,
            map_entries,
            set_entries,
            buffer_bytes,
            properties,
        };
        Ok(StartupSnapshotImageValue::Node(index))
    }

    fn restore_snapshot_graph_value(
        &self,
        value: &StartupSnapshotImageValue,
        ids: &[crate::value::ObjectRef],
    ) -> Result<Value, StartupSnapshotImageDecodeError> {
        match value {
            StartupSnapshotImageValue::Data(value) => {
                self.startup_snapshot_restore_data_value(value)
            }
            StartupSnapshotImageValue::Node(node) => ids
                .get(*node as usize)
                .copied()
                .map(Value::Object)
                .ok_or(StartupSnapshotImageDecodeError::UnknownNode),
        }
    }

    pub fn startup_snapshot_data_value(
        &self,
        value: &Value,
    ) -> Result<StartupSnapshotDataValue, StartupSnapshotValueRejection> {
        match value {
            Value::Undefined => Ok(StartupSnapshotDataValue::Undefined),
            Value::Null => Ok(StartupSnapshotDataValue::Null),
            Value::Boolean(value) => Ok(StartupSnapshotDataValue::Boolean(*value)),
            Value::Number(value) => Ok(StartupSnapshotDataValue::Number(value.to_bits())),
            Value::String(value) => Ok(StartupSnapshotDataValue::String(value.as_str().to_owned())),
            Value::BigInt(value) => Ok(StartupSnapshotDataValue::BigInt(value.to_string())),
            Value::Symbol(_) => Err(StartupSnapshotValueRejection::Symbol),
            Value::Object(_) => Err(StartupSnapshotValueRejection::Object),
        }
    }

    pub fn startup_snapshot_restore_data_value(
        &self,
        value: &StartupSnapshotDataValue,
    ) -> Result<Value, StartupSnapshotImageDecodeError> {
        Ok(match value {
            StartupSnapshotDataValue::Undefined => Value::Undefined,
            StartupSnapshotDataValue::Null => Value::Null,
            StartupSnapshotDataValue::Boolean(value) => Value::Boolean(*value),
            StartupSnapshotDataValue::Number(bits) => Value::Number(f64::from_bits(*bits)),
            StartupSnapshotDataValue::String(value) => {
                Value::String(Rc::new(JsString::from(value.clone())))
            }
            StartupSnapshotDataValue::BigInt(value) => Value::BigInt(Rc::new(
                crate::bigint::JsBigInt::from_decimal(value)
                    .ok_or(StartupSnapshotImageDecodeError::InvalidBigInt)?,
            )),
        })
    }

    fn startup_snapshot_registered_weak_refs_are_well_formed(&self) -> bool {
        if self.has_weak_refs != !self.weak_ref_objects.is_empty() {
            return false;
        }
        let weak_ref_prototype = match self.global_get("WeakRef") {
            Value::Object(constructor) => match self.object_get(constructor, "prototype") {
                Value::Object(prototype) => prototype,
                _ => return false,
            },
            _ => return false,
        };
        let internal_facade_prototype = self.global_object.and_then(|global| {
            match self.object_get(global, "__cruft_internal_weak_reference_proto") {
                Value::Object(prototype) => Some(prototype),
                _ => None,
            }
        });
        let mut seen = HashSet::new();
        self.weak_ref_objects.iter().all(|weak_ref| {
            seen.insert(*weak_ref)
                && self.heap.get(*weak_ref).is_some()
                && matches!(
                    self.object_get(*weak_ref, "__weakref_target"),
                    Value::Object(target) if self.heap.get(target).is_some()
                )
                && (self.obj(*weak_ref).proto == Some(weak_ref_prototype)
                    || internal_facade_prototype
                        .is_some_and(|prototype| self.obj(*weak_ref).proto == Some(prototype)))
        })
    }

    fn startup_snapshot_validate_bootstrap_weak_state(
        &self,
        expected: Option<&StartupSnapshotBootstrapWeakState>,
        admit_registered_weak_refs: bool,
    ) -> Result<StartupSnapshotBootstrapWeakState, StartupSnapshotBootstrapWeakStateError> {
        if (!admit_registered_weak_refs
            && (self.has_weak_refs || !self.weak_ref_objects.is_empty()))
            || (admit_registered_weak_refs
                && !self.startup_snapshot_registered_weak_refs_are_well_formed())
        {
            return Err(StartupSnapshotBootstrapWeakStateError::WeakReferenceState);
        }
        if self.has_weak_collections != !self.weak_collection_objects.is_empty() {
            return Err(StartupSnapshotBootstrapWeakStateError::WeakCollectionRegistry);
        }
        if !self.weak_collection_symbol_keys.is_empty() {
            return Err(StartupSnapshotBootstrapWeakStateError::WeakCollectionSymbolKey);
        }

        let mut seen = HashSet::new();
        for collection in &self.weak_collection_objects {
            if !seen.insert(*collection) || self.heap.get(*collection).is_none() {
                return Err(StartupSnapshotBootstrapWeakStateError::WeakCollectionRegistry);
            }
            let is_weak_map = matches!(
                self.object_get(*collection, "__is_weakmap"),
                Value::Boolean(true)
            );
            let is_weak_set = matches!(
                self.object_get(*collection, "__is_weakset"),
                Value::Boolean(true)
            );
            if is_weak_map == is_weak_set {
                return Err(StartupSnapshotBootstrapWeakStateError::InvalidWeakCollection);
            }
            let storage = match if is_weak_map {
                self.object_get(*collection, "__map_data")
            } else {
                self.object_get(*collection, "__set_data")
            } {
                Value::Object(storage) => storage,
                _ => return Err(StartupSnapshotBootstrapWeakStateError::InvalidWeakCollection),
            };
            let Some(storage) = self.heap.get(storage) else {
                return Err(StartupSnapshotBootstrapWeakStateError::InvalidWeakCollection);
            };
            if storage
                .properties
                .keys()
                .any(|key| key.to_string_content() != "__weak_collection_storage")
            {
                return Err(StartupSnapshotBootstrapWeakStateError::NonEmptyWeakCollection);
            }
        }

        let state = StartupSnapshotBootstrapWeakState {
            weak_collection_objects: self.weak_collection_objects.clone(),
        };
        if expected.is_some_and(|expected| expected != &state) {
            return Err(StartupSnapshotBootstrapWeakStateError::BuilderWeakCollectionDelta);
        }
        Ok(state)
    }

    pub fn startup_snapshot_capture_bootstrap_weak_state(
        &self,
    ) -> Result<StartupSnapshotBootstrapWeakState, StartupSnapshotBootstrapWeakStateError> {
        self.startup_snapshot_validate_bootstrap_weak_state(None, false)
    }

    pub fn startup_snapshot_capture_bootstrap_weak_state_with_expected_collections(
        &self,
        expected_collections: &[ObjectRef],
    ) -> Result<StartupSnapshotBootstrapWeakState, StartupSnapshotBootstrapWeakStateError> {
        let state = self.startup_snapshot_validate_bootstrap_weak_state(None, false)?;
        if state.weak_collection_objects != expected_collections {
            return Err(StartupSnapshotBootstrapWeakStateError::BuilderWeakCollectionDelta);
        }
        Ok(state)
    }

    pub fn startup_snapshot_capture_bootstrap_weak_state_with_registered_weak_refs(
        &self,
    ) -> Result<StartupSnapshotBootstrapWeakState, StartupSnapshotBootstrapWeakStateError> {
        self.startup_snapshot_validate_bootstrap_weak_state(None, true)
    }

    pub fn startup_snapshot_validate_bootstrap_weak_state_unchanged(
        &self,
        baseline: &StartupSnapshotBootstrapWeakState,
    ) -> Result<(), StartupSnapshotBootstrapWeakStateError> {
        self.startup_snapshot_validate_bootstrap_weak_state(Some(baseline), false)
            .map(|_| ())
    }

    fn startup_snapshot_weak_collection_transaction_has_builder_delta(
        &self,
        bootstrap_collections: &[ObjectRef],
        work_collections: &[ObjectRef],
    ) -> bool {
        let trace = matches!(
            std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
            Ok("1")
        );
        if trace {
            for collection in bootstrap_collections {
                eprintln!(
                    "CRUFT_STARTUP_SNAPSHOT_TRACE weak_transaction.baseline id={collection:?}",
                );
            }
        }
        let mut has_builder_delta = false;
        for collection in work_collections {
            let kind = if matches!(
                self.object_get(*collection, "__is_weakmap"),
                Value::Boolean(true)
            ) {
                "WeakMap"
            } else if matches!(
                self.object_get(*collection, "__is_weakset"),
                Value::Boolean(true)
            ) {
                "WeakSet"
            } else {
                "invalid"
            };
            if bootstrap_collections.contains(collection) {
                if trace {
                    eprintln!(
                        "CRUFT_STARTUP_SNAPSHOT_TRACE weak_transaction.recovered_baseline id={collection:?} kind={kind}",
                    );
                }
            } else {
                has_builder_delta = true;
                if trace {
                    eprintln!(
                        "CRUFT_STARTUP_SNAPSHOT_TRACE weak_transaction.builder_delta id={collection:?} kind={kind}",
                    );
                }
            }
        }
        has_builder_delta
    }

    pub fn startup_snapshot_with_bootstrap_weak_state_excluded<T>(
        &mut self,
        baseline: &StartupSnapshotBootstrapWeakState,
        work: impl FnOnce(&mut Self) -> T,
    ) -> Result<T, StartupSnapshotBootstrapWeakStateError> {
        self.startup_snapshot_validate_bootstrap_weak_state_unchanged(baseline)?;
        let bootstrap_collections = std::mem::take(&mut self.weak_collection_objects);
        self.has_weak_collections = false;
        let bootstrap_roots = bootstrap_collections
            .iter()
            .copied()
            .map(Value::Object)
            .collect::<Vec<_>>();
        let _bootstrap_roots = self.push_temporary_value_roots(&bootstrap_roots);
        let output = work(self);
        let work_collections = std::mem::replace(
            &mut self.weak_collection_objects,
            bootstrap_collections.clone(),
        );
        self.has_weak_collections = !self.weak_collection_objects.is_empty();

        if self.startup_snapshot_weak_collection_transaction_has_builder_delta(
            &bootstrap_collections,
            &work_collections,
        ) {
            return Err(StartupSnapshotBootstrapWeakStateError::BuilderWeakCollectionDelta);
        }
        self.startup_snapshot_validate_bootstrap_weak_state_unchanged(baseline)?;
        Ok(output)
    }

    pub fn startup_snapshot_with_bootstrap_weak_state_and_registered_weak_refs_excluded<T>(
        &mut self,
        baseline: &StartupSnapshotBootstrapWeakState,
        work: impl FnOnce(&mut Self) -> T,
    ) -> Result<T, StartupSnapshotBootstrapWeakStateError> {
        self.startup_snapshot_validate_bootstrap_weak_state(Some(baseline), true)?;
        let bootstrap_collections = std::mem::take(&mut self.weak_collection_objects);
        self.has_weak_collections = false;
        let bootstrap_roots = bootstrap_collections
            .iter()
            .copied()
            .map(Value::Object)
            .collect::<Vec<_>>();
        let _bootstrap_roots = self.push_temporary_value_roots(&bootstrap_roots);
        let output = work(self);
        let work_collections = std::mem::replace(
            &mut self.weak_collection_objects,
            bootstrap_collections.clone(),
        );
        self.has_weak_collections = !self.weak_collection_objects.is_empty();

        if self.startup_snapshot_weak_collection_transaction_has_builder_delta(
            &bootstrap_collections,
            &work_collections,
        ) {
            return Err(StartupSnapshotBootstrapWeakStateError::BuilderWeakCollectionDelta);
        }
        self.startup_snapshot_validate_bootstrap_weak_state(Some(baseline), true)?;
        Ok(output)
    }

    pub fn startup_snapshot_quiescence_blockers(&self) -> Vec<StartupSnapshotQuiescenceBlocker> {
        let mut blockers = Vec::new();
        if self.call_depth != 0 || !self.call_chain.is_empty() {
            blockers.push(StartupSnapshotQuiescenceBlocker::ActiveCall);
        }
        if !self.job_queue.is_empty() {
            blockers.push(StartupSnapshotQuiescenceBlocker::QueuedJob);
        }
        if !self.active_job_roots.is_empty() {
            blockers.push(StartupSnapshotQuiescenceBlocker::ActiveJobRoots);
        }
        if self.has_host_completion_jobs() {
            blockers.push(StartupSnapshotQuiescenceBlocker::HostCompletion);
        }
        if !self.pending_dynamic_imports.is_empty()
            || !self.active_dynamic_import_loaders.is_empty()
        {
            blockers.push(StartupSnapshotQuiescenceBlocker::DynamicImport);
        }
        if self.module_evaluation_depth != 0 {
            blockers.push(StartupSnapshotQuiescenceBlocker::ModuleEvaluation);
        }
        if !self.pending_unhandled.is_empty() {
            blockers.push(StartupSnapshotQuiescenceBlocker::PendingUnhandledRejection);
        }
        if self.pending_async_hook_fatal.is_some() {
            blockers.push(StartupSnapshotQuiescenceBlocker::PendingAsyncHookFatal);
        }
        if self.active_owner_mark.is_some() || self.incremental_owner_sweep.is_some() {
            blockers.push(StartupSnapshotQuiescenceBlocker::IncrementalCollection);
        }
        if self.has_weak_refs || self.has_weak_collections {
            if matches!(
                std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                Ok("1")
            ) {
                eprintln!(
                    "CRUFT_STARTUP_SNAPSHOT_TRACE quiescence.weak_state weak_refs={} weak_ref_objects={} weak_collections={} weak_collection_objects={} weak_collection_symbol_keys={}",
                    self.has_weak_refs,
                    self.weak_ref_objects.len(),
                    self.has_weak_collections,
                    self.weak_collection_objects.len(),
                    self.weak_collection_symbol_keys.len(),
                );
                for collection in &self.weak_collection_objects {
                    let kind = if matches!(
                        self.object_get(*collection, "__is_weakmap"),
                        Value::Boolean(true)
                    ) {
                        "WeakMap"
                    } else if matches!(
                        self.object_get(*collection, "__is_weakset"),
                        Value::Boolean(true)
                    ) {
                        "WeakSet"
                    } else {
                        "invalid"
                    };
                    let storage = match if kind == "WeakMap" {
                        self.object_get(*collection, "__map_data")
                    } else {
                        self.object_get(*collection, "__set_data")
                    } {
                        Value::Object(storage) => self
                            .heap
                            .get(storage)
                            .map(|object| object.properties.len())
                            .unwrap_or(usize::MAX),
                        _ => usize::MAX,
                    };
                    eprintln!(
                        "CRUFT_STARTUP_SNAPSHOT_TRACE quiescence.weak_collection id={} kind={} storage_properties={}",
                        collection.0, kind, storage,
                    );
                }
            }
            blockers.push(StartupSnapshotQuiescenceBlocker::WeakState);
        }
        if !self.finalization_cells.is_empty() {
            blockers.push(StartupSnapshotQuiescenceBlocker::FinalizationState);
        }
        blockers
    }

    pub fn startup_snapshot_is_quiescent(&self) -> bool {
        self.startup_snapshot_quiescence_blockers().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Runtime, StartupSnapshotBootstrapWeakStateError, StartupSnapshotCaptureArtifactError,
        StartupSnapshotDataValue, StartupSnapshotImageDecodeError,
        StartupSnapshotQuiescenceBlocker, StartupSnapshotValueRejection,
    };
    use crate::bigint::JsBigInt;
    use crate::value::{new_upvalue_cell, FunctionProtoCarrier, InternalKind, JsString, Value};
    use std::rc::Rc;

    #[test]
    fn owner_source_units_reject_mismatched_owner_bytes() {
        let source = "function owner() { return 1; }";
        let key = rusty_js_bytecode::lazy_function_source_fingerprint(Some(source)).0;
        let origin = |owner_source: &str| rusty_js_bytecode::BindingOrigin {
            name: "captured".into(),
            owner_source_fingerprint: key,
            owner_source_length: source.len() as u32,
            owner_source: std::rc::Rc::new(owner_source.into()),
            start: 9,
            end: 14,
            kind: rusty_js_bytecode::BindingOriginKind::Const,
            lexical_path: vec![],
        };
        let closure = |owner_source| super::StartupSnapshotClosureCellGroupClosure {
            source: "function closure() { return captured; }".into(),
            display_name: "closure".into(),
            declaration_origin: None,
            capture_names: vec!["captured".into()],
            capture_cells: vec![0],
            capture_bindings: vec![super::StartupSnapshotClosureCaptureBinding::Lexical],
            capture_origins: vec![origin(owner_source)],
            properties: vec![],
        };
        assert!(super::startup_snapshot_owner_source_units(&[closure(source)]).is_ok());
        assert!(super::startup_snapshot_owner_source_units(&[
            closure(source),
            closure("function owner() { return 2; }"),
        ])
        .is_err());
    }

    #[test]
    fn fresh_runtime_is_quiescent_for_data_only_snapshot_capture() {
        let runtime = Runtime::new();
        assert!(runtime.startup_snapshot_is_quiescent());
        assert!(runtime.startup_snapshot_quiescence_blockers().is_empty());
    }

    #[test]
    fn eager_closure_rehydrates_against_fresh_explicit_capture_cells() {
        let compiled = rusty_js_bytecode::compile_script_goal_with_url(
            "const captured = 41; const add = function add() { return captured + 1; }; add;",
            "file:///startup-snapshot-eager-closure.js",
        )
        .expect("compile closure carrier");
        let proto = compiled
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                rusty_js_bytecode::Constant::Function(proto) => Some(proto.clone()),
                rusty_js_bytecode::Constant::LazyFunction(lazy) => Some(lazy.proto_rc()),
                _ => None,
            })
            .expect("capturing function proto");
        assert_eq!(proto.upvalues.len(), 1);

        let record = rusty_js_bytecode::StartupSnapshotClosureFamilyProtoRecord::capture(&proto)
            .expect("capture provenance-bearing portable function record")
            .encode()
            .expect("encode portable function record");
        let mut corrupt_record = record.clone();
        corrupt_record[0] ^= 0xff;
        let mut target = Runtime::new();
        target.install_intrinsics();
        assert!(matches!(
            target.startup_snapshot_materialize_portable_family_proto_closure(
                &corrupt_record,
                vec![new_upvalue_cell(Value::Number(41.0))],
                false,
            ),
            Err(super::StartupSnapshotPortableFamilyProtoRestoreError::Record(_))
        ));
        let closure = target
            .startup_snapshot_materialize_portable_family_proto_closure(
                &record,
                vec![new_upvalue_cell(Value::Number(41.0))],
                false,
            )
            .expect("fresh eager closure");
        let Value::Object(closure_id) = closure else {
            panic!("materialized closure object")
        };
        let InternalKind::Closure(closure_internals) = &target.obj(closure_id).internal_kind else {
            panic!("materialized closure internals")
        };
        let capture_origins = closure_internals
            .logical_capture_binding_origins()
            .expect("compiler-owned capture origins");
        assert_eq!(
            capture_origins.len(),
            closure_internals.logical_capture_cells().len()
        );
        assert!(capture_origins.iter().all(Option::is_some));
        assert!(matches!(
            target
                .call_function(Value::Object(closure_id), Value::Undefined, vec![])
                .expect("invoke rehydrated closure"),
            Value::Number(value) if value == 42.0
        ));
    }

    #[test]
    fn family_proto_leaf_rehydrates_with_its_capture_origin_vector() {
        let compiled = rusty_js_bytecode::compile_script_goal_with_url(
            "function factory() { const captured = 41; return function add() { return captured + 1; }; }",
            "file:///startup-snapshot-family-proto.js",
        ).expect("compile family-proto carrier");
        let factory = compiled
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                rusty_js_bytecode::Constant::Function(proto) if proto.display_name == "factory" => {
                    Some(proto.clone())
                }
                rusty_js_bytecode::Constant::LazyFunction(lazy)
                    if lazy.metadata().display_name == "factory" =>
                {
                    Some(lazy.proto_rc())
                }
                _ => None,
            })
            .expect("factory proto");
        let add = factory
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                rusty_js_bytecode::Constant::Function(proto) if proto.display_name == "add" => {
                    Some(proto.clone())
                }
                rusty_js_bytecode::Constant::LazyFunction(lazy)
                    if lazy.metadata().display_name == "add" =>
                {
                    Some(lazy.proto_rc())
                }
                _ => None,
            })
            .expect("capturing leaf proto");
        let record = rusty_js_bytecode::StartupSnapshotClosureFamilyProtoRecord::capture(&add)
            .expect("capture provenance-bearing leaf")
            .encode()
            .expect("encode provenance-bearing leaf");

        let mut target = Runtime::new();
        target.install_intrinsics();
        let closure = target
            .startup_snapshot_materialize_portable_family_proto_closure(
                &record,
                vec![new_upvalue_cell(Value::Number(41.0))],
                false,
            )
            .expect("rehydrate provenance-bearing leaf");
        let Value::Object(closure_id) = closure else {
            panic!("materialized closure object")
        };
        let InternalKind::Closure(closure_internals) = &target.obj(closure_id).internal_kind else {
            panic!("closure internals")
        };
        assert_eq!(
            closure_internals
                .logical_capture_binding_origins()
                .and_then(|origins| origins.first())
                .and_then(Option::as_ref)
                .map(|origin| origin.name.as_str()),
            Some("captured")
        );
        assert!(matches!(
            target.call_function(Value::Object(closure_id), Value::Undefined, vec![]),
            Ok(Value::Number(value)) if value == 42.0
        ));
    }

    #[test]
    fn portable_frame_closure_rehydrates_a_zero_capture_nested_leaf() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
        let compiled = rusty_js_bytecode::compile_script_goal_with_url(
            "function outer() { const captured = 1; function inner() { return captured; } return inner; }",
            "file:///startup-snapshot-frame-closure.js",
        )
        .expect("compile eager nested fixture");
        let outer = compiled
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                rusty_js_bytecode::Constant::Function(proto) if proto.display_name == "outer" => {
                    Some(proto)
                }
                _ => None,
            })
            .expect("outer eager proto");
        let frame = rusty_js_bytecode::StartupSnapshotFunctionFrameRecord::capture(outer)
            .expect("capture zero-capture frame");
        let record = frame.encode().expect("encode zero-capture frame");
        let mut corrupt = record.clone();
        corrupt[0] ^= 0xff;

        let mut target = Runtime::new();
        target.install_intrinsics();
        assert!(matches!(
            target.startup_snapshot_materialize_portable_frame_closure_record(&corrupt),
            Err(super::StartupSnapshotPortableFrameClosureRestoreError::Record(_))
        ));
        let outer = target
            .startup_snapshot_materialize_portable_frame_closure_record(&record)
            .expect("rehydrate eager frame closure");
        let inner = target
            .call_function(outer, Value::Undefined, vec![])
            .expect("invoke outer frame closure");
        assert!(matches!(
            target.call_function(inner, Value::Undefined, vec![]),
            Ok(Value::Number(value)) if value == 1.0
        ));
            })
            .expect("start portable frame closure probe")
            .join()
            .expect("complete portable frame closure probe");
    }

    #[test]
    fn portable_frame_closure_rehydrates_a_three_level_eager_tree() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
        let compiled = rusty_js_bytecode::compile_script_goal_with_url(
            "function outer() { const captured = 1; function middle() { function inner() { return captured; } return inner; } return middle; }",
            "file:///startup-snapshot-frame-tree.js",
        )
        .expect("compile eager frame tree fixture");
        let outer = compiled
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                rusty_js_bytecode::Constant::Function(proto) if proto.display_name == "outer" => {
                    Some(proto)
                }
                _ => None,
            })
            .expect("outer eager proto");
        let record = rusty_js_bytecode::StartupSnapshotFunctionFrameRecord::capture(outer)
            .expect("capture eager frame tree")
            .encode()
            .expect("encode eager frame tree");

        let mut target = Runtime::new();
        target.install_intrinsics();
        let outer = target
            .startup_snapshot_materialize_portable_frame_closure_record(&record)
            .expect("rehydrate eager frame tree");
        let middle = target
            .call_function(outer, Value::Undefined, vec![])
            .expect("invoke outer frame closure");
        let inner = target
            .call_function(middle.clone(), Value::Undefined, vec![])
            .expect("invoke middle frame closure");
        let Value::Object(middle_id) = middle else {
            panic!("middle closure object")
        };
        let Value::Object(inner_id) = inner.clone() else {
            panic!("inner closure object")
        };
        let middle_cell = match &target.obj(middle_id).internal_kind {
            InternalKind::Closure(closure) => closure
                .logical_capture_cell(0)
                .expect("middle transitive capture")
                .clone(),
            _ => panic!("middle closure internals"),
        };
        let inner_cell = match &target.obj(inner_id).internal_kind {
            InternalKind::Closure(closure) => closure
                .logical_capture_cell(0)
                .expect("inner transitive capture")
                .clone(),
            _ => panic!("inner closure internals"),
        };
        assert!(Rc::ptr_eq(&middle_cell, &inner_cell));
        assert!(matches!(
            target.call_function(inner, Value::Undefined, vec![]),
            Ok(Value::Number(value)) if value == 1.0
        ));
            })
            .expect("start portable frame tree probe")
            .join()
            .expect("complete portable frame tree probe");
    }

    #[test]
    fn portable_frame_closure_rehydrates_a_child_upvalue_load() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
        let compiled = rusty_js_bytecode::compile_script_goal_with_url(
            "function outer() { const captured = 1; function middle() { const local = captured; function inner() { return local; } return inner; } return middle; }",
            "file:///startup-snapshot-frame-upvalue-load.js",
        )
        .expect("compile child upvalue-load fixture");
        let outer = compiled
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                rusty_js_bytecode::Constant::Function(proto) if proto.display_name == "outer" => {
                    Some(proto)
                }
                _ => None,
            })
            .expect("outer eager proto");
        let record = rusty_js_bytecode::StartupSnapshotFunctionFrameRecord::capture(outer)
            .expect("capture child upvalue-load frame")
            .encode()
            .expect("encode child upvalue-load frame");

        let mut target = Runtime::new();
        target.install_intrinsics();
        let outer = target
            .startup_snapshot_materialize_portable_frame_closure_record(&record)
            .expect("rehydrate child upvalue-load frame");
        let middle = target
            .call_function(outer, Value::Undefined, vec![])
            .expect("invoke outer frame closure");
        let inner = target
            .call_function(middle, Value::Undefined, vec![])
            .expect("invoke middle frame closure");
        assert!(matches!(
            target.call_function(inner, Value::Undefined, vec![]),
            Ok(Value::Number(value)) if value == 1.0
        ));
            })
            .expect("start portable frame upvalue-load probe")
            .join()
            .expect("complete portable frame upvalue-load probe");
    }

    #[test]
    fn portable_frame_closure_rehydrates_a_child_upvalue_write() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
        let compiled = rusty_js_bytecode::compile_script_goal_with_url(
            "function outer() { let captured = 1; function middle() { captured = 2; function inner() { return captured; } return inner; } return middle; }",
            "file:///startup-snapshot-frame-upvalue-write.js",
        )
        .expect("compile child upvalue-write fixture");
        let outer = compiled.constants.entries().iter().find_map(|constant| match constant {
            rusty_js_bytecode::Constant::Function(proto) if proto.display_name == "outer" => Some(proto),
            _ => None,
        }).expect("outer eager proto");
        let record = rusty_js_bytecode::StartupSnapshotFunctionFrameRecord::capture(outer)
            .expect("capture child upvalue-write frame")
            .encode()
            .expect("encode child upvalue-write frame");
        let mut target = Runtime::new();
        target.install_intrinsics();
        let outer = target.startup_snapshot_materialize_portable_frame_closure_record(&record)
            .expect("rehydrate child upvalue-write frame");
        let middle = target.call_function(outer, Value::Undefined, vec![])
            .expect("invoke outer frame closure");
        let inner = target.call_function(middle, Value::Undefined, vec![])
            .expect("invoke middle frame closure");
        assert!(matches!(target.call_function(inner, Value::Undefined, vec![]),
            Ok(Value::Number(value)) if value == 2.0));
            })
            .expect("start portable frame upvalue-write probe")
            .join()
            .expect("complete portable frame upvalue-write probe");
    }

    #[test]
    fn portable_script_record_executes_only_after_target_decode() {
        let compiled = rusty_js_bytecode::compile_script_goal_with_url(
            "const target = globalThis; target.__portable_script_image = 'ok';",
            "file:///portable-script-image.js",
        )
        .expect("compile admitted script");
        let record = rusty_js_bytecode::StartupSnapshotScriptRecord::capture(&compiled)
            .expect("capture admitted script")
            .encode()
            .expect("encode admitted script");
        let mut corrupt = record.clone();
        corrupt[0] ^= 0xff;

        let mut target = Runtime::new();
        target.install_intrinsics();
        assert!(matches!(
            target.startup_snapshot_run_portable_script_record(
                &corrupt,
                "file:///portable-script-image.js",
            ),
            Err(super::StartupSnapshotPortableScriptRestoreError::Record(_))
        ));
        target
            .startup_snapshot_run_portable_script_record(
                &record,
                "file:///portable-script-image.js",
            )
            .expect("execute decoded script in fresh runtime");
        let global = target.global_object.expect("fresh global");
        assert!(matches!(
            target.object_get(global, "__portable_script_image"),
            Value::String(value) if value.as_str() == "ok"
        ));
    }

    #[test]
    fn bootstrap_artifact_carrier_is_private_bounded_and_one_shot() {
        let mut rt = Runtime::new();
        assert!(rt
            .startup_snapshot_install_bootstrap_artifact("node:v8", vec![1, 2, 3])
            .is_ok());
        assert!(rt
            .startup_snapshot_install_bootstrap_artifact("node:v8", vec![4])
            .is_err());
        assert_eq!(
            rt.startup_snapshot_take_bootstrap_artifact("node:v8"),
            Some(vec![1, 2, 3])
        );
        assert_eq!(rt.startup_snapshot_take_bootstrap_artifact("node:v8"), None);
        assert!(rt
            .startup_snapshot_install_bootstrap_artifact("", vec![1])
            .is_err());
    }

    #[test]
    fn portable_script_factory_rehydrates_a_lazy_nested_capture_in_a_fresh_runtime() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
        rusty_js_bytecode::compiler::set_eval_expression_completion_return(true);
        let compiled = rusty_js_bytecode::compile_script_goal_with_url(
            "(function (native) { const captured = native; return function read() { return captured; }; })",
            "node:internal/startup-snapshot-factory.js",
        )
        .expect("compile eval factory");
        rusty_js_bytecode::compiler::set_eval_expression_completion_return(false);
        let artifact = rusty_js_bytecode::StartupSnapshotScriptFactoryRecord::capture(&compiled)
            .expect("capture bounded factory")
            .encode()
            .expect("encode bounded factory");

        let restored = rusty_js_bytecode::StartupSnapshotScriptFactoryRecord::decode(&artifact)
            .expect("decode bounded factory")
            .materialize()
            .expect("materialize bounded factory");
        let mut target = Runtime::new();
        target.install_intrinsics();
        let factory = target
            .run_compiled_script(&restored, "node:internal/startup-snapshot-factory.js")
            .expect("evaluate restored factory");
        let read = target
            .call_function(factory, Value::Undefined, vec![Value::Number(41.0)])
            .expect("invoke restored factory");
        assert!(matches!(
            target.call_function(read, Value::Undefined, vec![]),
            Ok(Value::Number(value)) if value == 41.0
        ));
            })
            .expect("start portable script factory probe")
            .join()
            .expect("complete portable script factory probe");
    }

    #[test]
    fn portable_group_closure_rehydrates_an_actual_ordinary_capture_group() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut source = Runtime::new();
                source.install_intrinsics();
                source.run_script(
                    "function factory() { const captured = 7; function closure() { return captured; } return closure; } globalThis.__portable_group = factory()",
                    "file:///startup-snapshot-portable-group.js",
                ).expect("build source closure");
                let global = source.global_object.expect("source global");
                let closure = source.object_get(global, "__portable_group");
                let Value::Object(id) = closure else { panic!("source closure object") };
                let InternalKind::Closure(closure) = &source.obj(id).internal_kind else { panic!("closure internals") };
                let FunctionProtoCarrier::Eager(proto) = &closure.proto else { panic!("eager proto") };
                let capture_origins = closure
                    .logical_capture_binding_origins()
                    .expect("compiler capture-origin carrier");
                assert_eq!(capture_origins.len(), proto.upvalues.len());
                assert!(capture_origins.iter().all(|origin| matches!(
                    origin,
                    Some(origin) if origin.kind == rusty_js_bytecode::BindingOriginKind::Const
                )));
                let record = rusty_js_bytecode::StartupSnapshotFunctionRecord::capture(proto)
                    .expect("capture portable proto")
                    .encode()
                    .expect("encode portable proto");
                let group = source.startup_snapshot_capture_closure_cell_group(&Value::Object(id))
                    .expect("capture ordinary group");
                assert!(group.cells.iter().all(|cell| matches!(cell, super::StartupSnapshotClosureCellGroupCell::Ordinary(_))));

                let mut target = Runtime::new();
                target.install_intrinsics();
                let restored = target.startup_snapshot_materialize_portable_group_closure(
                    &record, &group, group.root_closure, false,
                ).expect("rehydrate portable group closure");
                assert_eq!(target.call_function(restored, Value::Undefined, Vec::new()).unwrap(), Value::Number(7.0));
            })
            .expect("start group rehydration probe")
            .join()
            .expect("group rehydration completion");
    }

    #[test]
    fn dynamic_import_module_and_weak_state_block_capture() {
        let mut runtime = Runtime::new();
        runtime
            .pending_dynamic_imports
            .insert("file:///pending.mjs".into(), Vec::new());
        runtime.module_evaluation_depth = 1;
        runtime.has_weak_refs = true;

        let blockers = runtime.startup_snapshot_quiescence_blockers();
        assert_eq!(
            blockers,
            vec![
                StartupSnapshotQuiescenceBlocker::DynamicImport,
                StartupSnapshotQuiescenceBlocker::ModuleEvaluation,
                StartupSnapshotQuiescenceBlocker::WeakState,
            ]
        );
        assert!(!runtime.startup_snapshot_is_quiescent());
    }

    #[test]
    fn bootstrap_weak_state_accepts_only_an_empty_unchanged_registry() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut runtime = Runtime::new();
                runtime.install_intrinsics();
                runtime
                    .run_script(
                        "globalThis.__bootstrap_weak = new WeakSet()",
                        "file:///startup-snapshot-bootstrap-weak.js",
                    )
                    .expect("create bootstrap private weak set");

                let baseline = runtime
                    .startup_snapshot_capture_bootstrap_weak_state()
                    .expect("empty weak collection baseline");
                runtime
                    .startup_snapshot_validate_bootstrap_weak_state_unchanged(&baseline)
                    .expect("unchanged baseline");

                runtime
                    .run_script(
                        "globalThis.__builder_weak = new WeakMap()",
                        "file:///startup-snapshot-builder-weak.js",
                    )
                    .expect("create builder weak map");
                assert_eq!(
                    runtime.startup_snapshot_validate_bootstrap_weak_state_unchanged(&baseline),
                    Err(StartupSnapshotBootstrapWeakStateError::BuilderWeakCollectionDelta)
                );
            })
            .expect("start baseline weak-state probe")
            .join()
            .expect("complete baseline weak-state probe");
    }

    #[test]
    fn registered_weak_ref_transaction_preserves_strict_baseline_outside_lease() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut runtime = Runtime::new();
                runtime.install_intrinsics();
                let baseline = runtime
                    .startup_snapshot_capture_bootstrap_weak_state()
                    .expect("capture empty weak baseline");
                runtime
                    .run_script(
                        "globalThis.__leased_weak = new WeakRef({ marker: 1 });",
                        "file:///startup-snapshot-weak-ref-lease.js",
                    )
                    .expect("create registered WeakRef");
                assert_eq!(
                    runtime.startup_snapshot_validate_bootstrap_weak_state_unchanged(&baseline),
                    Err(StartupSnapshotBootstrapWeakStateError::WeakReferenceState)
                );
                runtime
                    .startup_snapshot_capture_bootstrap_weak_state_with_registered_weak_refs()
                    .expect("registered WeakRef baseline is admitted only for the paired lease");
                assert_eq!(
                    runtime
                        .startup_snapshot_with_bootstrap_weak_state_and_registered_weak_refs_excluded(
                            &baseline,
                            |rt| rt.weak_ref_objects.len(),
                        )
                        .expect("registered weak-ref lease"),
                    1
                );
                assert_eq!(
                    runtime.startup_snapshot_validate_bootstrap_weak_state_unchanged(&baseline),
                    Err(StartupSnapshotBootstrapWeakStateError::WeakReferenceState)
                );
            })
            .expect("start registered weak-ref transaction probe")
            .join()
            .expect("complete registered weak-ref transaction probe");
    }

    #[test]
    fn bootstrap_weak_state_rejects_populated_collections() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut runtime = Runtime::new();
                runtime.install_intrinsics();
                runtime
                    .run_script(
                        "globalThis.__bootstrap_weak = new WeakMap(); const key = {}; __bootstrap_weak.set(key, 1); globalThis.__bootstrap_key = key",
                        "file:///startup-snapshot-populated-weak.js",
                    )
                    .expect("create populated weak map");

                assert_eq!(
                    runtime.startup_snapshot_capture_bootstrap_weak_state(),
                    Err(StartupSnapshotBootstrapWeakStateError::NonEmptyWeakCollection)
                );
            })
            .expect("start populated weak-state probe")
            .join()
            .expect("complete populated weak-state probe");
    }

    #[test]
    fn bootstrap_weak_state_partition_restores_and_rejects_capture_delta() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut runtime = Runtime::new();
                runtime.install_intrinsics();
                runtime
                    .run_script(
                        "globalThis.__bootstrap_weak = new WeakSet()",
                        "file:///startup-snapshot-weak-partition.js",
                    )
                    .expect("create bootstrap private weak set");
                let baseline = runtime
                    .startup_snapshot_capture_bootstrap_weak_state()
                    .expect("empty weak collection baseline");

                runtime
                    .startup_snapshot_with_bootstrap_weak_state_excluded(&baseline, |rt| {
                        rt.collect();
                        assert!(rt.startup_snapshot_is_quiescent());
                    })
                    .expect("exclude only the bootstrap baseline");
                assert!(!runtime.startup_snapshot_is_quiescent());

                assert_eq!(
                    runtime.startup_snapshot_with_bootstrap_weak_state_excluded(&baseline, |rt| {
                        rt.run_script(
                            "globalThis.__capture_weak = new WeakMap()",
                            "file:///startup-snapshot-weak-delta.js",
                        )
                        .expect("create capture weak map");
                    },),
                    Err(StartupSnapshotBootstrapWeakStateError::BuilderWeakCollectionDelta)
                );
            })
            .expect("start weak-state partition probe")
            .join()
            .expect("complete weak-state partition probe");
    }

    #[test]
    fn primitive_image_alphabet_round_trips_losslessly() {
        let runtime = Runtime::new();
        let values = [
            Value::Undefined,
            Value::Null,
            Value::Boolean(true),
            Value::Number(f64::from_bits(0x7ff8_0000_0000_0042)),
            Value::String(Rc::new(JsString::from("snapshot text"))),
            Value::BigInt(Rc::new(
                JsBigInt::from_decimal("-12345678901234567890").unwrap(),
            )),
        ];

        for value in values {
            let image = runtime.startup_snapshot_data_value(&value).unwrap();
            let restored = runtime.startup_snapshot_restore_data_value(&image).unwrap();
            match (value, restored) {
                (Value::Number(left), Value::Number(right)) => {
                    assert_eq!(left.to_bits(), right.to_bits());
                }
                (Value::String(left), Value::String(right)) => {
                    assert_eq!(left.as_str(), right.as_str())
                }
                (Value::BigInt(left), Value::BigInt(right)) => {
                    assert_eq!(left.to_string(), right.to_string())
                }
                (left, right) => assert_eq!(format!("{left:?}"), format!("{right:?}")),
            }
        }
    }

    #[test]
    fn graph_and_symbol_values_are_not_silently_imaged_as_primitives() {
        let mut runtime = Runtime::new();
        let object = Value::Object(runtime.alloc_object(crate::value::Object::new_ordinary()));

        assert_eq!(
            runtime.startup_snapshot_data_value(&Value::Symbol(Rc::new("user".into()))),
            Err(StartupSnapshotValueRejection::Symbol)
        );
        assert_eq!(
            runtime.startup_snapshot_data_value(&object),
            Err(StartupSnapshotValueRejection::Object)
        );
        assert_eq!(
            runtime.startup_snapshot_data_value(&Value::Undefined),
            Ok(StartupSnapshotDataValue::Undefined)
        );
        assert_eq!(
            runtime.startup_snapshot_restore_data_value(&StartupSnapshotDataValue::BigInt(
                "not-a-bigint".into(),
            )),
            Err(StartupSnapshotImageDecodeError::InvalidBigInt)
        );
    }

    #[test]
    fn ordinary_graph_preserves_aliases_and_cycles_across_runtime_restore() {
        let mut source = Runtime::new();
        let root = source.alloc_object(crate::value::Object::new_ordinary());
        let child = source.alloc_object(crate::value::Object::new_ordinary());
        source
            .obj_mut(root)
            .set_own("left".into(), Value::Object(child));
        source
            .obj_mut(root)
            .set_own("right".into(), Value::Object(child));
        source
            .obj_mut(child)
            .set_own("parent".into(), Value::Object(root));

        let graph = source
            .startup_snapshot_capture_ordinary_graph(&Value::Object(root))
            .unwrap();
        assert_eq!(graph.objects.len(), 2);

        let mut target = Runtime::new();
        let Value::Object(restored_root) = target
            .startup_snapshot_restore_ordinary_graph(&graph)
            .unwrap()
        else {
            panic!("ordinary graph root must restore as an object");
        };
        let left = target
            .obj(restored_root)
            .get_own("left")
            .unwrap()
            .value
            .clone();
        let right = target
            .obj(restored_root)
            .get_own("right")
            .unwrap()
            .value
            .clone();
        let (Value::Object(left), Value::Object(right)) = (left, right) else {
            panic!("restored aliases must be objects");
        };
        assert_eq!(left, right);
        assert_eq!(
            target.obj(left).get_own("parent").unwrap().value,
            Value::Object(restored_root)
        );
    }

    #[test]
    fn array_graph_restores_semantic_dense_elements() {
        let mut source = Runtime::new();
        let array = source.alloc_object(crate::value::Object::new_array());
        {
            let array = source.obj_mut(array);
            array.array_dense = true;
            array.dense_elements = vec![
                Value::Number(7.0),
                Value::String(Rc::new(JsString::from("x"))),
            ];
        }
        let graph = source
            .startup_snapshot_capture_ordinary_graph(&Value::Object(array))
            .unwrap();
        let mut target = Runtime::new();
        let Value::Object(array) = target
            .startup_snapshot_restore_ordinary_graph(&graph)
            .unwrap()
        else {
            panic!("array root");
        };
        let array = target.obj(array);
        assert!(matches!(
            array.internal_kind,
            crate::value::InternalKind::Array
        ));
        assert_eq!(array.array_store_len(), 2);
        assert_eq!(array.array_store_get(0), Value::Number(7.0));
        let Value::String(value) = array.array_store_get(1) else {
            panic!("string element");
        };
        assert_eq!(value.as_str(), "x");
    }

    #[test]
    fn map_graph_preserves_semantic_entries_order_and_object_key_aliases() {
        let mut source = Runtime::new();
        source.install_intrinsics();
        let key = source.alloc_object(crate::value::Object::new_ordinary());
        source
            .obj_mut(key)
            .set_own("name".into(), Value::Number(7.0));
        let map = source.alloc_plain_map_instance().expect("Map intrinsic");
        let set = source.object_get(map, "set");
        source
            .call_function(
                set.clone(),
                Value::Object(map),
                vec![
                    Value::Object(key),
                    Value::String(Rc::new(JsString::from("first"))),
                ],
            )
            .unwrap();
        source
            .call_function(
                set,
                Value::Object(map),
                vec![
                    Value::String(Rc::new(JsString::from("second"))),
                    Value::Object(key),
                ],
            )
            .unwrap();
        let root = source.alloc_object(crate::value::Object::new_ordinary());
        source
            .obj_mut(root)
            .set_own("key".into(), Value::Object(key));
        source
            .obj_mut(root)
            .set_own("map".into(), Value::Object(map));

        let graph = source
            .startup_snapshot_capture_ordinary_graph(&Value::Object(root))
            .unwrap();
        assert!(graph.objects.iter().any(|object| object.is_map));
        let mut bytes = Vec::new();
        super::encode_startup_snapshot_graph(&graph, &mut bytes, 16, 16, 32, 128).unwrap();
        let graph = super::decode_startup_snapshot_graph(&bytes, 16, 16, 32, 128).unwrap();

        let mut target = Runtime::new();
        target.install_intrinsics();
        let Value::Object(root) = target
            .startup_snapshot_restore_ordinary_graph(&graph)
            .unwrap()
        else {
            panic!("restored root");
        };
        let Value::Object(restored_key) = target.obj(root).get_own("key").unwrap().value.clone()
        else {
            panic!("restored key");
        };
        let Value::Object(restored_map) = target.obj(root).get_own("map").unwrap().value.clone()
        else {
            panic!("restored map");
        };
        let Value::Object(storage) = target.object_get(restored_map, "__map_data") else {
            panic!("restored Map storage");
        };
        let stored_keys = target
            .obj(storage)
            .properties
            .keys()
            .map(|key| key.to_string_content())
            .collect::<Vec<_>>();
        assert!(stored_keys[0].starts_with("__objkey@"));
        assert_eq!(stored_keys[1], "second");
        let get = target.object_get(restored_map, "get");
        assert_eq!(
            target
                .call_function(
                    get.clone(),
                    Value::Object(restored_map),
                    vec![Value::Object(restored_key)]
                )
                .unwrap(),
            Value::String(Rc::new(JsString::from("first")))
        );
        assert_eq!(
            target
                .call_function(
                    get,
                    Value::Object(restored_map),
                    vec![Value::String(Rc::new(JsString::from("second")))],
                )
                .unwrap(),
            Value::Object(restored_key)
        );
    }

    #[test]
    fn set_graph_preserves_member_order_and_object_aliases() {
        let mut source = Runtime::new();
        source.install_intrinsics();
        let member = source.alloc_object(crate::value::Object::new_ordinary());
        source
            .obj_mut(member)
            .set_own("name".into(), Value::Number(7.0));
        let (set, _) = source.new_empty_set();
        let add = source.object_get(set, "add");
        source
            .call_function(add.clone(), Value::Object(set), vec![Value::Object(member)])
            .unwrap();
        source
            .call_function(
                add,
                Value::Object(set),
                vec![Value::String(Rc::new(JsString::from("second")))],
            )
            .unwrap();
        let root = source.alloc_object(crate::value::Object::new_ordinary());
        source
            .obj_mut(root)
            .set_own("member".into(), Value::Object(member));
        source
            .obj_mut(root)
            .set_own("set".into(), Value::Object(set));

        let graph = source
            .startup_snapshot_capture_ordinary_graph(&Value::Object(root))
            .unwrap();
        assert!(graph.objects.iter().any(|object| object.is_set));
        let mut bytes = Vec::new();
        super::encode_startup_snapshot_graph(&graph, &mut bytes, 16, 16, 32, 128).unwrap();
        let graph = super::decode_startup_snapshot_graph(&bytes, 16, 16, 32, 128).unwrap();

        let mut target = Runtime::new();
        target.install_intrinsics();
        let Value::Object(root) = target
            .startup_snapshot_restore_ordinary_graph(&graph)
            .unwrap()
        else {
            panic!("restored root");
        };
        let Value::Object(restored_member) =
            target.obj(root).get_own("member").unwrap().value.clone()
        else {
            panic!("restored member");
        };
        let Value::Object(restored_set) = target.obj(root).get_own("set").unwrap().value.clone()
        else {
            panic!("restored Set");
        };
        let Value::Object(storage) = target.object_get(restored_set, "__set_data") else {
            panic!("restored Set storage");
        };
        let stored_values = target
            .obj(storage)
            .properties
            .values()
            .map(|descriptor| descriptor.value.clone())
            .collect::<Vec<_>>();
        assert_eq!(stored_values[0], Value::Object(restored_member));
        assert_eq!(
            stored_values[1],
            Value::String(Rc::new(JsString::from("second")))
        );
        let has = target.object_get(restored_set, "has");
        assert_eq!(
            target
                .call_function(
                    has,
                    Value::Object(restored_set),
                    vec![Value::Object(restored_member)]
                )
                .unwrap(),
            Value::Boolean(true)
        );
    }

    #[test]
    fn buffer_graph_preserves_bytes_and_root_aliases() {
        let mut source = Runtime::new();
        source.install_intrinsics();
        let buffer = source
            .startup_snapshot_make_buffer_from_bytes(vec![0, 7, 255])
            .expect("Buffer intrinsic");
        let root = source.alloc_object(crate::value::Object::new_ordinary());
        source
            .obj_mut(root)
            .set_own("left".into(), Value::Object(buffer));
        source
            .obj_mut(root)
            .set_own("right".into(), Value::Object(buffer));

        let graph = source
            .startup_snapshot_capture_ordinary_graph(&Value::Object(root))
            .unwrap();
        assert!(graph
            .objects
            .iter()
            .any(|object| object.buffer_bytes.as_deref() == Some(&[0, 7, 255])));
        let mut bytes = Vec::new();
        super::encode_startup_snapshot_graph(&graph, &mut bytes, 16, 16, 32, 128).unwrap();
        let graph = super::decode_startup_snapshot_graph(&bytes, 16, 16, 32, 128).unwrap();

        let mut target = Runtime::new();
        target.install_intrinsics();
        let Value::Object(root) = target
            .startup_snapshot_restore_ordinary_graph(&graph)
            .unwrap()
        else {
            panic!("restored root");
        };
        let left = target.obj(root).get_own("left").unwrap().value.clone();
        let right = target.obj(root).get_own("right").unwrap().value.clone();
        assert_eq!(left, right);
        let Value::Object(buffer) = left else {
            panic!("restored Buffer");
        };
        assert!(target.obj(buffer).is_buffer);
        let view = target.typed_array_view_record_cloned(buffer).unwrap();
        let backing = target.array_buffer_record(view.buffer).unwrap();
        assert_eq!(
            backing.read_bytes(view.byte_offset, view.byte_offset + 3),
            vec![0, 7, 255]
        );
    }

    #[test]
    fn callable_admission_refuses_non_callable_values() {
        let runtime = Runtime::new();
        assert_eq!(
            runtime.startup_snapshot_callable_admission(&Value::Number(1.0)),
            Err(super::StartupSnapshotCallableRejection::NonCallable)
        );
    }

    #[test]
    fn frame_validation_rejects_foreign_and_malformed_inputs_before_payload_use() {
        let frame = super::frame_startup_snapshot_payload(b"payload", 42, 64).unwrap();
        assert_eq!(
            super::validate_startup_snapshot_frame(&frame, 42, 64),
            Ok(&b"payload"[..])
        );
        assert_eq!(
            super::validate_startup_snapshot_frame(&frame, 43, 64),
            Err(super::StartupSnapshotFrameError::ForeignRuntime)
        );
        let mut malformed = frame.clone();
        malformed[0] ^= 1;
        assert_eq!(
            super::validate_startup_snapshot_frame(&malformed, 42, 64),
            Err(super::StartupSnapshotFrameError::BadMagic)
        );
        assert_eq!(
            super::validate_startup_snapshot_frame(&frame[..10], 42, 64),
            Err(super::StartupSnapshotFrameError::Truncated)
        );
    }

    #[test]
    fn graph_limits_reject_before_restore_allocation() {
        let graph = super::StartupSnapshotObjectGraph {
            root: super::StartupSnapshotImageValue::Data(super::StartupSnapshotDataValue::Null),
            objects: vec![],
        };
        assert_eq!(
            super::validate_startup_snapshot_graph_limits(&graph, 0, 0, 0),
            Ok(())
        );
        let mut too_many = graph.clone();
        too_many.objects.push(super::StartupSnapshotOrdinaryObject {
            is_array: false,
            is_map: false,
            is_set: false,
            prototype: super::StartupSnapshotImagePrototype::Null,
            extensible: true,
            dense_elements: vec![],
            map_entries: vec![],
            set_entries: vec![],
            buffer_bytes: None,
            properties: vec![],
        });
        assert_eq!(
            super::validate_startup_snapshot_graph_limits(&too_many, 0, 0, 0),
            Err(super::StartupSnapshotGraphLimitError::TooManyNodes)
        );
    }

    #[test]
    fn direct_graph_restore_preflights_before_target_allocation() {
        let graph = super::StartupSnapshotObjectGraph {
            root: super::StartupSnapshotImageValue::Node(0),
            objects: vec![super::StartupSnapshotOrdinaryObject {
                is_array: false,
                is_map: false,
                is_set: false,
                prototype: super::StartupSnapshotImagePrototype::Null,
                extensible: true,
                dense_elements: vec![],
                map_entries: vec![],
                set_entries: vec![],
                buffer_bytes: None,
                properties: vec![super::StartupSnapshotImageProperty {
                    key: "bad".into(),
                    value: super::StartupSnapshotImageValue::Data(
                        super::StartupSnapshotDataValue::BigInt("not-a-bigint".into()),
                    ),
                    writable: true,
                    enumerable: true,
                    configurable: true,
                }],
            }],
        };
        let mut runtime = Runtime::new();
        let before = runtime.heap.len();
        assert_eq!(
            runtime.startup_snapshot_restore_ordinary_graph(&graph),
            Err(super::StartupSnapshotImageDecodeError::InvalidBigInt)
        );
        assert_eq!(runtime.heap.len(), before);
    }

    #[test]
    fn primitive_codec_round_trips_and_bounds_strings() {
        let value = super::StartupSnapshotDataValue::String("snapshot".into());
        let mut bytes = Vec::new();
        super::encode_startup_snapshot_data(&value, &mut bytes);
        let mut input = bytes.as_slice();
        assert_eq!(
            super::decode_startup_snapshot_data(&mut input, 16),
            Ok(value)
        );
        assert!(input.is_empty());
        let mut input = bytes.as_slice();
        assert_eq!(
            super::decode_startup_snapshot_data(&mut input, 3),
            Err(super::StartupSnapshotCodecError::TooLarge)
        );
    }

    #[test]
    fn graph_value_codec_preserves_node_reference_tag() {
        let mut bytes = Vec::new();
        super::encode_startup_snapshot_value(
            &super::StartupSnapshotImageValue::Node(17),
            &mut bytes,
        );
        let mut input = bytes.as_slice();
        assert_eq!(
            super::decode_startup_snapshot_value(&mut input, 16),
            Ok(super::StartupSnapshotImageValue::Node(17))
        );
    }

    #[test]
    fn graph_codec_round_trips_cycles_before_restore() {
        let mut source = Runtime::new();
        let root = source.alloc_object(crate::value::Object::new_ordinary());
        let child = source.alloc_object(crate::value::Object::new_ordinary());
        source
            .obj_mut(root)
            .set_own("child".into(), Value::Object(child));
        source
            .obj_mut(child)
            .set_own("parent".into(), Value::Object(root));

        let graph = source
            .startup_snapshot_capture_ordinary_graph(&Value::Object(root))
            .unwrap();
        let mut bytes = Vec::new();
        super::encode_startup_snapshot_graph(&graph, &mut bytes, 8, 8, 8, 128).unwrap();
        let decoded = super::decode_startup_snapshot_graph(&bytes, 8, 8, 8, 128).unwrap();
        assert_eq!(decoded, graph);

        let mut target = Runtime::new();
        let Value::Object(root) = target
            .startup_snapshot_restore_ordinary_graph(&decoded)
            .unwrap()
        else {
            panic!("root");
        };
        let Value::Object(child) = target.obj(root).get_own("child").unwrap().value else {
            panic!("child");
        };
        assert_eq!(
            target.obj(child).get_own("parent").unwrap().value,
            Value::Object(root)
        );
    }

    #[test]
    fn graph_codec_rejects_unknown_references_before_runtime_restore() {
        let mut bytes = Vec::new();
        super::encode_startup_snapshot_value(
            &super::StartupSnapshotImageValue::Node(1),
            &mut bytes,
        );
        bytes.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(
            super::decode_startup_snapshot_graph(&bytes, 8, 8, 8, 128),
            Err(super::StartupSnapshotGraphCodecError::InvalidReference)
        );
    }

    #[test]
    fn graph_codec_rejects_ambiguous_object_layouts_before_emission() {
        let ordinary_with_elements = super::StartupSnapshotObjectGraph {
            root: super::StartupSnapshotImageValue::Data(super::StartupSnapshotDataValue::Null),
            objects: vec![super::StartupSnapshotOrdinaryObject {
                is_array: false,
                is_map: false,
                is_set: false,
                prototype: super::StartupSnapshotImagePrototype::Null,
                extensible: true,
                dense_elements: vec![super::StartupSnapshotImageValue::Data(
                    super::StartupSnapshotDataValue::Undefined,
                )],
                map_entries: vec![],
                set_entries: vec![],
                buffer_bytes: None,
                properties: vec![],
            }],
        };
        let mut bytes = Vec::new();
        assert_eq!(
            super::encode_startup_snapshot_graph(&ordinary_with_elements, &mut bytes, 8, 8, 8, 128),
            Err(super::StartupSnapshotGraphCodecError::InvalidObjectLayout)
        );

        let duplicate_properties = super::StartupSnapshotObjectGraph {
            root: super::StartupSnapshotImageValue::Data(super::StartupSnapshotDataValue::Null),
            objects: vec![super::StartupSnapshotOrdinaryObject {
                is_array: false,
                is_map: false,
                is_set: false,
                prototype: super::StartupSnapshotImagePrototype::Null,
                extensible: true,
                dense_elements: vec![],
                map_entries: vec![],
                set_entries: vec![],
                buffer_bytes: None,
                properties: vec![
                    super::StartupSnapshotImageProperty {
                        key: "same".into(),
                        value: super::StartupSnapshotImageValue::Data(
                            super::StartupSnapshotDataValue::Undefined,
                        ),
                        writable: true,
                        enumerable: true,
                        configurable: true,
                    },
                    super::StartupSnapshotImageProperty {
                        key: "same".into(),
                        value: super::StartupSnapshotImageValue::Data(
                            super::StartupSnapshotDataValue::Null,
                        ),
                        writable: true,
                        enumerable: true,
                        configurable: true,
                    },
                ],
            }],
        };
        assert_eq!(
            super::encode_startup_snapshot_graph(&duplicate_properties, &mut bytes, 8, 8, 8, 128),
            Err(super::StartupSnapshotGraphCodecError::DuplicateProperty)
        );
    }

    #[test]
    fn graph_encoder_leaves_caller_output_unchanged_on_rejection() {
        let graph = super::StartupSnapshotObjectGraph {
            root: super::StartupSnapshotImageValue::Data(super::StartupSnapshotDataValue::Null),
            objects: vec![super::StartupSnapshotOrdinaryObject {
                is_array: false,
                is_map: false,
                is_set: false,
                prototype: super::StartupSnapshotImagePrototype::Null,
                extensible: true,
                dense_elements: vec![],
                map_entries: vec![],
                set_entries: vec![],
                buffer_bytes: None,
                properties: vec![super::StartupSnapshotImageProperty {
                    key: "too-long".into(),
                    value: super::StartupSnapshotImageValue::Data(
                        super::StartupSnapshotDataValue::Undefined,
                    ),
                    writable: true,
                    enumerable: true,
                    configurable: true,
                }],
            }],
        };
        let mut bytes = b"preserved-prefix".to_vec();
        let before = bytes.clone();
        assert_eq!(
            super::encode_startup_snapshot_graph(&graph, &mut bytes, 8, 8, 8, 3),
            Err(super::StartupSnapshotGraphCodecError::Codec(
                super::StartupSnapshotCodecError::TooLarge
            ))
        );
        assert_eq!(bytes, before);
    }

    #[test]
    fn graph_decoder_rejects_mutated_ambiguous_layouts_before_restore() {
        let array_graph = super::StartupSnapshotObjectGraph {
            root: super::StartupSnapshotImageValue::Data(super::StartupSnapshotDataValue::Null),
            objects: vec![super::StartupSnapshotOrdinaryObject {
                is_array: true,
                is_map: false,
                is_set: false,
                prototype: super::StartupSnapshotImagePrototype::Null,
                extensible: true,
                dense_elements: vec![super::StartupSnapshotImageValue::Data(
                    super::StartupSnapshotDataValue::Undefined,
                )],
                map_entries: vec![],
                set_entries: vec![],
                buffer_bytes: None,
                properties: vec![],
            }],
        };
        let mut bytes = Vec::new();
        super::encode_startup_snapshot_graph(&array_graph, &mut bytes, 8, 8, 8, 128).unwrap();
        let mut root = Vec::new();
        super::encode_startup_snapshot_value(&array_graph.root, &mut root);
        bytes[root.len() + 4] = 0;
        assert_eq!(
            super::decode_startup_snapshot_graph(&bytes, 8, 8, 8, 128),
            Err(super::StartupSnapshotGraphCodecError::InvalidObjectLayout)
        );

        let distinct_properties = super::StartupSnapshotObjectGraph {
            root: super::StartupSnapshotImageValue::Data(super::StartupSnapshotDataValue::Null),
            objects: vec![super::StartupSnapshotOrdinaryObject {
                is_array: false,
                is_map: false,
                is_set: false,
                prototype: super::StartupSnapshotImagePrototype::Null,
                extensible: true,
                dense_elements: vec![],
                map_entries: vec![],
                set_entries: vec![],
                buffer_bytes: None,
                properties: vec![
                    super::StartupSnapshotImageProperty {
                        key: "alpha".into(),
                        value: super::StartupSnapshotImageValue::Data(
                            super::StartupSnapshotDataValue::Undefined,
                        ),
                        writable: true,
                        enumerable: true,
                        configurable: true,
                    },
                    super::StartupSnapshotImageProperty {
                        key: "bravo".into(),
                        value: super::StartupSnapshotImageValue::Data(
                            super::StartupSnapshotDataValue::Null,
                        ),
                        writable: true,
                        enumerable: true,
                        configurable: true,
                    },
                ],
            }],
        };
        let mut bytes = Vec::new();
        super::encode_startup_snapshot_graph(&distinct_properties, &mut bytes, 8, 8, 8, 128)
            .unwrap();
        let second_key = bytes
            .windows(b"bravo".len())
            .position(|window| window == b"bravo")
            .expect("encoded second key");
        bytes[second_key..second_key + b"bravo".len()].copy_from_slice(b"alpha");
        assert_eq!(
            super::decode_startup_snapshot_graph(&bytes, 8, 8, 8, 128),
            Err(super::StartupSnapshotGraphCodecError::DuplicateProperty)
        );
    }

    #[test]
    fn framed_graph_artifact_validates_before_decode_and_restores() {
        let mut source = Runtime::new();
        let source_root = source.alloc_object(crate::value::Object::new_ordinary());
        source
            .obj_mut(source_root)
            .set_own("value".into(), Value::Number(42.0));
        let graph = source
            .startup_snapshot_capture_ordinary_graph(&Value::Object(source_root))
            .unwrap();
        let artifact =
            super::build_startup_snapshot_graph_artifact(&graph, 77, 1024, 8, 8, 8, 128).unwrap();
        assert_eq!(
            super::decode_startup_snapshot_graph_artifact(&artifact, 78, 1024, 8, 8, 8, 128),
            Err(super::StartupSnapshotArtifactError::Frame(
                super::StartupSnapshotFrameError::ForeignRuntime
            ))
        );
        let decoded =
            super::decode_startup_snapshot_graph_artifact(&artifact, 77, 1024, 8, 8, 8, 128)
                .unwrap();
        let mut target = Runtime::new();
        let Value::Object(root) = target
            .startup_snapshot_restore_ordinary_graph(&decoded)
            .unwrap()
        else {
            panic!("root");
        };
        assert_eq!(
            target.obj(root).get_own("value").unwrap().value,
            Value::Number(42.0)
        );
    }

    #[test]
    fn runtime_ordinary_artifact_requires_quiescence_and_round_trips() {
        let mut source = Runtime::new();
        let source_root = source.alloc_object(crate::value::Object::new_ordinary());
        source
            .obj_mut(source_root)
            .set_own("answer".into(), Value::Number(42.0));
        let artifact = source
            .startup_snapshot_capture_ordinary_artifact(
                &Value::Object(source_root),
                91,
                1024,
                8,
                8,
                8,
                128,
            )
            .unwrap();
        let mut target = Runtime::new();
        let Value::Object(target_root) = target
            .startup_snapshot_restore_ordinary_artifact(&artifact, 91, 1024, 8, 8, 8, 128)
            .unwrap()
        else {
            panic!("root");
        };
        assert_eq!(
            target.obj(target_root).get_own("answer").unwrap().value,
            Value::Number(42.0)
        );

        let mut blocked_target = Runtime::new();
        blocked_target
            .pending_dynamic_imports
            .insert("file:///target-pending.mjs".into(), Vec::new());
        assert_eq!(
            blocked_target
                .startup_snapshot_restore_ordinary_artifact(&artifact, 91, 1024, 8, 8, 8, 128,),
            Err(super::StartupSnapshotRestoreArtifactError::NotQuiescent(
                vec![super::StartupSnapshotQuiescenceBlocker::DynamicImport]
            ))
        );

        source
            .pending_dynamic_imports
            .insert("file:///pending.mjs".into(), Vec::new());
        assert_eq!(
            source.startup_snapshot_capture_ordinary_artifact(
                &Value::Object(source_root),
                91,
                1024,
                8,
                8,
                8,
                128,
            ),
            Err(super::StartupSnapshotCaptureArtifactError::NotQuiescent(
                vec![super::StartupSnapshotQuiescenceBlocker::DynamicImport]
            ))
        );
    }

    #[test]
    fn source_closure_capture_records_a_source_backed_zero_capture_function() {
        let mut runtime = Runtime::new();
        runtime
            .run_script(
                "function make() { return 9; } globalThis.__snapshot_make = make",
                "file:///snapshot-capture.js",
            )
            .unwrap();
        let global = runtime.global_object.expect("fresh runtime global");
        let closure = runtime
            .obj(global)
            .get_own("__snapshot_make")
            .expect("published closure")
            .value
            .clone();
        let image = runtime
            .startup_snapshot_capture_source_closure(&closure)
            .unwrap();
        assert!(image.source.contains("return 9"));
        assert_eq!(image.display_name, "make");
        assert!(image.capture_names.is_empty());
        assert_eq!(
            image.captures.root,
            super::StartupSnapshotImageValue::Node(0)
        );
        assert_eq!(image.captures.objects.len(), 1);
        assert!(image.captures.objects[0].dense_elements.is_empty());

        let artifact = super::build_startup_snapshot_source_closure_artifact(
            &image, 92, 1024, 4, 8, 8, 8, 128,
        )
        .unwrap();
        assert_eq!(
            super::decode_startup_snapshot_source_closure_artifact(
                &artifact, 92, 1024, 4, 8, 8, 8, 128,
            )
            .unwrap(),
            image
        );
        assert_eq!(
            super::decode_startup_snapshot_source_closure_artifact(
                &artifact, 93, 1024, 4, 8, 8, 8, 128,
            ),
            Err(super::StartupSnapshotSourceClosureArtifactError::Frame(
                super::StartupSnapshotFrameError::ForeignRuntime
            ))
        );

        let mut malformed_source = image;
        malformed_source.source = "function make( {".into();
        let mut target = Runtime::new();
        assert_eq!(
            target.startup_snapshot_materialize_source_closure(&malformed_source),
            Err(super::StartupSnapshotSourceClosureRestoreError::Execution)
        );
        assert!(
            !target.global_object_has_own_property("__cruft_startup_snapshot_materialized_closure")
        );
    }

    #[test]
    fn source_closure_rehydrates_a_zero_capture_async_function() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut source = Runtime::new();
                source
                    .run_script(
                        "async function make() { return 9; } globalThis.__snapshot_make = make",
                        "file:///snapshot-async-capture.js",
                    )
                    .unwrap();
                let global = source.global_object.expect("fresh runtime global");
                let closure = source.object_get(global, "__snapshot_make");
                let image = source
                    .startup_snapshot_capture_source_closure(&closure)
                    .expect("async source callbacks are portable source closures");
                assert!(image.source.contains("async function make"));

                let mut target = Runtime::new();
                let restored = target
                    .startup_snapshot_materialize_source_closure(&image)
                    .expect("async source callback restores from its source artifact");
                assert!(target.is_callable(&restored));
                assert!(matches!(
                    target.call_function(restored, Value::Undefined, Vec::new()),
                    Ok(Value::Object(_))
                ));
            })
            .expect("start async source closure probe")
            .join()
            .expect("complete async source closure probe");
    }

    #[test]
    fn source_closure_zero_capture_staging_expression_executes_on_the_default_test_stack() {
        let mut runtime = Runtime::new();
        runtime
            .run_script(
                "globalThis.__cruft_startup_snapshot_materialized_closure = (function make() { return 9; });",
                "file:///startup-snapshot-materialize.js",
            )
            .expect("the zero-capture staging wrapper executes");
        let global = runtime.global_object.expect("fresh runtime global");
        let materialized =
            runtime.object_get(global, "__cruft_startup_snapshot_materialized_closure");
        assert_eq!(
            runtime
                .call_function(materialized, Value::Undefined, Vec::new())
                .expect("staged closure is callable"),
            Value::Number(9.0)
        );
    }

    #[test]
    fn source_closure_capture_materializes_a_lazy_arrow_callback() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut runtime = Runtime::new();
                runtime
                    .run_script(
                        "globalThis.__snapshot_make = () => 9",
                        "file:///snapshot-lazy-arrow-capture.js",
                    )
                    .unwrap();
                let global = runtime.global_object.expect("fresh runtime global");
                let closure = runtime
                    .obj(global)
                    .get_own("__snapshot_make")
                    .expect("published closure")
                    .value
                    .clone();
                let image = runtime
                    .startup_snapshot_capture_source_closure(&closure)
                    .expect("lazy source callback is materialized for image capture");
                assert!(image.source.contains("=> 9"));
                let mut target = Runtime::new();
                let materialized = target
                    .startup_snapshot_materialize_source_closure(&image)
                    .expect("lazy source callback is restored from its source artifact");
                assert_eq!(
                    target
                        .call_function(materialized, Value::Undefined, Vec::new())
                        .unwrap(),
                    Value::Number(9.0)
                );
            })
            .expect("start lazy-arrow source capture probe")
            .join()
            .expect("complete lazy-arrow source capture probe");
    }

    #[test]
    fn source_closure_group_materializes_zero_capture_lazy_arrows() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut source = Runtime::new();
                source
                    .run_script(
                        "globalThis.__snapshot_first = () => 17; globalThis.__snapshot_second = () => 23;",
                        "file:///snapshot-zero-capture-group.js",
                    )
                    .unwrap();
                let global = source.global_object.expect("fresh runtime global");
                let closures = ["__snapshot_first", "__snapshot_second"]
                    .into_iter()
                    .map(|name| {
                        let callback = source.object_get(global, name);
                        source
                            .startup_snapshot_capture_source_closure(&callback)
                            .expect("closed arrow is captured")
                    })
                    .collect::<Vec<_>>();
                assert!(closures.iter().all(|closure| closure.capture_names.is_empty()));

                let mut target = Runtime::new();
                let restored = target
                    .startup_snapshot_materialize_source_closure_group(&closures)
                    .expect("closed arrows restore through the group receiver");
                assert_eq!(
                    target
                        .call_function(restored[0].clone(), Value::Undefined, Vec::new())
                        .unwrap(),
                    Value::Number(17.0)
                );
                assert_eq!(
                    target
                        .call_function(restored[1].clone(), Value::Undefined, Vec::new())
                        .unwrap(),
                    Value::Number(23.0)
                );
            })
            .expect("start zero-capture group source probe")
            .join()
            .expect("complete zero-capture group source probe");
    }

    #[test]
    fn source_closure_capture_records_an_ordinary_capture_cell() {

        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut runtime = Runtime::new();
                runtime
                    .run_script(
                        "function makeFactory() { const captured = 7; function make() { return captured; } return make; } globalThis.__snapshot_make = makeFactory()",
                        "file:///snapshot-capture.js",
                    )
                    .unwrap();
                let global = runtime.global_object.expect("fresh runtime global");
                let closure = runtime
                    .obj(global)
                    .get_own("__snapshot_make")
                    .expect("published closure")
                    .value
                    .clone();
                let image = runtime
                    .startup_snapshot_capture_source_closure(&closure)
                    .unwrap();
                assert_eq!(image.display_name, "make");
                assert_eq!(image.capture_names, ["captured"]);
                assert_eq!(image.captures.objects[0].dense_elements.len(), 1);
                let artifact = super::build_startup_snapshot_source_closure_artifact(
                    &image, 93, 1024, 4, 8, 8, 8, 128,
                )
                .unwrap();

                let mut target = Runtime::new();
                let materialized = target
                    .startup_snapshot_restore_source_closure_artifact(
                        &artifact, 93, 1024, 4, 8, 8, 8, 128,
                    )
                    .unwrap();
                assert_eq!(
                    target
                        .call_function(materialized, Value::Undefined, Vec::new())
                        .unwrap(),
                    Value::Number(7.0)
                );
                assert!(!target.global_object_has_own_property(
                    "__cruft_startup_snapshot_capture_0"
                ));
                assert!(!target.global_object_has_own_property(
                    "__cruft_startup_snapshot_materialized_closure"
                ));
            })
            .expect("start high-stack capture probe")
            .join()
            .expect("capture probe completion");
    }

    #[test]
    fn closure_cell_group_captures_nested_closure_identity_without_heap_ids() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut runtime = Runtime::new();
                runtime
                    .run_script(
                        "function factory() { const nested = function nested() { return 31; }; function outer() { return nested(); } return outer; } globalThis.__snapshot_outer = factory()",
                        "file:///snapshot-nested-closure-group.js",
                    )
                    .unwrap();
                let global = runtime.global_object.expect("fresh runtime global");
                let outer = runtime
                    .obj(global)
                    .get_own("__snapshot_outer")
                    .expect("published outer closure")
                    .value
                    .clone();
                assert_eq!(
                    runtime.startup_snapshot_capture_source_closure(&outer),
                    Err(super::StartupSnapshotSourceClosureRejection::NestedClosureCapture)
                );
                let group = runtime
                    .startup_snapshot_capture_closure_cell_group(&outer)
                    .expect("nested closure topology is captured as a group");
                assert_eq!(group.root_closure, 0);
                assert_eq!(group.closures.len(), 2);
                assert_eq!(group.cells.len(), 1);
                assert_eq!(group.closures[0].display_name, "outer");
                assert_eq!(group.closures[0].capture_names, ["nested"]);
                assert_eq!(group.closures[0].capture_cells, [0]);
                assert_eq!(group.closures[1].display_name, "nested");
                assert!(group.closures[1].capture_cells.is_empty());
                assert_eq!(
                    group.cells[0],
                    super::StartupSnapshotClosureCellGroupCell::Closure(1)
                );
                assert_eq!(
                    group.ordinary_graph.root,
                    super::StartupSnapshotImageValue::Node(0)
                );
                let mut payload = Vec::new();
                super::encode_startup_snapshot_closure_cell_group(
                    &group, &mut payload, 4, 4, 4, 8, 8, 8, 128,
                )
                .expect("bounded group codec accepts the admitted topology");
                assert_eq!(
                    super::decode_startup_snapshot_closure_cell_group(
                        &payload, 4, 4, 4, 8, 8, 8, 128,
                    )
                    .expect("group payload decodes before materialization"),
                    group
                );
                let artifact = super::build_startup_snapshot_closure_cell_group_artifact(
                    &group, 94, 2048, 4, 4, 4, 8, 8, 8, 128,
                )
                .expect("group payload is framed before target materialization");
                assert_eq!(
                    super::decode_startup_snapshot_closure_cell_group_artifact(
                        &artifact, 94, 2048, 4, 4, 4, 8, 8, 8, 128,
                    )
                    .expect("framed group decodes with matching runtime fingerprint"),
                    group
                );
                assert!(matches!(
                    super::decode_startup_snapshot_closure_cell_group_artifact(
                        &artifact, 95, 2048, 4, 4, 4, 8, 8, 8, 128,
                    ),
                    Err(super::StartupSnapshotClosureCellGroupArtifactError::Frame(
                        super::StartupSnapshotFrameError::ForeignRuntime
                    ))
                ));
                let mut target = Runtime::new();
                let restored = target
                    .startup_snapshot_restore_closure_cell_group_artifact(
                        &artifact, 94, 2048, 4, 4, 4, 8, 8, 8, 128,
                    )
                    .expect("nested closure group is rebound from a framed artifact");
                assert_eq!(
                    target
                        .call_function(restored, Value::Undefined, Vec::new())
                        .unwrap(),
                    Value::Number(31.0)
                );
                assert!(!target.global_object_has_own_property(
                    "__cruft_startup_snapshot_materialized_closure_cell_group"
                ));
            })
            .expect("start high-stack closure-cell group probe")
            .join()
            .expect("complete closure-cell group probe");
    }

    #[test]
    fn source_class_recompiles_a_self_contained_constructor_cluster() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut source = Runtime::new();
                source
                    .run_script(
                        "class Counter { constructor(value) { this.value = value; } add() { return this.value + 1; } } globalThis.__snapshot_counter = Counter;",
                        "file:///snapshot-class.js",
                    )
                    .unwrap();
                source.collect();
                let class = source.global_get_binding("__snapshot_counter");
                let image = source.startup_snapshot_capture_source_class(&class).unwrap();
                assert_eq!(image.display_name, "Counter");
                assert!(image.source.starts_with("class Counter"));
                let artifact = source
                    .startup_snapshot_capture_source_class_artifact(&class, 96, 1024, 256)
                    .unwrap();
                assert_eq!(
                    super::decode_startup_snapshot_source_class_artifact(&artifact, 97, 1024, 256),
                    Err(super::StartupSnapshotSourceClassArtifactError::Frame(
                        super::StartupSnapshotFrameError::ForeignRuntime
                    ))
                );

                let mut target = Runtime::new();
                let restored = target
                    .startup_snapshot_restore_source_class_artifact(&artifact, 96, 1024, 256)
                    .unwrap();
                let instance = target
                    .construct(restored.clone(), vec![Value::Number(6.0)])
                    .unwrap();
                let add = target.object_get(
                    match &instance {
                        Value::Object(id) => *id,
                        _ => panic!("class construction produced a non-object"),
                    },
                    "add",
                );
                assert_eq!(
                    target.call_function(add, instance, Vec::new()).unwrap(),
                    Value::Number(7.0)
                );
                assert!(!target.global_object_has_own_property(
                    "__cruft_startup_snapshot_materialized_class"
                ));
            })
            .expect("start high-stack class probe")
            .join()
            .expect("class probe completion");
    }

    #[test]
    fn source_class_scope_bindings_require_an_explicit_target_resolver() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let class = super::StartupSnapshotSourceClass {
                    source: "class UsesBootstrap { static read() { return dependency.value; } }"
                        .to_owned(),
                    display_name: "UsesBootstrap".to_owned(),
                    scope_bindings: vec![super::StartupSnapshotSourceClassScopeBinding {
                        binding_name: "dependency".to_owned(),
                        kind: super::StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule {
                            module_name: "node:fixture".to_owned(),
                        },
                    }],
                };
                let artifact = super::build_startup_snapshot_source_class_artifact(
                    &class, 98, 1024, 256,
                )
                .unwrap();
                let decoded = super::decode_startup_snapshot_source_class_artifact(
                    &artifact, 98, 1024, 256,
                )
                .unwrap();
                assert_eq!(decoded, class);

                let mut target = Runtime::new();
                assert_eq!(
                    target.startup_snapshot_materialize_source_class(&class),
                    Err(super::StartupSnapshotSourceClassRestoreError::MissingScopeBinding)
                );
                target
                    .run_script(
                        "globalThis.__snapshot_scope_dependency = { value: 9 };",
                        "file:///snapshot-class-scope.js",
                    )
                    .unwrap();
                let dependency = target.global_get_binding("__snapshot_scope_dependency");
                let restored = target
                    .startup_snapshot_materialize_source_class_with_scope(&class, |binding| {
                        match binding.kind {
                            super::StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule { .. } => {
                                Some(dependency.clone())
                            }
                            super::StartupSnapshotSourceClassScopeBindingKind::FreshProcess => None,
                            super::StartupSnapshotSourceClassScopeBindingKind::FreshBootstrapGlobal { .. } => None,
                        }
                    })
                    .unwrap();
                let read = target.object_get(
                    match &restored {
                        Value::Object(id) => *id,
                        _ => panic!("materialized class was not an object"),
                    },
                    "read",
                );
                assert_eq!(
                    target.call_function(read, restored, Vec::new()).unwrap(),
                    Value::Number(9.0)
                );
                assert!(!target.global_object_has_own_property(
                    "__cruft_startup_snapshot_materialized_class"
                ));
                assert!(!target.global_object_has_own_property(
                    "__cruft_startup_snapshot_scope_0"
                ));
            })
            .expect("start scoped class probe")
            .join()
            .expect("scoped class probe completion");
    }

    #[test]
    fn source_class_rejects_member_lexical_captures() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut runtime = Runtime::new();
                runtime
                    .run_script(
                        "const external = 7; class Captured { static read() { return external; } } globalThis.__snapshot_captured_class = Captured;",
                        "file:///snapshot-class-capture.js",
                    )
                    .unwrap();
                let class = runtime.global_get_binding("__snapshot_captured_class");
                assert_eq!(
                    runtime.startup_snapshot_capture_source_class(&class),
                    Err(super::StartupSnapshotSourceClassRejection::CapturedMemberState)
                );
            })
            .expect("start high-stack captured-class probe")
            .join()
            .expect("captured-class probe completion");
    }

    #[test]
    fn source_class_capture_classifies_recognized_member_scope() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut runtime = Runtime::new();
                runtime
                    .run_script(
                        "const dependency = { value: 7 }; class Scoped { static read() { return dependency.value; } } globalThis.__snapshot_scoped_class = Scoped;",
                        "file:///snapshot-class-scope-capture.js",
                    )
                    .unwrap();
                let class = runtime.global_get_binding("__snapshot_scoped_class");
                let image = runtime
                    .startup_snapshot_capture_source_class_with_scope(&class, |name, value| {
                        if name == "dependency" && matches!(value, Value::Object(_)) {
                            Some(super::StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule {
                                module_name: "node:fixture".to_owned(),
                            })
                        } else {
                            None
                        }
                    })
                    .unwrap();
                assert_eq!(
                    image.scope_bindings,
                    vec![super::StartupSnapshotSourceClassScopeBinding {
                        binding_name: "dependency".to_owned(),
                        kind: super::StartupSnapshotSourceClassScopeBindingKind::NamedBootstrapModule {
                            module_name: "node:fixture".to_owned(),
                        },
                    }]
                );
            })
            .expect("start scoped capture probe")
            .join()
            .expect("scoped capture probe completion");
    }

    #[test]
    fn ordinary_graph_names_the_missing_class_prototype_record() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut runtime = Runtime::new();
                runtime
                    .run_script(
                        "class SnapshotClass { constructor(value) { this.value = value; } method() { return this.value + 1; } } globalThis.__snapshot_instance = new SnapshotClass(6);",
                        "file:///snapshot-class-graph.js",
                    )
                    .unwrap();
                let instance = runtime.global_get_binding("__snapshot_instance");
                runtime.collect();
                let artifact = runtime
                    .startup_snapshot_capture_ordinary_artifact(&instance, 97, 4096, 8, 8, 8, 256)
                    .unwrap();
                let mut target = Runtime::new();
                let restored = target
                    .startup_snapshot_restore_ordinary_artifact(&artifact, 97, 4096, 8, 8, 8, 256)
                    .unwrap();
                let Value::Object(restored) = restored else {
                    panic!("class graph root must be an object");
                };
                let method = target.object_get(restored, "method");
                assert_eq!(
                    target.call_function(method, Value::Object(restored), Vec::new()).unwrap(),
                    Value::Number(7.0)
                );
            })
            .expect("start high-stack class graph probe")
            .join()
            .expect("class graph probe completion");
    }

    #[test]
    fn source_closure_payload_rejects_unknown_kind_schema_and_capture_overflow() {
        assert_eq!(
            super::decode_startup_snapshot_source_closure(&[0], 0, 0, 0, 0, 8),
            Err(super::StartupSnapshotSourceClosureCodecError::InvalidTag)
        );

        let closure = super::StartupSnapshotSourceClosure {
            source: "function f() {}".into(),
            display_name: "f".into(),
            capture_names: vec!["x".into()],
            captures: super::StartupSnapshotObjectGraph {
                root: super::StartupSnapshotImageValue::Node(0),
                objects: vec![super::StartupSnapshotOrdinaryObject {
                    is_array: true,
                    is_map: false,
                    is_set: false,
                    prototype: super::StartupSnapshotImagePrototype::DefaultOrdinary,
                    extensible: true,
                    dense_elements: vec![super::StartupSnapshotImageValue::Data(
                        super::StartupSnapshotDataValue::Undefined,
                    )],
                    map_entries: vec![],
                    set_entries: vec![],
                    buffer_bytes: None,
                    properties: vec![],
                }],
            },
            scope_bindings: vec![],
        };
        let mut payload = Vec::new();
        assert_eq!(
            super::encode_startup_snapshot_source_closure(&closure, &mut payload, 0, 8, 8, 8, 128,),
            Err(super::StartupSnapshotSourceClosureCodecError::TooManyCaptures)
        );
        assert!(payload.is_empty());

        let mut empty_captures = closure.captures.clone();
        empty_captures.objects[0].dense_elements.clear();

        let invalid_capture_name = super::StartupSnapshotSourceClosure {
            source: "function f() {}".into(),
            display_name: "f".into(),
            capture_names: vec!["x; injected".into()],
            captures: closure.captures.clone(),
            scope_bindings: vec![],
        };
        assert_eq!(
            super::encode_startup_snapshot_source_closure(
                &invalid_capture_name,
                &mut payload,
                1,
                8,
                8,
                8,
                128,
            ),
            Err(super::StartupSnapshotSourceClosureCodecError::InvalidCaptureBindingName)
        );
        assert!(payload.is_empty());

        let duplicate_capture_name = super::StartupSnapshotSourceClosure {
            source: "function f() {}".into(),
            display_name: "f".into(),
            capture_names: vec!["x".into(), "x".into()],
            captures: closure.captures.clone(),
            scope_bindings: vec![],
        };
        assert_eq!(
            super::encode_startup_snapshot_source_closure(
                &duplicate_capture_name,
                &mut payload,
                2,
                8,
                8,
                8,
                128,
            ),
            Err(super::StartupSnapshotSourceClosureCodecError::InvalidCaptureBindingName)
        );
        assert!(payload.is_empty());

        let empty_binding = super::StartupSnapshotSourceClosure {
            source: "function f() {}".into(),
            display_name: String::new(),
            capture_names: vec![],
            captures: empty_captures.clone(),
            scope_bindings: vec![],
        };
        assert_eq!(
            super::encode_startup_snapshot_source_closure(
                &empty_binding,
                &mut payload,
                1,
                8,
                8,
                8,
                128,
            ),
            Err(super::StartupSnapshotSourceClosureCodecError::MissingBindingName)
        );
        assert!(payload.is_empty());

        let valid = super::StartupSnapshotSourceClosure {
            source: "function f() {}".into(),
            display_name: "f".into(),
            capture_names: vec![],
            captures: empty_captures,
            scope_bindings: vec![],
        };
        super::encode_startup_snapshot_source_closure(&valid, &mut payload, 1, 8, 8, 8, 128)
            .unwrap();
        payload[1] = 1;
        assert_eq!(
            super::decode_startup_snapshot_source_closure(&payload, 1, 8, 8, 8, 128),
            Err(super::StartupSnapshotSourceClosureCodecError::UnsupportedSchema)
        );
    }

    #[test]
    fn unified_root_graph_admits_object_to_closure_edges_and_rejects_dangling_ones() {
        let closure = super::StartupSnapshotClosureCellGroupClosure {
            source: "function snapshotFn() { return 31; }".into(),
            display_name: "snapshotFn".into(),
            declaration_origin: None,
            capture_names: vec![],
            capture_cells: vec![],
            capture_bindings: vec![],
            capture_origins: vec![],
            properties: vec![],
        };
        let object = super::StartupSnapshotUnifiedRootOrdinaryObject {
            is_array: false,
            is_map: false,
            is_set: false,
            prototype: super::StartupSnapshotImagePrototype::DefaultOrdinary,
            extensible: true,
            dense_elements: vec![],
            map_entries: vec![],
            set_entries: vec![],
            buffer_bytes: None,
            properties: vec![super::StartupSnapshotUnifiedRootImageProperty {
                key: "fn".into(),
                value: super::StartupSnapshotRootValue::Closure(0),
                writable: true,
                enumerable: true,
                configurable: true,
            }],
        };
        let graph = super::StartupSnapshotUnifiedRootValueGraph {
            roots: vec![super::StartupSnapshotRootBinding {
                global_name: "holder".into(),
                value: super::StartupSnapshotRootValue::OrdinaryNode(0),
            }],
            ordinary_nodes: vec![object],
            closures: vec![closure],
            cells: vec![],
            regexps: vec![],
            perf_observers: vec![],
            weak_refs: vec![],
        };
        assert_eq!(
            super::validate_startup_snapshot_unified_root_value_graph(&graph),
            Ok(())
        );

        let mut dangling = graph.clone();
        dangling.ordinary_nodes[0].properties[0].value =
            super::StartupSnapshotRootValue::Closure(1);
        assert_eq!(
            super::validate_startup_snapshot_unified_root_value_graph(&dangling),
            Err(super::StartupSnapshotUnifiedRootValueGraphError::UnknownClosure)
        );
    }

    #[test]
    fn unified_root_graph_codec_round_trips_closure_edges_and_rejects_trailing_bytes() {
        let graph = super::StartupSnapshotUnifiedRootValueGraph {
            roots: vec![super::StartupSnapshotRootBinding {
                global_name: "holder".into(),
                value: super::StartupSnapshotRootValue::OrdinaryNode(0),
            }],
            ordinary_nodes: vec![super::StartupSnapshotUnifiedRootOrdinaryObject {
                is_array: false,
                is_map: false,
                is_set: false,
                prototype: super::StartupSnapshotImagePrototype::DefaultOrdinary,
                extensible: true,
                dense_elements: vec![],
                map_entries: vec![],
                set_entries: vec![],
                buffer_bytes: None,
                properties: vec![super::StartupSnapshotUnifiedRootImageProperty {
                    key: "fn".into(),
                    value: super::StartupSnapshotRootValue::Closure(0),
                    writable: true,
                    enumerable: true,
                    configurable: true,
                }],
            }],
            closures: vec![super::StartupSnapshotClosureCellGroupClosure {
                source: "function snapshotFn() { return 31; }".into(),
                display_name: "snapshotFn".into(),
                declaration_origin: None,
                capture_names: vec![],
                capture_cells: vec![],
                capture_bindings: vec![],
                capture_origins: vec![],
                properties: vec![],
            }],
            cells: vec![],
            regexps: vec![],
            perf_observers: vec![],
            weak_refs: vec![],
        };
        let mut payload = Vec::new();
        super::encode_startup_snapshot_unified_root_value_graph(
            &graph,
            &mut payload,
            4,
            4,
            4,
            4,
            8,
            16,
            128,
        )
        .unwrap();
        assert_eq!(
            super::decode_startup_snapshot_unified_root_value_graph(
                &payload, 4, 4, 4, 4, 8, 16, 128,
            )
            .unwrap(),
            graph
        );
        let artifact = super::build_startup_snapshot_unified_root_value_graph_artifact(
            &graph, 106, 4096, 4, 4, 4, 4, 8, 16, 128,
        )
        .unwrap();
        assert_eq!(
            super::decode_startup_snapshot_unified_root_value_graph_artifact(
                &artifact, 106, 4096, 4, 4, 4, 4, 8, 16, 128,
            )
            .unwrap(),
            graph
        );
        assert_eq!(
            super::decode_startup_snapshot_unified_root_value_graph_artifact(
                &artifact, 107, 4096, 4, 4, 4, 4, 8, 16, 128,
            ),
            Err(
                super::StartupSnapshotUnifiedRootValueGraphArtifactError::Frame(
                    super::StartupSnapshotFrameError::ForeignRuntime
                )
            )
        );
        payload.push(0);
        assert_eq!(
            super::decode_startup_snapshot_unified_root_value_graph(
                &payload, 4, 4, 4, 4, 8, 16, 128,
            ),
            Err(super::StartupSnapshotUnifiedRootValueGraphCodecError::TrailingBytes)
        );
    }

    #[test]
    fn unified_root_graph_codec_round_trips_weak_edges_and_rejects_bad_indices() {
        let object = super::StartupSnapshotUnifiedRootOrdinaryObject {
            is_array: false,
            is_map: false,
            is_set: false,
            prototype: super::StartupSnapshotImagePrototype::DefaultOrdinary,
            extensible: true,
            dense_elements: vec![],
            map_entries: vec![],
            set_entries: vec![],
            buffer_bytes: None,
            properties: vec![],
        };
        let graph = super::StartupSnapshotUnifiedRootValueGraph {
            roots: vec![super::StartupSnapshotRootBinding {
                global_name: "weak".into(),
                value: super::StartupSnapshotRootValue::OrdinaryNode(0),
            }],
            ordinary_nodes: vec![object.clone(), object],
            closures: vec![],
            cells: vec![],
            regexps: vec![],
            perf_observers: vec![],
            weak_refs: vec![super::StartupSnapshotWeakRefValue {
                ordinary_node: 0,
                target_node: 1,
                internal_facade: true,
            }],
        };
        let mut payload = Vec::new();
        super::encode_startup_snapshot_unified_root_value_graph(
            &graph,
            &mut payload,
            4,
            4,
            4,
            4,
            8,
            16,
            128,
        )
        .unwrap();
        assert_eq!(
            super::decode_startup_snapshot_unified_root_value_graph(
                &payload, 4, 4, 4, 4, 8, 16, 128,
            )
            .unwrap(),
            graph
        );

        let mut invalid = graph.clone();
        invalid.weak_refs[0].target_node = 2;
        assert_eq!(
            super::validate_startup_snapshot_unified_root_value_graph(&invalid),
            Err(super::StartupSnapshotUnifiedRootValueGraphError::InvalidData)
        );

        let mut invalid = graph.clone();
        invalid.ordinary_nodes[0]
            .properties
            .push(super::StartupSnapshotUnifiedRootImageProperty {
                key: "forged".into(),
                value: super::StartupSnapshotRootValue::Data(
                    super::StartupSnapshotDataValue::Number(1.0f64.to_bits()),
                ),
                writable: true,
                enumerable: true,
                configurable: true,
            });
        assert_eq!(
            super::validate_startup_snapshot_unified_root_value_graph(&invalid),
            Err(super::StartupSnapshotUnifiedRootValueGraphError::InvalidObjectLayout)
        );
    }

    #[test]
    fn unified_root_materialization_rebuilds_registered_weak_ref_edges() {
        let ordinary = super::StartupSnapshotUnifiedRootOrdinaryObject {
            is_array: false,
            is_map: false,
            is_set: false,
            prototype: super::StartupSnapshotImagePrototype::DefaultOrdinary,
            extensible: true,
            dense_elements: vec![],
            map_entries: vec![],
            set_entries: vec![],
            buffer_bytes: None,
            properties: vec![],
        };
        let graph = super::StartupSnapshotUnifiedRootValueGraph {
            roots: vec![
                super::StartupSnapshotRootBinding {
                    global_name: "weak".into(),
                    value: super::StartupSnapshotRootValue::OrdinaryNode(0),
                },
                super::StartupSnapshotRootBinding {
                    global_name: "target".into(),
                    value: super::StartupSnapshotRootValue::OrdinaryNode(1),
                },
            ],
            ordinary_nodes: vec![ordinary.clone(), ordinary],
            closures: vec![],
            cells: vec![],
            regexps: vec![],
            perf_observers: vec![],
            weak_refs: vec![super::StartupSnapshotWeakRefValue {
                ordinary_node: 0,
                target_node: 1,
                internal_facade: false,
            }],
        };
        let mut target = Runtime::new();
        target.install_intrinsics();
        let roots = target
            .startup_snapshot_materialize_unified_root_graph(&graph)
            .expect("weak edge materializes");
        let Value::Object(weak) = roots[0].1 else {
            panic!("weak root must materialize as an object");
        };
        let Value::Object(referent) = roots[1].1 else {
            panic!("target root must materialize as an object");
        };
        assert!(target.weak_ref_objects.contains(&weak));
        let deref = target.object_get(weak, "deref");
        assert_eq!(
            target
                .call_function(deref, Value::Object(weak), vec![])
                .expect("WeakRef deref succeeds"),
            Value::Object(referent)
        );
        target
            .startup_snapshot_materialize_unified_root_graph_with_registered_weak_refs(
                &graph,
                |_| None,
            )
            .expect("later lifecycle graph may use the coherent weak registry");
    }

    #[test]
    fn registered_weak_ref_capture_requires_complete_root_coverage() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
        let mut runtime = Runtime::new();
        runtime.install_intrinsics();
        runtime
            .run_script(
                "const target = { marker: 7 }; globalThis.__weak = new WeakRef(target); globalThis.__other = {};",
                "file:///startup-snapshot-registered-weak-ref.js",
            )
            .expect("create registered WeakRef");
        let global = runtime.global_object.expect("global");
        let graph = runtime
            .startup_snapshot_capture_unified_root_graph_with_complete_registered_weak_refs(
                &[("weak".into(), runtime.object_get(global, "__weak"))],
                |_, _| None,
            )
            .expect("reachable WeakRef graph captures");
        assert_eq!(graph.weak_refs.len(), 1);
        assert!(matches!(
            runtime.startup_snapshot_capture_unified_root_graph_with_scope(
                &[("weak".into(), runtime.object_get(global, "__weak"))],
                |_, _| None,
            ),
            Err(super::StartupSnapshotUnifiedRootValueGraphCaptureError::NotQuiescent(blockers))
                if blockers == vec![StartupSnapshotQuiescenceBlocker::WeakState]
        ));
        runtime
            .startup_snapshot_capture_ordinary_artifact_with_registered_weak_refs(
                &runtime.object_get(global, "__other"),
                1,
                4096,
                8,
                8,
                8,
                256,
            )
            .expect("ordinary artifact may observe the proven weak registry");
        assert!(matches!(
            runtime.startup_snapshot_capture_ordinary_artifact_with_registered_weak_refs(
                &runtime.object_get(global, "__weak"),
                1,
                4096,
                8,
                8,
                8,
                256,
            ),
            Err(StartupSnapshotCaptureArtifactError::Graph(
                super::StartupSnapshotGraphRejection::UnsupportedObjectKind
            ))
        ));

        runtime
            .run_script(
                "globalThis.__uncovered = new WeakRef({ marker: 8 });",
                "file:///startup-snapshot-uncovered-weak-ref.js",
            )
            .expect("create uncovered WeakRef");
        assert!(matches!(
            runtime.startup_snapshot_capture_unified_root_graph_with_complete_registered_weak_refs(
                &[("weak".into(), runtime.object_get(global, "__weak"))],
                |_, _| None,
            ),
            Err(super::StartupSnapshotUnifiedRootValueGraphCaptureError::Value(
                StartupSnapshotValueRejection::Object
            ))
        ));
            })
            .expect("start registered weak-ref capture probe")
            .join()
            .expect("complete registered weak-ref capture probe");
    }

    #[test]
    fn unified_root_primitive_capture_enforces_root_identity_before_emission() {
        let runtime = Runtime::new();
        let graph = runtime
            .startup_snapshot_capture_unified_root_primitive_graph(&[
                ("answer".into(), Value::Number(42.0)),
                ("ready".into(), Value::Boolean(true)),
            ])
            .unwrap();
        assert_eq!(graph.roots.len(), 2);
        assert_eq!(
            graph.roots[0].value,
            super::StartupSnapshotRootValue::Data(super::StartupSnapshotDataValue::Number(
                42.0f64.to_bits()
            ))
        );
        assert_eq!(
            runtime.startup_snapshot_capture_unified_root_primitive_graph(&[
                ("duplicate".into(), Value::Null),
                ("duplicate".into(), Value::Undefined),
            ]),
            Err(super::StartupSnapshotUnifiedRootValueGraphCaptureError::DuplicateRootName)
        );
    }

    #[test]
    fn unified_root_ordinary_capture_preserves_cross_root_aliases() {
        let mut runtime = Runtime::new();
        runtime
            .run_script(
                "const shared = { marker: 9 }; globalThis.__snapshot_a = shared; globalThis.__snapshot_b = shared;",
                "file:///unified-root-alias.js",
            )
            .unwrap();
        runtime.collect();
        let global = runtime.global_object.unwrap();
        let graph = runtime
            .startup_snapshot_capture_unified_root_ordinary_graph(&[
                (
                    "__snapshot_a".into(),
                    runtime.object_get(global, "__snapshot_a"),
                ),
                (
                    "__snapshot_b".into(),
                    runtime.object_get(global, "__snapshot_b"),
                ),
            ])
            .unwrap();
        assert_eq!(
            graph.roots[0].value,
            super::StartupSnapshotRootValue::OrdinaryNode(0)
        );
        assert_eq!(graph.roots[1].value, graph.roots[0].value);
        assert_eq!(graph.ordinary_nodes.len(), 1);
    }

    #[test]
    fn unified_root_capture_joins_closure_cells_to_the_root_object_table() {
        let mut runtime = Runtime::new();
        runtime
            .run_script(
                "const shared = { marker: 9 }; globalThis.__snapshot_data = shared; globalThis.__snapshot_fn = function snapshotFn() { return shared; };",
                "file:///unified-root-closure-alias.js",
            )
            .unwrap();
        runtime.collect();
        let global = runtime.global_object.unwrap();
        let graph = runtime
            .startup_snapshot_capture_unified_root_ordinary_graph(&[
                (
                    "__snapshot_data".into(),
                    runtime.object_get(global, "__snapshot_data"),
                ),
                (
                    "__snapshot_fn".into(),
                    runtime.object_get(global, "__snapshot_fn"),
                ),
            ])
            .unwrap();
        assert_eq!(
            graph.roots[0].value,
            super::StartupSnapshotRootValue::OrdinaryNode(0)
        );
        assert_eq!(
            graph.roots[1].value,
            super::StartupSnapshotRootValue::Closure(0)
        );
        assert_eq!(
            graph.cells,
            vec![super::StartupSnapshotRootValue::OrdinaryNode(0)]
        );
        assert_eq!(graph.closures[0].capture_names, ["shared"]);
        assert_eq!(graph.closures[0].capture_cells, [0]);
    }

    #[test]
    fn unified_root_materialization_rebinds_ordinary_capture_cells_to_shared_roots() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut source = Runtime::new();
                source
                    .run_script(
                        "const shared = { marker: 9 }; globalThis.__snapshot_data = shared; globalThis.__snapshot_fn = function snapshotFn() { return shared; };",
                        "file:///unified-root-capture-materialization.js",
                    )
                    .unwrap();
                source.collect();
                let source_global = source.global_object.unwrap();
                let graph = source
                    .startup_snapshot_capture_unified_root_ordinary_graph(&[
                        (
                            "data".into(),
                            source.object_get(source_global, "__snapshot_data"),
                        ),
                        (
                            "fn".into(),
                            source.object_get(source_global, "__snapshot_fn"),
                        ),
                    ])
                    .unwrap();

                let mut target = Runtime::new();
                let roots = target
                    .startup_snapshot_materialize_unified_root_graph(&graph)
                    .expect("capture-bearing unified roots materialize privately");
                let data = roots
                    .iter()
                    .find(|(name, _)| name == "data")
                    .expect("data root")
                    .1
                    .clone();
                let closure = roots
                    .iter()
                    .find(|(name, _)| name == "fn")
                    .expect("closure root")
                    .1
                    .clone();
                assert_eq!(
                    target
                        .call_function(closure, Value::Undefined, Vec::new())
                        .expect("rebound closure is callable"),
                    data
                );
                let Value::Object(data) = data else {
                    panic!("shared root restores as an object");
                };
                assert_eq!(target.object_get(data, "marker"), Value::Number(9.0));
                assert!(!target.global_object_has_own_property(
                    "__cruft_startup_snapshot_materialized_closure_cell_group"
                ));
            })
            .expect("start capture-cell materialization probe")
            .join()
            .expect("complete capture-cell materialization probe");
    }

    #[test]
    fn unified_root_materialization_rebinds_nested_closure_capture_cells() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut source = Runtime::new();
                source
                    .run_script(
                        "function factory() { const nested = function nested() { return 31; }; function outer() { return nested(); } return outer; } globalThis.__snapshot_outer = factory()",
                        "file:///unified-root-nested-closure-materialization.js",
                    )
                    .unwrap();
                source.collect();
                let source_global = source.global_object.unwrap();
                let graph = source
                    .startup_snapshot_capture_unified_root_ordinary_graph(&[(
                        "outer".into(),
                        source.object_get(source_global, "__snapshot_outer"),
                    )])
                    .expect("nested closure cell topology captures");
                assert_eq!(graph.closures.len(), 2);
                assert_eq!(graph.cells, vec![super::StartupSnapshotRootValue::Closure(1)]);

                let mut target = Runtime::new();
                let roots = target
                    .startup_snapshot_materialize_unified_root_graph(&graph)
                    .expect("nested closure cell topology materializes");
                assert_eq!(
                    target
                        .call_function(roots[0].1.clone(), Value::Undefined, Vec::new())
                        .expect("rebound outer is callable"),
                    Value::Number(31.0)
                );
            })
            .expect("start nested closure unified probe")
            .join()
            .expect("complete nested closure unified probe");
    }

    #[test]
    fn unified_root_artifact_rebinds_regexp_capture_cells_after_collection() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut source = Runtime::new();
                source
                    .run_script(
                        "const matcher = /a+/; globalThis.__snapshot_regex = function snapshotRegex() { return matcher.test('aaaa'); };",
                        "file:///unified-root-regexp-capture.js",
                    )
                    .unwrap();
                source.collect();
                let source_global = source.global_object.unwrap();
                let graph = source
                    .startup_snapshot_capture_unified_root_ordinary_graph(&[(
                        "__snapshot_regex".into(),
                        source.object_get(source_global, "__snapshot_regex"),
                    )])
                    .expect("RegExp capture topology captures");
                assert!(matches!(
                    graph.cells.as_slice(),
                    [super::StartupSnapshotRootValue::RegExpNode(_)]
                ));
                let artifact = super::build_startup_snapshot_unified_root_value_graph_artifact(
                    &graph, 46, 4096, 8, 8, 8, 8, 8, 16, 128,
                )
                .expect("RegExp capture image frames");

                let mut target = Runtime::new();
                target.install_intrinsics();
                target
                    .startup_snapshot_publish_unified_root_graph_artifact(
                        &artifact, 46, 4096, 8, 8, 8, 8, 8, 16, 128,
                    )
                    .expect("RegExp capture image publishes");
                target.collect();
                let global = target.global_object.unwrap();
                let closure = target.object_get(global, "__snapshot_regex");
                assert_eq!(
                    target
                        .call_function(closure, Value::Undefined, Vec::new())
                        .expect("published RegExp capture is callable"),
                    Value::Boolean(true)
                );
            })
            .expect("start RegExp capture artifact probe")
            .join()
            .expect("complete RegExp capture artifact probe");
    }

    #[test]
    fn unified_root_materialization_rehydrates_zero_capture_closure_roots() {
        let mut source = Runtime::new();
        source
            .run_script(
                "globalThis.__snapshot_fn = function snapshotFn() { return 9; };",
                "file:///unified-root-materialization-guard.js",
            )
            .unwrap();
        source.collect();
        let global = source.global_object.unwrap();
        let graph = source
            .startup_snapshot_capture_unified_root_ordinary_graph(&[(
                "fn".into(),
                source.object_get(global, "__snapshot_fn"),
            )])
            .unwrap();
        let mut target = Runtime::new();
        target.install_intrinsics();
        let roots = target
            .startup_snapshot_materialize_unified_root_graph(&graph)
            .expect("zero-capture closure root materializes privately");
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].0, "fn");
        assert_eq!(
            target
                .call_function(roots[0].1.clone(), Value::Undefined, Vec::new())
                .expect("rehydrated closure remains callable"),
            Value::Number(9.0)
        );
        assert!(!target.global_object_has_own_property(
            "__cruft_startup_snapshot_materialized_closure_cell_group"
        ));
    }

    #[test]
    fn unified_root_materialization_preserves_ordinary_root_aliases() {
        let mut source = Runtime::new();
        source
            .run_script(
                "const shared = { marker: 9 }; globalThis.__snapshot_a = shared; globalThis.__snapshot_b = shared;",
                "file:///unified-root-materialization-alias.js",
            )
            .unwrap();
        source.collect();
        let global = source.global_object.unwrap();
        let graph = source
            .startup_snapshot_capture_unified_root_ordinary_graph(&[
                ("a".into(), source.object_get(global, "__snapshot_a")),
                ("b".into(), source.object_get(global, "__snapshot_b")),
                ("ready".into(), Value::Boolean(true)),
            ])
            .unwrap();
        let mut target = Runtime::new();
        let roots = target
            .startup_snapshot_materialize_unified_root_graph(&graph)
            .unwrap();
        let a = roots
            .iter()
            .find(|(name, _)| name == "a")
            .unwrap()
            .1
            .clone();
        let b = roots
            .iter()
            .find(|(name, _)| name == "b")
            .unwrap()
            .1
            .clone();
        assert_eq!(a, b);
        let Value::Object(a) = a else {
            panic!("ordinary root must restore as object");
        };
        assert_eq!(target.object_get(a, "marker"), Value::Number(9.0));
        assert_eq!(
            roots.iter().find(|(name, _)| name == "ready").unwrap().1,
            Value::Boolean(true)
        );
    }

    #[test]
    fn unified_root_publish_preflights_collisions_before_any_global_write() {
        let source = Runtime::new();
        let graph = source
            .startup_snapshot_capture_unified_root_primitive_graph(&[
                ("__snapshot_first".into(), Value::Number(1.0)),
                ("__snapshot_taken".into(), Value::Number(2.0)),
            ])
            .unwrap();
        let mut target = Runtime::new();
        target.define_global_property("__snapshot_taken", Value::Number(7.0));
        assert_eq!(
            target.startup_snapshot_publish_unified_root_graph(&graph),
            Err(super::StartupSnapshotUnifiedRootPublishError::GlobalCollision)
        );
        let global = target.global_object.unwrap();
        assert_eq!(
            target.object_get(global, "__snapshot_first"),
            Value::Undefined
        );
        assert_eq!(
            target.object_get(global, "__snapshot_taken"),
            Value::Number(7.0)
        );
    }

    #[test]
    fn unified_root_artifact_publish_rejects_foreign_frame_before_globals() {
        let source = Runtime::new();
        let graph = source
            .startup_snapshot_capture_unified_root_primitive_graph(&[(
                "__snapshot_frame_root".into(),
                Value::Number(1.0),
            )])
            .unwrap();
        let artifact = super::build_startup_snapshot_unified_root_value_graph_artifact(
            &graph, 41, 4096, 8, 8, 8, 8, 8, 16, 128,
        )
        .unwrap();
        let mut target = Runtime::new();
        assert_eq!(
            target.startup_snapshot_publish_unified_root_graph_artifact(
                &artifact, 42, 4096, 8, 8, 8, 8, 8, 16, 128,
            ),
            Err(
                super::StartupSnapshotUnifiedRootPublishArtifactError::Artifact(
                    super::StartupSnapshotUnifiedRootValueGraphArtifactError::Frame(
                        super::StartupSnapshotFrameError::ForeignRuntime
                    )
                )
            )
        );
        let global = target.global_object.unwrap();
        assert_eq!(
            target.object_get(global, "__snapshot_frame_root"),
            Value::Undefined
        );
    }

    #[test]
    fn unified_root_artifact_publish_installs_valid_ordinary_data_roots() {
        let source = Runtime::new();
        let graph = source
            .startup_snapshot_capture_unified_root_primitive_graph(&[
                ("__snapshot_answer".into(), Value::Number(42.0)),
                ("__snapshot_ready".into(), Value::Boolean(true)),
            ])
            .unwrap();
        let artifact = super::build_startup_snapshot_unified_root_value_graph_artifact(
            &graph, 43, 4096, 8, 8, 8, 8, 8, 16, 128,
        )
        .unwrap();
        let mut target = Runtime::new();
        target
            .startup_snapshot_publish_unified_root_graph_artifact(
                &artifact, 43, 4096, 8, 8, 8, 8, 8, 16, 128,
            )
            .unwrap();
        let global = target.global_object.unwrap();
        assert_eq!(
            target.object_get(global, "__snapshot_answer"),
            Value::Number(42.0)
        );
        assert_eq!(
            target.object_get(global, "__snapshot_ready"),
            Value::Boolean(true)
        );
    }

    #[test]
    fn unified_root_artifact_publish_installs_zero_capture_closure_root() {

        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut source = Runtime::new();
                source
                    .run_script(
                        "globalThis.__snapshot_fn = function snapshotFn() { return 31; };",
                        "file:///unified-root-artifact-zero-capture.js",
                    )
                    .unwrap();
                source.collect();
                let source_global = source.global_object.unwrap();
                let graph = source
                    .startup_snapshot_capture_unified_root_ordinary_graph(&[(
                        "__snapshot_fn".into(),
                        source.object_get(source_global, "__snapshot_fn"),
                    )])
                    .unwrap();
                let artifact = super::build_startup_snapshot_unified_root_value_graph_artifact(
                    &graph, 44, 4096, 8, 8, 8, 8, 8, 16, 128,
                )
                .unwrap();

                let mut target = Runtime::new();
                target
                    .startup_snapshot_publish_unified_root_graph_artifact(
                        &artifact, 44, 4096, 8, 8, 8, 8, 8, 16, 128,
                    )
                    .unwrap();
                let global = target.global_object.unwrap();
                let closure = target.object_get(global, "__snapshot_fn");
                assert_eq!(
                    target
                        .call_function(closure, Value::Undefined, Vec::new())
                        .expect("published closure remains callable"),
                    Value::Number(31.0)
                );
                assert!(!target.global_object_has_own_property(
                    "__cruft_startup_snapshot_materialized_closure_cell_group"
                ));
            })
            .expect("start zero-capture artifact publication probe")
            .join()
            .expect("complete zero-capture artifact publication probe");
    }

    #[test]
    fn unified_root_artifact_publish_rebinds_nested_closure_capture_cells() {
        std::thread::Builder::new()
            .stack_size(16 * 1024 * 1024)
            .spawn(|| {
                let mut source = Runtime::new();
                source
                    .run_script(
                        "function factory() { const nested = function nested() { return 31; }; function outer() { return nested(); } return outer; } globalThis.__snapshot_outer = factory()",
                        "file:///unified-root-artifact-nested-closure.js",
                    )
                    .unwrap();
                source.collect();
                let source_global = source.global_object.unwrap();
                let graph = source
                    .startup_snapshot_capture_unified_root_ordinary_graph(&[(
                        "__snapshot_outer".into(),
                        source.object_get(source_global, "__snapshot_outer"),
                    )])
                    .expect("nested closure image captures");
                let artifact = super::build_startup_snapshot_unified_root_value_graph_artifact(
                    &graph, 45, 4096, 8, 8, 8, 8, 8, 16, 128,
                )
                .expect("nested closure image frames");

                let mut target = Runtime::new();
                target
                    .startup_snapshot_publish_unified_root_graph_artifact(
                        &artifact, 45, 4096, 8, 8, 8, 8, 8, 16, 128,
                    )
                    .expect("nested closure image publishes");
                target.collect();
                let global = target.global_object.unwrap();
                let outer = target.object_get(global, "__snapshot_outer");
                assert_eq!(
                    target
                        .call_function(outer, Value::Undefined, Vec::new())
                        .expect("published nested closure is callable"),
                    Value::Number(31.0)
                );
                assert!(!target.global_object_has_own_property(
                    "__cruft_startup_snapshot_materialized_closure_cell_group"
                ));
            })
            .expect("start nested artifact publication probe")
            .join()
            .expect("complete nested artifact publication probe");
    }

    #[test]
    fn unified_root_ordinary_projection_restores_one_shared_tuple() {
        let mut source = Runtime::new();
        source
            .run_script(
                "const shared = { marker: 9 }; globalThis.__snapshot_data = shared; globalThis.__snapshot_fn = function snapshotFn() { return shared; };",
                "file:///unified-root-projection.js",
            )
            .unwrap();
        source.collect();
        let global = source.global_object.unwrap();
        let graph = source
            .startup_snapshot_capture_unified_root_ordinary_graph(&[
                (
                    "__snapshot_data".into(),
                    source.object_get(global, "__snapshot_data"),
                ),
                (
                    "__snapshot_fn".into(),
                    source.object_get(global, "__snapshot_fn"),
                ),
            ])
            .unwrap();

        let tuple_graph =
            super::startup_snapshot_project_unified_root_ordinary_tuple(&graph).unwrap();
        assert_eq!(tuple_graph.root, super::StartupSnapshotImageValue::Node(0));
        assert_eq!(tuple_graph.objects.len(), 2);
        assert_eq!(
            tuple_graph.objects[0].dense_elements,
            vec![super::StartupSnapshotImageValue::Node(1)]
        );

        let mut target = Runtime::new();
        let tuple = target
            .startup_snapshot_restore_ordinary_graph(&tuple_graph)
            .unwrap();
        let Value::Object(tuple) = tuple else {
            panic!("ordinary projection must restore an array tuple");
        };
        let Value::Object(restored) = target.object_get(tuple, "0") else {
            panic!("tuple must retain the projected ordinary node");
        };
        assert_eq!(target.object_get(restored, "marker"), Value::Number(9.0));
    }

    #[test]
    fn unified_root_ordinary_projection_rejects_closure_edges() {
        let graph = super::StartupSnapshotUnifiedRootValueGraph {
            roots: vec![],
            ordinary_nodes: vec![super::StartupSnapshotUnifiedRootOrdinaryObject {
                is_array: false,
                is_map: false,
                is_set: false,
                prototype: super::StartupSnapshotImagePrototype::DefaultOrdinary,
                extensible: true,
                dense_elements: vec![],
                map_entries: vec![],
                set_entries: vec![],
                buffer_bytes: None,
                properties: vec![super::StartupSnapshotUnifiedRootImageProperty {
                    key: "fn".into(),
                    value: super::StartupSnapshotRootValue::Closure(0),
                    writable: true,
                    enumerable: true,
                    configurable: true,
                }],
            }],
            closures: vec![super::StartupSnapshotClosureCellGroupClosure {
                source: "function snapshotFn() {}".into(),
                display_name: "snapshotFn".into(),
                declaration_origin: None,
                capture_names: vec![],
                capture_cells: vec![],
                capture_bindings: vec![],
                capture_origins: vec![],
                properties: vec![],
            }],
            cells: vec![],
            regexps: vec![],
            perf_observers: vec![],
            weak_refs: vec![],
        };
        assert_eq!(
            super::startup_snapshot_project_unified_root_ordinary_tuple(&graph),
            Err(super::StartupSnapshotUnifiedRootOrdinaryProjectionError::ClosureEdge)
        );
    }

    #[test]
    fn unified_root_materialization_installs_closure_valued_descriptor_edges() {
        let graph = super::StartupSnapshotUnifiedRootValueGraph {
            roots: vec![super::StartupSnapshotRootBinding {
                global_name: "__snapshot_object".into(),
                value: super::StartupSnapshotRootValue::OrdinaryNode(0),
            }],
            ordinary_nodes: vec![super::StartupSnapshotUnifiedRootOrdinaryObject {
                is_array: false,
                is_map: false,
                is_set: false,
                prototype: super::StartupSnapshotImagePrototype::DefaultOrdinary,
                extensible: true,
                dense_elements: vec![],
                map_entries: vec![],
                set_entries: vec![],
                buffer_bytes: None,
                properties: vec![super::StartupSnapshotUnifiedRootImageProperty {
                    key: "fn".into(),
                    value: super::StartupSnapshotRootValue::Closure(0),
                    writable: false,
                    enumerable: false,
                    configurable: false,
                }],
            }],
            closures: vec![super::StartupSnapshotClosureCellGroupClosure {
                source: "function snapshotFn() { return 17; }".into(),
                display_name: "snapshotFn".into(),
                declaration_origin: None,
                capture_names: vec![],
                capture_cells: vec![],
                capture_bindings: vec![],
                capture_origins: vec![],
                properties: vec![],
            }],
            cells: vec![],
            regexps: vec![],
            perf_observers: vec![],
            weak_refs: vec![],
        };
        let mut target = Runtime::new();
        target.install_intrinsics();
        let roots = target
            .startup_snapshot_materialize_unified_root_graph(&graph)
            .unwrap();
        let Value::Object(object) = roots[0].1 else {
            panic!("ordinary root must materialize");
        };
        let function = target.object_get(object, "fn");
        assert_eq!(
            target
                .call_function(function, Value::Undefined, vec![])
                .unwrap(),
            Value::Number(17.0)
        );
        let descriptor = target.obj(object).get_own_str_borrowed("fn").unwrap();
        assert!(!descriptor.writable);
        assert!(!descriptor.enumerable);
        assert!(!descriptor.configurable);
    }

    #[test]
    fn unified_root_capture_admits_plain_object_closure_edges() {
        let mut source = Runtime::new();
        source
            .run_script(
                "const shared = { marker: 31 }; globalThis.__snapshot_object = { value: shared, fn: function snapshotFn() { return shared; } };",
                "file:///unified-root-plain-object-closure.js",
            )
            .unwrap();
        let global = source.global_object.unwrap();
        let graph = source
            .startup_snapshot_capture_unified_root_ordinary_graph(&[(
                "__snapshot_object".into(),
                source.object_get(global, "__snapshot_object"),
            )])
            .unwrap();
        assert_eq!(graph.ordinary_nodes.len(), 2);
        assert_eq!(graph.closures.len(), 1);
        assert!(matches!(
            graph.ordinary_nodes[0]
                .properties
                .iter()
                .find(|property| property.key == "fn")
                .map(|property| &property.value),
            Some(super::StartupSnapshotRootValue::Closure(0))
        ));
    }

    #[test]
    fn unified_root_materialization_rebinds_closure_edges_in_collections_and_arrays() {
        let graph = super::StartupSnapshotUnifiedRootValueGraph {
            roots: vec![
                super::StartupSnapshotRootBinding {
                    global_name: "__snapshot_values".into(),
                    value: super::StartupSnapshotRootValue::OrdinaryNode(0),
                },
                super::StartupSnapshotRootBinding {
                    global_name: "__snapshot_map".into(),
                    value: super::StartupSnapshotRootValue::OrdinaryNode(1),
                },
                super::StartupSnapshotRootBinding {
                    global_name: "__snapshot_set".into(),
                    value: super::StartupSnapshotRootValue::OrdinaryNode(2),
                },
            ],
            ordinary_nodes: vec![
                super::StartupSnapshotUnifiedRootOrdinaryObject {
                    is_array: true,
                    is_map: false,
                    is_set: false,
                    prototype: super::StartupSnapshotImagePrototype::DefaultOrdinary,
                    extensible: true,
                    dense_elements: vec![super::StartupSnapshotRootValue::Closure(0)],
                    map_entries: vec![],
                    set_entries: vec![],
                    buffer_bytes: None,
                    properties: vec![],
                },
                super::StartupSnapshotUnifiedRootOrdinaryObject {
                    is_array: false,
                    is_map: true,
                    is_set: false,
                    prototype: super::StartupSnapshotImagePrototype::DefaultOrdinary,
                    extensible: true,
                    dense_elements: vec![],
                    map_entries: vec![super::StartupSnapshotUnifiedRootMapEntry {
                        key: super::StartupSnapshotRootValue::Data(
                            super::StartupSnapshotDataValue::String("key".into()),
                        ),
                        value: super::StartupSnapshotRootValue::Closure(0),
                    }],
                    set_entries: vec![],
                    buffer_bytes: None,
                    properties: vec![],
                },
                super::StartupSnapshotUnifiedRootOrdinaryObject {
                    is_array: false,
                    is_map: false,
                    is_set: true,
                    prototype: super::StartupSnapshotImagePrototype::DefaultOrdinary,
                    extensible: true,
                    dense_elements: vec![],
                    map_entries: vec![],
                    set_entries: vec![super::StartupSnapshotRootValue::Closure(0)],
                    buffer_bytes: None,
                    properties: vec![],
                },
            ],
            closures: vec![super::StartupSnapshotClosureCellGroupClosure {
                source: "function snapshotFn() { return 23; }".into(),
                display_name: "snapshotFn".into(),
                declaration_origin: None,
                capture_names: vec![],
                capture_cells: vec![],
                capture_bindings: vec![],
                capture_origins: vec![],
                properties: vec![],
            }],
            cells: vec![],
            regexps: vec![],
            perf_observers: vec![],
            weak_refs: vec![],
        };
        let mut target = Runtime::new();
        target.install_intrinsics();
        let roots = target
            .startup_snapshot_materialize_unified_root_graph(&graph)
            .unwrap();
        let Value::Object(array) = roots[0].1 else {
            panic!("array root must materialize");
        };
        let function = target.object_get(array, "0");
        assert_eq!(
            target
                .call_function(function.clone(), Value::Undefined, vec![])
                .unwrap(),
            Value::Number(23.0)
        );
        let Value::Object(map) = roots[1].1 else {
            panic!("map root must materialize");
        };
        let get = target.object_get(map, "get");
        let mapped = target
            .call_function(
                get,
                Value::Object(map),
                vec![Value::String(std::rc::Rc::new(super::JsString::from(
                    "key",
                )))],
            )
            .unwrap();
        assert_eq!(mapped, function);
        let Value::Object(set) = roots[2].1 else {
            panic!("set root must materialize");
        };
        let has = target.object_get(set, "has");
        assert_eq!(
            target
                .call_function(has, Value::Object(set), vec![function])
                .unwrap(),
            Value::Boolean(true)
        );
    }

    #[test]
    fn unified_root_materialization_rehydrates_regexp_identity_and_last_index() {
        let graph = super::StartupSnapshotUnifiedRootValueGraph {
            roots: vec![
                super::StartupSnapshotRootBinding {
                    global_name: "first".into(),
                    value: super::StartupSnapshotRootValue::RegExpNode(0),
                },
                super::StartupSnapshotRootBinding {
                    global_name: "second".into(),
                    value: super::StartupSnapshotRootValue::RegExpNode(0),
                },
            ],
            ordinary_nodes: vec![],
            closures: vec![],
            cells: vec![],
            regexps: vec![super::StartupSnapshotRegExpValue {
                source: "a+".into(),
                flags: "g".into(),
                last_index: 2,
            }],
            perf_observers: vec![],
            weak_refs: vec![],
        };
        let mut target = Runtime::new();
        target.install_intrinsics();
        let roots = target
            .startup_snapshot_materialize_unified_root_graph(&graph)
            .unwrap();
        assert_eq!(roots[0].1, roots[1].1);
        let Value::Object(regexp) = roots[0].1 else {
            panic!("RegExp root must materialize");
        };
        let InternalKind::RegExp(internals) = &target.obj(regexp).internal_kind else {
            panic!("target must allocate a native RegExp");
        };
        assert_eq!(internals.source.as_str(), "a+");
        assert_eq!(internals.flags.as_str(), "g");
        assert_eq!(target.object_get(regexp, "lastIndex"), Value::Number(2.0));
    }
}
