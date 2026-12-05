
use crate::op::{decode_i32, decode_u16, decode_u32, instruction_len_at, op_from_byte, Op};
use crate::{
    lazy_function_source_fingerprint, BindingOrigin, BindingOriginKind, CallMethodSite,
    CompiledModule, Constant, ConstantsPool, FunctionProto, LocalDescriptor, UpvalueDescriptor,
};
use std::collections::BTreeMap;
use std::rc::Rc;

pub const STARTUP_SNAPSHOT_MAX_FUNCTION_BYTECODE: usize = 64 * 1024;
const FUNCTION_RECORD_MAGIC: &[u8; 4] = b"CSFR";
const FUNCTION_RECORD_VERSION: u8 = 3;
const FUNCTION_RECORD_VERSION_WITH_CLASS_CONSTRUCTOR: u8 = 3;
const FUNCTION_RECORD_VERSION_WITH_METHOD: u8 = 2;
const FUNCTION_RECORD_VERSION_LEGACY: u8 = 1;
const CLOSURE_FAMILY_PROTO_RECORD_MAGIC: &[u8; 4] = b"CSFP";
const CLOSURE_FAMILY_PROTO_RECORD_VERSION: u8 = 1;
const FUNCTION_FRAME_RECORD_MAGIC: &[u8; 4] = b"CSFF";
const FUNCTION_FRAME_RECORD_VERSION: u8 = 9;
const FUNCTION_FRAME_RECORD_VERSION_WITH_CATCH_PARAMETERS: u8 = 9;
const FUNCTION_FRAME_RECORD_VERSION_WITH_REST_PARAMETER: u8 = 8;
const FUNCTION_FRAME_RECORD_VERSION_WITH_CLASS_CONSTRUCTOR: u8 = 7;
const FUNCTION_FRAME_RECORD_VERSION_WITH_METHOD: u8 = 6;
const FUNCTION_FRAME_RECORD_VERSION_WITH_PARAM_PROLOGUE: u8 = 5;
const FUNCTION_FRAME_RECORD_VERSION_WITH_LITERALS: u8 = 4;
const FUNCTION_FRAME_RECORD_VERSION_WITH_CALL_METHOD_SITES: u8 = 3;
const FUNCTION_FRAME_RECORD_VERSION_WITH_UPVALUES: u8 = 2;
const FUNCTION_FRAME_RECORD_VERSION_LEGACY: u8 = 1;
const SCRIPT_RECORD_MAGIC: &[u8; 4] = b"CSSR";
const SCRIPT_RECORD_VERSION: u8 = 1;

const SCRIPT_FACTORY_RECORD_MAGIC: &[u8; 4] = b"CSFX";
const SCRIPT_FACTORY_RECORD_VERSION: u8 = 1;
const MAX_FUNCTION_RECORD_STRING: usize = 64 * 1024;
const MAX_FUNCTION_RECORD_CONSTANTS: usize = u16::MAX as usize;
const MAX_FUNCTION_RECORD_UPVALUES: usize = u16::MAX as usize;
const MAX_FUNCTION_RECORD_CALL_METHOD_SITES: usize = u16::MAX as usize;
const MAX_FUNCTION_RECORD_ORIGINS: usize = u16::MAX as usize;
const MAX_ORIGIN_LEXICAL_PATH: usize = 1024;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum StartupSnapshotDataConstantKey {
    Number(u64),
    BigInt(String),
    String(String),
    WtfString(Vec<u16>),
    Regex { body: String, flags: String },
}

fn startup_snapshot_data_constant_key(
    constant: &Constant,
) -> Result<StartupSnapshotDataConstantKey, StartupSnapshotFunctionRecordError> {
    match constant {
        Constant::Number(value) => Ok(StartupSnapshotDataConstantKey::Number(value.to_bits())),
        Constant::BigInt(value) => Ok(StartupSnapshotDataConstantKey::BigInt(value.clone())),
        Constant::String(value) => Ok(StartupSnapshotDataConstantKey::String(value.clone())),
        Constant::WtfString(value) => Ok(StartupSnapshotDataConstantKey::WtfString(value.clone())),
        Constant::Regex { body, flags } => Ok(StartupSnapshotDataConstantKey::Regex {
            body: body.clone(),
            flags: flags.clone(),
        }),
        Constant::Function(_) | Constant::LazyFunction(_) => {
            Err(StartupSnapshotFunctionRecordError::NestedConstant)
        }
    }
}

fn startup_snapshot_validate_data_constant_slots(
    constants: impl IntoIterator<Item = (usize, Constant)>,
) -> Result<(), StartupSnapshotFunctionRecordError> {
    let mut seen = BTreeMap::new();
    for (index, constant) in constants {
        let key = startup_snapshot_data_constant_key(&constant)?;
        if seen.insert(key, index).is_some() {
            return Err(StartupSnapshotFunctionRecordError::DuplicateConstant);
        }
    }
    Ok(())
}
const MAX_SCRIPT_SOURCE_MAP_ENTRIES: usize = 64 * 1024;
const MAX_SCRIPT_RECORD_LOCALS: usize = u16::MAX as usize;
const MAX_SCRIPT_RECORD_SECTION: usize = 1024 * 1024;

const MAX_FUNCTION_FRAME_DEPTH: usize = 32;
const MAX_FUNCTION_FRAME_NODES: usize = 1024;
const MAX_FUNCTION_FRAME_RECORD_BYTES: usize = 1024 * 1024;

#[derive(Default)]
struct FunctionFrameTreeBudget {
    nodes: usize,
    bytecode_bytes: usize,
}

impl FunctionFrameTreeBudget {
    fn enter(
        &mut self,
        depth: usize,
        bytecode_len: usize,
    ) -> Result<(), StartupSnapshotFunctionRecordError> {
        if depth >= MAX_FUNCTION_FRAME_DEPTH {
            return Err(StartupSnapshotFunctionRecordError::TooDeep);
        }
        self.nodes = self
            .nodes
            .checked_add(1)
            .ok_or(StartupSnapshotFunctionRecordError::TooManyFrames)?;
        if self.nodes > MAX_FUNCTION_FRAME_NODES {
            return Err(StartupSnapshotFunctionRecordError::TooManyFrames);
        }
        self.bytecode_bytes = self.bytecode_bytes.checked_add(bytecode_len).ok_or(
            StartupSnapshotFunctionRecordError::Bytecode(StartupSnapshotBytecodeError::TooLarge),
        )?;
        if self.bytecode_bytes > MAX_FUNCTION_FRAME_RECORD_BYTES {
            if matches!(
                std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                Ok("1")
            ) {
                eprintln!(
                    "CRUFT_STARTUP_SNAPSHOT_TRACE rejection=frame_tree_budget depth={depth} nodes={} bytecode_bytes={} max_bytes={MAX_FUNCTION_FRAME_RECORD_BYTES}",
                    self.nodes,
                    self.bytecode_bytes,
                );
            }
            return Err(StartupSnapshotFunctionRecordError::Bytecode(
                StartupSnapshotBytecodeError::TooLarge,
            ));
        }
        Ok(())
    }
}

pub fn encode_startup_snapshot_source_map(
    entries: &[(usize, rusty_js_ast::Span)],
) -> Result<Vec<u8>, StartupSnapshotBytecodeError> {
    if entries.len() > MAX_SCRIPT_SOURCE_MAP_ENTRIES {
        return Err(StartupSnapshotBytecodeError::TooLarge);
    }
    let mut out = Vec::with_capacity(4 + entries.len() * 12);
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (pc, span) in entries {
        let pc = u32::try_from(*pc).map_err(|_| StartupSnapshotBytecodeError::TooLarge)?;
        out.extend_from_slice(&pc.to_le_bytes());
        out.extend_from_slice(&(span.start() as u32).to_le_bytes());
        out.extend_from_slice(&(span.end() as u32).to_le_bytes());
    }
    Ok(out)
}

pub fn decode_startup_snapshot_source_map(
    bytes: &[u8],
) -> Result<Vec<(usize, rusty_js_ast::Span)>, StartupSnapshotBytecodeError> {
    if bytes.len() < 4 {
        return Err(StartupSnapshotBytecodeError::TruncatedInstruction { offset: 0 });
    }
    let count = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    if count > MAX_SCRIPT_SOURCE_MAP_ENTRIES || bytes.len() != 4 + count.saturating_mul(12) {
        return Err(StartupSnapshotBytecodeError::TruncatedInstruction { offset: 0 });
    }
    let mut entries = Vec::with_capacity(count);
    for index in 0..count {
        let offset = 4 + index * 12;
        let pc = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        let start = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let end = u32::from_le_bytes(bytes[offset + 8..offset + 12].try_into().unwrap()) as usize;
        if end < start {
            return Err(StartupSnapshotBytecodeError::TruncatedInstruction { offset });
        }
        entries.push((pc, rusty_js_ast::Span::new(start, end)));
    }
    Ok(entries)
}

pub fn encode_startup_snapshot_line_starts(
    lines: &[u32],
) -> Result<Vec<u8>, StartupSnapshotBytecodeError> {
    if lines.len() > MAX_SCRIPT_SOURCE_MAP_ENTRIES {
        return Err(StartupSnapshotBytecodeError::TooLarge);
    }
    let mut out = Vec::with_capacity(4 + lines.len() * 4);
    out.extend_from_slice(&(lines.len() as u32).to_le_bytes());
    for line in lines {
        out.extend_from_slice(&line.to_le_bytes());
    }
    Ok(out)
}

