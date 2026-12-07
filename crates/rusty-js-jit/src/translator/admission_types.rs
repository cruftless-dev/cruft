use super::{
    BranchJoinedSetIndexEntryPayload, DirectCallLeaf, PackedReadAffineIndex, PackedReadIndexMask,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ParsedOp {
    PushThis,
    LoadArg(u16),
    LoadLocal(u16),
    StableCalleePreload {
        upvalue_slot: u16,
        local_slot: u16,
    },
    StableHostGlobalObjectPreload {
        upvalue_slot: u16,
        local_slot: u16,
        object_kind: crate::ic_table::HostGlobalObjectKind,
    },
    StableHostObjectPreload {
        upvalue_slot: u16,
        local_slot: u16,
        object_kind: crate::ic_table::HostNativeObjectKind,
    },
    StableObjectUpvaluePreload {
        upvalue_slot: u16,
        local_slot: u16,
    },
    StableNumericUpvaluePreload {
        upvalue_slot: u16,
        local_slot: u16,
    },
    StableStringUpvaluePreload {
        upvalue_slot: u16,
        local_slot: u16,
    },
    StableStringUpvalueRead {
        upvalue_slot: u16,
    },
    ScannerAsciiWordPredicate {
        tested_slot: u16,
        materialized_slot: u16,
    },

    ScannerAsciiWordPredicatePush {
        tested_slot: u16,
    },
    ScannerAsciiIdentPredicate {
        tested_slot: u16,
        materialized_slot: u16,
    },

    ScannerAsciiIdentifierStartPredicate {
        tested_slot: u16,
        materialized_slot: u16,
    },
    ScannerAsciiLineBreakPredicate {
        tested_slot: u16,
        materialized_slot: u16,
    },
    ScannerCharCodeIsDigitPair {
        producer_slot: u16,
        consumer_slot: u16,
    },
    StoreLocal(u16),

    TdzSeedLocal(u16),

    InitLocal(u16),
    StoreScriptGlobalVar {
        slot: u16,
        name_idx: u16,
    },

    ScriptGlobalBindAssign {
        slot: u16,
        name_idx: u16,
    },
    PushI32(i32),
    PushBooleanLiteral(bool),
    PushNull,
    PushUndefined,
    Void,

    RequireObjectCoercibleLocal(u16),

    ToPropertyKeyLocal(u16),

    PushConst(f64),
    PushStringConst {
        ptr: i64,
        len: i64,
    },
    StringLocalConstStrictEq {
        slot: u16,
        ptr: i64,
        len: i64,
    },
    EntryThisStringProp(u16),
    EntryThisStringPropConstStrictEq {
        prop_idx: u16,
        ptr: i64,
        len: i64,
    },

    ObjectStringPropConstStrictEq {
        receiver_slot: u16,
        prop_idx: u16,
        ptr: i64,
        len: i64,
    },
    StringCommaIfTruthy {
        slot: u16,
    },

    IcPropertyGet(u8),

    IcMethodResolve(u8),

    IcMethodCall(u8),
    HostNativeMethod1ObjRet {
        receiver_slot: u16,
        prop_idx: u16,
        object_kind: crate::ic_table::HostNativeObjectKind,
    },
    HostNativeMethod2ObjRet {
        receiver_slot: u16,
        prop_idx: u16,
        object_kind: crate::ic_table::HostNativeObjectKind,
    },
    HostNativeMethod2Void {
        receiver_slot: u16,
        prop_idx: u16,
        object_kind: crate::ic_table::HostNativeObjectKind,
    },
    HostNativeMapStringKeyIncrement {
        receiver_slot: u16,
        key_slot: u16,
    },
    HostNativeMapSubstrKeyIncrement {
        receiver_slot: u16,
        source_slot: u16,
        substr_prop_idx: u16,
    },
    HostNativeMapSubstrKeyIncrementBatch {
        receiver_slot: u16,
        source_slot: u16,
        induction_slot: u16,
        bound_slot: u16,
        count_slot: u16,
        backedge_target_pc: usize,
        exit_pc: usize,
        substr_prop_idx: u16,
    },
    DestructuringIterOpenObj {
        source_slot: u16,
        iter_slot: u16,
    },
    DestructuringIterClose {
        iter_slot: u16,
    },

    RegexpLiteralCreate {
        pattern_idx: u16,
        flags_idx: u16,
    },
    HostNativeMethod0NumRet {
        prop_idx: u16,
    },
    HostNativeMethod1NumRet {
        prop_idx: u16,
    },

    HostNativeMethod2TaggedNumRet {
        prop_idx: u16,
    },

    HostNativeMethod3TaggedNumRet {
        prop_idx: u16,
    },
    HostNativeMethod1ObjNumRet {
        prop_idx: u16,
    },
    ArrayIsArrayStatic,
    MathImul,
    MathMax,
    StaticMathImul,
    HostNativeMethod1String {
        prop_idx: u16,
    },
    HostNativeMethod1OwnedString {
        prop_idx: u16,
    },
    HostNativeMethod2String {
        prop_idx: u16,
    },
    HostNativeMethod2StringLen {
        receiver_slot: Option<u16>,
        prop_idx: u16,
    },
    HostNativeMethod2StringLenConst {
        value: i32,
    },
    HostNativeMethod2StringLenDirect {
        receiver_slot: u16,
        prop_idx: u16,
        is_slice: bool,
    },
    HostNativeMethod4String {
        prop_idx: u16,
    },
    HostGlobalObject {
        name_idx: u16,
        object_kind: crate::ic_table::HostGlobalObjectKind,
        consumes_receiver: bool,
    },
    HostGlobalInstanceof {
        global_kind: crate::ic_table::HostGlobalObjectKind,
    },
    HostGlobalObjectProp {
        global_kind: crate::ic_table::HostGlobalObjectKind,
        prop_idx: u16,
    },
    HostNativeObjectProp {
        object_kind: crate::ic_table::HostNativeObjectKind,
        prop_idx: u16,
    },
    HostNativeObjectMethod0 {
        object_kind: crate::ic_table::HostNativeObjectKind,
        prop_idx: u16,
    },
    HostNativeObjectMethod1String {
        object_kind: crate::ic_table::HostNativeObjectKind,
        prop_idx: u16,
    },
    HostNativeConstructor1ObjRet {
        ctor_slot: u16,
        object_kind: crate::ic_table::HostNativeObjectKind,
    },
    HostNativeConstructor0ObjRet {
        ctor_slot: u16,
        object_kind: crate::ic_table::HostNativeObjectKind,
    },
    HostNativeConstructor3ObjNumNumObjRet {
        ctor_slot: u16,
        object_kind: crate::ic_table::HostNativeObjectKind,
    },
    StableConstructor0ObjRet {
        ctor_slot: u16,
    },
    StableConstructor1ObjRet {
        ctor_slot: u16,
    },
    StableConstructor2NumNumObjRet {
        ctor_slot: u16,
    },
    StableConstructor3ObjNumNumObjRet {
        ctor_slot: u16,
    },
    StableConstructor4ObjMixedNumNumObjRet {
        ctor_slot: u16,
    },
    GlobalThis,
    PendingStringGlobal,
    StringFromCharCodeReceiver,
    StringFromCharCodeCallee,
    PrimitiveNumberMethod {
        prop_idx: u16,
    },
    OwnedStringMethod {
        prop_idx: u16,
    },
    CallStringFromCharCode,
    CallStringCtor,
    PrimitiveNumberToRadixString {
        prop_idx: u16,
    },
    CallStringFromCharCodeMethod,
    StringConcatOwnedResult {
        left_slot: u16,
    },

    StringConcatLocalValue {
        left_slot: u16,
    },
    StringConcatLocalValuePreserveRight {
        left_slot: u16,
    },
    StringAppendPrimitiveCodeUnit {
        left_slot: u16,
        receiver_slot: u16,
        index_slot: u16,
    },
    StringAppendPrimitiveAsciiIdentRun {
        left_slot: u16,
        receiver_slot: u16,
        index_slot: u16,
    },
    StringAppendPrimitiveAsciiNonIdentGt32Run {
        left_slot: u16,
        receiver_slot: u16,
        index_slot: u16,
    },
    StringFnv1aUpdateOwnedValue {
        hash_slot: u16,
        value_slot: u16,
    },
    StringConcatOwnedPair,

    CallDirect {
        arity: u8,
        callee_slot: u16,
    },
    CapturedUpvalueCall1 {
        callee_upvalue_slot: u16,
        arg_upvalue_slot: u16,
    },
    CapturedUpvalueCall1Const {
        callee_upvalue_slot: u16,
        arg0: i32,
    },
    CapturedUpvalueCall0 {
        callee_upvalue_slot: u16,
    },
    CapturedUpvalueCall0ObjRet {
        callee_upvalue_slot: u16,
    },
    CapturedUpvalueStringFromCodePoint {
        callee_upvalue_slot: u16,
        arg_upvalue_slot: u16,
    },
    CapturedUpvaluePredicateCall2 {
        callee_upvalue_slot: u16,
        arg0_upvalue_slot: u16,
        arg1_upvalue_slot: u16,
        resume_pc: u32,
    },
    CapturedUpvalueAffineCharCodeStrictEq {
        pos_upvalue_slot: u16,
        end_upvalue_slot: u16,
        callee_upvalue_slot: u16,
        offset: i32,
        eq_const: i32,
        resume_pc: u32,
    },
    CapturedUpvalueRangeHelperPredicate {
        pos_upvalue_slot: u16,
        end_upvalue_slot: u16,
        outer_callee_upvalue_slot: u16,
        inner_callee_upvalue_slot: u16,
        resume_pc: u32,
    },
    CapturedUpvalueAffineHelperConstStrictEq {
        callee_upvalue_slot: u16,
        pos_upvalue_slot: u16,
        offset: i32,
        eq_const: i32,
        resume_pc: u32,
    },
    CapturedUpvalueAffineHelperConstStrictNe {
        callee_upvalue_slot: u16,
        pos_upvalue_slot: u16,
        offset: i32,
        ne_const: i32,
        resume_pc: u32,
    },
    CapturedUpvalueAffineHelperPredicate {
        outer_callee_upvalue_slot: u16,
        inner_callee_upvalue_slot: u16,
        pos_upvalue_slot: u16,
        offset: i32,
        resume_pc: u32,
    },
    CapturedCommentDirectiveHelper {
        callee_upvalue_slot: u16,
        target_upvalue_slot: u16,
        directives_upvalue_slot: u16,
        text_upvalue_slot: u16,
        token_start_upvalue_slot: u16,
        pos_upvalue_slot: u16,
        regex_upvalue_slot: u16,
        slice_prop_idx: u16,
        resume_pc: u32,
    },
    CapturedUpvalueCall0ValueStoreDead {
        callee_upvalue_slot: u16,
        upvalue_slot: u16,
        resume_pc: u32,
    },
    CapturedUpvalueCall0PopTokenReturn {
        callee_upvalue_slot: u16,
        token_upvalue_slot: u16,
        token_const: i32,
        resume_pc: u32,
    },
    CapturedUpvalueCall1BoolValueStoreKeep {
        callee_upvalue_slot: u16,
        upvalue_slot: u16,
        arg_bool: bool,
        resume_pc: u32,
    },
    CallDirect0ValueStoreDead {
        callee_slot: u16,
        upvalue_slot: u16,
        resume_pc: u32,
    },
    CallDirect1ValueStoreDead {
        callee_slot: u16,
        upvalue_slot: u16,
        resume_pc: u32,
    },
    CallDirect2ValueStoreDead {
        callee_slot: u16,
        upvalue_slot: u16,
        resume_pc: u32,
    },
    CallDirect3ValueStoreDead {
        callee_slot: u16,
        upvalue_slot: u16,
        resume_pc: u32,
    },
    CallDirect3NumRetStoreLocalDead {
        callee_slot: u16,
        local_slot: u16,
        resume_pc: u32,
    },
    CallDirect4ValueStoreDead {
        callee_slot: u16,
        upvalue_slot: u16,
        resume_pc: u32,
    },
    CapturedUpvalueNot {
        upvalue_slot: u16,
        resume_pc: u32,
    },
    CapturedUpvalueCopyDead {
        source_upvalue_slot: u16,
        target_upvalue_slot: u16,
        resume_pc: u32,
    },
    CapturedUpvalueGe {
        lhs_upvalue_slot: u16,
        rhs_upvalue_slot: u16,
        resume_pc: u32,
    },
    CapturedUpvalueLt {
        lhs_upvalue_slot: u16,
        rhs_upvalue_slot: u16,
        resume_pc: u32,
    },
    LocalCapturedUpvalueLt {
        lhs_local_slot: u16,
        rhs_upvalue_slot: u16,
        resume_pc: u32,
    },
    LocalCapturedUpvalueScaledLt {
        lhs_local_slot: u16,
        rhs_upvalue_slot: u16,
        scale: i32,
        resume_pc: u32,
    },
    CapturedUpvalueConstStrictEq {
        upvalue_slot: u16,
        const_i32: i32,
        resume_pc: u32,
    },
    CapturedUpvalueStringConstStrictEq {
        upvalue_slot: u16,
        ptr: i64,
        len: i64,
        resume_pc: u32,
    },
    CapturedUpvalueBitmaskTruthy {
        upvalue_slot: u16,
        mask: i32,
        resume_pc: u32,
    },
    CapturedUpvalueNumericTruthyBitmaskKeepChain {
        truthy_upvalue_slot: u16,
        flags_upvalue_slot: u16,
        zero_mask: i32,
        truthy_mask: i32,
        resume_pc: u32,
    },
    CapturedUpvalueBitOrStoreDead {
        upvalue_slot: u16,
        mask: i32,
        resume_pc: u32,
    },
    CapturedUpvalueAddStoreDead {
        upvalue_slot: u16,
        delta: i32,
        resume_pc: u32,
    },
    CapturedUpvaluePostIncStoreDead {
        upvalue_slot: u16,
        resume_pc: u32,
    },
    CapturedUpvalueBool {
        upvalue_slot: u16,
        resume_pc: u32,
    },
    ValueStoreDead {
        upvalue_slot: u16,
        resume_pc: u32,
    },
    ValueStoreKeep {
        upvalue_slot: u16,
        resume_pc: u32,
    },
    CallIndexedDirect1,
    CallIndexedDirectLeaf1 {
        receiver_slot: u16,
        leaf: DirectCallLeaf,
    },
    CallIndexedDirectLeafSwitch1 {
        receiver_slot: u16,
        index_mask: Option<PackedReadIndexMask>,
        index_slot: Option<u16>,
        leaf_count: u8,
        leaves: [DirectCallLeaf; 16],
    },
    CallDirectLeaf {
        callee_slot: u16,
        leaf: DirectCallLeaf,
    },
    FunctionCallMethod {
        receiver_slot: u16,
    },
    RegexpMatchMethod {
        receiver_slot: u16,
        prop_idx: u16,
    },
    RegexpMatchLengthAdd {
        input_slot: u16,
        regexp_slot: u16,
        accumulator_slot: u16,
    },

    RegexpLiteralMatchLengthAdd {
        input_slot: u16,
        accumulator_slot: u16,
    },
    FunctionCallDirectLeaf {
        callee_slot: u16,
        leaf: DirectCallLeaf,
    },
    FunctionCallIgnoredThisArgUpvalue {
        upvalue_slot: u16,
    },
    CallDirectLeafConstI32 {
        callee_slot: u16,
        leaf: DirectCallLeaf,
        arg0: i32,
    },
    CallDirectLeaf2 {
        callee_slot: u16,
        leaf: DirectCallLeaf,
    },
    CallDirectLeaf2ConstI32 {
        callee_slot: u16,
        leaf: DirectCallLeaf,
        arg1: i32,
        receiver_slot: Option<u16>,
    },
    SpectralCallReadMulAccumulate {
        leaf: DirectCallLeaf,

        read_resume_pc: usize,
        row_slot: u16,
        arg1_slot: u16,
        receiver_slot: u16,
        read_index_slot: u16,
        accumulator_slot: u16,
    },
    CallDirectLeaf3 {
        callee_slot: u16,
        leaf: DirectCallLeaf,
    },

    BitOr,

    BitAnd,
    BitXor,

    UShr,
    Shl,
    Shr,
    BitNot,
    Nop,
    ResetLocalCellNop,
    Add,
    AddConstTernaryI32 {
        true_value: i32,
        false_value: i32,
    },
    BitOrConstTernaryI32 {
        true_value: i32,
        false_value: i32,
    },
    Sub,
    Neg,
    Not,
    Mul,
    Div,
    Mod,
    ToNumeric,
    Inc,
    Dec,

    LocalUpdateNoResult {
        slot: u16,
        increment: bool,
    },
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    StrictEq,
    StrictNe,
    Dup,
    Pop,
    Jump(usize),
    JumpIfTrue(usize),
    JumpIfFalse(usize),

    ColdDynamicMethodCallBranchDeopt {
        normal_target: usize,
        resume_pc: u32,
        induction_slot: u16,
    },
    ColdThrowDeopt {
        resume_pc: u32,
    },

    ThrowValue,
    Return,
    ReturnUndef,

    AddI64,
    SubI64,
    MulI64,
    IncI64,
    DecI64,
    LtI64,
    LeI64,
    GtI64,
    GeI64,
    EqI64,
    NeI64,

    GetPropOnObject(u16),
    GetPropStringOnObject(u16),

    DeadMethodPlaceholder,

    GetPropTruthyOnObject(u16),

    StableHelperObjectPropArg {
        prop_idx: u16,
    },

    CallObjectMethod1ObjBool {
        prop_idx: u16,
    },

    CallObjectMethod1MixedBool {
        prop_idx: u16,
    },

    CallObjectMethod1MixedNumRet {
        prop_idx: u16,
    },

    CallObjectMethod1MixedObjRet {
        prop_idx: u16,
    },

    CallObjectMethod1MixedString {
        prop_idx: u16,
    },

    CallObjectMethod1MixedVoid {
        prop_idx: u16,
    },

    CallObjectMethod2MixedBool {
        prop_idx: u16,
    },

    CallObjectMethod2MixedObjRet {
        prop_idx: u16,
    },

    CallObjectMethod2MixedVoid {
        prop_idx: u16,
    },

    CallObjectMethod3MixedBool {
        prop_idx: u16,
    },

    CallObjectMethod3MixedObjRet {
        prop_idx: u16,
    },

    CallObjectMethod5MixedObjRet {
        prop_idx: u16,
    },

    CallObjectMethod4MixedObjRet {
        prop_idx: u16,
    },

    CallObjectMethod4MixedBool {
        prop_idx: u16,
    },

    CallObjectMethod4MixedVoid {
        prop_idx: u16,
    },

    CallObjectMethod6MixedVoid {
        prop_idx: u16,
    },

    StableFunctionCall3Mixed {
        receiver_slot: u16,
    },

    StableFunctionCall2Mixed {
        receiver_slot: u16,
    },

    CallObjectMethod1ObjVoid {
        prop_idx: u16,
    },

    CallObjectMethod0Void {
        prop_idx: u16,
    },

    CallObjectMethod0ObjRet {
        prop_idx: u16,
    },

    CallObjectMethod0NumRet {
        prop_idx: u16,
    },

    ForOfFastNext {
        iter_slot: u16,
        bind_slot: u16,
        done_target: usize,
        next_iter_target: usize,
    },

    StringPropStrictEq {
        lhs_slot: u16,
        rhs_slot: u16,
        prop_idx: u16,
    },

    CallDirect2PropPredicate {
        callee_slot: u16,
        lhs_slot: u16,
        rhs_slot: u16,
        prop_idx: u16,
    },

    AriaParentPredicateFusion {
        constraints_callee_slot: u16,
        attributes_callee_slot: u16,
        lhs_slot: u16,
        rhs_slot: u16,
        name_prop_idx: u16,
        constraints_prop_idx: u16,
        attributes_prop_idx: u16,
    },

    GetIndexOnObject,

    ForInKeysObject {
        receiver_slot: u16,
    },

    GetIndexStableSymbolObject {
        symbol_ptr: i64,
    },

    GetIndexStringOnObject,

    InOwnedStringKeyOnObject,

    PrimitiveStringIndexRead {
        predicate_pc: usize,
        accumulator_slot: u16,
        receiver_slot: u16,
        index_slot: u16,
    },

    Site874TokenFinalizationAggregateProduce {
        token_slot: u16,
        exports_slot: u16,
        functions_slot: u16,
        constants_slot: u16,
        checksum_slot: u16,
    },

    Site874WordRunContinuationProduce {
        source_slot: u16,
        token_slot: u16,
        p_slot: u16,
        exports_slot: u16,
        functions_slot: u16,
        constants_slot: u16,
        checksum_slot: u16,
    },
    IdentifierKeywordContinuationProduce {
        source_slot: u16,
        token_slot: u16,
        p_slot: u16,
        keyword_count_slot: u16,
        ident_count_slot: u16,
        hash_slot: u16,
    },
    NumericLiteralContinuationProduce {
        source_slot: u16,
        p_slot: u16,
        total_slot: u16,
        floats_slot: u16,
        hexes_slot: u16,
    },
    WhitespaceCommentScannerBodyProduce {
        source_slot: u16,
        p_slot: u16,
        spaces_slot: u16,
        comments_slot: u16,
        lines_slot: u16,
        hash_slot: u16,
    },

    ScannerPredicateEnvelope {
        first_keep_pc: usize,
        keep_count: usize,
        tested_slot: u16,
        materialized_slot: Option<u16>,
    },

    JumpIfFalseKeep(usize),

    JumpIfTrueKeep(usize),

    PendingNumberGlobal,

    ToNumberIndexOnObject,

    StringConcatOwnedValue,

    StringConcatValueOwned,
    StringLiteralConcatValue {
        ptr: i64,
        len: i64,
    },
    StringBuilderRowLiteralLocalModLiteralLocal {
        accumulator_slot: u16,
        value_slot: u16,
        lit1_ptr: i64,
        lit1_len: i64,
        lit2_ptr: i64,
        lit2_len: i64,
        lit3_ptr: i64,
        lit3_len: i64,
        lit4_ptr: i64,
        lit4_len: i64,
        modulus: i32,
    },
    ArrayPush1LiteralConcatValue {
        push_ihi_entry_idx: u8,
        ptr: i64,
        len: i64,
    },
    ArrayPush1LiteralConcatValueNoStore {
        push_ihi_entry_idx: u8,
        ptr: i64,
        len: i64,
    },

    CapturedUpvalueStringAdd {
        upvalue_slot: u16,
    },

    CwcStringPropLength(u16),
    CwcBooleanPropAsNumber(u16),

    SetThisPropBoolAndPop {
        prop_idx: u16,
        value: bool,
    },
    SetPropOnObject(u16),
    BranchJoinedSetIndexOnObject(BranchJoinedSetIndexEntryPayload),

    SetIndexOnObject,

    NewObjectLiteral {
        capacity: u16,
    },
    NewArrayEmpty,
    NewArrayLiteral {
        len: u16,
    },
    InitPropStaticObject {
        prop_idx: u16,
        slot: u16,
        receiver_home_slot: Option<u16>,
    },
    InitIndex {
        idx: u32,
    },
}

impl ParsedOp {
    pub(super) fn jump_target(&self) -> Option<usize> {
        match self {
            ParsedOp::Jump(t)
            | ParsedOp::JumpIfTrue(t)
            | ParsedOp::JumpIfFalse(t)
            | ParsedOp::ForOfFastNext { done_target: t, .. } => Some(*t),
            ParsedOp::ColdDynamicMethodCallBranchDeopt { normal_target, .. } => {
                Some(*normal_target)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    Local(u16),
    GlobalThis,
    HostGlobalObject(crate::ic_table::HostGlobalObjectKind),
    HostGlobalObjectProperty {
        global_kind: crate::ic_table::HostGlobalObjectKind,
        prop_idx: u16,
    },
    PendingStringGlobal,
    StringFromCharCodeCallee,
    PrimitiveNumberMethod {
        prop_idx: u16,
    },
    OwnedStringMethod {
        prop_idx: u16,
    },
    OwnedStringResult,
    ThisObject,
    ThisObjectProperty {
        prop_idx: u16,
    },
    HostNativeObject(crate::ic_table::HostNativeObjectKind),
    HostNativeObjectProperty {
        object_kind: crate::ic_table::HostNativeObjectKind,
        prop_idx: u16,
    },
    Null,
    FreshObjectLiteral,
    StableConstructedObject,
    FreshArrayLiteral,
    ObjectProperty {
        receiver_slot: Option<u16>,
        prop_idx: u16,
    },
    IndexedObjectCallee {
        receiver_slot: Option<u16>,
        index_mask: Option<PackedReadIndexMask>,
        index_slot: Option<u16>,
    },
    StableSymbolIndexedObject,
    DirectCallResult {
        arity: u8,
        callee_slot: u16,
    },
    BooleanLiteral,
    StatusI64,
    ComparisonResult,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CallDirectPopSideEffectSite {
    pub(super) pc: usize,
    pub(super) arity: u8,
    pub(super) callee_slot: u16,
    pub(super) callee_origin: Origin,
    pub(super) arg_origins: Vec<Origin>,
    pub(super) arg_local_slots: Vec<Option<u16>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SpectralAtauWrapperPairCandidate {
    pub(super) callee_slot: u16,
    pub(super) first_arg0_slot: u16,
    pub(super) first_arg1_slot: u16,
    pub(super) shared_arg2_slot: u16,
    pub(super) first_call_pc: usize,
    pub(super) second_call_pc: usize,
    pub(super) resume_pc: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SpectralWrapperPairRowStoreConsumerReadiness {
    Ready,
    MissingNonTerminatingRowStoreEmitter,
    MissingWrapperPair,
    MissingComposedDescriptor,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ScannerIdentifierNumericReturnSite {
    pub(super) pc: usize,
    pub(super) callee_slot: u16,
    pub(super) dst_slot: u16,
    pub(super) arg_local_slots: Vec<u16>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct ExprOrigin {
    pub(super) origin: Origin,
    pub(super) locals: Vec<u16>,
    pub(super) integer_rooted: bool,
    pub(super) const_i32: Option<i32>,
    pub(super) const_number: Option<f64>,
    pub(super) const_string_literal: Option<(usize, i64, i64)>,
    pub(super) safe_i64_guard_op_sites: Vec<usize>,
    pub(super) masked_index_guard_op_sites: Vec<MaskedIndexGuardExprSite>,
    pub(super) bitand_mask: Option<PackedReadIndexMask>,
    pub(super) affine_index: Option<PackedReadAffineIndex>,
    pub(super) typed_array_length_receiver_slot: Option<u16>,
    pub(super) string_length_receiver_slot: Option<u16>,
    pub(super) string_mod_length_index: Option<(u16, u16)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct MaskedIndexGuardExprSite {
    pub(super) site_index: usize,
    pub(super) operand_slots: Vec<u16>,
}

impl Default for Origin {
    fn default() -> Self {
        Origin::Other
    }
}