pub fn decode_startup_snapshot_line_starts(
    bytes: &[u8],
) -> Result<Vec<u32>, StartupSnapshotBytecodeError> {
    if bytes.len() < 4 {
        return Err(StartupSnapshotBytecodeError::TruncatedInstruction { offset: 0 });
    }
    let count = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    if count > MAX_SCRIPT_SOURCE_MAP_ENTRIES || bytes.len() != 4 + count.saturating_mul(4) {
        return Err(StartupSnapshotBytecodeError::TruncatedInstruction { offset: 0 });
    }
    let mut lines = Vec::with_capacity(count);
    let mut previous = None;
    for index in 0..count {
        let line = u32::from_le_bytes(bytes[4 + index * 4..8 + index * 4].try_into().unwrap());
        if previous.is_some_and(|prior| line < prior) {
            return Err(StartupSnapshotBytecodeError::TruncatedInstruction {
                offset: 4 + index * 4,
            });
        }
        previous = Some(line);
        lines.push(line);
    }
    Ok(lines)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotBytecodeError {
    Empty,
    TooLarge,
    UnknownOpcode { offset: usize, opcode: u8 },
    TruncatedInstruction { offset: usize },
    UnsupportedOpcode { offset: usize, opcode: Op },
    ConstantOutOfRange { offset: usize, index: u16 },
    LocalOutOfRange { offset: usize, index: u16 },
    UpvalueOutOfRange { offset: usize, index: u16 },
    MissingTerminalReturn,
    StackUnderflow { offset: usize },
    HandlerUnderflow { offset: usize },
    InvalidJumpTarget { offset: usize },
    StackDepthMismatch { offset: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotScriptBytecodeError {
    Bytecode(StartupSnapshotBytecodeError),
    LocalOutOfRange { offset: usize, index: u16 },
    LiteralOutOfRange { offset: usize, index: u32 },
    StackUnderflow { offset: usize, opcode: Op },
    MissingTerminalReturn,
    SourceMapOutOfRange { pc: usize, start: usize, end: usize },
    LineStartOutOfRange { offset: u32 },
}

#[derive(Debug, Clone)]
pub struct StartupSnapshotScriptRecord {
    pub bytecode: Vec<u8>,
    pub constants: Vec<Constant>,
    pub literals: Vec<Constant>,
    pub locals: Vec<LocalDescriptor>,
    pub source_map: Vec<(usize, rusty_js_ast::Span)>,
    pub source_text: Option<String>,
    pub strict: bool,
    pub line_starts: Vec<u32>,
    pub eval_var_env_is_global: bool,
    pub global_env_alias: bool,
    pub script_var_deletable: bool,
    pub eval_expression_completion_return: bool,
}

#[derive(Debug, Clone)]
pub struct StartupSnapshotScriptFactoryRecord {
    pub bytecode: Vec<u8>,
    pub constants: Vec<StartupSnapshotFrameConstant>,
    pub source_map: Vec<(usize, rusty_js_ast::Span)>,
    pub source_text: Option<String>,
    pub strict: bool,
    pub line_starts: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotScriptRecordError {
    Bytecode(StartupSnapshotScriptBytecodeError),
    Codec(StartupSnapshotFunctionRecordError),
    NestedConstant,
    DuplicateConstant,
    UnsupportedModuleState,
    TooManyLocals,
    MalformedRecord,
    ForeignRecord,
}

impl StartupSnapshotScriptRecord {

    pub fn encode(&self) -> Result<Vec<u8>, StartupSnapshotScriptRecordError> {
        if self.locals.len() > MAX_SCRIPT_RECORD_LOCALS {
            return Err(StartupSnapshotScriptRecordError::TooManyLocals);
        }
        self.clone().materialize()?;

        let source_map = encode_startup_snapshot_source_map(&self.source_map).map_err(|error| {
            StartupSnapshotScriptRecordError::Bytecode(
                StartupSnapshotScriptBytecodeError::Bytecode(error),
            )
        })?;
        let line_starts =
            encode_startup_snapshot_line_starts(&self.line_starts).map_err(|error| {
                StartupSnapshotScriptRecordError::Bytecode(
                    StartupSnapshotScriptBytecodeError::Bytecode(error),
                )
            })?;
        let mut out = Vec::new();
        out.extend_from_slice(SCRIPT_RECORD_MAGIC);
        out.push(SCRIPT_RECORD_VERSION);
        out.push(
            u8::from(self.strict)
                | (u8::from(self.eval_var_env_is_global) << 1)
                | (u8::from(self.global_env_alias) << 2)
                | (u8::from(self.script_var_deletable) << 3)
                | (u8::from(self.eval_expression_completion_return) << 4),
        );
        put_bytes(&mut out, &self.bytecode).map_err(StartupSnapshotScriptRecordError::Codec)?;
        put_constants(&mut out, &self.constants)?;
        put_constants(&mut out, &self.literals)?;
        put_locals(&mut out, &self.locals).map_err(StartupSnapshotScriptRecordError::Codec)?;
        match &self.source_text {
            Some(source) => {
                out.push(1);
                put_string(&mut out, source).map_err(StartupSnapshotScriptRecordError::Codec)?;
            }
            None => out.push(0),
        }
        put_sized_bytes(&mut out, &source_map, MAX_SCRIPT_RECORD_SECTION)?;
        put_sized_bytes(&mut out, &line_starts, MAX_SCRIPT_RECORD_SECTION)?;
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, StartupSnapshotScriptRecordError> {
        let mut input = RecordReader::new(bytes);
        if input
            .take(4)
            .map_err(StartupSnapshotScriptRecordError::Codec)?
            != SCRIPT_RECORD_MAGIC
            || input
                .u8()
                .map_err(StartupSnapshotScriptRecordError::Codec)?
                != SCRIPT_RECORD_VERSION
        {
            return Err(StartupSnapshotScriptRecordError::ForeignRecord);
        }
        let flags = input
            .u8()
            .map_err(StartupSnapshotScriptRecordError::Codec)?;
        if flags & !0b1_1111 != 0 {
            return Err(StartupSnapshotScriptRecordError::MalformedRecord);
        }
        let bytecode = input
            .bytes()
            .map_err(StartupSnapshotScriptRecordError::Codec)?;
        let constants = read_constants(&mut input)?;
        let literals = read_constants(&mut input)?;
        let locals = read_locals(&mut input).map_err(StartupSnapshotScriptRecordError::Codec)?;
        let source_text = match input
            .u8()
            .map_err(StartupSnapshotScriptRecordError::Codec)?
        {
            0 => None,
            1 => Some(
                input
                    .string()
                    .map_err(StartupSnapshotScriptRecordError::Codec)?,
            ),
            _ => return Err(StartupSnapshotScriptRecordError::MalformedRecord),
        };
        let source_map = decode_startup_snapshot_source_map(
            &input
                .sized_bytes(MAX_SCRIPT_RECORD_SECTION)
                .map_err(StartupSnapshotScriptRecordError::Codec)?,
        )
        .map_err(|error| {
            StartupSnapshotScriptRecordError::Bytecode(
                StartupSnapshotScriptBytecodeError::Bytecode(error),
            )
        })?;
        let line_starts = decode_startup_snapshot_line_starts(
            &input
                .sized_bytes(MAX_SCRIPT_RECORD_SECTION)
                .map_err(StartupSnapshotScriptRecordError::Codec)?,
        )
        .map_err(|error| {
            StartupSnapshotScriptRecordError::Bytecode(
                StartupSnapshotScriptBytecodeError::Bytecode(error),
            )
        })?;
        if !input.is_empty() {
            return Err(StartupSnapshotScriptRecordError::MalformedRecord);
        }
        let record = Self {
            bytecode,
            constants,
            literals,
            locals,
            source_map,
            source_text,
            strict: flags & 1 != 0,
            line_starts,
            eval_var_env_is_global: flags & 2 != 0,
            global_env_alias: flags & 4 != 0,
            script_var_deletable: flags & 8 != 0,
            eval_expression_completion_return: flags & 16 != 0,
        };
        record.clone().materialize()?;
        Ok(record)
    }

    pub fn capture(module: &CompiledModule) -> Result<Self, StartupSnapshotScriptRecordError> {
        if !module.catch_param_names.is_empty()
            || !module.call_method_sites.is_empty()
            || !module.eval_outer_locals.is_empty()
            || !module.module_hoisted_functions.is_empty()
            || !module.imports.is_empty()
            || !module.module_requests.is_empty()
            || !module.exports.is_empty()
            || !module.reexport_sources.is_empty()
            || !module.side_effect_imports.is_empty()
            || !module.construct_tags.is_empty()
        {
            return Err(StartupSnapshotScriptRecordError::UnsupportedModuleState);
        }
        let constants = module.constants.entries().to_vec();
        let literals = module.constants.literals().to_vec();
        for constant in constants.iter().chain(literals.iter()) {
            if matches!(constant, Constant::Function(_) | Constant::LazyFunction(_)) {
                return Err(StartupSnapshotScriptRecordError::NestedConstant);
            }
        }
        let mut rebuilt = ConstantsPool::new();
        for (index, constant) in constants.iter().cloned().enumerate() {
            if rebuilt.intern_u32(constant) != index as u32 {
                return Err(StartupSnapshotScriptRecordError::DuplicateConstant);
            }
        }
        for (index, constant) in literals.iter().cloned().enumerate() {
            if rebuilt.intern_literal(constant) != index as u32 {
                return Err(StartupSnapshotScriptRecordError::DuplicateConstant);
            }
        }
        validate_startup_snapshot_script_bytecode(
            &module.bytecode,
            constants.len(),
            literals.len(),
            module.locals.len(),
        )
        .map_err(StartupSnapshotScriptRecordError::Bytecode)?;
        validate_startup_snapshot_script_provenance(
            &module.bytecode,
            &module.source_map,
            module.source_text.as_deref().map(String::as_str),
            &module.line_starts,
        )
        .map_err(StartupSnapshotScriptRecordError::Bytecode)?;
        Ok(Self {
            bytecode: module.bytecode.clone(),
            constants,
            literals,
            locals: module.locals.clone(),
            source_map: module.source_map.clone(),
            source_text: module.source_text.as_ref().map(|source| (**source).clone()),
            strict: module.strict,
            line_starts: module.line_starts.clone(),
            eval_var_env_is_global: module.eval_var_env_is_global,
            global_env_alias: module.global_env_alias,
            script_var_deletable: module.script_var_deletable,
            eval_expression_completion_return: module.eval_expression_completion_return,
        })
    }

    pub fn materialize(self) -> Result<CompiledModule, StartupSnapshotScriptRecordError> {
        let mut constants = ConstantsPool::new();
        for (index, constant) in self.constants.iter().cloned().enumerate() {
            if matches!(constant, Constant::Function(_) | Constant::LazyFunction(_))
                || constants.intern_u32(constant) != index as u32
            {
                return Err(StartupSnapshotScriptRecordError::DuplicateConstant);
            }
        }
        for (index, constant) in self.literals.iter().cloned().enumerate() {
            if matches!(constant, Constant::Function(_) | Constant::LazyFunction(_))
                || constants.intern_literal(constant) != index as u32
            {
                return Err(StartupSnapshotScriptRecordError::DuplicateConstant);
            }
        }
        validate_startup_snapshot_script_bytecode(
            &self.bytecode,
            self.constants.len(),
            self.literals.len(),
            self.locals.len(),
        )
        .map_err(StartupSnapshotScriptRecordError::Bytecode)?;
        validate_startup_snapshot_script_provenance(
            &self.bytecode,
            &self.source_map,
            self.source_text.as_deref(),
            &self.line_starts,
        )
        .map_err(StartupSnapshotScriptRecordError::Bytecode)?;
        let binding_origins = vec![None; self.locals.len()];
        Ok(CompiledModule {
            bytecode: self.bytecode,
            constants,
            locals: self.locals,
            binding_origins,
            catch_param_names: Vec::new(),
            source_map: self.source_map,
            call_method_sites: Vec::new(),
            source_text: self.source_text.map(std::rc::Rc::new),
            strict: self.strict,
            eval_outer_locals: Vec::new(),
            module_hoisted_functions: Vec::new(),
            imports: Vec::new(),
            module_requests: Vec::new(),
            exports: Vec::new(),
            reexport_sources: Vec::new(),
            side_effect_imports: Vec::new(),
            construct_tags: Vec::new(),
            line_starts: self.line_starts,
            eval_var_env_is_global: self.eval_var_env_is_global,
            global_env_alias: self.global_env_alias,
            script_var_deletable: self.script_var_deletable,
            eval_expression_completion_return: self.eval_expression_completion_return,
        })
    }
}

impl StartupSnapshotScriptFactoryRecord {
    pub fn capture(module: &CompiledModule) -> Result<Self, StartupSnapshotScriptRecordError> {
        if !module.locals.is_empty()
            || !module.catch_param_names.is_empty()
            || !module.call_method_sites.is_empty()
            || !module.eval_outer_locals.is_empty()
            || !module.module_hoisted_functions.is_empty()
            || !module.imports.is_empty()
            || !module.module_requests.is_empty()
            || !module.exports.is_empty()
            || !module.reexport_sources.is_empty()
            || !module.side_effect_imports.is_empty()
            || !module.construct_tags.is_empty()
            || !module.constants.literals().is_empty()
            || !module.eval_expression_completion_return
        {
            return Err(StartupSnapshotScriptRecordError::UnsupportedModuleState);
        }
        let mut constants = Vec::with_capacity(module.constants.entries().len());
        for constant in module.constants.entries() {
            let constant = match constant {
                Constant::Function(proto) => StartupSnapshotFrameConstant::EagerFrame(Box::new(
                    StartupSnapshotFunctionFrameRecord::capture(proto)
                        .map_err(StartupSnapshotScriptRecordError::Codec)?,
                )),

                Constant::LazyFunction(lazy) => StartupSnapshotFrameConstant::EagerFrame(Box::new(
                    StartupSnapshotFunctionFrameRecord::capture(&lazy.proto_rc())
                        .map_err(StartupSnapshotScriptRecordError::Codec)?,
                )),
                value => StartupSnapshotFrameConstant::Value(value.clone()),
            };
            constants.push(constant);
        }
        let record = Self {
            bytecode: module.bytecode.clone(),
            constants,
            source_map: module.source_map.clone(),
            source_text: module.source_text.as_ref().map(|source| (**source).clone()),
            strict: module.strict,
            line_starts: module.line_starts.clone(),
        };
        record.validate()?;
        Ok(record)
    }

    pub fn encode(&self) -> Result<Vec<u8>, StartupSnapshotScriptRecordError> {
        self.clone().materialize()?;
        let source_map = encode_startup_snapshot_source_map(&self.source_map).map_err(|error| {
            StartupSnapshotScriptRecordError::Bytecode(
                StartupSnapshotScriptBytecodeError::Bytecode(error),
            )
        })?;
        let line_starts =
            encode_startup_snapshot_line_starts(&self.line_starts).map_err(|error| {
                StartupSnapshotScriptRecordError::Bytecode(
                    StartupSnapshotScriptBytecodeError::Bytecode(error),
                )
            })?;
        if self.constants.len() > MAX_FUNCTION_RECORD_CONSTANTS {
            return Err(StartupSnapshotScriptRecordError::Codec(
                StartupSnapshotFunctionRecordError::TooManyConstants,
            ));
        }
        let mut out = Vec::new();
        out.extend_from_slice(SCRIPT_FACTORY_RECORD_MAGIC);
        out.push(SCRIPT_FACTORY_RECORD_VERSION);
        out.push(u8::from(self.strict));
        put_bytes(&mut out, &self.bytecode).map_err(StartupSnapshotScriptRecordError::Codec)?;
        out.extend_from_slice(&(self.constants.len() as u16).to_le_bytes());
        for constant in &self.constants {
            match constant {
                StartupSnapshotFrameConstant::Value(value) => {
                    out.push(0);
                    put_constant(&mut out, value)
                        .map_err(StartupSnapshotScriptRecordError::Codec)?;
                }
                StartupSnapshotFrameConstant::EagerLeaf(record) => {
                    out.push(1);
                    put_frame_record_bytes(
                        &mut out,
                        &record
                            .encode()
                            .map_err(StartupSnapshotScriptRecordError::Codec)?,
                    )
                    .map_err(StartupSnapshotScriptRecordError::Codec)?;
                }
                StartupSnapshotFrameConstant::EagerFrame(record) => {
                    out.push(2);
                    put_frame_record_bytes(
                        &mut out,
                        &record
                            .encode()
                            .map_err(StartupSnapshotScriptRecordError::Codec)?,
                    )
                    .map_err(StartupSnapshotScriptRecordError::Codec)?;
                }
            }
        }
        match &self.source_text {
            Some(source) => {
                out.push(1);
                put_string(&mut out, source).map_err(StartupSnapshotScriptRecordError::Codec)?;
            }
            None => out.push(0),
        }
        put_sized_bytes(&mut out, &source_map, MAX_SCRIPT_RECORD_SECTION)?;
        put_sized_bytes(&mut out, &line_starts, MAX_SCRIPT_RECORD_SECTION)?;
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, StartupSnapshotScriptRecordError> {
        let mut decode_phase_start = std::time::Instant::now();
        let mut trace_decode_phase = |phase: &str| {
            if matches!(
                std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE_INTERNAL").as_deref(),
                Ok("1")
            ) {
                eprintln!(
                    "CRUFT_STARTUP_SNAPSHOT_TRACE phase={phase} elapsed_ns={}",
                    decode_phase_start.elapsed().as_nanos()
                );
            }
            decode_phase_start = std::time::Instant::now();
        };
        let mut input = RecordReader::new(bytes);
        if input
            .take(4)
            .map_err(StartupSnapshotScriptRecordError::Codec)?
            != SCRIPT_FACTORY_RECORD_MAGIC
            || input
                .u8()
                .map_err(StartupSnapshotScriptRecordError::Codec)?
                != SCRIPT_FACTORY_RECORD_VERSION
        {
            return Err(StartupSnapshotScriptRecordError::ForeignRecord);
        }
        let flags = input
            .u8()
            .map_err(StartupSnapshotScriptRecordError::Codec)?;
        if flags & !1 != 0 {
            return Err(StartupSnapshotScriptRecordError::MalformedRecord);
        }
        let bytecode = input
            .bytes()
            .map_err(StartupSnapshotScriptRecordError::Codec)?;
        let constants_len = usize::from(
            input
                .u16()
                .map_err(StartupSnapshotScriptRecordError::Codec)?,
        );
        let mut constants = Vec::with_capacity(constants_len);
        for _ in 0..constants_len {
            constants.push(
                match input
                    .u8()
                    .map_err(StartupSnapshotScriptRecordError::Codec)?
                {
                    0 => StartupSnapshotFrameConstant::Value(
                        input
                            .constant()
                            .map_err(StartupSnapshotScriptRecordError::Codec)?,
                    ),
                    1 => StartupSnapshotFrameConstant::EagerLeaf(
                        StartupSnapshotFunctionRecord::decode(
                            &input
                                .frame_record_bytes()
                                .map_err(StartupSnapshotScriptRecordError::Codec)?,
                        )
                        .map_err(StartupSnapshotScriptRecordError::Codec)?,
                    ),
                    2 => StartupSnapshotFrameConstant::EagerFrame(Box::new(
                        StartupSnapshotFunctionFrameRecord::decode_structural(
                            &input
                                .frame_record_bytes()
                                .map_err(StartupSnapshotScriptRecordError::Codec)?,
                        )
                        .map_err(StartupSnapshotScriptRecordError::Codec)?,
                    )),
                    _ => return Err(StartupSnapshotScriptRecordError::MalformedRecord),
                },
            );
        }
        trace_decode_phase("restore.factory.constants");
        let source_text = match input
            .u8()
            .map_err(StartupSnapshotScriptRecordError::Codec)?
        {
            0 => None,
            1 => Some(
                input
                    .string()
                    .map_err(StartupSnapshotScriptRecordError::Codec)?,
            ),
            _ => return Err(StartupSnapshotScriptRecordError::MalformedRecord),
        };
        let source_map = decode_startup_snapshot_source_map(
            &input
                .sized_bytes(MAX_SCRIPT_RECORD_SECTION)
                .map_err(StartupSnapshotScriptRecordError::Codec)?,
        )
        .map_err(|error| {
            StartupSnapshotScriptRecordError::Bytecode(
                StartupSnapshotScriptBytecodeError::Bytecode(error),
            )
        })?;
        let line_starts = decode_startup_snapshot_line_starts(
            &input
                .sized_bytes(MAX_SCRIPT_RECORD_SECTION)
                .map_err(StartupSnapshotScriptRecordError::Codec)?,
        )
        .map_err(|error| {
            StartupSnapshotScriptRecordError::Bytecode(
                StartupSnapshotScriptBytecodeError::Bytecode(error),
            )
        })?;
        trace_decode_phase("restore.factory.metadata");
        if !input.is_empty() {
            return Err(StartupSnapshotScriptRecordError::MalformedRecord);
        }
        let record = Self {
            bytecode,
            constants,
            source_map,
            source_text,
            strict: flags & 1 != 0,
            line_starts,
        };
        record.validate()?;
        trace_decode_phase("restore.factory.structural_validate");
        record.validate_executable_admission()?;
        trace_decode_phase("restore.factory.executable_validate");
        Ok(record)
    }

    pub fn materialize(self) -> Result<CompiledModule, StartupSnapshotScriptRecordError> {
        self.validate()?;
        let mut constants = ConstantsPool::new();
        for (index, constant) in self.constants.into_iter().enumerate() {
            let constant = match constant {
                StartupSnapshotFrameConstant::Value(constant) => {
                    if matches!(constant, Constant::Function(_) | Constant::LazyFunction(_)) {
                        return Err(StartupSnapshotScriptRecordError::Codec(
                            StartupSnapshotFunctionRecordError::NestedConstant,
                        ));
                    }
                    constant
                }
                StartupSnapshotFrameConstant::EagerLeaf(record) => Constant::Function(
                    record
                        .materialize()
                        .map_err(StartupSnapshotScriptRecordError::Codec)?,
                ),
                StartupSnapshotFrameConstant::EagerFrame(record) => Constant::Function(
                    record
                        .materialize()
                        .map_err(StartupSnapshotScriptRecordError::Codec)?,
                ),
            };
            if constants.intern_u32(constant) != index as u32 {
                return Err(StartupSnapshotScriptRecordError::DuplicateConstant);
            }
        }
        Ok(CompiledModule {
            bytecode: self.bytecode,
            constants,
            locals: Vec::new(),
            binding_origins: Vec::new(),
            catch_param_names: Vec::new(),
            source_map: self.source_map,
            call_method_sites: Vec::new(),
            source_text: self.source_text.map(Rc::new),
            strict: self.strict,
            eval_outer_locals: Vec::new(),
            module_hoisted_functions: Vec::new(),
            imports: Vec::new(),
            module_requests: Vec::new(),
            exports: Vec::new(),
            reexport_sources: Vec::new(),
            side_effect_imports: Vec::new(),
            construct_tags: Vec::new(),
            line_starts: self.line_starts,
            eval_var_env_is_global: false,
            global_env_alias: false,
            script_var_deletable: false,
            eval_expression_completion_return: true,
        })
    }

    fn validate(&self) -> Result<(), StartupSnapshotScriptRecordError> {
        if self.bytecode.len() != 4
            || self.bytecode[0] != Op::MakeClosure as u8
            || self.bytecode[3] != Op::Return as u8
        {
            return Err(StartupSnapshotScriptRecordError::MalformedRecord);
        }
        let index = usize::from(decode_u16(&self.bytecode, 1));
        if !matches!(
            self.constants.get(index),
            Some(
                StartupSnapshotFrameConstant::EagerLeaf(_)
                    | StartupSnapshotFrameConstant::EagerFrame(_)
            )
        ) {
            return Err(StartupSnapshotScriptRecordError::Codec(
                StartupSnapshotFunctionRecordError::FrameClosureConstant,
            ));
        }
        for constant in &self.constants {
            match constant {
                StartupSnapshotFrameConstant::Value(value) => {
                    if matches!(value, Constant::Function(_) | Constant::LazyFunction(_)) {
                        return Err(StartupSnapshotScriptRecordError::Codec(
                            StartupSnapshotFunctionRecordError::NestedConstant,
                        ));
                    }
                }
                StartupSnapshotFrameConstant::EagerLeaf(_) => {

                }
                StartupSnapshotFrameConstant::EagerFrame(_) => {

                }
            }
        }
        validate_startup_snapshot_script_provenance(
            &self.bytecode,
            &self.source_map,
            self.source_text.as_deref(),
            &self.line_starts,
        )
        .map_err(StartupSnapshotScriptRecordError::Bytecode)
    }

    fn validate_executable_admission(&self) -> Result<(), StartupSnapshotScriptRecordError> {
        let mut seen = BTreeMap::new();
        for (index, constant) in self.constants.iter().enumerate() {
            match constant {
                StartupSnapshotFrameConstant::Value(value) => {
                    let key = startup_snapshot_data_constant_key(value)
                        .map_err(StartupSnapshotScriptRecordError::Codec)?;
                    if seen.insert(key, index).is_some() {
                        return Err(StartupSnapshotScriptRecordError::DuplicateConstant);
                    }
                }
                StartupSnapshotFrameConstant::EagerLeaf(record) => record
                    .validate_executable_admission()
                    .map_err(StartupSnapshotScriptRecordError::Codec)?,
                StartupSnapshotFrameConstant::EagerFrame(record) => record
                    .validate_executable_admission()
                    .map_err(StartupSnapshotScriptRecordError::Codec)?,
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct StartupSnapshotFunctionRecord {
    pub bytecode: Vec<u8>,
    pub constants: Vec<Constant>,
    pub params: u16,
    pub display_name: String,
    pub function_length: u16,
    pub has_simple_parameters: bool,
    pub upvalues: Vec<UpvalueDescriptor>,
    pub is_async: bool,
    pub strict: bool,
    pub is_method: bool,
    pub is_class_constructor: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartupSnapshotFunctionRecordError {
    Bytecode(StartupSnapshotBytecodeError),
    Locals,
    CatchParameters,
    SpecialParameterSlots,
    NonzeroParamPrologue,
    InvalidParamPrologue,
    UnsupportedFunctionKind,
    Provenance,
    NestedConstant,

    NestedFrameRequired,

    FrameClosureConstant,
    DuplicateConstant,
    MalformedRecord,
    ForeignRecord,
    UnsupportedConstant,
    StringTooLarge,
    TooManyConstants,
    TooManyLocals,
    TooManyUpvalues,
    MissingOrigin,
    TooManyOrigins,
    TooManyFrames,
    TooDeep,
    Origin,
}

#[derive(Debug, Clone)]
pub struct StartupSnapshotClosureFamilyProtoRecord {
    pub bytecode: Vec<u8>,
    pub constants: Vec<Constant>,
    pub params: u16,
    pub display_name: String,
    pub function_length: u16,
    pub has_simple_parameters: bool,
    pub upvalues: Vec<UpvalueDescriptor>,
    pub upvalue_binding_origins: Vec<BindingOrigin>,
    pub strict: bool,
}

#[derive(Debug, Clone)]
pub enum StartupSnapshotFrameConstant {
    Value(Constant),
    EagerLeaf(StartupSnapshotFunctionRecord),
    EagerFrame(Box<StartupSnapshotFunctionFrameRecord>),
}

#[derive(Debug, Clone)]
pub struct StartupSnapshotFunctionFrameRecord {
    pub bytecode: Vec<u8>,
    pub locals: Vec<LocalDescriptor>,
    pub catch_param_names: Vec<String>,

    pub upvalues: Vec<UpvalueDescriptor>,

    pub call_method_sites: Vec<CallMethodSite>,

    pub literals: Vec<Constant>,
    pub constants: Vec<StartupSnapshotFrameConstant>,
    pub params: u16,
    pub display_name: String,
    pub function_length: u16,
    pub has_simple_parameters: bool,
    pub param_prologue_end: usize,

    pub rest_param_slot: Option<u16>,
    pub strict: bool,
    pub is_method: bool,

    pub is_class_constructor: bool,
}

impl StartupSnapshotFunctionFrameRecord {
    pub fn capture(proto: &FunctionProto) -> Result<Self, StartupSnapshotFunctionRecordError> {
        let mut budget = FunctionFrameTreeBudget::default();
        let record = Self::capture_at_depth(proto, 0, &mut budget)?;
        record.validate_tree_links()?;
        Ok(record)
    }

    fn capture_at_depth(
        proto: &FunctionProto,
        depth: usize,
        budget: &mut FunctionFrameTreeBudget,
    ) -> Result<Self, StartupSnapshotFunctionRecordError> {
        budget.enter(depth, proto.bytecode.len())?;

        validate_startup_snapshot_param_prologue_end(&proto.bytecode, proto.param_prologue_end)?;
        if proto.arguments_slot.is_some()
            || proto.self_name_slot.is_some()
            || proto.self_name_is_immutable
            || (depth == 0 && !proto.upvalues.is_empty())
            || proto.is_generator
            || proto.is_async
            || proto.arguments_forbidden
        {
            if matches!(
                std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                Ok("1")
            ) {
                eprintln!(
                    "CRUFT_STARTUP_SNAPSHOT_TRACE rejection=function_kind name={:?} depth={} rest_param={} arguments_slot={} self_name_slot={} self_immutable={} root_upvalues={} generator={} async={} method={} arguments_forbidden={} class_constructor={}",
                    proto.display_name,
                    depth,
                    proto.rest_param_slot.is_some(),
                    proto.arguments_slot.is_some(),
                    proto.self_name_slot.is_some(),
                    proto.self_name_is_immutable,
                    depth == 0 && !proto.upvalues.is_empty(),
                    proto.is_generator,
                    proto.is_async,
                    proto.is_method,
                    proto.arguments_forbidden,
                    proto.is_class_constructor,
                );
            }
            return Err(StartupSnapshotFunctionRecordError::UnsupportedFunctionKind);
        }
        let constants = proto.constants.entries();
        let literals = proto.constants.literals();
        if literals
            .iter()
            .any(|constant| matches!(constant, Constant::Function(_) | Constant::LazyFunction(_)))
        {
            return Err(StartupSnapshotFunctionRecordError::NestedConstant);
        }
        if let Err(error) = validate_startup_snapshot_frame_bytecode(
            &proto.bytecode,
            constants.len(),
            literals.len(),
            proto.locals.len(),
            proto.upvalues.len(),
        ) {
            if matches!(
                std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                Ok("1")
            ) {
                eprintln!(
                    "CRUFT_STARTUP_SNAPSHOT_TRACE rejection=frame_bytecode name={:?} depth={} error={error:?} disassembly=\\n{}",
                    proto.display_name,
                    depth,
                    crate::disasm::disassemble_function_proto(proto),
                );
            }
            return Err(StartupSnapshotFunctionRecordError::Bytecode(error));
        }
        validate_startup_snapshot_class_constructor_frame(
            &proto.bytecode,
            proto.is_class_constructor,
        )?;
        validate_call_method_sites(&proto.bytecode, &proto.call_method_sites)?;
        let mut frame_constants = Vec::with_capacity(constants.len());
        for constant in constants {
            match constant {
                Constant::Function(nested) => {
                    match StartupSnapshotFunctionRecord::capture(nested) {
                        Ok(record) => {
                            frame_constants.push(StartupSnapshotFrameConstant::EagerLeaf(record))
                        }
                        Err(StartupSnapshotFunctionRecordError::NestedFrameRequired) => {
                            frame_constants.push(StartupSnapshotFrameConstant::EagerFrame(
                                Box::new(Self::capture_at_depth(nested, depth + 1, budget)?),
                            ))
                        }
                        Err(error) => return Err(error),
                    }
                }

                Constant::LazyFunction(lazy) => {
                    let nested = lazy.proto_rc();
                    match StartupSnapshotFunctionRecord::capture(&nested) {
                        Ok(record) => {
                            frame_constants.push(StartupSnapshotFrameConstant::EagerLeaf(record))
                        }
                        Err(StartupSnapshotFunctionRecordError::NestedFrameRequired) => {
                            frame_constants.push(StartupSnapshotFrameConstant::EagerFrame(
                                Box::new(Self::capture_at_depth(&nested, depth + 1, budget)?),
                            ))
                        }
                        Err(error) => return Err(error),
                    }
                }
                _ => frame_constants.push(StartupSnapshotFrameConstant::Value(constant.clone())),
            }
        }
        let mut offset = 0;
        while offset < proto.bytecode.len() {
            let opcode =
                op_from_byte(proto.bytecode[offset]).expect("frame bytecode was validated above");
            if matches!(opcode, Op::MakeClosure | Op::MakeArrow) {
                let index = usize::from(decode_u16(&proto.bytecode, offset + 1));
                if !matches!(
                    frame_constants.get(index),
                    Some(
                        StartupSnapshotFrameConstant::EagerLeaf(_)
                            | StartupSnapshotFrameConstant::EagerFrame(_)
                    )
                ) {
                    return Err(StartupSnapshotFunctionRecordError::FrameClosureConstant);
                }
            }
            offset += instruction_len_at(&proto.bytecode, offset)
                .expect("frame bytecode was validated above");
        }
        Ok(Self {
            bytecode: proto.bytecode.clone(),
            locals: proto.locals.clone(),
            catch_param_names: proto.catch_param_names.clone(),
            upvalues: proto.upvalues.clone(),
            call_method_sites: proto.call_method_sites.clone(),
            literals: literals.to_vec(),
            constants: frame_constants,
            params: proto.params,
            display_name: proto.display_name.clone(),
            function_length: proto.function_length,
            has_simple_parameters: proto.has_simple_parameters,
            param_prologue_end: proto.param_prologue_end,
            rest_param_slot: proto.rest_param_slot,
            strict: proto.strict,
            is_method: proto.is_method,
            is_class_constructor: proto.is_class_constructor,
        })
    }

    fn validate_executable_admission(&self) -> Result<(), StartupSnapshotFunctionRecordError> {
        self.validate_tree_links()?;
        let mut budget = FunctionFrameTreeBudget::default();
        self.validate_executable_admission_at_depth(0, &mut budget)
    }

    fn validate_executable_admission_at_depth(
        &self,
        depth: usize,
        budget: &mut FunctionFrameTreeBudget,
    ) -> Result<(), StartupSnapshotFunctionRecordError> {
        budget.enter(depth, self.bytecode.len())?;
        if self.catch_param_names.len() > self.locals.len()
            || self
                .catch_param_names
                .iter()
                .enumerate()
                .any(|(index, name)| {
                    !self.locals.iter().any(|local| local.name == *name)
                        || self.catch_param_names[..index]
                            .iter()
                            .any(|prior| prior == name)
                })
        {
            return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
        }
        if self.locals.len() > MAX_SCRIPT_RECORD_LOCALS {
            return Err(StartupSnapshotFunctionRecordError::TooManyLocals);
        }
        validate_startup_snapshot_frame_bytecode(
            &self.bytecode,
            self.constants.len(),
            self.literals.len(),
            self.locals.len(),
            self.upvalues.len(),
        )
        .map_err(StartupSnapshotFunctionRecordError::Bytecode)?;
        validate_startup_snapshot_class_constructor_frame(
            &self.bytecode,
            self.is_class_constructor,
        )?;
        validate_startup_snapshot_param_prologue_end(&self.bytecode, self.param_prologue_end)?;
        validate_startup_snapshot_rest_parameter(
            self.rest_param_slot,
            self.locals.len(),
            self.has_simple_parameters,
        )?;
        validate_call_method_sites(&self.bytecode, &self.call_method_sites)?;

        let mut seen = BTreeMap::new();
        for (index, constant) in self.constants.iter().enumerate() {
            match constant {
                StartupSnapshotFrameConstant::Value(value) => {
                    let key = startup_snapshot_data_constant_key(value)?;
                    if seen.insert(key, index).is_some() {
                        return Err(StartupSnapshotFunctionRecordError::DuplicateConstant);
                    }
                }
                StartupSnapshotFrameConstant::EagerLeaf(record) => {
                    record.validate_executable_admission()?;
                }
                StartupSnapshotFrameConstant::EagerFrame(record) => {
                    record.validate_executable_admission_at_depth(depth + 1, budget)?;
                }
            }
        }
        startup_snapshot_validate_data_constant_slots(self.literals.iter().cloned().enumerate())?;

        let mut offset = 0;
        while offset < self.bytecode.len() {
            let opcode =
                op_from_byte(self.bytecode[offset]).expect("frame bytecode was validated above");
            if matches!(opcode, Op::MakeClosure | Op::MakeArrow) {
                let index = usize::from(decode_u16(&self.bytecode, offset + 1));
                if !matches!(
                    self.constants.get(index),
                    Some(
                        StartupSnapshotFrameConstant::EagerLeaf(_)
                            | StartupSnapshotFrameConstant::EagerFrame(_)
                    )
                ) {
                    return Err(StartupSnapshotFunctionRecordError::FrameClosureConstant);
                }
            }
            offset += instruction_len_at(&self.bytecode, offset)
                .expect("frame bytecode was validated above");
        }
        Ok(())
    }

    pub fn materialize(self) -> Result<Rc<FunctionProto>, StartupSnapshotFunctionRecordError> {
        self.validate_tree_links()?;
        let mut budget = FunctionFrameTreeBudget::default();
        self.materialize_at_depth(0, &mut budget)
    }

    fn materialize_at_depth(
        self,
        depth: usize,
        budget: &mut FunctionFrameTreeBudget,
    ) -> Result<Rc<FunctionProto>, StartupSnapshotFunctionRecordError> {
        budget.enter(depth, self.bytecode.len())?;
        if self.catch_param_names.len() > self.locals.len()
            || self
                .catch_param_names
                .iter()
                .enumerate()
                .any(|(index, name)| {
                    !self.locals.iter().any(|local| local.name == *name)
                        || self.catch_param_names[..index]
                            .iter()
                            .any(|prior| prior == name)
                })
        {
            return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
        }
        if self.locals.len() > MAX_SCRIPT_RECORD_LOCALS {
            return Err(StartupSnapshotFunctionRecordError::TooManyLocals);
        }
        validate_startup_snapshot_frame_bytecode(
            &self.bytecode,
            self.constants.len(),
            self.literals.len(),
            self.locals.len(),
            self.upvalues.len(),
        )
        .map_err(StartupSnapshotFunctionRecordError::Bytecode)?;
        validate_startup_snapshot_class_constructor_frame(
            &self.bytecode,
            self.is_class_constructor,
        )?;
        validate_startup_snapshot_param_prologue_end(&self.bytecode, self.param_prologue_end)?;
        validate_startup_snapshot_rest_parameter(
            self.rest_param_slot,
            self.locals.len(),
            self.has_simple_parameters,
        )?;
        validate_call_method_sites(&self.bytecode, &self.call_method_sites)?;

        let mut constants = ConstantsPool::new();
        for (index, constant) in self.constants.into_iter().enumerate() {
            let constant = match constant {
                StartupSnapshotFrameConstant::Value(constant) => {
                    if matches!(constant, Constant::Function(_) | Constant::LazyFunction(_)) {
                        return Err(StartupSnapshotFunctionRecordError::NestedConstant);
                    }
                    constant
                }
                StartupSnapshotFrameConstant::EagerLeaf(record) => {
                    Constant::Function(record.materialize()?)
                }
                StartupSnapshotFrameConstant::EagerFrame(record) => {
                    Constant::Function(record.materialize_at_depth(depth + 1, budget)?)
                }
            };
            if constants.intern_u32(constant) != index as u32 {
                return Err(StartupSnapshotFunctionRecordError::DuplicateConstant);
            }
        }
        for (index, literal) in self.literals.into_iter().enumerate() {
            if matches!(literal, Constant::Function(_) | Constant::LazyFunction(_))
                || constants.intern_literal(literal) != index as u32
            {
                return Err(StartupSnapshotFunctionRecordError::DuplicateConstant);
            }
        }

        let mut offset = 0;
        while offset < self.bytecode.len() {
            let opcode =
                op_from_byte(self.bytecode[offset]).expect("frame bytecode was validated above");
            if matches!(opcode, Op::MakeClosure | Op::MakeArrow) {
                let index = decode_u16(&self.bytecode, offset + 1);
                if !matches!(constants.get(index), Some(Constant::Function(_))) {
                    return Err(StartupSnapshotFunctionRecordError::FrameClosureConstant);
                }
            }
            offset += instruction_len_at(&self.bytecode, offset)
                .expect("frame bytecode was validated above");
        }

        Ok(Rc::new(FunctionProto {
            bytecode: self.bytecode,
            constants,
            params: self.params,
            display_name: self.display_name,
            function_length: self.function_length,
            has_simple_parameters: self.has_simple_parameters,
            locals: self.locals,
            catch_param_names: self.catch_param_names,
            upvalues: self.upvalues,
            upvalue_binding_origins: None,
            declaration_binding_origin: None,
            rest_param_slot: self.rest_param_slot,
            arguments_slot: None,
            self_name_slot: None,
            self_name_is_immutable: false,
            param_prologue_end: self.param_prologue_end,
            is_generator: false,
            line_starts: Rc::new(Vec::new()),
            source_map: Vec::new(),
            call_method_sites: self.call_method_sites,
            construct_tags: Vec::new(),
            source_url: String::new(),
            source_text: None,
            diagnostic_source_text: None,
            is_async: false,
            strict: self.strict,
            is_method: self.is_method,
            arguments_forbidden: false,
            is_class_constructor: self.is_class_constructor,
        }))
    }

    pub fn encode(&self) -> Result<Vec<u8>, StartupSnapshotFunctionRecordError> {

        self.clone().materialize()?;
        let mut budget = FunctionFrameTreeBudget::default();
        let encoded = self.encode_at_depth(0, &mut budget)?;
        if encoded.len() > MAX_FUNCTION_FRAME_RECORD_BYTES {
            if matches!(
                std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                Ok("1")
            ) {
                eprintln!(
                    "CRUFT_STARTUP_SNAPSHOT_TRACE rejection=frame_record_size name={:?} encoded_bytes={} max_bytes={MAX_FUNCTION_FRAME_RECORD_BYTES}",
                    self.display_name,
                    encoded.len(),
                );
            }
            return Err(StartupSnapshotFunctionRecordError::Bytecode(
                StartupSnapshotBytecodeError::TooLarge,
            ));
        }
        Ok(encoded)
    }

    fn encode_at_depth(
        &self,
        depth: usize,
        budget: &mut FunctionFrameTreeBudget,
    ) -> Result<Vec<u8>, StartupSnapshotFunctionRecordError> {
        budget.enter(depth, self.bytecode.len())?;
        if self.constants.len() > MAX_FUNCTION_RECORD_CONSTANTS {
            return Err(StartupSnapshotFunctionRecordError::TooManyConstants);
        }

        let mut out = Vec::new();
        out.extend_from_slice(FUNCTION_FRAME_RECORD_MAGIC);
        out.push(FUNCTION_FRAME_RECORD_VERSION);
        out.extend_from_slice(&self.params.to_le_bytes());
        out.extend_from_slice(&self.function_length.to_le_bytes());
        out.push(
            u8::from(self.has_simple_parameters)
                | (u8::from(self.strict) << 1)
                | (u8::from(self.is_method) << 2)
                | (u8::from(self.is_class_constructor) << 3),
        );
        match self.rest_param_slot {
            None => out.push(0),
            Some(slot) => {
                out.push(1);
                out.extend_from_slice(&slot.to_le_bytes());
            }
        }
        put_string(&mut out, &self.display_name)?;
        put_bytes(&mut out, &self.bytecode)?;
        out.extend_from_slice(
            &u32::try_from(self.param_prologue_end)
                .map_err(|_| StartupSnapshotFunctionRecordError::InvalidParamPrologue)?
                .to_le_bytes(),
        );
        put_locals(&mut out, &self.locals)?;
        out.extend_from_slice(&(self.catch_param_names.len() as u16).to_le_bytes());
        for name in &self.catch_param_names {
            put_string(&mut out, name)?;
        }
        put_upvalues(&mut out, &self.upvalues)?;
        put_call_method_sites(&mut out, &self.call_method_sites)?;
        put_frame_values(&mut out, &self.literals)?;
        out.extend_from_slice(&(self.constants.len() as u16).to_le_bytes());
        for constant in &self.constants {
            match constant {
                StartupSnapshotFrameConstant::Value(constant) => {
                    out.push(0);
                    put_constant(&mut out, constant)?;
                }
                StartupSnapshotFrameConstant::EagerLeaf(record) => {
                    out.push(1);
                    put_frame_record_bytes(&mut out, &record.encode()?)?;
                }
                StartupSnapshotFrameConstant::EagerFrame(record) => {
                    out.push(2);
                    put_frame_record_bytes(&mut out, &record.encode_at_depth(depth + 1, budget)?)?;
                }
            }
        }
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, StartupSnapshotFunctionRecordError> {
        let record = Self::decode_structural(bytes)?;
        record.clone().materialize()?;
        Ok(record)
    }

    fn decode_structural(bytes: &[u8]) -> Result<Self, StartupSnapshotFunctionRecordError> {
        if bytes.len() > MAX_FUNCTION_FRAME_RECORD_BYTES {
            return Err(StartupSnapshotFunctionRecordError::Bytecode(
                StartupSnapshotBytecodeError::TooLarge,
            ));
        }
        let mut budget = FunctionFrameTreeBudget::default();
        let record = Self::decode_at_depth(bytes, 0, &mut budget)?;
        Ok(record)
    }

    fn decode_at_depth(
        bytes: &[u8],
        depth: usize,
        budget: &mut FunctionFrameTreeBudget,
    ) -> Result<Self, StartupSnapshotFunctionRecordError> {
        let mut input = RecordReader::new(bytes);
        if input.take(4)? != FUNCTION_FRAME_RECORD_MAGIC {
            return Err(StartupSnapshotFunctionRecordError::ForeignRecord);
        }
        let version = input.u8()?;
        if version != FUNCTION_FRAME_RECORD_VERSION
            && version != FUNCTION_FRAME_RECORD_VERSION_WITH_CLASS_CONSTRUCTOR
            && version != FUNCTION_FRAME_RECORD_VERSION_WITH_METHOD
            && version != FUNCTION_FRAME_RECORD_VERSION_WITH_LITERALS
            && version != FUNCTION_FRAME_RECORD_VERSION_WITH_CALL_METHOD_SITES
            && version != FUNCTION_FRAME_RECORD_VERSION_WITH_UPVALUES
            && version != FUNCTION_FRAME_RECORD_VERSION_LEGACY
        {
            return Err(StartupSnapshotFunctionRecordError::ForeignRecord);
        }
        let params = input.u16()?;
        let function_length = input.u16()?;
        let flags = input.u8()?;
        if flags
            & !(if version >= FUNCTION_FRAME_RECORD_VERSION_WITH_CLASS_CONSTRUCTOR {
                0b1111
            } else if version >= FUNCTION_FRAME_RECORD_VERSION_WITH_METHOD {
                0b111
            } else {
                0b11
            })
            != 0
        {
            return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
        }
        let rest_param_slot = if version >= FUNCTION_FRAME_RECORD_VERSION_WITH_REST_PARAMETER {
            match input.u8()? {
                0 => None,
                1 => Some(input.u16()?),
                _ => return Err(StartupSnapshotFunctionRecordError::MalformedRecord),
            }
        } else {
            None
        };
        let display_name = input.string()?;
        let bytecode = input.bytes()?;
        budget.enter(depth, bytecode.len())?;
        let param_prologue_end = if version >= FUNCTION_FRAME_RECORD_VERSION_WITH_PARAM_PROLOGUE {
            usize::try_from(input.u32()?)
                .map_err(|_| StartupSnapshotFunctionRecordError::InvalidParamPrologue)?
        } else {
            0
        };
        validate_startup_snapshot_param_prologue_end(&bytecode, param_prologue_end)?;
        let locals = read_locals(&mut input)?;
        let catch_param_names = if version >= FUNCTION_FRAME_RECORD_VERSION_WITH_CATCH_PARAMETERS {
            let count = usize::from(input.u16()?);
            if count > locals.len() {
                return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
            }
            let mut names = Vec::with_capacity(count);
            for _ in 0..count {
                let name = input.string()?;
                if !locals.iter().any(|local| local.name == name) || names.contains(&name) {
                    return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
                }
                names.push(name);
            }
            names
        } else {
            Vec::new()
        };
        let upvalues = if version >= FUNCTION_FRAME_RECORD_VERSION_WITH_UPVALUES {
            read_upvalues(&mut input)?
        } else {
            Vec::new()
        };
        let call_method_sites = if version >= FUNCTION_FRAME_RECORD_VERSION_WITH_CALL_METHOD_SITES {
            read_call_method_sites(&mut input)?
        } else {
            Vec::new()
        };
        let literals = if version >= FUNCTION_FRAME_RECORD_VERSION_WITH_LITERALS {
            read_frame_values(&mut input)?
        } else {
            Vec::new()
        };
        let constants_len = usize::from(input.u16()?);
        let mut constants = Vec::with_capacity(constants_len);
        for _ in 0..constants_len {
            constants.push(match input.u8()? {
                0 => StartupSnapshotFrameConstant::Value(input.constant()?),
                1 => StartupSnapshotFrameConstant::EagerLeaf(
                    StartupSnapshotFunctionRecord::decode(&input.frame_record_bytes()?)?,
                ),
                2 => StartupSnapshotFrameConstant::EagerFrame(Box::new(Self::decode_at_depth(
                    &input.frame_record_bytes()?,
                    depth + 1,
                    budget,
                )?)),
                _ => return Err(StartupSnapshotFunctionRecordError::MalformedRecord),
            });
        }
        if !input.is_empty() {
            return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
        }
        let record = Self {
            bytecode,
            locals,
            catch_param_names,
            upvalues,
            call_method_sites,
            literals,
            constants,
            params,
            display_name,
            function_length,
            has_simple_parameters: flags & 1 != 0,
            param_prologue_end,
            rest_param_slot,
            strict: flags & 2 != 0,
            is_method: version >= FUNCTION_FRAME_RECORD_VERSION_WITH_METHOD && flags & 4 != 0,
            is_class_constructor: version >= FUNCTION_FRAME_RECORD_VERSION_WITH_CLASS_CONSTRUCTOR
                && flags & 8 != 0,
        };
        Ok(record)
    }

    fn validate_tree_links(&self) -> Result<(), StartupSnapshotFunctionRecordError> {
        if !self.upvalues.is_empty() {
            return Err(StartupSnapshotFunctionRecordError::UnsupportedFunctionKind);
        }
        validate_call_method_sites(&self.bytecode, &self.call_method_sites)?;
        self.validate_child_tree_links()
    }

    fn validate_child_tree_links(&self) -> Result<(), StartupSnapshotFunctionRecordError> {
        for constant in &self.constants {
            let upvalues = match constant {
                StartupSnapshotFrameConstant::Value(_) => continue,
                StartupSnapshotFrameConstant::EagerLeaf(record) => &record.upvalues,
                StartupSnapshotFrameConstant::EagerFrame(record) => &record.upvalues,
            };
            for upvalue in upvalues {
                let valid = match upvalue.source {
                    crate::UpvalueSource::Local(slot) => usize::from(slot) < self.locals.len(),
                    crate::UpvalueSource::Upvalue(slot) => usize::from(slot) < self.upvalues.len(),
                };
                if !valid {
                    return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
                }
            }
            if let StartupSnapshotFrameConstant::EagerFrame(record) = constant {
                record.validate_child_tree_links()?;
            }
        }
        Ok(())
    }
}

impl StartupSnapshotClosureFamilyProtoRecord {
    pub fn capture(proto: &FunctionProto) -> Result<Self, StartupSnapshotFunctionRecordError> {
        let flat = StartupSnapshotFunctionRecord::capture(proto)?;
        let origins = proto
            .upvalue_binding_origins
            .as_ref()
            .ok_or(StartupSnapshotFunctionRecordError::MissingOrigin)?;
        if origins.len() != flat.upvalues.len() {
            return Err(StartupSnapshotFunctionRecordError::Origin);
        }
        let mut upvalue_binding_origins = Vec::with_capacity(origins.len());
        for (upvalue, origin) in flat.upvalues.iter().zip(origins) {
            let origin = origin
                .clone()
                .ok_or(StartupSnapshotFunctionRecordError::MissingOrigin)?;
            validate_origin_for_upvalue(upvalue, &origin)?;
            upvalue_binding_origins.push(origin);
        }
        Ok(Self {
            bytecode: flat.bytecode,
            constants: flat.constants,
            params: flat.params,
            display_name: flat.display_name,
            function_length: flat.function_length,
            has_simple_parameters: flat.has_simple_parameters,
            upvalues: flat.upvalues,
            upvalue_binding_origins,
            strict: flat.strict,
        })
    }

    pub fn encode(&self) -> Result<Vec<u8>, StartupSnapshotFunctionRecordError> {
        validate_family_proto_record(self)?;
        let mut out = Vec::new();
        out.extend_from_slice(CLOSURE_FAMILY_PROTO_RECORD_MAGIC);
        out.push(CLOSURE_FAMILY_PROTO_RECORD_VERSION);
        out.extend_from_slice(&self.params.to_le_bytes());
        out.extend_from_slice(&self.function_length.to_le_bytes());
        out.push(u8::from(self.has_simple_parameters) | (u8::from(self.strict) << 1));
        put_string(&mut out, &self.display_name)?;
        put_bytes(&mut out, &self.bytecode)?;
        out.extend_from_slice(&(self.constants.len() as u16).to_le_bytes());
        for constant in &self.constants {
            put_constant(&mut out, constant)?;
        }
        put_upvalues(&mut out, &self.upvalues)?;
        out.extend_from_slice(&(self.upvalue_binding_origins.len() as u16).to_le_bytes());
        for origin in &self.upvalue_binding_origins {
            put_binding_origin(&mut out, origin)?;
        }
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, StartupSnapshotFunctionRecordError> {
        let record = Self::decode_structural(bytes)?;
        record.clone().materialize()?;
        Ok(record)
    }

    fn decode_structural(bytes: &[u8]) -> Result<Self, StartupSnapshotFunctionRecordError> {
        let mut input = RecordReader::new(bytes);
        if input.take(4)? != CLOSURE_FAMILY_PROTO_RECORD_MAGIC
            || input.u8()? != CLOSURE_FAMILY_PROTO_RECORD_VERSION
        {
            return Err(StartupSnapshotFunctionRecordError::ForeignRecord);
        }
        let params = input.u16()?;
        let function_length = input.u16()?;
        let flags = input.u8()?;
        if flags & !0b11 != 0 {
            return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
        }
        let display_name = input.string()?;
        let bytecode = input.bytes()?;
        let constants_len = usize::from(input.u16()?);
        let mut constants = Vec::with_capacity(constants_len);
        for _ in 0..constants_len {
            constants.push(input.constant()?);
        }
        let upvalues = read_upvalues(&mut input)?;
        let origins_len = usize::from(input.u16()?);
        if origins_len > MAX_FUNCTION_RECORD_ORIGINS {
            return Err(StartupSnapshotFunctionRecordError::TooManyOrigins);
        }
        let mut upvalue_binding_origins = Vec::with_capacity(origins_len);
        for _ in 0..origins_len {
            upvalue_binding_origins.push(input.binding_origin()?);
        }
        if !input.is_empty() {
            return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
        }
        let record = Self {
            bytecode,
            constants,
            params,
            display_name,
            function_length,
            has_simple_parameters: flags & 1 != 0,
            upvalues,
            upvalue_binding_origins,
            strict: flags & 2 != 0,
        };
        validate_family_proto_record(&record)?;
        Ok(record)
    }

    pub fn materialize(self) -> Result<Rc<FunctionProto>, StartupSnapshotFunctionRecordError> {
        validate_family_proto_record(&self)?;
        let flat = StartupSnapshotFunctionRecord {
            bytecode: self.bytecode,
            constants: self.constants,
            params: self.params,
            display_name: self.display_name,
            function_length: self.function_length,
            has_simple_parameters: self.has_simple_parameters,
            upvalues: self.upvalues,
            is_async: false,
            strict: self.strict,
            is_method: false,
            is_class_constructor: false,
        };
        let mut proto = (*flat.materialize()?).clone();
        proto.upvalue_binding_origins =
            Some(self.upvalue_binding_origins.into_iter().map(Some).collect());
        Ok(Rc::new(proto))
    }
}

impl StartupSnapshotFunctionRecord {
    fn validate_executable_admission(&self) -> Result<(), StartupSnapshotFunctionRecordError> {
        startup_snapshot_validate_data_constant_slots(self.constants.iter().cloned().enumerate())?;
        validate_startup_snapshot_bytecode(
            &self.bytecode,
            self.constants.len(),
            self.upvalues.len(),
        )
        .map_err(StartupSnapshotFunctionRecordError::Bytecode)
    }

    pub fn encode(&self) -> Result<Vec<u8>, StartupSnapshotFunctionRecordError> {
        if self.constants.len() > MAX_FUNCTION_RECORD_CONSTANTS {
            return Err(StartupSnapshotFunctionRecordError::TooManyConstants);
        }
        if self.upvalues.len() > MAX_FUNCTION_RECORD_UPVALUES {
            return Err(StartupSnapshotFunctionRecordError::TooManyUpvalues);
        }
        validate_startup_snapshot_bytecode(
            &self.bytecode,
            self.constants.len(),
            self.upvalues.len(),
        )
        .map_err(StartupSnapshotFunctionRecordError::Bytecode)?;
        let mut out = Vec::new();
        out.extend_from_slice(FUNCTION_RECORD_MAGIC);
        out.push(FUNCTION_RECORD_VERSION);
        out.extend_from_slice(&self.params.to_le_bytes());
        out.extend_from_slice(&self.function_length.to_le_bytes());
        out.push(
            u8::from(self.has_simple_parameters)
                | (u8::from(self.strict) << 1)
                | (u8::from(self.is_method) << 2)
                | (u8::from(self.is_class_constructor) << 3),
        );
        put_string(&mut out, &self.display_name)?;
        put_bytes(&mut out, &self.bytecode)?;
        out.extend_from_slice(&(self.constants.len() as u16).to_le_bytes());
        for constant in &self.constants {
            put_constant(&mut out, constant)?;
        }
        put_upvalues(&mut out, &self.upvalues)?;
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, StartupSnapshotFunctionRecordError> {
        let mut input = RecordReader::new(bytes);
        if input.take(4)? != FUNCTION_RECORD_MAGIC {
            return Err(StartupSnapshotFunctionRecordError::ForeignRecord);
        }
        let version = input.u8()?;
        if version != FUNCTION_RECORD_VERSION
            && version != FUNCTION_RECORD_VERSION_WITH_METHOD
            && version != FUNCTION_RECORD_VERSION_LEGACY
        {
            return Err(StartupSnapshotFunctionRecordError::ForeignRecord);
        }
        let params = input.u16()?;
        let function_length = input.u16()?;
        let flags = input.u8()?;
        if flags
            & !(if version >= FUNCTION_RECORD_VERSION_WITH_CLASS_CONSTRUCTOR {
                0b1111
            } else if version >= FUNCTION_RECORD_VERSION_WITH_METHOD {
                0b111
            } else {
                0b11
            })
            != 0
        {
            return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
        }
        let display_name = input.string()?;
        let bytecode = input.bytes()?;
        let constants_len = usize::from(input.u16()?);
        let mut constants = Vec::with_capacity(constants_len);
        for _ in 0..constants_len {
            constants.push(input.constant()?);
        }
        let upvalues = read_upvalues(&mut input)?;
        if !input.is_empty() {
            return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
        }
        let record = Self {
            bytecode,
            constants,
            params,
            display_name,
            function_length,
            has_simple_parameters: flags & 1 != 0,
            upvalues,
            is_async: false,
            strict: flags & 2 != 0,
            is_method: version >= FUNCTION_RECORD_VERSION_WITH_METHOD && flags & 4 != 0,
            is_class_constructor: version >= FUNCTION_RECORD_VERSION_WITH_CLASS_CONSTRUCTOR
                && flags & 8 != 0,
        };
        Ok(record)
    }

    pub fn capture(proto: &FunctionProto) -> Result<Self, StartupSnapshotFunctionRecordError> {

        if !proto.catch_param_names.is_empty() {
            return Err(StartupSnapshotFunctionRecordError::NestedFrameRequired);
        }

        if proto.param_prologue_end != 0 {
            return Err(StartupSnapshotFunctionRecordError::NestedFrameRequired);
        }
        if proto.is_generator || proto.is_async || proto.arguments_forbidden {
            if matches!(
                std::env::var("CRUFT_STARTUP_SNAPSHOT_TRACE").as_deref(),
                Ok("1")
            ) {
                eprintln!(
                    "CRUFT_STARTUP_SNAPSHOT_TRACE rejection=leaf_function_kind name={:?} generator={} async={} method={} arguments_forbidden={} class_constructor={}",
                    proto.display_name,
                    proto.is_generator,
                    proto.is_async,
                    proto.is_method,
                    proto.arguments_forbidden,
                    proto.is_class_constructor,
                );
            }
            return Err(StartupSnapshotFunctionRecordError::UnsupportedFunctionKind);
        }

        if !proto.call_method_sites.is_empty() {
            return Err(StartupSnapshotFunctionRecordError::NestedFrameRequired);
        }
        if proto
            .bytecode
            .iter()
            .any(|byte| *byte == Op::LoadLocal as u8)
        {
            return Err(StartupSnapshotFunctionRecordError::NestedFrameRequired);
        }

        let mut offset = 0;
        while offset < proto.bytecode.len() {
            let Some(opcode) = op_from_byte(proto.bytecode[offset]) else {
                break;
            };

            if matches!(
                opcode,
                Op::Call | Op::LoadGlobal | Op::LoadGlobalOrUndef | Op::StoreGlobal
            ) {
                return Err(StartupSnapshotFunctionRecordError::NestedFrameRequired);
            }
            let Some(length) = instruction_len_at(&proto.bytecode, offset) else {
                break;
            };
            offset += length;
        }
        let constants = proto.constants.entries().to_vec();
        for constant in &constants {
            if matches!(constant, Constant::Function(_) | Constant::LazyFunction(_)) {
                return Err(StartupSnapshotFunctionRecordError::NestedFrameRequired);
            }
        }
        let mut rebuilt = ConstantsPool::new();
        for (index, constant) in constants.iter().cloned().enumerate() {
            if rebuilt.intern_u32(constant) != index as u32 {
                return Err(StartupSnapshotFunctionRecordError::DuplicateConstant);
            }
        }
        validate_startup_snapshot_bytecode(&proto.bytecode, constants.len(), proto.upvalues.len())
            .map_err(StartupSnapshotFunctionRecordError::Bytecode)?;
        validate_startup_snapshot_class_constructor_frame(
            &proto.bytecode,
            proto.is_class_constructor,
        )?;
        Ok(Self {
            bytecode: proto.bytecode.clone(),
            constants,
            params: proto.params,
            display_name: proto.display_name.clone(),
            function_length: proto.function_length,
            has_simple_parameters: proto.has_simple_parameters,
            upvalues: proto.upvalues.clone(),
            is_async: false,
            strict: proto.strict,
            is_method: proto.is_method,
            is_class_constructor: proto.is_class_constructor,
        })
    }

    pub fn materialize(self) -> Result<Rc<FunctionProto>, StartupSnapshotFunctionRecordError> {
        let mut constants = ConstantsPool::new();
        for (index, constant) in self.constants.iter().cloned().enumerate() {
            if matches!(constant, Constant::Function(_) | Constant::LazyFunction(_)) {
                return Err(StartupSnapshotFunctionRecordError::NestedConstant);
            }
            if constants.intern_u32(constant) != index as u32 {
                return Err(StartupSnapshotFunctionRecordError::DuplicateConstant);
            }
        }
        validate_startup_snapshot_bytecode(
            &self.bytecode,
            self.constants.len(),
            self.upvalues.len(),
        )
        .map_err(StartupSnapshotFunctionRecordError::Bytecode)?;
        validate_startup_snapshot_class_constructor_frame(
            &self.bytecode,
            self.is_class_constructor,
        )?;
        Ok(Rc::new(FunctionProto {
            bytecode: self.bytecode,
            constants,
            params: self.params,
            display_name: self.display_name,
            function_length: self.function_length,
            has_simple_parameters: self.has_simple_parameters,
            locals: Vec::new(),
            catch_param_names: Vec::new(),
            upvalues: self.upvalues,
            upvalue_binding_origins: None,
            declaration_binding_origin: None,
            rest_param_slot: None,
            arguments_slot: None,
            self_name_slot: None,
            self_name_is_immutable: false,
            param_prologue_end: 0,
            is_generator: false,
            line_starts: Rc::new(Vec::new()),
            source_map: Vec::new(),
            call_method_sites: Vec::new(),
            construct_tags: Vec::new(),
            source_url: String::new(),
            source_text: None,
            diagnostic_source_text: None,
            is_async: self.is_async,
            strict: self.strict,
            is_method: self.is_method,
            arguments_forbidden: false,
            is_class_constructor: self.is_class_constructor,
        }))
    }
}

fn validate_origin_for_upvalue(
    upvalue: &UpvalueDescriptor,
    origin: &BindingOrigin,
) -> Result<(), StartupSnapshotFunctionRecordError> {
    if origin.name != upvalue.name
        || origin.owner_source_fingerprint == 0
        || origin.owner_source_length == 0
        || origin.owner_source.len() != origin.owner_source_length as usize
        || origin.start >= origin.end
        || origin.end as usize > origin.owner_source.len()
        || origin.lexical_path.len() > MAX_ORIGIN_LEXICAL_PATH
    {
        return Err(StartupSnapshotFunctionRecordError::Origin);
    }
    let (fingerprint, length) = lazy_function_source_fingerprint(Some(&origin.owner_source));
    if fingerprint != origin.owner_source_fingerprint || length != origin.owner_source_length {
        return Err(StartupSnapshotFunctionRecordError::Origin);
    }
    Ok(())
}

fn validate_family_proto_record(
    record: &StartupSnapshotClosureFamilyProtoRecord,
) -> Result<(), StartupSnapshotFunctionRecordError> {
    if record.upvalues.len() > MAX_FUNCTION_RECORD_UPVALUES {
        return Err(StartupSnapshotFunctionRecordError::TooManyUpvalues);
    }
    if record.upvalue_binding_origins.len() > MAX_FUNCTION_RECORD_ORIGINS {
        return Err(StartupSnapshotFunctionRecordError::TooManyOrigins);
    }
    if record.upvalues.len() != record.upvalue_binding_origins.len() {
        return Err(StartupSnapshotFunctionRecordError::Origin);
    }
    let flat = StartupSnapshotFunctionRecord {
        bytecode: record.bytecode.clone(),
        constants: record.constants.clone(),
        params: record.params,
        display_name: record.display_name.clone(),
        function_length: record.function_length,
        has_simple_parameters: record.has_simple_parameters,
        upvalues: record.upvalues.clone(),
        is_async: false,
        strict: record.strict,
        is_method: false,
        is_class_constructor: false,
    };
    flat.materialize()?;
    for (upvalue, origin) in record.upvalues.iter().zip(&record.upvalue_binding_origins) {
        validate_origin_for_upvalue(upvalue, origin)?;
    }
    Ok(())
}

fn put_upvalues(
    out: &mut Vec<u8>,
    upvalues: &[UpvalueDescriptor],
) -> Result<(), StartupSnapshotFunctionRecordError> {
    if upvalues.len() > MAX_FUNCTION_RECORD_UPVALUES {
        return Err(StartupSnapshotFunctionRecordError::TooManyUpvalues);
    }
    out.extend_from_slice(&(upvalues.len() as u16).to_le_bytes());
    for upvalue in upvalues {
        match upvalue.source {
            crate::UpvalueSource::Local(slot) => {
                out.push(0);
                out.extend_from_slice(&slot.to_le_bytes());
            }
            crate::UpvalueSource::Upvalue(slot) => {
                out.push(1);
                out.extend_from_slice(&slot.to_le_bytes());
            }
        }
        put_string(out, &upvalue.name)?;
        out.push(u8::from(upvalue.is_fn_self_name));
    }
    Ok(())
}

fn read_upvalues(
    input: &mut RecordReader<'_>,
) -> Result<Vec<UpvalueDescriptor>, StartupSnapshotFunctionRecordError> {
    let upvalues_len = usize::from(input.u16()?);
    let mut upvalues = Vec::with_capacity(upvalues_len);
    for _ in 0..upvalues_len {
        let source = match input.u8()? {
            0 => crate::UpvalueSource::Local(input.u16()?),
            1 => crate::UpvalueSource::Upvalue(input.u16()?),
            _ => return Err(StartupSnapshotFunctionRecordError::MalformedRecord),
        };
        let name = input.string()?;
        let is_fn_self_name = match input.u8()? {
            0 => false,
            1 => true,
            _ => return Err(StartupSnapshotFunctionRecordError::MalformedRecord),
        };
        upvalues.push(UpvalueDescriptor {
            source,
            name,
            is_fn_self_name,
        });
    }
    Ok(upvalues)
}

fn put_call_method_sites(
    out: &mut Vec<u8>,
    sites: &[CallMethodSite],
) -> Result<(), StartupSnapshotFunctionRecordError> {
    if sites.len() > MAX_FUNCTION_RECORD_CALL_METHOD_SITES {
        return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
    }
    out.extend_from_slice(&(sites.len() as u16).to_le_bytes());
    for site in sites {
        let pc = u32::try_from(site.pc)
            .map_err(|_| StartupSnapshotFunctionRecordError::MalformedRecord)?;
        let start = u32::try_from(site.callee_span.start())
            .map_err(|_| StartupSnapshotFunctionRecordError::MalformedRecord)?;
        let end = u32::try_from(site.callee_span.end())
            .map_err(|_| StartupSnapshotFunctionRecordError::MalformedRecord)?;
        out.extend_from_slice(&pc.to_le_bytes());
        out.extend_from_slice(&start.to_le_bytes());
        out.extend_from_slice(&end.to_le_bytes());
        put_optional_string(out, site.method_name.as_deref())?;
        put_optional_string(out, site.call_result_callee_expr.as_deref())?;
    }
    Ok(())
}

fn put_frame_values(
    out: &mut Vec<u8>,
    values: &[Constant],
) -> Result<(), StartupSnapshotFunctionRecordError> {
    if values.len() > MAX_FUNCTION_RECORD_CONSTANTS {
        return Err(StartupSnapshotFunctionRecordError::TooManyConstants);
    }
    out.extend_from_slice(&(values.len() as u16).to_le_bytes());
    for value in values {
        put_constant(out, value)?;
    }
    Ok(())
}

fn read_frame_values(
    input: &mut RecordReader<'_>,
) -> Result<Vec<Constant>, StartupSnapshotFunctionRecordError> {
    let len = usize::from(input.u16()?);
    if len > MAX_FUNCTION_RECORD_CONSTANTS {
        return Err(StartupSnapshotFunctionRecordError::TooManyConstants);
    }
    let mut values = Vec::with_capacity(len);
    for _ in 0..len {
        let value = input.constant()?;
        if matches!(value, Constant::Function(_) | Constant::LazyFunction(_)) {
            return Err(StartupSnapshotFunctionRecordError::NestedConstant);
        }
        values.push(value);
    }
    Ok(values)
}

fn read_call_method_sites(
    input: &mut RecordReader<'_>,
) -> Result<Vec<CallMethodSite>, StartupSnapshotFunctionRecordError> {
    let len = usize::from(input.u16()?);
    if len > MAX_FUNCTION_RECORD_CALL_METHOD_SITES {
        return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
    }
    let mut sites = Vec::with_capacity(len);
    for _ in 0..len {
        let pc = usize::try_from(input.u32()?)
            .map_err(|_| StartupSnapshotFunctionRecordError::MalformedRecord)?;
        let start = input.u32()? as usize;
        let end = input.u32()? as usize;
        if start > end {
            return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
        }
        sites.push(CallMethodSite {
            pc,
            callee_span: rusty_js_ast::Span::new(start, end),
            method_name: input.optional_string()?,
            call_result_callee_expr: input.optional_string()?,
        });
    }
    Ok(sites)
}

fn put_optional_string(
    out: &mut Vec<u8>,
    value: Option<&str>,
) -> Result<(), StartupSnapshotFunctionRecordError> {
    match value {
        Some(value) => {
            out.push(1);
            put_string(out, value)
        }
        None => {
            out.push(0);
            Ok(())
        }
    }
}

fn validate_call_method_sites(
    bytecode: &[u8],
    sites: &[CallMethodSite],
) -> Result<(), StartupSnapshotFunctionRecordError> {
    if sites.len() > MAX_FUNCTION_RECORD_CALL_METHOD_SITES {
        return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
    }
    let mut previous_pc = None;
    for site in sites {
        if site.callee_span.start() > site.callee_span.end()
            || site
                .method_name
                .as_deref()
                .is_some_and(|name| name.len() > MAX_FUNCTION_RECORD_STRING)
            || site
                .call_result_callee_expr
                .as_deref()
                .is_some_and(|value| value.len() > MAX_FUNCTION_RECORD_STRING)
            || previous_pc.is_some_and(|pc| pc >= site.pc)
            || !matches!(
                op_from_byte(
                    *bytecode
                        .get(site.pc)
                        .ok_or(StartupSnapshotFunctionRecordError::MalformedRecord)?
                ),
                Some(Op::CallMethod | Op::TailCallMethod)
            )
        {
            return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
        }
        previous_pc = Some(site.pc);
    }
    Ok(())
}

fn put_binding_origin(
    out: &mut Vec<u8>,
    origin: &BindingOrigin,
) -> Result<(), StartupSnapshotFunctionRecordError> {
    put_string(out, &origin.name)?;
    out.extend_from_slice(&origin.owner_source_fingerprint.to_le_bytes());
    out.extend_from_slice(&origin.owner_source_length.to_le_bytes());
    put_string(out, &origin.owner_source)?;
    out.extend_from_slice(&origin.start.to_le_bytes());
    out.extend_from_slice(&origin.end.to_le_bytes());
    out.push(match origin.kind {
        BindingOriginKind::Parameter => 0,
        BindingOriginKind::SelfName => 1,
        BindingOriginKind::Var => 2,
        BindingOriginKind::Let => 3,
        BindingOriginKind::Const => 4,
        BindingOriginKind::Using => 5,
        BindingOriginKind::AwaitUsing => 6,
        BindingOriginKind::Function => 7,
        BindingOriginKind::Class => 8,
        BindingOriginKind::Import => 9,
    });
    if origin.lexical_path.len() > MAX_ORIGIN_LEXICAL_PATH {
        return Err(StartupSnapshotFunctionRecordError::Origin);
    }
    out.extend_from_slice(&(origin.lexical_path.len() as u16).to_le_bytes());
    for segment in &origin.lexical_path {
        out.extend_from_slice(&segment.to_le_bytes());
    }
    Ok(())
}

fn put_bytes(out: &mut Vec<u8>, value: &[u8]) -> Result<(), StartupSnapshotFunctionRecordError> {
    if value.len() > STARTUP_SNAPSHOT_MAX_FUNCTION_BYTECODE {
        return Err(StartupSnapshotFunctionRecordError::Bytecode(
            StartupSnapshotBytecodeError::TooLarge,
        ));
    }
    out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    out.extend_from_slice(value);
    Ok(())
}

fn put_frame_record_bytes(
    out: &mut Vec<u8>,
    value: &[u8],
) -> Result<(), StartupSnapshotFunctionRecordError> {
    if value.len() > MAX_FUNCTION_FRAME_RECORD_BYTES {
        return Err(StartupSnapshotFunctionRecordError::Bytecode(
            StartupSnapshotBytecodeError::TooLarge,
        ));
    }
    out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    out.extend_from_slice(value);
    Ok(())
}
fn put_string(out: &mut Vec<u8>, value: &str) -> Result<(), StartupSnapshotFunctionRecordError> {
    if value.len() > MAX_FUNCTION_RECORD_STRING {
        return Err(StartupSnapshotFunctionRecordError::StringTooLarge);
    }
    out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    out.extend_from_slice(value.as_bytes());
    Ok(())
}
fn put_constant(
    out: &mut Vec<u8>,
    value: &Constant,
) -> Result<(), StartupSnapshotFunctionRecordError> {
    match value {
        Constant::Number(value) => {
            out.push(0);
            out.extend_from_slice(&value.to_bits().to_le_bytes());
        }
        Constant::BigInt(value) => {
            out.push(1);
            put_string(out, value)?;
        }
        Constant::String(value) => {
            out.push(2);
            put_string(out, value)?;
        }
        Constant::WtfString(value) => {
            out.push(3);
            if value.len() > MAX_FUNCTION_RECORD_STRING {
                return Err(StartupSnapshotFunctionRecordError::StringTooLarge);
            }
            out.extend_from_slice(&(value.len() as u32).to_le_bytes());
            for unit in value {
                out.extend_from_slice(&unit.to_le_bytes());
            }
        }
        Constant::Regex { body, flags } => {
            out.push(4);
            put_string(out, body)?;
            put_string(out, flags)?;
        }
        Constant::Function(_) | Constant::LazyFunction(_) => {
            return Err(StartupSnapshotFunctionRecordError::UnsupportedConstant)
        }
    }
    Ok(())
}

fn put_constants(
    out: &mut Vec<u8>,
    constants: &[Constant],
) -> Result<(), StartupSnapshotScriptRecordError> {
    if constants.len() > MAX_FUNCTION_RECORD_CONSTANTS {
        return Err(StartupSnapshotScriptRecordError::Codec(
            StartupSnapshotFunctionRecordError::TooManyConstants,
        ));
    }
    out.extend_from_slice(&(constants.len() as u16).to_le_bytes());
    for constant in constants {
        put_constant(out, constant).map_err(StartupSnapshotScriptRecordError::Codec)?;
    }
    Ok(())
}

fn read_constants(
    input: &mut RecordReader<'_>,
) -> Result<Vec<Constant>, StartupSnapshotScriptRecordError> {
    let len = usize::from(
        input
            .u16()
            .map_err(StartupSnapshotScriptRecordError::Codec)?,
    );
    let mut constants = Vec::with_capacity(len);
    for _ in 0..len {
        constants.push(
            input
                .constant()
                .map_err(StartupSnapshotScriptRecordError::Codec)?,
        );
    }
    Ok(constants)
}

fn put_locals(
    out: &mut Vec<u8>,
    locals: &[LocalDescriptor],
) -> Result<(), StartupSnapshotFunctionRecordError> {
    if locals.len() > MAX_SCRIPT_RECORD_LOCALS {
        return Err(StartupSnapshotFunctionRecordError::TooManyLocals);
    }
    out.extend_from_slice(&(locals.len() as u16).to_le_bytes());
    for local in locals {
        out.push(match local.kind {
            rusty_js_ast::VariableKind::Let => 0,
            rusty_js_ast::VariableKind::Const => 1,
            rusty_js_ast::VariableKind::Var => 2,
            rusty_js_ast::VariableKind::Using => 3,
            rusty_js_ast::VariableKind::AwaitUsing => 4,
        });
        put_string(out, &local.name)?;
        out.extend_from_slice(&local.depth.to_le_bytes());
        out.push(
            u8::from(local.top_level_lexical)
                | (u8::from(local.script_global_var) << 1)
                | (u8::from(local.pure_local_no_mirror) << 2),
        );
    }
    Ok(())
}

fn read_locals(
    input: &mut RecordReader<'_>,
) -> Result<Vec<LocalDescriptor>, StartupSnapshotFunctionRecordError> {
    let len = usize::from(input.u16()?);
    if len > MAX_SCRIPT_RECORD_LOCALS {
        return Err(StartupSnapshotFunctionRecordError::TooManyLocals);
    }
    let mut locals = Vec::with_capacity(len);
    for _ in 0..len {
        let kind = match input.u8()? {
            0 => rusty_js_ast::VariableKind::Let,
            1 => rusty_js_ast::VariableKind::Const,
            2 => rusty_js_ast::VariableKind::Var,
            3 => rusty_js_ast::VariableKind::Using,
            4 => rusty_js_ast::VariableKind::AwaitUsing,
            _ => return Err(StartupSnapshotFunctionRecordError::MalformedRecord),
        };
        let name = input.string()?;
        let depth = input.u32()?;
        let flags = input.u8()?;
        if flags & !0b111 != 0 {
            return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
        }
        locals.push(LocalDescriptor {
            name,
            kind,
            depth,
            top_level_lexical: flags & 1 != 0,
            script_global_var: flags & 2 != 0,
            pure_local_no_mirror: flags & 4 != 0,
        });
    }
    Ok(locals)
}

fn put_sized_bytes(
    out: &mut Vec<u8>,
    value: &[u8],
    max_len: usize,
) -> Result<(), StartupSnapshotScriptRecordError> {
    if value.len() > max_len {
        return Err(StartupSnapshotScriptRecordError::MalformedRecord);
    }
    out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    out.extend_from_slice(value);
    Ok(())
}

struct RecordReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}
impl<'a> RecordReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }
    fn take(&mut self, len: usize) -> Result<&'a [u8], StartupSnapshotFunctionRecordError> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or(StartupSnapshotFunctionRecordError::MalformedRecord)?;
        let value = self
            .bytes
            .get(self.offset..end)
            .ok_or(StartupSnapshotFunctionRecordError::MalformedRecord)?;
        self.offset = end;
        Ok(value)
    }
    fn u8(&mut self) -> Result<u8, StartupSnapshotFunctionRecordError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, StartupSnapshotFunctionRecordError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, StartupSnapshotFunctionRecordError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&mut self) -> Result<u64, StartupSnapshotFunctionRecordError> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }
    fn bytes(&mut self) -> Result<Vec<u8>, StartupSnapshotFunctionRecordError> {
        let len = usize::try_from(self.u32()?)
            .map_err(|_| StartupSnapshotFunctionRecordError::MalformedRecord)?;
        if len > STARTUP_SNAPSHOT_MAX_FUNCTION_BYTECODE {
            return Err(StartupSnapshotFunctionRecordError::Bytecode(
                StartupSnapshotBytecodeError::TooLarge,
            ));
        }
        Ok(self.take(len)?.to_vec())
    }
    fn frame_record_bytes(&mut self) -> Result<Vec<u8>, StartupSnapshotFunctionRecordError> {
        let len = usize::try_from(self.u32()?)
            .map_err(|_| StartupSnapshotFunctionRecordError::MalformedRecord)?;
        if len > MAX_FUNCTION_FRAME_RECORD_BYTES {
            return Err(StartupSnapshotFunctionRecordError::Bytecode(
                StartupSnapshotBytecodeError::TooLarge,
            ));
        }
        Ok(self.take(len)?.to_vec())
    }
    fn sized_bytes(
        &mut self,
        max_len: usize,
    ) -> Result<Vec<u8>, StartupSnapshotFunctionRecordError> {
        let len = usize::try_from(self.u32()?)
            .map_err(|_| StartupSnapshotFunctionRecordError::MalformedRecord)?;
        if len > max_len {
            return Err(StartupSnapshotFunctionRecordError::Bytecode(
                StartupSnapshotBytecodeError::TooLarge,
            ));
        }
        Ok(self.take(len)?.to_vec())
    }
    fn string(&mut self) -> Result<String, StartupSnapshotFunctionRecordError> {
        let len = usize::try_from(self.u32()?)
            .map_err(|_| StartupSnapshotFunctionRecordError::MalformedRecord)?;
        if len > MAX_FUNCTION_RECORD_STRING {
            return Err(StartupSnapshotFunctionRecordError::StringTooLarge);
        }
        String::from_utf8(self.take(len)?.to_vec())
            .map_err(|_| StartupSnapshotFunctionRecordError::MalformedRecord)
    }
    fn optional_string(&mut self) -> Result<Option<String>, StartupSnapshotFunctionRecordError> {
        match self.u8()? {
            0 => Ok(None),
            1 => self.string().map(Some),
            _ => Err(StartupSnapshotFunctionRecordError::MalformedRecord),
        }
    }
    fn binding_origin(&mut self) -> Result<BindingOrigin, StartupSnapshotFunctionRecordError> {
        let name = self.string()?;
        let owner_source_fingerprint = self.u64()?;
        let owner_source_length = self.u32()?;
        let owner_source = self.string()?;
        let start = self.u32()?;
        let end = self.u32()?;
        let kind = match self.u8()? {
            0 => BindingOriginKind::Parameter,
            1 => BindingOriginKind::SelfName,
            2 => BindingOriginKind::Var,
            3 => BindingOriginKind::Let,
            4 => BindingOriginKind::Const,
            5 => BindingOriginKind::Using,
            6 => BindingOriginKind::AwaitUsing,
            7 => BindingOriginKind::Function,
            8 => BindingOriginKind::Class,
            9 => BindingOriginKind::Import,
            _ => return Err(StartupSnapshotFunctionRecordError::Origin),
        };
        let lexical_path_len = usize::from(self.u16()?);
        if lexical_path_len > MAX_ORIGIN_LEXICAL_PATH {
            return Err(StartupSnapshotFunctionRecordError::Origin);
        }
        let mut lexical_path = Vec::with_capacity(lexical_path_len);
        for _ in 0..lexical_path_len {
            lexical_path.push(self.u16()?);
        }
        Ok(BindingOrigin {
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
    fn constant(&mut self) -> Result<Constant, StartupSnapshotFunctionRecordError> {
        Ok(match self.u8()? {
            0 => {
                let b = self.take(8)?;
                Constant::Number(f64::from_bits(u64::from_le_bytes(
                    b.try_into()
                        .map_err(|_| StartupSnapshotFunctionRecordError::MalformedRecord)?,
                )))
            }
            1 => Constant::BigInt(self.string()?),
            2 => Constant::String(self.string()?),
            3 => {
                let len = usize::try_from(self.u32()?)
                    .map_err(|_| StartupSnapshotFunctionRecordError::MalformedRecord)?;
                if len > MAX_FUNCTION_RECORD_STRING {
                    return Err(StartupSnapshotFunctionRecordError::StringTooLarge);
                }
                let mut units = Vec::with_capacity(len);
                for _ in 0..len {
                    units.push(self.u16()?);
                }
                Constant::WtfString(units)
            }
            4 => Constant::Regex {
                body: self.string()?,
                flags: self.string()?,
            },
            _ => return Err(StartupSnapshotFunctionRecordError::MalformedRecord),
        })
    }
    fn is_empty(&self) -> bool {
        self.offset == self.bytes.len()
    }
}

pub fn validate_startup_snapshot_bytecode(
    bytecode: &[u8],
    constant_count: usize,
    upvalue_count: usize,
) -> Result<(), StartupSnapshotBytecodeError> {
    if bytecode.is_empty() {
        return Err(StartupSnapshotBytecodeError::Empty);
    }
    if bytecode.len() > STARTUP_SNAPSHOT_MAX_FUNCTION_BYTECODE {
        return Err(StartupSnapshotBytecodeError::TooLarge);
    }

    let mut offset = 0;
    let mut ends_in_return = false;
    while offset < bytecode.len() {
        let raw = bytecode[offset];
        let Some(opcode) = op_from_byte(raw) else {
            return Err(StartupSnapshotBytecodeError::UnknownOpcode {
                offset,
                opcode: raw,
            });
        };
        let Some(length) = instruction_len_at(bytecode, offset) else {
            return Err(StartupSnapshotBytecodeError::TruncatedInstruction { offset });
        };
        if offset + length > bytecode.len() {
            return Err(StartupSnapshotBytecodeError::TruncatedInstruction { offset });
        }

        match opcode {
            Op::PushNull
            | Op::PushUndef
            | Op::PushTrue
            | Op::PushFalse
            | Op::PushI32

            | Op::PushThis
            | Op::Pop
            | Op::Dup
            | Op::Swap
            | Op::Add
            | Op::Sub
            | Op::Mul
            | Op::Div
            | Op::Mod
            | Op::Pow
            | Op::Neg
            | Op::Pos
            | Op::Lt
            | Op::Gt
            | Op::Le
            | Op::Ge
            | Op::Eq
            | Op::Ne
            | Op::StrictEq
            | Op::StrictNe
            | Op::Not
            | Op::Return
            | Op::ReturnUndef => {}
            Op::PushConst => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= constant_count {
                    return Err(StartupSnapshotBytecodeError::ConstantOutOfRange { offset, index });
                }
            }
            Op::LoadUpvalue => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= upvalue_count {
                    return Err(StartupSnapshotBytecodeError::UpvalueOutOfRange { offset, index });
                }
            }
            _ => {
                return Err(StartupSnapshotBytecodeError::UnsupportedOpcode { offset, opcode });
            }
        }
        ends_in_return = matches!(opcode, Op::Return | Op::ReturnUndef);
        offset += length;
    }

    if !ends_in_return {
        return Err(StartupSnapshotBytecodeError::MissingTerminalReturn);
    }
    Ok(())
}

fn validate_startup_snapshot_param_prologue_end(
    bytecode: &[u8],
    param_prologue_end: usize,
) -> Result<(), StartupSnapshotFunctionRecordError> {
    if param_prologue_end > bytecode.len() {
        return Err(StartupSnapshotFunctionRecordError::InvalidParamPrologue);
    }
    let mut offset = 0;
    while offset < param_prologue_end {
        let length = instruction_len_at(bytecode, offset)
            .ok_or(StartupSnapshotFunctionRecordError::InvalidParamPrologue)?;
        offset = offset
            .checked_add(length)
            .filter(|next| *next <= bytecode.len())
            .ok_or(StartupSnapshotFunctionRecordError::InvalidParamPrologue)?;
    }
    if offset != param_prologue_end {
        return Err(StartupSnapshotFunctionRecordError::InvalidParamPrologue);
    }
    Ok(())
}

fn validate_startup_snapshot_rest_parameter(
    rest_param_slot: Option<u16>,
    local_count: usize,
    has_simple_parameters: bool,
) -> Result<(), StartupSnapshotFunctionRecordError> {
    if let Some(slot) = rest_param_slot {
        if usize::from(slot) >= local_count || has_simple_parameters {
            return Err(StartupSnapshotFunctionRecordError::MalformedRecord);
        }
    }
    Ok(())
}

fn validate_startup_snapshot_class_constructor_frame(
    bytecode: &[u8],
    is_class_constructor: bool,
) -> Result<(), StartupSnapshotFunctionRecordError> {
    let mut offset = 0;
    while offset < bytecode.len() {
        let opcode = op_from_byte(bytecode[offset])
            .ok_or(StartupSnapshotFunctionRecordError::MalformedRecord)?;
        if matches!(
            opcode,
            Op::SetThisTDZ
                | Op::GetSuperConstructor
                | Op::CheckConstructor
                | Op::PushThisRaw
                | Op::PropagateNewTarget
                | Op::SetThis
        ) && !is_class_constructor
        {
            return Err(StartupSnapshotFunctionRecordError::UnsupportedFunctionKind);
        }
        offset += instruction_len_at(bytecode, offset)
            .ok_or(StartupSnapshotFunctionRecordError::MalformedRecord)?;
    }
    Ok(())
}

pub fn validate_startup_snapshot_frame_bytecode(
    bytecode: &[u8],
    constant_count: usize,
    literal_count: usize,
    local_count: usize,
    upvalue_count: usize,
) -> Result<(), StartupSnapshotBytecodeError> {
    if bytecode.is_empty() || bytecode.len() > STARTUP_SNAPSHOT_MAX_FUNCTION_BYTECODE {
        return Err(if bytecode.is_empty() {
            StartupSnapshotBytecodeError::Empty
        } else {
            StartupSnapshotBytecodeError::TooLarge
        });
    }

    let mut boundaries = vec![false; bytecode.len() + 1];
    let mut offset = 0;
    while offset < bytecode.len() {
        let raw = bytecode[offset];
        let opcode = op_from_byte(raw).ok_or(StartupSnapshotBytecodeError::UnknownOpcode {
            offset,
            opcode: raw,
        })?;
        let length = instruction_len_at(bytecode, offset)
            .ok_or(StartupSnapshotBytecodeError::TruncatedInstruction { offset })?;
        if offset + length > bytecode.len() {
            return Err(StartupSnapshotBytecodeError::TruncatedInstruction { offset });
        }
        boundaries[offset] = true;

        if matches!(
            opcode,
            Op::LocalI32PredicateJump | Op::LocalI32PredicateJumpKeep
        ) {
            boundaries[offset + 9] = true;
        }
        offset += length;
    }
    boundaries[bytecode.len()] = true;

    let mut depths = vec![None; bytecode.len() + 1];
    depths[0] = Some(0usize);
    let mut handler_depths = vec![None; bytecode.len() + 1];
    handler_depths[0] = Some(0usize);
    let mut pending = vec![0usize];
    while let Some(offset) = pending.pop() {
        if offset == bytecode.len() {
            return Err(StartupSnapshotBytecodeError::MissingTerminalReturn);
        }
        let raw = bytecode[offset];
        let opcode = op_from_byte(raw).expect("instruction boundary was validated above");
        let length =
            instruction_len_at(bytecode, offset).expect("instruction boundary was validated above");
        let next = offset + length;
        let mut stack_depth = depths[offset].expect("worklist entries carry a stack depth");
        let mut handler_depth =
            handler_depths[offset].expect("worklist entries carry a handler depth");
        let mut successors = Vec::with_capacity(2);
        let mut terminal = false;
        match opcode {
            Op::PushNull
            | Op::PushUndef
            | Op::PushTrue
            | Op::PushFalse
            | Op::PushTDZ
            | Op::PushI32
            | Op::PushThis
            | Op::PushNewTarget => stack_depth += 1,

            Op::PushThisRaw => stack_depth += 1,

            Op::GetSuperConstructor => stack_depth += 1,

            Op::CheckConstructor => {
                stack_depth = stack_depth
                    .checked_sub(1)
                    .ok_or(StartupSnapshotBytecodeError::StackUnderflow { offset })?;
            }

            Op::PropagateNewTarget => {}

            Op::SetThis => {
                stack_depth = stack_depth
                    .checked_sub(1)
                    .ok_or(StartupSnapshotBytecodeError::StackUnderflow { offset })?;
            }

            Op::SetThisTDZ => {}
            Op::Pop => {
                stack_depth = stack_depth
                    .checked_sub(1)
                    .ok_or(StartupSnapshotBytecodeError::StackUnderflow { offset })?
            }
            Op::Swap => {
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
            }
            Op::Typeof => {
                if stack_depth == 0 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
            }
            Op::Not => {

                if stack_depth == 0 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
            }
            Op::ToNumeric => {
                if stack_depth == 0 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
            }
            Op::ToString => {
                if stack_depth == 0 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
            }
            Op::Inc => {
                if stack_depth == 0 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
            }
            Op::Neg => {

                if stack_depth == 0 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
            }
            Op::StrictEq | Op::StrictNe => {
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= 1;
            }
            Op::In | Op::Instanceof => {

                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= 1;
            }

            Op::GetIndex | Op::DeleteIndex => {
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= 1;
            }
            Op::Add => {
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= 1;
            }
            Op::Sub
            | Op::Mul
            | Op::Mod
            | Op::BitAnd
            | Op::BitOr
            | Op::BitXor
            | Op::Div
            | Op::Shl
            | Op::Shr
            | Op::UShr => {
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= 1;
            }
            Op::Le | Op::Ge => {
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= 1;
            }
            Op::Lt | Op::Gt => {
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= 1;
            }
            Op::CheckSuperclassConstructor => {
                stack_depth = stack_depth
                    .checked_sub(1)
                    .ok_or(StartupSnapshotBytecodeError::StackUnderflow { offset })?;
            }
            Op::SuperclassPrototype => {
                if stack_depth == 0 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
            }
            Op::SetPrototype => {
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= 2;
            }
            Op::SetClassPrototype => {
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= 1;
            }
            Op::SetClassConstructorParent => {
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= 2;
            }
            Op::Dup => {
                if stack_depth == 0 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth += 1;
            }
            Op::Return => {
                stack_depth = stack_depth
                    .checked_sub(1)
                    .ok_or(StartupSnapshotBytecodeError::StackUnderflow { offset })?;
                terminal = true;
            }
            Op::Throw => {
                stack_depth = stack_depth
                    .checked_sub(1)
                    .ok_or(StartupSnapshotBytecodeError::StackUnderflow { offset })?;
                terminal = true;
            }
            Op::ReturnUndef => terminal = true,
            Op::LoadUpvalue => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= upvalue_count {
                    return Err(StartupSnapshotBytecodeError::UpvalueOutOfRange { offset, index });
                }
                stack_depth += 1;
            }
            Op::LoadLocal => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange { offset, index });
                }
                stack_depth += 1;
            }
            Op::StoreLocal | Op::InitLocal => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange { offset, index });
                }
                stack_depth = stack_depth
                    .checked_sub(1)
                    .ok_or(StartupSnapshotBytecodeError::StackUnderflow { offset })?;
            }
            Op::ResetLocalCell => {
                let index = decode_u16(bytecode, offset + 1);

                if usize::from(index) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange { offset, index });
                }
            }
            Op::CaptureLocal => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange { offset, index });
                }
                if stack_depth == 0 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
            }
            Op::CaptureUpvalue => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= upvalue_count {
                    return Err(StartupSnapshotBytecodeError::UpvalueOutOfRange { offset, index });
                }
                if stack_depth == 0 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
            }
            Op::StoreUpvalue => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= upvalue_count {
                    return Err(StartupSnapshotBytecodeError::UpvalueOutOfRange { offset, index });
                }
                stack_depth = stack_depth
                    .checked_sub(1)
                    .ok_or(StartupSnapshotBytecodeError::StackUnderflow { offset })?;
            }
            Op::MakeClosure | Op::MakeArrow => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= constant_count {
                    return Err(StartupSnapshotBytecodeError::ConstantOutOfRange { offset, index });
                }
                stack_depth += 1;
            }
            Op::GetProp => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= constant_count {
                    return Err(StartupSnapshotBytecodeError::ConstantOutOfRange { offset, index });
                }
                if stack_depth == 0 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
            }
            Op::PushLiteral => {
                let index = usize::from(decode_u16(bytecode, offset + 1));
                if index >= literal_count {
                    return Err(StartupSnapshotBytecodeError::ConstantOutOfRange {
                        offset,
                        index: index as u16,
                    });
                }
                stack_depth += 1;
            }
            Op::LoadGlobal | Op::LoadGlobalOrUndef => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= constant_count {
                    return Err(StartupSnapshotBytecodeError::ConstantOutOfRange { offset, index });
                }
                stack_depth += 1;
            }
            Op::PushConst => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= constant_count {
                    return Err(StartupSnapshotBytecodeError::ConstantOutOfRange { offset, index });
                }
                stack_depth += 1;
            }
            Op::Call => {
                let argc = usize::from(bytecode[offset + 1]);
                if stack_depth < argc + 1 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= argc;
            }
            Op::New => {
                let argc = usize::from(bytecode[offset + 1]);

                if stack_depth < argc + 1 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= argc;
            }
            Op::NewArray => {

                stack_depth += 1;
            }
            Op::NewObject => {

                stack_depth += 1;
            }
            Op::NewObjectWithCapacity => {

                stack_depth += 1;
            }
            Op::InitPropStaticSlot => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= constant_count {
                    return Err(StartupSnapshotBytecodeError::ConstantOutOfRange { offset, index });
                }
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= 1;
            }
            Op::SetProp | Op::SetPropStrict => {
                let index = decode_u16(bytecode, offset + 1);
                if usize::from(index) >= constant_count {
                    return Err(StartupSnapshotBytecodeError::ConstantOutOfRange { offset, index });
                }
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }

                stack_depth -= 1;
            }
            Op::SetIndex | Op::SetIndexStrict => {
                if stack_depth < 3 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }

                stack_depth -= 2;
            }
            Op::InitIndex => {
                if stack_depth < 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= 1;
            }
            Op::CallMethod => {
                let argc = usize::from(bytecode[offset + 1]);
                if stack_depth < argc + 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                stack_depth -= argc + 1;
            }
            Op::TailCall => {
                let argc = usize::from(bytecode[offset + 1]);

                if stack_depth < argc + 1 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                terminal = true;
            }
            Op::TailCallMethod => {
                let argc = usize::from(bytecode[offset + 1]);

                if stack_depth < argc + 2 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                terminal = true;
            }
            Op::ForOfFastNext => {
                let iter_slot = decode_u16(bytecode, offset + 1);
                let bind_slot = decode_u16(bytecode, offset + 3);
                if usize::from(iter_slot) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                        offset,
                        index: iter_slot,
                    });
                }
                if usize::from(bind_slot) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                        offset,
                        index: bind_slot,
                    });
                }
                let done_target = i64::try_from(next)
                    .ok()
                    .and_then(|next| next.checked_add(i64::from(decode_i32(bytecode, offset + 5))))
                    .and_then(|target| usize::try_from(target).ok())
                    .filter(|target| boundaries.get(*target).copied().unwrap_or(false))
                    .ok_or(StartupSnapshotBytecodeError::InvalidJumpTarget { offset })?;
                let next_iter_displacement =
                    i16::from_le_bytes([bytecode[offset + 9], bytecode[offset + 10]]);
                let next_iter_target = i64::try_from(next)
                    .ok()
                    .and_then(|next| next.checked_add(i64::from(next_iter_displacement)))
                    .and_then(|target| usize::try_from(target).ok())
                    .filter(|target| boundaries.get(*target).copied().unwrap_or(false))
                    .ok_or(StartupSnapshotBytecodeError::InvalidJumpTarget { offset })?;

                successors.push((done_target, stack_depth));
                successors.push((next_iter_target, stack_depth));
                successors.push((next, stack_depth));
            }
            Op::LocalI32PredicateJump => {
                let local_slot = decode_u16(bytecode, offset + 1);
                if usize::from(local_slot) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                        offset,
                        index: local_slot,
                    });
                }
                if !matches!(
                    op_from_byte(bytecode[offset + 7]),
                    Some(Op::StrictEq | Op::StrictNe | Op::Lt | Op::Gt | Op::Le | Op::Ge)
                ) || bytecode[offset + 8] != 0
                    || !matches!(
                        op_from_byte(bytecode[offset + 9]),
                        Some(Op::JumpIfTrue | Op::JumpIfFalse)
                    )
                {
                    return Err(StartupSnapshotBytecodeError::UnsupportedOpcode { offset, opcode });
                }
                let target = i64::try_from(next)
                    .ok()
                    .and_then(|next| next.checked_add(i64::from(decode_i32(bytecode, offset + 10))))
                    .and_then(|target| usize::try_from(target).ok())
                    .filter(|target| boundaries.get(*target).copied().unwrap_or(false))
                    .ok_or(StartupSnapshotBytecodeError::InvalidJumpTarget { offset })?;

                successors.push((target, stack_depth));
                successors.push((next, stack_depth));
            }
            Op::LocalI32PredicateJumpKeep => {
                let local_slot = decode_u16(bytecode, offset + 1);
                if usize::from(local_slot) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                        offset,
                        index: local_slot,
                    });
                }
                if !matches!(
                    op_from_byte(bytecode[offset + 7]),
                    Some(Op::StrictEq | Op::StrictNe | Op::Lt | Op::Gt | Op::Le | Op::Ge)
                ) || bytecode[offset + 8] != 0
                    || !matches!(
                        op_from_byte(bytecode[offset + 9]),
                        Some(Op::JumpIfTrueKeep | Op::JumpIfFalseKeep)
                    )
                    || bytecode[offset + 14] != Op::Pop as u8
                {
                    return Err(StartupSnapshotBytecodeError::UnsupportedOpcode { offset, opcode });
                }

                let target = i64::try_from(offset + 14)
                    .ok()
                    .and_then(|base| base.checked_add(i64::from(decode_i32(bytecode, offset + 10))))
                    .and_then(|target| usize::try_from(target).ok())
                    .filter(|target| boundaries.get(*target).copied().unwrap_or(false))
                    .ok_or(StartupSnapshotBytecodeError::InvalidJumpTarget { offset })?;
                let retained_depth = stack_depth
                    .checked_add(1)
                    .ok_or(StartupSnapshotBytecodeError::TooLarge)?;

                successors.push((target, retained_depth));
                successors.push((next, stack_depth));
            }
            Op::LocalRelationalJump => {
                let lhs_slot = decode_u16(bytecode, offset + 1);
                let rhs_slot = decode_u16(bytecode, offset + 3);
                if usize::from(lhs_slot) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                        offset,
                        index: lhs_slot,
                    });
                }
                if usize::from(rhs_slot) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                        offset,
                        index: rhs_slot,
                    });
                }
                if !matches!(
                    op_from_byte(bytecode[offset + 5]),
                    Some(Op::Lt | Op::Gt | Op::Le | Op::Ge)
                ) || !matches!(
                    op_from_byte(bytecode[offset + 6]),
                    Some(Op::JumpIfTrue | Op::JumpIfFalse)
                ) {
                    return Err(StartupSnapshotBytecodeError::UnsupportedOpcode { offset, opcode });
                }
                let target = i64::try_from(next)
                    .ok()
                    .and_then(|next| next.checked_add(i64::from(decode_i32(bytecode, offset + 7))))
                    .and_then(|target| usize::try_from(target).ok())
                    .filter(|target| boundaries.get(*target).copied().unwrap_or(false))
                    .ok_or(StartupSnapshotBytecodeError::InvalidJumpTarget { offset })?;

                successors.push((target, stack_depth));
                successors.push((next, stack_depth));
            }
            Op::LocalI32AddStorePop => {
                let local_slot = decode_u16(bytecode, offset + 1);
                let store_slot = decode_u16(bytecode, offset + 7);
                if usize::from(local_slot) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                        offset,
                        index: local_slot,
                    });
                }
                if usize::from(store_slot) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                        offset,
                        index: store_slot,
                    });
                }

                if bytecode[offset + 9..next].iter().any(|byte| *byte != 0) {
                    return Err(StartupSnapshotBytecodeError::UnsupportedOpcode { offset, opcode });
                }
            }
            Op::LocalI32AddStorePopJump => {
                let local_slot = decode_u16(bytecode, offset + 1);
                let store_slot = decode_u16(bytecode, offset + 7);
                if usize::from(local_slot) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                        offset,
                        index: local_slot,
                    });
                }
                if usize::from(store_slot) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                        offset,
                        index: store_slot,
                    });
                }
                if bytecode[offset + 9..offset + 14]
                    .iter()
                    .any(|byte| *byte != 0)
                    || op_from_byte(bytecode[offset + 14]) != Some(Op::Jump)
                {
                    return Err(StartupSnapshotBytecodeError::UnsupportedOpcode { offset, opcode });
                }
                let target = i64::try_from(next)
                    .ok()
                    .and_then(|next| next.checked_add(i64::from(decode_i32(bytecode, offset + 15))))
                    .and_then(|target| usize::try_from(target).ok())
                    .filter(|target| boundaries.get(*target).copied().unwrap_or(false))
                    .ok_or(StartupSnapshotBytecodeError::InvalidJumpTarget { offset })?;
                successors.push((target, stack_depth));
            }
            Op::IncLocalNoResultJump | Op::DecLocalNoResultJump => {
                let slot = decode_u16(bytecode, offset + 1);
                if usize::from(slot) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                        offset,
                        index: slot,
                    });
                }
                if op_from_byte(bytecode[offset + 3]) != Some(Op::Jump) {
                    return Err(StartupSnapshotBytecodeError::UnsupportedOpcode { offset, opcode });
                }
                let target = i64::try_from(next)
                    .ok()
                    .and_then(|next| next.checked_add(i64::from(decode_i32(bytecode, offset + 4))))
                    .and_then(|target| usize::try_from(target).ok())
                    .filter(|target| boundaries.get(*target).copied().unwrap_or(false))
                    .ok_or(StartupSnapshotBytecodeError::InvalidJumpTarget { offset })?;
                successors.push((target, stack_depth));
            }
            Op::IncLocalNoResult => {
                let slot = decode_u16(bytecode, offset + 1);
                if usize::from(slot) >= local_count {
                    return Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                        offset,
                        index: slot,
                    });
                }
            }
            Op::TryEnter => {
                let handler = usize::try_from(decode_u32(bytecode, offset + 1))
                    .ok()
                    .filter(|target| boundaries.get(*target).copied().unwrap_or(false))
                    .ok_or(StartupSnapshotBytecodeError::InvalidJumpTarget { offset })?;

                let _ = handler;
                handler_depth = handler_depth
                    .checked_add(1)
                    .ok_or(StartupSnapshotBytecodeError::TooLarge)?;
            }
            Op::TryExit => {
                handler_depth = handler_depth
                    .checked_sub(1)
                    .ok_or(StartupSnapshotBytecodeError::HandlerUnderflow { offset })?;
            }
            Op::JumpIfTrueKeep | Op::JumpIfFalseKeep => {
                if stack_depth == 0 {
                    return Err(StartupSnapshotBytecodeError::StackUnderflow { offset });
                }
                let target = i64::try_from(next)
                    .ok()
                    .and_then(|next| next.checked_add(i64::from(decode_i32(bytecode, offset + 1))))
                    .and_then(|target| usize::try_from(target).ok())
                    .filter(|target| boundaries.get(*target).copied().unwrap_or(false))
                    .ok_or(StartupSnapshotBytecodeError::InvalidJumpTarget { offset })?;

                successors.push((target, stack_depth));
                successors.push((next, stack_depth));
            }
            Op::Jump | Op::JumpIfFalse | Op::JumpIfTrue | Op::JumpIfNullish => {
                if matches!(opcode, Op::JumpIfFalse | Op::JumpIfTrue | Op::JumpIfNullish) {
                    stack_depth = stack_depth
                        .checked_sub(1)
                        .ok_or(StartupSnapshotBytecodeError::StackUnderflow { offset })?;
                }
                let target = i64::try_from(next)
                    .ok()
                    .and_then(|next| next.checked_add(i64::from(decode_i32(bytecode, offset + 1))))
                    .and_then(|target| usize::try_from(target).ok())
                    .filter(|target| boundaries.get(*target).copied().unwrap_or(false))
                    .ok_or(StartupSnapshotBytecodeError::InvalidJumpTarget { offset })?;
                successors.push((target, stack_depth));
                if matches!(opcode, Op::JumpIfFalse | Op::JumpIfTrue | Op::JumpIfNullish) {
                    successors.push((next, stack_depth));
                }
            }
            _ => return Err(StartupSnapshotBytecodeError::UnsupportedOpcode { offset, opcode }),
        }
        if !terminal && successors.is_empty() {
            successors.push((next, stack_depth));
        }
        for (successor, successor_stack_depth) in successors {
            if successor == bytecode.len() {
                return Err(StartupSnapshotBytecodeError::MissingTerminalReturn);
            }
            match depths[successor] {
                Some(previous)
                    if previous != successor_stack_depth
                        || handler_depths[successor] != Some(handler_depth) =>
                {
                    return Err(StartupSnapshotBytecodeError::StackDepthMismatch {
                        offset: successor,
                    });
                }
                Some(_) => {}
                None => {
                    depths[successor] = Some(successor_stack_depth);
                    handler_depths[successor] = Some(handler_depth);
                    pending.push(successor);
                }
            }
        }
    }
    Ok(())
}

pub fn validate_startup_snapshot_script_bytecode(
    bytecode: &[u8],
    constant_count: usize,
    literal_count: usize,
    local_count: usize,
) -> Result<(), StartupSnapshotScriptBytecodeError> {
    if bytecode.is_empty() {
        return Err(StartupSnapshotScriptBytecodeError::Bytecode(
            StartupSnapshotBytecodeError::Empty,
        ));
    }
    if bytecode.len() > STARTUP_SNAPSHOT_MAX_FUNCTION_BYTECODE {
        return Err(StartupSnapshotScriptBytecodeError::Bytecode(
            StartupSnapshotBytecodeError::TooLarge,
        ));
    }

    let mut offset = 0;
    let mut stack_depth = 0usize;
    let mut terminal = false;
    while offset < bytecode.len() {
        let raw = bytecode[offset];
        let Some(opcode) = op_from_byte(raw) else {
            return Err(StartupSnapshotScriptBytecodeError::Bytecode(
                StartupSnapshotBytecodeError::UnknownOpcode {
                    offset,
                    opcode: raw,
                },
            ));
        };
        let Some(length) = instruction_len_at(bytecode, offset) else {
            return Err(StartupSnapshotScriptBytecodeError::Bytecode(
                StartupSnapshotBytecodeError::TruncatedInstruction { offset },
            ));
        };
        if offset + length > bytecode.len() || terminal {
            return Err(StartupSnapshotScriptBytecodeError::Bytecode(
                StartupSnapshotBytecodeError::TruncatedInstruction { offset },
            ));
        }
        let local = |index: u16| {
            if usize::from(index) >= local_count {
                Err(StartupSnapshotScriptBytecodeError::LocalOutOfRange { offset, index })
            } else {
                Ok(())
            }
        };
        let constant = |index: u16| {
            if usize::from(index) >= constant_count {
                Err(StartupSnapshotScriptBytecodeError::Bytecode(
                    StartupSnapshotBytecodeError::ConstantOutOfRange { offset, index },
                ))
            } else {
                Ok(())
            }
        };
        match opcode {
            Op::PushTDZ => stack_depth += 1,
            Op::InitLocal => {
                local(decode_u16(bytecode, offset + 1))?;
                if stack_depth == 0 {
                    return Err(StartupSnapshotScriptBytecodeError::StackUnderflow {
                        offset,
                        opcode,
                    });
                }
                stack_depth -= 1;
            }
            Op::LoadGlobal => {
                constant(decode_u16(bytecode, offset + 1))?;
                stack_depth += 1;
            }
            Op::SetProp | Op::SetPropStrict => {
                constant(decode_u16(bytecode, offset + 1))?;
                if stack_depth < 2 {
                    return Err(StartupSnapshotScriptBytecodeError::StackUnderflow {
                        offset,
                        opcode,
                    });
                }
                stack_depth -= 1;
            }
            Op::SetIndex | Op::SetIndexStrict => {
                if stack_depth < 3 {
                    return Err(StartupSnapshotScriptBytecodeError::StackUnderflow {
                        offset,
                        opcode,
                    });
                }
                stack_depth -= 2;
            }
            Op::PushLiteral => {
                let index = u32::from(decode_u16(bytecode, offset + 1));
                if index as usize >= literal_count {
                    return Err(StartupSnapshotScriptBytecodeError::LiteralOutOfRange {
                        offset,
                        index,
                    });
                }
                stack_depth += 1;
            }
            Op::Call => {
                let argument_count = usize::from(bytecode[offset + 1]);
                if stack_depth < argument_count + 1 {
                    return Err(StartupSnapshotScriptBytecodeError::StackUnderflow {
                        offset,
                        opcode,
                    });
                }
                stack_depth -= argument_count;
            }
            Op::LoadLocal => {
                local(decode_u16(bytecode, offset + 1))?;
                stack_depth += 1;
            }
            Op::Pop => {
                if stack_depth == 0 {
                    return Err(StartupSnapshotScriptBytecodeError::StackUnderflow {
                        offset,
                        opcode,
                    });
                }
                stack_depth -= 1;
            }
            Op::ReturnUndef => terminal = true,
            _ => {
                return Err(StartupSnapshotScriptBytecodeError::Bytecode(
                    StartupSnapshotBytecodeError::UnsupportedOpcode { offset, opcode },
                ));
            }
        }
        offset += length;
    }
    if !terminal {
        return Err(StartupSnapshotScriptBytecodeError::MissingTerminalReturn);
    }
    Ok(())
}

fn validate_startup_snapshot_script_provenance(
    bytecode: &[u8],
    source_map: &[(usize, rusty_js_ast::Span)],
    source_text: Option<&str>,
    line_starts: &[u32],
) -> Result<(), StartupSnapshotScriptBytecodeError> {
    let source_len = source_text.map(str::len);
    for (pc, span) in source_map {
        let start = span.start();
        let end = span.end();
        if *pc > bytecode.len() || end < start || source_len.is_some_and(|len| end > len) {
            return Err(StartupSnapshotScriptBytecodeError::SourceMapOutOfRange {
                pc: *pc,
                start,
                end,
            });
        }
    }
    let mut previous = None;
    for offset in line_starts {
        if previous.is_some_and(|prior| *offset < prior)
            || source_len.is_some_and(|len| *offset as usize > len)
        {
            return Err(StartupSnapshotScriptBytecodeError::LineStartOutOfRange {
                offset: *offset,
            });
        }
        previous = Some(*offset);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler::UpvalueSource;
    use crate::op::{encode_i32, encode_op, encode_u16};

    #[test]
    fn source_map_record_round_trips_and_rejects_bad_span() {
        let entries = vec![(3, rusty_js_ast::Span::new(4, 9))];
        let bytes = encode_startup_snapshot_source_map(&entries).unwrap();
        assert_eq!(decode_startup_snapshot_source_map(&bytes).unwrap(), entries);
        let mut malformed = bytes;
        malformed[8..12].copy_from_slice(&10u32.to_le_bytes());
        malformed[12..16].copy_from_slice(&2u32.to_le_bytes());
        assert!(decode_startup_snapshot_source_map(&malformed).is_err());
    }

    #[test]
    fn line_start_record_round_trips_and_rejects_descending_offsets() {
        let bytes = encode_startup_snapshot_line_starts(&[0, 4, 9]).unwrap();
        assert_eq!(
            decode_startup_snapshot_line_starts(&bytes).unwrap(),
            vec![0, 4, 9]
        );
        let mut malformed = bytes;
        malformed[8..12].copy_from_slice(&8u32.to_le_bytes());
        malformed[12..16].copy_from_slice(&2u32.to_le_bytes());
        assert!(decode_startup_snapshot_line_starts(&malformed).is_err());
    }

    #[test]
    fn script_provenance_rejects_coordinates_outside_admitted_source() {
        let bytecode = vec![Op::ReturnUndef as u8];
        assert!(matches!(
            validate_startup_snapshot_script_provenance(
                &bytecode,
                &[(2, rusty_js_ast::Span::new(0, 1))],
                Some("x"),
                &[0],
            ),
            Err(StartupSnapshotScriptBytecodeError::SourceMapOutOfRange { .. })
        ));
        assert!(matches!(
            validate_startup_snapshot_script_provenance(&bytecode, &[], Some("x"), &[2]),
            Err(StartupSnapshotScriptBytecodeError::LineStartOutOfRange { .. })
        ));
    }

    #[test]
    fn snapshot_config_builder_exposes_the_first_module_image_receiver() {

        let module = crate::compile_script_goal_with_url(
            "'use strict'; const fs = require('fs'); fs.foo = 'I am from the snapshot';",
            "file:///snapshot-builder.js",
        )
        .unwrap();
        assert_eq!(module.locals.len(), 1);
        assert!(module
            .constants
            .entries()
            .iter()
            .any(|constant| matches!(constant, Constant::String(value) if value == "require")));
        let mut offset = 0;
        let mut opcodes = Vec::new();
        while offset < module.bytecode.len() {
            let opcode = crate::op::op_from_byte(module.bytecode[offset]).unwrap();
            opcodes.push(opcode);
            offset += crate::op::instruction_len_at(&module.bytecode, offset).unwrap();
        }
        assert_eq!(
            opcodes,
            vec![
                Op::PushTDZ,
                Op::InitLocal,
                Op::PushLiteral,
                Op::Pop,
                Op::LoadGlobal,
                Op::PushLiteral,
                Op::Call,
                Op::InitLocal,
                Op::LoadLocal,
                Op::PushLiteral,
                Op::SetPropStrict,
                Op::Pop,
                Op::ReturnUndef,
            ]
        );
        assert_eq!(
            validate_startup_snapshot_script_bytecode(
                &module.bytecode,
                module.constants.entries().len(),
                module.constants.literals().len(),
                module.locals.len(),
            ),
            Ok(())
        );
        let record = StartupSnapshotScriptRecord::capture(&module).unwrap();
        let encoded = record.encode().unwrap();
        let decoded = StartupSnapshotScriptRecord::decode(&encoded).unwrap();
        assert_eq!(decoded.bytecode, record.bytecode);
        assert_eq!(decoded.source_map, record.source_map);
        assert_eq!(decoded.line_starts, record.line_starts);
        let restored = decoded.materialize().unwrap();
        assert_eq!(restored.bytecode, module.bytecode);
        assert_eq!(restored.locals.len(), module.locals.len());
        assert_eq!(
            restored.constants.entries().len(),
            module.constants.entries().len()
        );
        assert_eq!(
            restored.constants.literals().len(),
            module.constants.literals().len()
        );
        assert_eq!(
            validate_startup_snapshot_bytecode(
                &module.bytecode,
                module.constants.entries().len(),
                0,
            ),
            Err(StartupSnapshotBytecodeError::UnsupportedOpcode {
                offset: 0,
                opcode: Op::PushTDZ,
            })
        );
    }

    #[test]
    fn script_record_rejects_foreign_and_trailing_image_bytes() {
        let module = crate::compile_script_goal_with_url(
            "const fs = require('fs'); fs.foo = 'snapshot';",
            "file:///snapshot.js",
        )
        .unwrap();
        let record = StartupSnapshotScriptRecord::capture(&module).unwrap();
        let mut encoded = record.encode().unwrap();
        encoded.extend_from_slice(&[0]);
        assert!(matches!(
            StartupSnapshotScriptRecord::decode(&encoded),
            Err(StartupSnapshotScriptRecordError::MalformedRecord)
        ));
        assert!(matches!(
            StartupSnapshotScriptRecord::decode(b"not-a-script-record"),
            Err(StartupSnapshotScriptRecordError::ForeignRecord)
        ));
    }

    #[test]
    fn script_factory_record_forces_lazy_children_into_bounded_frame_records() {
        crate::compiler::set_eval_expression_completion_return(true);
        let module = crate::compile_script_goal_with_url(
            "(function (native) { const captured = native; return function read() { return captured; }; })",
            "node:internal/snapshot-factory.js",
        )
        .expect("compile eval factory fixture");
        crate::compiler::set_eval_expression_completion_return(false);

        let record = StartupSnapshotScriptFactoryRecord::capture(&module)
            .expect("capture function-rich eval factory");
        assert!(record.constants.iter().any(|constant| {
            matches!(
                constant,
                StartupSnapshotFrameConstant::EagerFrame(_)
                    | StartupSnapshotFrameConstant::EagerLeaf(_)
            )
        }));
        let bytes = record.encode().expect("encode bounded factory record");
        let restored = StartupSnapshotScriptFactoryRecord::decode(&bytes)
            .expect("decode bounded factory record")
            .materialize()
            .expect("materialize bounded factory record");
        assert!(restored
            .constants
            .entries()
            .iter()
            .any(|constant| matches!(constant, Constant::Function(_))));
        assert!(restored.eval_expression_completion_return);

        let mut corrupt = bytes;
        corrupt[0] ^= 0xff;
        assert!(matches!(
            StartupSnapshotScriptFactoryRecord::decode(&corrupt),
            Err(StartupSnapshotScriptRecordError::ForeignRecord)
        ));
    }

    #[test]
    fn admits_bounded_capture_arithmetic() {
        let mut bytecode = Vec::new();
        encode_op(&mut bytecode, Op::LoadUpvalue);
        encode_u16(&mut bytecode, 0);
        encode_op(&mut bytecode, Op::PushI32);
        encode_i32(&mut bytecode, 1);
        encode_op(&mut bytecode, Op::Add);
        encode_op(&mut bytecode, Op::Return);
        assert_eq!(validate_startup_snapshot_bytecode(&bytecode, 0, 1), Ok(()));
    }

    #[test]
    fn rejects_untrusted_indirect_operands_before_execution() {
        let mut bytecode = Vec::new();
        encode_op(&mut bytecode, Op::PushConst);
        encode_u16(&mut bytecode, 0);
        encode_op(&mut bytecode, Op::Return);
        assert_eq!(
            validate_startup_snapshot_bytecode(&bytecode, 0, 0),
            Err(StartupSnapshotBytecodeError::ConstantOutOfRange {
                offset: 0,
                index: 0
            })
        );
    }

    #[test]
    fn rejects_a_known_but_unproven_instruction() {
        assert_eq!(
            validate_startup_snapshot_bytecode(
                &[Op::LoadLocal as u8, 0, 0, Op::Return as u8],
                0,
                0
            ),
            Err(StartupSnapshotBytecodeError::UnsupportedOpcode {
                offset: 0,
                opcode: Op::LoadLocal
            })
        );
    }

    #[test]
    fn leaf_validator_admits_push_this() {
        assert_eq!(
            validate_startup_snapshot_bytecode(&[Op::PushThis as u8, Op::Return as u8], 0, 0,),
            Ok(())
        );
    }

    #[test]
    fn local_load_requires_a_frame_record() {
        let module = crate::compile_script_goal_with_url(
            "function localRead() { let value = 1; return value; }",
            "file:///startup-snapshot-local-read.js",
        )
        .expect("compile local-read fixture");
        let proto = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "localRead" => Some(proto),
                _ => None,
            })
            .expect("local-read proto");
        assert!(proto
            .bytecode
            .iter()
            .any(|byte| *byte == Op::LoadLocal as u8));
        assert!(matches!(
            StartupSnapshotFunctionRecord::capture(proto),
            Err(StartupSnapshotFunctionRecordError::NestedFrameRequired)
        ));
    }

    #[test]
    fn function_record_round_trips_an_eager_capture_proto() {
        let mut bytecode = Vec::new();
        encode_op(&mut bytecode, Op::LoadUpvalue);
        encode_u16(&mut bytecode, 0);
        encode_op(&mut bytecode, Op::PushI32);
        encode_i32(&mut bytecode, 1);
        encode_op(&mut bytecode, Op::Add);
        encode_op(&mut bytecode, Op::Return);
        let proto = FunctionProto {
            bytecode: bytecode.clone(),
            constants: ConstantsPool::new(),
            params: 0,
            display_name: "add".into(),
            function_length: 0,
            has_simple_parameters: true,
            locals: Vec::new(),
            catch_param_names: Vec::new(),
            upvalues: vec![UpvalueDescriptor {
                source: UpvalueSource::Local(0),
                name: "captured".into(),
                is_fn_self_name: false,
            }],
            upvalue_binding_origins: None,
            declaration_binding_origin: None,
            rest_param_slot: None,
            arguments_slot: None,
            self_name_slot: None,
            self_name_is_immutable: false,
            param_prologue_end: 0,
            is_generator: false,
            line_starts: Rc::new(Vec::new()),
            source_map: Vec::new(),
            call_method_sites: Vec::new(),
            construct_tags: Vec::new(),
            source_url: String::new(),
            source_text: None,
            diagnostic_source_text: None,
            is_async: false,
            strict: false,
            is_method: true,
            arguments_forbidden: false,
            is_class_constructor: false,
        };
        let record =
            StartupSnapshotFunctionRecord::capture(&proto).expect("capture portable record");
        let bytes = record.encode().expect("encode portable record");
        let restored = StartupSnapshotFunctionRecord::decode(&bytes)
            .expect("decode portable record")
            .materialize()
            .expect("materialize portable record");
        assert_eq!(restored.bytecode, bytecode);
        assert_eq!(restored.display_name, "add");
        assert_eq!(restored.upvalues, proto.upvalues);
        assert!(restored.is_method);
    }

    #[test]
    fn family_proto_record_round_trips_the_capture_origin_vector() {
        let module = crate::compile_script_goal_with_url(
            "function factory() { const captured = 7; return function read() { return captured; }; }",
            "file:///family-origin.js",
        )
        .expect("compile portable-family fixture");
        let factory = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "factory" => Some(proto.clone()),
                Constant::LazyFunction(lazy) if lazy.metadata().display_name == "factory" => {
                    Some(lazy.proto_rc())
                }
                _ => None,
            })
            .expect("factory proto");
        let read = factory
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "read" => Some(proto.clone()),
                Constant::LazyFunction(lazy) if lazy.metadata().display_name == "read" => {
                    Some(lazy.proto_rc())
                }
                _ => None,
            })
            .expect("capturing leaf proto");

        let record = StartupSnapshotClosureFamilyProtoRecord::capture(&read)
            .expect("capture origin-bearing portable leaf");
        assert_eq!(record.upvalues.len(), 1);
        assert_eq!(record.upvalue_binding_origins.len(), 1);
        assert_eq!(record.upvalue_binding_origins[0].name, "captured");
        let restored = StartupSnapshotClosureFamilyProtoRecord::decode(&record.encode().unwrap())
            .expect("decode origin-bearing portable leaf")
            .materialize()
            .expect("materialize origin-bearing portable leaf");
        assert_eq!(restored.upvalues, read.upvalues);
        assert_eq!(
            restored
                .upvalue_binding_origins
                .as_ref()
                .and_then(|origins| origins.first())
                .and_then(Option::as_ref)
                .map(|origin| origin.name.as_str()),
            Some("captured")
        );
    }

    #[test]
    fn family_proto_record_rejects_missing_and_forged_origins() {
        let proto = FunctionProto {
            bytecode: vec![Op::LoadUpvalue as u8, 0, 0, Op::Return as u8],
            constants: ConstantsPool::new(),
            params: 0,
            display_name: "read".into(),
            function_length: 0,
            has_simple_parameters: true,
            locals: Vec::new(),
            catch_param_names: Vec::new(),
            upvalues: vec![UpvalueDescriptor {
                source: crate::UpvalueSource::Local(0),
                name: "captured".into(),
                is_fn_self_name: false,
            }],
            upvalue_binding_origins: None,
            declaration_binding_origin: None,
            rest_param_slot: None,
            arguments_slot: None,
            self_name_slot: None,
            self_name_is_immutable: false,
            param_prologue_end: 0,
            is_generator: false,
            line_starts: Rc::new(Vec::new()),
            source_map: Vec::new(),
            call_method_sites: Vec::new(),
            construct_tags: Vec::new(),
            source_url: String::new(),
            source_text: None,
            diagnostic_source_text: None,
            is_async: false,
            strict: false,
            is_method: false,
            arguments_forbidden: false,
            is_class_constructor: false,
        };
        assert!(matches!(
            StartupSnapshotClosureFamilyProtoRecord::capture(&proto),
            Err(StartupSnapshotFunctionRecordError::MissingOrigin)
        ));
        let source = "const captured = 7;";
        let (fingerprint, length) = lazy_function_source_fingerprint(Some(source));
        let mut forged = proto;
        forged.upvalue_binding_origins = Some(vec![Some(BindingOrigin {
            name: "different".into(),
            owner_source_fingerprint: fingerprint,
            owner_source_length: length,
            owner_source: std::rc::Rc::new(source.into()),
            start: 6,
            end: 14,
            kind: BindingOriginKind::Const,
            lexical_path: Vec::new(),
        })]);
        assert!(matches!(
            StartupSnapshotClosureFamilyProtoRecord::capture(&forged),
            Err(StartupSnapshotFunctionRecordError::Origin)
        ));
    }

    #[test]
    fn leaf_record_names_the_nested_function_frame_boundary() {
        let module = crate::compile_script_goal_with_url(
            "function outer() { function inner() { return 1; } return inner; }",
            "file:///nested-frame-boundary.js",
        )
        .expect("compile nested eager fixture");
        let outer = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "outer" => Some(proto),
                _ => None,
            })
            .expect("outer eager proto");
        assert!(matches!(
            StartupSnapshotClosureFamilyProtoRecord::capture(outer),
            Err(StartupSnapshotFunctionRecordError::NestedFrameRequired)
        ));
    }

    #[test]
    fn frame_validator_admits_zero_capture_closure_edges_and_bounds_locals() {
        let bytecode = vec![
            Op::PushUndef as u8,
            Op::MakeClosure as u8,
            0,
            0,
            Op::StoreLocal as u8,
            0,
            0,
            Op::LoadLocal as u8,
            0,
            0,
            Op::Return as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 1, 0, 1, 0),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 1, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                offset: 4,
                index: 0,
            })
        );
    }

    #[test]
    fn frame_validator_admits_swap_only_with_two_stack_values() {
        let valid = vec![
            Op::PushUndef as u8,
            Op::PushUndef as u8,
            Op::Swap as u8,
            Op::Return as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&valid, 0, 0, 0, 0),
            Ok(())
        );
        let invalid = vec![Op::PushUndef as u8, Op::Swap as u8, Op::Return as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 1 })
        );
    }

    #[test]
    fn frame_record_round_trips_fresh_array_index_initialization() {
        let module = crate::compile_script_goal_with_url(
            "function oneElementArray() { return [1]; }",
            "file:///frame-record-array-index.js",
        )
        .expect("compile array-index frame fixture");
        let one_element_array = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "oneElementArray" => Some(proto),
                _ => None,
            })
            .expect("array-index eager proto");
        let frame = StartupSnapshotFunctionFrameRecord::capture(one_element_array)
            .expect("capture array-index frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&frame.encode().expect("encode"))
            .expect("decode")
            .materialize()
            .expect("materialize");
        assert!(restored
            .bytecode
            .iter()
            .any(|opcode| *opcode == Op::InitIndex as u8));
    }

    #[test]
    fn frame_record_round_trips_arrow_closure_edge() {
        let module = crate::compile_script_goal_with_url(
            "function outer() { return () => 1; }",
            "file:///frame-record-arrow.js",
        )
        .expect("compile arrow frame fixture");
        let outer = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "outer" => Some(proto),
                _ => None,
            })
            .expect("outer eager proto");
        let frame =
            StartupSnapshotFunctionFrameRecord::capture(outer).expect("capture arrow frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&frame.encode().expect("encode"))
            .expect("decode")
            .materialize()
            .expect("materialize");
        assert!(restored
            .bytecode
            .iter()
            .any(|opcode| *opcode == Op::MakeArrow as u8));
    }

    #[test]
    fn frame_validator_admits_optional_global_lookup() {
        let bytecode = vec![Op::LoadGlobalOrUndef as u8, 0, 0, Op::Return as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 1, 0, 0, 0),
            Ok(())
        );
    }

    #[test]
    fn frame_validator_admits_typeof_with_one_stack_value() {
        let valid = vec![Op::PushUndef as u8, Op::Typeof as u8, Op::Return as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&valid, 0, 0, 0, 0),
            Ok(())
        );
        let invalid = vec![Op::Typeof as u8, Op::ReturnUndef as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_admits_logical_not_with_one_stack_value() {
        let valid = vec![Op::PushUndef as u8, Op::Not as u8, Op::Return as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&valid, 0, 0, 0, 0),
            Ok(())
        );
        let invalid = vec![Op::Not as u8, Op::ReturnUndef as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_admits_to_string_with_one_stack_value() {
        let valid = vec![Op::PushUndef as u8, Op::ToString as u8, Op::Return as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&valid, 0, 0, 0, 0),
            Ok(())
        );
        let invalid = vec![Op::ToString as u8, Op::ReturnUndef as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_admits_strict_equality_with_two_stack_values() {
        let valid = vec![
            Op::PushUndef as u8,
            Op::PushUndef as u8,
            Op::StrictEq as u8,
            Op::Return as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&valid, 0, 0, 0, 0),
            Ok(())
        );
        let invalid = vec![
            Op::PushUndef as u8,
            Op::StrictEq as u8,
            Op::ReturnUndef as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 1 })
        );

        let strict_ne = vec![
            Op::PushUndef as u8,
            Op::PushUndef as u8,
            Op::StrictNe as u8,
            Op::Return as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&strict_ne, 0, 0, 0, 0),
            Ok(())
        );
    }

    #[test]
    fn frame_validator_admits_checked_conditional_control_flow() {
        let mut valid = vec![Op::PushUndef as u8, Op::JumpIfFalse as u8];
        encode_i32(&mut valid, 0);
        valid.push(Op::ReturnUndef as u8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&valid, 0, 0, 0, 0),
            Ok(())
        );

        let mut interior_target = vec![Op::PushUndef as u8, Op::JumpIfFalse as u8];
        encode_i32(&mut interior_target, -4);
        interior_target.push(Op::ReturnUndef as u8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&interior_target, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::InvalidJumpTarget { offset: 1 })
        );

        let mut true_branch = vec![Op::PushUndef as u8, Op::JumpIfTrue as u8];
        encode_i32(&mut true_branch, 0);
        true_branch.push(Op::ReturnUndef as u8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&true_branch, 0, 0, 0, 0),
            Ok(())
        );
        let mut true_branch_without_value = vec![Op::JumpIfTrue as u8];
        encode_i32(&mut true_branch_without_value, 0);
        true_branch_without_value.push(Op::ReturnUndef as u8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&true_branch_without_value, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_admits_nullish_conditional_control_flow() {
        let mut valid = vec![Op::PushUndef as u8, Op::JumpIfNullish as u8];
        encode_i32(&mut valid, 0);
        valid.push(Op::ReturnUndef as u8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&valid, 0, 0, 0, 0),
            Ok(())
        );
        let invalid = vec![Op::JumpIfNullish as u8, 0, 0, 0, 0, Op::ReturnUndef as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_admits_keep_conditional_control_flow() {
        let mut valid = vec![Op::PushFalse as u8, Op::JumpIfFalseKeep as u8];

        encode_i32(&mut valid, 2);
        valid.extend_from_slice(&[Op::Pop as u8, Op::PushTrue as u8, Op::Return as u8]);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&valid, 0, 0, 0, 0),
            Ok(())
        );

        let mut true_keep = vec![Op::PushTrue as u8, Op::JumpIfTrueKeep as u8];
        encode_i32(&mut true_keep, 2);
        true_keep.extend_from_slice(&[Op::Pop as u8, Op::PushFalse as u8, Op::Return as u8]);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&true_keep, 0, 0, 0, 0),
            Ok(())
        );

        let mut missing_value = vec![Op::JumpIfFalseKeep as u8];
        encode_i32(&mut missing_value, 0);
        missing_value.push(Op::ReturnUndef as u8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&missing_value, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_admits_fresh_object_capacity_allocation() {
        let bytecode = vec![Op::NewObjectWithCapacity as u8, 2, 0, Op::Return as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 0),
            Ok(())
        );
    }

    #[test]
    fn frame_validator_admits_static_object_property_initialization() {
        let bytecode = vec![
            Op::NewObjectWithCapacity as u8,
            1,
            0,
            Op::PushUndef as u8,
            Op::InitPropStaticSlot as u8,
            0,
            0,
            0,
            0,
            Op::Return as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 1, 0, 0, 0),
            Ok(())
        );
        let missing_value = vec![
            Op::NewObjectWithCapacity as u8,
            1,
            0,
            Op::InitPropStaticSlot as u8,
            0,
            0,
            0,
            0,
            Op::ReturnUndef as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&missing_value, 1, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 3 })
        );
    }

    #[test]
    fn frame_validator_admits_strict_property_write() {
        let bytecode = vec![
            Op::PushUndef as u8,
            Op::PushUndef as u8,
            Op::SetPropStrict as u8,
            0,
            0,
            Op::Pop as u8,
            Op::ReturnUndef as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 1, 0, 0, 0),
            Ok(())
        );
        let missing_value = vec![
            Op::PushUndef as u8,
            Op::SetPropStrict as u8,
            0,
            0,
            Op::ReturnUndef as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&missing_value, 1, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 1 })
        );
    }

    #[test]
    fn frame_validator_admits_property_write() {
        let bytecode = vec![
            Op::PushUndef as u8,
            Op::PushUndef as u8,
            Op::SetProp as u8,
            0,
            0,
            Op::Pop as u8,
            Op::ReturnUndef as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 1, 0, 0, 0),
            Ok(())
        );
        let missing_value = vec![
            Op::PushUndef as u8,
            Op::SetProp as u8,
            0,
            0,
            Op::ReturnUndef as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&missing_value, 1, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 1 })
        );
    }

    #[test]
    fn frame_validator_admits_computed_property_write() {
        let bytecode = vec![
            Op::PushUndef as u8,
            Op::PushUndef as u8,
            Op::PushUndef as u8,
            Op::SetIndexStrict as u8,
            Op::Pop as u8,
            Op::ReturnUndef as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 0),
            Ok(())
        );
        let missing_value = vec![
            Op::PushUndef as u8,
            Op::PushUndef as u8,
            Op::SetIndexStrict as u8,
            Op::ReturnUndef as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&missing_value, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 2 })
        );
    }

    #[test]
    fn frame_validator_admits_local_i32_predicate_jump() {
        let mut bytecode = vec![Op::LocalI32PredicateJump as u8, 0, 0];
        bytecode.extend_from_slice(&1_i32.to_le_bytes());
        bytecode.push(Op::Lt as u8);
        bytecode.push(0);
        bytecode.push(Op::JumpIfFalse as u8);
        bytecode.extend_from_slice(&0_i32.to_le_bytes());
        bytecode.push(Op::ReturnUndef as u8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 1, 0),
            Ok(())
        );

        let mut predecessor_entry = vec![Op::PushTrue as u8, Op::Jump as u8];

        encode_i32(&mut predecessor_entry, 9);
        predecessor_entry.extend_from_slice(&bytecode);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&predecessor_entry, 0, 0, 1, 0),
            Ok(())
        );

        let mut missing_local = bytecode.clone();
        missing_local[1] = 1;
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&missing_local, 0, 0, 1, 0),
            Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                offset: 0,
                index: 1,
            })
        );

        let mut invalid_inner_jump = bytecode;
        invalid_inner_jump[9] = Op::JumpIfTrueKeep as u8;
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid_inner_jump, 0, 0, 1, 0),
            Err(StartupSnapshotBytecodeError::UnsupportedOpcode {
                offset: 0,
                opcode: Op::LocalI32PredicateJump,
            })
        );
    }

    #[test]
    fn frame_validator_admits_local_i32_predicate_jump_keep_dual_entry() {
        let mut carrier = vec![Op::LocalI32PredicateJumpKeep as u8, 0, 0];
        carrier.extend_from_slice(&1_i32.to_le_bytes());
        carrier.extend_from_slice(&[Op::StrictEq as u8, 0, Op::JumpIfTrueKeep as u8]);

        carrier.extend_from_slice(&2_i32.to_le_bytes());
        carrier.extend_from_slice(&[Op::Pop as u8, Op::ReturnUndef as u8, Op::Return as u8]);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&carrier, 0, 0, 1, 0),
            Ok(())
        );

        let mut predecessor_entry = vec![Op::PushFalse as u8, Op::JumpIfFalseKeep as u8];

        encode_i32(&mut predecessor_entry, 10);
        predecessor_entry.push(Op::Pop as u8);
        predecessor_entry.extend_from_slice(&carrier);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&predecessor_entry, 0, 0, 1, 0),
            Ok(())
        );

        let mut missing_pop = carrier;
        missing_pop[14] = Op::Nop as u8;
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&missing_pop, 0, 0, 1, 0),
            Err(StartupSnapshotBytecodeError::UnsupportedOpcode {
                offset: 0,
                opcode: Op::LocalI32PredicateJumpKeep,
            })
        );
    }

    #[test]
    fn frame_validator_admits_local_relational_jump() {
        let mut carrier = vec![Op::LocalRelationalJump as u8, 0, 0, 1, 0];
        carrier.extend_from_slice(&[Op::Lt as u8, Op::JumpIfFalse as u8]);
        carrier.extend_from_slice(&0_i32.to_le_bytes());
        carrier.push(0);
        carrier.push(Op::ReturnUndef as u8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&carrier, 0, 0, 2, 0),
            Ok(())
        );

        let mut invalid_compare = carrier;
        invalid_compare[5] = Op::StrictEq as u8;
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid_compare, 0, 0, 2, 0),
            Err(StartupSnapshotBytecodeError::UnsupportedOpcode {
                offset: 0,
                opcode: Op::LocalRelationalJump,
            })
        );
    }

    #[test]
    fn frame_validator_admits_local_i32_add_store_pop() {
        let mut bytecode = vec![Op::LocalI32AddStorePop as u8, 0, 0];
        bytecode.extend_from_slice(&7_i32.to_le_bytes());
        bytecode.extend_from_slice(&[1, 0]);
        bytecode.extend_from_slice(&[0; 5]);
        bytecode.push(Op::ReturnUndef as u8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 2, 0),
            Ok(())
        );

        let mut invalid_padding = bytecode.clone();
        invalid_padding[9] = 1;
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid_padding, 0, 0, 2, 0),
            Err(StartupSnapshotBytecodeError::UnsupportedOpcode {
                offset: 0,
                opcode: Op::LocalI32AddStorePop,
            })
        );

        let mut invalid_store = bytecode;
        invalid_store[7] = 2;
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid_store, 0, 0, 2, 0),
            Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                offset: 0,
                index: 2,
            })
        );
    }

    #[test]
    fn frame_validator_admits_local_i32_add_store_pop_jump() {
        let mut bytecode = vec![Op::LocalI32AddStorePopJump as u8, 0, 0];
        bytecode.extend_from_slice(&1_i32.to_le_bytes());
        bytecode.extend_from_slice(&[0, 0]);
        bytecode.extend_from_slice(&[0; 5]);
        bytecode.push(Op::Jump as u8);
        encode_i32(&mut bytecode, -19);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 1, 0),
            Ok(())
        );

        let mut invalid_jump = bytecode;
        invalid_jump[14] = Op::JumpIfFalse as u8;
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid_jump, 0, 0, 1, 0),
            Err(StartupSnapshotBytecodeError::UnsupportedOpcode {
                offset: 0,
                opcode: Op::LocalI32AddStorePopJump,
            })
        );
    }

    #[test]
    fn frame_validator_admits_in_operator() {
        let valid = vec![
            Op::PushI32 as u8,
            0,
            0,
            0,
            0,
            Op::PushUndef as u8,
            Op::In as u8,
            Op::Return as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&valid, 0, 0, 0, 0),
            Ok(())
        );
        let invalid = vec![Op::PushUndef as u8, Op::In as u8, Op::ReturnUndef as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 1 })
        );
    }

    #[test]
    fn frame_validator_admits_push_new_target() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[Op::PushNewTarget as u8, Op::Return as u8],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
    }

    #[test]
    fn frame_validator_admits_push_this() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[Op::PushThis as u8, Op::Return as u8],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
    }

    #[test]
    fn frame_validator_admits_subtraction() {
        let valid = vec![
            Op::PushI32 as u8,
            3,
            0,
            0,
            0,
            Op::PushI32 as u8,
            1,
            0,
            0,
            0,
            Op::Sub as u8,
            Op::Return as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&valid, 0, 0, 0, 0),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    3,
                    0,
                    0,
                    0,
                    Op::Sub as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_constructor_call() {
        let bytecode = vec![
            Op::PushUndef as u8,
            Op::PushUndef as u8,
            Op::New as u8,
            1,
            Op::Return as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 0),
            Ok(())
        );
        let missing_argument = vec![Op::PushUndef as u8, Op::New as u8, 1, Op::ReturnUndef as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&missing_argument, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 1 })
        );
    }

    #[test]
    fn frame_validator_admits_fresh_ordinary_object() {
        let bytecode = vec![Op::NewObject as u8, Op::Return as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 0),
            Ok(())
        );
    }

    #[test]
    fn frame_validator_admits_local_cell_reset() {
        let bytecode = vec![Op::ResetLocalCell as u8, 0, 0, Op::ReturnUndef as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 1, 0),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                offset: 0,
                index: 0,
            })
        );
    }

    #[test]
    fn frame_validator_admits_for_of_fast_next_cfg() {
        let mut bytecode = vec![Op::ForOfFastNext as u8, 0, 0, 1, 0];

        bytecode.extend_from_slice(&0i32.to_le_bytes());
        bytecode.extend_from_slice(&0i16.to_le_bytes());
        bytecode.push(Op::ReturnUndef as u8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 2, 0),
            Ok(())
        );

        let mut malformed_target = bytecode.clone();
        malformed_target[5..9].copy_from_slice(&(-1i32).to_le_bytes());
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&malformed_target, 0, 0, 2, 0),
            Err(StartupSnapshotBytecodeError::InvalidJumpTarget { offset: 0 })
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 1, 0),
            Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                offset: 0,
                index: 1,
            })
        );
    }

    #[test]
    fn frame_validator_admits_balanced_try_handler() {
        let mut bytecode = vec![Op::TryEnter as u8];

        bytecode.extend_from_slice(&6u32.to_le_bytes());
        bytecode.push(Op::TryExit as u8);
        bytecode.push(Op::ReturnUndef as u8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 0),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[Op::TryExit as u8, Op::ReturnUndef as u8],
                0,
                0,
                0,
                0
            ),
            Err(StartupSnapshotBytecodeError::HandlerUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_admits_primitive_literal_pushes() {
        let bytecode = vec![
            Op::PushNull as u8,
            Op::PushTrue as u8,
            Op::PushFalse as u8,
            Op::Pop as u8,
            Op::Pop as u8,
            Op::Return as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 0),
            Ok(())
        );
    }

    #[test]
    fn frame_validator_admits_superclass_constructor_check() {
        let bytecode = vec![
            Op::PushNull as u8,
            Op::CheckSuperclassConstructor as u8,
            Op::ReturnUndef as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 0),
            Ok(())
        );
        let invalid = vec![Op::CheckSuperclassConstructor as u8, Op::ReturnUndef as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_admits_superclass_prototype_lookup() {
        let bytecode = vec![
            Op::PushNull as u8,
            Op::SuperclassPrototype as u8,
            Op::Return as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 0),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[Op::SuperclassPrototype as u8, Op::ReturnUndef as u8],
                0,
                0,
                0,
                0
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_admits_prototype_assignment() {
        let bytecode = vec![
            Op::PushUndef as u8,
            Op::PushNull as u8,
            Op::SetPrototype as u8,
            Op::ReturnUndef as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 0),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushUndef as u8,
                    Op::SetPrototype as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 1 })
        );
    }

    #[test]
    fn frame_validator_admits_class_prototype_assignment() {
        let bytecode = vec![
            Op::PushUndef as u8,
            Op::PushNull as u8,
            Op::SetClassPrototype as u8,
            Op::Return as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 0),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushUndef as u8,
                    Op::SetClassPrototype as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 1 })
        );
    }

    #[test]
    fn frame_validator_admits_class_constructor_parent_assignment() {
        let bytecode = vec![
            Op::PushUndef as u8,
            Op::PushNull as u8,
            Op::SetClassConstructorParent as u8,
            Op::ReturnUndef as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 0),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushUndef as u8,
                    Op::SetClassConstructorParent as u8,
                    Op::ReturnUndef as u8,
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 1 })
        );
    }

    #[test]
    fn frame_validator_admits_terminal_throw() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[Op::PushUndef as u8, Op::Throw as u8],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&[Op::Throw as u8], 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_admits_addition() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    2,
                    0,
                    0,
                    0,
                    Op::Add as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::Add as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_less_than_or_equal_comparison() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    2,
                    0,
                    0,
                    0,
                    Op::Le as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::Le as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_multiplication() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    3,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    4,
                    0,
                    0,
                    0,
                    Op::Mul as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    3,
                    0,
                    0,
                    0,
                    Op::Mul as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_remainder() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    5,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    2,
                    0,
                    0,
                    0,
                    Op::Mod as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    5,
                    0,
                    0,
                    0,
                    Op::Mod as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_bitwise_or() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    2,
                    0,
                    0,
                    0,
                    Op::BitOr as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::BitOr as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_bitwise_and() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    3,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::BitAnd as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::BitAnd as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_signed_right_shift() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    8,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::Shr as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::Shr as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_signed_left_shift() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    3,
                    0,
                    0,
                    0,
                    Op::Shl as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::Shl as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_bitwise_xor() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    3,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::BitXor as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::BitXor as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_unsigned_right_shift() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    8,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::UShr as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::UShr as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_indexed_read() {
        let valid = vec![
            Op::PushUndef as u8,
            Op::PushI32 as u8,
            0,
            0,
            0,
            0,
            Op::GetIndex as u8,
            Op::Return as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&valid, 0, 0, 0, 0),
            Ok(())
        );
        let invalid = vec![
            Op::PushUndef as u8,
            Op::GetIndex as u8,
            Op::ReturnUndef as u8,
        ];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid, 0, 0, 0, 0),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 1 })
        );
    }

    #[test]
    fn frame_validator_admits_division() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    6,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    2,
                    0,
                    0,
                    0,
                    Op::Div as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    6,
                    0,
                    0,
                    0,
                    Op::Div as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_increment_local_backedge() {
        let mut bytecode = vec![Op::IncLocalNoResultJump as u8, 0, 0, Op::Jump as u8];
        encode_i32(&mut bytecode, -8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 1, 0),
            Ok(())
        );
        let mut bad_slot = bytecode;
        bad_slot[1] = 1;
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bad_slot, 0, 0, 1, 0),
            Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                offset: 0,
                index: 1
            })
        );
    }

    #[test]
    fn frame_validator_admits_decrement_local_backedge() {
        let mut bytecode = vec![Op::DecLocalNoResultJump as u8, 0, 0, Op::Jump as u8];
        encode_i32(&mut bytecode, -8);
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 1, 0),
            Ok(())
        );
        let mut bad_slot = bytecode;
        bad_slot[1] = 1;
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bad_slot, 0, 0, 1, 0),
            Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                offset: 0,
                index: 1
            })
        );
    }

    #[test]
    fn frame_validator_admits_increment_local_without_result() {
        let bytecode = vec![Op::IncLocalNoResult as u8, 0, 0, Op::ReturnUndef as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 1, 0),
            Ok(())
        );
        let invalid = vec![Op::IncLocalNoResult as u8, 1, 0, Op::ReturnUndef as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&invalid, 0, 0, 1, 0),
            Err(StartupSnapshotBytecodeError::LocalOutOfRange {
                offset: 0,
                index: 1
            })
        );
    }

    #[test]
    fn frame_validator_admits_tail_call() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushUndef as u8,
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::TailCall as u8,
                    1
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[Op::PushUndef as u8, Op::TailCall as u8, 1],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 1 })
        );
    }

    #[test]
    fn frame_validator_admits_numeric_negation() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::Neg as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[Op::Neg as u8, Op::ReturnUndef as u8],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_admits_terminal_tail_method_call() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushUndef as u8,
                    Op::PushUndef as u8,
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::TailCallMethod as u8,
                    1,
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[Op::PushUndef as u8, Op::TailCallMethod as u8, 0],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 1 })
        );
    }

    #[test]
    fn frame_record_accepts_tail_method_call_provenance_site() {
        let sites = vec![CallMethodSite {
            pc: 0,
            callee_span: rusty_js_ast::Span::new(0, 0),
            method_name: Some("method".to_owned()),
            call_result_callee_expr: None,
        }];
        assert_eq!(
            validate_call_method_sites(&[Op::TailCallMethod as u8, 0], &sites),
            Ok(())
        );
        assert_eq!(
            validate_call_method_sites(&[Op::TailCall as u8, 0], &sites),
            Err(StartupSnapshotFunctionRecordError::MalformedRecord)
        );
    }

    #[test]
    fn frame_validator_admits_less_than_comparison() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    2,
                    0,
                    0,
                    0,
                    Op::Lt as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::Lt as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_greater_than_or_equal_comparison() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    2,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    2,
                    0,
                    0,
                    0,
                    Op::Ge as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::Ge as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_greater_than_comparison() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    2,
                    0,
                    0,
                    0,
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::Gt as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::Gt as u8,
                    Op::ReturnUndef as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 5 })
        );
    }

    #[test]
    fn frame_validator_admits_numeric_conversion() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::ToNumeric as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[Op::ToNumeric as u8, Op::ReturnUndef as u8],
                0,
                0,
                0,
                0
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_admits_increment() {
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[
                    Op::PushI32 as u8,
                    1,
                    0,
                    0,
                    0,
                    Op::Inc as u8,
                    Op::Return as u8
                ],
                0,
                0,
                0,
                0,
            ),
            Ok(())
        );
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(
                &[Op::Inc as u8, Op::ReturnUndef as u8],
                0,
                0,
                0,
                0
            ),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_validator_rejects_upvalue_store_without_a_value() {
        let bytecode = vec![Op::StoreUpvalue as u8, 0, 0, Op::ReturnUndef as u8];
        assert_eq!(
            validate_startup_snapshot_frame_bytecode(&bytecode, 0, 0, 0, 1),
            Err(StartupSnapshotBytecodeError::StackUnderflow { offset: 0 })
        );
    }

    #[test]
    fn frame_record_captures_compiler_emitted_eager_nested_closure() {
        let module = crate::compile_script_goal_with_url(
            "function outer() { function inner() { return 1; } return inner; }",
            "file:///frame-record-eager-nested.js",
        )
        .expect("compile eager nested fixture");
        let outer = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "outer" => Some(proto),
                _ => None,
            })
            .expect("outer eager proto");
        let frame = StartupSnapshotFunctionFrameRecord::capture(outer)
            .expect("capture bounded eager frame");
        assert!(matches!(
            frame.constants.iter().find(|constant| matches!(
                constant,
                StartupSnapshotFrameConstant::EagerLeaf(inner) if inner.display_name == "inner"
            )),
            Some(StartupSnapshotFrameConstant::EagerLeaf(inner)) if inner.display_name == "inner"
        ));
        assert!(!frame.locals.is_empty());
        let bytes = frame.encode().expect("encode eager frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&bytes)
            .expect("decode eager frame")
            .materialize()
            .expect("materialize eager frame");
        assert!(restored.constants.entries().iter().any(|constant| matches!(
            constant,
            Constant::Function(inner) if inner.display_name == "inner"
        )));
    }

    #[test]
    fn frame_record_round_trips_a_three_level_eager_closure_tree() {
        let module = crate::compile_script_goal_with_url(
            "function outer() { const captured = 1; function middle() { function inner() { return captured; } return inner; } return middle; }",
            "file:///frame-record-eager-tree.js",
        )
        .expect("compile eager tree fixture");
        let outer = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "outer" => Some(proto),
                _ => None,
            })
            .expect("outer eager proto");
        let frame = StartupSnapshotFunctionFrameRecord::capture(outer)
            .expect("capture bounded eager frame tree");
        assert!(matches!(
            frame.constants.iter().find(|constant| matches!(
                constant,
                StartupSnapshotFrameConstant::EagerFrame(middle)
                    if middle.display_name == "middle"
            )),
            Some(StartupSnapshotFrameConstant::EagerFrame(middle))
                if matches!(middle.constants.iter().find(|constant| matches!(
                    constant,
                    StartupSnapshotFrameConstant::EagerLeaf(inner)
                        if inner.display_name == "inner"
                )), Some(StartupSnapshotFrameConstant::EagerLeaf(_)))
        ));
        let bytes = frame.encode().expect("encode eager frame tree");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&bytes)
            .expect("decode eager frame tree")
            .materialize()
            .expect("materialize eager frame tree");
        assert!(restored.constants.entries().iter().any(|constant| matches!(
            constant,
            Constant::Function(middle) if middle.display_name == "middle"
                && middle.constants.entries().iter().any(|constant| matches!(
                    constant,
                    Constant::Function(inner) if inner.display_name == "inner"
                ))
        )));
    }

    #[test]
    fn frame_record_round_trips_a_child_upvalue_load() {
        let module = crate::compile_script_goal_with_url(
            "function outer() { const captured = 1; function middle() { const local = captured; function inner() { return local; } return inner; } return middle; }",
            "file:///frame-record-upvalue-load.js",
        )
        .expect("compile child upvalue-load fixture");
        let outer = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "outer" => Some(proto),
                _ => None,
            })
            .expect("outer eager proto");
        let frame = StartupSnapshotFunctionFrameRecord::capture(outer)
            .expect("capture child upvalue-load frame");
        let bytes = frame.encode().expect("encode child upvalue-load frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&bytes)
            .expect("decode child upvalue-load frame")
            .materialize()
            .expect("materialize child upvalue-load frame");
        assert!(restored.constants.entries().iter().any(|constant| matches!(
            constant,
            Constant::Function(middle)
                if middle.display_name == "middle"
                    && middle.bytecode.iter().any(|opcode| *opcode == Op::LoadUpvalue as u8)
        )));
    }

    #[test]
    fn frame_record_round_trips_member_call_provenance() {
        let module = crate::compile_script_goal_with_url(
            "function read(receiver) { const result = receiver.method(); return result; }",
            "file:///frame-record-member-call.js",
        )
        .expect("compile member-call frame fixture");
        let read = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "read" => Some(proto),
                _ => None,
            })
            .expect("read eager proto");
        assert_eq!(read.call_method_sites.len(), 1);

        let frame =
            StartupSnapshotFunctionFrameRecord::capture(read).expect("capture member-call frame");
        assert_eq!(frame.call_method_sites.len(), 1);
        let bytes = frame.encode().expect("encode member-call frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&bytes)
            .expect("decode member-call frame")
            .materialize()
            .expect("materialize member-call frame");
        assert_eq!(restored.call_method_sites.len(), 1);
        assert_eq!(
            restored.call_method_sites[0].method_name.as_deref(),
            Some("method")
        );
        assert_eq!(
            op_from_byte(restored.bytecode[restored.call_method_sites[0].pc]),
            Some(Op::CallMethod)
        );
    }

    #[test]
    fn frame_record_round_trips_literal_pool() {
        let module = crate::compile_script_goal_with_url(
            "function literal() { return 'snapshot literal'; }",
            "file:///frame-record-literal-pool.js",
        )
        .expect("compile literal-pool frame fixture");
        let literal = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "literal" => Some(proto),
                _ => None,
            })
            .expect("literal eager proto");
        assert_eq!(literal.constants.literals().len(), 1);

        let frame = StartupSnapshotFunctionFrameRecord::capture(literal)
            .expect("capture literal-pool frame");
        assert_eq!(frame.literals.len(), 1);
        let bytes = frame.encode().expect("encode literal-pool frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&bytes)
            .expect("decode literal-pool frame")
            .materialize()
            .expect("materialize literal-pool frame");
        assert_eq!(restored.constants.literals().len(), 1);
        assert!(restored
            .bytecode
            .iter()
            .any(|opcode| *opcode == Op::PushLiteral as u8));
    }

    #[test]
    fn frame_record_round_trips_named_global_lookup() {
        let module = crate::compile_script_goal_with_url(
            "function globalValue() { return Object; }",
            "file:///frame-record-global-lookup.js",
        )
        .expect("compile named-global frame fixture");
        let global_value = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "globalValue" => Some(proto),
                _ => None,
            })
            .expect("named-global eager proto");

        let frame = StartupSnapshotFunctionFrameRecord::capture(global_value)
            .expect("capture named-global frame");
        let bytes = frame.encode().expect("encode named-global frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&bytes)
            .expect("decode named-global frame")
            .materialize()
            .expect("materialize named-global frame");
        assert!(restored
            .bytecode
            .iter()
            .any(|opcode| *opcode == Op::LoadGlobal as u8));
        assert!(restored
            .constants
            .entries()
            .iter()
            .any(|constant| { matches!(constant, Constant::String(name) if name == "Object") }));
    }

    #[test]
    fn frame_record_round_trips_direct_call() {
        let module = crate::compile_script_goal_with_url(
            "function directCall() { return Number('1'); }",
            "file:///frame-record-direct-call.js",
        )
        .expect("compile direct-call frame fixture");
        let direct_call = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "directCall" => Some(proto),
                _ => None,
            })
            .expect("direct-call eager proto");

        assert!(matches!(
            StartupSnapshotFunctionRecord::capture(direct_call),
            Err(StartupSnapshotFunctionRecordError::NestedFrameRequired)
        ));

        let frame = StartupSnapshotFunctionFrameRecord::capture(direct_call)
            .expect("capture direct-call frame");
        let bytes = frame.encode().expect("encode direct-call frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&bytes)
            .expect("decode direct-call frame")
            .materialize()
            .expect("materialize direct-call frame");
        assert!(restored
            .bytecode
            .iter()
            .any(|opcode| *opcode == Op::Call as u8));
    }

    #[test]
    fn frame_record_round_trips_fresh_array_allocation() {
        let module = crate::compile_script_goal_with_url(
            "function freshArray() { return []; }",
            "file:///frame-record-fresh-array.js",
        )
        .expect("compile fresh-array frame fixture");
        let fresh_array = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "freshArray" => Some(proto),
                _ => None,
            })
            .expect("fresh-array eager proto");

        let frame = StartupSnapshotFunctionFrameRecord::capture(fresh_array)
            .expect("capture fresh-array frame");
        let bytes = frame.encode().expect("encode fresh-array frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&bytes)
            .expect("decode fresh-array frame")
            .materialize()
            .expect("materialize fresh-array frame");
        assert!(restored
            .bytecode
            .iter()
            .any(|opcode| *opcode == Op::NewArray as u8));
    }

    #[test]
    fn frame_record_round_trips_named_constant_value() {
        let module = crate::compile_script_goal_with_url(
            "function namedConstant() { return /snapshot/; }",
            "file:///frame-record-named-constant.js",
        )
        .expect("compile named-constant frame fixture");
        let named_constant = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "namedConstant" => Some(proto),
                _ => None,
            })
            .expect("named-constant eager proto");

        let frame = StartupSnapshotFunctionFrameRecord::capture(named_constant)
            .expect("capture named-constant frame");
        let bytes = frame.encode().expect("encode named-constant frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&bytes)
            .expect("decode named-constant frame")
            .materialize()
            .expect("materialize named-constant frame");
        assert!(restored
            .bytecode
            .iter()
            .any(|opcode| *opcode == Op::PushConst as u8));
    }

    #[test]
    fn frame_record_round_trips_parameter_prologue_boundary() {
        let module = crate::compile_script_goal_with_url(
            "function defaulted(value = 1) { return value; }",
            "file:///frame-record-parameter-prologue.js",
        )
        .expect("compile parameter-prologue frame fixture");
        let defaulted = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "defaulted" => Some(proto),
                _ => None,
            })
            .expect("defaulted eager proto");
        assert_ne!(defaulted.param_prologue_end, 0);
        let frame = StartupSnapshotFunctionFrameRecord::capture(defaulted)
            .expect("capture parameter-prologue frame");
        let bytes = frame.encode().expect("encode parameter-prologue frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&bytes)
            .expect("decode parameter-prologue frame")
            .materialize()
            .expect("materialize parameter-prologue frame");
        assert_eq!(restored.param_prologue_end, defaulted.param_prologue_end);
    }

    #[test]
    fn frame_record_round_trips_rest_parameter_slot() {
        let module = crate::compile_script_goal_with_url(
            "function collect(first, ...tail) { return tail; }",
            "file:///frame-record-rest-parameter.js",
        )
        .expect("compile rest-parameter frame fixture");
        let collect = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "collect" => Some(proto),
                _ => None,
            })
            .expect("rest-parameter proto");
        let expected_slot = collect.rest_param_slot.expect("compiler rest slot");

        let frame = StartupSnapshotFunctionFrameRecord::capture(collect)
            .expect("capture rest-parameter frame");
        assert_eq!(frame.rest_param_slot, Some(expected_slot));
        let restored = StartupSnapshotFunctionFrameRecord::decode(&frame.encode().expect("encode"))
            .expect("decode rest-parameter frame")
            .materialize()
            .expect("materialize rest-parameter frame");
        assert_eq!(restored.rest_param_slot, Some(expected_slot));
    }

    #[test]
    fn frame_record_round_trips_compiler_method_metadata() {
        let module = crate::compile_script_goal_with_url(
            "const holder = { writeHeader() { const value = 1; return value; } };",
            "file:///frame-record-method-metadata.js",
        )
        .expect("compile method frame fixture");
        let method = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.is_method => Some(proto),
                _ => None,
            })
            .expect("method eager proto");
        let frame =
            StartupSnapshotFunctionFrameRecord::capture(method).expect("capture method frame");
        let bytes = frame.encode().expect("encode method frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&bytes)
            .expect("decode method frame")
            .materialize()
            .expect("materialize method frame");
        assert!(restored.is_method);
    }

    #[test]
    fn frame_record_round_trips_compiler_class_constructor_metadata() {
        let module = crate::compile_script_goal_with_url(
            "class SnapshotClass { constructor(value) { this.value = value; } }",
            "file:///frame-record-class-constructor.js",
        )
        .expect("compile class-constructor frame fixture");
        let constructor = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.is_class_constructor => Some(proto),
                _ => None,
            })
            .expect("class-constructor proto");

        let frame = StartupSnapshotFunctionFrameRecord::capture(constructor)
            .expect("capture class-constructor frame");
        assert!(frame.is_class_constructor);
        let bytes = frame.encode().expect("encode class-constructor frame");
        let restored = StartupSnapshotFunctionFrameRecord::decode(&bytes)
            .expect("decode class-constructor frame")
            .materialize()
            .expect("materialize class-constructor frame");
        assert!(restored.is_class_constructor);
    }

    #[test]
    fn leaf_record_round_trips_empty_class_constructor_metadata() {
        let module = crate::compile_script_goal_with_url(
            "class SnapshotLeafClass {}",
            "file:///leaf-record-class-constructor.js",
        )
        .expect("compile class-constructor leaf fixture");
        let constructor = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.is_class_constructor => Some(proto),
                _ => None,
            })
            .expect("class-constructor proto");

        let leaf = StartupSnapshotFunctionRecord::capture(constructor)
            .expect("capture class-constructor leaf");
        assert!(leaf.is_class_constructor);
        let restored = StartupSnapshotFunctionRecord::decode(
            &leaf.encode().expect("encode class-constructor leaf"),
        )
        .expect("decode class-constructor leaf")
        .materialize()
        .expect("materialize class-constructor leaf");
        assert!(restored.is_class_constructor);
    }

    #[test]
    fn frame_record_rejects_derived_constructor_state_without_class_identity() {
        assert!(matches!(
            validate_startup_snapshot_class_constructor_frame(
                &[
                    Op::SetThisTDZ as u8,
                    Op::GetSuperConstructor as u8,
                    Op::CheckConstructor as u8,
                    Op::PushThisRaw as u8,
                    Op::PropagateNewTarget as u8,
                    Op::SetThis as u8,
                    Op::ReturnUndef as u8,
                ],
                false,
            ),
            Err(StartupSnapshotFunctionRecordError::UnsupportedFunctionKind)
        ));
        assert!(validate_startup_snapshot_class_constructor_frame(
            &[
                Op::SetThisTDZ as u8,
                Op::GetSuperConstructor as u8,
                Op::CheckConstructor as u8,
                Op::PushThisRaw as u8,
                Op::PropagateNewTarget as u8,
                Op::SetThis as u8,
                Op::ReturnUndef as u8,
            ],
            true,
        )
        .is_ok());
    }

    #[test]
    fn frame_record_routes_nested_parameter_prologue_to_frame_grammar() {
        let module = crate::compile_script_goal_with_url(
            "function outer() { function defaulted(value = 1) { return value; } return defaulted; }",
            "file:///frame-record-nested-parameter-prologue.js",
        )
        .expect("compile nested parameter-prologue fixture");
        let outer = module
            .constants
            .entries()
            .iter()
            .find_map(|constant| match constant {
                Constant::Function(proto) if proto.display_name == "outer" => Some(proto),
                _ => None,
            })
            .expect("outer eager proto");
        let frame = StartupSnapshotFunctionFrameRecord::capture(outer)
            .expect("capture outer parameter-prologue frame");
        assert!(matches!(
            frame.constants.iter().find(|constant| matches!(
                constant,
                StartupSnapshotFrameConstant::EagerFrame(record)
                    if record.display_name == "defaulted" && record.param_prologue_end != 0
            )),
            Some(_)
        ));
    }

    #[test]
    fn frame_record_rejects_parameter_prologue_mid_instruction() {
        let bytecode = [Op::PushI32 as u8, 1, 0, 0, 0, Op::Return as u8];
        assert_eq!(
            validate_startup_snapshot_param_prologue_end(&bytecode, 2),
            Err(StartupSnapshotFunctionRecordError::InvalidParamPrologue)
        );
    }

    #[test]
    fn frame_record_rejects_a_tree_deeper_than_the_shared_limit() {
        let mut frame = StartupSnapshotFunctionFrameRecord {
            bytecode: vec![Op::PushUndef as u8, Op::Return as u8],
            locals: Vec::new(),
            catch_param_names: Vec::new(),
            upvalues: Vec::new(),
            call_method_sites: Vec::new(),
            literals: Vec::new(),
            constants: Vec::new(),
            params: 0,
            display_name: "leaf".to_owned(),
            function_length: 0,
            has_simple_parameters: true,
            param_prologue_end: 0,
            rest_param_slot: None,
            strict: false,
            is_method: false,
            is_class_constructor: false,
        };
        for depth in 0..MAX_FUNCTION_FRAME_DEPTH {
            frame = StartupSnapshotFunctionFrameRecord {
                bytecode: vec![Op::MakeClosure as u8, 0, 0, Op::Return as u8],
                locals: Vec::new(),
                catch_param_names: Vec::new(),
                upvalues: Vec::new(),
                call_method_sites: Vec::new(),
                literals: Vec::new(),
                constants: vec![StartupSnapshotFrameConstant::EagerFrame(Box::new(frame))],
                params: 0,
                display_name: format!("frame-{depth}"),
                function_length: 0,
                has_simple_parameters: true,
                param_prologue_end: 0,
                rest_param_slot: None,
                strict: false,
                is_method: false,
                is_class_constructor: false,
            };
        }
        assert!(matches!(
            frame.encode(),
            Err(StartupSnapshotFunctionRecordError::TooDeep)
        ));
    }

    #[test]
    fn zip_facade_factory_round_trips_after_leaf_class_admission() {
        let source = include_str!("../../../../cruft/src/zlib_zip_facade.js");
        crate::compiler::set_template_source_salt(Some(
            "startup-snapshot:zlib-zip-facade-factory".to_owned(),
        ));
        crate::compiler::set_eval_expression_completion_return(true);
        let module =
            crate::compile_script_goal_with_url(source, "cruft:internal/zlib_zip_facade.js")
                .expect("compile ZIP facade source");
        crate::compiler::set_eval_expression_completion_return(false);
        crate::compiler::set_template_source_salt(None);
        let record = StartupSnapshotScriptFactoryRecord::capture(&module)
            .expect("ZIP facade must meet the strict factory root contract");
        let decoded = StartupSnapshotScriptFactoryRecord::decode(
            &record.encode().expect("encode ZIP facade factory"),
        )
        .expect("decode ZIP facade factory");
        decoded
            .materialize()
            .expect("materialize ZIP facade factory");
    }
}
