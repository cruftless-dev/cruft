
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeoptReason {

    IntegerOverflow {
        op_pc: u32,
    },

    BoundaryArgMismatch,

    ICShapeMismatch {
        ic_id: u32,
    },

    ICCallTargetChanged {
        ic_id: u32,
    },

    TypeWidening {
        local_slot: u32,
    },

    SideEffectCallError {
        call_pc: u32,
    },

    CountedCallRegionSideEffectPrefixBailout {
        call_pc: u32,
        loop_head_pc: u32,
        induction_slot: u32,
        committed_prefix_count: u64,
    },

    Site135HolePrototypeMiss {
        read_pc: u32,
    },
    RuntimeHelperBailout {
        helper_id: u32,
    },
}

pub const RUNTIME_HELPER_BAILOUT_INDEXED_POST_WRITE: u32 = 0x1_5000;
pub const RUNTIME_HELPER_BAILOUT_INDEXED_PRE_WRITE: u32 = 0x1_5001;
pub const RUNTIME_HELPER_BAILOUT_CWC_SUFFIX_FRAME_STATE: u32 = 0x1_5001;
pub const RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT: u32 = 0x1_5002;
pub const RUNTIME_HELPER_BAILOUT_PREDICATE_DIRECT_LEAF: u32 = 0x1_5003;
pub const RUNTIME_HELPER_BAILOUT_IDENTIFIER_KEYWORD_CONTINUATION: u32 = 0x1_5004;
pub const RUNTIME_HELPER_BAILOUT_NUMERIC_LITERAL_CONTINUATION: u32 = 0x1_5005;
pub const RUNTIME_HELPER_BAILOUT_WHITESPACE_COMMENT_SCANNER: u32 = 0x1_5006;
pub const RUNTIME_HELPER_BAILOUT_IN_OWNED_STRING_KEY: u32 = 0x1_5007;
pub const RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_SIDE_EXIT: u32 = 0x1_5008;
pub const RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_FALSE_CONTINUATION: u32 = 0x1_5009;

pub const RUNTIME_HELPER_BAILOUT_COLD_DYNAMIC_METHOD_CALL_BRANCH: u32 = 0x1_500B;

pub const RUNTIME_HELPER_BAILOUT_GUARDED_CAPTURED_DIRECT_LEAF_CALL: u32 = 0x1_500A;

pub fn buildstring_branch_side_exit_payload_slots() -> [u16; 4] {
    match std::env::var("CRUFT_LEJIT_BUILDSTRING_BRANCH_TRIP_PAYLOAD_PROBE")
        .ok()
        .as_deref()
    {
        Some("legacy-digit") => [11, 12, 13, 14],
        _ => [5, 6, 11, 12],
    }
}
pub const COUNTED_CALL_REGION_FAILURE_TAG: i64 = 0x43;
pub const COUNTED_CALL_REGION_FAILURE_TAG_SHIFT: u32 = 56;
pub const COUNTED_CALL_REGION_FAILURE_PHASE_SHIFT: u32 = 48;
pub const COUNTED_CALL_REGION_COMMITTED_PREFIX_MASK: i64 = 0x0000_FFFF_FFFF_FFFF;
pub const COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT: u8 = 1;
pub const COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION: u8 = 2;

pub fn encode_counted_call_region_failure(phase: u8, committed_prefix_count: i64) -> Option<i64> {
    if phase != COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT
        && phase != COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION
    {
        return None;
    }
    if !(0..=COUNTED_CALL_REGION_COMMITTED_PREFIX_MASK).contains(&committed_prefix_count) {
        return None;
    }
    Some(
        (COUNTED_CALL_REGION_FAILURE_TAG << COUNTED_CALL_REGION_FAILURE_TAG_SHIFT)
            | (i64::from(phase) << COUNTED_CALL_REGION_FAILURE_PHASE_SHIFT)
            | committed_prefix_count,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JitLocation {

    Register(u8),

    RegisterAdd { lhs: u8, rhs: u8 },

    StackSlot(i32),

    Constant(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeoptLiveLocal {

    pub interp_slot: u16,
    pub jit_location: JitLocation,
}

#[derive(Debug, Clone)]
pub struct DeoptSite {

    pub reason: DeoptReason,

    pub resume_pc: u32,

    pub live_locals: Vec<DeoptLiveLocal>,

    pub stack_depth: u8,

    pub stack_slots: Vec<DeoptLiveLocal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExactDeoptForceRequest {
    RuntimeHelperBailout { helper_id: u32, resume_pc: u32 },
    IntegerOverflow { op_pc: u32, resume_pc: u32 },
}

impl ExactDeoptForceRequest {
    pub fn matches(self, site: &DeoptSite) -> bool {
        match (self, site.reason) {
            (
                Self::RuntimeHelperBailout {
                    helper_id,
                    resume_pc,
                },
                DeoptReason::RuntimeHelperBailout {
                    helper_id: site_helper_id,
                },
            ) => helper_id == site_helper_id && resume_pc == site.resume_pc,
            (
                Self::IntegerOverflow { op_pc, resume_pc },
                DeoptReason::IntegerOverflow { op_pc: site_op_pc },
            ) => op_pc == site_op_pc && resume_pc == site.resume_pc,
            _ => false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeoptRecoveredState {
    pub reason: DeoptReason,
    pub resume_pc: u32,

    pub local_values: Vec<(u16, i64)>,

    pub stack_values: Vec<(u16, i64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanonicalNumericPropertyKeyRecovery {
    pub interp_slot: u16,
    raw_safe_i64: i64,
}

impl CanonicalNumericPropertyKeyRecovery {
    pub const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

    pub fn new(interp_slot: u16, raw_safe_i64: i64) -> Option<Self> {
        (0..=Self::MAX_SAFE_INTEGER)
            .contains(&raw_safe_i64)
            .then_some(Self {
                interp_slot,
                raw_safe_i64,
            })
    }

    pub fn decimal_text(self) -> String {
        self.raw_safe_i64.to_string()
    }

    pub fn raw_safe_i64(self) -> i64 {
        self.raw_safe_i64
    }
}

pub const DEOPT_TRIP_FIXED_REGISTER_ARG_CAPACITY: usize = 4;
pub const DEOPT_CALL_FRAME_REGISTER_CAPACITY: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeTripFrameBaseCarrierRequest {
    pub interp_slot: u16,
    pub spill_offset: i32,
    pub rooted_identity_slot: u16,

    pub synthetic_resume_pc: u32,
    pub storeback_slot: u16,
}

impl ShapeTripFrameBaseCarrierRequest {
    pub fn new(
        interp_slot: u16,
        spill_offset: i32,
        rooted_identity_slot: u16,
        synthetic_resume_pc: u32,
        storeback_slot: u16,
    ) -> Option<Self> {
        (spill_offset >= 0
            && spill_offset % std::mem::size_of::<i64>() as i32 == 0
            && interp_slot == rooted_identity_slot
            && interp_slot == storeback_slot)
            .then_some(Self {
                interp_slot,
                spill_offset,
                rooted_identity_slot,
                synthetic_resume_pc,
                storeback_slot,
            })
    }

    pub fn deopt_site(&self) -> DeoptSite {
        DeoptSite {
            reason: DeoptReason::ICShapeMismatch { ic_id: 0 },
            resume_pc: self.synthetic_resume_pc,
            live_locals: vec![DeoptLiveLocal {
                interp_slot: self.interp_slot,
                jit_location: JitLocation::StackSlot(self.spill_offset),
            }],
            stack_depth: 0,
            stack_slots: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct DeoptCallFrame {
    pub site_id: u32,
    pub regs: [i64; DEOPT_CALL_FRAME_REGISTER_CAPACITY],

    pub frame_base: i64,
}

pub fn buildstring_branch_side_exit_deopt_site() -> DeoptSite {
    let resume_pc =
        if std::env::var_os("CRUFT_LEJIT_BUILDSTRING_BRANCH_TRIP_LEGACY_RESUME_PROBE").is_some() {
            53
        } else {
            37
        };
    let payload_slots = buildstring_branch_side_exit_payload_slots();
    DeoptSite {
        reason: DeoptReason::RuntimeHelperBailout {
            helper_id: RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_SIDE_EXIT,
        },
        resume_pc,
        live_locals: payload_slots
            .into_iter()
            .enumerate()
            .map(|(register, interp_slot)| DeoptLiveLocal {
                interp_slot,
                jit_location: JitLocation::Register(register as u8),
            })
            .collect(),
        stack_depth: 0,
        stack_slots: Vec::new(),
    }
}

pub fn buildstring_branch_false_continuation_deopt_site() -> DeoptSite {
    DeoptSite {
        reason: DeoptReason::RuntimeHelperBailout {
            helper_id: RUNTIME_HELPER_BAILOUT_BUILDSTRING_BRANCH_FALSE_CONTINUATION,
        },
        resume_pc: 116,
        live_locals: vec![
            DeoptLiveLocal {
                interp_slot: 11,
                jit_location: JitLocation::Register(0),
            },
            DeoptLiveLocal {
                interp_slot: 13,
                jit_location: JitLocation::Register(1),
            },
            DeoptLiveLocal {
                interp_slot: 14,
                jit_location: JitLocation::Register(2),
            },
        ],
        stack_depth: 0,
        stack_slots: Vec::new(),
    }
}

pub fn reconstruct_state(
    sites: &[DeoptSite],
    frame: &DeoptCallFrame,
) -> Option<DeoptRecoveredState> {
    let site = sites.get(frame.site_id as usize)?;
    let local_values = site
        .live_locals
        .iter()
        .map(|live| {
            let v = read_location(&live.jit_location, frame);
            (live.interp_slot, v)
        })
        .collect();
    let stack_values = site
        .stack_slots
        .iter()
        .map(|live| {
            let v = read_location(&live.jit_location, frame);
            (live.interp_slot, v)
        })
        .collect();
    Some(DeoptRecoveredState {
        reason: recover_reason_payload(site, frame),
        resume_pc: site.resume_pc,
        local_values,
        stack_values,
    })
}

fn recover_reason_payload(site: &DeoptSite, frame: &DeoptCallFrame) -> DeoptReason {
    match site.reason {
        DeoptReason::CountedCallRegionSideEffectPrefixBailout {
            call_pc,
            loop_head_pc,
            induction_slot,
            ..
        } => {
            let committed_prefix_count = site
                .live_locals
                .iter()
                .find_map(|live| {
                    if u32::from(live.interp_slot) != induction_slot {
                        return None;
                    }
                    let JitLocation::RegisterAdd { rhs, .. } = live.jit_location else {
                        return None;
                    };
                    frame.regs.get(rhs as usize).copied()
                })
                .and_then(|raw| u64::try_from(raw).ok())
                .unwrap_or(0);
            DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                call_pc,
                loop_head_pc,
                induction_slot,
                committed_prefix_count,
            }
        }
        reason => reason,
    }
}

fn read_location(loc: &JitLocation, frame: &DeoptCallFrame) -> i64 {
    match loc {
        JitLocation::Register(idx) => frame.regs.get(*idx as usize).copied().unwrap_or(0),
        JitLocation::RegisterAdd { lhs, rhs } => {
            let lhs = frame.regs.get(*lhs as usize).copied().unwrap_or(0);
            let rhs = frame.regs.get(*rhs as usize).copied().unwrap_or(0);
            lhs.saturating_add(rhs)
        }
        JitLocation::StackSlot(offset) => read_stack_slot(frame.frame_base, *offset),
        JitLocation::Constant(c) => *c,
    }
}

fn read_stack_slot(frame_base: i64, offset: i32) -> i64 {
    let Some(addr) = (frame_base as usize).checked_add(offset.max(0) as usize) else {
        return 0;
    };
    if addr == 0 || addr % std::mem::align_of::<i64>() != 0 {
        return 0;
    }

    unsafe { std::ptr::read(addr as *const i64) }
}

pub fn jit_deopt_thunk(sites: &[DeoptSite], frame: DeoptCallFrame) -> Option<DeoptRecoveredState> {
    reconstruct_state(sites, &frame)
}

#[derive(Debug, Clone, Copy)]
pub enum JitCallOutcome {

    Returned(i64),

    Deopted(u32  ),
}

pub type DeoptSiteTable = Vec<DeoptSite>;

thread_local! {

    pub static CURRENT_DEOPT_SITES: std::cell::Cell<*const DeoptSiteTable> = const { std::cell::Cell::new(std::ptr::null()) };

    pub static LAST_DEOPT_FRAME: std::cell::RefCell<Option<(u32, DeoptRecoveredState)>> = const { std::cell::RefCell::new(None) };

    static EXACT_HELPER_DEOPT_FORCE_CONSUMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn exact_helper_deopt_force_request() -> Option<ExactDeoptForceRequest> {
    let raw = std::env::var("CRUFT_LEJIT_FORCE_EXACT_HELPER_DEOPT").ok()?;
    let (helper_id, resume_pc) = raw.trim().split_once('@')?;
    Some(ExactDeoptForceRequest::RuntimeHelperBailout {
        helper_id: helper_id.parse().ok()?,
        resume_pc: resume_pc.parse().ok()?,
    })
}

pub fn exact_helper_deopt_force_requested(helper_id: u32, resume_pc: u32) -> bool {
    matches!(
        exact_helper_deopt_force_request(),
        Some(ExactDeoptForceRequest::RuntimeHelperBailout {
            helper_id: requested_helper_id,
            resume_pc: requested_resume_pc,
        }) if requested_helper_id == helper_id && requested_resume_pc == resume_pc
    )
}

fn take_exact_helper_deopt_force(site_id: i64) -> bool {
    let Some(request) = exact_helper_deopt_force_request() else {
        return false;
    };
    take_exact_helper_deopt_force_request(site_id, request)
}

fn take_exact_helper_deopt_force_request(site_id: i64, request: ExactDeoptForceRequest) -> bool {
    if site_id < 0 {
        return false;
    }
    EXACT_HELPER_DEOPT_FORCE_CONSUMED.with(|consumed| {
        if consumed.get() {
            return false;
        }
        let sites = CURRENT_DEOPT_SITES.with(|current| current.get());
        let Some(site) = (!sites.is_null())
            .then(|| unsafe { (&*sites).get(site_id as usize) })
            .flatten()
        else {
            return false;
        };
        if !request.matches(site) {
            return false;
        }
        consumed.set(true);
        true
    })
}

pub static JIT_FORCE_SHAPE_TRIP: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub fn set_force_shape_trip(v: bool) {
    JIT_FORCE_SHAPE_TRIP.store(v, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_force_shape_trip_addr() -> usize {
    &JIT_FORCE_SHAPE_TRIP as *const _ as usize
}

pub static JIT_FORCE_EXACT_INTEGER_OVERFLOW_DEOPT: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(0);

fn exact_integer_overflow_deopt_force_request(raw: Option<&str>) -> Option<(u32, u32)> {
    let (op_pc, resume_pc) = raw?.trim().split_once('@')?;
    Some((op_pc.parse().ok()?, resume_pc.parse().ok()?))
}

pub fn arm_exact_integer_overflow_deopt_force(op_pc: u32, resume_pc: u32) -> bool {
    let request = std::env::var("CRUFT_LEJIT_FORCE_EXACT_INTEGER_OVERFLOW_DEOPT");
    let Some((requested_op_pc, requested_resume_pc)) =
        exact_integer_overflow_deopt_force_request(request.ok().as_deref())
    else {
        return false;
    };
    if requested_op_pc != op_pc || requested_resume_pc != resume_pc {
        return false;
    }
    JIT_FORCE_EXACT_INTEGER_OVERFLOW_DEOPT.store(1, std::sync::atomic::Ordering::Relaxed);
    true
}

pub fn get_force_exact_integer_overflow_deopt_addr() -> usize {
    &JIT_FORCE_EXACT_INTEGER_OVERFLOW_DEOPT as *const _ as usize
}

static WS_BYTE_MASK_INPLACE_HELPER_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static WS_BYTE_MASK_INPLACE_HELPER_BYTES: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static WS_BYTE_MASK_INPLACE_HELPER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static WS_BYTE_MASK_SOURCE_OUTPUT_HELPER_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static WS_BYTE_MASK_SOURCE_OUTPUT_HELPER_BYTES: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static WS_BYTE_MASK_SOURCE_OUTPUT_HELPER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

fn ws_byte_mask_helper_summary_every() -> Option<u64> {
    static EVERY: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| {
        let raw = std::env::var("CRUFT_LEJIT_WS_BYTE_MASK_HELPER_SUMMARY_EVERY").ok()?;
        let every = raw.parse::<u64>().ok()?;
        (every > 0).then_some(every)
    })
}

fn record_ws_byte_mask_helper_summary(kind: &str, bytes: u64, elapsed_ns: u64) {
    let Some(every) = ws_byte_mask_helper_summary_every() else {
        return;
    };
    let (calls_cell, bytes_cell, ns_cell) = match kind {
        "inplace" => (
            &WS_BYTE_MASK_INPLACE_HELPER_CALLS,
            &WS_BYTE_MASK_INPLACE_HELPER_BYTES,
            &WS_BYTE_MASK_INPLACE_HELPER_NS,
        ),
        "source-output" => (
            &WS_BYTE_MASK_SOURCE_OUTPUT_HELPER_CALLS,
            &WS_BYTE_MASK_SOURCE_OUTPUT_HELPER_BYTES,
            &WS_BYTE_MASK_SOURCE_OUTPUT_HELPER_NS,
        ),
        _ => return,
    };
    let calls = calls_cell.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let total_bytes = bytes_cell.fetch_add(bytes, std::sync::atomic::Ordering::Relaxed) + bytes;
    let total_ns = ns_cell.fetch_add(elapsed_ns, std::sync::atomic::Ordering::Relaxed) + elapsed_ns;
    if calls == 1 || calls % every == 0 {
        eprintln!(
            "[typed-array-byte-mask-helper-summary] kind={kind} calls={calls} bytes={total_bytes} helper_ns={total_ns} avg_ns={} avg_bytes={} next=P-WBM-DIRECT-BODY-OR-DISPATCH-CADENCE-WITNESS",
            total_ns / calls.max(1),
            total_bytes / calls.max(1)
        );
    }
}

pub static OSR_DEOPT_FLAG: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn set_osr_deopt_flag() {
    OSR_DEOPT_FLAG.store(1, std::sync::atomic::Ordering::Relaxed);
}

pub fn clear_osr_deopt_flag() {
    OSR_DEOPT_FLAG.store(0, std::sync::atomic::Ordering::Relaxed);
}

pub fn osr_deopt_flag_set() -> bool {
    OSR_DEOPT_FLAG.load(std::sync::atomic::Ordering::Relaxed) != 0
}

pub fn get_osr_deopt_flag_addr() -> usize {
    &OSR_DEOPT_FLAG as *const _ as usize
}

pub static FOROF_FASTNEXT_SCALAR_STATUS: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(-1);
pub static FOROF_FASTNEXT_OBJECT_STATUS: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(-1);
pub static FOROF_FASTNEXT_PAIR_PAYLOAD_STATUS: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(-1);
pub static FOROF_FASTNEXT_PAIR_KEY_HANDLE: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(-1);
pub static FOROF_FASTNEXT_PAIR_VALUE_BITS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub static FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_OBJECT: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);
pub static FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_STATUS: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(-1);
pub static FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_KEY_HANDLE: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(-1);
pub static FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_VALUE_BITS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
pub static FOROF_FASTNEXT_COLLECTION_TARGET: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(-1);
pub static FOROF_FASTNEXT_COLLECTION_STORAGE: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(-1);
pub static FOROF_FASTNEXT_COLLECTION_INDEX: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(-1);
pub static FOROF_FASTNEXT_COLLECTION_KIND: std::sync::atomic::AtomicI64 =
    std::sync::atomic::AtomicI64::new(-1);
static FOROF_FASTNEXT_PAIR_PUBLISH_COMMIT_HELPER_CALL_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_ENTRY_PARTS_HELPER_CALL_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PUBLISH_HELPER_CALL_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PUBLISHED_COMMIT_HELPER_CALL_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_GENERATED_CURSOR_COMMIT_HELPER_CALL_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CURSOR_STORE_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_CURSOR_PTR_STORE_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CURSOR_CELL_REUSE_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CURSOR_CELL_CREATION_PUBLISH_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_GENERATED_CURSOR_CARRIER_WITNESS_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_POST_SUFFIX_BRANCH_HANDOFF_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_POST_SUFFIX_ENTRY_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_INNER_CLOSE_ENTRY_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_INNER_CLOSE_CONTINUATION_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_PHASE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_SENTINEL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_LOOKUP_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_OWNED_REGISTER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_COLLECTION_CELL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_KEY_PAYLOAD_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_PAIR_PAYLOAD_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_PHASE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_OWNED_REGISTER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_COLLECTION_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_OUTPUT_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_CLEAR_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_RETURN_WITNESS_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_PHASE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_PROTO_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_ITERATOR_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_ENTRY_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_DONE_STORAGE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_PHASE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_TARGET_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_STORAGE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_KIND_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_INDEX_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_DONE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_SELECT_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_WITNESS_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_IDX_SELECT_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_DETAIL_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_DETAIL_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_TARGET_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_STORAGE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_KIND_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_INDEX_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_DONE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_TARGET_STORAGE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_ENTRY_LOOKUP_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_PHASE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_BODY_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_FALLBACK_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_REJECTS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_PHASE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_STORAGE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_KEY_ITER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_VALUE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_DECODE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_REJECTS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_CALLS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_MATCHES:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_MISSES:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_MISMATCHES:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_TYPE_REJECTS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_CALLS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_MATCHES:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_MISSES:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_MISMATCHES:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_TYPE_REJECTS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_OWN_LOOKUP_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_OBJECT_GET_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_STORAGE_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_ITER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_KEY_STRING_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_VALUE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_DECODE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_RESULT_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_REJECTS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_PHASE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_LOOKUP_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_VALUE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_ALLOC_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_KEY_COPY_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_JSSTRING_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_VALUE_PUBLISH_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_PRE_KEY_COPY_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_POST_VALUE_PUBLISH_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_ABSENT_FASTPATH_CALLS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_ABSENT_FASTPATH_ACCEPTS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_ABSENT_FASTPATH_REJECTS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_HITS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACKS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_PHASE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_KEY_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_VALUE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_CURSOR_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_PHASE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_REUSE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_HEAP_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_DESC_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_VALIDATE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_TABLE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PRODUCER_LOOKUP_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_BORROWED_KEY_LOOKUP_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_OWNED_KEY_MOVE_REGISTER_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_PAIR_PAYLOAD_PUBLICATION_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_GENERATED_PAIR_PAYLOAD_HANDOFF_WITNESS_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_RUNTIME_PAIR_PAYLOAD_SOURCE_DEPENDENCY_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_GENERATED_PAYLOAD_SOURCE_CARRIER_WITNESS_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_CELL_REPLACEMENT_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_GENERATED_WRITEBACK_ENTRY_WITNESS_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_WRITEBACK_READY_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_WRITEBACK_NOT_READY_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_CONSUME_GATE_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_STATUS_VALUE:
    std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(i64::MIN);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_COLLECTION_TARGET:
    std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(i64::MIN);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_COLLECTION_STORAGE:
    std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(i64::MIN);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_COLLECTION_INDEX:
    std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(i64::MIN);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_COLLECTION_KIND:
    std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(i64::MIN);
static FOROF_FASTNEXT_MAP_STORAGE_KEYED_SOURCE_PUBLICATION_BOUNDARY_WITNESS_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_STABLE_PRODUCER_KEYED_SOURCE_INTERNALIZATION_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_GENERATED_KEYED_SOURCE_GLOBAL_CELL_CONSUMER_WITNESS_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_ABI_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_SITE408_GENERATED_OUTPUT_HANDOFF_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_SITE408_SEMANTIC_BRANCH_HANDOFF_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_SITE408_SEMANTIC_LOCAL_WRITEBACK_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_STABLE_PRODUCER_CARRIER_WITNESS_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_STABLE_PRODUCER_GENERATED_HANDOFF_WITNESS_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_PRODUCER_SENTINEL_ADMISSION_CLEAN_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_PRODUCER_SENTINEL_ADMISSION_REJECT_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_ADMISSION_CLEAN_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_ADMISSION_REJECT_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_ADMISSION_DONE_REJECT_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_ADMISSION_OTHER_REJECT_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_GENERATED_CONSUMER_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_DONE_SIDE_SPLIT_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_RUNTIME_PRODUCER_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_STORAGE_ENTRY_FACT_CARRIER_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_INDEXMAP_DESCRIPTOR_PRODUCER_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_STRING_RECOVERY_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_OWNED_KEY_HANDLE_REGISTRATION_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_DIRECT_CARRIER_OUTPUT_HANDOFF_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PUBLISH_COMMIT_RETURN_HANDOFF_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_GENERATED_PRODUCER_ADMISSION_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_GENERATED_PRODUCER_BODY_CARRIER_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_PHASE_CALLS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_TOTAL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_ORIG_KEYS_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_DESCRIPTOR_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_KEY_RECOVERY_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_REJECT_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_CALLS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_CACHE_LOOKUP_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_STRING_ALLOC_NS:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_CACHE_HIT_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_FRESH_STRING_COUNT:
    std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_SITE380_GENERATED_ENTRY_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_SITE408_GENERATED_ENTRY_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_PC0_GENERATED_ENTRY_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_PC41_GENERATED_ENTRY_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_ENCODED_KMER_STORAGE_PUBLISH_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_ENCODED_KMER_STORAGE_INSERT_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_ENCODED_KMER_STORAGE_UPDATE_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_ENCODED_KMER_STORAGE_KEY_LEN_SUM: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_ENCODED_KMER_STORAGE_DELTA_SUM: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_SUBSTR_BATCH_STORAGE_PUBLISH_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_SUBSTR_BATCH_STORAGE_INSERT_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_SUBSTR_BATCH_STORAGE_UPDATE_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_SUBSTR_BATCH_STORAGE_KEY_LEN_SUM: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_STRING_INCREMENT_STORAGE_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_STRING_INCREMENT_STORAGE_INSERT_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_STRING_INCREMENT_STORAGE_UPDATE_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_STRING_INCREMENT_STORAGE_KEY_LEN_SUM: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_SUBSTR_INCREMENT_STORAGE_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_SUBSTR_INCREMENT_STORAGE_INSERT_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_SUBSTR_INCREMENT_STORAGE_UPDATE_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_SUBSTR_INCREMENT_STORAGE_KEY_LEN_SUM: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_STORAGE_SLICE_INCREMENT_STORAGE_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_STORAGE_SLICE_INCREMENT_STORAGE_INSERT_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_STORAGE_SLICE_INCREMENT_STORAGE_UPDATE_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_STORAGE_SLICE_INCREMENT_STORAGE_KEY_LEN_SUM: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_INSERT_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_UPDATE_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_STRING_KEY_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_NUMBER_VALUE_ROWS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_KEY_LEN_SUM: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_PAIR_PAYLOAD_STATUS_HELPER_CALL_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_PAIR_KEY_HANDLE_HELPER_CALL_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static FOROF_FASTNEXT_PAIR_VALUE_HELPER_CALL_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub fn get_forof_fastnext_map_entry_parts_helper_call_count() -> u64 {
    FOROF_FASTNEXT_MAP_ENTRY_PARTS_HELPER_CALL_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_entry_publish_helper_call_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PUBLISH_HELPER_CALL_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_entry_published_commit_helper_call_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PUBLISHED_COMMIT_HELPER_CALL_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_generated_cursor_commit_helper_call_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_GENERATED_CURSOR_COMMIT_HELPER_CALL_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_direct_cursor_store_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CURSOR_STORE_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_direct_carrier_cursor_ptr_store_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_CURSOR_PTR_STORE_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_cursor_cell_reuse() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CURSOR_CELL_REUSE_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_cursor_cell_reuse_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CURSOR_CELL_REUSE_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_cursor_cell_creation_publish() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CURSOR_CELL_CREATION_PUBLISH_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_cursor_cell_creation_publish_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CURSOR_CELL_CREATION_PUBLISH_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_generated_cursor_carrier_witness_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_GENERATED_CURSOR_CARRIER_WITNESS_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_post_suffix_branch_handoff_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_POST_SUFFIX_BRANCH_HANDOFF_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_post_suffix_entry_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_POST_SUFFIX_ENTRY_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_inner_close_entry_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_INNER_CLOSE_ENTRY_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_inner_close_continuation_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_INNER_CLOSE_CONTINUATION_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_direct_producer_lookup() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PRODUCER_LOOKUP_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_direct_producer_lookup_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PRODUCER_LOOKUP_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_direct_borrowed_key_lookup() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_BORROWED_KEY_LOOKUP_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_direct_borrowed_key_lookup_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_BORROWED_KEY_LOOKUP_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_direct_owned_key_move_register() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_OWNED_KEY_MOVE_REGISTER_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_direct_owned_key_move_register_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_OWNED_KEY_MOVE_REGISTER_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_pair_payload_publication() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_PAIR_PAYLOAD_PUBLICATION_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_pair_payload_publication_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_PAIR_PAYLOAD_PUBLICATION_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_generated_pair_payload_handoff_witness() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_GENERATED_PAIR_PAYLOAD_HANDOFF_WITNESS_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_generated_pair_payload_handoff_witness_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_GENERATED_PAIR_PAYLOAD_HANDOFF_WITNESS_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_runtime_pair_payload_source_dependency() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_RUNTIME_PAIR_PAYLOAD_SOURCE_DEPENDENCY_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_runtime_pair_payload_source_dependency_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_RUNTIME_PAIR_PAYLOAD_SOURCE_DEPENDENCY_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_generated_payload_source_carrier_witness() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_GENERATED_PAYLOAD_SOURCE_CARRIER_WITNESS_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_generated_payload_source_carrier_witness_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_GENERATED_PAYLOAD_SOURCE_CARRIER_WITNESS_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_payload_source_cell_replacement() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_CELL_REPLACEMENT_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_payload_source_cell_replacement_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_CELL_REPLACEMENT_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_generated_writeback_entry_witness() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_GENERATED_WRITEBACK_ENTRY_WITNESS_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_generated_writeback_entry_witness_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_GENERATED_WRITEBACK_ENTRY_WITNESS_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_direct_carrier_writeback_ready_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_WRITEBACK_READY_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_direct_carrier_writeback_not_ready_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_WRITEBACK_NOT_READY_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_direct_carrier_consume_gate_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_CONSUME_GATE_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_direct_carrier_generated_status_value() -> i64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_STATUS_VALUE
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_direct_carrier_generated_collection_snapshot(
) -> (i64, i64, i64, i64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_COLLECTION_TARGET
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_COLLECTION_STORAGE
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_COLLECTION_INDEX
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_COLLECTION_KIND
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_keyed_source_publication_boundary_witness() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_KEYED_SOURCE_PUBLICATION_BOUNDARY_WITNESS_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_keyed_source_publication_boundary_witness_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_KEYED_SOURCE_PUBLICATION_BOUNDARY_WITNESS_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_stable_producer_keyed_source_internalization() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STABLE_PRODUCER_KEYED_SOURCE_INTERNALIZATION_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_stable_producer_keyed_source_internalization_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STABLE_PRODUCER_KEYED_SOURCE_INTERNALIZATION_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_generated_keyed_source_global_cell_consumer_witness_count(
) -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_GENERATED_KEYED_SOURCE_GLOBAL_CELL_CONSUMER_WITNESS_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_direct_carrier_abi() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_ABI_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_direct_carrier_abi_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_ABI_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_site408_generated_output_handoff_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_SITE408_GENERATED_OUTPUT_HANDOFF_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_site408_semantic_branch_handoff_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_SITE408_SEMANTIC_BRANCH_HANDOFF_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_site408_semantic_local_writeback_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_SITE408_SEMANTIC_LOCAL_WRITEBACK_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_stable_producer_carrier_witness() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STABLE_PRODUCER_CARRIER_WITNESS_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_stable_producer_carrier_witness_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STABLE_PRODUCER_CARRIER_WITNESS_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_stable_producer_generated_handoff_witness() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STABLE_PRODUCER_GENERATED_HANDOFF_WITNESS_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_stable_producer_generated_handoff_witness_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STABLE_PRODUCER_GENERATED_HANDOFF_WITNESS_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_producer_sentinel_admission_clean() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_PRODUCER_SENTINEL_ADMISSION_CLEAN_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn record_forof_fastnext_map_storage_producer_sentinel_admission_reject() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_PRODUCER_SENTINEL_ADMISSION_REJECT_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_producer_sentinel_admission_clean_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_PRODUCER_SENTINEL_ADMISSION_CLEAN_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_producer_sentinel_admission_reject_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_PRODUCER_SENTINEL_ADMISSION_REJECT_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_storage_entry_direct_key_admission_clean() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_ADMISSION_CLEAN_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn record_forof_fastnext_map_storage_storage_entry_direct_key_admission_reject() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_ADMISSION_REJECT_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn record_forof_fastnext_map_storage_storage_entry_direct_key_admission_done_reject() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_ADMISSION_DONE_REJECT_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn record_forof_fastnext_map_storage_storage_entry_direct_key_admission_other_reject() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_ADMISSION_OTHER_REJECT_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_storage_entry_direct_key_admission_clean_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_ADMISSION_CLEAN_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_storage_entry_direct_key_admission_reject_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_ADMISSION_REJECT_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_storage_entry_direct_key_admission_done_reject_count() -> u64
{
    FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_ADMISSION_DONE_REJECT_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_storage_entry_direct_key_admission_other_reject_count() -> u64
{
    FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_ADMISSION_OTHER_REJECT_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_storage_entry_direct_key_generated_consumer_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_GENERATED_CONSUMER_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_done_side_split() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DONE_SIDE_SPLIT_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_done_side_split_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DONE_SIDE_SPLIT_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_clean_row_runtime_producer() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_RUNTIME_PRODUCER_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_clean_row_runtime_producer_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_RUNTIME_PRODUCER_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_clean_row_storage_entry_fact_carrier() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_STORAGE_ENTRY_FACT_CARRIER_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_clean_row_storage_entry_fact_carrier_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_STORAGE_ENTRY_FACT_CARRIER_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_clean_row_indexmap_descriptor_producer() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_INDEXMAP_DESCRIPTOR_PRODUCER_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_clean_row_indexmap_descriptor_producer_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_INDEXMAP_DESCRIPTOR_PRODUCER_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_clean_row_key_string_recovery() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_STRING_RECOVERY_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_clean_row_key_string_recovery_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_STRING_RECOVERY_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_clean_row_owned_key_handle_registration() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_OWNED_KEY_HANDLE_REGISTRATION_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_clean_row_owned_key_handle_registration_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_OWNED_KEY_HANDLE_REGISTRATION_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_clean_row_direct_carrier_output_handoff() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_DIRECT_CARRIER_OUTPUT_HANDOFF_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_clean_row_direct_carrier_output_handoff_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_DIRECT_CARRIER_OUTPUT_HANDOFF_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_clean_row_publish_commit_return_handoff() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PUBLISH_COMMIT_RETURN_HANDOFF_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn get_forof_fastnext_map_storage_clean_row_publish_commit_return_handoff_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PUBLISH_COMMIT_RETURN_HANDOFF_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_clean_row_generated_producer_admission_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_GENERATED_PRODUCER_ADMISSION_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_map_storage_clean_row_generated_producer_body_carrier_count() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_GENERATED_PRODUCER_BODY_CARRIER_COUNT
        .load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_clean_row_producer_body_phase(
    total_ns: u64,
    orig_keys_ns: u64,
    descriptor_ns: u64,
    key_recovery_ns: u64,
    rejected: bool,
) {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_PHASE_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_ORIG_KEYS_NS
        .fetch_add(orig_keys_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_DESCRIPTOR_NS
        .fetch_add(descriptor_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_KEY_RECOVERY_NS
        .fetch_add(key_recovery_ns, std::sync::atomic::Ordering::Relaxed);
    if rejected {
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_REJECT_COUNT
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn get_forof_fastnext_map_storage_clean_row_producer_body_phase_totals(
) -> (u64, u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_PHASE_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_ORIG_KEYS_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_DESCRIPTOR_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_KEY_RECOVERY_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_PRODUCER_BODY_REJECT_COUNT
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_clean_row_key_recovery_detail_phase(
    cache_lookup_ns: u64,
    string_alloc_ns: u64,
    cache_hit: bool,
    fresh_string: bool,
) {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_CACHE_LOOKUP_NS
        .fetch_add(cache_lookup_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_STRING_ALLOC_NS
        .fetch_add(string_alloc_ns, std::sync::atomic::Ordering::Relaxed);
    if cache_hit {
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_CACHE_HIT_COUNT
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    if fresh_string {
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_FRESH_STRING_COUNT
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn get_forof_fastnext_map_storage_clean_row_key_recovery_detail_phase_totals(
) -> (u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_CACHE_LOOKUP_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_STRING_ALLOC_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_CACHE_HIT_COUNT
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_KEY_RECOVERY_DETAIL_FRESH_STRING_COUNT
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn get_forof_fastnext_site380_generated_entry_count() -> u64 {
    FOROF_FASTNEXT_SITE380_GENERATED_ENTRY_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_site408_generated_entry_count() -> u64 {
    FOROF_FASTNEXT_SITE408_GENERATED_ENTRY_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_pc0_generated_entry_count() -> u64 {
    FOROF_FASTNEXT_PC0_GENERATED_ENTRY_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_pc41_generated_entry_count() -> u64 {
    FOROF_FASTNEXT_PC41_GENERATED_ENTRY_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_knucleotide_encoded_kmer_storage_publish(key_len: usize, delta: u32, inserted: bool) {
    KNUCLEOTIDE_ENCODED_KMER_STORAGE_PUBLISH_ROWS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if inserted {
        KNUCLEOTIDE_ENCODED_KMER_STORAGE_INSERT_ROWS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else {
        KNUCLEOTIDE_ENCODED_KMER_STORAGE_UPDATE_ROWS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    KNUCLEOTIDE_ENCODED_KMER_STORAGE_KEY_LEN_SUM
        .fetch_add(key_len as u64, std::sync::atomic::Ordering::Relaxed);
    KNUCLEOTIDE_ENCODED_KMER_STORAGE_DELTA_SUM
        .fetch_add(u64::from(delta), std::sync::atomic::Ordering::Relaxed);
}

pub fn get_knucleotide_encoded_kmer_storage_publish_totals() -> (u64, u64, u64, u64, u64) {
    (
        KNUCLEOTIDE_ENCODED_KMER_STORAGE_PUBLISH_ROWS.load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_ENCODED_KMER_STORAGE_INSERT_ROWS.load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_ENCODED_KMER_STORAGE_UPDATE_ROWS.load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_ENCODED_KMER_STORAGE_KEY_LEN_SUM.load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_ENCODED_KMER_STORAGE_DELTA_SUM.load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_knucleotide_substr_batch_storage_publish(key_len: usize, inserted: bool) {
    KNUCLEOTIDE_SUBSTR_BATCH_STORAGE_PUBLISH_ROWS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if inserted {
        KNUCLEOTIDE_SUBSTR_BATCH_STORAGE_INSERT_ROWS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else {
        KNUCLEOTIDE_SUBSTR_BATCH_STORAGE_UPDATE_ROWS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    KNUCLEOTIDE_SUBSTR_BATCH_STORAGE_KEY_LEN_SUM
        .fetch_add(key_len as u64, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_knucleotide_substr_batch_storage_publish_totals() -> (u64, u64, u64, u64) {
    (
        KNUCLEOTIDE_SUBSTR_BATCH_STORAGE_PUBLISH_ROWS.load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_SUBSTR_BATCH_STORAGE_INSERT_ROWS.load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_SUBSTR_BATCH_STORAGE_UPDATE_ROWS.load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_SUBSTR_BATCH_STORAGE_KEY_LEN_SUM.load(std::sync::atomic::Ordering::Relaxed),
    )
}

fn record_knucleotide_storage_increment_counter(
    rows: &std::sync::atomic::AtomicU64,
    inserts: &std::sync::atomic::AtomicU64,
    updates: &std::sync::atomic::AtomicU64,
    key_len_sum: &std::sync::atomic::AtomicU64,
    key_len: usize,
    inserted: bool,
) {
    rows.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if inserted {
        inserts.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else {
        updates.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    key_len_sum.fetch_add(key_len as u64, std::sync::atomic::Ordering::Relaxed);
}

pub fn record_knucleotide_map_string_increment_storage_publish(key_len: usize, inserted: bool) {
    record_knucleotide_storage_increment_counter(
        &KNUCLEOTIDE_MAP_STRING_INCREMENT_STORAGE_ROWS,
        &KNUCLEOTIDE_MAP_STRING_INCREMENT_STORAGE_INSERT_ROWS,
        &KNUCLEOTIDE_MAP_STRING_INCREMENT_STORAGE_UPDATE_ROWS,
        &KNUCLEOTIDE_MAP_STRING_INCREMENT_STORAGE_KEY_LEN_SUM,
        key_len,
        inserted,
    );
}

pub fn get_knucleotide_map_string_increment_storage_publish_totals() -> (u64, u64, u64, u64) {
    (
        KNUCLEOTIDE_MAP_STRING_INCREMENT_STORAGE_ROWS.load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_STRING_INCREMENT_STORAGE_INSERT_ROWS
            .load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_STRING_INCREMENT_STORAGE_UPDATE_ROWS
            .load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_STRING_INCREMENT_STORAGE_KEY_LEN_SUM
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_knucleotide_map_substr_increment_storage_publish(key_len: usize, inserted: bool) {
    record_knucleotide_storage_increment_counter(
        &KNUCLEOTIDE_MAP_SUBSTR_INCREMENT_STORAGE_ROWS,
        &KNUCLEOTIDE_MAP_SUBSTR_INCREMENT_STORAGE_INSERT_ROWS,
        &KNUCLEOTIDE_MAP_SUBSTR_INCREMENT_STORAGE_UPDATE_ROWS,
        &KNUCLEOTIDE_MAP_SUBSTR_INCREMENT_STORAGE_KEY_LEN_SUM,
        key_len,
        inserted,
    );
}

pub fn get_knucleotide_map_substr_increment_storage_publish_totals() -> (u64, u64, u64, u64) {
    (
        KNUCLEOTIDE_MAP_SUBSTR_INCREMENT_STORAGE_ROWS.load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_SUBSTR_INCREMENT_STORAGE_INSERT_ROWS
            .load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_SUBSTR_INCREMENT_STORAGE_UPDATE_ROWS
            .load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_SUBSTR_INCREMENT_STORAGE_KEY_LEN_SUM
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_knucleotide_map_storage_slice_increment_storage_publish(
    key_len: usize,
    inserted: bool,
) {
    record_knucleotide_storage_increment_counter(
        &KNUCLEOTIDE_MAP_STORAGE_SLICE_INCREMENT_STORAGE_ROWS,
        &KNUCLEOTIDE_MAP_STORAGE_SLICE_INCREMENT_STORAGE_INSERT_ROWS,
        &KNUCLEOTIDE_MAP_STORAGE_SLICE_INCREMENT_STORAGE_UPDATE_ROWS,
        &KNUCLEOTIDE_MAP_STORAGE_SLICE_INCREMENT_STORAGE_KEY_LEN_SUM,
        key_len,
        inserted,
    );
}

pub fn get_knucleotide_map_storage_slice_increment_storage_publish_totals() -> (u64, u64, u64, u64)
{
    (
        KNUCLEOTIDE_MAP_STORAGE_SLICE_INCREMENT_STORAGE_ROWS
            .load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_STORAGE_SLICE_INCREMENT_STORAGE_INSERT_ROWS
            .load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_STORAGE_SLICE_INCREMENT_STORAGE_UPDATE_ROWS
            .load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_STORAGE_SLICE_INCREMENT_STORAGE_KEY_LEN_SUM
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_knucleotide_map_proto_set_storage_publish(
    key_len: usize,
    inserted: bool,
    string_key: bool,
    number_value: bool,
) {
    record_knucleotide_storage_increment_counter(
        &KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_ROWS,
        &KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_INSERT_ROWS,
        &KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_UPDATE_ROWS,
        &KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_KEY_LEN_SUM,
        key_len,
        inserted,
    );
    if string_key {
        KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_STRING_KEY_ROWS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    if number_value {
        KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_NUMBER_VALUE_ROWS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn get_knucleotide_map_proto_set_storage_publish_totals() -> (u64, u64, u64, u64, u64, u64) {
    (
        KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_ROWS.load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_INSERT_ROWS.load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_UPDATE_ROWS.load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_STRING_KEY_ROWS
            .load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_NUMBER_VALUE_ROWS
            .load(std::sync::atomic::Ordering::Relaxed),
        KNUCLEOTIDE_MAP_PROTO_SET_STORAGE_KEY_LEN_SUM.load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn get_forof_fastnext_pair_payload_status_helper_call_count() -> u64 {
    FOROF_FASTNEXT_PAIR_PAYLOAD_STATUS_HELPER_CALL_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_pair_key_handle_helper_call_count() -> u64 {
    FOROF_FASTNEXT_PAIR_KEY_HANDLE_HELPER_CALL_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn get_forof_fastnext_pair_value_helper_call_count() -> u64 {
    FOROF_FASTNEXT_PAIR_VALUE_HELPER_CALL_COUNT.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn record_forof_fastnext_map_storage_direct_publish_phase(
    total_ns: u64,
    sentinel_ns: u64,
    lookup_ns: u64,
    owned_register_ns: u64,
    collection_cell_ns: u64,
    key_payload_ns: u64,
    pair_payload_ns: u64,
) {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_PHASE_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_SENTINEL_NS
        .fetch_add(sentinel_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_LOOKUP_NS
        .fetch_add(lookup_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_OWNED_REGISTER_NS
        .fetch_add(owned_register_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_COLLECTION_CELL_NS
        .fetch_add(collection_cell_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_KEY_PAYLOAD_NS
        .fetch_add(key_payload_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_PAIR_PAYLOAD_NS
        .fetch_add(pair_payload_ns, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_forof_fastnext_map_storage_direct_publish_phase_totals(
) -> (u64, u64, u64, u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_PHASE_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_SENTINEL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_LOOKUP_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_OWNED_REGISTER_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_COLLECTION_CELL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_KEY_PAYLOAD_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_PUBLISH_PAIR_PAYLOAD_NS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_fast_post_lookup_phase(
    total_ns: u64,
    owned_register_ns: u64,
    collection_ns: u64,
    output_ns: u64,
    clear_ns: u64,
    return_witness_ns: u64,
) {
    FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_PHASE_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_OWNED_REGISTER_NS
        .fetch_add(owned_register_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_COLLECTION_NS
        .fetch_add(collection_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_OUTPUT_NS
        .fetch_add(output_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_CLEAR_NS
        .fetch_add(clear_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_RETURN_WITNESS_NS
        .fetch_add(return_witness_ns, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_forof_fastnext_map_storage_fast_post_lookup_phase_totals(
) -> (u64, u64, u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_PHASE_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_OWNED_REGISTER_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_COLLECTION_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_OUTPUT_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_CLEAR_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_FAST_POST_LOOKUP_RETURN_WITNESS_NS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_entry_producer_phase(
    total_ns: u64,
    proto_ns: u64,
    iterator_ns: u64,
    entry_ns: u64,
    done_storage_ns: u64,
) {
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_PHASE_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_PROTO_NS
        .fetch_add(proto_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_ITERATOR_NS
        .fetch_add(iterator_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_ENTRY_NS
        .fetch_add(entry_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_DONE_STORAGE_NS
        .fetch_add(done_storage_ns, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_forof_fastnext_map_storage_entry_producer_phase_totals() -> (u64, u64, u64, u64, u64, u64)
{
    (
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_PHASE_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_PROTO_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_ITERATOR_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_ENTRY_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_DONE_STORAGE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_iterator_fact_phase(
    total_ns: u64,
    target_ns: u64,
    storage_ns: u64,
    kind_ns: u64,
    index_ns: u64,
    done_ns: u64,
    fact_select_ns: u64,
    witness_ns: u64,
    fact_idx_ns: u64,
) {
    FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_PHASE_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_TARGET_NS
        .fetch_add(target_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_STORAGE_NS
        .fetch_add(storage_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_KIND_NS
        .fetch_add(kind_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_INDEX_NS
        .fetch_add(index_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_DONE_NS
        .fetch_add(done_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_SELECT_NS
        .fetch_add(fact_select_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_WITNESS_NS
        .fetch_add(witness_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_IDX_SELECT_NS
        .fetch_add(fact_idx_ns, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_forof_fastnext_map_storage_iterator_fact_phase_totals(
) -> (u64, u64, u64, u64, u64, u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_PHASE_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_TARGET_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_STORAGE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_KIND_NS.load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_INDEX_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_DONE_NS.load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_SELECT_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_WITNESS_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ITERATOR_FACT_IDX_SELECT_NS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_entry_producer_detail_phase(
    total_ns: u64,
    target_ns: u64,
    storage_ns: u64,
    kind_ns: u64,
    index_ns: u64,
    done_ns: u64,
    target_storage_ns: u64,
    entry_lookup_ns: u64,
) {
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_DETAIL_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_DETAIL_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_TARGET_NS
        .fetch_add(target_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_STORAGE_NS
        .fetch_add(storage_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_KIND_NS
        .fetch_add(kind_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_INDEX_NS
        .fetch_add(index_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_DONE_NS
        .fetch_add(done_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_TARGET_STORAGE_NS
        .fetch_add(target_storage_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_ENTRY_LOOKUP_NS
        .fetch_add(entry_lookup_ns, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_forof_fastnext_map_storage_entry_producer_detail_phase_totals(
) -> (u64, u64, u64, u64, u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_DETAIL_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_DETAIL_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_TARGET_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_STORAGE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_KIND_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_INDEX_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_DONE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_TARGET_STORAGE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PRODUCER_ENTRY_LOOKUP_NS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_clean_row_entry_lookup_phase(
    total_ns: u64,
    clean_body_ns: u64,
    fallback_ns: u64,
    rejected: bool,
) {
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_PHASE_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_BODY_NS
        .fetch_add(clean_body_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_FALLBACK_NS
        .fetch_add(fallback_ns, std::sync::atomic::Ordering::Relaxed);
    if rejected {
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_REJECTS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn get_forof_fastnext_map_storage_clean_row_entry_lookup_phase_totals(
) -> (u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_PHASE_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_BODY_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_FALLBACK_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_ENTRY_LOOKUP_REJECTS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_default_entry_lookup_phase(
    total_ns: u64,
    storage_ns: u64,
    key_iter_ns: u64,
    value_ns: u64,
    decode_ns: u64,
    rejected: bool,
) {
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_PHASE_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_STORAGE_NS
        .fetch_add(storage_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_KEY_ITER_NS
        .fetch_add(key_iter_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_VALUE_NS
        .fetch_add(value_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_DECODE_NS
        .fetch_add(decode_ns, std::sync::atomic::Ordering::Relaxed);
    if rejected {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_REJECTS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn get_forof_fastnext_map_storage_default_entry_lookup_phase_totals(
) -> (u64, u64, u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_PHASE_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_STORAGE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_KEY_ITER_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_VALUE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_DECODE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_LOOKUP_REJECTS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_default_value_borrowed_number_witness(
    matched: bool,
    missed: bool,
    type_rejected: bool,
) {
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if matched {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_MATCHES
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else if missed {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_MISSES
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else if type_rejected {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_TYPE_REJECTS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_MISMATCHES
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn get_forof_fastnext_map_storage_default_value_borrowed_number_witness_totals(
) -> (u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_MATCHES
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_MISSES
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_MISMATCHES
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_BORROWED_NUMBER_WITNESS_TYPE_REJECTS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_default_value_own_descriptor_witness(
    own_lookup_ns: u64,
    object_get_ns: u64,
    matched: bool,
    missed: bool,
    type_rejected: bool,
) {
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_OWN_LOOKUP_NS
        .fetch_add(own_lookup_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_OBJECT_GET_NS
        .fetch_add(object_get_ns, std::sync::atomic::Ordering::Relaxed);
    if matched {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_MATCHES
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else if missed {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_MISSES
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else if type_rejected {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_TYPE_REJECTS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_MISMATCHES
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn get_forof_fastnext_map_storage_default_value_own_descriptor_witness_totals(
) -> (u64, u64, u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_MATCHES
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_MISSES
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_MISMATCHES
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_TYPE_REJECTS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_OWN_LOOKUP_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_VALUE_OWN_DESCRIPTOR_WITNESS_OBJECT_GET_NS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_default_entry_body_split_phase(
    total_ns: u64,
    storage_ns: u64,
    iter_ns: u64,
    key_string_ns: u64,
    value_ns: u64,
    decode_ns: u64,
    result_ns: u64,
    rejected: bool,
) {
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_STORAGE_NS
        .fetch_add(storage_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_ITER_NS
        .fetch_add(iter_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_KEY_STRING_NS
        .fetch_add(key_string_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_VALUE_NS
        .fetch_add(value_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_DECODE_NS
        .fetch_add(decode_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_RESULT_NS
        .fetch_add(result_ns, std::sync::atomic::Ordering::Relaxed);
    if rejected {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_REJECTS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn get_forof_fastnext_map_storage_default_entry_body_split_phase_totals(
) -> (u64, u64, u64, u64, u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_STORAGE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_ITER_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_KEY_STRING_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_VALUE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_DECODE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_RESULT_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_ENTRY_BODY_SPLIT_REJECTS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_default_key_decode_phase(
    total_ns: u64,
    orig_lookup_ns: u64,
    orig_value_ns: u64,
    fallback_alloc_ns: u64,
    orig_hit: bool,
) {
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_PHASE_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_LOOKUP_NS
        .fetch_add(orig_lookup_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_VALUE_NS
        .fetch_add(orig_value_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_ALLOC_NS
        .fetch_add(fallback_alloc_ns, std::sync::atomic::Ordering::Relaxed);
    if orig_hit {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_HITS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACKS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn record_forof_fastnext_map_storage_default_key_decode_fallback_split(
    key_copy_ns: u64,
    jsstring_ns: u64,
    value_publish_ns: u64,
) {
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_KEY_COPY_NS
        .fetch_add(key_copy_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_JSSTRING_NS
        .fetch_add(jsstring_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_VALUE_PUBLISH_NS
        .fetch_add(value_publish_ns, std::sync::atomic::Ordering::Relaxed);
}

pub fn record_forof_fastnext_map_storage_default_key_decode_fallback_shell_split(
    pre_key_copy_ns: u64,
    post_value_publish_ns: u64,
) {
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_PRE_KEY_COPY_NS
        .fetch_add(pre_key_copy_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_POST_VALUE_PUBLISH_NS
        .fetch_add(post_value_publish_ns, std::sync::atomic::Ordering::Relaxed);
}

pub fn record_forof_fastnext_map_storage_default_key_decode_orig_absent_fastpath(accepted: bool) {
    FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_ABSENT_FASTPATH_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if accepted {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_ABSENT_FASTPATH_ACCEPTS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    } else {
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_ABSENT_FASTPATH_REJECTS
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn get_forof_fastnext_map_storage_default_key_decode_orig_absent_fastpath_totals(
) -> (u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_ABSENT_FASTPATH_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_ABSENT_FASTPATH_ACCEPTS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_ABSENT_FASTPATH_REJECTS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn get_forof_fastnext_map_storage_default_key_decode_phase_totals(
) -> (u64, u64, u64, u64, u64, u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_PHASE_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_LOOKUP_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_VALUE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_ALLOC_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_KEY_COPY_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_JSSTRING_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_VALUE_PUBLISH_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_ORIG_HITS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACKS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn get_forof_fastnext_map_storage_default_key_decode_fallback_shell_totals() -> (u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_PRE_KEY_COPY_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DEFAULT_KEY_DECODE_FALLBACK_POST_VALUE_PUBLISH_NS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_direct_carrier_output_phase(
    total_ns: u64,
    key_ns: u64,
    value_ns: u64,
    cursor_ns: u64,
) {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_PHASE_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_KEY_NS
        .fetch_add(key_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_VALUE_NS
        .fetch_add(value_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_CURSOR_NS
        .fetch_add(cursor_ns, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_forof_fastnext_map_storage_direct_carrier_output_phase_totals(
) -> (u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_PHASE_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_KEY_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_VALUE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_OUTPUT_CURSOR_NS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

pub fn record_forof_fastnext_map_storage_cursor_publication_phase(
    total_ns: u64,
    reuse_ns: u64,
    heap_ns: u64,
    desc_ns: u64,
    validate_ns: u64,
    table_ns: u64,
) {
    FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_PHASE_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_TOTAL_NS
        .fetch_add(total_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_REUSE_NS
        .fetch_add(reuse_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_HEAP_NS
        .fetch_add(heap_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_DESC_NS
        .fetch_add(desc_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_VALIDATE_NS
        .fetch_add(validate_ns, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_TABLE_NS
        .fetch_add(table_ns, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_forof_fastnext_map_storage_cursor_publication_phase_totals(
) -> (u64, u64, u64, u64, u64, u64, u64) {
    (
        FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_PHASE_CALLS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_TOTAL_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_REUSE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_HEAP_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_DESC_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_VALIDATE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
        FOROF_FASTNEXT_MAP_STORAGE_CURSOR_PUBLICATION_TABLE_NS
            .load(std::sync::atomic::Ordering::Relaxed),
    )
}

fn trace_forof_pair_helper_crossing(
    helper: &'static str,
    count: u64,
    detail: impl std::fmt::Display,
) {
    if !deopt_env_truthy("CRUFT_LEJIT_FOROF_PAIR_HELPER_CROSSING_TRACE") {
        return;
    }
    if count <= 16 || count.is_power_of_two() {
        eprintln!("[lejit-forof-pair-helper-crossing] helper={helper} calls={count} {detail}");
    }
}

pub fn set_forof_fastnext_scalar_status(status: i64) {
    FOROF_FASTNEXT_SCALAR_STATUS.store(status, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_forof_fastnext_scalar_status() -> i64 {
    FOROF_FASTNEXT_SCALAR_STATUS.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_forof_fastnext_object_status(status: i64) {
    FOROF_FASTNEXT_OBJECT_STATUS.store(status, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_forof_fastnext_object_status() -> i64 {
    FOROF_FASTNEXT_OBJECT_STATUS.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn clear_forof_fastnext_pair_payload() {
    FOROF_FASTNEXT_PAIR_PAYLOAD_STATUS.store(-1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_PAIR_KEY_HANDLE.store(-1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_PAIR_VALUE_BITS.store(0, std::sync::atomic::Ordering::Relaxed);
    clear_forof_fastnext_map_storage_payload_source_cell();
    clear_forof_fastnext_collection_cells();
    clear_forof_fastnext_cursor_index_value_cells();
}

pub fn clear_forof_fastnext_pair_payload_preserving_cursor_cells() {
    FOROF_FASTNEXT_PAIR_PAYLOAD_STATUS.store(-1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_PAIR_KEY_HANDLE.store(-1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_PAIR_VALUE_BITS.store(0, std::sync::atomic::Ordering::Relaxed);
    clear_forof_fastnext_map_storage_payload_source_cell();
    clear_forof_fastnext_collection_cells();
}

pub fn publish_forof_fastnext_pair_payload(key_handle: i64, value: f64) {
    FOROF_FASTNEXT_PAIR_KEY_HANDLE.store(key_handle, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_PAIR_VALUE_BITS.store(value.to_bits(), std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_PAIR_PAYLOAD_STATUS.store(1, std::sync::atomic::Ordering::Relaxed);
}

pub fn clear_forof_fastnext_map_storage_payload_source_cell() {
    FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_OBJECT.store(0, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_KEY_HANDLE
        .store(-1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_VALUE_BITS
        .store(0, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_STATUS
        .store(-1, std::sync::atomic::Ordering::Relaxed);
}

pub fn publish_forof_fastnext_map_storage_payload_source_cell(
    iter_object_id: u32,
    key_handle: i64,
    value: f64,
) {
    FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_OBJECT
        .store(iter_object_id, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_KEY_HANDLE
        .store(key_handle, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_VALUE_BITS
        .store(value.to_bits(), std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_STATUS.store(1, std::sync::atomic::Ordering::Release);
}

pub fn clear_forof_fastnext_collection_cells() {
    FOROF_FASTNEXT_COLLECTION_TARGET.store(-1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_COLLECTION_STORAGE.store(-1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_COLLECTION_INDEX.store(-1, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_COLLECTION_KIND.store(-1, std::sync::atomic::Ordering::Relaxed);
}

pub const FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_MAX: usize = 64;
static FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_OBJECTS: [std::sync::atomic::AtomicU32;
    FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_MAX];
static FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_PTRS: [std::sync::atomic::AtomicUsize;
    FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_MAX];
static FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_LEN: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

pub fn clear_forof_fastnext_cursor_index_value_cells() {
    FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_LEN.store(0, std::sync::atomic::Ordering::Release);
    for idx in 0..FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_MAX {
        FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_OBJECTS[idx]
            .store(0, std::sync::atomic::Ordering::Relaxed);
        FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_PTRS[idx]
            .store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn publish_forof_fastnext_cursor_index_value_cell(object_id: u32, ptr: usize) -> bool {
    if object_id == 0 || ptr == 0 {
        return false;
    }
    let len = FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_LEN
        .load(std::sync::atomic::Ordering::Acquire)
        .min(FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_MAX);
    for idx in 0..len {
        let row_object = FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_OBJECTS[idx]
            .load(std::sync::atomic::Ordering::Relaxed);
        if row_object == object_id {
            FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_PTRS[idx]
                .store(ptr, std::sync::atomic::Ordering::Release);
            return true;
        }
    }
    if len >= FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_MAX {
        return false;
    }
    FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_OBJECTS[len]
        .store(object_id, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_PTRS[len]
        .store(ptr, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_LEN.store(len + 1, std::sync::atomic::Ordering::Release);
    true
}

pub fn has_forof_fastnext_cursor_index_value_cell(object_id: u32) -> bool {
    if object_id == 0 {
        return false;
    }
    let len = FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_LEN
        .load(std::sync::atomic::Ordering::Acquire)
        .min(FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_MAX);
    for idx in 0..len {
        let row_object = FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_OBJECTS[idx]
            .load(std::sync::atomic::Ordering::Relaxed);
        if row_object == object_id {
            let ptr = FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_PTRS[idx]
                .load(std::sync::atomic::Ordering::Acquire);
            return ptr != 0;
        }
    }
    false
}

pub fn forof_fastnext_cursor_index_value_cell_ptr_for_object(object_id: u32) -> usize {
    if object_id == 0 {
        return 0;
    }
    let len = FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_LEN
        .load(std::sync::atomic::Ordering::Acquire)
        .min(FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_MAX);
    for idx in 0..len {
        let row_object = FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_OBJECTS[idx]
            .load(std::sync::atomic::Ordering::Acquire);
        if row_object == object_id {
            return FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_PTRS[idx]
                .load(std::sync::atomic::Ordering::Acquire);
        }
    }
    0
}

pub fn forof_fastnext_cursor_index_value_cell_object_base_addr() -> usize {
    FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_OBJECTS.as_ptr() as usize
}

pub fn forof_fastnext_cursor_index_value_cell_ptr_base_addr() -> usize {
    FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_PTRS.as_ptr() as usize
}

pub fn forof_fastnext_cursor_index_value_cell_len_addr() -> usize {
    &FOROF_FASTNEXT_CURSOR_INDEX_VALUE_CELL_LEN as *const std::sync::atomic::AtomicUsize as usize
}

pub fn record_forof_fastnext_map_storage_direct_cursor_store() -> u64 {
    FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CURSOR_STORE_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1
}

pub fn forof_fastnext_map_storage_direct_cursor_store_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CURSOR_STORE_COUNT as *const std::sync::atomic::AtomicU64
        as usize
}

pub fn forof_fastnext_map_storage_direct_carrier_cursor_ptr_store_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_CURSOR_PTR_STORE_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_generated_cursor_carrier_witness_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_GENERATED_CURSOR_CARRIER_WITNESS_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_post_suffix_branch_handoff_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_POST_SUFFIX_BRANCH_HANDOFF_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_post_suffix_entry_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_POST_SUFFIX_ENTRY_COUNT as *const std::sync::atomic::AtomicU64
        as usize
}

pub fn forof_fastnext_map_storage_inner_close_entry_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_INNER_CLOSE_ENTRY_COUNT as *const std::sync::atomic::AtomicU64
        as usize
}

pub fn forof_fastnext_map_storage_inner_close_continuation_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_INNER_CLOSE_CONTINUATION_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_stable_producer_generated_handoff_witness_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_STABLE_PRODUCER_GENERATED_HANDOFF_WITNESS_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_generated_pair_payload_handoff_witness_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_GENERATED_PAIR_PAYLOAD_HANDOFF_WITNESS_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_runtime_pair_payload_source_dependency_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_RUNTIME_PAIR_PAYLOAD_SOURCE_DEPENDENCY_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_generated_payload_source_carrier_witness_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_GENERATED_PAYLOAD_SOURCE_CARRIER_WITNESS_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_payload_source_cell_replacement_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_CELL_REPLACEMENT_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_generated_writeback_entry_witness_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_GENERATED_WRITEBACK_ENTRY_WITNESS_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_direct_carrier_writeback_ready_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_WRITEBACK_READY_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_direct_carrier_writeback_not_ready_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_WRITEBACK_NOT_READY_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_direct_carrier_consume_gate_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_CONSUME_GATE_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_direct_carrier_generated_status_value_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_STATUS_VALUE
        as *const std::sync::atomic::AtomicI64 as usize
}

pub fn forof_fastnext_map_storage_direct_carrier_generated_collection_target_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_COLLECTION_TARGET
        as *const std::sync::atomic::AtomicI64 as usize
}

pub fn forof_fastnext_map_storage_direct_carrier_generated_collection_storage_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_COLLECTION_STORAGE
        as *const std::sync::atomic::AtomicI64 as usize
}

pub fn forof_fastnext_map_storage_direct_carrier_generated_collection_index_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_COLLECTION_INDEX
        as *const std::sync::atomic::AtomicI64 as usize
}

pub fn forof_fastnext_map_storage_direct_carrier_generated_collection_kind_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_DIRECT_CARRIER_GENERATED_COLLECTION_KIND
        as *const std::sync::atomic::AtomicI64 as usize
}

pub fn forof_fastnext_map_storage_site408_generated_output_handoff_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_SITE408_GENERATED_OUTPUT_HANDOFF_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_site408_semantic_branch_handoff_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_SITE408_SEMANTIC_BRANCH_HANDOFF_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_site408_semantic_local_writeback_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_SITE408_SEMANTIC_LOCAL_WRITEBACK_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_keyed_source_publication_boundary_witness_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_KEYED_SOURCE_PUBLICATION_BOUNDARY_WITNESS_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_generated_keyed_source_global_cell_consumer_witness_count_addr(
) -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_GENERATED_KEYED_SOURCE_GLOBAL_CELL_CONSUMER_WITNESS_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_storage_entry_direct_key_generated_consumer_count_addr() -> usize
{
    &FOROF_FASTNEXT_MAP_STORAGE_STORAGE_ENTRY_DIRECT_KEY_GENERATED_CONSUMER_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_clean_row_generated_producer_admission_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_GENERATED_PRODUCER_ADMISSION_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_clean_row_generated_producer_body_carrier_count_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_CLEAN_ROW_GENERATED_PRODUCER_BODY_CARRIER_COUNT
        as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_site380_generated_entry_count_addr() -> usize {
    &FOROF_FASTNEXT_SITE380_GENERATED_ENTRY_COUNT as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_site408_generated_entry_count_addr() -> usize {
    &FOROF_FASTNEXT_SITE408_GENERATED_ENTRY_COUNT as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_pc0_generated_entry_count_addr() -> usize {
    &FOROF_FASTNEXT_PC0_GENERATED_ENTRY_COUNT as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_pc41_generated_entry_count_addr() -> usize {
    &FOROF_FASTNEXT_PC41_GENERATED_ENTRY_COUNT as *const std::sync::atomic::AtomicU64 as usize
}

pub fn forof_fastnext_map_storage_payload_source_object_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_OBJECT as *const _ as usize
}

pub fn forof_fastnext_map_storage_payload_source_status_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_STATUS as *const _ as usize
}

pub fn forof_fastnext_map_storage_payload_source_key_handle_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_KEY_HANDLE as *const _ as usize
}

pub fn forof_fastnext_map_storage_payload_source_value_bits_addr() -> usize {
    &FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_VALUE_BITS as *const _ as usize
}

pub fn publish_forof_fastnext_collection_cells(
    target_payload: i64,
    storage_payload: i64,
    index: i64,
    kind_code: i64,
) {
    FOROF_FASTNEXT_COLLECTION_TARGET.store(target_payload, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_COLLECTION_STORAGE.store(storage_payload, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_COLLECTION_INDEX.store(index, std::sync::atomic::Ordering::Relaxed);
    FOROF_FASTNEXT_COLLECTION_KIND.store(kind_code, std::sync::atomic::Ordering::Relaxed);
}

pub fn get_forof_fastnext_pair_payload_status() -> i64 {
    FOROF_FASTNEXT_PAIR_PAYLOAD_STATUS.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn forof_fastnext_pair_payload_status_addr() -> usize {
    &FOROF_FASTNEXT_PAIR_PAYLOAD_STATUS as *const _ as usize
}

pub fn get_forof_fastnext_pair_key_handle() -> i64 {
    FOROF_FASTNEXT_PAIR_KEY_HANDLE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn forof_fastnext_pair_key_handle_addr() -> usize {
    &FOROF_FASTNEXT_PAIR_KEY_HANDLE as *const _ as usize
}

pub fn get_forof_fastnext_pair_value() -> f64 {
    f64::from_bits(FOROF_FASTNEXT_PAIR_VALUE_BITS.load(std::sync::atomic::Ordering::Relaxed))
}

pub fn forof_fastnext_pair_value_bits_addr() -> usize {
    &FOROF_FASTNEXT_PAIR_VALUE_BITS as *const _ as usize
}

pub fn get_forof_fastnext_collection_target() -> i64 {
    FOROF_FASTNEXT_COLLECTION_TARGET.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn forof_fastnext_collection_target_addr() -> usize {
    &FOROF_FASTNEXT_COLLECTION_TARGET as *const _ as usize
}

pub fn get_forof_fastnext_collection_storage() -> i64 {
    FOROF_FASTNEXT_COLLECTION_STORAGE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn forof_fastnext_collection_storage_addr() -> usize {
    &FOROF_FASTNEXT_COLLECTION_STORAGE as *const _ as usize
}

pub fn get_forof_fastnext_collection_index() -> i64 {
    FOROF_FASTNEXT_COLLECTION_INDEX.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn forof_fastnext_collection_index_addr() -> usize {
    &FOROF_FASTNEXT_COLLECTION_INDEX as *const _ as usize
}

pub fn get_forof_fastnext_collection_kind() -> i64 {
    FOROF_FASTNEXT_COLLECTION_KIND.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn forof_fastnext_collection_kind_addr() -> usize {
    &FOROF_FASTNEXT_COLLECTION_KIND as *const _ as usize
}

pub static OBJECT_BOOL_FLAG_EXPECTED_SHAPE_BITS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
const ENTRY_THIS_BOOL_SLOT_UNPUBLISHED: u32 = u32::MAX;
pub const ENTRY_THIS_BOOL_SLOT_LANE_COUNT: usize = 5;
pub static ENTRY_THIS_BOOL_SLOT_TABLE: [std::sync::atomic::AtomicU32;
    ENTRY_THIS_BOOL_SLOT_LANE_COUNT] = [
    std::sync::atomic::AtomicU32::new(ENTRY_THIS_BOOL_SLOT_UNPUBLISHED),
    std::sync::atomic::AtomicU32::new(ENTRY_THIS_BOOL_SLOT_UNPUBLISHED),
    std::sync::atomic::AtomicU32::new(ENTRY_THIS_BOOL_SLOT_UNPUBLISHED),
    std::sync::atomic::AtomicU32::new(ENTRY_THIS_BOOL_SLOT_UNPUBLISHED),
    std::sync::atomic::AtomicU32::new(ENTRY_THIS_BOOL_SLOT_UNPUBLISHED),
];

pub fn entry_this_bool_slot_lane(name: &str) -> Option<usize> {
    match name {
        "_errored" => Some(0),
        "_loop" => Some(1),
        "_masked" => Some(2),
        "_fin" => Some(3),
        "_allowSynchronousEvents" => Some(4),
        _ => None,
    }
}

pub fn set_object_bool_flag_expected_shape_bits(bits: usize) {
    OBJECT_BOOL_FLAG_EXPECTED_SHAPE_BITS.store(bits, std::sync::atomic::Ordering::Relaxed);
}

pub fn object_bool_flag_expected_shape_bits_addr() -> usize {
    &OBJECT_BOOL_FLAG_EXPECTED_SHAPE_BITS as *const _ as usize
}

pub fn clear_entry_this_bool_slots() {
    for slot in &ENTRY_THIS_BOOL_SLOT_TABLE {
        slot.store(
            ENTRY_THIS_BOOL_SLOT_UNPUBLISHED,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
}

pub fn set_entry_this_bool_slot(lane: usize, slot: u32) {
    if lane < ENTRY_THIS_BOOL_SLOT_TABLE.len() {
        ENTRY_THIS_BOOL_SLOT_TABLE[lane].store(slot, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn entry_this_bool_slot_addr(lane: usize) -> usize {
    &ENTRY_THIS_BOOL_SLOT_TABLE[lane] as *const _ as usize
}

pub const INLINE_IC_MAX_SITES: usize = 8192;

pub static INLINE_IC_SHAPE: [std::sync::atomic::AtomicUsize; INLINE_IC_MAX_SITES] = {
    const Z: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    [Z; INLINE_IC_MAX_SITES]
};
pub static INLINE_IC_SLOT: [std::sync::atomic::AtomicU32; INLINE_IC_MAX_SITES] = {
    const Z: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    [Z; INLINE_IC_MAX_SITES]
};

pub static INLINE_IC_HEAP_BASE: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

pub fn set_inline_ic_heap_base(base: usize) {
    INLINE_IC_HEAP_BASE.store(base, std::sync::atomic::Ordering::Relaxed);
}
pub fn inline_ic_shape_base_addr() -> usize {
    INLINE_IC_SHAPE.as_ptr() as usize
}
pub fn inline_ic_slot_base_addr() -> usize {
    INLINE_IC_SLOT.as_ptr() as usize
}
pub fn inline_ic_heap_base_addr() -> usize {
    &INLINE_IC_HEAP_BASE as *const _ as usize
}

pub const POLY_INLINE_IC_MAX_SHAPES: usize = 4;
const POLY_INLINE_IC_MAX_CELLS: usize = INLINE_IC_MAX_SITES * POLY_INLINE_IC_MAX_SHAPES;
pub const POLY_INDEXED_SLOT_MAX_LEN: usize = 256;

static POLY_INLINE_IC_SHAPES: [std::sync::atomic::AtomicUsize; POLY_INLINE_IC_MAX_CELLS] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; POLY_INLINE_IC_MAX_CELLS];
static POLY_INLINE_IC_SLOTS: [std::sync::atomic::AtomicU32; POLY_INLINE_IC_MAX_CELLS] =
    [const { std::sync::atomic::AtomicU32::new(0) }; POLY_INLINE_IC_MAX_CELLS];
static POLY_INLINE_IC_COUNTS: [std::sync::atomic::AtomicU32; INLINE_IC_MAX_SITES] =
    [const { std::sync::atomic::AtomicU32::new(0) }; INLINE_IC_MAX_SITES];
static POLY_INDEXED_SLOT_LENS: [std::sync::atomic::AtomicU32; INLINE_IC_MAX_SITES] =
    [const { std::sync::atomic::AtomicU32::new(0) }; INLINE_IC_MAX_SITES];
static POLY_INDEXED_SLOT_PTRS: [std::sync::atomic::AtomicUsize; INLINE_IC_MAX_SITES] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; INLINE_IC_MAX_SITES];
static POLY_INDEXED_VALUE_LENS: [std::sync::atomic::AtomicU32; INLINE_IC_MAX_SITES] =
    [const { std::sync::atomic::AtomicU32::new(0) }; INLINE_IC_MAX_SITES];
static POLY_INDEXED_VALUE_PTRS: [std::sync::atomic::AtomicUsize; INLINE_IC_MAX_SITES] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; INLINE_IC_MAX_SITES];

static POLY_INDEXED_SLOT_PAYLOADS: std::sync::OnceLock<
    std::sync::Mutex<Vec<Box<[std::sync::atomic::AtomicU32]>>>,
> = std::sync::OnceLock::new();
static POLY_INDEXED_VALUE_PAYLOADS: std::sync::OnceLock<
    std::sync::Mutex<Vec<Box<[std::sync::atomic::AtomicU64]>>>,
> = std::sync::OnceLock::new();

pub fn poly_inline_ic_shape_base_addr() -> usize {
    POLY_INLINE_IC_SHAPES.as_ptr() as usize
}

pub fn poly_inline_ic_slot_base_addr() -> usize {
    POLY_INLINE_IC_SLOTS.as_ptr() as usize
}

pub fn poly_inline_ic_count_base_addr() -> usize {
    POLY_INLINE_IC_COUNTS.as_ptr() as usize
}

pub fn poly_indexed_slot_ptr_base_addr() -> usize {
    POLY_INDEXED_SLOT_PTRS.as_ptr() as usize
}

pub fn poly_indexed_slot_len_base_addr() -> usize {
    POLY_INDEXED_SLOT_LENS.as_ptr() as usize
}

pub fn poly_indexed_value_ptr_base_addr() -> usize {
    POLY_INDEXED_VALUE_PTRS.as_ptr() as usize
}

pub fn poly_indexed_value_len_base_addr() -> usize {
    POLY_INDEXED_VALUE_LENS.as_ptr() as usize
}

pub fn poly_inline_ic_clear(site_id: u32) {
    let site = site_id as usize;
    if site >= INLINE_IC_MAX_SITES {
        return;
    }
    POLY_INLINE_IC_COUNTS[site].store(0, std::sync::atomic::Ordering::Relaxed);
    let base = site * POLY_INLINE_IC_MAX_SHAPES;
    for lane in 0..POLY_INLINE_IC_MAX_SHAPES {
        POLY_INLINE_IC_SHAPES[base + lane].store(0, std::sync::atomic::Ordering::Relaxed);
        POLY_INLINE_IC_SLOTS[base + lane].store(0, std::sync::atomic::Ordering::Relaxed);
    }
    POLY_INDEXED_SLOT_LENS[site].store(0, std::sync::atomic::Ordering::Relaxed);
    POLY_INDEXED_VALUE_LENS[site].store(0, std::sync::atomic::Ordering::Relaxed);
    POLY_INDEXED_SLOT_PTRS[site].store(0, std::sync::atomic::Ordering::Relaxed);
    POLY_INDEXED_VALUE_PTRS[site].store(0, std::sync::atomic::Ordering::Relaxed);
}

pub fn poly_inline_ic_publish(site_id: u32, entries: &[(usize, u32)]) -> bool {
    let site = site_id as usize;
    if site >= INLINE_IC_MAX_SITES
        || entries.is_empty()
        || entries.len() > POLY_INLINE_IC_MAX_SHAPES
    {
        return false;
    }
    poly_inline_ic_clear(site_id);
    let base = site * POLY_INLINE_IC_MAX_SHAPES;
    for (lane, &(shape_bits, slot)) in entries.iter().enumerate() {
        if shape_bits == 0 {
            poly_inline_ic_clear(site_id);
            return false;
        }
        POLY_INLINE_IC_SHAPES[base + lane].store(shape_bits, std::sync::atomic::Ordering::Relaxed);
        POLY_INLINE_IC_SLOTS[base + lane].store(slot, std::sync::atomic::Ordering::Relaxed);
    }
    POLY_INLINE_IC_COUNTS[site].store(entries.len() as u32, std::sync::atomic::Ordering::Relaxed);
    true
}

pub fn poly_indexed_slots_publish(site_id: u32, slots: &[u32]) -> bool {
    let site = site_id as usize;
    if site >= INLINE_IC_MAX_SITES
        || slots.is_empty()
        || slots.len() > POLY_INDEXED_SLOT_MAX_LEN
        || slots.contains(&u32::MAX)
    {
        return false;
    }
    POLY_INDEXED_SLOT_LENS[site].store(0, std::sync::atomic::Ordering::Release);
    let payload: Box<[std::sync::atomic::AtomicU32]> = slots
        .iter()
        .copied()
        .map(std::sync::atomic::AtomicU32::new)
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let ptr = payload.as_ptr() as usize;
    POLY_INDEXED_SLOT_PTRS[site].store(ptr, std::sync::atomic::Ordering::Release);
    POLY_INDEXED_SLOT_PAYLOADS
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("poly indexed slot payload lock poisoned")
        .push(payload);
    POLY_INDEXED_SLOT_LENS[site].store(slots.len() as u32, std::sync::atomic::Ordering::Release);
    true
}

pub fn poly_indexed_values_publish(site_id: u32, values: &[f64]) -> bool {
    let site = site_id as usize;
    if site >= INLINE_IC_MAX_SITES
        || values.is_empty()
        || values.len() > POLY_INDEXED_SLOT_MAX_LEN
        || values.iter().any(|value| !value.is_finite())
    {
        return false;
    }
    POLY_INDEXED_VALUE_LENS[site].store(0, std::sync::atomic::Ordering::Release);
    let payload: Box<[std::sync::atomic::AtomicU64]> = values
        .iter()
        .map(|value| std::sync::atomic::AtomicU64::new(value.to_bits()))
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let ptr = payload.as_ptr() as usize;
    POLY_INDEXED_VALUE_PTRS[site].store(ptr, std::sync::atomic::Ordering::Release);
    POLY_INDEXED_VALUE_PAYLOADS
        .get_or_init(|| std::sync::Mutex::new(Vec::new()))
        .lock()
        .expect("poly indexed value payload lock poisoned")
        .push(payload);
    POLY_INDEXED_VALUE_LENS[site].store(values.len() as u32, std::sync::atomic::Ordering::Release);
    true
}

pub fn poly_inline_ic_fact_for_test(site_id: u32) -> Vec<(usize, u32)> {
    let site = site_id as usize;
    if site >= INLINE_IC_MAX_SITES {
        return Vec::new();
    }
    let count = POLY_INLINE_IC_COUNTS[site].load(std::sync::atomic::Ordering::Relaxed) as usize;
    let base = site * POLY_INLINE_IC_MAX_SHAPES;
    let mut out = Vec::with_capacity(count.min(POLY_INLINE_IC_MAX_SHAPES));
    for lane in 0..count.min(POLY_INLINE_IC_MAX_SHAPES) {
        out.push((
            POLY_INLINE_IC_SHAPES[base + lane].load(std::sync::atomic::Ordering::Relaxed),
            POLY_INLINE_IC_SLOTS[base + lane].load(std::sync::atomic::Ordering::Relaxed),
        ));
    }
    out
}

pub fn poly_indexed_slot_fact_for_test(site_id: u32) -> Vec<u32> {
    let site = site_id as usize;
    if site >= INLINE_IC_MAX_SITES {
        return Vec::new();
    }
    let len = POLY_INDEXED_SLOT_LENS[site].load(std::sync::atomic::Ordering::Relaxed) as usize;
    let ptr = POLY_INDEXED_SLOT_PTRS[site].load(std::sync::atomic::Ordering::Acquire);
    if ptr == 0 || len == 0 {
        return Vec::new();
    }
    let len = len.min(POLY_INDEXED_SLOT_MAX_LEN);
    let slice =
        unsafe { std::slice::from_raw_parts(ptr as *const std::sync::atomic::AtomicU32, len) };
    slice
        .iter()
        .map(|cell| cell.load(std::sync::atomic::Ordering::Relaxed))
        .collect()
}

pub fn poly_indexed_value_fact_for_test(site_id: u32) -> Vec<f64> {
    let site = site_id as usize;
    if site >= INLINE_IC_MAX_SITES {
        return Vec::new();
    }
    let len = POLY_INDEXED_VALUE_LENS[site].load(std::sync::atomic::Ordering::Relaxed) as usize;
    let ptr = POLY_INDEXED_VALUE_PTRS[site].load(std::sync::atomic::Ordering::Acquire);
    if ptr == 0 || len == 0 {
        return Vec::new();
    }
    let len = len.min(POLY_INDEXED_SLOT_MAX_LEN);
    let slice =
        unsafe { std::slice::from_raw_parts(ptr as *const std::sync::atomic::AtomicU64, len) };
    slice
        .iter()
        .map(|cell| f64::from_bits(cell.load(std::sync::atomic::Ordering::Relaxed)))
        .collect()
}

const MWOR_VALUE_PTR_MAX_PROPS: usize = 65_536;
static MWOR_VALUE_PTRS: [std::sync::atomic::AtomicUsize; MWOR_VALUE_PTR_MAX_PROPS] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; MWOR_VALUE_PTR_MAX_PROPS];

pub fn mwor_value_ptr_base_addr() -> usize {
    MWOR_VALUE_PTRS.as_ptr() as usize
}

pub fn mwor_clear_value_ptrs(prop_indices: &[u16]) {
    for &idx in prop_indices {
        MWOR_VALUE_PTRS[idx as usize].store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn mwor_set_value_ptr(prop_idx: u16, ptr: usize) {
    MWOR_VALUE_PTRS[prop_idx as usize].store(ptr, std::sync::atomic::Ordering::Relaxed);
}

pub fn mwor_value_ptr_for_test(prop_idx: u16) -> usize {
    MWOR_VALUE_PTRS[prop_idx as usize].load(std::sync::atomic::Ordering::Relaxed)
}

pub const ARIA_SHAPE_CELL_LHS_NAME: usize = 0;
pub const ARIA_SHAPE_CELL_RHS_NAME: usize = 1;
pub const ARIA_SHAPE_CELL_LHS_CONSTRAINTS: usize = 2;
pub const ARIA_SHAPE_CELL_RHS_CONSTRAINTS: usize = 3;
pub const ARIA_SHAPE_CELL_LHS_ATTRIBUTES: usize = 4;
pub const ARIA_SHAPE_CELL_RHS_ATTRIBUTES: usize = 5;
pub const ARIA_SHAPE_CELL_COUNT: usize = 6;

static ARIA_SHAPE_VALUE_CELL_PTRS: [std::sync::atomic::AtomicUsize; ARIA_SHAPE_CELL_COUNT] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; ARIA_SHAPE_CELL_COUNT];

pub fn aria_shape_value_cell_base_addr() -> usize {
    ARIA_SHAPE_VALUE_CELL_PTRS.as_ptr() as usize
}

pub fn aria_shape_value_cell_clear() {
    for cell in &ARIA_SHAPE_VALUE_CELL_PTRS {
        cell.store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn aria_shape_value_cell_set(cell: usize, ptr: usize) {
    if let Some(slot) = ARIA_SHAPE_VALUE_CELL_PTRS.get(cell) {
        slot.store(ptr, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn aria_shape_value_cell_for_test(cell: usize) -> usize {
    ARIA_SHAPE_VALUE_CELL_PTRS
        .get(cell)
        .map(|slot| slot.load(std::sync::atomic::Ordering::Relaxed))
        .unwrap_or(0)
}

static ARIA_DICTIONARY_VALUE_CELL_PTRS: [std::sync::atomic::AtomicUsize; ARIA_SHAPE_CELL_COUNT] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; ARIA_SHAPE_CELL_COUNT];

pub fn aria_dictionary_value_cell_base_addr() -> usize {
    ARIA_DICTIONARY_VALUE_CELL_PTRS.as_ptr() as usize
}

pub fn aria_dictionary_value_cell_clear() {
    for cell in &ARIA_DICTIONARY_VALUE_CELL_PTRS {
        cell.store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn aria_dictionary_value_cell_set(cell: usize, ptr: usize) {
    if let Some(slot) = ARIA_DICTIONARY_VALUE_CELL_PTRS.get(cell) {
        slot.store(ptr, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn aria_dictionary_value_cell_for_test(cell: usize) -> usize {
    ARIA_DICTIONARY_VALUE_CELL_PTRS
        .get(cell)
        .map(|slot| slot.load(std::sync::atomic::Ordering::Relaxed))
        .unwrap_or(0)
}

pub const OBJECT_FIELD_RMW_VALUE_CELL_MAX: usize = 64;
pub const OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_MAX: usize = 2048;
pub const OBJECT_FIELD_RMW_SITE_RECEIVER_SET_WAYS: usize = 8;
pub const OBJECT_FIELD_RMW_SITE_RECEIVER_SET_CACHE_MAX: usize =
    OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_MAX * OBJECT_FIELD_RMW_SITE_RECEIVER_SET_WAYS;
static OBJECT_FIELD_RMW_VALUE_CELL_OBJECTS: [std::sync::atomic::AtomicU32;
    OBJECT_FIELD_RMW_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; OBJECT_FIELD_RMW_VALUE_CELL_MAX];
static OBJECT_FIELD_RMW_VALUE_CELL_PROPS: [std::sync::atomic::AtomicU32;
    OBJECT_FIELD_RMW_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; OBJECT_FIELD_RMW_VALUE_CELL_MAX];
static OBJECT_FIELD_RMW_VALUE_CELL_PTRS: [std::sync::atomic::AtomicUsize;
    OBJECT_FIELD_RMW_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; OBJECT_FIELD_RMW_VALUE_CELL_MAX];
static OBJECT_FIELD_RMW_VALUE_CELL_LEN: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE: [std::sync::atomic::AtomicU32;
    OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_MAX];
static OBJECT_FIELD_RMW_SITE_RECEIVER_SET_OBJECTS: [std::sync::atomic::AtomicU32;
    OBJECT_FIELD_RMW_SITE_RECEIVER_SET_CACHE_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; OBJECT_FIELD_RMW_SITE_RECEIVER_SET_CACHE_MAX];
static OBJECT_FIELD_RMW_SITE_RECEIVER_SET_PROPS: [std::sync::atomic::AtomicU32;
    OBJECT_FIELD_RMW_SITE_RECEIVER_SET_CACHE_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; OBJECT_FIELD_RMW_SITE_RECEIVER_SET_CACHE_MAX];
static OBJECT_FIELD_RMW_SITE_RECEIVER_SET_ROWS: [std::sync::atomic::AtomicU32;
    OBJECT_FIELD_RMW_SITE_RECEIVER_SET_CACHE_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; OBJECT_FIELD_RMW_SITE_RECEIVER_SET_CACHE_MAX];
static OBJECT_FIELD_RMW_RAW_LOOKUP_MISS_TRACE_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static OBJECT_FIELD_RMW_DUAL_STATUS_BRANCH_TRACE_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static OBJECT_FIELD_RMW_LOOP_LOCAL_CELL_PUBLISH_TRACE_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static OBJECT_FIELD_RMW_VALUE_CELL_LOOKUP_HELPER_TRACE_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_TRACE_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static OBJECT_FIELD_RMW_SITE_RECEIVER_SET_CACHE_TRACE_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

static OBJECT_FIELD_RMW_TABLES_DIRTY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);

pub fn object_field_rmw_value_cell_clear() {
    if !OBJECT_FIELD_RMW_TABLES_DIRTY.swap(false, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    OBJECT_FIELD_RMW_VALUE_CELL_LEN.store(0, std::sync::atomic::Ordering::Release);
    for idx in 0..OBJECT_FIELD_RMW_VALUE_CELL_MAX {
        OBJECT_FIELD_RMW_VALUE_CELL_OBJECTS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        OBJECT_FIELD_RMW_VALUE_CELL_PROPS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        OBJECT_FIELD_RMW_VALUE_CELL_PTRS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
    }
    for idx in 0..OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_MAX {
        OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE[idx].store(0, std::sync::atomic::Ordering::Relaxed);
    }
    for idx in 0..OBJECT_FIELD_RMW_SITE_RECEIVER_SET_CACHE_MAX {
        OBJECT_FIELD_RMW_SITE_RECEIVER_SET_OBJECTS[idx]
            .store(0, std::sync::atomic::Ordering::Relaxed);
        OBJECT_FIELD_RMW_SITE_RECEIVER_SET_PROPS[idx]
            .store(0, std::sync::atomic::Ordering::Relaxed);
        OBJECT_FIELD_RMW_SITE_RECEIVER_SET_ROWS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn object_field_rmw_value_cell_push(object_id: u32, prop_idx: u16, ptr: usize) -> bool {
    object_field_rmw_value_cell_push_index(object_id, prop_idx, ptr).is_some()
}

pub fn object_field_rmw_value_cell_push_index(
    object_id: u32,
    prop_idx: u16,
    ptr: usize,
) -> Option<usize> {
    if object_id == 0 || ptr == 0 {
        return None;
    }
    let idx = OBJECT_FIELD_RMW_VALUE_CELL_LEN.load(std::sync::atomic::Ordering::Acquire);
    if idx >= OBJECT_FIELD_RMW_VALUE_CELL_MAX {
        return None;
    }
    OBJECT_FIELD_RMW_TABLES_DIRTY.store(true, std::sync::atomic::Ordering::Release);
    OBJECT_FIELD_RMW_VALUE_CELL_OBJECTS[idx].store(object_id, std::sync::atomic::Ordering::Relaxed);
    OBJECT_FIELD_RMW_VALUE_CELL_PROPS[idx]
        .store(prop_idx as u32, std::sync::atomic::Ordering::Relaxed);
    OBJECT_FIELD_RMW_VALUE_CELL_PTRS[idx].store(ptr, std::sync::atomic::Ordering::Relaxed);
    OBJECT_FIELD_RMW_VALUE_CELL_LEN.store(idx + 1, std::sync::atomic::Ordering::Release);
    if deopt_env_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_VALUE_CELL_PUSH_TRACE") {
        eprintln!(
            "[object-field-rmw-value-cell-push] index={idx} object={object_id} prop={prop_idx} ptr=0x{ptr:x} table_len={} execute=true next=P-LEJIT-NBODY-OBJECT-FIELD-RMW-RAW-SETPROP-STEADY-STATE-EVIDENCE-2026-09-03",
            idx + 1
        );
    }
    Some(idx)
}

pub fn object_field_rmw_value_cell_len() -> usize {
    OBJECT_FIELD_RMW_VALUE_CELL_LEN.load(std::sync::atomic::Ordering::Acquire)
}

#[no_mangle]
pub extern "C" fn jit_object_field_rmw_value_cell_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let trace = deopt_env_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_VALUE_CELL_LOOKUP_HELPER_TRACE");
    if receiver_idx <= 0 || prop_name_idx < 0 {
        if trace {
            trace_object_field_rmw_value_cell_lookup_helper(
                receiver_idx,
                prop_name_idx,
                0,
                "bad-args",
            );
        }
        return 0;
    }
    let receiver = receiver_idx as u32;
    let prop = prop_name_idx as u32;
    let len = object_field_rmw_value_cell_len().min(OBJECT_FIELD_RMW_VALUE_CELL_MAX);
    for idx in 0..len {
        let row_object =
            OBJECT_FIELD_RMW_VALUE_CELL_OBJECTS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            OBJECT_FIELD_RMW_VALUE_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_object == receiver && row_prop == prop {
            let ptr = OBJECT_FIELD_RMW_VALUE_CELL_PTRS[idx]
                .load(std::sync::atomic::Ordering::Relaxed) as i64;
            if trace {
                trace_object_field_rmw_value_cell_lookup_helper(
                    receiver_idx,
                    prop_name_idx,
                    ptr,
                    "hit",
                );
            }
            return ptr;
        }
    }
    if trace {
        trace_object_field_rmw_value_cell_lookup_helper(receiver_idx, prop_name_idx, 0, "miss");
    }
    0
}

#[no_mangle]
pub extern "C" fn jit_object_field_rmw_value_cell_site_lookup_or_publish(
    site_idx: i64,
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let trace = deopt_env_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_TRACE");
    if receiver_idx <= 0 || prop_name_idx < 0 || site_idx < 0 {
        if trace {
            trace_object_field_rmw_site_cell_index_cache(
                site_idx,
                receiver_idx,
                prop_name_idx,
                0,
                "bad-args",
            );
        }
        return 0;
    }
    let site = site_idx as usize;
    let receiver = receiver_idx as u32;
    let prop = prop_name_idx as u32;
    if site < OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_MAX {
        let cached_one_based =
            OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE[site].load(std::sync::atomic::Ordering::Acquire);
        if cached_one_based > 0 {
            let cached_idx = (cached_one_based - 1) as usize;
            if let Some(ptr) = object_field_rmw_value_cell_ptr_if_match(cached_idx, receiver, prop)
            {
                let ptr_i64 = ptr as i64;
                if trace {
                    trace_object_field_rmw_site_cell_index_cache(
                        site_idx,
                        receiver_idx,
                        prop_name_idx,
                        ptr_i64,
                        "cache-hit",
                    );
                }
                return ptr_i64;
            }
        }
    }

    let len = object_field_rmw_value_cell_len().min(OBJECT_FIELD_RMW_VALUE_CELL_MAX);
    for idx in 0..len {
        if let Some(ptr) = object_field_rmw_value_cell_ptr_if_match(idx, receiver, prop) {
            if site < OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_MAX {
                OBJECT_FIELD_RMW_TABLES_DIRTY.store(true, std::sync::atomic::Ordering::Release);
                OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE[site]
                    .store((idx + 1) as u32, std::sync::atomic::Ordering::Release);
            }
            let ptr_i64 = ptr as i64;
            if trace {
                trace_object_field_rmw_site_cell_index_cache(
                    site_idx,
                    receiver_idx,
                    prop_name_idx,
                    ptr_i64,
                    "table-hit",
                );
            }
            return ptr_i64;
        }
    }

    let published_one_based =
        if let Some(f) = ACTIVE_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_FN.with(|c| c.get()) {
            f(receiver_idx, prop_name_idx)
        } else {
            JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_MISS
        };
    if published_one_based > 0 {
        let published_idx = (published_one_based - 1) as usize;
        if site < OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_MAX {
            OBJECT_FIELD_RMW_TABLES_DIRTY.store(true, std::sync::atomic::Ordering::Release);
            OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE[site].store(
                published_one_based as u32,
                std::sync::atomic::Ordering::Release,
            );
        }
        if let Some(ptr) = object_field_rmw_value_cell_ptr_if_match(published_idx, receiver, prop) {
            let ptr_i64 = ptr as i64;
            if trace {
                trace_object_field_rmw_site_cell_index_cache(
                    site_idx,
                    receiver_idx,
                    prop_name_idx,
                    ptr_i64,
                    "published",
                );
            }
            return ptr_i64;
        }
    }
    if trace {
        trace_object_field_rmw_site_cell_index_cache(
            site_idx,
            receiver_idx,
            prop_name_idx,
            0,
            "miss",
        );
    }
    0
}

#[no_mangle]
pub extern "C" fn jit_object_field_rmw_value_cell_receiver_set_lookup_or_publish(
    site_idx: i64,
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let trace =
        deopt_env_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_RECEIVER_SET_CELL_INDEX_CACHE_TRACE");
    if receiver_idx <= 0 || prop_name_idx < 0 || site_idx < 0 {
        if trace {
            trace_object_field_rmw_receiver_set_cell_index_cache(
                site_idx,
                receiver_idx,
                prop_name_idx,
                0,
                "bad-args",
            );
        }
        return 0;
    }
    let site = site_idx as usize;
    let receiver = receiver_idx as u32;
    let prop = prop_name_idx as u32;
    if site < OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_MAX {
        let base = site * OBJECT_FIELD_RMW_SITE_RECEIVER_SET_WAYS;
        for way in 0..OBJECT_FIELD_RMW_SITE_RECEIVER_SET_WAYS {
            let slot = base + way;
            let cached_receiver = OBJECT_FIELD_RMW_SITE_RECEIVER_SET_OBJECTS[slot]
                .load(std::sync::atomic::Ordering::Acquire);
            let cached_prop = OBJECT_FIELD_RMW_SITE_RECEIVER_SET_PROPS[slot]
                .load(std::sync::atomic::Ordering::Acquire);
            if cached_receiver == receiver && cached_prop == prop {
                let cached_one_based = OBJECT_FIELD_RMW_SITE_RECEIVER_SET_ROWS[slot]
                    .load(std::sync::atomic::Ordering::Acquire);
                if cached_one_based > 0 {
                    let cached_idx = (cached_one_based - 1) as usize;
                    if let Some(ptr) =
                        object_field_rmw_value_cell_ptr_if_match(cached_idx, receiver, prop)
                    {
                        let ptr_i64 = ptr as i64;
                        if trace {
                            trace_object_field_rmw_receiver_set_cell_index_cache(
                                site_idx,
                                receiver_idx,
                                prop_name_idx,
                                ptr_i64,
                                "receiver-hit",
                            );
                        }
                        return ptr_i64;
                    }
                }
            }
        }
    }

    if let Some((row_idx, ptr)) = object_field_rmw_value_cell_row_and_ptr(receiver, prop) {
        object_field_rmw_receiver_set_cell_index_cache_store(site, receiver, prop, row_idx);
        let ptr_i64 = ptr as i64;
        if trace {
            trace_object_field_rmw_receiver_set_cell_index_cache(
                site_idx,
                receiver_idx,
                prop_name_idx,
                ptr_i64,
                "table-hit",
            );
        }
        return ptr_i64;
    }

    let published_one_based =
        if let Some(f) = ACTIVE_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_FN.with(|c| c.get()) {
            f(receiver_idx, prop_name_idx)
        } else {
            JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_MISS
        };
    if published_one_based > 0 {
        let published_idx = (published_one_based - 1) as usize;
        object_field_rmw_receiver_set_cell_index_cache_store(site, receiver, prop, published_idx);
        if let Some(ptr) = object_field_rmw_value_cell_ptr_if_match(published_idx, receiver, prop) {
            let ptr_i64 = ptr as i64;
            if trace {
                trace_object_field_rmw_receiver_set_cell_index_cache(
                    site_idx,
                    receiver_idx,
                    prop_name_idx,
                    ptr_i64,
                    "published",
                );
            }
            return ptr_i64;
        }
    }
    if trace {
        trace_object_field_rmw_receiver_set_cell_index_cache(
            site_idx,
            receiver_idx,
            prop_name_idx,
            0,
            "miss",
        );
    }
    0
}

fn object_field_rmw_value_cell_row_and_ptr(receiver: u32, prop: u32) -> Option<(usize, usize)> {
    let len = object_field_rmw_value_cell_len().min(OBJECT_FIELD_RMW_VALUE_CELL_MAX);
    for idx in 0..len {
        if let Some(ptr) = object_field_rmw_value_cell_ptr_if_match(idx, receiver, prop) {
            return Some((idx, ptr));
        }
    }
    None
}

fn object_field_rmw_receiver_set_cell_index_cache_store(
    site: usize,
    receiver: u32,
    prop: u32,
    row_idx: usize,
) {
    if site >= OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_MAX
        || row_idx >= OBJECT_FIELD_RMW_VALUE_CELL_MAX
    {
        return;
    }
    let base = site * OBJECT_FIELD_RMW_SITE_RECEIVER_SET_WAYS;
    let mut chosen_slot = base + ((receiver as usize) % OBJECT_FIELD_RMW_SITE_RECEIVER_SET_WAYS);
    for way in 0..OBJECT_FIELD_RMW_SITE_RECEIVER_SET_WAYS {
        let slot = base + way;
        let existing_receiver = OBJECT_FIELD_RMW_SITE_RECEIVER_SET_OBJECTS[slot]
            .load(std::sync::atomic::Ordering::Acquire);
        if existing_receiver == 0 || existing_receiver == receiver {
            chosen_slot = slot;
            break;
        }
    }
    OBJECT_FIELD_RMW_TABLES_DIRTY.store(true, std::sync::atomic::Ordering::Release);
    OBJECT_FIELD_RMW_SITE_RECEIVER_SET_OBJECTS[chosen_slot]
        .store(receiver, std::sync::atomic::Ordering::Release);
    OBJECT_FIELD_RMW_SITE_RECEIVER_SET_PROPS[chosen_slot]
        .store(prop, std::sync::atomic::Ordering::Release);
    OBJECT_FIELD_RMW_SITE_RECEIVER_SET_ROWS[chosen_slot]
        .store((row_idx + 1) as u32, std::sync::atomic::Ordering::Release);
}

fn object_field_rmw_value_cell_ptr_if_match(idx: usize, receiver: u32, prop: u32) -> Option<usize> {
    if idx >= object_field_rmw_value_cell_len().min(OBJECT_FIELD_RMW_VALUE_CELL_MAX) {
        return None;
    }
    let row_object =
        OBJECT_FIELD_RMW_VALUE_CELL_OBJECTS[idx].load(std::sync::atomic::Ordering::Relaxed);
    let row_prop =
        OBJECT_FIELD_RMW_VALUE_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
    if row_object != receiver || row_prop != prop {
        return None;
    }
    let ptr = OBJECT_FIELD_RMW_VALUE_CELL_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed);
    (ptr != 0).then_some(ptr)
}

fn trace_object_field_rmw_site_cell_index_cache(
    site_idx: i64,
    receiver_idx: i64,
    prop_name_idx: i64,
    ptr: i64,
    status: &str,
) {
    let n = OBJECT_FIELD_RMW_SITE_CELL_INDEX_CACHE_TRACE_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if n <= 32 || n % 1_000_000 == 0 {
        eprintln!(
            "[object-field-rmw-site-cell-index-cache] count={n} site={} receiver={} prop={} status={} ptr=0x{:x} table_len={} execute=true next=P-LEJIT-NBODY-OBJECT-FIELD-RMW-GENERATED-SITE-CELL-INDEX-CACHE-STEADY-STATE-2026-09-03",
            site_idx,
            receiver_idx,
            prop_name_idx,
            status,
            ptr,
            object_field_rmw_value_cell_len()
        );
    }
}

fn trace_object_field_rmw_receiver_set_cell_index_cache(
    site_idx: i64,
    receiver_idx: i64,
    prop_name_idx: i64,
    ptr: i64,
    status: &str,
) {
    let n = OBJECT_FIELD_RMW_SITE_RECEIVER_SET_CACHE_TRACE_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if n <= 64 || n % 1_000_000 == 0 {
        eprintln!(
            "[object-field-rmw-receiver-set-cell-index-cache] count={n} site={} receiver={} prop={} status={} ptr=0x{:x} table_len={} execute=true next=P-LEJIT-NBODY-OBJECT-FIELD-RMW-GENERATED-RECEIVER-SET-CACHE-STEADY-STATE-2026-09-03",
            site_idx,
            receiver_idx,
            prop_name_idx,
            status,
            ptr,
            object_field_rmw_value_cell_len()
        );
    }
}

fn trace_object_field_rmw_value_cell_lookup_helper(
    receiver_idx: i64,
    prop_name_idx: i64,
    ptr: i64,
    status: &str,
) {
    let n = OBJECT_FIELD_RMW_VALUE_CELL_LOOKUP_HELPER_TRACE_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if n <= 32 || n % 1_000_000 == 0 {
        eprintln!(
            "[object-field-rmw-value-cell-lookup-helper] count={n} receiver={} prop={} status={} ptr=0x{:x} table_len={} execute=true next=P-LEJIT-NBODY-OBJECT-FIELD-RMW-RAW-SETPROP-DIRECT-CELL-INDEX-2026-09-03",
            receiver_idx,
            prop_name_idx,
            status,
            ptr,
            object_field_rmw_value_cell_len()
        );
    }
}

#[no_mangle]
pub extern "C" fn jit_object_field_rmw_dual_status_branch_trace(
    site_idx: i64,
    receiver_idx: i64,
    prop_name_idx: i64,
) {
    if !deopt_env_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_DUAL_STATUS_BRANCH_TRACE") {
        return;
    }
    let n = OBJECT_FIELD_RMW_DUAL_STATUS_BRANCH_TRACE_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if n <= 32 || n % 1_000_000 == 0 {
        if prop_name_idx == -1 {
            let result = f64::from_bits(receiver_idx as u64);
            eprintln!(
                "[object-field-rmw-numeric-result] count={n} pc={site_idx} result={result:?} execute=true next=identify-first-invalid-generated-numeric-result"
            );
            return;
        }
        eprintln!(
            "[object-field-rmw-dual-status-branch] count={n} site={site_idx} receiver={receiver_idx} prop={prop_name_idx} execute=true next=observe-raw-store-or-prewrite-deopt"
        );
    }
}

#[no_mangle]
pub extern "C" fn jit_object_field_rmw_raw_lookup_miss_trace(
    receiver_idx: i64,
    prop_name_idx: i64,
) {
    if !deopt_env_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_RAW_LOOKUP_MISS_TRACE") {
        return;
    }
    let n = OBJECT_FIELD_RMW_RAW_LOOKUP_MISS_TRACE_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if n <= 32 || n % 1_000_000 == 0 {
        let table_len = object_field_rmw_value_cell_len();
        eprintln!(
            "[object-field-rmw-raw-lookup-miss] count={n} receiver={} prop={} table_len={table_len} execute=false next=P-LEJIT-NBODY-OBJECT-FIELD-RMW-LOOP-LOCAL-CELL-PUBLISHER-2026-09-03",
            receiver_idx, prop_name_idx
        );
    }
}

#[no_mangle]
pub extern "C" fn jit_object_field_rmw_value_cell_publish(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let status = if let Some(f) = ACTIVE_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx)
    } else {
        JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_MISS
    };
    if deopt_env_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_LOOP_LOCAL_CELL_PUBLISH_TRACE") {
        let n = OBJECT_FIELD_RMW_LOOP_LOCAL_CELL_PUBLISH_TRACE_COUNT
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        if n <= 32 || n % 1_000_000 == 0 {
            eprintln!(
                "[object-field-rmw-loop-local-cell-publish] count={n} receiver={} prop={} status={} table_len={} execute=true next=P-LEJIT-NBODY-OBJECT-FIELD-RMW-RAW-SETPROP-STEADY-STATE-EVIDENCE-2026-09-03",
                receiver_idx,
                prop_name_idx,
                status,
                object_field_rmw_value_cell_len()
            );
        }
    }
    status
}

#[no_mangle]
pub extern "C" fn jit_object_field_rmw_value_cell_publish_index(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let one_based_index =
        if let Some(f) = ACTIVE_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_FN.with(|c| c.get()) {
            f(receiver_idx, prop_name_idx)
        } else {
            JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_MISS
        };
    if deopt_env_truthy("CRUFT_LEJIT_OBJECT_FIELD_RMW_LOOP_LOCAL_CELL_PUBLISH_INDEX_TRACE") {
        let n = OBJECT_FIELD_RMW_LOOP_LOCAL_CELL_PUBLISH_TRACE_COUNT
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1;
        if n <= 32 || n % 1_000_000 == 0 {
            eprintln!(
                "[object-field-rmw-loop-local-cell-publish-index] count={n} receiver={} prop={} one_based_index={} table_len={} execute=true next=P-LEJIT-NBODY-OBJECT-FIELD-RMW-GENERATED-SITE-CELL-INDEX-CACHE-2026-09-03",
                receiver_idx,
                prop_name_idx,
                one_based_index,
                object_field_rmw_value_cell_len()
            );
        }
    }
    one_based_index
}

pub fn object_field_rmw_value_cell_object_base_addr() -> usize {
    OBJECT_FIELD_RMW_VALUE_CELL_OBJECTS.as_ptr() as usize
}

pub fn object_field_rmw_value_cell_prop_base_addr() -> usize {
    OBJECT_FIELD_RMW_VALUE_CELL_PROPS.as_ptr() as usize
}

pub fn object_field_rmw_value_cell_ptr_base_addr() -> usize {
    OBJECT_FIELD_RMW_VALUE_CELL_PTRS.as_ptr() as usize
}

pub fn object_field_rmw_value_cell_len_addr() -> usize {
    &OBJECT_FIELD_RMW_VALUE_CELL_LEN as *const std::sync::atomic::AtomicUsize as usize
}

pub fn object_field_rmw_site_receiver_set_object_base_addr() -> usize {
    OBJECT_FIELD_RMW_SITE_RECEIVER_SET_OBJECTS.as_ptr() as usize
}

pub fn object_field_rmw_site_receiver_set_prop_base_addr() -> usize {
    OBJECT_FIELD_RMW_SITE_RECEIVER_SET_PROPS.as_ptr() as usize
}

pub fn object_field_rmw_site_receiver_set_row_base_addr() -> usize {
    OBJECT_FIELD_RMW_SITE_RECEIVER_SET_ROWS.as_ptr() as usize
}

pub fn object_field_rmw_value_cell_entry_for_test(idx: usize) -> Option<(u32, u16, usize)> {
    if idx >= object_field_rmw_value_cell_len() || idx >= OBJECT_FIELD_RMW_VALUE_CELL_MAX {
        return None;
    }
    Some((
        OBJECT_FIELD_RMW_VALUE_CELL_OBJECTS[idx].load(std::sync::atomic::Ordering::Relaxed),
        OBJECT_FIELD_RMW_VALUE_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed) as u16,
        OBJECT_FIELD_RMW_VALUE_CELL_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed),
    ))
}

pub const METHOD0_NUMRET_STABLE_ENTRY_CELL_MAX: usize = 64;
static METHOD0_NUMRET_STABLE_ENTRY_CELL_RECEIVERS: [std::sync::atomic::AtomicU32;
    METHOD0_NUMRET_STABLE_ENTRY_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; METHOD0_NUMRET_STABLE_ENTRY_CELL_MAX];
static METHOD0_NUMRET_STABLE_ENTRY_CELL_PROPS: [std::sync::atomic::AtomicU32;
    METHOD0_NUMRET_STABLE_ENTRY_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; METHOD0_NUMRET_STABLE_ENTRY_CELL_MAX];
static METHOD0_NUMRET_STABLE_ENTRY_CELL_PTRS: [std::sync::atomic::AtomicUsize;
    METHOD0_NUMRET_STABLE_ENTRY_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; METHOD0_NUMRET_STABLE_ENTRY_CELL_MAX];
static METHOD0_NUMRET_STABLE_ENTRY_CELL_LEN: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static METHOD0_NUMRET_STABLE_ENTRY_CELL_TRACE_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub fn method0_numret_stable_entry_cell_clear() {
    METHOD0_NUMRET_STABLE_ENTRY_CELL_LEN.store(0, std::sync::atomic::Ordering::Release);
    for idx in 0..METHOD0_NUMRET_STABLE_ENTRY_CELL_MAX {
        METHOD0_NUMRET_STABLE_ENTRY_CELL_RECEIVERS[idx]
            .store(0, std::sync::atomic::Ordering::Relaxed);
        METHOD0_NUMRET_STABLE_ENTRY_CELL_PROPS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        METHOD0_NUMRET_STABLE_ENTRY_CELL_PTRS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn method0_numret_stable_entry_cell_push(
    receiver_id: u32,
    prop_idx: u16,
    entry_ptr: usize,
) -> Option<usize> {
    if receiver_id == 0 || entry_ptr == 0 {
        return None;
    }
    let idx = METHOD0_NUMRET_STABLE_ENTRY_CELL_LEN.load(std::sync::atomic::Ordering::Acquire);
    if idx >= METHOD0_NUMRET_STABLE_ENTRY_CELL_MAX {
        return None;
    }
    METHOD0_NUMRET_STABLE_ENTRY_CELL_RECEIVERS[idx]
        .store(receiver_id, std::sync::atomic::Ordering::Relaxed);
    METHOD0_NUMRET_STABLE_ENTRY_CELL_PROPS[idx]
        .store(prop_idx as u32, std::sync::atomic::Ordering::Relaxed);
    METHOD0_NUMRET_STABLE_ENTRY_CELL_PTRS[idx]
        .store(entry_ptr, std::sync::atomic::Ordering::Relaxed);
    METHOD0_NUMRET_STABLE_ENTRY_CELL_LEN.store(idx + 1, std::sync::atomic::Ordering::Release);
    Some(idx)
}

pub fn method0_numret_stable_entry_cell_len() -> usize {
    METHOD0_NUMRET_STABLE_ENTRY_CELL_LEN.load(std::sync::atomic::Ordering::Acquire)
}

pub fn method0_numret_stable_entry_cell_lookup(receiver_id: u32, prop_idx: u16) -> Option<usize> {
    let len = method0_numret_stable_entry_cell_len().min(METHOD0_NUMRET_STABLE_ENTRY_CELL_MAX);
    for idx in 0..len {
        let row_receiver = METHOD0_NUMRET_STABLE_ENTRY_CELL_RECEIVERS[idx]
            .load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            METHOD0_NUMRET_STABLE_ENTRY_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_receiver == receiver_id && row_prop == prop_idx as u32 {
            let ptr = METHOD0_NUMRET_STABLE_ENTRY_CELL_PTRS[idx]
                .load(std::sync::atomic::Ordering::Relaxed);
            if ptr != 0 {
                return Some(ptr);
            }
        }
    }
    None
}

#[no_mangle]
pub extern "C" fn jit_method0_numret_stable_entry_cell_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let trace = deopt_env_truthy("CRUFT_LEJIT_METHOD0_NUMRET_STABLE_ENTRY_CELL_TRACE");
    if receiver_idx <= 0 || prop_name_idx < 0 {
        if trace {
            trace_method0_numret_stable_entry_cell(receiver_idx, prop_name_idx, 0, "bad-args");
        }
        return 0;
    }
    let ptr = method0_numret_stable_entry_cell_lookup(receiver_idx as u32, prop_name_idx as u16)
        .unwrap_or(0);
    if trace {
        trace_method0_numret_stable_entry_cell(
            receiver_idx,
            prop_name_idx,
            ptr as i64,
            if ptr == 0 { "miss" } else { "hit" },
        );
    }
    ptr as i64
}

fn trace_method0_numret_stable_entry_cell(
    receiver_idx: i64,
    prop_name_idx: i64,
    ptr: i64,
    status: &str,
) {
    let n = METHOD0_NUMRET_STABLE_ENTRY_CELL_TRACE_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if n <= 32 || n % 100_000 == 0 {
        eprintln!(
            "[method0-numret-stable-entry-cell] count={n} receiver={} prop={} status={} ptr=0x{:x} table_len={} execute=true next=P-LEJIT-V8-WEBTOOLING-ACORN-METHOD0-NUMRET-GUARD-TABLE-AND-GENERATED-CONSUMER-2026-09-12",
            receiver_idx,
            prop_name_idx,
            status,
            ptr,
            method0_numret_stable_entry_cell_len()
        );
    }
}

pub fn method0_numret_stable_entry_cell_receiver_base_addr() -> usize {
    METHOD0_NUMRET_STABLE_ENTRY_CELL_RECEIVERS.as_ptr() as usize
}

pub fn method0_numret_stable_entry_cell_prop_base_addr() -> usize {
    METHOD0_NUMRET_STABLE_ENTRY_CELL_PROPS.as_ptr() as usize
}

pub fn method0_numret_stable_entry_cell_ptr_base_addr() -> usize {
    METHOD0_NUMRET_STABLE_ENTRY_CELL_PTRS.as_ptr() as usize
}

pub fn method0_numret_stable_entry_cell_len_addr() -> usize {
    &METHOD0_NUMRET_STABLE_ENTRY_CELL_LEN as *const std::sync::atomic::AtomicUsize as usize
}

pub fn method0_numret_stable_entry_cell_entry_for_test(idx: usize) -> Option<(u32, u16, usize)> {
    if idx >= method0_numret_stable_entry_cell_len() || idx >= METHOD0_NUMRET_STABLE_ENTRY_CELL_MAX
    {
        return None;
    }
    Some((
        METHOD0_NUMRET_STABLE_ENTRY_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed),
        METHOD0_NUMRET_STABLE_ENTRY_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed)
            as u16,
        METHOD0_NUMRET_STABLE_ENTRY_CELL_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed),
    ))
}

pub const METHOD1_VOID_STABLE_ENTRY_CELL_MAX: usize = 64;
static METHOD1_VOID_STABLE_ENTRY_CELL_RECEIVERS: [std::sync::atomic::AtomicU32;
    METHOD1_VOID_STABLE_ENTRY_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; METHOD1_VOID_STABLE_ENTRY_CELL_MAX];
static METHOD1_VOID_STABLE_ENTRY_CELL_PROPS: [std::sync::atomic::AtomicU32;
    METHOD1_VOID_STABLE_ENTRY_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; METHOD1_VOID_STABLE_ENTRY_CELL_MAX];
static METHOD1_VOID_STABLE_ENTRY_CELL_PTRS: [std::sync::atomic::AtomicUsize;
    METHOD1_VOID_STABLE_ENTRY_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; METHOD1_VOID_STABLE_ENTRY_CELL_MAX];
static METHOD1_VOID_STABLE_ENTRY_CELL_LEN: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static METHOD1_VOID_STABLE_ENTRY_CELL_TRACE_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub fn method1_void_stable_entry_cell_clear() {
    METHOD1_VOID_STABLE_ENTRY_CELL_LEN.store(0, std::sync::atomic::Ordering::Release);
    for idx in 0..METHOD1_VOID_STABLE_ENTRY_CELL_MAX {
        METHOD1_VOID_STABLE_ENTRY_CELL_RECEIVERS[idx]
            .store(0, std::sync::atomic::Ordering::Relaxed);
        METHOD1_VOID_STABLE_ENTRY_CELL_PROPS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        METHOD1_VOID_STABLE_ENTRY_CELL_PTRS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn method1_void_stable_entry_cell_push(
    receiver_id: u32,
    prop_idx: u16,
    entry_ptr: usize,
) -> Option<usize> {
    if receiver_id == 0 || entry_ptr == 0 {
        return None;
    }
    let len = method1_void_stable_entry_cell_len().min(METHOD1_VOID_STABLE_ENTRY_CELL_MAX);
    for idx in 0..len {
        let row_receiver = METHOD1_VOID_STABLE_ENTRY_CELL_RECEIVERS[idx]
            .load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            METHOD1_VOID_STABLE_ENTRY_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_receiver == receiver_id && row_prop == prop_idx as u32 {
            METHOD1_VOID_STABLE_ENTRY_CELL_PTRS[idx]
                .store(entry_ptr, std::sync::atomic::Ordering::Release);
            return Some(idx);
        }
    }
    let idx = METHOD1_VOID_STABLE_ENTRY_CELL_LEN.load(std::sync::atomic::Ordering::Acquire);
    if idx >= METHOD1_VOID_STABLE_ENTRY_CELL_MAX {
        return None;
    }
    METHOD1_VOID_STABLE_ENTRY_CELL_RECEIVERS[idx]
        .store(receiver_id, std::sync::atomic::Ordering::Relaxed);
    METHOD1_VOID_STABLE_ENTRY_CELL_PROPS[idx]
        .store(prop_idx as u32, std::sync::atomic::Ordering::Relaxed);
    METHOD1_VOID_STABLE_ENTRY_CELL_PTRS[idx].store(entry_ptr, std::sync::atomic::Ordering::Relaxed);
    METHOD1_VOID_STABLE_ENTRY_CELL_LEN.store(idx + 1, std::sync::atomic::Ordering::Release);
    Some(idx)
}

pub fn method1_void_stable_entry_cell_len() -> usize {
    METHOD1_VOID_STABLE_ENTRY_CELL_LEN.load(std::sync::atomic::Ordering::Acquire)
}

pub fn method1_void_stable_entry_cell_lookup(receiver_id: u32, prop_idx: u16) -> Option<usize> {
    let len = method1_void_stable_entry_cell_len().min(METHOD1_VOID_STABLE_ENTRY_CELL_MAX);
    for idx in 0..len {
        let row_receiver = METHOD1_VOID_STABLE_ENTRY_CELL_RECEIVERS[idx]
            .load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            METHOD1_VOID_STABLE_ENTRY_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_receiver == receiver_id && row_prop == prop_idx as u32 {
            let ptr =
                METHOD1_VOID_STABLE_ENTRY_CELL_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed);
            if ptr != 0 {
                return Some(ptr);
            }
        }
    }
    None
}

#[no_mangle]
pub extern "C" fn jit_method1_void_stable_entry_cell_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let trace = deopt_env_truthy("CRUFT_LEJIT_METHOD1_VOID_STABLE_ENTRY_CELL_TRACE");
    if receiver_idx <= 0 || prop_name_idx < 0 {
        if trace {
            trace_method1_void_stable_entry_cell(receiver_idx, prop_name_idx, 0, "bad-args");
        }
        return 0;
    }
    let ptr = method1_void_stable_entry_cell_lookup(receiver_idx as u32, prop_name_idx as u16)
        .unwrap_or(0);
    if trace {
        trace_method1_void_stable_entry_cell(
            receiver_idx,
            prop_name_idx,
            ptr as i64,
            if ptr == 0 { "miss" } else { "hit" },
        );
    }
    ptr as i64
}

fn trace_method1_void_stable_entry_cell(
    receiver_idx: i64,
    prop_name_idx: i64,
    ptr: i64,
    status: &str,
) {
    let n = METHOD1_VOID_STABLE_ENTRY_CELL_TRACE_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if n <= 32 || n % 100_000 == 0 {
        eprintln!(
            "[method1-void-stable-entry-cell] count={n} receiver={} prop={} status={} ptr=0x{:x} table_len={} execute=true next=P-LEJIT-V8-WEBTOOLING-ACORN-SITE564-METHOD1-VOID-TRAMPOLINE-HELPER-ELISION-2026-09-14",
            receiver_idx,
            prop_name_idx,
            status,
            ptr,
            method1_void_stable_entry_cell_len()
        );
    }
}

pub fn method1_void_stable_entry_cell_entry_for_test(idx: usize) -> Option<(u32, u16, usize)> {
    if idx >= method1_void_stable_entry_cell_len() || idx >= METHOD1_VOID_STABLE_ENTRY_CELL_MAX {
        return None;
    }
    Some((
        METHOD1_VOID_STABLE_ENTRY_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed),
        METHOD1_VOID_STABLE_ENTRY_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed) as u16,
        METHOD1_VOID_STABLE_ENTRY_CELL_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed),
    ))
}

pub const GETPROP_STRING_VALUE_CELL_MAX: usize = 64;
static GETPROP_STRING_VALUE_CELL_PROTOS: [std::sync::atomic::AtomicUsize;
    GETPROP_STRING_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; GETPROP_STRING_VALUE_CELL_MAX];
static GETPROP_STRING_VALUE_CELL_RECEIVERS: [std::sync::atomic::AtomicU32;
    GETPROP_STRING_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_STRING_VALUE_CELL_MAX];
static GETPROP_STRING_VALUE_CELL_PROPS: [std::sync::atomic::AtomicU32;
    GETPROP_STRING_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_STRING_VALUE_CELL_MAX];
static GETPROP_STRING_VALUE_CELL_PTRS: [std::sync::atomic::AtomicUsize;
    GETPROP_STRING_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; GETPROP_STRING_VALUE_CELL_MAX];
static GETPROP_STRING_VALUE_CELL_LEN: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

pub fn getprop_string_value_cell_clear() {
    GETPROP_STRING_VALUE_CELL_LEN.store(0, std::sync::atomic::Ordering::Release);
    for idx in 0..GETPROP_STRING_VALUE_CELL_MAX {
        GETPROP_STRING_VALUE_CELL_PROTOS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_STRING_VALUE_CELL_RECEIVERS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_STRING_VALUE_CELL_PROPS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_STRING_VALUE_CELL_PTRS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn getprop_string_value_cell_push(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
    value_ptr: usize,
) -> Option<usize> {
    if proto_ptr == 0 || receiver_id == 0 || value_ptr == 0 {
        return None;
    }
    let len = getprop_string_value_cell_len().min(GETPROP_STRING_VALUE_CELL_MAX);
    for idx in 0..len {
        let row_proto =
            GETPROP_STRING_VALUE_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_receiver =
            GETPROP_STRING_VALUE_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            GETPROP_STRING_VALUE_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_proto == proto_ptr && row_receiver == receiver_id && row_prop == prop_idx as u32 {
            GETPROP_STRING_VALUE_CELL_PTRS[idx]
                .store(value_ptr, std::sync::atomic::Ordering::Release);
            return Some(idx);
        }
    }
    let idx = GETPROP_STRING_VALUE_CELL_LEN.load(std::sync::atomic::Ordering::Acquire);
    if idx >= GETPROP_STRING_VALUE_CELL_MAX {
        return None;
    }
    GETPROP_STRING_VALUE_CELL_PROTOS[idx].store(proto_ptr, std::sync::atomic::Ordering::Relaxed);
    GETPROP_STRING_VALUE_CELL_RECEIVERS[idx]
        .store(receiver_id, std::sync::atomic::Ordering::Relaxed);
    GETPROP_STRING_VALUE_CELL_PROPS[idx]
        .store(prop_idx as u32, std::sync::atomic::Ordering::Relaxed);
    GETPROP_STRING_VALUE_CELL_PTRS[idx].store(value_ptr, std::sync::atomic::Ordering::Relaxed);
    GETPROP_STRING_VALUE_CELL_LEN.store(idx + 1, std::sync::atomic::Ordering::Release);
    Some(idx)
}

pub fn getprop_string_value_cell_len() -> usize {
    GETPROP_STRING_VALUE_CELL_LEN.load(std::sync::atomic::Ordering::Acquire)
}

pub fn getprop_string_value_cell_lookup(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
) -> Option<usize> {
    if proto_ptr == 0 {
        return None;
    }
    let len = getprop_string_value_cell_len().min(GETPROP_STRING_VALUE_CELL_MAX);
    for idx in 0..len {
        let row_proto =
            GETPROP_STRING_VALUE_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_receiver =
            GETPROP_STRING_VALUE_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            GETPROP_STRING_VALUE_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_proto == proto_ptr && row_receiver == receiver_id && row_prop == prop_idx as u32 {
            let ptr =
                GETPROP_STRING_VALUE_CELL_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed);
            if ptr != 0 {
                return Some(ptr);
            }
        }
    }
    None
}

#[no_mangle]
pub extern "C" fn jit_getprop_string_value_cell_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    if receiver_idx <= 0 || prop_name_idx < 0 {
        return 0;
    }
    getprop_string_value_cell_lookup(
        get_current_proto(),
        receiver_idx as u32,
        prop_name_idx as u16,
    )
    .map(|ptr| ptr as i64)
    .unwrap_or(0)
}

pub fn getprop_string_value_cell_entry_for_test(idx: usize) -> Option<(usize, u32, u16, usize)> {
    if idx >= getprop_string_value_cell_len() || idx >= GETPROP_STRING_VALUE_CELL_MAX {
        return None;
    }
    Some((
        GETPROP_STRING_VALUE_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_STRING_VALUE_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_STRING_VALUE_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed) as u16,
        GETPROP_STRING_VALUE_CELL_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed),
    ))
}

pub const GETPROP_PLAIN_VALUE_CELL_MAX: usize = 64;
static GETPROP_PLAIN_VALUE_CELL_PROTOS: [std::sync::atomic::AtomicUsize;
    GETPROP_PLAIN_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; GETPROP_PLAIN_VALUE_CELL_MAX];
static GETPROP_PLAIN_VALUE_CELL_RECEIVERS: [std::sync::atomic::AtomicU32;
    GETPROP_PLAIN_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_PLAIN_VALUE_CELL_MAX];
static GETPROP_PLAIN_VALUE_CELL_PROPS: [std::sync::atomic::AtomicU32;
    GETPROP_PLAIN_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_PLAIN_VALUE_CELL_MAX];
static GETPROP_PLAIN_VALUE_CELL_PTRS: [std::sync::atomic::AtomicUsize;
    GETPROP_PLAIN_VALUE_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; GETPROP_PLAIN_VALUE_CELL_MAX];
static GETPROP_PLAIN_VALUE_CELL_LEN: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

pub fn getprop_plain_value_cell_clear() {
    GETPROP_PLAIN_VALUE_CELL_LEN.store(0, std::sync::atomic::Ordering::Release);
    for idx in 0..GETPROP_PLAIN_VALUE_CELL_MAX {
        GETPROP_PLAIN_VALUE_CELL_PROTOS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_PLAIN_VALUE_CELL_RECEIVERS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_PLAIN_VALUE_CELL_PROPS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_PLAIN_VALUE_CELL_PTRS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn getprop_plain_value_cell_push(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
    value_ptr: usize,
) -> Option<usize> {
    if proto_ptr == 0 || receiver_id == 0 || value_ptr == 0 {
        return None;
    }
    let len = getprop_plain_value_cell_len().min(GETPROP_PLAIN_VALUE_CELL_MAX);
    for idx in 0..len {
        let row_proto =
            GETPROP_PLAIN_VALUE_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_receiver =
            GETPROP_PLAIN_VALUE_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            GETPROP_PLAIN_VALUE_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_proto == proto_ptr && row_receiver == receiver_id && row_prop == prop_idx as u32 {
            GETPROP_PLAIN_VALUE_CELL_PTRS[idx]
                .store(value_ptr, std::sync::atomic::Ordering::Release);
            return Some(idx);
        }
    }
    let idx = GETPROP_PLAIN_VALUE_CELL_LEN.load(std::sync::atomic::Ordering::Acquire);
    if idx >= GETPROP_PLAIN_VALUE_CELL_MAX {
        return None;
    }
    GETPROP_PLAIN_VALUE_CELL_PROTOS[idx].store(proto_ptr, std::sync::atomic::Ordering::Relaxed);
    GETPROP_PLAIN_VALUE_CELL_RECEIVERS[idx]
        .store(receiver_id, std::sync::atomic::Ordering::Relaxed);
    GETPROP_PLAIN_VALUE_CELL_PROPS[idx]
        .store(prop_idx as u32, std::sync::atomic::Ordering::Relaxed);
    GETPROP_PLAIN_VALUE_CELL_PTRS[idx].store(value_ptr, std::sync::atomic::Ordering::Relaxed);
    GETPROP_PLAIN_VALUE_CELL_LEN.store(idx + 1, std::sync::atomic::Ordering::Release);
    Some(idx)
}

pub fn getprop_plain_value_cell_len() -> usize {
    GETPROP_PLAIN_VALUE_CELL_LEN.load(std::sync::atomic::Ordering::Acquire)
}

pub fn getprop_plain_value_cell_lookup(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
) -> Option<usize> {
    if proto_ptr == 0 {
        return None;
    }
    let len = getprop_plain_value_cell_len().min(GETPROP_PLAIN_VALUE_CELL_MAX);
    for idx in 0..len {
        let row_proto =
            GETPROP_PLAIN_VALUE_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_receiver =
            GETPROP_PLAIN_VALUE_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            GETPROP_PLAIN_VALUE_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_proto == proto_ptr && row_receiver == receiver_id && row_prop == prop_idx as u32 {
            let ptr = GETPROP_PLAIN_VALUE_CELL_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed);
            if ptr != 0 {
                return Some(ptr);
            }
        }
    }
    None
}

pub fn getprop_plain_value_cell_entry_for_test(idx: usize) -> Option<(usize, u32, u16, usize)> {
    if idx >= getprop_plain_value_cell_len() || idx >= GETPROP_PLAIN_VALUE_CELL_MAX {
        return None;
    }
    Some((
        GETPROP_PLAIN_VALUE_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_PLAIN_VALUE_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_PLAIN_VALUE_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed) as u16,
        GETPROP_PLAIN_VALUE_CELL_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed),
    ))
}

pub const GETPROP_STRING_PAYLOAD_CELL_MAX: usize = 64;
static GETPROP_STRING_PAYLOAD_CELL_PROTOS: [std::sync::atomic::AtomicUsize;
    GETPROP_STRING_PAYLOAD_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; GETPROP_STRING_PAYLOAD_CELL_MAX];
static GETPROP_STRING_PAYLOAD_CELL_RECEIVERS: [std::sync::atomic::AtomicU32;
    GETPROP_STRING_PAYLOAD_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_STRING_PAYLOAD_CELL_MAX];
static GETPROP_STRING_PAYLOAD_CELL_PROPS: [std::sync::atomic::AtomicU32;
    GETPROP_STRING_PAYLOAD_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_STRING_PAYLOAD_CELL_MAX];
static GETPROP_STRING_PAYLOAD_CELL_PTRS: [std::sync::atomic::AtomicUsize;
    GETPROP_STRING_PAYLOAD_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; GETPROP_STRING_PAYLOAD_CELL_MAX];
static GETPROP_STRING_PAYLOAD_CELL_LEN: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

pub fn getprop_string_payload_cell_clear() {
    GETPROP_STRING_PAYLOAD_CELL_LEN.store(0, std::sync::atomic::Ordering::Release);
    for idx in 0..GETPROP_STRING_PAYLOAD_CELL_MAX {
        GETPROP_STRING_PAYLOAD_CELL_PROTOS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_STRING_PAYLOAD_CELL_RECEIVERS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_STRING_PAYLOAD_CELL_PROPS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_STRING_PAYLOAD_CELL_PTRS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn getprop_string_payload_cell_len() -> usize {
    GETPROP_STRING_PAYLOAD_CELL_LEN.load(std::sync::atomic::Ordering::Acquire)
}

pub fn getprop_string_payload_cell_push(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
    payload_ptr: usize,
) -> Option<usize> {
    if proto_ptr == 0 || receiver_id == 0 || payload_ptr == 0 {
        return None;
    }
    let len = getprop_string_payload_cell_len().min(GETPROP_STRING_PAYLOAD_CELL_MAX);
    for idx in 0..len {
        let row_proto =
            GETPROP_STRING_PAYLOAD_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_receiver =
            GETPROP_STRING_PAYLOAD_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            GETPROP_STRING_PAYLOAD_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_proto == proto_ptr && row_receiver == receiver_id && row_prop == prop_idx as u32 {
            GETPROP_STRING_PAYLOAD_CELL_PTRS[idx]
                .store(payload_ptr, std::sync::atomic::Ordering::Release);
            return Some(idx);
        }
    }
    let idx = GETPROP_STRING_PAYLOAD_CELL_LEN.load(std::sync::atomic::Ordering::Acquire);
    if idx >= GETPROP_STRING_PAYLOAD_CELL_MAX {
        return None;
    }
    GETPROP_STRING_PAYLOAD_CELL_PROTOS[idx].store(proto_ptr, std::sync::atomic::Ordering::Relaxed);
    GETPROP_STRING_PAYLOAD_CELL_RECEIVERS[idx]
        .store(receiver_id, std::sync::atomic::Ordering::Relaxed);
    GETPROP_STRING_PAYLOAD_CELL_PROPS[idx]
        .store(prop_idx as u32, std::sync::atomic::Ordering::Relaxed);
    GETPROP_STRING_PAYLOAD_CELL_PTRS[idx].store(payload_ptr, std::sync::atomic::Ordering::Relaxed);
    GETPROP_STRING_PAYLOAD_CELL_LEN.store(idx + 1, std::sync::atomic::Ordering::Release);
    Some(idx)
}

pub fn getprop_string_payload_cell_lookup(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
) -> Option<usize> {
    if proto_ptr == 0 {
        return None;
    }
    let len = getprop_string_payload_cell_len().min(GETPROP_STRING_PAYLOAD_CELL_MAX);
    for idx in 0..len {
        let row_proto =
            GETPROP_STRING_PAYLOAD_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_receiver =
            GETPROP_STRING_PAYLOAD_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            GETPROP_STRING_PAYLOAD_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_proto == proto_ptr && row_receiver == receiver_id && row_prop == prop_idx as u32 {
            let ptr =
                GETPROP_STRING_PAYLOAD_CELL_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed);
            if ptr != 0 {
                return Some(ptr);
            }
        }
    }
    None
}

#[no_mangle]
pub extern "C" fn jit_getprop_string_payload_cell_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    if receiver_idx <= 0 || prop_name_idx < 0 {
        trace_getprop_string_payload_cell_lookup(receiver_idx, prop_name_idx, 0, "bad-args");
        return 0;
    }
    let ptr = getprop_string_payload_cell_lookup(
        get_current_proto(),
        receiver_idx as u32,
        prop_name_idx as u16,
    )
    .unwrap_or(0);
    trace_getprop_string_payload_cell_lookup(
        receiver_idx,
        prop_name_idx,
        ptr,
        if ptr == 0 { "miss" } else { "hit" },
    );
    ptr as i64
}

fn trace_getprop_string_payload_cell_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
    payload_ptr: usize,
    outcome: &'static str,
) {
    if std::env::var("CRUFT_LEJIT_GETPROP_STRING_PAYLOAD_CELL_LOOKUP_TRACE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        eprintln!(
            "[getprop-string-payload-cell-lookup] receiver={} prop_idx={} payload_ptr={} outcome={} len={}",
            receiver_idx,
            prop_name_idx,
            payload_ptr,
            outcome,
            getprop_string_payload_cell_len()
        );
    }
}

pub fn getprop_string_payload_cell_entry_for_test(idx: usize) -> Option<(usize, u32, u16, usize)> {
    if idx >= getprop_string_payload_cell_len() || idx >= GETPROP_STRING_PAYLOAD_CELL_MAX {
        return None;
    }
    Some((
        GETPROP_STRING_PAYLOAD_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_STRING_PAYLOAD_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_STRING_PAYLOAD_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed) as u16,
        GETPROP_STRING_PAYLOAD_CELL_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed),
    ))
}

static GETPROP_STRING_HELPER_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static GETPROP_STRING_HELPER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

fn getprop_string_timing_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CRUFT_LEJIT_GETPROP_STRING_TIMING")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn getprop_string_timing_every() -> u64 {
    static EVERY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| {
        std::env::var("CRUFT_LEJIT_GETPROP_STRING_TIMING_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(10_000)
    })
}

fn record_getprop_string_timing(prop_name_idx: i64, elapsed_ns: u64, result: f64) {
    if !getprop_string_timing_enabled() {
        return;
    }
    let calls = GETPROP_STRING_HELPER_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let total_ns = GETPROP_STRING_HELPER_NS
        .fetch_add(elapsed_ns, std::sync::atomic::Ordering::Relaxed)
        + elapsed_ns;
    let every = getprop_string_timing_every();
    if calls == 1 || calls % every == 0 {
        eprintln!(
            "[getprop-string-timing] prop_idx={prop_name_idx} calls={calls} helper_ns={total_ns} avg_helper_ns={} result_nan={} next=P-LEJIT-V8-WEBTOOLING-PRETTIER-GETPROP-STRING-GENERATED-PAYLOAD-CONSUMER-2026-10-08",
            total_ns / calls.max(1),
            result.is_nan()
        );
    }
}

pub const GETPROP_STRING_BOOLEAN_CELL_MAX: usize = 64;
static GETPROP_STRING_BOOLEAN_CELL_PROTOS: [std::sync::atomic::AtomicUsize;
    GETPROP_STRING_BOOLEAN_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; GETPROP_STRING_BOOLEAN_CELL_MAX];
static GETPROP_STRING_BOOLEAN_CELL_RECEIVERS: [std::sync::atomic::AtomicU32;
    GETPROP_STRING_BOOLEAN_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_STRING_BOOLEAN_CELL_MAX];
static GETPROP_STRING_BOOLEAN_CELL_PROPS: [std::sync::atomic::AtomicU32;
    GETPROP_STRING_BOOLEAN_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_STRING_BOOLEAN_CELL_MAX];
static GETPROP_STRING_BOOLEAN_CELL_VALUES: [std::sync::atomic::AtomicU32;
    GETPROP_STRING_BOOLEAN_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_STRING_BOOLEAN_CELL_MAX];
static GETPROP_STRING_BOOLEAN_CELL_LEN: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

pub fn getprop_string_boolean_cell_clear() {
    GETPROP_STRING_BOOLEAN_CELL_LEN.store(0, std::sync::atomic::Ordering::Release);
    for idx in 0..GETPROP_STRING_BOOLEAN_CELL_MAX {
        GETPROP_STRING_BOOLEAN_CELL_PROTOS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_STRING_BOOLEAN_CELL_RECEIVERS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_STRING_BOOLEAN_CELL_PROPS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_STRING_BOOLEAN_CELL_VALUES[idx].store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn getprop_string_boolean_cell_len() -> usize {
    GETPROP_STRING_BOOLEAN_CELL_LEN.load(std::sync::atomic::Ordering::Acquire)
}

pub fn getprop_string_boolean_cell_push(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
    value: bool,
) -> Option<usize> {
    if proto_ptr == 0 || receiver_id == 0 {
        return None;
    }
    let encoded = u32::from(value) + 1;
    let len = getprop_string_boolean_cell_len().min(GETPROP_STRING_BOOLEAN_CELL_MAX);
    for idx in 0..len {
        let row_proto =
            GETPROP_STRING_BOOLEAN_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_receiver =
            GETPROP_STRING_BOOLEAN_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            GETPROP_STRING_BOOLEAN_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_proto == proto_ptr && row_receiver == receiver_id && row_prop == prop_idx as u32 {
            GETPROP_STRING_BOOLEAN_CELL_VALUES[idx]
                .store(encoded, std::sync::atomic::Ordering::Release);
            return Some(idx);
        }
    }
    let idx = GETPROP_STRING_BOOLEAN_CELL_LEN.load(std::sync::atomic::Ordering::Acquire);
    if idx >= GETPROP_STRING_BOOLEAN_CELL_MAX {
        return None;
    }
    GETPROP_STRING_BOOLEAN_CELL_PROTOS[idx].store(proto_ptr, std::sync::atomic::Ordering::Relaxed);
    GETPROP_STRING_BOOLEAN_CELL_RECEIVERS[idx]
        .store(receiver_id, std::sync::atomic::Ordering::Relaxed);
    GETPROP_STRING_BOOLEAN_CELL_PROPS[idx]
        .store(prop_idx as u32, std::sync::atomic::Ordering::Relaxed);
    GETPROP_STRING_BOOLEAN_CELL_VALUES[idx].store(encoded, std::sync::atomic::Ordering::Relaxed);
    GETPROP_STRING_BOOLEAN_CELL_LEN.store(idx + 1, std::sync::atomic::Ordering::Release);
    Some(idx)
}

pub fn getprop_string_boolean_cell_lookup(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
) -> Option<bool> {
    if proto_ptr == 0 {
        return None;
    }
    let len = getprop_string_boolean_cell_len().min(GETPROP_STRING_BOOLEAN_CELL_MAX);
    for idx in 0..len {
        let row_proto =
            GETPROP_STRING_BOOLEAN_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_receiver =
            GETPROP_STRING_BOOLEAN_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            GETPROP_STRING_BOOLEAN_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_proto == proto_ptr && row_receiver == receiver_id && row_prop == prop_idx as u32 {
            return match GETPROP_STRING_BOOLEAN_CELL_VALUES[idx]
                .load(std::sync::atomic::Ordering::Acquire)
            {
                1 => Some(false),
                2 => Some(true),
                _ => None,
            };
        }
    }
    None
}

#[no_mangle]
pub extern "C" fn jit_getprop_string_boolean_cell_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    if receiver_idx <= 0 || prop_name_idx < 0 {
        trace_getprop_string_boolean_cell_lookup(receiver_idx, prop_name_idx, 0, "bad-args");
        return 0;
    }
    let value: i64 = getprop_string_boolean_cell_lookup(
        get_current_proto(),
        receiver_idx as u32,
        prop_name_idx as u16,
    )
    .map(|value| if value { 2_i64 } else { 1_i64 })
    .unwrap_or(0);
    trace_getprop_string_boolean_cell_lookup(
        receiver_idx,
        prop_name_idx,
        value,
        if value == 0 { "miss" } else { "hit" },
    );
    value
}

fn trace_getprop_string_boolean_cell_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: i64,
    outcome: &'static str,
) {
    if std::env::var("CRUFT_LEJIT_GETPROP_STRING_BOOLEAN_CELL_LOOKUP_TRACE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        eprintln!(
            "[getprop-string-boolean-cell-lookup] receiver={} prop_idx={} value={} outcome={} len={}",
            receiver_idx,
            prop_name_idx,
            value,
            outcome,
            getprop_string_boolean_cell_len()
        );
    }
}

pub fn getprop_string_boolean_cell_entry_for_test(idx: usize) -> Option<(usize, u32, u16, bool)> {
    if idx >= getprop_string_boolean_cell_len() || idx >= GETPROP_STRING_BOOLEAN_CELL_MAX {
        return None;
    }
    let encoded =
        GETPROP_STRING_BOOLEAN_CELL_VALUES[idx].load(std::sync::atomic::Ordering::Relaxed);
    Some((
        GETPROP_STRING_BOOLEAN_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_STRING_BOOLEAN_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_STRING_BOOLEAN_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed) as u16,
        encoded == 2,
    ))
}

pub const GETPROP_OBJECT_PAYLOAD_CELL_MAX: usize = 64;
static GETPROP_OBJECT_PAYLOAD_CELL_PROTOS: [std::sync::atomic::AtomicUsize;
    GETPROP_OBJECT_PAYLOAD_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; GETPROP_OBJECT_PAYLOAD_CELL_MAX];
static GETPROP_OBJECT_PAYLOAD_CELL_RECEIVERS: [std::sync::atomic::AtomicU32;
    GETPROP_OBJECT_PAYLOAD_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_OBJECT_PAYLOAD_CELL_MAX];
static GETPROP_OBJECT_PAYLOAD_CELL_PROPS: [std::sync::atomic::AtomicU32;
    GETPROP_OBJECT_PAYLOAD_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_OBJECT_PAYLOAD_CELL_MAX];
static GETPROP_OBJECT_PAYLOAD_CELL_VALUES: [std::sync::atomic::AtomicU32;
    GETPROP_OBJECT_PAYLOAD_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_OBJECT_PAYLOAD_CELL_MAX];
static GETPROP_OBJECT_PAYLOAD_CELL_HOLDERS: [std::sync::atomic::AtomicU32;
    GETPROP_OBJECT_PAYLOAD_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_OBJECT_PAYLOAD_CELL_MAX];
static GETPROP_OBJECT_PAYLOAD_CELL_LEN: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
static GETPROP_OBJECT_PAYLOAD_CELL_LAST_INDEX: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
static GETPROP_OBJECT_PAYLOAD_CELL_HELPER_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static GETPROP_OBJECT_PAYLOAD_CELL_HELPER_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static GETPROP_OBJECT_PAYLOAD_CELL_HELPER_LAST_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static GETPROP_OBJECT_PAYLOAD_CELL_HELPER_LAST_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static GETPROP_OBJECT_PAYLOAD_CELL_HELPER_FULL_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static GETPROP_OBJECT_PAYLOAD_CELL_HELPER_FULL_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static GETPROP_OBJECT_PAYLOAD_CELL_VALIDATE_CALLS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static GETPROP_OBJECT_PAYLOAD_CELL_VALIDATE_NS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

fn getprop_object_payload_cell_timing_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_TIMING")
            .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
    })
}

fn getprop_object_payload_cell_timing_every() -> u64 {
    static EVERY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *EVERY.get_or_init(|| {
        std::env::var("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_TIMING_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(10_000)
    })
}

fn getprop_object_payload_cell_elapsed_ns(start: std::time::Instant) -> u64 {
    start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64
}

fn record_getprop_object_payload_cell_helper_timing(
    kind: &'static str,
    outcome: &'static str,
    elapsed_ns: u64,
) {
    if !getprop_object_payload_cell_timing_enabled() {
        return;
    }
    let calls = GETPROP_OBJECT_PAYLOAD_CELL_HELPER_CALLS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    let total_ns = GETPROP_OBJECT_PAYLOAD_CELL_HELPER_NS
        .fetch_add(elapsed_ns, std::sync::atomic::Ordering::Relaxed)
        + elapsed_ns;
    match kind {
        "last-index" => {
            GETPROP_OBJECT_PAYLOAD_CELL_HELPER_LAST_CALLS
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            GETPROP_OBJECT_PAYLOAD_CELL_HELPER_LAST_NS
                .fetch_add(elapsed_ns, std::sync::atomic::Ordering::Relaxed);
        }
        "full" => {
            GETPROP_OBJECT_PAYLOAD_CELL_HELPER_FULL_CALLS
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            GETPROP_OBJECT_PAYLOAD_CELL_HELPER_FULL_NS
                .fetch_add(elapsed_ns, std::sync::atomic::Ordering::Relaxed);
        }
        _ => {}
    }
    let every = getprop_object_payload_cell_timing_every();
    if calls == 1 || calls % every == 0 {
        let validate_calls =
            GETPROP_OBJECT_PAYLOAD_CELL_VALIDATE_CALLS.load(std::sync::atomic::Ordering::Relaxed);
        let validate_ns =
            GETPROP_OBJECT_PAYLOAD_CELL_VALIDATE_NS.load(std::sync::atomic::Ordering::Relaxed);
        eprintln!(
            "[getprop-object-payload-cell-timing] kind={kind} outcome={outcome} calls={calls} helper_ns={total_ns} avg_helper_ns={} validate_calls={validate_calls} validate_ns={validate_ns} avg_validate_ns={} last_calls={} full_calls={} next=P-LEJIT-V8-WEBTOOLING-PRETTIER-GENERATED-PROPERTY-TRANSPORT-MICRO-COST-2026-10-08",
            total_ns / calls.max(1),
            validate_ns / validate_calls.max(1),
            GETPROP_OBJECT_PAYLOAD_CELL_HELPER_LAST_CALLS.load(std::sync::atomic::Ordering::Relaxed),
            GETPROP_OBJECT_PAYLOAD_CELL_HELPER_FULL_CALLS.load(std::sync::atomic::Ordering::Relaxed),
        );
    }
}

fn record_getprop_object_payload_cell_validate_timing(elapsed_ns: u64) {
    if !getprop_object_payload_cell_timing_enabled() {
        return;
    }
    GETPROP_OBJECT_PAYLOAD_CELL_VALIDATE_CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    GETPROP_OBJECT_PAYLOAD_CELL_VALIDATE_NS
        .fetch_add(elapsed_ns, std::sync::atomic::Ordering::Relaxed);
}

pub fn getprop_object_payload_cell_clear() {
    GETPROP_OBJECT_PAYLOAD_CELL_LEN.store(0, std::sync::atomic::Ordering::Release);
    GETPROP_OBJECT_PAYLOAD_CELL_LAST_INDEX.store(usize::MAX, std::sync::atomic::Ordering::Release);
    for idx in 0..GETPROP_OBJECT_PAYLOAD_CELL_MAX {
        GETPROP_OBJECT_PAYLOAD_CELL_PROTOS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_OBJECT_PAYLOAD_CELL_RECEIVERS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_OBJECT_PAYLOAD_CELL_PROPS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_OBJECT_PAYLOAD_CELL_VALUES[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_OBJECT_PAYLOAD_CELL_HOLDERS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn getprop_object_payload_cell_len() -> usize {
    GETPROP_OBJECT_PAYLOAD_CELL_LEN.load(std::sync::atomic::Ordering::Acquire)
}

pub fn getprop_object_payload_cell_push(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
    object_id: u32,
) -> Option<usize> {
    getprop_object_payload_cell_push_with_holder(proto_ptr, receiver_id, prop_idx, object_id, 0)
}

pub fn getprop_object_payload_cell_push_with_holder(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
    object_id: u32,
    holder_id: u32,
) -> Option<usize> {
    if proto_ptr == 0 || receiver_id == 0 || object_id == 0 {
        return None;
    }
    let len = getprop_object_payload_cell_len().min(GETPROP_OBJECT_PAYLOAD_CELL_MAX);
    for idx in 0..len {
        let row_proto =
            GETPROP_OBJECT_PAYLOAD_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_receiver =
            GETPROP_OBJECT_PAYLOAD_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            GETPROP_OBJECT_PAYLOAD_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_proto == proto_ptr && row_receiver == receiver_id && row_prop == prop_idx as u32 {
            GETPROP_OBJECT_PAYLOAD_CELL_VALUES[idx]
                .store(object_id, std::sync::atomic::Ordering::Release);
            GETPROP_OBJECT_PAYLOAD_CELL_HOLDERS[idx]
                .store(holder_id, std::sync::atomic::Ordering::Release);
            GETPROP_OBJECT_PAYLOAD_CELL_LAST_INDEX.store(idx, std::sync::atomic::Ordering::Release);
            return Some(idx);
        }
    }
    let idx = GETPROP_OBJECT_PAYLOAD_CELL_LEN.load(std::sync::atomic::Ordering::Acquire);
    if idx >= GETPROP_OBJECT_PAYLOAD_CELL_MAX {
        return None;
    }
    GETPROP_OBJECT_PAYLOAD_CELL_PROTOS[idx].store(proto_ptr, std::sync::atomic::Ordering::Relaxed);
    GETPROP_OBJECT_PAYLOAD_CELL_RECEIVERS[idx]
        .store(receiver_id, std::sync::atomic::Ordering::Relaxed);
    GETPROP_OBJECT_PAYLOAD_CELL_PROPS[idx]
        .store(prop_idx as u32, std::sync::atomic::Ordering::Relaxed);
    GETPROP_OBJECT_PAYLOAD_CELL_VALUES[idx].store(object_id, std::sync::atomic::Ordering::Relaxed);
    GETPROP_OBJECT_PAYLOAD_CELL_HOLDERS[idx].store(holder_id, std::sync::atomic::Ordering::Relaxed);
    GETPROP_OBJECT_PAYLOAD_CELL_LEN.store(idx + 1, std::sync::atomic::Ordering::Release);
    GETPROP_OBJECT_PAYLOAD_CELL_LAST_INDEX.store(idx, std::sync::atomic::Ordering::Release);
    Some(idx)
}

pub fn getprop_object_payload_cell_lookup(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
) -> Option<u32> {
    getprop_object_payload_cell_lookup_with_path(proto_ptr, receiver_id, prop_idx).0
}

pub fn getprop_object_payload_cell_last_index_lookup(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
) -> Option<u32> {
    getprop_object_payload_cell_last_index_lookup_with_path(proto_ptr, receiver_id, prop_idx).0
}

fn getprop_object_payload_cell_last_index_lookup_with_path(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
) -> (Option<u32>, &'static str) {
    if proto_ptr == 0 {
        return (None, "bad-proto");
    }
    let len = getprop_object_payload_cell_len().min(GETPROP_OBJECT_PAYLOAD_CELL_MAX);
    let last_idx =
        GETPROP_OBJECT_PAYLOAD_CELL_LAST_INDEX.load(std::sync::atomic::Ordering::Acquire);
    if last_idx >= len {
        return (None, "miss-last-index");
    }
    let row_proto =
        GETPROP_OBJECT_PAYLOAD_CELL_PROTOS[last_idx].load(std::sync::atomic::Ordering::Relaxed);
    let row_receiver =
        GETPROP_OBJECT_PAYLOAD_CELL_RECEIVERS[last_idx].load(std::sync::atomic::Ordering::Relaxed);
    let row_prop =
        GETPROP_OBJECT_PAYLOAD_CELL_PROPS[last_idx].load(std::sync::atomic::Ordering::Relaxed);
    if row_proto != proto_ptr || row_receiver != receiver_id || row_prop != prop_idx as u32 {
        return (None, "miss-last-shape");
    }
    let object_id =
        GETPROP_OBJECT_PAYLOAD_CELL_VALUES[last_idx].load(std::sync::atomic::Ordering::Acquire);
    let holder_id =
        GETPROP_OBJECT_PAYLOAD_CELL_HOLDERS[last_idx].load(std::sync::atomic::Ordering::Acquire);
    if object_id != 0
        && getprop_object_payload_cell_validate(receiver_id, prop_idx, object_id, holder_id)
    {
        return (Some(object_id), "hit-last");
    }
    (None, "miss-last-invalid")
}

fn getprop_object_payload_cell_lookup_with_path(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
) -> (Option<u32>, &'static str) {
    if proto_ptr == 0 {
        return (None, "bad-proto");
    }
    let (last_value, last_outcome) =
        getprop_object_payload_cell_last_index_lookup_with_path(proto_ptr, receiver_id, prop_idx);
    if last_value.is_some() || last_outcome == "miss-last-invalid" {
        return (last_value, last_outcome);
    }
    let len = getprop_object_payload_cell_len().min(GETPROP_OBJECT_PAYLOAD_CELL_MAX);
    for idx in 0..len {
        let row_proto =
            GETPROP_OBJECT_PAYLOAD_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_receiver =
            GETPROP_OBJECT_PAYLOAD_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            GETPROP_OBJECT_PAYLOAD_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_proto == proto_ptr && row_receiver == receiver_id && row_prop == prop_idx as u32 {
            let object_id =
                GETPROP_OBJECT_PAYLOAD_CELL_VALUES[idx].load(std::sync::atomic::Ordering::Acquire);
            let holder_id =
                GETPROP_OBJECT_PAYLOAD_CELL_HOLDERS[idx].load(std::sync::atomic::Ordering::Acquire);
            if object_id != 0
                && getprop_object_payload_cell_validate(receiver_id, prop_idx, object_id, holder_id)
            {
                GETPROP_OBJECT_PAYLOAD_CELL_LAST_INDEX
                    .store(idx, std::sync::atomic::Ordering::Release);
                return (Some(object_id), "hit-scan");
            }
            return (None, "miss-scan-invalid");
        }
    }
    (None, "miss")
}

fn getprop_object_payload_cell_validate(
    receiver_id: u32,
    prop_idx: u16,
    object_id: u32,
    holder_id: u32,
) -> bool {
    let start = getprop_object_payload_cell_timing_enabled().then(std::time::Instant::now);
    let result = ACTIVE_GETPROP_OBJECT_PAYLOAD_CELL_VALIDATE_FN
        .with(|c| c.get())
        .map(|f| {
            f(
                receiver_id as i64,
                prop_idx as i64,
                object_id as i64,
                holder_id as i64,
            ) != 0
        })
        .unwrap_or(false);
    if let Some(start) = start {
        record_getprop_object_payload_cell_validate_timing(getprop_object_payload_cell_elapsed_ns(
            start,
        ));
    }
    result
}

#[no_mangle]
pub extern "C" fn jit_getprop_object_payload_cell_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let timing_start = getprop_object_payload_cell_timing_enabled().then(std::time::Instant::now);
    residual_helper_frequency_trace("getprop-object-payload-cell", prop_name_idx);
    if receiver_idx <= 0 || prop_name_idx < 0 {
        trace_getprop_object_payload_cell_lookup(receiver_idx, prop_name_idx, 0, "bad-args");
        if let Some(start) = timing_start {
            record_getprop_object_payload_cell_helper_timing(
                "full",
                "bad-args",
                getprop_object_payload_cell_elapsed_ns(start),
            );
        }
        return 0;
    }
    let (object_id, outcome) = getprop_object_payload_cell_lookup_with_path(
        get_current_proto(),
        receiver_idx as u32,
        prop_name_idx as u16,
    );
    let object_id = object_id.unwrap_or(0);
    trace_getprop_object_payload_cell_lookup(receiver_idx, prop_name_idx, object_id, outcome);
    if let Some(start) = timing_start {
        record_getprop_object_payload_cell_helper_timing(
            "full",
            outcome,
            getprop_object_payload_cell_elapsed_ns(start),
        );
    }
    object_id as i64
}

#[no_mangle]
pub extern "C" fn jit_getprop_object_payload_cell_last_index_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    let timing_start = getprop_object_payload_cell_timing_enabled().then(std::time::Instant::now);
    residual_helper_frequency_trace("getprop-object-payload-cell-last-index", prop_name_idx);
    if receiver_idx <= 0 || prop_name_idx < 0 {
        trace_getprop_object_payload_cell_lookup(receiver_idx, prop_name_idx, 0, "bad-args");
        if let Some(start) = timing_start {
            record_getprop_object_payload_cell_helper_timing(
                "last-index",
                "bad-args",
                getprop_object_payload_cell_elapsed_ns(start),
            );
        }
        return 0;
    }
    let (object_id, outcome) = getprop_object_payload_cell_last_index_lookup_with_path(
        get_current_proto(),
        receiver_idx as u32,
        prop_name_idx as u16,
    );
    let object_id = object_id.unwrap_or(0);
    trace_getprop_object_payload_cell_lookup(receiver_idx, prop_name_idx, object_id, outcome);
    if let Some(start) = timing_start {
        record_getprop_object_payload_cell_helper_timing(
            "last-index",
            outcome,
            getprop_object_payload_cell_elapsed_ns(start),
        );
    }
    object_id as i64
}

fn trace_getprop_object_payload_cell_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
    object_id: u32,
    outcome: &'static str,
) {
    if std::env::var("CRUFT_LEJIT_GETPROP_OBJECT_PAYLOAD_CELL_LOOKUP_TRACE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        eprintln!(
            "[getprop-object-payload-cell-lookup] receiver={} prop_idx={} object_id={} outcome={} len={}",
            receiver_idx,
            prop_name_idx,
            object_id,
            outcome,
            getprop_object_payload_cell_len()
        );
    }
}

pub fn getprop_object_payload_cell_entry_for_test(
    idx: usize,
) -> Option<(usize, u32, u16, u32, u32)> {
    if idx >= getprop_object_payload_cell_len() || idx >= GETPROP_OBJECT_PAYLOAD_CELL_MAX {
        return None;
    }
    Some((
        GETPROP_OBJECT_PAYLOAD_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_OBJECT_PAYLOAD_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_OBJECT_PAYLOAD_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed) as u16,
        GETPROP_OBJECT_PAYLOAD_CELL_VALUES[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_OBJECT_PAYLOAD_CELL_HOLDERS[idx].load(std::sync::atomic::Ordering::Relaxed),
    ))
}

pub fn getprop_object_payload_cell_last_index_for_test() -> Option<usize> {
    let idx = GETPROP_OBJECT_PAYLOAD_CELL_LAST_INDEX.load(std::sync::atomic::Ordering::Acquire);
    if idx < getprop_object_payload_cell_len().min(GETPROP_OBJECT_PAYLOAD_CELL_MAX) {
        Some(idx)
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GetPropObjectPayloadCellDirectInlineCandidate {
    pub last_index_fast_path_available: bool,
    pub requires_current_proto_tls: bool,
    pub requires_runtime_validation_callback: bool,
    pub requires_scan_fallback: bool,
    pub atomic_table_rows: usize,
    pub direct_inline_admitted: bool,
    pub first_missing: &'static str,
    pub next_pipeline: &'static str,
}

pub fn getprop_object_payload_cell_direct_inline_candidate(
) -> GetPropObjectPayloadCellDirectInlineCandidate {
    GetPropObjectPayloadCellDirectInlineCandidate {
        last_index_fast_path_available: true,
        requires_current_proto_tls: true,
        requires_runtime_validation_callback: true,
        requires_scan_fallback: true,
        atomic_table_rows: GETPROP_OBJECT_PAYLOAD_CELL_MAX,
        direct_inline_admitted: false,
        first_missing: "generated-last-index-fast-path-carrier-before-full-helper-inline",
        next_pipeline: "P-LEJIT-V8-WEBTOOLING-PRETTIER-PAYLOAD-CELL-LAST-INDEX-GENERATED-FAST-PATH-CARRIER-2026-10-08",
    }
}

pub const GETPROP_TRUTHY_BOOLEAN_CELL_MAX: usize = 64;
static GETPROP_TRUTHY_BOOLEAN_CELL_PROTOS: [std::sync::atomic::AtomicUsize;
    GETPROP_TRUTHY_BOOLEAN_CELL_MAX] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; GETPROP_TRUTHY_BOOLEAN_CELL_MAX];
static GETPROP_TRUTHY_BOOLEAN_CELL_RECEIVERS: [std::sync::atomic::AtomicU32;
    GETPROP_TRUTHY_BOOLEAN_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_TRUTHY_BOOLEAN_CELL_MAX];
static GETPROP_TRUTHY_BOOLEAN_CELL_PROPS: [std::sync::atomic::AtomicU32;
    GETPROP_TRUTHY_BOOLEAN_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_TRUTHY_BOOLEAN_CELL_MAX];
static GETPROP_TRUTHY_BOOLEAN_CELL_VALUES: [std::sync::atomic::AtomicU32;
    GETPROP_TRUTHY_BOOLEAN_CELL_MAX] =
    [const { std::sync::atomic::AtomicU32::new(0) }; GETPROP_TRUTHY_BOOLEAN_CELL_MAX];
static GETPROP_TRUTHY_BOOLEAN_CELL_LEN: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

pub fn getprop_truthy_boolean_cell_clear() {
    GETPROP_TRUTHY_BOOLEAN_CELL_LEN.store(0, std::sync::atomic::Ordering::Release);
    for idx in 0..GETPROP_TRUTHY_BOOLEAN_CELL_MAX {
        GETPROP_TRUTHY_BOOLEAN_CELL_PROTOS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_TRUTHY_BOOLEAN_CELL_RECEIVERS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_TRUTHY_BOOLEAN_CELL_PROPS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        GETPROP_TRUTHY_BOOLEAN_CELL_VALUES[idx].store(0, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn getprop_truthy_boolean_cell_invalidate_receiver(receiver_id: u32) {
    if receiver_id == 0 {
        return;
    }
    let len = getprop_truthy_boolean_cell_len().min(GETPROP_TRUTHY_BOOLEAN_CELL_MAX);
    for idx in 0..len {
        if GETPROP_TRUTHY_BOOLEAN_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed)
            == receiver_id
        {
            GETPROP_TRUTHY_BOOLEAN_CELL_VALUES[idx].store(0, std::sync::atomic::Ordering::Release);
        }
    }
}

pub fn getprop_truthy_boolean_cell_len() -> usize {
    GETPROP_TRUTHY_BOOLEAN_CELL_LEN.load(std::sync::atomic::Ordering::Acquire)
}

pub fn getprop_truthy_boolean_cell_push(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
    value: bool,
) -> Option<usize> {
    if proto_ptr == 0 || receiver_id == 0 {
        return None;
    }
    let encoded = u32::from(value) + 1;
    let len = getprop_truthy_boolean_cell_len().min(GETPROP_TRUTHY_BOOLEAN_CELL_MAX);
    for idx in 0..len {
        let row_proto =
            GETPROP_TRUTHY_BOOLEAN_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_receiver =
            GETPROP_TRUTHY_BOOLEAN_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            GETPROP_TRUTHY_BOOLEAN_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_proto == proto_ptr && row_receiver == receiver_id && row_prop == prop_idx as u32 {
            GETPROP_TRUTHY_BOOLEAN_CELL_VALUES[idx]
                .store(encoded, std::sync::atomic::Ordering::Release);
            return Some(idx);
        }
    }
    let idx = GETPROP_TRUTHY_BOOLEAN_CELL_LEN.load(std::sync::atomic::Ordering::Acquire);
    if idx >= GETPROP_TRUTHY_BOOLEAN_CELL_MAX {
        return None;
    }
    GETPROP_TRUTHY_BOOLEAN_CELL_PROTOS[idx].store(proto_ptr, std::sync::atomic::Ordering::Relaxed);
    GETPROP_TRUTHY_BOOLEAN_CELL_RECEIVERS[idx]
        .store(receiver_id, std::sync::atomic::Ordering::Relaxed);
    GETPROP_TRUTHY_BOOLEAN_CELL_PROPS[idx]
        .store(prop_idx as u32, std::sync::atomic::Ordering::Relaxed);
    GETPROP_TRUTHY_BOOLEAN_CELL_VALUES[idx].store(encoded, std::sync::atomic::Ordering::Relaxed);
    GETPROP_TRUTHY_BOOLEAN_CELL_LEN.store(idx + 1, std::sync::atomic::Ordering::Release);
    Some(idx)
}

pub fn getprop_truthy_boolean_cell_lookup(
    proto_ptr: usize,
    receiver_id: u32,
    prop_idx: u16,
) -> Option<bool> {
    if proto_ptr == 0 {
        return None;
    }
    let len = getprop_truthy_boolean_cell_len().min(GETPROP_TRUTHY_BOOLEAN_CELL_MAX);
    for idx in 0..len {
        let row_proto =
            GETPROP_TRUTHY_BOOLEAN_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_receiver =
            GETPROP_TRUTHY_BOOLEAN_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed);
        let row_prop =
            GETPROP_TRUTHY_BOOLEAN_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed);
        if row_proto == proto_ptr && row_receiver == receiver_id && row_prop == prop_idx as u32 {
            return match GETPROP_TRUTHY_BOOLEAN_CELL_VALUES[idx]
                .load(std::sync::atomic::Ordering::Acquire)
            {
                1 => Some(false),
                2 => Some(true),
                _ => None,
            };
        }
    }
    None
}

#[no_mangle]
pub extern "C" fn jit_getprop_truthy_boolean_cell_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> f64 {
    if receiver_idx <= 0 || prop_name_idx < 0 {
        trace_getprop_truthy_boolean_cell_lookup(receiver_idx, prop_name_idx, -1.0, "bad-args");
        return f64::NAN;
    }
    let value = getprop_truthy_boolean_cell_lookup(
        get_current_proto(),
        receiver_idx as u32,
        prop_name_idx as u16,
    );
    let encoded = value
        .map(|value| if value { 1.0 } else { 0.0 })
        .unwrap_or(f64::NAN);
    trace_getprop_truthy_boolean_cell_lookup(
        receiver_idx,
        prop_name_idx,
        encoded,
        if value.is_some() { "hit" } else { "miss" },
    );
    encoded
}

fn trace_getprop_truthy_boolean_cell_lookup(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
    outcome: &'static str,
) {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ENABLED
        .get_or_init(|| deopt_env_truthy("CRUFT_LEJIT_GETPROP_TRUTHY_BOOLEAN_CELL_LOOKUP_TRACE"))
    {
        eprintln!(
            "[getprop-truthy-boolean-cell-lookup] receiver={} prop_idx={} value={} outcome={} len={}",
            receiver_idx,
            prop_name_idx,
            value,
            outcome,
            getprop_truthy_boolean_cell_len()
        );
    }
}

pub fn getprop_truthy_boolean_cell_entry_for_test(idx: usize) -> Option<(usize, u32, u16, bool)> {
    if idx >= getprop_truthy_boolean_cell_len() || idx >= GETPROP_TRUTHY_BOOLEAN_CELL_MAX {
        return None;
    }
    let encoded =
        GETPROP_TRUTHY_BOOLEAN_CELL_VALUES[idx].load(std::sync::atomic::Ordering::Relaxed);
    Some((
        GETPROP_TRUTHY_BOOLEAN_CELL_PROTOS[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_TRUTHY_BOOLEAN_CELL_RECEIVERS[idx].load(std::sync::atomic::Ordering::Relaxed),
        GETPROP_TRUTHY_BOOLEAN_CELL_PROPS[idx].load(std::sync::atomic::Ordering::Relaxed) as u16,
        encoded == 2,
    ))
}

const PACKED_LEAF_FACT_MAX_SLOTS: usize = 256;
static PACKED_LEAF_DENSE_PTRS: [std::sync::atomic::AtomicUsize; PACKED_LEAF_FACT_MAX_SLOTS] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; PACKED_LEAF_FACT_MAX_SLOTS];
static PACKED_LEAF_DENSE_LENS: [std::sync::atomic::AtomicUsize; PACKED_LEAF_FACT_MAX_SLOTS] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; PACKED_LEAF_FACT_MAX_SLOTS];
static PACKED_LEAF_I64_PTRS: [std::sync::atomic::AtomicUsize; PACKED_LEAF_FACT_MAX_SLOTS] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; PACKED_LEAF_FACT_MAX_SLOTS];
static PACKED_LEAF_I64_LENS: [std::sync::atomic::AtomicUsize; PACKED_LEAF_FACT_MAX_SLOTS] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; PACKED_LEAF_FACT_MAX_SLOTS];

pub fn packed_leaf_dense_ptr_base_addr() -> usize {
    PACKED_LEAF_DENSE_PTRS.as_ptr() as usize
}

pub fn packed_leaf_dense_len_base_addr() -> usize {
    PACKED_LEAF_DENSE_LENS.as_ptr() as usize
}

pub fn packed_leaf_clear_facts(slots: &[u16]) {
    for &slot in slots {
        let idx = slot as usize;
        if idx < PACKED_LEAF_FACT_MAX_SLOTS {
            PACKED_LEAF_DENSE_PTRS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
            PACKED_LEAF_DENSE_LENS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
            PACKED_LEAF_I64_PTRS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
            PACKED_LEAF_I64_LENS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

pub fn packed_leaf_set_fact(slot: u16, ptr: usize, len: usize) {
    let idx = slot as usize;
    if idx < PACKED_LEAF_FACT_MAX_SLOTS {
        PACKED_LEAF_DENSE_PTRS[idx].store(ptr, std::sync::atomic::Ordering::Relaxed);
        PACKED_LEAF_DENSE_LENS[idx].store(len, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn packed_leaf_fact(slot: u16) -> (usize, usize) {
    let idx = slot as usize;
    if idx < PACKED_LEAF_FACT_MAX_SLOTS {
        (
            PACKED_LEAF_DENSE_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed),
            PACKED_LEAF_DENSE_LENS[idx].load(std::sync::atomic::Ordering::Relaxed),
        )
    } else {
        (0, 0)
    }
}

pub fn packed_leaf_set_i64_fact(slot: u16, ptr: usize, len: usize) {
    let idx = slot as usize;
    if idx < PACKED_LEAF_FACT_MAX_SLOTS {
        PACKED_LEAF_I64_PTRS[idx].store(ptr, std::sync::atomic::Ordering::Relaxed);
        PACKED_LEAF_I64_LENS[idx].store(len, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn packed_leaf_i64_fact(slot: u16) -> (usize, usize) {
    let idx = slot as usize;
    if idx < PACKED_LEAF_FACT_MAX_SLOTS {
        (
            PACKED_LEAF_I64_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed),
            PACKED_LEAF_I64_LENS[idx].load(std::sync::atomic::Ordering::Relaxed),
        )
    } else {
        (0, 0)
    }
}

#[cfg(test)]
pub fn packed_leaf_fact_for_test(slot: u16) -> (usize, usize) {
    packed_leaf_fact(slot)
}

#[cfg(test)]
pub fn packed_leaf_i64_fact_for_test(slot: u16) -> (usize, usize) {
    packed_leaf_i64_fact(slot)
}

const STRING_DIRECT_FACT_MAX_SLOTS: usize = 256;
static STRING_DIRECT_DATA_PTRS: [std::sync::atomic::AtomicUsize; STRING_DIRECT_FACT_MAX_SLOTS] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; STRING_DIRECT_FACT_MAX_SLOTS];
static STRING_DIRECT_LENS: [std::sync::atomic::AtomicUsize; STRING_DIRECT_FACT_MAX_SLOTS] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; STRING_DIRECT_FACT_MAX_SLOTS];

pub fn string_direct_data_ptr_base_addr() -> usize {
    STRING_DIRECT_DATA_PTRS.as_ptr() as usize
}

pub fn string_direct_len_base_addr() -> usize {
    STRING_DIRECT_LENS.as_ptr() as usize
}

pub fn string_direct_clear_facts(slots: &[u16]) {
    for &slot in slots {
        let idx = slot as usize;
        if idx < STRING_DIRECT_FACT_MAX_SLOTS {
            STRING_DIRECT_DATA_PTRS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
            STRING_DIRECT_LENS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

pub fn string_direct_set_fact(slot: u16, ptr: usize, len: usize) {
    let idx = slot as usize;
    if idx < STRING_DIRECT_FACT_MAX_SLOTS {
        STRING_DIRECT_DATA_PTRS[idx].store(ptr, std::sync::atomic::Ordering::Relaxed);
        STRING_DIRECT_LENS[idx].store(len, std::sync::atomic::Ordering::Relaxed);
        if std::env::var("CRUFT_LEJIT_STRING_DIRECT_FACT_TRACE")
            .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        {
            eprintln!("[string-direct-fact] set slot={slot} ptr={ptr} len={len}");
        }
    }
}

const TYPED_ARRAY_DIRECT_FACT_MAX_SLOTS: usize = 256;
static TYPED_ARRAY_DIRECT_DATA_PTRS: [std::sync::atomic::AtomicUsize;
    TYPED_ARRAY_DIRECT_FACT_MAX_SLOTS] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; TYPED_ARRAY_DIRECT_FACT_MAX_SLOTS];
static TYPED_ARRAY_DIRECT_LENS: [std::sync::atomic::AtomicUsize;
    TYPED_ARRAY_DIRECT_FACT_MAX_SLOTS] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; TYPED_ARRAY_DIRECT_FACT_MAX_SLOTS];
static TYPED_ARRAY_DIRECT_KINDS: [std::sync::atomic::AtomicUsize;
    TYPED_ARRAY_DIRECT_FACT_MAX_SLOTS] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; TYPED_ARRAY_DIRECT_FACT_MAX_SLOTS];

pub fn typed_array_direct_data_ptr_base_addr() -> usize {
    TYPED_ARRAY_DIRECT_DATA_PTRS.as_ptr() as usize
}

pub fn typed_array_direct_len_base_addr() -> usize {
    TYPED_ARRAY_DIRECT_LENS.as_ptr() as usize
}

pub fn typed_array_direct_kind_base_addr() -> usize {
    TYPED_ARRAY_DIRECT_KINDS.as_ptr() as usize
}

pub fn typed_array_direct_clear_facts(slots: &[u16]) {
    for &slot in slots {
        let idx = slot as usize;
        if idx < TYPED_ARRAY_DIRECT_FACT_MAX_SLOTS {
            TYPED_ARRAY_DIRECT_DATA_PTRS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
            TYPED_ARRAY_DIRECT_LENS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
            TYPED_ARRAY_DIRECT_KINDS[idx].store(0, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

pub fn typed_array_direct_set_fact(slot: u16, ptr: usize, len: usize, kind: i64) {
    let idx = slot as usize;
    if idx < TYPED_ARRAY_DIRECT_FACT_MAX_SLOTS {
        TYPED_ARRAY_DIRECT_DATA_PTRS[idx].store(ptr, std::sync::atomic::Ordering::Relaxed);
        TYPED_ARRAY_DIRECT_LENS[idx].store(len, std::sync::atomic::Ordering::Relaxed);
        TYPED_ARRAY_DIRECT_KINDS[idx].store(kind as usize, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn typed_array_direct_fact_for_test(slot: u16) -> (usize, usize, usize) {
    let idx = slot as usize;
    if idx < TYPED_ARRAY_DIRECT_FACT_MAX_SLOTS {
        (
            TYPED_ARRAY_DIRECT_DATA_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed),
            TYPED_ARRAY_DIRECT_LENS[idx].load(std::sync::atomic::Ordering::Relaxed),
            TYPED_ARRAY_DIRECT_KINDS[idx].load(std::sync::atomic::Ordering::Relaxed),
        )
    } else {
        (0, 0, 0)
    }
}

#[cfg(test)]
mod typed_array_direct_fact_tests {
    #[test]
    fn typed_array_direct_fact_table_round_trips_and_clears() {
        super::typed_array_direct_clear_facts(&[7]);
        assert_eq!(super::typed_array_direct_fact_for_test(7), (0, 0, 0));

        super::typed_array_direct_set_fact(7, 0xabc0, 4096, 4);
        assert_eq!(
            super::typed_array_direct_fact_for_test(7),
            (0xabc0, 4096, 4)
        );

        super::typed_array_direct_clear_facts(&[7]);
        assert_eq!(super::typed_array_direct_fact_for_test(7), (0, 0, 0));
    }
}

pub fn string_direct_fact_for_test(slot: u16) -> (usize, usize) {
    let idx = slot as usize;
    if idx < STRING_DIRECT_FACT_MAX_SLOTS {
        (
            STRING_DIRECT_DATA_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed),
            STRING_DIRECT_LENS[idx].load(std::sync::atomic::Ordering::Relaxed),
        )
    } else {
        (0, 0)
    }
}

#[no_mangle]
pub extern "C" fn jit_string_direct_published_data_ptr(slot: i64) -> i64 {
    let Ok(idx) = usize::try_from(slot) else {
        return 0;
    };
    let value = if idx < STRING_DIRECT_FACT_MAX_SLOTS {
        STRING_DIRECT_DATA_PTRS[idx].load(std::sync::atomic::Ordering::Relaxed) as i64
    } else {
        0
    };
    if std::env::var("CRUFT_LEJIT_STRING_DIRECT_FACT_TRACE")
        .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    {
        eprintln!("[string-direct-fact] load-data slot={slot} ptr={value}");
    }
    value
}

#[no_mangle]
pub extern "C" fn jit_string_direct_published_len(slot: i64) -> i64 {
    let Ok(idx) = usize::try_from(slot) else {
        return 0;
    };
    let value = if idx < STRING_DIRECT_FACT_MAX_SLOTS {
        STRING_DIRECT_LENS[idx].load(std::sync::atomic::Ordering::Relaxed) as i64
    } else {
        0
    };
    if std::env::var("CRUFT_LEJIT_STRING_DIRECT_FACT_TRACE")
        .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    {
        eprintln!("[string-direct-fact] load-len slot={slot} len={value}");
    }
    value
}

pub fn inline_ic_populate(site_id: u32, shape_bits: usize, slot: u32) {
    let i = site_id as usize;
    if i < INLINE_IC_MAX_SITES {
        INLINE_IC_SHAPE[i].store(shape_bits, std::sync::atomic::Ordering::Relaxed);
        INLINE_IC_SLOT[i].store(slot, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn inline_ic_clear(site_id: u32) {
    inline_ic_populate(site_id, 0, 0);
}

pub fn inline_ic_fact_for_test(site_id: u32) -> (usize, u32) {
    let i = site_id as usize;
    if i < INLINE_IC_MAX_SITES {
        (
            INLINE_IC_SHAPE[i].load(std::sync::atomic::Ordering::Relaxed),
            INLINE_IC_SLOT[i].load(std::sync::atomic::Ordering::Relaxed),
        )
    } else {
        (0, 0)
    }
}

#[cfg(test)]
mod poly_inline_ic_tests {
    #[test]
    fn poly_inline_ic_fact_table_round_trips_clears_and_bounds() {
        super::poly_inline_ic_clear(17);
        assert!(super::poly_inline_ic_fact_for_test(17).is_empty());

        assert!(super::poly_inline_ic_publish(
            17,
            &[(0xaaa0, 1), (0xbbb0, 2)]
        ));
        assert_eq!(
            super::poly_inline_ic_fact_for_test(17),
            vec![(0xaaa0, 1), (0xbbb0, 2)]
        );

        assert!(!super::poly_inline_ic_publish(
            17,
            &[(0x1, 1), (0x2, 2), (0x3, 3), (0x4, 4), (0x5, 5)]
        ));
        assert_eq!(
            super::poly_inline_ic_fact_for_test(17),
            vec![(0xaaa0, 1), (0xbbb0, 2)],
            "rejected publish must not replace a valid prior fact"
        );

        assert!(!super::poly_inline_ic_publish(17, &[(0, 1)]));
        assert!(
            super::poly_inline_ic_fact_for_test(17).is_empty(),
            "zero shape is an invalid partial publish and clears the site"
        );
    }

    #[test]
    fn poly_inline_ic_codegen_bases_are_exposed() {
        assert_ne!(super::poly_inline_ic_shape_base_addr(), 0);
        assert_ne!(super::poly_inline_ic_slot_base_addr(), 0);
        assert_ne!(super::poly_inline_ic_count_base_addr(), 0);
        assert_ne!(super::poly_indexed_slot_ptr_base_addr(), 0);
        assert_ne!(super::poly_indexed_slot_len_base_addr(), 0);
        assert_ne!(super::poly_indexed_value_ptr_base_addr(), 0);
        assert_ne!(super::poly_indexed_value_len_base_addr(), 0);
    }

    #[test]
    fn poly_indexed_slot_table_round_trips_and_clears() {
        super::poly_inline_ic_clear(29);
        assert!(super::poly_indexed_slot_fact_for_test(29).is_empty());

        assert!(super::poly_indexed_slots_publish(29, &[1, 2, 2, 1]));
        assert_eq!(super::poly_indexed_slot_fact_for_test(29), vec![1, 2, 2, 1]);

        assert!(!super::poly_indexed_slots_publish(
            29,
            &vec![0; super::POLY_INDEXED_SLOT_MAX_LEN + 1]
        ));
        assert_eq!(super::poly_indexed_slot_fact_for_test(29), vec![1, 2, 2, 1]);

        super::poly_inline_ic_clear(29);
        assert!(super::poly_indexed_slot_fact_for_test(29).is_empty());
    }

    #[test]
    fn poly_indexed_value_table_round_trips_and_clears() {
        super::poly_inline_ic_clear(31);
        assert!(super::poly_indexed_value_fact_for_test(31).is_empty());

        assert!(super::poly_indexed_values_publish(31, &[1.25, -2.5, 3.75]));
        assert_eq!(
            super::poly_indexed_value_fact_for_test(31),
            vec![1.25, -2.5, 3.75]
        );

        assert!(!super::poly_indexed_values_publish(31, &[f64::NAN]));
        assert_eq!(
            super::poly_indexed_value_fact_for_test(31),
            vec![1.25, -2.5, 3.75]
        );

        assert!(!super::poly_indexed_values_publish(
            31,
            &vec![0.0; super::POLY_INDEXED_SLOT_MAX_LEN + 1]
        ));
        assert_eq!(
            super::poly_indexed_value_fact_for_test(31),
            vec![1.25, -2.5, 3.75]
        );

        super::poly_inline_ic_clear(31);
        assert!(super::poly_indexed_value_fact_for_test(31).is_empty());
    }

    #[test]
    fn poly_indexed_sparse_payload_replacement_and_clear_deny_stale_reads() {
        super::poly_inline_ic_clear(37);
        assert!(super::poly_indexed_slots_publish(37, &[4, 5, 6]));
        assert!(super::poly_indexed_values_publish(37, &[4.0, 5.0, 6.0]));
        assert_eq!(super::poly_indexed_slot_fact_for_test(37), vec![4, 5, 6]);
        assert_eq!(
            super::poly_indexed_value_fact_for_test(37),
            vec![4.0, 5.0, 6.0]
        );

        assert!(super::poly_indexed_slots_publish(37, &[8, 9]));
        assert!(super::poly_indexed_values_publish(37, &[8.0, 9.0]));
        assert_eq!(super::poly_indexed_slot_fact_for_test(37), vec![8, 9]);
        assert_eq!(super::poly_indexed_value_fact_for_test(37), vec![8.0, 9.0]);

        super::poly_inline_ic_clear(37);
        assert!(super::poly_indexed_slot_fact_for_test(37).is_empty());
        assert!(super::poly_indexed_value_fact_for_test(37).is_empty());
    }

    #[test]
    fn inline_ic_clear_empties_monomorphic_site_fact() {
        super::inline_ic_populate(23, 0x1111, 9);
        assert_eq!(super::inline_ic_fact_for_test(23), (0x1111, 9));

        super::inline_ic_clear(23);
        assert_eq!(super::inline_ic_fact_for_test(23), (0, 0));
    }
}

#[derive(Clone, Copy, Default)]
pub struct InlineIcLayout {
    pub slot_stride: i32,
    pub slot_payload_off: i32,
    pub object_shape_off: i32,
    pub object_shape_values_off: i32,
    pub vec_ptr_off: i32,
    pub value_size: i32,
    pub value_number_payload_off: i32,

    pub value_payload_off: i32,
    pub value_tag_number: i32,
    pub value_tag_boolean: i32,
    pub value_tag_string: i32,
    pub value_tag_object: i32,

    pub verified: bool,

    pub object_array_dense_off: i32,
    pub object_dense_elements_off: i32,
    pub vec_len_off: i32,
    pub vec_cap_off: i32,

    pub array_verified: bool,

    pub object_array_packed_all_safe_i64_off: i32,
    pub object_array_packed_off: i32,
    pub object_dense_doubles_off: i32,
    pub object_dense_i64_sidecar_valid_off: i32,
}

static INLINE_IC_LAYOUT: std::sync::RwLock<InlineIcLayout> =
    std::sync::RwLock::new(InlineIcLayout {
        slot_stride: 0,
        slot_payload_off: 0,
        object_shape_off: 0,
        object_shape_values_off: 0,
        vec_ptr_off: 0,
        value_size: 0,
        value_number_payload_off: 0,
        value_payload_off: 0,
        value_tag_number: 0,
        value_tag_boolean: 0,
        value_tag_string: 0,
        value_tag_object: 0,
        verified: false,
        object_array_dense_off: 0,
        object_dense_elements_off: 0,
        vec_len_off: 0,
        vec_cap_off: 0,
        array_verified: false,
        object_array_packed_all_safe_i64_off: 0,
        object_array_packed_off: 0,
        object_dense_doubles_off: 0,
        object_dense_i64_sidecar_valid_off: 0,
    });

pub fn set_inline_ic_layout(l: InlineIcLayout) {
    *INLINE_IC_LAYOUT.write().unwrap() = l;
}
pub fn inline_ic_layout() -> InlineIcLayout {
    *INLINE_IC_LAYOUT.read().unwrap()
}
pub fn inline_ic_enabled() -> bool {

    std::env::var("CRUFT_IC_INLINE")
        .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
        .unwrap_or(true)
        && inline_ic_layout().verified
}

pub fn inline_array_ic_enabled() -> bool {
    std::env::var("CRUFT_IC_INLINE")
        .map(|v| !(v == "0" || v.eq_ignore_ascii_case("false")))
        .unwrap_or(true)
        && inline_ic_layout().array_verified
}

fn residual_helper_frequency_counts(
) -> &'static std::sync::Mutex<std::collections::BTreeMap<(&'static str, i64), u64>> {
    static COUNTS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::BTreeMap<(&'static str, i64), u64>>,
    > = std::sync::OnceLock::new();
    COUNTS.get_or_init(|| std::sync::Mutex::new(std::collections::BTreeMap::new()))
}

fn residual_helper_frequency_trace(kind: &'static str, prop_name_idx: i64) {
    #[cfg(test)]
    {
        if residual_helper_frequency_force_for_test() {
            residual_helper_frequency_record(kind, prop_name_idx);
            return;
        }
    }
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ENABLED.get_or_init(|| deopt_env_truthy("CRUFT_LEJIT_RESIDUAL_HELPER_FREQUENCY_TRACE")) {
        return;
    }
    residual_helper_frequency_record(kind, prop_name_idx);
}

fn residual_helper_frequency_record(kind: &'static str, prop_name_idx: i64) {
    let Ok(mut counts) = residual_helper_frequency_counts().lock() else {
        return;
    };
    let count = counts.entry((kind, prop_name_idx)).or_insert(0);
    *count += 1;
    if count.is_power_of_two() || *count % 100_000 == 0 {
        eprintln!(
            "[lejit-residual-helper-frequency] kind={kind} prop_idx={prop_name_idx} count={count}"
        );
    }
}

#[cfg(test)]
fn residual_helper_frequency_force_flag_for_test() -> &'static std::sync::atomic::AtomicBool {
    static FORCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    &FORCE
}

#[cfg(test)]
fn residual_helper_frequency_force_for_test() -> bool {
    residual_helper_frequency_force_flag_for_test().load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(test)]
fn residual_helper_frequency_set_force_for_test(force: bool) {
    residual_helper_frequency_force_flag_for_test()
        .store(force, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
fn residual_helper_frequency_count_for_test(kind: &'static str, prop_name_idx: i64) -> u64 {
    residual_helper_frequency_counts()
        .lock()
        .ok()
        .and_then(|counts| counts.get(&(kind, prop_name_idx)).copied())
        .unwrap_or(0)
}

#[cfg(test)]
fn residual_helper_frequency_clear_for_test() {
    if let Ok(mut counts) = residual_helper_frequency_counts().lock() {
        counts.clear();
    }
}

pub type GetPropFn = extern "C" fn(i64, i64) -> i64;
pub type GetPropObjectFn = extern "C" fn(i64, i64) -> i64;
pub type GetPropObjectPayloadCellValidateFn = extern "C" fn(i64, i64, i64, i64) -> i64;
pub type GetPropObjectOrNullFn = extern "C" fn(i64, i64) -> i64;
pub type GetPropValueTagFn = extern "C" fn(i64, i64) -> i64;
pub type GetPropValueLaneFn = extern "C" fn(i64, i64) -> f64;
pub type GetPropStringFn = extern "C" fn(i64, i64) -> f64;
pub type GetPropTruthyFn = extern "C" fn(i64, i64) -> f64;
pub type MworGetPropFn = extern "C" fn(i64, i64) -> i64;
pub type StringPropStrictEqFn = extern "C" fn(i64, i64, i64) -> f64;
pub type EntryThisStringPropConstStrictEqFn = extern "C" fn(i64, i64, i64, i64) -> f64;
pub type AriaStringContentEqFn = extern "C" fn(i64, i64) -> f64;
pub type CallDirect2PropPredicateFn = extern "C" fn(i64, i64, i64, i64) -> i64;
pub type AriaParentPredicateFusionFn = extern "C" fn(i64, i64, i64, i64, i64, i64, i64) -> i64;
pub type LejitGeneratedValueFactCounterFn = extern "C" fn(i64, i64, i64);
pub type HelperCoercionRelationalLtFn = extern "C" fn(i64, f64) -> i64;
pub type HelperCoercionRelationalOpFn = extern "C" fn(f64, i64, i64) -> i64;

pub type TaggedValueCellCloneWriteFn = extern "C" fn(*const u8, *mut u8) -> i64;

pub type TaggedValueCellPercentHexStringFn = extern "C" fn(*const u8, *mut u8) -> i64;

pub type TaggedValueCellCallFn = extern "C" fn(*const u8, *const *const u8, i64, *mut u8) -> i64;

thread_local! {
    static ACTIVE_GETPROP_FN: std::cell::Cell<Option<GetPropFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_GETPROP_OBJECT_FN: std::cell::Cell<Option<GetPropObjectFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_GETPROP_OBJECT_PAYLOAD_CELL_VALIDATE_FN: std::cell::Cell<Option<GetPropObjectPayloadCellValidateFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_GETPROP_OBJECT_OR_NULL_FN: std::cell::Cell<Option<GetPropObjectOrNullFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_GETPROP_VALUE_TAG_FN: std::cell::Cell<Option<GetPropValueTagFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_GETPROP_VALUE_LANE_FN: std::cell::Cell<Option<GetPropValueLaneFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_GETPROP_STRING_FN: std::cell::Cell<Option<GetPropStringFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_GETPROP_TRUTHY_FN: std::cell::Cell<Option<GetPropTruthyFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_MWOR_GETPROP_FN: std::cell::Cell<Option<MworGetPropFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_PROP_STRICT_EQ_FN: std::cell::Cell<Option<StringPropStrictEqFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ENTRY_THIS_STRING_PROP_CONST_STRICT_EQ_FN: std::cell::Cell<Option<EntryThisStringPropConstStrictEqFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARIA_STRING_CONTENT_EQ_FN: std::cell::Cell<Option<AriaStringContentEqFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_PROP_PREDICATE_FN: std::cell::Cell<Option<CallDirect2PropPredicateFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARIA_PARENT_PREDICATE_FUSION_FN: std::cell::Cell<Option<AriaParentPredicateFusionFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_LEJIT_GENERATED_VALUE_FACT_COUNTER_FN: std::cell::Cell<Option<LejitGeneratedValueFactCounterFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HELPER_COERCION_RELATIONAL_LT_FN: std::cell::Cell<Option<HelperCoercionRelationalLtFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HELPER_COERCION_RELATIONAL_OP_FN: std::cell::Cell<Option<HelperCoercionRelationalOpFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_TAGGED_VALUE_CELL_CLONE_WRITE_FN: std::cell::Cell<Option<TaggedValueCellCloneWriteFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_TAGGED_VALUE_CELL_PERCENT_HEX_STRING_FN: std::cell::Cell<Option<TaggedValueCellPercentHexStringFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_TAGGED_VALUE_CELL_CALL_FN: std::cell::Cell<Option<TaggedValueCellCallFn>> =
        const { std::cell::Cell::new(None) };
    static ARIA_PARENT_PREDICATE_FUSION_BOUNDARY_TIMING:
        std::cell::RefCell<AriaParentPredicateFusionBoundaryTiming> =
            const { std::cell::RefCell::new(AriaParentPredicateFusionBoundaryTiming::new()) };
}

#[derive(Clone, Copy)]
struct AriaParentPredicateFusionBoundaryTiming {
    calls: u64,
    deopts: u64,
    false_rows: u64,
    true_rows: u64,
    total_ns: u128,
}

impl AriaParentPredicateFusionBoundaryTiming {
    const fn new() -> Self {
        Self {
            calls: 0,
            deopts: 0,
            false_rows: 0,
            true_rows: 0,
            total_ns: 0,
        }
    }
}

fn aria_parent_predicate_fusion_boundary_timing_enabled() -> bool {
    std::env::var_os("CRUFT_LEJIT_ARIA_PARENT_FUSION_BOUNDARY_TIMING").is_some()
}

fn aria_parent_predicate_fusion_stub_true_enabled() -> bool {
    std::env::var_os("CRUFT_LEJIT_ARIA_PARENT_FUSION_STUB_TRUE").is_some()
}

fn record_aria_parent_predicate_fusion_boundary_timing(result: i64, ns: u128) {
    if !aria_parent_predicate_fusion_boundary_timing_enabled() {
        return;
    }
    ARIA_PARENT_PREDICATE_FUSION_BOUNDARY_TIMING.with(|timing| {
        let mut t = timing.borrow_mut();
        t.calls = t.calls.saturating_add(1);
        match result {
            -1 => t.deopts = t.deopts.saturating_add(1),
            0 => t.false_rows = t.false_rows.saturating_add(1),
            _ => t.true_rows = t.true_rows.saturating_add(1),
        }
        t.total_ns = t.total_ns.saturating_add(ns);
        if t.calls <= 8 || t.calls.is_power_of_two() {
            let avg_total_ns = t.total_ns / t.calls as u128;
            eprintln!(
                "[aria-parent-fusion-boundary-timing] calls={} deopts={} false={} true={} avg_total_ns={}",
                t.calls, t.deopts, t.false_rows, t.true_rows, avg_total_ns
            );
        }
    });
}

pub fn set_active_getprop_fn(f: GetPropFn) {
    ACTIVE_GETPROP_FN.with(|c| c.set(Some(f)));
}

pub fn clear_active_getprop_fn() {
    ACTIVE_GETPROP_FN.with(|c| c.set(None));
}
pub fn set_active_getprop_object_fn(f: GetPropObjectFn) {
    ACTIVE_GETPROP_OBJECT_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_getprop_object_fn() {
    ACTIVE_GETPROP_OBJECT_FN.with(|c| c.set(None));
}
pub fn set_active_getprop_object_payload_cell_validate_fn(f: GetPropObjectPayloadCellValidateFn) {
    ACTIVE_GETPROP_OBJECT_PAYLOAD_CELL_VALIDATE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_getprop_object_payload_cell_validate_fn() {
    ACTIVE_GETPROP_OBJECT_PAYLOAD_CELL_VALIDATE_FN.with(|c| c.set(None));
}
pub fn set_active_getprop_object_or_null_fn(f: GetPropObjectOrNullFn) {
    ACTIVE_GETPROP_OBJECT_OR_NULL_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_getprop_object_or_null_fn() {
    ACTIVE_GETPROP_OBJECT_OR_NULL_FN.with(|c| c.set(None));
}
pub fn set_active_getprop_value_tag_fn(f: GetPropValueTagFn) {
    ACTIVE_GETPROP_VALUE_TAG_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_getprop_value_tag_fn() {
    ACTIVE_GETPROP_VALUE_TAG_FN.with(|c| c.set(None));
}
pub fn set_active_getprop_value_lane_fn(f: GetPropValueLaneFn) {
    ACTIVE_GETPROP_VALUE_LANE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_getprop_value_lane_fn() {
    ACTIVE_GETPROP_VALUE_LANE_FN.with(|c| c.set(None));
}
pub fn set_active_getprop_string_fn(f: GetPropStringFn) {
    ACTIVE_GETPROP_STRING_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_getprop_string_fn() {
    ACTIVE_GETPROP_STRING_FN.with(|c| c.set(None));
}
pub fn set_active_getprop_truthy_fn(f: GetPropTruthyFn) {
    ACTIVE_GETPROP_TRUTHY_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_getprop_truthy_fn() {
    ACTIVE_GETPROP_TRUTHY_FN.with(|c| c.set(None));
}
pub fn set_active_mwor_getprop_fn(f: MworGetPropFn) {
    ACTIVE_MWOR_GETPROP_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_mwor_getprop_fn() {
    ACTIVE_MWOR_GETPROP_FN.with(|c| c.set(None));
}
pub fn set_active_string_prop_strict_eq_fn(f: StringPropStrictEqFn) {
    ACTIVE_STRING_PROP_STRICT_EQ_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_entry_this_string_prop_const_strict_eq_fn(f: EntryThisStringPropConstStrictEqFn) {
    ACTIVE_ENTRY_THIS_STRING_PROP_CONST_STRICT_EQ_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_string_prop_strict_eq_fn() {
    ACTIVE_STRING_PROP_STRICT_EQ_FN.with(|c| c.set(None));
}
pub fn clear_active_entry_this_string_prop_const_strict_eq_fn() {
    ACTIVE_ENTRY_THIS_STRING_PROP_CONST_STRICT_EQ_FN.with(|c| c.set(None));
}
pub fn set_active_aria_string_content_eq_fn(f: AriaStringContentEqFn) {
    ACTIVE_ARIA_STRING_CONTENT_EQ_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_aria_string_content_eq_fn() {
    ACTIVE_ARIA_STRING_CONTENT_EQ_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_prop_predicate_fn(f: CallDirect2PropPredicateFn) {
    ACTIVE_CALL_DIRECT2_PROP_PREDICATE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_prop_predicate_fn() {
    ACTIVE_CALL_DIRECT2_PROP_PREDICATE_FN.with(|c| c.set(None));
}
pub fn set_active_aria_parent_predicate_fusion_fn(f: AriaParentPredicateFusionFn) {
    ACTIVE_ARIA_PARENT_PREDICATE_FUSION_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_aria_parent_predicate_fusion_fn() {
    ACTIVE_ARIA_PARENT_PREDICATE_FUSION_FN.with(|c| c.set(None));
}
pub fn set_active_lejit_generated_value_fact_counter_fn(f: LejitGeneratedValueFactCounterFn) {
    ACTIVE_LEJIT_GENERATED_VALUE_FACT_COUNTER_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_lejit_generated_value_fact_counter_fn() {
    ACTIVE_LEJIT_GENERATED_VALUE_FACT_COUNTER_FN.with(|c| c.set(None));
}

pub fn set_active_helper_coercion_relational_lt_fn(f: HelperCoercionRelationalLtFn) {
    ACTIVE_HELPER_COERCION_RELATIONAL_LT_FN.with(|c| c.set(Some(f)));
}

pub fn clear_active_helper_coercion_relational_lt_fn() {
    ACTIVE_HELPER_COERCION_RELATIONAL_LT_FN.with(|c| c.set(None));
}

pub fn set_active_helper_coercion_relational_op_fn(f: HelperCoercionRelationalOpFn) {
    ACTIVE_HELPER_COERCION_RELATIONAL_OP_FN.with(|c| c.set(Some(f)));
}

pub fn clear_active_helper_coercion_relational_op_fn() {
    ACTIVE_HELPER_COERCION_RELATIONAL_OP_FN.with(|c| c.set(None));
}

pub fn set_active_tagged_value_cell_clone_write_fn(f: TaggedValueCellCloneWriteFn) {
    ACTIVE_TAGGED_VALUE_CELL_CLONE_WRITE_FN.with(|c| c.set(Some(f)));
}

pub fn clear_active_tagged_value_cell_clone_write_fn() {
    ACTIVE_TAGGED_VALUE_CELL_CLONE_WRITE_FN.with(|c| c.set(None));
}

pub fn set_active_tagged_value_cell_percent_hex_string_fn(f: TaggedValueCellPercentHexStringFn) {
    ACTIVE_TAGGED_VALUE_CELL_PERCENT_HEX_STRING_FN.with(|c| c.set(Some(f)));
}

pub fn clear_active_tagged_value_cell_percent_hex_string_fn() {
    ACTIVE_TAGGED_VALUE_CELL_PERCENT_HEX_STRING_FN.with(|c| c.set(None));
}

pub fn replace_active_tagged_value_cell_percent_hex_string_fn(
    f: Option<TaggedValueCellPercentHexStringFn>,
) -> Option<TaggedValueCellPercentHexStringFn> {
    ACTIVE_TAGGED_VALUE_CELL_PERCENT_HEX_STRING_FN.with(|c| c.replace(f))
}

pub fn set_active_tagged_value_cell_call_fn(f: TaggedValueCellCallFn) {
    ACTIVE_TAGGED_VALUE_CELL_CALL_FN.with(|c| c.set(Some(f)));
}

pub fn clear_active_tagged_value_cell_call_fn() {
    ACTIVE_TAGGED_VALUE_CELL_CALL_FN.with(|c| c.set(None));
}

pub fn replace_active_tagged_value_cell_call_fn(
    f: Option<TaggedValueCellCallFn>,
) -> Option<TaggedValueCellCallFn> {
    ACTIVE_TAGGED_VALUE_CELL_CALL_FN.with(|c| c.replace(f))
}

pub extern "C" fn jit_lejit_generated_value_fact_counter(
    site_pc: i64,
    fact_consumers: i64,
    fallbacks: i64,
) {
    if let Some(f) = ACTIVE_LEJIT_GENERATED_VALUE_FACT_COUNTER_FN.with(|c| c.get()) {
        f(site_pc, fact_consumers, fallbacks);
    }
}

#[no_mangle]
pub extern "C" fn jit_helper_coercion_relational_lt(object_payload: i64, rhs: f64) -> i64 {
    ACTIVE_HELPER_COERCION_RELATIONAL_LT_FN
        .with(|c| c.get())
        .map(|f| f(object_payload, rhs))
        .unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn jit_helper_coercion_relational_op(
    lhs: f64,
    object_payload: i64,
    op_code: i64,
) -> i64 {
    ACTIVE_HELPER_COERCION_RELATIONAL_OP_FN
        .with(|c| c.get())
        .map(|f| f(lhs, object_payload, op_code))
        .unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn jit_tagged_value_cell_clone_write(input: *const u8, output: *mut u8) -> i64 {
    ACTIVE_TAGGED_VALUE_CELL_CLONE_WRITE_FN
        .with(|c| c.get())
        .map(|f| f(input, output))
        .unwrap_or(1)
}

#[no_mangle]
pub extern "C" fn jit_tagged_value_cell_percent_hex_string(
    input: *const u8,
    output: *mut u8,
) -> i64 {
    ACTIVE_TAGGED_VALUE_CELL_PERCENT_HEX_STRING_FN
        .with(|c| c.get())
        .map(|f| f(input, output))
        .unwrap_or(1)
}

#[no_mangle]
pub extern "C" fn jit_tagged_value_cell_call(
    callee: *const u8,
    args: *const *const u8,
    argc: i64,
    output: *mut u8,
) -> i64 {
    ACTIVE_TAGGED_VALUE_CELL_CALL_FN
        .with(|c| c.get())
        .map(|f| f(callee, args, argc, output))
        .unwrap_or(1)
}

pub type NewObjectFn = extern "C" fn(i64) -> i64;
pub type NewArrayFn = extern "C" fn() -> i64;
pub type InitIndexFn = extern "C" fn(i64, i64, i64, f64);
pub type InitPropObjectFn = extern "C" fn(i64, i64, i64);
pub type InitPropValueFn = extern "C" fn(i64, i64, i64, f64);
pub type InitPropNullFn = extern "C" fn(i64, i64);
pub type SetIndexValueFn = extern "C" fn(i64, i64, i64, f64);
thread_local! {
    static ACTIVE_NEWOBJECT_FN: std::cell::Cell<Option<NewObjectFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_NEWARRAY_FN: std::cell::Cell<Option<NewArrayFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_INITINDEX_FN: std::cell::Cell<Option<InitIndexFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_INITPROP_OBJECT_FN: std::cell::Cell<Option<InitPropObjectFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_INITPROP_VALUE_FN: std::cell::Cell<Option<InitPropValueFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_INITPROP_NULL_FN: std::cell::Cell<Option<InitPropNullFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SETINDEX_VALUE_FN: std::cell::Cell<Option<SetIndexValueFn>> =
        const { std::cell::Cell::new(None) };
}
pub fn set_active_newobject_fn(f: NewObjectFn) {
    ACTIVE_NEWOBJECT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_newarray_fn(f: NewArrayFn) {
    ACTIVE_NEWARRAY_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_initindex_fn(f: InitIndexFn) {
    ACTIVE_INITINDEX_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_initprop_object_fn(f: InitPropObjectFn) {
    ACTIVE_INITPROP_OBJECT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_initprop_value_fn(f: InitPropValueFn) {
    ACTIVE_INITPROP_VALUE_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_initprop_null_fn(f: InitPropNullFn) {
    ACTIVE_INITPROP_NULL_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_setindex_value_fn(f: SetIndexValueFn) {
    ACTIVE_SETINDEX_VALUE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_newobject_fn() {
    ACTIVE_NEWOBJECT_FN.with(|c| c.set(None));
}
pub fn clear_active_newarray_fn() {
    ACTIVE_NEWARRAY_FN.with(|c| c.set(None));
}
pub fn clear_active_initindex_fn() {
    ACTIVE_INITINDEX_FN.with(|c| c.set(None));
}
pub fn clear_active_initprop_object_fn() {
    ACTIVE_INITPROP_OBJECT_FN.with(|c| c.set(None));
}
pub fn clear_active_initprop_value_fn() {
    ACTIVE_INITPROP_VALUE_FN.with(|c| c.set(None));
}
pub fn clear_active_initprop_null_fn() {
    ACTIVE_INITPROP_NULL_FN.with(|c| c.set(None));
}
pub fn clear_active_setindex_value_fn() {
    ACTIVE_SETINDEX_VALUE_FN.with(|c| c.set(None));
}
#[no_mangle]
pub extern "C" fn jit_new_object(capacity: i64) -> i64 {
    if let Some(f) = ACTIVE_NEWOBJECT_FN.with(|c| c.get()) {
        f(capacity)
    } else {
        0
    }
}
#[no_mangle]
pub extern "C" fn jit_new_array() -> i64 {
    if let Some(f) = ACTIVE_NEWARRAY_FN.with(|c| c.get()) {
        f()
    } else {
        0
    }
}
#[no_mangle]
pub extern "C" fn jit_initindex_on_array(
    receiver_idx: i64,
    index_i64: i64,
    value_tag: i64,
    value_lane: f64,
) {
    if let Some(f) = ACTIVE_INITINDEX_FN.with(|c| c.get()) {
        f(receiver_idx, index_i64, value_tag, value_lane)
    }
}
#[no_mangle]
pub extern "C" fn jit_initprop_object_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value_obj_idx: i64,
) {
    if let Some(f) = ACTIVE_INITPROP_OBJECT_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx, value_obj_idx)
    }
}
#[no_mangle]
pub extern "C" fn jit_initprop_value_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value_tag: i64,
    value_lane: f64,
) {
    if let Some(f) = ACTIVE_INITPROP_VALUE_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx, value_tag, value_lane)
    }
}
#[no_mangle]
pub extern "C" fn jit_setindex_value_on_object(
    receiver_idx: i64,
    index_i64: i64,
    value_tag: i64,
    value_lane: f64,
) {
    if let Some(f) = ACTIVE_SETINDEX_VALUE_FN.with(|c| c.get()) {
        f(receiver_idx, index_i64, value_tag, value_lane)
    }
}
#[no_mangle]
pub extern "C" fn jit_initprop_null_on_object(receiver_idx: i64, prop_name_idx: i64) {
    if let Some(f) = ACTIVE_INITPROP_NULL_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx)
    }
}

thread_local! {
    pub static CURRENT_RUNTIME: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub static CURRENT_PROTO: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

static GETPROP_HELPER_CALL_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub fn set_current_runtime(rt_ptr: usize) {
    CURRENT_RUNTIME.with(|c| c.set(rt_ptr));
}
pub fn clear_current_runtime() {
    CURRENT_RUNTIME.with(|c| c.set(0));
}
pub fn get_current_runtime() -> usize {
    CURRENT_RUNTIME.with(|c| c.get())
}

#[track_caller]
pub fn set_current_proto(proto_ptr: usize) {
    if proto_ptr != 0 && std::env::var_os("CRUFT_LEJIT_HELPER_CONSTANT_TRACE").is_some() {
        let caller = std::panic::Location::caller();
        eprintln!(
            "[lejit-current-proto-set] ptr=0x{:x} caller={}:{}",
            proto_ptr,
            caller.file(),
            caller.line()
        );
    }
    CURRENT_PROTO.with(|c| c.set(proto_ptr));
}
pub fn clear_current_proto() {
    CURRENT_PROTO.with(|c| c.set(0));
}
pub fn get_current_proto() -> usize {
    CURRENT_PROTO.with(|c| c.get())
}

#[no_mangle]
pub extern "C" fn jit_getprop_on_object(receiver_idx: i64, prop_name_idx: i64) -> i64 {
    residual_helper_frequency_trace("getprop-object", prop_name_idx);
    if deopt_env_truthy("CRUFT_LEJIT_GETPROP_HELPER_COUNT") {
        let n = GETPROP_HELPER_CALL_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[getprop-helper-count] calls={n}");
        }
    }
    if let Some(f) = ACTIVE_GETPROP_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx)
    } else {

        (receiver_idx << 8) ^ prop_name_idx
    }
}

#[no_mangle]
pub extern "C" fn jit_getprop_number_f64_on_object(receiver_idx: i64, prop_name_idx: i64) -> f64 {
    residual_helper_frequency_trace("getprop-number", prop_name_idx);
    call_getprop_number_f64_on_object(receiver_idx, prop_name_idx)
}

#[no_mangle]
pub extern "C" fn jit_getprop_number_f64_on_object_sentinel(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> f64 {
    call_getprop_number_f64_on_object_sentinel(receiver_idx, prop_name_idx)
}

#[no_mangle]
pub extern "C" fn jit_getprop_number_f64_on_object_with_deopt_site(
    receiver_idx: i64,
    prop_name_idx: i64,
    site_id: i64,
    frame_base: i64,
) -> f64 {
    residual_helper_frequency_trace("getprop-number-deopt", prop_name_idx);
    let value = call_getprop_number_f64_on_object_sentinel(receiver_idx, prop_name_idx);
    if value.is_nan() {
        let sentinel = deopt_trip_with_frame_base(site_id, 0, 0, 0, 0, 0, 0, 0, 0, frame_base);
        return sentinel as f64;
    }
    value
}

#[no_mangle]
pub extern "C" fn jit_getprop_object_on_object(receiver_idx: i64, prop_name_idx: i64) -> i64 {
    residual_helper_frequency_trace("getprop-object-payload", prop_name_idx);
    if let Some(f) = ACTIVE_GETPROP_OBJECT_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx)
    } else {

        (receiver_idx << 8) ^ prop_name_idx
    }
}

#[no_mangle]
pub extern "C" fn jit_getprop_object_on_object_with_deopt_site(
    receiver_idx: i64,
    prop_name_idx: i64,
    site_id: i64,
    frame_base: i64,
) -> i64 {
    residual_helper_frequency_trace("getprop-object-deopt", prop_name_idx);
    if take_exact_helper_deopt_force(site_id) {
        return deopt_trip_with_frame_base(site_id, 0, 0, 0, 0, 0, 0, 0, 0, frame_base);
    }
    let value = jit_getprop_object_on_object(receiver_idx, prop_name_idx);
    if value == 0 {
        return deopt_trip_with_frame_base(site_id, 0, 0, 0, 0, 0, 0, 0, 0, frame_base);
    }
    value
}

#[no_mangle]
pub extern "C" fn jit_getprop_object_or_null_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
) -> i64 {
    residual_helper_frequency_trace("getprop-object-or-null", prop_name_idx);
    if let Some(f) = ACTIVE_GETPROP_OBJECT_OR_NULL_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx)
    } else {

        (receiver_idx << 8) ^ prop_name_idx
    }
}

#[no_mangle]
pub extern "C" fn jit_getprop_value_tag_on_object(receiver_idx: i64, prop_name_idx: i64) -> i64 {
    residual_helper_frequency_trace("getprop-value-tag", prop_name_idx);
    ACTIVE_GETPROP_VALUE_TAG_FN
        .with(|c| c.get())
        .map(|f| f(receiver_idx, prop_name_idx))
        .unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn jit_getprop_value_lane_on_object(receiver_idx: i64, prop_name_idx: i64) -> f64 {
    residual_helper_frequency_trace("getprop-value-lane", prop_name_idx);
    ACTIVE_GETPROP_VALUE_LANE_FN
        .with(|c| c.get())
        .map(|f| f(receiver_idx, prop_name_idx))
        .unwrap_or(f64::NAN)
}

#[no_mangle]
pub extern "C" fn jit_getprop_string_on_object(receiver_idx: i64, prop_name_idx: i64) -> f64 {
    let timing_start = getprop_string_timing_enabled().then(std::time::Instant::now);
    residual_helper_frequency_trace("getprop-string", prop_name_idx);
    let result = if let Some(f) = ACTIVE_GETPROP_STRING_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx)
    } else {
        f64::NAN
    };
    if let Some(start) = timing_start {
        record_getprop_string_timing(
            prop_name_idx,
            getprop_object_payload_cell_elapsed_ns(start),
            result,
        );
    }
    result
}

#[no_mangle]
pub extern "C" fn jit_getprop_truthy_on_object(receiver_idx: i64, prop_name_idx: i64) -> f64 {
    residual_helper_frequency_trace("getprop-truthy", prop_name_idx);
    if let Some(f) = ACTIVE_GETPROP_TRUTHY_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx)
    } else if ((receiver_idx << 8) ^ prop_name_idx) != 0 {
        1.0
    } else {
        0.0
    }
}

#[no_mangle]
pub extern "C" fn jit_mwor_getprop_on_object(receiver_idx: i64, prop_name_idx: i64) -> i64 {
    if let Some(f) = ACTIVE_MWOR_GETPROP_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx)
    } else {
        (receiver_idx << 8) ^ prop_name_idx
    }
}

#[no_mangle]
pub extern "C" fn jit_string_prop_strict_eq(lhs_idx: i64, rhs_idx: i64, prop_name_idx: i64) -> f64 {
    ACTIVE_STRING_PROP_STRICT_EQ_FN
        .with(|c| c.get())
        .map(|f| f(lhs_idx, rhs_idx, prop_name_idx))
        .unwrap_or(0.0)
}

#[no_mangle]
pub extern "C" fn jit_entry_this_string_prop_const_strict_eq(
    receiver_idx: i64,
    prop_name_idx: i64,
    ptr: i64,
    len: i64,
) -> f64 {
    ACTIVE_ENTRY_THIS_STRING_PROP_CONST_STRICT_EQ_FN
        .with(|c| c.get())
        .map(|f| f(receiver_idx, prop_name_idx, ptr, len))
        .unwrap_or(0.0)
}

#[no_mangle]
pub extern "C" fn jit_aria_string_content_eq(lhs_payload: i64, rhs_payload: i64) -> f64 {
    ACTIVE_ARIA_STRING_CONTENT_EQ_FN
        .with(|c| c.get())
        .map(|f| f(lhs_payload, rhs_payload))
        .unwrap_or(0.0)
}

pub type GetIndexFn = extern "C" fn(i64, i64) -> f64;
pub type GetIndexObjFn = extern "C" fn(i64, i64) -> i64;
pub type GetIndexSymbolObjFn = extern "C" fn(i64, i64) -> i64;
pub type ForInKeysObjectFn = extern "C" fn(i64) -> i64;
pub type InOwnedStringKeyFn = extern "C" fn(i64, i64) -> i64;
pub type IndexedPrototypeEpochFn = extern "C" fn() -> i64;
pub type ArrayPushMethodEpochFn = extern "C" fn() -> i64;

thread_local! {
    static ACTIVE_GETINDEX_FN: std::cell::Cell<Option<GetIndexFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_GETINDEX_OBJ_FN: std::cell::Cell<Option<GetIndexObjFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_GETINDEX_SYMBOL_OBJ_FN: std::cell::Cell<Option<GetIndexSymbolObjFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_FOR_IN_KEYS_OBJECT_FN: std::cell::Cell<Option<ForInKeysObjectFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_IN_OWNED_STRING_KEY_FN: std::cell::Cell<Option<InOwnedStringKeyFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_INDEXED_PROTOTYPE_EPOCH_FN: std::cell::Cell<Option<IndexedPrototypeEpochFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_PUSH_METHOD_EPOCH_FN: std::cell::Cell<Option<ArrayPushMethodEpochFn>> =
        const { std::cell::Cell::new(None) };
}

static GETINDEX_HELPER_CALL_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static SETPROP_STATUS_HELPER_CALL_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

fn deopt_env_truthy(name: &str) -> bool {
    std::env::var(name)
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

pub fn set_active_getindex_fn(f: GetIndexFn) {
    ACTIVE_GETINDEX_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_getindex_obj_fn(f: GetIndexObjFn) {
    ACTIVE_GETINDEX_OBJ_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_getindex_symbol_obj_fn(f: GetIndexSymbolObjFn) {
    ACTIVE_GETINDEX_SYMBOL_OBJ_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_for_in_keys_object_fn(f: ForInKeysObjectFn) {
    ACTIVE_FOR_IN_KEYS_OBJECT_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_in_owned_string_key_fn(f: InOwnedStringKeyFn) {
    ACTIVE_IN_OWNED_STRING_KEY_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_indexed_prototype_epoch_fn(f: IndexedPrototypeEpochFn) {
    ACTIVE_INDEXED_PROTOTYPE_EPOCH_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_array_push_method_epoch_fn(f: ArrayPushMethodEpochFn) {
    ACTIVE_ARRAY_PUSH_METHOD_EPOCH_FN.with(|c| c.set(Some(f)));
}

pub fn clear_active_getindex_fn() {
    ACTIVE_GETINDEX_FN.with(|c| c.set(None));
}

pub fn clear_active_getindex_obj_fn() {
    ACTIVE_GETINDEX_OBJ_FN.with(|c| c.set(None));
}

pub fn clear_active_getindex_symbol_obj_fn() {
    ACTIVE_GETINDEX_SYMBOL_OBJ_FN.with(|c| c.set(None));
}

pub fn clear_active_for_in_keys_object_fn() {
    ACTIVE_FOR_IN_KEYS_OBJECT_FN.with(|c| c.set(None));
}

#[no_mangle]
pub extern "C" fn jit_getindex_on_object(receiver_idx: i64, index_i64: i64) -> f64 {
    if deopt_env_truthy("CRUFT_LEJIT_GETINDEX_HELPER_COUNT") {
        let n = GETINDEX_HELPER_CALL_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[getindex-helper-count] calls={n}");
        }
    }
    if let Some(f) = ACTIVE_GETINDEX_FN.with(|c| c.get()) {
        f(receiver_idx, index_i64)
    } else {

        ((receiver_idx << 8) ^ index_i64) as f64
    }
}

#[no_mangle]
pub extern "C" fn jit_getindex_number_f64_on_object_with_deopt_site(
    receiver_idx: i64,
    index_i64: i64,
    site_id: i64,
    frame_base: i64,
) -> f64 {
    let value = jit_getindex_on_object(receiver_idx, index_i64);
    if value.is_nan() {
        let sentinel = deopt_trip_with_frame_base(site_id, 0, 0, 0, 0, 0, 0, 0, 0, frame_base);
        return f64::from_bits(sentinel as u64);
    }
    value
}

#[no_mangle]
pub extern "C" fn jit_getindex_obj_on_object(receiver_idx: i64, index_i64: i64) -> i64 {
    if let Some(f) = ACTIVE_GETINDEX_OBJ_FN.with(|c| c.get()) {
        f(receiver_idx, index_i64)
    } else {

        (receiver_idx << 8) ^ index_i64
    }
}

#[no_mangle]
pub extern "C" fn jit_getindex_obj_on_object_with_deopt_site(
    receiver_idx: i64,
    index_i64: i64,
    site_id: i64,
    frame_base: i64,
) -> i64 {
    let value = jit_getindex_obj_on_object(receiver_idx, index_i64);
    if value == 0 {
        return deopt_trip_with_frame_base(site_id, 0, 0, 0, 0, 0, 0, 0, 0, frame_base);
    }
    value
}

#[no_mangle]
pub extern "C" fn jit_getindex_symbol_obj_on_object(receiver_idx: i64, symbol_ptr: i64) -> i64 {
    if let Some(f) = ACTIVE_GETINDEX_SYMBOL_OBJ_FN.with(|c| c.get()) {
        f(receiver_idx, symbol_ptr)
    } else {

        receiver_idx ^ symbol_ptr
    }
}

#[no_mangle]
pub extern "C" fn jit_for_in_keys_object(receiver_idx: i64) -> i64 {
    if let Some(f) = ACTIVE_FOR_IN_KEYS_OBJECT_FN.with(|c| c.get()) {
        f(receiver_idx)
    } else {

        receiver_idx ^ 0x5f17_0001
    }
}

#[no_mangle]
pub extern "C" fn jit_in_owned_string_key_on_object(key_payload: i64, receiver_idx: i64) -> i64 {
    if let Some(f) = ACTIVE_IN_OWNED_STRING_KEY_FN.with(|c| c.get()) {
        f(key_payload, receiver_idx)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_indexed_prototype_epoch() -> i64 {
    ACTIVE_INDEXED_PROTOTYPE_EPOCH_FN
        .with(|c| c.get())
        .map(|f| f())
        .unwrap_or(1)
}

#[no_mangle]
pub extern "C" fn jit_array_push_method_epoch() -> i64 {
    ACTIVE_ARRAY_PUSH_METHOD_EPOCH_FN
        .with(|c| c.get())
        .map(|f| f())
        .unwrap_or(1)
}

pub type ObjectLengthFn = extern "C" fn(i64) -> f64;

thread_local! {
    static ACTIVE_OBJECT_LENGTH_FN: std::cell::Cell<Option<ObjectLengthFn>> =
        const { std::cell::Cell::new(None) };
}

static OBJECT_LENGTH_HELPER_CALL_COUNT: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

pub fn set_active_object_length_fn(f: ObjectLengthFn) {
    ACTIVE_OBJECT_LENGTH_FN.with(|c| c.set(Some(f)));
}

pub fn clear_active_object_length_fn() {
    ACTIVE_OBJECT_LENGTH_FN.with(|c| c.set(None));
}

pub fn call_object_length(obj_id: i64) -> f64 {
    if deopt_env_truthy("CRUFT_LEJIT_OBJECT_LENGTH_HELPER_COUNT") {
        let n =
            OBJECT_LENGTH_HELPER_CALL_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[object-length-helper-count] calls={n}");
        }
    }
    if let Some(f) = ACTIVE_OBJECT_LENGTH_FN.with(|c| c.get()) {
        f(obj_id)
    } else {
        f64::NAN
    }
}

pub type StringLenFn = extern "C" fn(i64) -> f64;
pub type StringCharCodeAtFn = extern "C" fn(i64, i64) -> f64;
pub type StringIndexOfFn = extern "C" fn(i64, i64, i64) -> f64;
pub type StringFromCharCodeFn = extern "C" fn(f64) -> f64;
pub type StringFromCodePointFn = extern "C" fn(f64) -> f64;
pub type CapturedUpvalueStringFromCodePointFn = extern "C" fn(i64) -> f64;
pub type StringCtorFn = extern "C" fn(f64) -> f64;
pub type PrimitiveNumberToRadixStringFn = extern "C" fn(f64, f64) -> f64;
pub type StringLiteralFn = extern "C" fn(i64, i64) -> f64;
pub type StringLocalConstStrictEqFn = extern "C" fn(f64, i64, i64) -> f64;
pub type StringLocalStrictEqFn = extern "C" fn(f64, f64) -> f64;
pub type CapturedUpvalueStringConstStrictEqFn = extern "C" fn(i64, i64, i64) -> i64;
pub type OwnedStringResultLenFn = extern "C" fn(f64) -> f64;
pub type EntryOwnedStringReturnFinalizeFn = extern "C" fn(f64) -> f64;
pub type OwnedStringResultLenI64Fn = extern "C" fn(f64) -> i64;
pub type OwnedStringResultCharCodeAtFn = extern "C" fn(f64, i64) -> f64;
pub type OwnedStringResultDirectDataPtrFn = extern "C" fn(f64) -> i64;
pub type OwnedStringResultDirectLenFn = extern "C" fn(f64) -> i64;
pub type ScannerCharCodeIsDigitPairFn = extern "C" fn(i64, i64, f64) -> f64;
pub type Site874TokenFinalizationStringConsumersFn = extern "C" fn(f64) -> i64;
pub type Site874WordRunContinuationPackFn = extern "C" fn(f64, f64, f64) -> i64;
pub type ScannerMarkerCountContinuationPackFn = extern "C" fn(f64, f64, f64) -> i64;
pub type IdentifierKeywordContinuationPackFn = extern "C" fn(f64, f64, f64, f64) -> i64;
pub type NumericLiteralContinuationPackFn = extern "C" fn(f64, f64, f64) -> i64;
pub type WhitespaceCommentScannerPackFn = extern "C" fn(f64, f64, f64) -> i64;
pub type StringConcatOwnedResultFn = extern "C" fn(f64, f64) -> f64;
pub type StringConcatOwnedResultWritebackFn = extern "C" fn(f64, f64) -> f64;

pub type StringConcatOwnedValueFn = extern "C" fn(f64, f64) -> f64;
pub type StringConcatOwnedValueWritebackFn = extern "C" fn(f64, f64) -> f64;
pub type StringBuilderRowLiteralLocalModLiteralLocalFn =
    extern "C" fn(f64, f64, f64, f64, f64, i64, i64, i64, i64, i64, i64, i64, i64) -> f64;
pub type CapturedUpvalueStringAddFn = extern "C" fn(f64, i64) -> f64;
pub type CapturedStringCharCodeAtFn = extern "C" fn(i64, f64) -> f64;
pub type CapturedStringCharCodeAtUpvalueIndexFn = extern "C" fn(i64, i64) -> f64;
pub type CapturedCharCodeEqAdvanceFn = extern "C" fn(i64, i64, i64, i64, f64) -> f64;
pub type CapturedCharCodeEqAdvanceI64Fn = extern "C" fn(i64, i64, i64, i64, i64) -> f64;
pub type CapturedAsciiIdentAdvanceFn = extern "C" fn(i64, i64, i64, i64) -> f64;
pub type CapturedNumericSetFn = extern "C" fn(i64, f64);
pub type CapturedNumericGetFn = extern "C" fn(i64) -> f64;

pub type GetIndexStringFn = extern "C" fn(i64, i64) -> f64;
pub type GetPropNumberF64Fn = extern "C" fn(i64, i64) -> f64;

pub type RegexpExecIcFn = extern "C" fn(i64, f64) -> i64;

pub type RegexpTestIcFn = extern "C" fn(i64, f64) -> f64;

pub type RegexpExecGlobalObjectOrNullIcFn = extern "C" fn(i64, f64) -> i64;

pub type RegexpMatchLengthCountFn = extern "C" fn(i64, f64) -> f64;
pub const REGEXP_EXEC_DEOPT_SENTINEL: i64 = -1;
pub const REGEXP_EXEC_NORMAL_NULL_SENTINEL: i64 = -2;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegexpExecIcResultKind {
    ObjectId,
    NormalNull,
    Deopt,
}
pub fn regexp_exec_ic_result_kind(result: i64) -> RegexpExecIcResultKind {
    match result {
        REGEXP_EXEC_DEOPT_SENTINEL => RegexpExecIcResultKind::Deopt,
        REGEXP_EXEC_NORMAL_NULL_SENTINEL => RegexpExecIcResultKind::NormalNull,
        _ if result >= 0 => RegexpExecIcResultKind::ObjectId,
        _ => RegexpExecIcResultKind::Deopt,
    }
}

pub type ToNumberIndexFn = extern "C" fn(i64, i64) -> f64;
pub type StringCommaIfTruthyFn = extern "C" fn(f64) -> f64;
pub type StringRepeatFn = extern "C" fn(f64, f64) -> f64;
pub type ArrayJoinOwnedResultFn = extern "C" fn(i64, f64) -> f64;
pub type StringLiteralConcatValueFn = extern "C" fn(i64, i64, f64) -> f64;
pub type StringConcatValueOwnedFn = extern "C" fn(f64, f64) -> f64;
pub type StringConcatOwnedValuePreserveRightFn = extern "C" fn(f64, f64) -> f64;
pub type StringAppendPrimitiveCodeUnitFn = extern "C" fn(f64, i64, i64) -> f64;
pub type StringAppendPrimitiveDirectAsciiCodeUnitFn =
    extern "C" fn(f64, i64, i64, i64, i64, i64) -> f64;
pub type PrimitiveStringAsciiIdentRunLenFn = extern "C" fn(i64, i64) -> i64;
pub type StringAppendPrimitiveAsciiIdentRunFn = extern "C" fn(f64, i64, i64, i64) -> f64;
pub type PrimitiveStringAsciiNonIdentGt32RunLenFn = extern "C" fn(i64, i64) -> i64;
pub type StringAppendPrimitiveAsciiNonIdentGt32RunFn = extern "C" fn(f64, i64, i64, i64) -> f64;
pub type StringFnv1aUpdateOwnedValueFn = extern "C" fn(f64, f64) -> f64;
pub type StringDirectKindFn = extern "C" fn(i64) -> i64;
pub type StringDirectDataPtrFn = extern "C" fn(i64) -> i64;
pub type StringDirectLenFn = extern "C" fn(i64) -> i64;
pub type CssSite813HashUnitTraceFn = extern "C" fn(i64, i64, i64);
pub type CssSite813HashStoreTraceFn = extern "C" fn(i64, i64, i64);
pub type CssSite813CharcodeGateTraceFn = extern "C" fn(i64, i64, i64, i64, i64);
pub type PrimitiveStringIndexOwnedFn = extern "C" fn(i64, i64) -> f64;
pub type CwcStringPropLenFn = extern "C" fn(i64, i64) -> f64;
pub type CwcBooleanPropAsNumberFn = extern "C" fn(i64, i64) -> f64;
pub type DirectCallObjPropAddConstFn = extern "C" fn(i64, i64, i64, f64) -> f64;
pub type ArrayPush1Fn = extern "C" fn(i64, f64) -> f64;

pub type ArrayPush1StatusFn = extern "C" fn(i64, f64) -> i64;
pub type ArrayPush1ObjFn = extern "C" fn(i64, i64) -> f64;
pub type ArrayPush1ObjStatusFn = extern "C" fn(i64, i64) -> i64;
pub type ArrayPush1OwnedStringFn = extern "C" fn(i64, f64) -> f64;
pub type ArrayPush1OwnedStringStatusFn = extern "C" fn(i64, f64) -> i64;
pub type ArrayPush1LiteralConcatValueFn = extern "C" fn(i64, i64, i64, f64) -> f64;
pub type ArrayPush1LiteralConcatValueNoStoreFn = extern "C" fn(i64, i64, i64, f64) -> f64;
pub type ArrayPush1LiteralConcatI64NoStoreFn = extern "C" fn(i64, i64, i64) -> f64;
pub type ArrayPush1LiteralConcatI64NoLenUpdateFn = extern "C" fn(i64, i64, i64, i64) -> f64;
pub type ArrayVirtualLengthReadFn = extern "C" fn(i64) -> i64;
pub type ArrayVirtualLengthWritebackFn = extern "C" fn(i64, i64) -> f64;
pub type ArrayPopFn = extern "C" fn(i64) -> f64;
pub type ArrayPopObjFn = extern "C" fn(i64) -> i64;
pub type ArrayIsArrayFn = extern "C" fn(i64) -> f64;
pub type TypedArrayDataPtrFn = extern "C" fn(i64) -> i64;
pub type TypedArrayLenFn = extern "C" fn(i64) -> i64;
pub type TypedArrayKindFn = extern "C" fn(i64) -> i64;
pub type Site320TypedArrayFullContinuationKernelFn =
    extern "C" fn(i64, i64, i64, i64, i64, i64, i64, f64, i64, i64) -> i64;

thread_local! {
    static ACTIVE_STRING_LEN_FN: std::cell::Cell<Option<StringLenFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_CCA_FN: std::cell::Cell<Option<StringCharCodeAtFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_INDEXOF_FN: std::cell::Cell<Option<StringIndexOfFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_FROM_CHAR_CODE_FN: std::cell::Cell<Option<StringFromCharCodeFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_FROM_CODE_POINT_FN: std::cell::Cell<Option<StringFromCodePointFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_STRING_FROM_CODE_POINT_FN: std::cell::Cell<Option<CapturedUpvalueStringFromCodePointFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_CTOR_FN: std::cell::Cell<Option<StringCtorFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_PRIMITIVE_NUMBER_TO_RADIX_STRING_FN: std::cell::Cell<Option<PrimitiveNumberToRadixStringFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_LITERAL_FN: std::cell::Cell<Option<StringLiteralFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_LOCAL_CONST_STRICT_EQ_FN: std::cell::Cell<Option<StringLocalConstStrictEqFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_LOCAL_STRICT_EQ_FN: std::cell::Cell<Option<StringLocalStrictEqFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_OWNED_STRING_RESULT_LEN_FN: std::cell::Cell<Option<OwnedStringResultLenFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ENTRY_OWNED_STRING_RETURN_FINALIZE_FN: std::cell::Cell<Option<EntryOwnedStringReturnFinalizeFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_OWNED_STRING_RESULT_LEN_I64_FN: std::cell::Cell<Option<OwnedStringResultLenI64Fn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_OWNED_STRING_RESULT_CCA_FN: std::cell::Cell<Option<OwnedStringResultCharCodeAtFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_OWNED_STRING_RESULT_DIRECT_DATA_PTR_FN: std::cell::Cell<Option<OwnedStringResultDirectDataPtrFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_OWNED_STRING_RESULT_DIRECT_LEN_FN: std::cell::Cell<Option<OwnedStringResultDirectLenFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SCANNER_CHARCODE_ISDIGIT_PAIR_FN: std::cell::Cell<Option<ScannerCharCodeIsDigitPairFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_FN: std::cell::Cell<Option<Site874TokenFinalizationStringConsumersFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SITE874_WORD_RUN_CONTINUATION_PACK_FN: std::cell::Cell<Option<Site874WordRunContinuationPackFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SCANNER_MARKER_COUNT_CONTINUATION_PACK_FN: std::cell::Cell<Option<ScannerMarkerCountContinuationPackFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_IDENTIFIER_KEYWORD_CONTINUATION_PACK_FN: std::cell::Cell<Option<IdentifierKeywordContinuationPackFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_IDENTIFIER_KEYWORD_HASH_CONTINUATION_FN: std::cell::Cell<Option<IdentifierKeywordContinuationPackFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_NUMERIC_LITERAL_CONTINUATION_PACK_FN: std::cell::Cell<Option<NumericLiteralContinuationPackFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_NUMERIC_LITERAL_TOTAL_CONTINUATION_FN: std::cell::Cell<Option<NumericLiteralContinuationPackFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_WHITESPACE_COMMENT_SCANNER_COUNTS_FN: std::cell::Cell<Option<WhitespaceCommentScannerPackFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_WHITESPACE_COMMENT_SCANNER_HASH_FN: std::cell::Cell<Option<WhitespaceCommentScannerPackFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_CONCAT_OWNED_RESULT_FN: std::cell::Cell<Option<StringConcatOwnedResultFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_CONCAT_OWNED_RESULT_WRITEBACK_FN: std::cell::Cell<Option<StringConcatOwnedResultWritebackFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_CONCAT_OWNED_VALUE_FN: std::cell::Cell<Option<StringConcatOwnedValueFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_CONCAT_VALUE_OWNED_FN: std::cell::Cell<Option<StringConcatValueOwnedFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_CONCAT_OWNED_VALUE_WRITEBACK_FN: std::cell::Cell<Option<StringConcatOwnedValueWritebackFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_LITERAL_CONCAT_VALUE_FN: std::cell::Cell<Option<StringLiteralConcatValueFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_BUILDER_ROW_LITERAL_LOCAL_MOD_LITERAL_LOCAL_FN: std::cell::Cell<Option<StringBuilderRowLiteralLocalModLiteralLocalFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_STRING_ADD_FN: std::cell::Cell<Option<CapturedUpvalueStringAddFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_STRING_CHAR_CODE_AT_FN: std::cell::Cell<Option<CapturedStringCharCodeAtFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_STRING_CHAR_CODE_AT_UPVALUE_INDEX_FN: std::cell::Cell<Option<CapturedStringCharCodeAtUpvalueIndexFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_CHARCODE_EQ_ADVANCE_FN: std::cell::Cell<Option<CapturedCharCodeEqAdvanceFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_CHARCODE_EQ_ADVANCE_I64_FN: std::cell::Cell<Option<CapturedCharCodeEqAdvanceI64Fn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_ASCII_IDENT_ADVANCE_FN: std::cell::Cell<Option<CapturedAsciiIdentAdvanceFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_NUMERIC_SET_FN: std::cell::Cell<Option<CapturedNumericSetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_NUMERIC_GET_FN: std::cell::Cell<Option<CapturedNumericGetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_CONCAT_OWNED_VALUE_PRESERVE_RIGHT_FN: std::cell::Cell<Option<StringConcatOwnedValuePreserveRightFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_APPEND_PRIMITIVE_CODE_UNIT_FN: std::cell::Cell<Option<StringAppendPrimitiveCodeUnitFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_APPEND_PRIMITIVE_DIRECT_ASCII_CODE_UNIT_FN: std::cell::Cell<Option<StringAppendPrimitiveDirectAsciiCodeUnitFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_PRIMITIVE_STRING_ASCII_IDENT_RUN_LEN_FN: std::cell::Cell<Option<PrimitiveStringAsciiIdentRunLenFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_APPEND_PRIMITIVE_ASCII_IDENT_RUN_FN: std::cell::Cell<Option<StringAppendPrimitiveAsciiIdentRunFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_PRIMITIVE_STRING_ASCII_NON_IDENT_GT32_RUN_LEN_FN: std::cell::Cell<Option<PrimitiveStringAsciiNonIdentGt32RunLenFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_APPEND_PRIMITIVE_ASCII_NON_IDENT_GT32_RUN_FN: std::cell::Cell<Option<StringAppendPrimitiveAsciiNonIdentGt32RunFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_FNV1A_UPDATE_OWNED_VALUE_FN: std::cell::Cell<Option<StringFnv1aUpdateOwnedValueFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_GETINDEX_STRING_FN: std::cell::Cell<Option<GetIndexStringFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_GETPROP_NUMBER_F64_FN: std::cell::Cell<Option<GetPropNumberF64Fn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_GETPROP_NUMBER_F64_SENTINEL_FN: std::cell::Cell<Option<GetPropNumberF64Fn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_REGEXP_EXEC_IC_FN: std::cell::Cell<Option<RegexpExecIcFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_REGEXP_TEST_IC_FN: std::cell::Cell<Option<RegexpTestIcFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_REGEXP_EXEC_GLOBAL_OBJECT_OR_NULL_IC_FN: std::cell::Cell<Option<RegexpExecGlobalObjectOrNullIcFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_REGEXP_MATCH_LENGTH_COUNT_FN: std::cell::Cell<Option<RegexpMatchLengthCountFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_TO_NUMBER_INDEX_FN: std::cell::Cell<Option<ToNumberIndexFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_COMMA_IF_TRUTHY_FN: std::cell::Cell<Option<StringCommaIfTruthyFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_REPEAT_FN: std::cell::Cell<Option<StringRepeatFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_JOIN_OWNED_RESULT_FN: std::cell::Cell<Option<ArrayJoinOwnedResultFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_DIRECT_KIND_FN: std::cell::Cell<Option<StringDirectKindFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_DIRECT_DATA_PTR_FN: std::cell::Cell<Option<StringDirectDataPtrFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STRING_DIRECT_LEN_FN: std::cell::Cell<Option<StringDirectLenFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_PRIMITIVE_STRING_INDEX_OWNED_FN: std::cell::Cell<Option<PrimitiveStringIndexOwnedFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CWC_STRING_PROP_LEN_FN: std::cell::Cell<Option<CwcStringPropLenFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CWC_BOOLEAN_PROP_AS_NUMBER_FN: std::cell::Cell<Option<CwcBooleanPropAsNumberFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_DIRECT_CALL_OBJ_PROP_ADD_CONST_FN: std::cell::Cell<Option<DirectCallObjPropAddConstFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_PUSH1_FN: std::cell::Cell<Option<ArrayPush1Fn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_PUSH1_STATUS_FN: std::cell::Cell<Option<ArrayPush1StatusFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_PUSH1_OBJ_FN: std::cell::Cell<Option<ArrayPush1ObjFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_PUSH1_OBJ_STATUS_FN: std::cell::Cell<Option<ArrayPush1ObjStatusFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_PUSH1_OWNED_STRING_FN: std::cell::Cell<Option<ArrayPush1OwnedStringFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_PUSH1_OWNED_STRING_STATUS_FN: std::cell::Cell<Option<ArrayPush1OwnedStringStatusFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_PUSH1_LITERAL_CONCAT_VALUE_FN: std::cell::Cell<Option<ArrayPush1LiteralConcatValueFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_PUSH1_LITERAL_CONCAT_VALUE_NOSTORE_FN: std::cell::Cell<Option<ArrayPush1LiteralConcatValueNoStoreFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_PUSH1_LITERAL_CONCAT_I64_NOSTORE_FN: std::cell::Cell<Option<ArrayPush1LiteralConcatI64NoStoreFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_PUSH1_LITERAL_CONCAT_I64_NO_LEN_UPDATE_FN: std::cell::Cell<Option<ArrayPush1LiteralConcatI64NoLenUpdateFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_VIRTUAL_LENGTH_READ_FN: std::cell::Cell<Option<ArrayVirtualLengthReadFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_VIRTUAL_LENGTH_WRITEBACK_FN: std::cell::Cell<Option<ArrayVirtualLengthWritebackFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_POP_FN: std::cell::Cell<Option<ArrayPopFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_POP_OBJ_FN: std::cell::Cell<Option<ArrayPopObjFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_ARRAY_IS_ARRAY_FN: std::cell::Cell<Option<ArrayIsArrayFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_TYPED_ARRAY_DATA_PTR_FN: std::cell::Cell<Option<TypedArrayDataPtrFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_TYPED_ARRAY_LEN_FN: std::cell::Cell<Option<TypedArrayLenFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_TYPED_ARRAY_KIND_FN: std::cell::Cell<Option<TypedArrayKindFn>> =
        const { std::cell::Cell::new(None) };
}

pub fn set_active_string_len_fn(f: StringLenFn) {
    ACTIVE_STRING_LEN_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_char_code_at_fn(f: StringCharCodeAtFn) {
    ACTIVE_STRING_CCA_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_index_of_fn(f: StringIndexOfFn) {
    ACTIVE_STRING_INDEXOF_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_from_char_code_fn(f: StringFromCharCodeFn) {
    ACTIVE_STRING_FROM_CHAR_CODE_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_from_code_point_fn(f: StringFromCodePointFn) {
    ACTIVE_STRING_FROM_CODE_POINT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_upvalue_string_from_code_point_fn(
    f: CapturedUpvalueStringFromCodePointFn,
) {
    ACTIVE_CAPTURED_UPVALUE_STRING_FROM_CODE_POINT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_ctor_fn(f: StringCtorFn) {
    ACTIVE_STRING_CTOR_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_primitive_number_to_radix_string_fn(f: PrimitiveNumberToRadixStringFn) {
    ACTIVE_PRIMITIVE_NUMBER_TO_RADIX_STRING_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_literal_fn(f: StringLiteralFn) {
    ACTIVE_STRING_LITERAL_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_local_const_strict_eq_fn(f: StringLocalConstStrictEqFn) {
    ACTIVE_STRING_LOCAL_CONST_STRICT_EQ_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_string_local_const_strict_eq_fn() {
    ACTIVE_STRING_LOCAL_CONST_STRICT_EQ_FN.with(|c| c.set(None));
}
pub fn set_active_string_local_strict_eq_fn(f: StringLocalStrictEqFn) {
    ACTIVE_STRING_LOCAL_STRICT_EQ_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_owned_string_result_len_fn(f: OwnedStringResultLenFn) {
    ACTIVE_OWNED_STRING_RESULT_LEN_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_entry_owned_string_return_finalize_fn(f: EntryOwnedStringReturnFinalizeFn) {
    ACTIVE_ENTRY_OWNED_STRING_RETURN_FINALIZE_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_owned_string_result_len_i64_fn(f: OwnedStringResultLenI64Fn) {
    ACTIVE_OWNED_STRING_RESULT_LEN_I64_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_owned_string_result_char_code_at_fn(f: OwnedStringResultCharCodeAtFn) {
    ACTIVE_OWNED_STRING_RESULT_CCA_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_owned_string_result_direct_data_ptr_fn(f: OwnedStringResultDirectDataPtrFn) {
    ACTIVE_OWNED_STRING_RESULT_DIRECT_DATA_PTR_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_owned_string_result_direct_len_fn(f: OwnedStringResultDirectLenFn) {
    ACTIVE_OWNED_STRING_RESULT_DIRECT_LEN_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_scanner_charcode_isdigit_pair_fn(f: ScannerCharCodeIsDigitPairFn) {
    ACTIVE_SCANNER_CHARCODE_ISDIGIT_PAIR_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_site874_token_finalization_string_consumers_fn(
    f: Site874TokenFinalizationStringConsumersFn,
) {
    ACTIVE_SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_site874_word_run_continuation_pack_fn(f: Site874WordRunContinuationPackFn) {
    ACTIVE_SITE874_WORD_RUN_CONTINUATION_PACK_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_scanner_marker_count_continuation_pack_fn(
    f: ScannerMarkerCountContinuationPackFn,
) {
    ACTIVE_SCANNER_MARKER_COUNT_CONTINUATION_PACK_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_identifier_keyword_continuation_pack_fn(f: IdentifierKeywordContinuationPackFn) {
    ACTIVE_IDENTIFIER_KEYWORD_CONTINUATION_PACK_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_identifier_keyword_hash_continuation_fn(f: IdentifierKeywordContinuationPackFn) {
    ACTIVE_IDENTIFIER_KEYWORD_HASH_CONTINUATION_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_numeric_literal_continuation_pack_fn(f: NumericLiteralContinuationPackFn) {
    ACTIVE_NUMERIC_LITERAL_CONTINUATION_PACK_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_numeric_literal_total_continuation_fn(f: NumericLiteralContinuationPackFn) {
    ACTIVE_NUMERIC_LITERAL_TOTAL_CONTINUATION_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_whitespace_comment_scanner_counts_fn(f: WhitespaceCommentScannerPackFn) {
    ACTIVE_WHITESPACE_COMMENT_SCANNER_COUNTS_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_whitespace_comment_scanner_hash_fn(f: WhitespaceCommentScannerPackFn) {
    ACTIVE_WHITESPACE_COMMENT_SCANNER_HASH_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_concat_owned_result_fn(f: StringConcatOwnedResultFn) {
    ACTIVE_STRING_CONCAT_OWNED_RESULT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_concat_owned_result_writeback_fn(f: StringConcatOwnedResultWritebackFn) {
    ACTIVE_STRING_CONCAT_OWNED_RESULT_WRITEBACK_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_concat_owned_value_fn(f: StringConcatOwnedValueFn) {
    ACTIVE_STRING_CONCAT_OWNED_VALUE_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_concat_value_owned_fn(f: StringConcatValueOwnedFn) {
    ACTIVE_STRING_CONCAT_VALUE_OWNED_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_concat_owned_value_writeback_fn(f: StringConcatOwnedValueWritebackFn) {
    ACTIVE_STRING_CONCAT_OWNED_VALUE_WRITEBACK_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_literal_concat_value_fn(f: StringLiteralConcatValueFn) {
    ACTIVE_STRING_LITERAL_CONCAT_VALUE_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_builder_row_literal_local_mod_literal_local_fn(
    f: StringBuilderRowLiteralLocalModLiteralLocalFn,
) {
    ACTIVE_STRING_BUILDER_ROW_LITERAL_LOCAL_MOD_LITERAL_LOCAL_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_upvalue_string_add_fn(f: CapturedUpvalueStringAddFn) {
    ACTIVE_CAPTURED_UPVALUE_STRING_ADD_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_string_char_code_at_fn(f: CapturedStringCharCodeAtFn) {
    ACTIVE_CAPTURED_STRING_CHAR_CODE_AT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_string_char_code_at_upvalue_index_fn(
    f: CapturedStringCharCodeAtUpvalueIndexFn,
) {
    ACTIVE_CAPTURED_STRING_CHAR_CODE_AT_UPVALUE_INDEX_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_charcode_eq_advance_fn(f: CapturedCharCodeEqAdvanceFn) {
    ACTIVE_CAPTURED_CHARCODE_EQ_ADVANCE_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_charcode_eq_advance_i64_fn(f: CapturedCharCodeEqAdvanceI64Fn) {
    ACTIVE_CAPTURED_CHARCODE_EQ_ADVANCE_I64_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_ascii_ident_advance_fn(f: CapturedAsciiIdentAdvanceFn) {
    ACTIVE_CAPTURED_ASCII_IDENT_ADVANCE_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_numeric_set_fn(f: CapturedNumericSetFn) {
    ACTIVE_CAPTURED_NUMERIC_SET_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_numeric_get_fn(f: CapturedNumericGetFn) {
    ACTIVE_CAPTURED_NUMERIC_GET_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_concat_owned_value_preserve_right_fn(
    f: StringConcatOwnedValuePreserveRightFn,
) {
    ACTIVE_STRING_CONCAT_OWNED_VALUE_PRESERVE_RIGHT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_append_primitive_code_unit_fn(f: StringAppendPrimitiveCodeUnitFn) {
    ACTIVE_STRING_APPEND_PRIMITIVE_CODE_UNIT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_append_primitive_direct_ascii_code_unit_fn(
    f: StringAppendPrimitiveDirectAsciiCodeUnitFn,
) {
    ACTIVE_STRING_APPEND_PRIMITIVE_DIRECT_ASCII_CODE_UNIT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_primitive_string_ascii_ident_run_len_fn(f: PrimitiveStringAsciiIdentRunLenFn) {
    ACTIVE_PRIMITIVE_STRING_ASCII_IDENT_RUN_LEN_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_append_primitive_ascii_ident_run_fn(
    f: StringAppendPrimitiveAsciiIdentRunFn,
) {
    ACTIVE_STRING_APPEND_PRIMITIVE_ASCII_IDENT_RUN_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_primitive_string_ascii_non_ident_gt32_run_len_fn(
    f: PrimitiveStringAsciiNonIdentGt32RunLenFn,
) {
    ACTIVE_PRIMITIVE_STRING_ASCII_NON_IDENT_GT32_RUN_LEN_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_append_primitive_ascii_non_ident_gt32_run_fn(
    f: StringAppendPrimitiveAsciiNonIdentGt32RunFn,
) {
    ACTIVE_STRING_APPEND_PRIMITIVE_ASCII_NON_IDENT_GT32_RUN_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_fnv1a_update_owned_value_fn(f: StringFnv1aUpdateOwnedValueFn) {
    ACTIVE_STRING_FNV1A_UPDATE_OWNED_VALUE_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_getindex_string_fn(f: GetIndexStringFn) {
    ACTIVE_GETINDEX_STRING_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_getprop_number_f64_fn(f: GetPropNumberF64Fn) {
    ACTIVE_GETPROP_NUMBER_F64_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_getprop_number_f64_fn() {
    ACTIVE_GETPROP_NUMBER_F64_FN.with(|c| c.set(None));
}
pub fn set_active_getprop_number_f64_sentinel_fn(f: GetPropNumberF64Fn) {
    ACTIVE_GETPROP_NUMBER_F64_SENTINEL_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_getprop_number_f64_sentinel_fn() {
    ACTIVE_GETPROP_NUMBER_F64_SENTINEL_FN.with(|c| c.set(None));
}
pub fn set_active_primitive_string_index_owned_fn(f: PrimitiveStringIndexOwnedFn) {
    ACTIVE_PRIMITIVE_STRING_INDEX_OWNED_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_regexp_exec_ic_fn(f: RegexpExecIcFn) {
    ACTIVE_REGEXP_EXEC_IC_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_regexp_test_ic_fn(f: RegexpTestIcFn) {
    ACTIVE_REGEXP_TEST_IC_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_regexp_exec_global_object_or_null_ic_fn(f: RegexpExecGlobalObjectOrNullIcFn) {
    ACTIVE_REGEXP_EXEC_GLOBAL_OBJECT_OR_NULL_IC_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_regexp_match_length_count_fn(f: RegexpMatchLengthCountFn) {
    ACTIVE_REGEXP_MATCH_LENGTH_COUNT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_to_number_index_fn(f: ToNumberIndexFn) {
    ACTIVE_TO_NUMBER_INDEX_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_comma_if_truthy_fn(f: StringCommaIfTruthyFn) {
    ACTIVE_STRING_COMMA_IF_TRUTHY_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_repeat_fn(f: StringRepeatFn) {
    ACTIVE_STRING_REPEAT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_join_owned_result_fn(f: ArrayJoinOwnedResultFn) {
    ACTIVE_ARRAY_JOIN_OWNED_RESULT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_direct_kind_fn(f: StringDirectKindFn) {
    ACTIVE_STRING_DIRECT_KIND_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_direct_data_ptr_fn(f: StringDirectDataPtrFn) {
    ACTIVE_STRING_DIRECT_DATA_PTR_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_string_direct_len_fn(f: StringDirectLenFn) {
    ACTIVE_STRING_DIRECT_LEN_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_cwc_string_prop_len_fn(f: CwcStringPropLenFn) {
    ACTIVE_CWC_STRING_PROP_LEN_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_cwc_boolean_prop_as_number_fn(f: CwcBooleanPropAsNumberFn) {
    ACTIVE_CWC_BOOLEAN_PROP_AS_NUMBER_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_direct_call_obj_prop_add_const_fn(f: DirectCallObjPropAddConstFn) {
    ACTIVE_DIRECT_CALL_OBJ_PROP_ADD_CONST_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_push1_fn(f: ArrayPush1Fn) {
    ACTIVE_ARRAY_PUSH1_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_push1_status_fn(f: ArrayPush1StatusFn) {
    ACTIVE_ARRAY_PUSH1_STATUS_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_array_push1_status_fn() {
    ACTIVE_ARRAY_PUSH1_STATUS_FN.with(|c| c.set(None));
}
pub fn set_active_array_push1_obj_fn(f: ArrayPush1ObjFn) {
    ACTIVE_ARRAY_PUSH1_OBJ_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_push1_obj_status_fn(f: ArrayPush1ObjStatusFn) {
    ACTIVE_ARRAY_PUSH1_OBJ_STATUS_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_array_push1_obj_status_fn() {
    ACTIVE_ARRAY_PUSH1_OBJ_STATUS_FN.with(|c| c.set(None));
}
pub fn set_active_array_push1_owned_string_fn(f: ArrayPush1OwnedStringFn) {
    ACTIVE_ARRAY_PUSH1_OWNED_STRING_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_push1_owned_string_status_fn(f: ArrayPush1OwnedStringStatusFn) {
    ACTIVE_ARRAY_PUSH1_OWNED_STRING_STATUS_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_push1_literal_concat_value_fn(f: ArrayPush1LiteralConcatValueFn) {
    ACTIVE_ARRAY_PUSH1_LITERAL_CONCAT_VALUE_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_push1_literal_concat_value_nostore_fn(
    f: ArrayPush1LiteralConcatValueNoStoreFn,
) {
    ACTIVE_ARRAY_PUSH1_LITERAL_CONCAT_VALUE_NOSTORE_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_push1_literal_concat_i64_nostore_fn(
    f: ArrayPush1LiteralConcatI64NoStoreFn,
) {
    ACTIVE_ARRAY_PUSH1_LITERAL_CONCAT_I64_NOSTORE_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_push1_literal_concat_i64_no_len_update_fn(
    f: ArrayPush1LiteralConcatI64NoLenUpdateFn,
) {
    ACTIVE_ARRAY_PUSH1_LITERAL_CONCAT_I64_NO_LEN_UPDATE_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_virtual_length_read_fn(f: ArrayVirtualLengthReadFn) {
    ACTIVE_ARRAY_VIRTUAL_LENGTH_READ_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_virtual_length_writeback_fn(f: ArrayVirtualLengthWritebackFn) {
    ACTIVE_ARRAY_VIRTUAL_LENGTH_WRITEBACK_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_pop_fn(f: ArrayPopFn) {
    ACTIVE_ARRAY_POP_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_pop_obj_fn(f: ArrayPopObjFn) {
    ACTIVE_ARRAY_POP_OBJ_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_array_is_array_fn(f: ArrayIsArrayFn) {
    ACTIVE_ARRAY_IS_ARRAY_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_typed_array_data_ptr_fn(f: TypedArrayDataPtrFn) {
    ACTIVE_TYPED_ARRAY_DATA_PTR_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_typed_array_data_ptr_fn() {
    ACTIVE_TYPED_ARRAY_DATA_PTR_FN.with(|c| c.set(None));
}
pub fn set_active_typed_array_len_fn(f: TypedArrayLenFn) {
    ACTIVE_TYPED_ARRAY_LEN_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_typed_array_len_fn() {
    ACTIVE_TYPED_ARRAY_LEN_FN.with(|c| c.set(None));
}
pub fn set_active_typed_array_kind_fn(f: TypedArrayKindFn) {
    ACTIVE_TYPED_ARRAY_KIND_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_typed_array_kind_fn() {
    ACTIVE_TYPED_ARRAY_KIND_FN.with(|c| c.set(None));
}

pub fn call_string_len(payload: i64) -> f64 {
    ACTIVE_STRING_LEN_FN
        .with(|c| c.get())
        .map(|f| f(payload))
        .unwrap_or(f64::NAN)
}

#[no_mangle]
pub extern "C" fn jit_cwc_string_prop_len(receiver_idx: i64, prop_name_idx: i64) -> f64 {
    ACTIVE_CWC_STRING_PROP_LEN_FN
        .with(|c| c.get())
        .map(|f| f(receiver_idx, prop_name_idx))
        .unwrap_or(f64::NAN)
}

#[no_mangle]
pub extern "C" fn jit_cwc_boolean_prop_as_number(receiver_idx: i64, prop_name_idx: i64) -> f64 {
    ACTIVE_CWC_BOOLEAN_PROP_AS_NUMBER_FN
        .with(|c| c.get())
        .map(|f| f(receiver_idx, prop_name_idx))
        .unwrap_or(0.0)
}

#[no_mangle]
pub extern "C" fn jit_direct_call_obj_prop_add_const(
    callee_payload: i64,
    receiver_idx: i64,
    prop_name_idx: i64,
    add: f64,
) -> f64 {
    ACTIVE_DIRECT_CALL_OBJ_PROP_ADD_CONST_FN
        .with(|c| c.get())
        .map(|f| f(callee_payload, receiver_idx, prop_name_idx, add))
        .unwrap_or(f64::NAN)
}
pub fn call_string_char_code_at(payload: i64, i: i64) -> f64 {
    ACTIVE_STRING_CCA_FN
        .with(|c| c.get())
        .map(|f| f(payload, i))
        .unwrap_or(f64::NAN)
}
pub fn call_scanner_charcode_isdigit_pair(
    producer_payload: i64,
    consumer_payload: i64,
    index: f64,
) -> f64 {
    ACTIVE_SCANNER_CHARCODE_ISDIGIT_PAIR_FN
        .with(|c| c.get())
        .map(|f| f(producer_payload, consumer_payload, index))
        .unwrap_or(f64::NAN)
}
pub fn call_string_index_of(haystack: i64, needle: i64, from: i64) -> f64 {
    ACTIVE_STRING_INDEXOF_FN
        .with(|c| c.get())
        .map(|f| f(haystack, needle, from))
        .unwrap_or(f64::NAN)
}
pub fn call_string_repeat(receiver: f64, count: f64) -> f64 {
    ACTIVE_STRING_REPEAT_FN
        .with(|c| c.get())
        .map(|f| f(receiver, count))
        .unwrap_or(f64::NAN)
}
pub fn call_string_from_char_code(code_unit: f64) -> f64 {
    ACTIVE_STRING_FROM_CHAR_CODE_FN
        .with(|c| c.get())
        .map(|f| f(code_unit))
        .unwrap_or(f64::NAN)
}
pub fn call_string_from_code_point(code_point: f64) -> f64 {
    ACTIVE_STRING_FROM_CODE_POINT_FN
        .with(|c| c.get())
        .map(|f| f(code_point))
        .unwrap_or(f64::NAN)
}
pub fn call_captured_upvalue_string_from_code_point(arg_cell_ptr: i64) -> f64 {
    ACTIVE_CAPTURED_UPVALUE_STRING_FROM_CODE_POINT_FN
        .with(|c| c.get())
        .map(|f| f(arg_cell_ptr))
        .unwrap_or(f64::NAN)
}
pub fn call_string_ctor(value: f64) -> f64 {
    ACTIVE_STRING_CTOR_FN
        .with(|c| c.get())
        .map(|f| f(value))
        .unwrap_or(f64::NAN)
}
pub fn call_primitive_number_to_radix_string(value: f64, radix: f64) -> f64 {
    ACTIVE_PRIMITIVE_NUMBER_TO_RADIX_STRING_FN
        .with(|c| c.get())
        .map(|f| f(value, radix))
        .unwrap_or(f64::NAN)
}
pub fn call_string_literal(ptr: i64, len: i64) -> f64 {
    ACTIVE_STRING_LITERAL_FN
        .with(|c| c.get())
        .map(|f| f(ptr, len))
        .unwrap_or(f64::NAN)
}
pub fn call_string_local_const_strict_eq(value: f64, ptr: i64, len: i64) -> f64 {
    ACTIVE_STRING_LOCAL_CONST_STRICT_EQ_FN
        .with(|c| c.get())
        .map(|f| f(value, ptr, len))
        .unwrap_or(0.0)
}
pub fn call_string_local_strict_eq(lhs: f64, rhs: f64) -> f64 {
    ACTIVE_STRING_LOCAL_STRICT_EQ_FN
        .with(|c| c.get())
        .map(|f| f(lhs, rhs))
        .unwrap_or(0.0)
}
pub fn call_owned_string_result_len(handle: f64) -> f64 {
    ACTIVE_OWNED_STRING_RESULT_LEN_FN
        .with(|c| c.get())
        .map(|f| f(handle))
        .unwrap_or(f64::NAN)
}
pub fn call_entry_owned_string_return_finalize(handle: f64) -> f64 {
    ACTIVE_ENTRY_OWNED_STRING_RETURN_FINALIZE_FN
        .with(|c| c.get())
        .map(|f| f(handle))
        .unwrap_or(f64::NAN)
}
pub fn call_owned_string_result_len_i64(handle: f64) -> i64 {
    ACTIVE_OWNED_STRING_RESULT_LEN_I64_FN
        .with(|c| c.get())
        .map(|f| f(handle))
        .unwrap_or(-1)
}
pub fn call_owned_string_result_char_code_at(handle: f64, i: i64) -> f64 {
    ACTIVE_OWNED_STRING_RESULT_CCA_FN
        .with(|c| c.get())
        .map(|f| f(handle, i))
        .unwrap_or(f64::NAN)
}
pub fn call_owned_string_result_direct_data_ptr(handle: f64) -> i64 {
    ACTIVE_OWNED_STRING_RESULT_DIRECT_DATA_PTR_FN
        .with(|c| c.get())
        .map(|f| f(handle))
        .unwrap_or(0)
}
pub fn call_owned_string_result_direct_len(handle: f64) -> i64 {
    ACTIVE_OWNED_STRING_RESULT_DIRECT_LEN_FN
        .with(|c| c.get())
        .map(|f| f(handle))
        .unwrap_or(0)
}
pub fn call_site874_token_finalization_string_consumers(token: f64) -> i64 {
    ACTIVE_SITE874_TOKEN_FINALIZATION_STRING_CONSUMERS_FN
        .with(|c| c.get())
        .map(|f| f(token))
        .unwrap_or(-1)
}
pub fn call_site874_word_run_continuation_pack(source: f64, token: f64, p: f64) -> i64 {
    ACTIVE_SITE874_WORD_RUN_CONTINUATION_PACK_FN
        .with(|c| c.get())
        .map(|f| f(source, token, p))
        .unwrap_or(-1)
}
pub fn call_scanner_marker_count_continuation_pack(source: f64, token: f64, p: f64) -> i64 {
    ACTIVE_SCANNER_MARKER_COUNT_CONTINUATION_PACK_FN
        .with(|c| c.get())
        .map(|f| f(source, token, p))
        .unwrap_or(-1)
}
pub fn call_identifier_keyword_continuation_pack(
    source: f64,
    token: f64,
    p: f64,
    hash: f64,
) -> i64 {
    let active = ACTIVE_IDENTIFIER_KEYWORD_CONTINUATION_PACK_FN.with(|c| c.get());
    if std::env::var("CRUFT_LEJIT_IDENTIFIER_KEYWORD_CONTINUATION_TRAMPOLINE_TRACE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row <= 16 || row.is_power_of_two() {
            eprintln!(
                "[identifier-keyword-continuation-trampoline] phase=pack row={row} active={} p={p} hash={hash} execute=true next=prove-callback-presence-or-generated-call-reachability",
                active.is_some()
            );
        }
    }
    active.map(|f| f(source, token, p, hash)).unwrap_or(-1)
}
pub fn call_identifier_keyword_hash_continuation(
    source: f64,
    token: f64,
    p: f64,
    hash: f64,
) -> i64 {
    let active = ACTIVE_IDENTIFIER_KEYWORD_HASH_CONTINUATION_FN.with(|c| c.get());
    if std::env::var("CRUFT_LEJIT_IDENTIFIER_KEYWORD_CONTINUATION_TRAMPOLINE_TRACE")
        .map(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
    {
        static ROWS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let row = ROWS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if row <= 16 || row.is_power_of_two() {
            eprintln!(
                "[identifier-keyword-continuation-trampoline] phase=hash row={row} active={} p={p} hash={hash} execute=true next=prove-callback-presence-or-generated-call-reachability",
                active.is_some()
            );
        }
    }
    active.map(|f| f(source, token, p, hash)).unwrap_or(-1)
}
pub fn call_numeric_literal_continuation_pack(source: f64, p: f64, total: f64) -> i64 {
    ACTIVE_NUMERIC_LITERAL_CONTINUATION_PACK_FN
        .with(|c| c.get())
        .map(|f| f(source, p, total))
        .unwrap_or(-1)
}
pub fn call_numeric_literal_total_continuation(source: f64, p: f64, total: f64) -> i64 {
    ACTIVE_NUMERIC_LITERAL_TOTAL_CONTINUATION_FN
        .with(|c| c.get())
        .map(|f| f(source, p, total))
        .unwrap_or(-1)
}
pub fn call_whitespace_comment_scanner_counts(source: f64, p: f64, hash: f64) -> i64 {
    ACTIVE_WHITESPACE_COMMENT_SCANNER_COUNTS_FN
        .with(|c| c.get())
        .map(|f| f(source, p, hash))
        .unwrap_or(-1)
}
pub fn call_whitespace_comment_scanner_hash(source: f64, p: f64, hash: f64) -> i64 {
    ACTIVE_WHITESPACE_COMMENT_SCANNER_HASH_FN
        .with(|c| c.get())
        .map(|f| f(source, p, hash))
        .unwrap_or(-1)
}
pub fn call_string_concat_owned_result(left: f64, right: f64) -> f64 {
    ACTIVE_STRING_CONCAT_OWNED_RESULT_FN
        .with(|c| c.get())
        .map(|f| f(left, right))
        .unwrap_or(f64::NAN)
}
pub fn call_string_concat_owned_result_writeback(left: f64, right: f64) -> f64 {
    ACTIVE_STRING_CONCAT_OWNED_RESULT_WRITEBACK_FN
        .with(|c| c.get())
        .map(|f| f(left, right))
        .unwrap_or(f64::NAN)
}
pub fn call_string_concat_owned_value(left: f64, right: f64) -> f64 {
    ACTIVE_STRING_CONCAT_OWNED_VALUE_FN
        .with(|c| c.get())
        .map(|f| f(left, right))
        .unwrap_or(f64::NAN)
}
pub fn call_string_concat_value_owned(left: f64, right: f64) -> f64 {
    ACTIVE_STRING_CONCAT_VALUE_OWNED_FN
        .with(|c| c.get())
        .map(|f| f(left, right))
        .unwrap_or(f64::NAN)
}
pub fn call_string_concat_owned_value_writeback(left: f64, right: f64) -> f64 {
    ACTIVE_STRING_CONCAT_OWNED_VALUE_WRITEBACK_FN
        .with(|c| c.get())
        .map(|f| f(left, right))
        .unwrap_or(f64::NAN)
}
pub fn call_string_literal_concat_value(ptr: i64, len: i64, right: f64) -> f64 {
    ACTIVE_STRING_LITERAL_CONCAT_VALUE_FN
        .with(|c| c.get())
        .map(|f| f(ptr, len, right))
        .unwrap_or(f64::NAN)
}
pub fn call_string_builder_row_literal_local_mod_literal_local(
    left: f64,
    v1: f64,
    v2: f64,
    modulus: f64,
    v3: f64,
    lit1_ptr: i64,
    lit1_len: i64,
    lit2_ptr: i64,
    lit2_len: i64,
    lit3_ptr: i64,
    lit3_len: i64,
    lit4_ptr: i64,
    lit4_len: i64,
) -> f64 {
    ACTIVE_STRING_BUILDER_ROW_LITERAL_LOCAL_MOD_LITERAL_LOCAL_FN
        .with(|c| c.get())
        .map(|f| {
            f(
                left, v1, v2, modulus, v3, lit1_ptr, lit1_len, lit2_ptr, lit2_len, lit3_ptr,
                lit3_len, lit4_ptr, lit4_len,
            )
        })
        .unwrap_or(f64::NAN)
}
pub fn call_captured_upvalue_string_add(left: f64, upvalue_slot: i64) -> f64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        return f64::NAN;
    };
    ACTIVE_CAPTURED_UPVALUE_STRING_ADD_FN
        .with(|c| c.get())
        .map(|f| f(left, cell_ptr))
        .unwrap_or(f64::NAN)
}
pub fn call_string_concat_owned_value_preserve_right(left: f64, right: f64) -> f64 {
    ACTIVE_STRING_CONCAT_OWNED_VALUE_PRESERVE_RIGHT_FN
        .with(|c| c.get())
        .map(|f| f(left, right))
        .unwrap_or(f64::NAN)
}
pub fn call_string_append_primitive_code_unit(left: f64, payload: i64, index_i64: i64) -> f64 {
    ACTIVE_STRING_APPEND_PRIMITIVE_CODE_UNIT_FN
        .with(|c| c.get())
        .map(|f| f(left, payload, index_i64))
        .unwrap_or(f64::NAN)
}
pub fn call_string_append_primitive_direct_ascii_code_unit(
    left: f64,
    payload: i64,
    kind: i64,
    data_ptr: i64,
    len: i64,
    index_i64: i64,
) -> f64 {
    ACTIVE_STRING_APPEND_PRIMITIVE_DIRECT_ASCII_CODE_UNIT_FN
        .with(|c| c.get())
        .map(|f| f(left, payload, kind, data_ptr, len, index_i64))
        .unwrap_or(f64::NAN)
}
pub fn call_primitive_string_ascii_ident_run_len(payload: i64, index_i64: i64) -> i64 {
    ACTIVE_PRIMITIVE_STRING_ASCII_IDENT_RUN_LEN_FN
        .with(|c| c.get())
        .map(|f| f(payload, index_i64))
        .unwrap_or(-1)
}
pub fn call_string_append_primitive_ascii_ident_run(
    left: f64,
    payload: i64,
    index_i64: i64,
    run_len: i64,
) -> f64 {
    ACTIVE_STRING_APPEND_PRIMITIVE_ASCII_IDENT_RUN_FN
        .with(|c| c.get())
        .map(|f| f(left, payload, index_i64, run_len))
        .unwrap_or(f64::NAN)
}
pub fn call_primitive_string_ascii_non_ident_gt32_run_len(payload: i64, index_i64: i64) -> i64 {
    ACTIVE_PRIMITIVE_STRING_ASCII_NON_IDENT_GT32_RUN_LEN_FN
        .with(|c| c.get())
        .map(|f| f(payload, index_i64))
        .unwrap_or(-1)
}
pub fn call_string_append_primitive_ascii_non_ident_gt32_run(
    left: f64,
    payload: i64,
    index_i64: i64,
    run_len: i64,
) -> f64 {
    ACTIVE_STRING_APPEND_PRIMITIVE_ASCII_NON_IDENT_GT32_RUN_FN
        .with(|c| c.get())
        .map(|f| f(left, payload, index_i64, run_len))
        .unwrap_or(f64::NAN)
}
pub fn call_string_fnv1a_update_owned_value(hash: f64, value: f64) -> f64 {
    ACTIVE_STRING_FNV1A_UPDATE_OWNED_VALUE_FN
        .with(|c| c.get())
        .map(|f| f(hash, value))
        .unwrap_or(f64::NAN)
}
pub fn call_getindex_string_on_object(receiver_idx: i64, index_i64: i64) -> f64 {
    ACTIVE_GETINDEX_STRING_FN
        .with(|c| c.get())
        .map(|f| f(receiver_idx, index_i64))
        .unwrap_or(f64::NAN)
}
pub fn call_getprop_number_f64_on_object(receiver_idx: i64, prop_name_idx: i64) -> f64 {
    ACTIVE_GETPROP_NUMBER_F64_FN
        .with(|c| c.get())
        .map(|f| f(receiver_idx, prop_name_idx))
        .unwrap_or(f64::NAN)
}
pub fn call_getprop_number_f64_on_object_sentinel(receiver_idx: i64, prop_name_idx: i64) -> f64 {
    ACTIVE_GETPROP_NUMBER_F64_SENTINEL_FN
        .with(|c| c.get())
        .or_else(|| ACTIVE_GETPROP_NUMBER_F64_FN.with(|c| c.get()))
        .map(|f| f(receiver_idx, prop_name_idx))
        .unwrap_or(f64::NAN)
}
pub fn call_primitive_string_index_owned(payload: i64, index_i64: i64) -> f64 {
    ACTIVE_PRIMITIVE_STRING_INDEX_OWNED_FN
        .with(|c| c.get())
        .map(|f| f(payload, index_i64))
        .unwrap_or(f64::NAN)
}
pub fn call_regexp_exec_ic(receiver_id: i64, arg: f64) -> i64 {
    ACTIVE_REGEXP_EXEC_IC_FN
        .with(|c| c.get())
        .map(|f| f(receiver_id, arg))
        .unwrap_or(REGEXP_EXEC_DEOPT_SENTINEL)
}
pub fn call_regexp_test_ic(receiver_id: i64, arg: f64) -> f64 {
    ACTIVE_REGEXP_TEST_IC_FN
        .with(|c| c.get())
        .map(|f| f(receiver_id, arg))
        .unwrap_or(f64::NAN)
}
pub fn call_regexp_exec_global_object_or_null_ic(receiver_id: i64, arg: f64) -> i64 {
    ACTIVE_REGEXP_EXEC_GLOBAL_OBJECT_OR_NULL_IC_FN
        .with(|c| c.get())
        .map(|f| f(receiver_id, arg))
        .unwrap_or(REGEXP_EXEC_DEOPT_SENTINEL)
}
pub fn call_regexp_match_length_count(receiver_id: i64, arg: f64) -> f64 {
    ACTIVE_REGEXP_MATCH_LENGTH_COUNT_FN
        .with(|c| c.get())
        .map(|f| f(receiver_id, arg))
        .unwrap_or(f64::NAN)
}
pub fn call_to_number_index(obj_id: i64, index: i64) -> f64 {
    ACTIVE_TO_NUMBER_INDEX_FN
        .with(|c| c.get())
        .map(|f| f(obj_id, index))
        .unwrap_or(f64::NAN)
}
pub fn call_string_comma_if_truthy(value: f64) -> f64 {
    ACTIVE_STRING_COMMA_IF_TRUTHY_FN
        .with(|c| c.get())
        .map(|f| f(value))
        .unwrap_or(f64::NAN)
}
pub fn call_array_join_owned_result(receiver_idx: i64, sep: f64) -> f64 {
    ACTIVE_ARRAY_JOIN_OWNED_RESULT_FN
        .with(|c| c.get())
        .map(|f| f(receiver_idx, sep))
        .unwrap_or(f64::NAN)
}
pub fn call_string_direct_kind(payload: i64) -> i64 {
    ACTIVE_STRING_DIRECT_KIND_FN
        .with(|c| c.get())
        .map(|f| f(payload))
        .unwrap_or(0)
}
pub fn call_string_direct_data_ptr(payload: i64) -> i64 {
    ACTIVE_STRING_DIRECT_DATA_PTR_FN
        .with(|c| c.get())
        .map(|f| f(payload))
        .unwrap_or(0)
}
pub fn call_string_direct_len(payload: i64) -> i64 {
    ACTIVE_STRING_DIRECT_LEN_FN
        .with(|c| c.get())
        .map(|f| f(payload))
        .unwrap_or(0)
}
pub fn call_array_push1(receiver_payload: i64, value: f64) -> f64 {
    ACTIVE_ARRAY_PUSH1_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload, value))
        .unwrap_or(f64::NAN)
}
pub fn call_array_push1_status(receiver_payload: i64, value: f64) -> i64 {
    ACTIVE_ARRAY_PUSH1_STATUS_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload, value))
        .unwrap_or(-1)
}
pub fn call_array_push1_obj(receiver_payload: i64, value_payload: i64) -> f64 {
    ACTIVE_ARRAY_PUSH1_OBJ_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload, value_payload))
        .unwrap_or(f64::NAN)
}
pub fn call_array_push1_obj_status(receiver_payload: i64, value_payload: i64) -> i64 {
    ACTIVE_ARRAY_PUSH1_OBJ_STATUS_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload, value_payload))
        .unwrap_or(-1)
}
pub fn call_array_push1_owned_string(receiver_payload: i64, value: f64) -> f64 {
    ACTIVE_ARRAY_PUSH1_OWNED_STRING_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload, value))
        .unwrap_or(f64::NAN)
}
pub fn call_array_push1_owned_string_status(receiver_payload: i64, value: f64) -> i64 {
    ACTIVE_ARRAY_PUSH1_OWNED_STRING_STATUS_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload, value))
        .unwrap_or(-1)
}
pub fn call_array_push1_literal_concat_value(
    receiver_payload: i64,
    ptr: i64,
    len: i64,
    right: f64,
) -> f64 {
    ACTIVE_ARRAY_PUSH1_LITERAL_CONCAT_VALUE_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload, ptr, len, right))
        .unwrap_or(f64::NAN)
}
pub fn call_array_push1_literal_concat_value_nostore(
    receiver_payload: i64,
    ptr: i64,
    len: i64,
    right: f64,
) -> f64 {
    ACTIVE_ARRAY_PUSH1_LITERAL_CONCAT_VALUE_NOSTORE_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload, ptr, len, right))
        .unwrap_or(f64::NAN)
}
pub fn call_array_push1_literal_concat_i64_nostore(
    receiver_payload: i64,
    len: i64,
    right: i64,
) -> f64 {
    ACTIVE_ARRAY_PUSH1_LITERAL_CONCAT_I64_NOSTORE_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload, len, right))
        .unwrap_or(f64::NAN)
}
pub fn call_array_push1_literal_concat_i64_no_len_update(
    receiver_payload: i64,
    len: i64,
    right: i64,
    current_len: i64,
) -> f64 {
    ACTIVE_ARRAY_PUSH1_LITERAL_CONCAT_I64_NO_LEN_UPDATE_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload, len, right, current_len))
        .unwrap_or(f64::NAN)
}
pub fn call_array_virtual_length_read(receiver_payload: i64) -> i64 {
    ACTIVE_ARRAY_VIRTUAL_LENGTH_READ_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload))
        .unwrap_or(-1)
}
pub fn call_array_virtual_length_writeback(receiver_payload: i64, len: i64) -> f64 {
    ACTIVE_ARRAY_VIRTUAL_LENGTH_WRITEBACK_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload, len))
        .unwrap_or(f64::NAN)
}
pub fn call_array_pop(receiver_payload: i64) -> f64 {
    ACTIVE_ARRAY_POP_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload))
        .unwrap_or(f64::NAN)
}
pub fn call_array_pop_obj(receiver_payload: i64) -> i64 {
    ACTIVE_ARRAY_POP_OBJ_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload))
        .unwrap_or(-1)
}
pub fn call_array_is_array(receiver_payload: i64) -> f64 {
    ACTIVE_ARRAY_IS_ARRAY_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload))
        .unwrap_or(f64::NAN)
}

#[no_mangle]
pub extern "C" fn jit_array_push1(receiver_payload: i64, value: f64) -> f64 {
    call_array_push1(receiver_payload, value)
}

#[no_mangle]
pub extern "C" fn jit_array_push1_status(receiver_payload: i64, value: f64) -> i64 {
    call_array_push1_status(receiver_payload, value)
}

#[no_mangle]
pub extern "C" fn jit_array_push1_obj(receiver_payload: i64, value_payload: i64) -> f64 {
    call_array_push1_obj(receiver_payload, value_payload)
}

#[no_mangle]
pub extern "C" fn jit_array_push1_obj_status(receiver_payload: i64, value_payload: i64) -> i64 {
    call_array_push1_obj_status(receiver_payload, value_payload)
}

#[no_mangle]
pub extern "C" fn jit_array_pop_obj(receiver_payload: i64) -> i64 {
    call_array_pop_obj(receiver_payload)
}

#[no_mangle]
pub extern "C" fn jit_array_push1_owned_string(receiver_payload: i64, value: f64) -> f64 {
    call_array_push1_owned_string(receiver_payload, value)
}

#[no_mangle]
pub extern "C" fn jit_array_push1_owned_string_status(receiver_payload: i64, value: f64) -> i64 {
    call_array_push1_owned_string_status(receiver_payload, value)
}

#[no_mangle]
pub extern "C" fn jit_array_push1_literal_concat_value(
    receiver_payload: i64,
    ptr: i64,
    len: i64,
    right: f64,
) -> f64 {
    call_array_push1_literal_concat_value(receiver_payload, ptr, len, right)
}

#[no_mangle]
pub extern "C" fn jit_array_push1_literal_concat_value_nostore(
    receiver_payload: i64,
    ptr: i64,
    len: i64,
    right: f64,
) -> f64 {
    call_array_push1_literal_concat_value_nostore(receiver_payload, ptr, len, right)
}

#[no_mangle]
pub extern "C" fn jit_array_push1_literal_concat_i64_nostore(
    receiver_payload: i64,
    len: i64,
    right: i64,
) -> f64 {
    call_array_push1_literal_concat_i64_nostore(receiver_payload, len, right)
}

#[no_mangle]
pub extern "C" fn jit_array_push1_literal_concat_i64_no_len_update(
    receiver_payload: i64,
    len: i64,
    right: i64,
    current_len: i64,
) -> f64 {
    call_array_push1_literal_concat_i64_no_len_update(receiver_payload, len, right, current_len)
}

#[no_mangle]
pub extern "C" fn jit_array_virtual_length_read(receiver_payload: i64) -> i64 {
    call_array_virtual_length_read(receiver_payload)
}

#[no_mangle]
pub extern "C" fn jit_array_virtual_length_writeback(receiver_payload: i64, len: i64) -> f64 {
    call_array_virtual_length_writeback(receiver_payload, len)
}

#[no_mangle]
pub extern "C" fn jit_array_is_array(receiver_payload: i64) -> f64 {
    call_array_is_array(receiver_payload)
}

#[no_mangle]
pub extern "C" fn jit_typed_array_data_ptr(receiver_payload: i64) -> i64 {
    ACTIVE_TYPED_ARRAY_DATA_PTR_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload))
        .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn jit_typed_array_len(receiver_payload: i64) -> i64 {
    ACTIVE_TYPED_ARRAY_LEN_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload))
        .unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn jit_typed_array_kind(receiver_payload: i64) -> i64 {
    ACTIVE_TYPED_ARRAY_KIND_FN
        .with(|c| c.get())
        .map(|f| f(receiver_payload))
        .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn jit_typed_array_byte_mask_xor_inplace(
    receiver_payload: i64,
    mask_payload: i64,
    start: i64,
    len: i64,
) -> i64 {
    let summary_start = ws_byte_mask_helper_summary_every().map(|_| std::time::Instant::now());
    let data_fn = ACTIVE_TYPED_ARRAY_DATA_PTR_FN.with(|c| c.get());
    let len_fn = ACTIVE_TYPED_ARRAY_LEN_FN.with(|c| c.get());
    let Some(data_fn) = data_fn else {
        return start;
    };
    let Some(len_fn) = len_fn else {
        return start;
    };
    if start < 0 || len <= start {
        return start;
    }
    let receiver_len = len_fn(receiver_payload);
    let mask_len = len_fn(mask_payload);
    if receiver_len < len || receiver_len <= 0 {
        return start;
    }
    let receiver_ptr = data_fn(receiver_payload) as *mut u8;
    let mask_ptr = data_fn(mask_payload) as *const u8;
    if receiver_ptr.is_null() || mask_ptr.is_null() {
        return start;
    }
    let start = start as usize;
    let end = len as usize;
    let mask_len = mask_len.max(0) as usize;
    unsafe {
        if mask_len >= 4 {
            let mut i = start;
            while i < end && (i & 3) != 0 {
                let byte = receiver_ptr.add(i);
                *byte ^= *mask_ptr.add(i & 3);
                i += 1;
            }
            let pattern = u32::from_ne_bytes([
                *mask_ptr.add(0),
                *mask_ptr.add(1),
                *mask_ptr.add(2),
                *mask_ptr.add(3),
            ]);
            while i + 4 <= end {
                let word_ptr = receiver_ptr.add(i) as *mut u32;
                let word = std::ptr::read_unaligned(word_ptr);
                std::ptr::write_unaligned(word_ptr, word ^ pattern);
                i += 4;
            }
            while i < end {
                let byte = receiver_ptr.add(i);
                *byte ^= *mask_ptr.add(i & 3);
                i += 1;
            }
        } else {
            for i in start..end {
                let mask = if (i & 3) < mask_len {
                    *mask_ptr.add(i & 3)
                } else {
                    0
                };
                let byte = receiver_ptr.add(i);
                *byte ^= mask;
            }
        }
    }
    if let Some(summary_start) = summary_start {
        record_ws_byte_mask_helper_summary(
            "inplace",
            end.saturating_sub(start) as u64,
            summary_start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64,
        );
    }
    len.saturating_sub(1)
}

#[no_mangle]
pub extern "C" fn jit_typed_array_byte_mask_xor_source_output(
    source_payload: i64,
    mask_payload: i64,
    output_payload: i64,
    offset: i64,
    start: i64,
    len: i64,
) -> i64 {
    let summary_start = ws_byte_mask_helper_summary_every().map(|_| std::time::Instant::now());
    let data_fn = ACTIVE_TYPED_ARRAY_DATA_PTR_FN.with(|c| c.get());
    let len_fn = ACTIVE_TYPED_ARRAY_LEN_FN.with(|c| c.get());
    let Some(data_fn) = data_fn else {
        return -1;
    };
    let Some(len_fn) = len_fn else {
        return -1;
    };
    if offset < 0 || start < 0 || len <= start {
        return -1;
    }
    let source_len = len_fn(source_payload);
    let mask_len = len_fn(mask_payload);
    let output_len = len_fn(output_payload);
    let Some(output_end) = offset.checked_add(len) else {
        return -1;
    };
    if source_len < len || mask_len < 4 || output_len < output_end {
        return -1;
    }
    let source_ptr = data_fn(source_payload) as *const u8;
    let mask_ptr = data_fn(mask_payload) as *const u8;
    let output_ptr = data_fn(output_payload) as *mut u8;
    if source_ptr.is_null() || mask_ptr.is_null() || output_ptr.is_null() {
        return -1;
    }
    let start = start as usize;
    let end = len as usize;
    let offset = offset as usize;
    unsafe {
        let mut i = start;
        while i < end && (i & 3) != 0 {
            *output_ptr.add(offset + i) = *source_ptr.add(i) ^ *mask_ptr.add(i & 3);
            i += 1;
        }
        let pattern = u32::from_ne_bytes([
            *mask_ptr.add(0),
            *mask_ptr.add(1),
            *mask_ptr.add(2),
            *mask_ptr.add(3),
        ]);
        while i + 4 <= end {
            let source_word_ptr = source_ptr.add(i) as *const u32;
            let output_word_ptr = output_ptr.add(offset + i) as *mut u32;
            let source_word = std::ptr::read_unaligned(source_word_ptr);
            std::ptr::write_unaligned(output_word_ptr, source_word ^ pattern);
            i += 4;
        }
        while i < end {
            *output_ptr.add(offset + i) = *source_ptr.add(i) ^ *mask_ptr.add(i & 3);
            i += 1;
        }
    }
    if let Some(summary_start) = summary_start {
        record_ws_byte_mask_helper_summary(
            "source-output",
            end.saturating_sub(start) as u64,
            summary_start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64,
        );
    }
    len.saturating_sub(1)
}

#[no_mangle]
pub extern "C" fn cruft_lejit_site320_typed_array_full_continuation_kernel(
    int32_data_ptr: i64,
    int32_len: i64,
    uint32_data_ptr: i64,
    uint32_len: i64,
    float64_data_ptr: i64,
    float64_len: i64,
    entry_s: i64,
    entry_f: f64,
    entry_j: i64,
    entry_k: i64,
    result_out_buffer: i64,
) -> i64 {
    let trace = std::env::var("CRUFT_LEJIT_SITE320_FULL_CONTINUATION_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if int32_data_ptr == 0
        || uint32_data_ptr == 0
        || float64_data_ptr == 0
        || result_out_buffer == 0
        || int32_len < 64
        || uint32_len < 64
        || float64_len < 64
        || entry_j < 0
        || entry_j > 50000
        || entry_k < 0
        || entry_k > 63
    {
        if trace {
            eprintln!(
                "[site320-full-continuation-helper] status=refused int32_ptr={int32_data_ptr:#x} int32_len={int32_len} uint32_ptr={uint32_data_ptr:#x} uint32_len={uint32_len} float64_ptr={float64_data_ptr:#x} float64_len={float64_len} entry_s={entry_s} entry_f={entry_f:.3} entry_j={entry_j} entry_k={entry_k} out={result_out_buffer:#x} reason=input-contract"
            );
        }
        return 0;
    }

    let i32_ptr = int32_data_ptr as *mut i32;
    let u32_ptr = uint32_data_ptr as *const u32;
    let f64_ptr = float64_data_ptr as *const f64;
    let out = result_out_buffer as *mut i64;
    if i32_ptr.is_null() || u32_ptr.is_null() || f64_ptr.is_null() || out.is_null() {
        if trace {
            eprintln!(
                "[site320-full-continuation-helper] status=refused int32_ptr={int32_data_ptr:#x} uint32_ptr={uint32_data_ptr:#x} float64_ptr={float64_data_ptr:#x} out={result_out_buffer:#x} reason=null-after-cast"
            );
        }
        return 0;
    }

    let mut s = entry_s as i32;
    let mut f = entry_f;
    let mut j = entry_j;
    unsafe {
        if j < 50000 {
            let k = entry_k as usize;
            let i32_value = i32_ptr.add(k).read().wrapping_add(1);
            i32_ptr.add(k).write(i32_value);
            let u32_value = u32_ptr.add(k).read() & 1023;
            s = s.wrapping_add(i32_value).wrapping_add(u32_value as i32);
            f += f64_ptr.add(k).read();
            if f > 4096.0 {
                f -= 4096.0;
            }
            j += 1;
        }
        while j < 50000 {
            let k = ((j.wrapping_mul(9).wrapping_add(5)) & 63) as usize;
            let i32_value = i32_ptr.add(k).read().wrapping_add(1);
            i32_ptr.add(k).write(i32_value);
            let u32_value = u32_ptr.add(k).read() & 1023;
            s = s.wrapping_add(i32_value).wrapping_add(u32_value as i32);
            f += f64_ptr.add(k).read();
            if f > 4096.0 {
                f -= 4096.0;
            }
            j += 1;
        }
        out.add(0).write(i64::from(s));
        out.add(1).write(f.to_bits() as i64);
        out.add(2).write(j);
    }
    if trace {
        eprintln!(
            "[site320-full-continuation-helper] status=ok entry_s={entry_s} entry_f={entry_f:.3} entry_j={entry_j} out_s={} out_f={f:.3} out_j={j} lens=[{int32_len},{uint32_len},{float64_len}]",
            i64::from(s)
        );
    }
    1
}

#[no_mangle]
pub extern "C" fn cruft_lejit_site320_trip_point_trace(
    site_index: i64,
    pc: i64,
    entry_j: i64,
    entry_k: i64,
) -> i64 {
    let trace = std::env::var("CRUFT_LEJIT_SITE320_TRIP_POINT_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    if trace {
        eprintln!(
            "[site320-trip-point-trace] status=reached site_index={site_index} pc={pc} j={entry_j} k={entry_k}"
        );
    }
    1
}

#[no_mangle]
pub extern "C" fn jit_buffer_backing_epoch(buffer_payload: i64) -> i64 {
    ACTIVE_BUFFER_BACKING_EPOCH_FN
        .with(|c| c.get())
        .map(|f| f(buffer_payload))
        .unwrap_or(-1)
}

#[no_mangle]
pub extern "C" fn jit_string_direct_kind(payload: i64) -> i64 {
    ACTIVE_STRING_DIRECT_KIND_FN
        .with(|c| c.get())
        .map(|f| f(payload))
        .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn jit_string_direct_data_ptr(payload: i64) -> i64 {
    ACTIVE_STRING_DIRECT_DATA_PTR_FN
        .with(|c| c.get())
        .map(|f| f(payload))
        .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn jit_string_direct_len(payload: i64) -> i64 {
    ACTIVE_STRING_DIRECT_LEN_FN
        .with(|c| c.get())
        .map(|f| f(payload))
        .unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn jit_css_site813_hash_unit_trace(pc: i64, index: i64, unit: i64) {
    eprintln!("[css-site813-generated-hash-unit] pc={pc} index={index} unit={unit}");
}

#[no_mangle]
pub extern "C" fn jit_css_site813_hash_store_trace(pc: i64, slot: i64, hash: i64) {
    eprintln!("[css-site813-generated-hash-store] pc={pc} slot={slot} hash={hash}");
}

#[no_mangle]
pub extern "C" fn jit_css_site813_charcode_gate_trace(
    pc: i64,
    index: i64,
    payload: i64,
    len: i64,
    outcome: i64,
) {
    eprintln!(
        "[css-site813-charcode-gate] pc={pc} index={index} payload={payload} len={len} outcome={outcome}"
    );
}

#[no_mangle]
pub extern "C" fn jit_string_from_char_code(code_unit: f64) -> f64 {
    call_string_from_char_code(code_unit)
}

#[no_mangle]
pub extern "C" fn jit_string_from_code_point(code_point: f64) -> f64 {
    call_string_from_code_point(code_point)
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_string_from_code_point(arg_upvalue_slot: i64) -> f64 {
    let Some(arg_cell_ptr) = current_value_writeback_cell_ptr(arg_upvalue_slot) else {
        return f64::NAN;
    };
    call_captured_upvalue_string_from_code_point(arg_cell_ptr)
}

#[no_mangle]
pub extern "C" fn jit_string_ctor(value: f64) -> f64 {
    call_string_ctor(value)
}

#[no_mangle]
pub extern "C" fn jit_primitive_number_to_radix_string(value: f64, radix: f64) -> f64 {
    call_primitive_number_to_radix_string(value, radix)
}

#[no_mangle]
pub extern "C" fn jit_string_literal(ptr: i64, len: i64) -> f64 {
    call_string_literal(ptr, len)
}

#[no_mangle]
pub extern "C" fn jit_string_local_const_strict_eq(value: f64, ptr: i64, len: i64) -> f64 {
    call_string_local_const_strict_eq(value, ptr, len)
}

#[no_mangle]
pub extern "C" fn jit_string_local_strict_eq(lhs: f64, rhs: f64) -> f64 {
    call_string_local_strict_eq(lhs, rhs)
}

#[no_mangle]
pub extern "C" fn jit_owned_string_result_len(handle: f64) -> f64 {
    call_owned_string_result_len(handle)
}

#[no_mangle]
pub extern "C" fn jit_entry_owned_string_return_finalize(handle: f64) -> f64 {
    call_entry_owned_string_return_finalize(handle)
}

#[no_mangle]
pub extern "C" fn jit_owned_string_result_len_i64(handle: f64) -> i64 {
    call_owned_string_result_len_i64(handle)
}

#[no_mangle]
pub extern "C" fn jit_owned_string_result_char_code_at(handle: f64, i: i64) -> f64 {
    call_owned_string_result_char_code_at(handle, i)
}

#[no_mangle]
pub extern "C" fn jit_owned_string_result_direct_data_ptr(handle: f64) -> i64 {
    call_owned_string_result_direct_data_ptr(handle)
}

#[no_mangle]
pub extern "C" fn jit_owned_string_result_direct_len(handle: f64) -> i64 {
    call_owned_string_result_direct_len(handle)
}

#[no_mangle]
pub extern "C" fn jit_string_fnv1a_update_owned_value(hash: f64, value: f64) -> f64 {
    call_string_fnv1a_update_owned_value(hash, value)
}

#[no_mangle]
pub extern "C" fn jit_scanner_charcode_isdigit_pair(
    producer_payload: i64,
    consumer_payload: i64,
    index: f64,
) -> f64 {
    call_scanner_charcode_isdigit_pair(producer_payload, consumer_payload, index)
}

#[no_mangle]
pub extern "C" fn jit_site874_token_finalization_string_consumers(token: f64) -> i64 {
    call_site874_token_finalization_string_consumers(token)
}

#[no_mangle]
pub extern "C" fn jit_site874_word_run_continuation_pack(source: f64, token: f64, p: f64) -> i64 {
    call_site874_word_run_continuation_pack(source, token, p)
}

#[no_mangle]
pub extern "C" fn jit_scanner_marker_count_continuation_pack(
    source: f64,
    token: f64,
    p: f64,
) -> i64 {
    call_scanner_marker_count_continuation_pack(source, token, p)
}

#[no_mangle]
pub extern "C" fn jit_identifier_keyword_continuation_pack(
    source: f64,
    token: f64,
    p: f64,
    hash: f64,
) -> i64 {
    call_identifier_keyword_continuation_pack(source, token, p, hash)
}

#[no_mangle]
pub extern "C" fn jit_identifier_keyword_hash_continuation(
    source: f64,
    token: f64,
    p: f64,
    hash: f64,
) -> i64 {
    call_identifier_keyword_hash_continuation(source, token, p, hash)
}

#[no_mangle]
pub extern "C" fn jit_numeric_literal_continuation_pack(source: f64, p: f64, total: f64) -> i64 {
    call_numeric_literal_continuation_pack(source, p, total)
}

#[no_mangle]
pub extern "C" fn jit_numeric_literal_total_continuation(source: f64, p: f64, total: f64) -> i64 {
    call_numeric_literal_total_continuation(source, p, total)
}

#[no_mangle]
pub extern "C" fn jit_whitespace_comment_scanner_counts(source: f64, p: f64, hash: f64) -> i64 {
    call_whitespace_comment_scanner_counts(source, p, hash)
}

#[no_mangle]
pub extern "C" fn jit_whitespace_comment_scanner_hash(source: f64, p: f64, hash: f64) -> i64 {
    call_whitespace_comment_scanner_hash(source, p, hash)
}

#[no_mangle]
pub extern "C" fn jit_string_concat_owned_result(left: f64, right: f64) -> f64 {
    call_string_concat_owned_result(left, right)
}

#[no_mangle]
pub extern "C" fn jit_string_concat_owned_result_writeback(left: f64, right: f64) -> f64 {
    call_string_concat_owned_result_writeback(left, right)
}

#[no_mangle]
pub extern "C" fn jit_string_concat_owned_value(left: f64, right: f64) -> f64 {
    call_string_concat_owned_value(left, right)
}

#[no_mangle]
pub extern "C" fn jit_string_concat_value_owned(left: f64, right: f64) -> f64 {
    call_string_concat_value_owned(left, right)
}

#[no_mangle]
pub extern "C" fn jit_string_concat_owned_value_writeback(left: f64, right: f64) -> f64 {
    call_string_concat_owned_value_writeback(left, right)
}

#[no_mangle]
pub extern "C" fn jit_string_literal_concat_value(ptr: i64, len: i64, right: f64) -> f64 {
    call_string_literal_concat_value(ptr, len, right)
}

#[no_mangle]
pub extern "C" fn jit_string_builder_row_literal_local_mod_literal_local(
    left: f64,
    v1: f64,
    v2: f64,
    modulus: f64,
    v3: f64,
    lit1_ptr: i64,
    lit1_len: i64,
    lit2_ptr: i64,
    lit2_len: i64,
    lit3_ptr: i64,
    lit3_len: i64,
    lit4_ptr: i64,
    lit4_len: i64,
) -> f64 {
    call_string_builder_row_literal_local_mod_literal_local(
        left, v1, v2, modulus, v3, lit1_ptr, lit1_len, lit2_ptr, lit2_len, lit3_ptr, lit3_len,
        lit4_ptr, lit4_len,
    )
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_string_add(left: f64, upvalue_slot: i64) -> f64 {
    call_captured_upvalue_string_add(left, upvalue_slot)
}

#[no_mangle]
pub extern "C" fn jit_string_concat_owned_value_preserve_right(left: f64, right: f64) -> f64 {
    call_string_concat_owned_value_preserve_right(left, right)
}

#[no_mangle]
pub extern "C" fn jit_string_append_primitive_code_unit(
    left: f64,
    payload: i64,
    index_i64: i64,
) -> f64 {
    call_string_append_primitive_code_unit(left, payload, index_i64)
}

#[no_mangle]
pub extern "C" fn jit_string_append_primitive_direct_ascii_code_unit(
    left: f64,
    payload: i64,
    kind: i64,
    data_ptr: i64,
    len: i64,
    index_i64: i64,
) -> f64 {
    call_string_append_primitive_direct_ascii_code_unit(
        left, payload, kind, data_ptr, len, index_i64,
    )
}

#[no_mangle]
pub extern "C" fn jit_primitive_string_ascii_ident_run_len(payload: i64, index_i64: i64) -> i64 {
    call_primitive_string_ascii_ident_run_len(payload, index_i64)
}

#[no_mangle]
pub extern "C" fn jit_string_append_primitive_ascii_ident_run(
    left: f64,
    payload: i64,
    index_i64: i64,
    run_len: i64,
) -> f64 {
    call_string_append_primitive_ascii_ident_run(left, payload, index_i64, run_len)
}

#[no_mangle]
pub extern "C" fn jit_primitive_string_ascii_non_ident_gt32_run_len(
    payload: i64,
    index_i64: i64,
) -> i64 {
    call_primitive_string_ascii_non_ident_gt32_run_len(payload, index_i64)
}

#[no_mangle]
pub extern "C" fn jit_string_append_primitive_ascii_non_ident_gt32_run(
    left: f64,
    payload: i64,
    index_i64: i64,
    run_len: i64,
) -> f64 {
    call_string_append_primitive_ascii_non_ident_gt32_run(left, payload, index_i64, run_len)
}

#[no_mangle]
pub extern "C" fn jit_getindex_string_on_object(receiver_idx: i64, index_i64: i64) -> f64 {
    call_getindex_string_on_object(receiver_idx, index_i64)
}

#[no_mangle]
pub extern "C" fn jit_primitive_string_index_owned(payload: i64, index_i64: i64) -> f64 {
    call_primitive_string_index_owned(payload, index_i64)
}

#[no_mangle]
pub extern "C" fn jit_regexp_exec_ic(receiver_id: i64, arg: f64) -> i64 {
    call_regexp_exec_ic(receiver_id, arg)
}

#[no_mangle]
pub extern "C" fn jit_regexp_test_ic(receiver_id: i64, arg: f64) -> f64 {
    call_regexp_test_ic(receiver_id, arg)
}

#[no_mangle]
pub extern "C" fn jit_regexp_exec_global_object_or_null_ic(receiver_id: i64, arg: f64) -> i64 {
    call_regexp_exec_global_object_or_null_ic(receiver_id, arg)
}

#[no_mangle]
pub extern "C" fn jit_regexp_match_length_count(receiver_id: i64, arg: f64) -> f64 {
    if std::env::var_os("CRUFT_LEJIT_REGEXP_MATCH_LENGTH_TRACE").is_some() {
        eprintln!("[regexp-match-length-helper] receiver_id={receiver_id} arg={arg}");
    }
    call_regexp_match_length_count(receiver_id, arg)
}

#[no_mangle]
pub extern "C" fn jit_to_number_index(obj_id: i64, index: i64) -> f64 {
    call_to_number_index(obj_id, index)
}

#[no_mangle]
pub extern "C" fn jit_string_comma_if_truthy(value: f64) -> f64 {
    call_string_comma_if_truthy(value)
}

#[no_mangle]
pub extern "C" fn jit_array_join_owned_result(receiver_idx: i64, sep: f64) -> f64 {
    call_array_join_owned_result(receiver_idx, sep)
}

pub type SetPropFn = extern "C" fn(i64, i64, f64);
pub const JIT_SETPROP_STATUS_OK: i64 = 0;
pub const JIT_SETPROP_STATUS_MISS: i64 = -1;
pub const JIT_SETPROP_POST_WRITE_STATUS_OK: i64 = 0;
pub const JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS: i64 = -1;
pub const JIT_SETPROP_POST_WRITE_STATUS_AFTER_WRITE_MISS: i64 = -2;
pub const JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_OK: i64 = 0;
pub const JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_MISS: i64 = -1;
pub const JIT_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_MISS: i64 = 0;
pub const JIT_SETINDEX_STATUS_OK: i64 = 0;
pub const JIT_SETINDEX_STATUS_MISS: i64 = -1;
pub type SetPropFreshDataAddFn = extern "C" fn(i64, i64, f64);
pub type SetPropFreshDataAddStatusFn = extern "C" fn(i64, i64, f64) -> i64;
pub type SetPropFreshStringDataAddStatusFn = extern "C" fn(i64, i64, f64) -> i64;
pub type SetPropFreshValueDataAddStatusFn = extern "C" fn(i64, i64, f64) -> i64;
pub type SetPropFreshTaggedValueDataAddStatusFn = extern "C" fn(i64, i64, i64, f64) -> i64;
pub type SetPropValueStatusFn = extern "C" fn(i64, i64, i64, f64) -> i64;
pub type SetPropShapeNumericPostWriteStatusFn = extern "C" fn(i64, i64, f64) -> i64;
pub type ObjectFieldRmwValueCellPublishFn = extern "C" fn(i64, i64) -> i64;
pub type ObjectFieldRmwValueCellPublishIndexFn = extern "C" fn(i64, i64) -> i64;
pub type SetThisPropBoolFn = extern "C" fn(i64, i64, i64);
pub type MworSetPropFn = extern "C" fn(i64, i64, f64);

pub type SetIndexFn = extern "C" fn(i64, i64, f64);

pub type SetIndexStatusFn = extern "C" fn(i64, i64, f64) -> i64;

pub type SetIndexObjFn = extern "C" fn(i64, i64, i64);

pub type SetGlobalVarFn = extern "C" fn(i64, f64);

pub type CallDirect1Fn = extern "C" fn(i64, f64) -> f64;

pub type CapturedUpvalueCall0Fn = extern "C" fn(i64) -> f64;
pub type CapturedUpvalueCall0ObjRetFn = extern "C" fn(i64) -> i64;

pub type CapturedUpvalueCall1Fn = extern "C" fn(i64, i64) -> f64;

pub type CapturedUpvalueCall1ConstFn = extern "C" fn(i64, f64) -> f64;

pub type CapturedUpvaluePredicateCall2Fn = extern "C" fn(i64, i64, i64) -> i64;

pub type CapturedUpvalueAffineCharCodeStrictEqFn = extern "C" fn(i64, i64, i64, i64, i64) -> i64;

pub type CapturedUpvalueRangeHelperPredicateFn = extern "C" fn(i64, i64, i64, i64) -> i64;

pub type CapturedUpvalueAffineHelperConstStrictEqFn = extern "C" fn(i64, i64, i64, i64) -> i64;

pub type CapturedUpvalueAffineHelperPredicateFn = extern "C" fn(i64, i64, i64, i64) -> i64;

pub type CapturedCommentDirectiveHelperFn =
    extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64) -> i64;

pub type CallIndexedDirect1Fn = extern "C" fn(i64, i64, f64) -> f64;
pub type CallDirect1VoidFn = extern "C" fn(i64, f64) -> f64;

pub type CallDirect0Fn = extern "C" fn(i64) -> f64;

pub type CallDirect0ObjRetFn = extern "C" fn(i64) -> i64;

pub type CallDirect1ObjRetFn = extern "C" fn(i64, f64) -> i64;

pub type CallDirect1ObjRetNonNullGuardFn = extern "C" fn(i64, f64) -> i64;

pub type HostMethod1ObjRetFn = extern "C" fn(i64, i64, f64) -> i64;

pub type HostMethod2ObjRetFn = extern "C" fn(i64, i64, f64, f64) -> i64;

pub type HostMethod2VoidFn = extern "C" fn(i64, i64, i64, i64) -> i64;

pub type HostMapStringKeyIncrementFn = extern "C" fn(i64, i64) -> i64;

pub type HostMapSubstrKeyIncrementFn = extern "C" fn(i64, i64, i64, f64, i64, f64) -> i64;

pub type HostMapSubstrKeyIncrementNumFn = extern "C" fn(i64, i64, f64, f64) -> i64;

pub type HostMapSubstrKeyIncrementBatchFn = extern "C" fn(i64, i64, f64, f64, f64) -> i64;

pub type HostMapStorageIdentityFn = extern "C" fn(i64) -> i64;

pub type HostMapStorageSliceKeyIncrementFn = extern "C" fn(i64, i64, i64, i64) -> i64;

pub type HostMethod0NumRetFn = extern "C" fn(i64) -> f64;

pub type HostMethod1NumRetFn = extern "C" fn(i64, i64, i64) -> f64;

pub type HostMethod2TaggedNumRetFn = extern "C" fn(i64, i64, i64, i64, i64, i64) -> f64;

pub type HostMethod3TaggedNumRetFn = extern "C" fn(i64, i64, i64, i64, i64, i64, i64, i64) -> f64;

pub type HostMethod1ObjNumRetFn = extern "C" fn(i64, i64, i64) -> f64;

pub type HostMethod1StringFn = extern "C" fn(i64, i64, f64) -> f64;

pub type HostMethod2StringFn = extern "C" fn(i64, i64, f64, f64) -> f64;

pub type HostMethod2StringLenFn = extern "C" fn(i64, i64, f64, f64) -> f64;

pub type HostMethod4StringFn = extern "C" fn(i64, i64, f64, f64, f64, f64) -> f64;

pub type HostGlobalObjectFn = extern "C" fn(i64, i64) -> i64;

pub type HostGlobalInstanceofFn = extern "C" fn(i64, i64, i64) -> f64;

pub type HostObjectPropStringFn = extern "C" fn(i64, i64) -> f64;

pub type HostObjectPropNumRetFn = extern "C" fn(i64, i64) -> f64;

pub type HostObjectMethod0StringFn = extern "C" fn(i64, i64) -> f64;

pub type HostObjectMethod1StringFn = extern "C" fn(i64, i64, f64) -> f64;

pub type BufferWriteU32BeFn = extern "C" fn(i64, f64, f64) -> f64;

pub type BufferWriteU32BeU32OffsetFn = extern "C" fn(i64, i64, i64) -> f64;

pub type BufferWriteU32LeU32OffsetFn = extern "C" fn(i64, i64, i64) -> f64;

pub type BufferWriteU8U32OffsetFn = extern "C" fn(i64, i64, i64) -> f64;

pub type BufferWriteU16BeU32OffsetFn = extern "C" fn(i64, i64, i64) -> f64;

pub type BufferWriteU16LeU32OffsetFn = extern "C" fn(i64, i64, i64) -> f64;

pub type BufferBackingEpochFn = extern "C" fn(i64) -> i64;

pub type BufferReadU32BeFn = extern "C" fn(i64, f64) -> f64;

pub type BufferReadIntegerOffsetFn = extern "C" fn(i64, i64) -> f64;

pub type HostConstruct0ObjRetFn = extern "C" fn(i64) -> i64;

pub type HostConstruct1ObjRetFn = extern "C" fn(i64, f64) -> i64;

pub type HostConstruct1ObjArgObjRetFn = extern "C" fn(i64, i64) -> i64;

pub type HostConstruct2NumNumObjRetFn = extern "C" fn(i64, f64, f64) -> i64;

pub type HostConstruct3ObjNumNumObjRetFn = extern "C" fn(i64, i64, f64, f64) -> i64;

pub type HostConstruct4ObjMixedNumNumObjRetFn = extern "C" fn(i64, i64, f64, f64, f64) -> i64;

pub type CallDirect1ObjFn = extern "C" fn(i64, i64) -> f64;

pub type CallDirect1ObjObjRetFn = extern "C" fn(i64, i64) -> i64;

pub type CallObjectMethod1ObjBoolFn = extern "C" fn(i64, i64, i64) -> f64;

pub type CallObjectMethod1MixedBoolFn = extern "C" fn(i64, i64, f64) -> f64;

pub type CallObjectMethod1MixedNumRetFn = extern "C" fn(i64, i64, f64) -> f64;

pub type CallObjectMethod1MixedObjRetFn = extern "C" fn(i64, i64, f64) -> i64;

pub type CallObjectMethod1MixedVoidFn = extern "C" fn(i64, i64, f64) -> i64;

pub type CallObjectMethod2MixedBoolFn = extern "C" fn(i64, i64, i64, f64, i64, f64) -> f64;

pub type CallObjectMethod2MixedObjRetFn = extern "C" fn(i64, i64, i64, f64, i64, f64) -> i64;

pub type CallObjectMethod2MixedVoidFn = extern "C" fn(i64, i64, i64, f64, i64, f64) -> i64;

pub type CallObjectMethod3MixedBoolFn =
    extern "C" fn(i64, i64, i64, f64, i64, f64, i64, f64) -> f64;

pub type CallObjectMethod3MixedObjRetFn =
    extern "C" fn(i64, i64, i64, f64, i64, f64, i64, f64) -> i64;

pub type CallObjectMethod5MixedObjRetFn =
    extern "C" fn(i64, i64, i64, f64, i64, f64, i64, f64, i64, f64, i64, f64) -> i64;

pub type CallObjectMethod4MixedObjRetFn =
    extern "C" fn(i64, i64, i64, f64, i64, f64, i64, f64, i64, f64) -> i64;

pub type CallObjectMethod4MixedBoolFn =
    extern "C" fn(i64, i64, i64, f64, i64, f64, i64, f64, i64, f64) -> f64;

pub type CallObjectMethod4MixedVoidFn =
    extern "C" fn(i64, i64, i64, f64, i64, f64, i64, f64, i64, f64) -> i64;

pub type CallObjectMethod6MixedVoidFn =
    extern "C" fn(i64, i64, i64, f64, i64, f64, i64, f64, i64, f64, i64, f64, i64, f64) -> i64;

pub type StableFunctionCall3MixedFn = extern "C" fn(i64, i64, i64, f64, i64, f64) -> f64;

pub type StableFunctionCall2MixedFn = extern "C" fn(i64, i64, i64, f64) -> f64;

pub type CallObjectMethod1ObjVoidFn = extern "C" fn(i64, i64, i64) -> i64;

pub type CallObjectMethod0VoidFn = extern "C" fn(i64, i64) -> i64;

pub type CallObjectMethod0ObjRetFn = extern "C" fn(i64, i64) -> i64;

pub type CallObjectMethod0NumRetFn = extern "C" fn(i64, i64, i64) -> f64;

pub type ForOfFastNextObjectFn = extern "C" fn(i64) -> i64;

pub type ForOfFastNextCollectionCommitFn = extern "C" fn(i64) -> i64;

pub type ForOfFastNextCollectionPairDestructureFn = extern "C" fn(i64) -> i64;

pub type ForOfFastNextCollectionPairPublishCommitFn = extern "C" fn(i64) -> i64;

pub type ForOfFastNextCollectionMapEntryPartsPublishCommitFn = extern "C" fn(i64) -> i64;

pub type ForOfFastNextCollectionMapStorageEntryPublishFn = extern "C" fn(i64) -> i64;

pub type ForOfFastNextCollectionMapStorageEntryPublishDirectCarrierFn =
    extern "C" fn(i64, i64, i64, i64) -> i64;

pub type ForOfFastNextCollectionMapStorageEntryPublishedCommitFn = extern "C" fn(i64) -> i64;

pub type ForOfFastNextCollectionMapStorageGeneratedCursorCommitFn = extern "C" fn(i64, i64) -> i64;

pub type ForOfFastNextScalarFn = extern "C" fn(i64) -> f64;

pub type DestructuringIterOpenObjFn = extern "C" fn(i64) -> i64;

pub type DestructuringIterCloseFn = extern "C" fn(i64) -> i64;

pub type CallDirect2ObjNumFn = extern "C" fn(i64, i64, f64) -> f64;

pub type CallDirect2ObjNumVoidFn = extern "C" fn(i64, i64, f64) -> i64;

pub type CallDirect2MixedVoidFn = extern "C" fn(i64, i64, f64, i64, f64) -> i64;

pub type NbodyAdvanceManyObjNumVoidFn = extern "C" fn(i64, i64, f64, i64) -> i64;

pub type CallDirect3DiagObjNumMixedVoidFn = extern "C" fn(i64, i64, f64, i64, f64) -> i64;

pub type CallDirect3ObjObjObjVoidFn = extern "C" fn(i64, i64, i64, i64) -> i64;

pub type CallDirect3ObjObjObjObjRetFn = extern "C" fn(i64, i64, i64, i64) -> i64;

pub type CallDirect2ObjNumObjRetFn = extern "C" fn(i64, i64, f64) -> i64;

pub type CallDirect2NumNumObjRetFn = extern "C" fn(i64, f64, f64) -> i64;

pub type CallDirect2NumNumFn = extern "C" fn(i64, f64, f64) -> f64;

pub type CallDirect2NumObjFn = extern "C" fn(i64, f64, i64) -> f64;

pub type PackedRangeMembershipDensePtrFn = extern "C" fn(i64) -> i64;

pub type PackedRangeMembershipDenseLenFn = extern "C" fn(i64) -> i64;

pub type CallDirect2NumNumVoidFn = extern "C" fn(i64, f64, f64) -> i64;

pub type CallDirect2ObjObjPredicateFn = extern "C" fn(i64, i64, i64) -> i64;

pub type CallDirect2ObjNumPredicateFn = extern "C" fn(i64, i64, f64) -> i64;

pub type CallDirect2ObjStringPredicateFn = extern "C" fn(i64, i64, f64) -> i64;

pub type CallDirect2NumObjPredicateFn = extern "C" fn(i64, f64, i64) -> i64;

pub type CallCapturedAddArgStoreFn = extern "C" fn(i64, f64) -> f64;

pub type CallCapturedNumericGuardFn = extern "C" fn(i64, i64) -> i64;

pub type CallCapturedLcgRatioFn = extern "C" fn(i64, i64, i64, i64) -> f64;

pub type CallDirect0ValueStoreDeadFn = extern "C" fn(i64, i64) -> i64;

pub type CapturedUpvalueCall0ValueStoreDeadFn = extern "C" fn(i64, i64) -> i64;

pub type CapturedUpvalueCall0PopTokenReturnFn = extern "C" fn(i64, i64, i64) -> i64;

pub type CapturedUpvalueCall1BoolValueStoreKeepFn = extern "C" fn(i64, i64, i64) -> f64;
pub type CallDirect1ValueStoreDeadLanesFn = extern "C" fn(i64, i64, i64, f64) -> i64;
pub type CallDirect2ValueStoreDeadLanesFn = extern "C" fn(i64, i64, i64, f64, i64, f64) -> i64;
pub type CallDirect3NumRetLanesFn = extern "C" fn(i64, i64, f64, i64, f64, i64, f64) -> f64;
pub type CallDirect3ValueStoreDeadLanesFn =
    extern "C" fn(i64, i64, i64, f64, i64, f64, i64, f64) -> i64;

pub type CallDirect4ValueStoreDeadFn = extern "C" fn(i64, i64, i64, i64, i64, i64) -> i64;
pub type CallDirect4ValueStoreDeadLanesFn =
    extern "C" fn(i64, i64, i64, f64, i64, f64, i64, f64, i64, f64) -> i64;
pub type ValueStoreDeadLaneFn = extern "C" fn(i64, i64, i64, f64) -> i64;
pub type CapturedUpvalueCopyDeadFn = extern "C" fn(i64, i64) -> i64;
pub type CapturedUpvalueGeFn = extern "C" fn(i64, i64) -> i64;
pub type CapturedUpvalueLtFn = extern "C" fn(i64, i64) -> i64;
pub type LocalCapturedUpvalueLtFn = extern "C" fn(f64, i64) -> i64;
pub type LocalCapturedUpvalueScaledLtFn = extern "C" fn(f64, f64, i64) -> i64;
pub type CapturedUpvalueConstStrictEqFn = extern "C" fn(i64, i64) -> i64;
pub type CapturedUpvalueBitmaskTruthyFn = extern "C" fn(i64, i64) -> i64;
pub type CapturedUpvalueNumericTruthyBitmaskKeepChainFn = extern "C" fn(i64, i64, i64, i64) -> i64;
pub type CapturedUpvalueBitOrStoreDeadFn = extern "C" fn(i64, i64) -> i64;
pub type CapturedUpvalueAddStoreDeadFn = extern "C" fn(i64, i64) -> i64;
pub type CapturedUpvaluePostIncStoreDeadFn = extern "C" fn(i64) -> i64;
pub type CapturedUpvalueBoolFn = extern "C" fn(i64) -> i64;
pub type CapturedUpvalueNotFn = extern "C" fn(i64) -> i64;

thread_local! {
    static ACTIVE_SETPROP_FN: std::cell::Cell<Option<SetPropFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SETPROP_FRESH_DATA_ADD_FN: std::cell::Cell<Option<SetPropFreshDataAddFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SETPROP_FRESH_DATA_ADD_STATUS_FN: std::cell::Cell<Option<SetPropFreshDataAddStatusFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SETPROP_FRESH_STRING_DATA_ADD_STATUS_FN: std::cell::Cell<Option<SetPropFreshStringDataAddStatusFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SETPROP_FRESH_VALUE_DATA_ADD_STATUS_FN: std::cell::Cell<Option<SetPropFreshValueDataAddStatusFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SETPROP_FRESH_TAGGED_VALUE_DATA_ADD_STATUS_FN: std::cell::Cell<Option<SetPropFreshTaggedValueDataAddStatusFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SETPROP_SHAPE_NUMERIC_POST_WRITE_STATUS_FN: std::cell::Cell<Option<SetPropShapeNumericPostWriteStatusFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_FN: std::cell::Cell<Option<ObjectFieldRmwValueCellPublishFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_FN: std::cell::Cell<Option<ObjectFieldRmwValueCellPublishIndexFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SET_THIS_PROP_BOOL_FN: std::cell::Cell<Option<SetThisPropBoolFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_MWOR_SETPROP_FN: std::cell::Cell<Option<MworSetPropFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SETINDEX_FN: std::cell::Cell<Option<SetIndexFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SETINDEX_STATUS_FN: std::cell::Cell<Option<SetIndexStatusFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SETINDEX_OBJ_FN: std::cell::Cell<Option<SetIndexObjFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_SETGLOBAL_VAR_FN: std::cell::Cell<Option<SetGlobalVarFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT1_FN: std::cell::Cell<Option<CallDirect1Fn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_CALL0_FN: std::cell::Cell<Option<CapturedUpvalueCall0Fn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_CALL0_OBJRET_FN: std::cell::Cell<Option<CapturedUpvalueCall0ObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_CALL1_FN: std::cell::Cell<Option<CapturedUpvalueCall1Fn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_CALL1_CONST_FN: std::cell::Cell<Option<CapturedUpvalueCall1ConstFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_PREDICATE_CALL2_FN: std::cell::Cell<Option<CapturedUpvaluePredicateCall2Fn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_AFFINE_CHARCODE_STRICT_EQ_FN: std::cell::Cell<Option<CapturedUpvalueAffineCharCodeStrictEqFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_RANGE_HELPER_PREDICATE_FN: std::cell::Cell<Option<CapturedUpvalueRangeHelperPredicateFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_AFFINE_HELPER_CONST_STRICT_EQ_FN: std::cell::Cell<Option<CapturedUpvalueAffineHelperConstStrictEqFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_AFFINE_HELPER_PREDICATE_FN: std::cell::Cell<Option<CapturedUpvalueAffineHelperPredicateFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_COMMENT_DIRECTIVE_HELPER_FN: std::cell::Cell<Option<CapturedCommentDirectiveHelperFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_INDEXED_DIRECT1_FN: std::cell::Cell<Option<CallIndexedDirect1Fn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT1_VOID_FN: std::cell::Cell<Option<CallDirect1VoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT0_FN: std::cell::Cell<Option<CallDirect0Fn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT0_OBJRET_FN: std::cell::Cell<Option<CallDirect0ObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT1_OBJRET_FN: std::cell::Cell<Option<CallDirect1ObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT1_OBJRET_NONNULL_GUARD_FN: std::cell::Cell<Option<CallDirect1ObjRetNonNullGuardFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_METHOD1_OBJRET_FN: std::cell::Cell<Option<HostMethod1ObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_METHOD2_OBJRET_FN: std::cell::Cell<Option<HostMethod2ObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_METHOD2_VOID_FN: std::cell::Cell<Option<HostMethod2VoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_MAP_STRING_KEY_INCREMENT_FN: std::cell::Cell<Option<HostMapStringKeyIncrementFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_MAP_SUBSTR_KEY_INCREMENT_FN: std::cell::Cell<Option<HostMapSubstrKeyIncrementFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_MAP_SUBSTR_KEY_INCREMENT_NUM_FN: std::cell::Cell<Option<HostMapSubstrKeyIncrementNumFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_MAP_SUBSTR_KEY_INCREMENT_BATCH_FN: std::cell::Cell<Option<HostMapSubstrKeyIncrementBatchFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_MAP_STORAGE_IDENTITY_FN: std::cell::Cell<Option<HostMapStorageIdentityFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_MAP_STORAGE_SLICE_KEY_INCREMENT_FN: std::cell::Cell<Option<HostMapStorageSliceKeyIncrementFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_METHOD0_NUMRET_FN: std::cell::Cell<Option<HostMethod0NumRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_METHOD1_NUMRET_FN: std::cell::Cell<Option<HostMethod1NumRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_METHOD2_TAGGED_NUMRET_FN: std::cell::Cell<Option<HostMethod2TaggedNumRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_METHOD3_TAGGED_NUMRET_FN: std::cell::Cell<Option<HostMethod3TaggedNumRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_METHOD1_OBJ_NUMRET_FN: std::cell::Cell<Option<HostMethod1ObjNumRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_METHOD1_STRING_FN: std::cell::Cell<Option<HostMethod1StringFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_METHOD2_STRING_FN: std::cell::Cell<Option<HostMethod2StringFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_METHOD2_STRING_LEN_FN: std::cell::Cell<Option<HostMethod2StringLenFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_METHOD4_STRING_FN: std::cell::Cell<Option<HostMethod4StringFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_GLOBAL_OBJECT_FN: std::cell::Cell<Option<HostGlobalObjectFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_GLOBAL_INSTANCEOF_FN: std::cell::Cell<Option<HostGlobalInstanceofFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_OBJECT_PROP_STRING_FN: std::cell::Cell<Option<HostObjectPropStringFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_OBJECT_PROP_NUMRET_FN: std::cell::Cell<Option<HostObjectPropNumRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_OBJECT_METHOD0_STRING_FN: std::cell::Cell<Option<HostObjectMethod0StringFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_OBJECT_METHOD1_STRING_FN: std::cell::Cell<Option<HostObjectMethod1StringFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_WRITE_U32BE_FN: std::cell::Cell<Option<BufferWriteU32BeFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_WRITE_U32BE_U32_OFFSET_FN: std::cell::Cell<Option<BufferWriteU32BeU32OffsetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_WRITE_U32LE_U32_OFFSET_FN: std::cell::Cell<Option<BufferWriteU32LeU32OffsetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_WRITE_U8_U32_OFFSET_FN: std::cell::Cell<Option<BufferWriteU8U32OffsetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_WRITE_U16BE_U32_OFFSET_FN: std::cell::Cell<Option<BufferWriteU16BeU32OffsetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_WRITE_U16LE_U32_OFFSET_FN: std::cell::Cell<Option<BufferWriteU16LeU32OffsetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_BACKING_EPOCH_FN: std::cell::Cell<Option<BufferBackingEpochFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_READ_U32BE_FN: std::cell::Cell<Option<BufferReadU32BeFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_READ_U8_INTEGER_OFFSET_FN: std::cell::Cell<Option<BufferReadIntegerOffsetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_READ_U16BE_INTEGER_OFFSET_FN: std::cell::Cell<Option<BufferReadIntegerOffsetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_READ_U16LE_INTEGER_OFFSET_FN: std::cell::Cell<Option<BufferReadIntegerOffsetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_READ_U32BE_INTEGER_OFFSET_FN: std::cell::Cell<Option<BufferReadIntegerOffsetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_READ_U32LE_INTEGER_OFFSET_FN: std::cell::Cell<Option<BufferReadIntegerOffsetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_BUFFER_READ_I32BE_INTEGER_OFFSET_FN: std::cell::Cell<Option<BufferReadIntegerOffsetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_CONSTRUCT0_OBJRET_FN: std::cell::Cell<Option<HostConstruct0ObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_CONSTRUCT1_OBJRET_FN: std::cell::Cell<Option<HostConstruct1ObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_CONSTRUCT1_OBJARG_OBJRET_FN: std::cell::Cell<Option<HostConstruct1ObjArgObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_CONSTRUCT2_NUM_NUM_OBJRET_FN: std::cell::Cell<Option<HostConstruct2NumNumObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_CONSTRUCT3_OBJ_NUM_NUM_OBJRET_FN: std::cell::Cell<Option<HostConstruct3ObjNumNumObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_HOST_CONSTRUCT4_OBJ_MIXED_NUM_NUM_OBJRET_FN: std::cell::Cell<Option<HostConstruct4ObjMixedNumNumObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT1_OBJ_FN: std::cell::Cell<Option<CallDirect1ObjFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT1_OBJ_OBJRET_FN: std::cell::Cell<Option<CallDirect1ObjObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD1_OBJ_BOOL_FN: std::cell::Cell<Option<CallObjectMethod1ObjBoolFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD1_MIXED_BOOL_FN: std::cell::Cell<Option<CallObjectMethod1MixedBoolFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD1_MIXED_NUMRET_FN: std::cell::Cell<Option<CallObjectMethod1MixedNumRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD1_MIXED_OBJRET_FN: std::cell::Cell<Option<CallObjectMethod1MixedObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD1_MIXED_VOID_FN: std::cell::Cell<Option<CallObjectMethod1MixedVoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD2_MIXED_BOOL_FN: std::cell::Cell<Option<CallObjectMethod2MixedBoolFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD2_MIXED_OBJRET_FN: std::cell::Cell<Option<CallObjectMethod2MixedObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD2_MIXED_VOID_FN: std::cell::Cell<Option<CallObjectMethod2MixedVoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD3_MIXED_BOOL_FN: std::cell::Cell<Option<CallObjectMethod3MixedBoolFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD3_MIXED_OBJRET_FN: std::cell::Cell<Option<CallObjectMethod3MixedObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD5_MIXED_OBJRET_FN: std::cell::Cell<Option<CallObjectMethod5MixedObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD4_MIXED_OBJRET_FN: std::cell::Cell<Option<CallObjectMethod4MixedObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD4_MIXED_BOOL_FN: std::cell::Cell<Option<CallObjectMethod4MixedBoolFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD4_MIXED_VOID_FN: std::cell::Cell<Option<CallObjectMethod4MixedVoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD6_MIXED_VOID_FN: std::cell::Cell<Option<CallObjectMethod6MixedVoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STABLE_FUNCTION_CALL3_MIXED_FN: std::cell::Cell<Option<StableFunctionCall3MixedFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_STABLE_FUNCTION_CALL2_MIXED_FN: std::cell::Cell<Option<StableFunctionCall2MixedFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD1_OBJ_VOID_FN: std::cell::Cell<Option<CallObjectMethod1ObjVoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD0_VOID_FN: std::cell::Cell<Option<CallObjectMethod0VoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD0_OBJRET_FN: std::cell::Cell<Option<CallObjectMethod0ObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_OBJECT_METHOD0_NUMRET_FN: std::cell::Cell<Option<CallObjectMethod0NumRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_FOROF_FASTNEXT_OBJECT_FN: std::cell::Cell<Option<ForOfFastNextObjectFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_FOROF_FASTNEXT_COLLECTION_COMMIT_FN: std::cell::Cell<Option<ForOfFastNextCollectionCommitFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_FOROF_FASTNEXT_COLLECTION_PAIR_DESTRUCTURE_FN: std::cell::Cell<Option<ForOfFastNextCollectionPairDestructureFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_FOROF_FASTNEXT_COLLECTION_PAIR_PUBLISH_COMMIT_FN: std::cell::Cell<Option<ForOfFastNextCollectionPairPublishCommitFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_ENTRY_PARTS_PUBLISH_COMMIT_FN: std::cell::Cell<Option<ForOfFastNextCollectionMapEntryPartsPublishCommitFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISH_FN: std::cell::Cell<Option<ForOfFastNextCollectionMapStorageEntryPublishFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISH_DIRECT_CARRIER_FN: std::cell::Cell<Option<ForOfFastNextCollectionMapStorageEntryPublishDirectCarrierFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISHED_COMMIT_FN: std::cell::Cell<Option<ForOfFastNextCollectionMapStorageEntryPublishedCommitFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_GENERATED_CURSOR_COMMIT_FN: std::cell::Cell<Option<ForOfFastNextCollectionMapStorageGeneratedCursorCommitFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_FOROF_FASTNEXT_SCALAR_FN: std::cell::Cell<Option<ForOfFastNextScalarFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_DESTRUCTURING_ITER_OPEN_OBJ_FN: std::cell::Cell<Option<DestructuringIterOpenObjFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_DESTRUCTURING_ITER_CLOSE_FN: std::cell::Cell<Option<DestructuringIterCloseFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_OBJ_NUM_FN: std::cell::Cell<Option<CallDirect2ObjNumFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_OBJ_NUM_VOID_FN: std::cell::Cell<Option<CallDirect2ObjNumVoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_MIXED_VOID_FN: std::cell::Cell<Option<CallDirect2MixedVoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_NBODY_ADVANCE_MANY_OBJ_NUM_VOID_FN: std::cell::Cell<Option<NbodyAdvanceManyObjNumVoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT3_DIAG_OBJ_NUM_MIXED_VOID_FN: std::cell::Cell<Option<CallDirect3DiagObjNumMixedVoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT3_OBJ_OBJ_OBJ_VOID_FN: std::cell::Cell<Option<CallDirect3ObjObjObjVoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT3_OBJ_OBJ_OBJ_OBJRET_FN: std::cell::Cell<Option<CallDirect3ObjObjObjObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_OBJ_NUM_OBJRET_FN: std::cell::Cell<Option<CallDirect2ObjNumObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_NUM_NUM_OBJRET_FN: std::cell::Cell<Option<CallDirect2NumNumObjRetFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_NUM_NUM_FN: std::cell::Cell<Option<CallDirect2NumNumFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_NUM_OBJ_FN: std::cell::Cell<Option<CallDirect2NumObjFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_PACKED_RANGE_MEMBERSHIP_DENSE_PTR_FN: std::cell::Cell<Option<PackedRangeMembershipDensePtrFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_PACKED_RANGE_MEMBERSHIP_DENSE_LEN_FN: std::cell::Cell<Option<PackedRangeMembershipDenseLenFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_NUM_NUM_VOID_FN: std::cell::Cell<Option<CallDirect2NumNumVoidFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_OBJ_OBJ_PREDICATE_FN: std::cell::Cell<Option<CallDirect2ObjObjPredicateFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_OBJ_NUM_PREDICATE_FN: std::cell::Cell<Option<CallDirect2ObjNumPredicateFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_OBJ_STRING_PREDICATE_FN: std::cell::Cell<Option<CallDirect2ObjStringPredicateFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_NUM_OBJ_PREDICATE_FN: std::cell::Cell<Option<CallDirect2NumObjPredicateFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_CAPTURED_ADD_ARG_STORE_FN: std::cell::Cell<Option<CallCapturedAddArgStoreFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_CAPTURED_NUMERIC_GUARD_FN: std::cell::Cell<Option<CallCapturedNumericGuardFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_CAPTURED_LCG_RATIO_FN: std::cell::Cell<Option<CallCapturedLcgRatioFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT0_VALUE_STORE_DEAD_FN: std::cell::Cell<Option<CallDirect0ValueStoreDeadFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_CALL0_VALUE_STORE_DEAD_FN: std::cell::Cell<Option<CapturedUpvalueCall0ValueStoreDeadFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_CALL0_POP_TOKEN_RETURN_FN: std::cell::Cell<Option<CapturedUpvalueCall0PopTokenReturnFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_CALL1_BOOL_VALUE_STORE_KEEP_FN: std::cell::Cell<Option<CapturedUpvalueCall1BoolValueStoreKeepFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT1_VALUE_STORE_DEAD_LANES_FN: std::cell::Cell<Option<CallDirect1ValueStoreDeadLanesFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT2_VALUE_STORE_DEAD_LANES_FN: std::cell::Cell<Option<CallDirect2ValueStoreDeadLanesFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT3_NUMRET_LANES_FN: std::cell::Cell<Option<CallDirect3NumRetLanesFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT3_VALUE_STORE_DEAD_LANES_FN: std::cell::Cell<Option<CallDirect3ValueStoreDeadLanesFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT4_VALUE_STORE_DEAD_FN: std::cell::Cell<Option<CallDirect4ValueStoreDeadFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CALL_DIRECT4_VALUE_STORE_DEAD_LANES_FN: std::cell::Cell<Option<CallDirect4ValueStoreDeadLanesFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_VALUE_STORE_DEAD_LANE_FN: std::cell::Cell<Option<ValueStoreDeadLaneFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_COPY_DEAD_FN: std::cell::Cell<Option<CapturedUpvalueCopyDeadFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_GE_FN: std::cell::Cell<Option<CapturedUpvalueGeFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_LT_FN: std::cell::Cell<Option<CapturedUpvalueLtFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_LOCAL_CAPTURED_UPVALUE_LT_FN: std::cell::Cell<Option<LocalCapturedUpvalueLtFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_LOCAL_CAPTURED_UPVALUE_SCALED_LT_FN: std::cell::Cell<Option<LocalCapturedUpvalueScaledLtFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_CONST_STRICT_EQ_FN: std::cell::Cell<Option<CapturedUpvalueConstStrictEqFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_STRING_CONST_STRICT_EQ_FN: std::cell::Cell<Option<CapturedUpvalueStringConstStrictEqFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_BITMASK_TRUTHY_FN: std::cell::Cell<Option<CapturedUpvalueBitmaskTruthyFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_NUMERIC_TRUTHY_BITMASK_KEEP_CHAIN_FN: std::cell::Cell<Option<CapturedUpvalueNumericTruthyBitmaskKeepChainFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_BITOR_STORE_DEAD_FN: std::cell::Cell<Option<CapturedUpvalueBitOrStoreDeadFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_ADD_STORE_DEAD_FN: std::cell::Cell<Option<CapturedUpvalueAddStoreDeadFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_POST_INC_STORE_DEAD_FN: std::cell::Cell<Option<CapturedUpvaluePostIncStoreDeadFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_BOOL_FN: std::cell::Cell<Option<CapturedUpvalueBoolFn>> =
        const { std::cell::Cell::new(None) };
    static ACTIVE_CAPTURED_UPVALUE_NOT_FN: std::cell::Cell<Option<CapturedUpvalueNotFn>> =
        const { std::cell::Cell::new(None) };
    static CURRENT_VALUE_WRITEBACK_CELLS: std::cell::RefCell<Vec<(i64, i64)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    static CURRENT_VALUE_WRITEBACK_OWNER_ID: std::cell::Cell<i64> =
        const { std::cell::Cell::new(0) };
}

thread_local! {
    static ACTIVE_SETPROP_VALUE_STATUS_FN: std::cell::Cell<Option<SetPropValueStatusFn>> =
        const { std::cell::Cell::new(None) };
}

pub fn set_active_setprop_fn(f: SetPropFn) {
    ACTIVE_SETPROP_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_setprop_fn() {
    ACTIVE_SETPROP_FN.with(|c| c.set(None));
}
pub fn set_active_setprop_fresh_data_add_fn(f: SetPropFreshDataAddFn) {
    ACTIVE_SETPROP_FRESH_DATA_ADD_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_setprop_fresh_data_add_fn() {
    ACTIVE_SETPROP_FRESH_DATA_ADD_FN.with(|c| c.set(None));
}
pub fn set_active_setprop_fresh_data_add_status_fn(f: SetPropFreshDataAddStatusFn) {
    ACTIVE_SETPROP_FRESH_DATA_ADD_STATUS_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_setprop_fresh_data_add_status_fn() {
    ACTIVE_SETPROP_FRESH_DATA_ADD_STATUS_FN.with(|c| c.set(None));
}
pub fn set_active_setprop_fresh_string_data_add_status_fn(f: SetPropFreshStringDataAddStatusFn) {
    ACTIVE_SETPROP_FRESH_STRING_DATA_ADD_STATUS_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_setprop_fresh_string_data_add_status_fn() {
    ACTIVE_SETPROP_FRESH_STRING_DATA_ADD_STATUS_FN.with(|c| c.set(None));
}
pub fn set_active_setprop_fresh_value_data_add_status_fn(f: SetPropFreshValueDataAddStatusFn) {
    ACTIVE_SETPROP_FRESH_VALUE_DATA_ADD_STATUS_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_setprop_fresh_value_data_add_status_fn() {
    ACTIVE_SETPROP_FRESH_VALUE_DATA_ADD_STATUS_FN.with(|c| c.set(None));
}
pub fn set_active_setprop_fresh_tagged_value_data_add_status_fn(
    f: SetPropFreshTaggedValueDataAddStatusFn,
) {
    ACTIVE_SETPROP_FRESH_TAGGED_VALUE_DATA_ADD_STATUS_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_setprop_fresh_tagged_value_data_add_status_fn() {
    ACTIVE_SETPROP_FRESH_TAGGED_VALUE_DATA_ADD_STATUS_FN.with(|c| c.set(None));
}
pub fn set_active_setprop_value_status_fn(f: SetPropValueStatusFn) {
    ACTIVE_SETPROP_VALUE_STATUS_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_setprop_value_status_fn() {
    ACTIVE_SETPROP_VALUE_STATUS_FN.with(|c| c.set(None));
}
pub fn set_active_setprop_shape_numeric_post_write_status_fn(
    f: SetPropShapeNumericPostWriteStatusFn,
) {
    ACTIVE_SETPROP_SHAPE_NUMERIC_POST_WRITE_STATUS_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_setprop_shape_numeric_post_write_status_fn() {
    ACTIVE_SETPROP_SHAPE_NUMERIC_POST_WRITE_STATUS_FN.with(|c| c.set(None));
}
pub fn set_active_object_field_rmw_value_cell_publish_fn(f: ObjectFieldRmwValueCellPublishFn) {
    ACTIVE_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_object_field_rmw_value_cell_publish_fn() {
    ACTIVE_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_FN.with(|c| c.set(None));
}
pub fn set_active_object_field_rmw_value_cell_publish_index_fn(
    f: ObjectFieldRmwValueCellPublishIndexFn,
) {
    ACTIVE_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_object_field_rmw_value_cell_publish_index_fn() {
    ACTIVE_OBJECT_FIELD_RMW_VALUE_CELL_PUBLISH_INDEX_FN.with(|c| c.set(None));
}
pub fn set_active_set_this_prop_bool_fn(f: SetThisPropBoolFn) {
    ACTIVE_SET_THIS_PROP_BOOL_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_set_this_prop_bool_fn() {
    ACTIVE_SET_THIS_PROP_BOOL_FN.with(|c| c.set(None));
}
pub fn set_active_mwor_setprop_fn(f: MworSetPropFn) {
    ACTIVE_MWOR_SETPROP_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_mwor_setprop_fn() {
    ACTIVE_MWOR_SETPROP_FN.with(|c| c.set(None));
}
pub fn set_active_setindex_fn(f: SetIndexFn) {
    ACTIVE_SETINDEX_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_setindex_fn() {
    ACTIVE_SETINDEX_FN.with(|c| c.set(None));
}
pub fn set_active_setindex_status_fn(f: SetIndexStatusFn) {
    ACTIVE_SETINDEX_STATUS_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_setindex_status_fn() {
    ACTIVE_SETINDEX_STATUS_FN.with(|c| c.set(None));
}
pub fn set_active_setindex_obj_fn(f: SetIndexObjFn) {
    ACTIVE_SETINDEX_OBJ_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_setindex_obj_fn() {
    ACTIVE_SETINDEX_OBJ_FN.with(|c| c.set(None));
}
pub fn set_active_setglobal_var_fn(f: SetGlobalVarFn) {
    ACTIVE_SETGLOBAL_VAR_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_setglobal_var_fn() {
    ACTIVE_SETGLOBAL_VAR_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct1_fn(f: CallDirect1Fn) {
    ACTIVE_CALL_DIRECT1_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_captured_upvalue_call1_fn(f: CapturedUpvalueCall1Fn) {
    ACTIVE_CAPTURED_UPVALUE_CALL1_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_captured_upvalue_call1_const_fn(f: CapturedUpvalueCall1ConstFn) {
    ACTIVE_CAPTURED_UPVALUE_CALL1_CONST_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_captured_upvalue_call0_fn(f: CapturedUpvalueCall0Fn) {
    ACTIVE_CAPTURED_UPVALUE_CALL0_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_captured_upvalue_call0_objret_fn(f: CapturedUpvalueCall0ObjRetFn) {
    ACTIVE_CAPTURED_UPVALUE_CALL0_OBJRET_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_captured_upvalue_predicate_call2_fn(f: CapturedUpvaluePredicateCall2Fn) {
    ACTIVE_CAPTURED_UPVALUE_PREDICATE_CALL2_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_captured_upvalue_affine_charcode_strict_eq_fn(
    f: CapturedUpvalueAffineCharCodeStrictEqFn,
) {
    ACTIVE_CAPTURED_UPVALUE_AFFINE_CHARCODE_STRICT_EQ_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_captured_upvalue_range_helper_predicate_fn(
    f: CapturedUpvalueRangeHelperPredicateFn,
) {
    ACTIVE_CAPTURED_UPVALUE_RANGE_HELPER_PREDICATE_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_captured_upvalue_affine_helper_const_strict_eq_fn(
    f: CapturedUpvalueAffineHelperConstStrictEqFn,
) {
    ACTIVE_CAPTURED_UPVALUE_AFFINE_HELPER_CONST_STRICT_EQ_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_captured_upvalue_affine_helper_predicate_fn(
    f: CapturedUpvalueAffineHelperPredicateFn,
) {
    ACTIVE_CAPTURED_UPVALUE_AFFINE_HELPER_PREDICATE_FN.with(|c| c.set(Some(f)));
}

pub fn set_active_captured_comment_directive_helper_fn(f: CapturedCommentDirectiveHelperFn) {
    ACTIVE_CAPTURED_COMMENT_DIRECTIVE_HELPER_FN.with(|c| c.set(Some(f)));
}

pub fn clear_active_captured_upvalue_call1_fn() {
    ACTIVE_CAPTURED_UPVALUE_CALL1_FN.with(|c| c.set(None));
}
pub fn clear_active_captured_upvalue_call1_const_fn() {
    ACTIVE_CAPTURED_UPVALUE_CALL1_CONST_FN.with(|c| c.set(None));
}
pub fn clear_active_captured_upvalue_call0_fn() {
    ACTIVE_CAPTURED_UPVALUE_CALL0_FN.with(|c| c.set(None));
}
pub fn clear_active_captured_upvalue_call0_objret_fn() {
    ACTIVE_CAPTURED_UPVALUE_CALL0_OBJRET_FN.with(|c| c.set(None));
}
pub fn clear_active_call_direct1_fn() {
    ACTIVE_CALL_DIRECT1_FN.with(|c| c.set(None));
}
pub fn set_active_call_indexed_direct1_fn(f: CallIndexedDirect1Fn) {
    ACTIVE_CALL_INDEXED_DIRECT1_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_indexed_direct1_fn() {
    ACTIVE_CALL_INDEXED_DIRECT1_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct1_void_fn(f: CallDirect1VoidFn) {
    ACTIVE_CALL_DIRECT1_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct1_void_fn() {
    ACTIVE_CALL_DIRECT1_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct0_fn(f: CallDirect0Fn) {
    ACTIVE_CALL_DIRECT0_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct0_fn() {
    ACTIVE_CALL_DIRECT0_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct0_objret_fn(f: CallDirect0ObjRetFn) {
    ACTIVE_CALL_DIRECT0_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct0_objret_fn() {
    ACTIVE_CALL_DIRECT0_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct1_objret_fn(f: CallDirect1ObjRetFn) {
    ACTIVE_CALL_DIRECT1_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct1_objret_fn() {
    ACTIVE_CALL_DIRECT1_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct1_objret_nonnull_guard_fn(f: CallDirect1ObjRetNonNullGuardFn) {
    ACTIVE_CALL_DIRECT1_OBJRET_NONNULL_GUARD_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct1_objret_nonnull_guard_fn() {
    ACTIVE_CALL_DIRECT1_OBJRET_NONNULL_GUARD_FN.with(|c| c.set(None));
}
pub fn set_active_host_method1_objret_fn(f: HostMethod1ObjRetFn) {
    ACTIVE_HOST_METHOD1_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_method1_objret_fn() {
    ACTIVE_HOST_METHOD1_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_host_method2_objret_fn(f: HostMethod2ObjRetFn) {
    ACTIVE_HOST_METHOD2_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_method2_objret_fn() {
    ACTIVE_HOST_METHOD2_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_host_method2_void_fn(f: HostMethod2VoidFn) {
    ACTIVE_HOST_METHOD2_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_method2_void_fn() {
    ACTIVE_HOST_METHOD2_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_host_map_string_key_increment_fn(f: HostMapStringKeyIncrementFn) {
    ACTIVE_HOST_MAP_STRING_KEY_INCREMENT_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_map_string_key_increment_fn() {
    ACTIVE_HOST_MAP_STRING_KEY_INCREMENT_FN.with(|c| c.set(None));
}
pub fn set_active_host_map_substr_key_increment_fn(f: HostMapSubstrKeyIncrementFn) {
    ACTIVE_HOST_MAP_SUBSTR_KEY_INCREMENT_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_map_substr_key_increment_fn() {
    ACTIVE_HOST_MAP_SUBSTR_KEY_INCREMENT_FN.with(|c| c.set(None));
}
pub fn set_active_host_map_substr_key_increment_num_fn(f: HostMapSubstrKeyIncrementNumFn) {
    ACTIVE_HOST_MAP_SUBSTR_KEY_INCREMENT_NUM_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_map_substr_key_increment_num_fn() {
    ACTIVE_HOST_MAP_SUBSTR_KEY_INCREMENT_NUM_FN.with(|c| c.set(None));
}
pub fn set_active_host_map_substr_key_increment_batch_fn(f: HostMapSubstrKeyIncrementBatchFn) {
    ACTIVE_HOST_MAP_SUBSTR_KEY_INCREMENT_BATCH_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_map_substr_key_increment_batch_fn() {
    ACTIVE_HOST_MAP_SUBSTR_KEY_INCREMENT_BATCH_FN.with(|c| c.set(None));
}
pub fn set_active_host_map_storage_identity_fn(f: HostMapStorageIdentityFn) {
    ACTIVE_HOST_MAP_STORAGE_IDENTITY_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_map_storage_identity_fn() {
    ACTIVE_HOST_MAP_STORAGE_IDENTITY_FN.with(|c| c.set(None));
}
pub fn set_active_host_map_storage_slice_key_increment_fn(f: HostMapStorageSliceKeyIncrementFn) {
    ACTIVE_HOST_MAP_STORAGE_SLICE_KEY_INCREMENT_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_map_storage_slice_key_increment_fn() {
    ACTIVE_HOST_MAP_STORAGE_SLICE_KEY_INCREMENT_FN.with(|c| c.set(None));
}

fn host_map_substr_key_increment_wrapper_trace_enabled() -> bool {
    static TRACE_ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE_ENABLED.get_or_init(|| {
        std::env::var_os("CRUFT_LEJIT_MAP_SUBSTR_KEY_INCREMENT_WRAPPER_TRACE").is_some()
    })
}

fn trace_host_map_substr_key_increment_wrapper(
    active: bool,
    status: i64,
    receiver_payload: i64,
    string_payload: i64,
    arg0_tag: i64,
    arg1_tag: i64,
) {
    static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    static EVERY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    let calls = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let every = *EVERY.get_or_init(|| {
        std::env::var("CRUFT_LEJIT_MAP_SUBSTR_KEY_INCREMENT_WRAPPER_TRACE_EVERY")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(100_000)
    });
    if calls <= 8 || calls % every == 0 {
        eprintln!(
            "[lejit-map-substr-key-increment-wrapper-trace] calls={calls} active={active} status={status} receiver_payload={receiver_payload} string_payload={string_payload} arg0_tag={arg0_tag} arg1_tag={arg1_tag}"
        );
    }
}

pub fn set_active_host_method0_numret_fn(f: HostMethod0NumRetFn) {
    ACTIVE_HOST_METHOD0_NUMRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_method0_numret_fn() {
    ACTIVE_HOST_METHOD0_NUMRET_FN.with(|c| c.set(None));
}
pub fn set_active_host_method1_numret_fn(f: HostMethod1NumRetFn) {
    ACTIVE_HOST_METHOD1_NUMRET_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_host_method2_tagged_numret_fn(f: HostMethod2TaggedNumRetFn) {
    ACTIVE_HOST_METHOD2_TAGGED_NUMRET_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_host_method3_tagged_numret_fn(f: HostMethod3TaggedNumRetFn) {
    ACTIVE_HOST_METHOD3_TAGGED_NUMRET_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_host_method1_obj_numret_fn(f: HostMethod1ObjNumRetFn) {
    ACTIVE_HOST_METHOD1_OBJ_NUMRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_method1_numret_fn() {
    ACTIVE_HOST_METHOD1_NUMRET_FN.with(|c| c.set(None));
}
pub fn clear_active_host_method2_tagged_numret_fn() {
    ACTIVE_HOST_METHOD2_TAGGED_NUMRET_FN.with(|c| c.set(None));
}
pub fn clear_active_host_method3_tagged_numret_fn() {
    ACTIVE_HOST_METHOD3_TAGGED_NUMRET_FN.with(|c| c.set(None));
}
pub fn clear_active_host_method1_obj_numret_fn() {
    ACTIVE_HOST_METHOD1_OBJ_NUMRET_FN.with(|c| c.set(None));
}
pub fn set_active_host_method1_string_fn(f: HostMethod1StringFn) {
    ACTIVE_HOST_METHOD1_STRING_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_method1_string_fn() {
    ACTIVE_HOST_METHOD1_STRING_FN.with(|c| c.set(None));
}
pub fn set_active_host_method2_string_fn(f: HostMethod2StringFn) {
    ACTIVE_HOST_METHOD2_STRING_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_method2_string_fn() {
    ACTIVE_HOST_METHOD2_STRING_FN.with(|c| c.set(None));
}
pub fn set_active_host_method2_string_len_fn(f: HostMethod2StringLenFn) {
    ACTIVE_HOST_METHOD2_STRING_LEN_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_method2_string_len_fn() {
    ACTIVE_HOST_METHOD2_STRING_LEN_FN.with(|c| c.set(None));
}
pub fn set_active_host_method4_string_fn(f: HostMethod4StringFn) {
    ACTIVE_HOST_METHOD4_STRING_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_method4_string_fn() {
    ACTIVE_HOST_METHOD4_STRING_FN.with(|c| c.set(None));
}
pub fn set_active_host_global_object_fn(f: HostGlobalObjectFn) {
    ACTIVE_HOST_GLOBAL_OBJECT_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_global_object_fn() {
    ACTIVE_HOST_GLOBAL_OBJECT_FN.with(|c| c.set(None));
}
pub fn set_active_host_global_instanceof_fn(f: HostGlobalInstanceofFn) {
    ACTIVE_HOST_GLOBAL_INSTANCEOF_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_global_instanceof_fn() {
    ACTIVE_HOST_GLOBAL_INSTANCEOF_FN.with(|c| c.set(None));
}
pub fn set_active_host_object_prop_string_fn(f: HostObjectPropStringFn) {
    ACTIVE_HOST_OBJECT_PROP_STRING_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_object_prop_string_fn() {
    ACTIVE_HOST_OBJECT_PROP_STRING_FN.with(|c| c.set(None));
}
pub fn set_active_host_object_prop_numret_fn(f: HostObjectPropNumRetFn) {
    ACTIVE_HOST_OBJECT_PROP_NUMRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_object_prop_numret_fn() {
    ACTIVE_HOST_OBJECT_PROP_NUMRET_FN.with(|c| c.set(None));
}
pub fn set_active_host_object_method0_string_fn(f: HostObjectMethod0StringFn) {
    ACTIVE_HOST_OBJECT_METHOD0_STRING_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_object_method0_string_fn() {
    ACTIVE_HOST_OBJECT_METHOD0_STRING_FN.with(|c| c.set(None));
}
pub fn set_active_host_object_method1_string_fn(f: HostObjectMethod1StringFn) {
    ACTIVE_HOST_OBJECT_METHOD1_STRING_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_object_method1_string_fn() {
    ACTIVE_HOST_OBJECT_METHOD1_STRING_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_write_u32be_fn(f: BufferWriteU32BeFn) {
    ACTIVE_BUFFER_WRITE_U32BE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_write_u32be_fn() {
    ACTIVE_BUFFER_WRITE_U32BE_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_write_u32be_u32_offset_fn(f: BufferWriteU32BeU32OffsetFn) {
    ACTIVE_BUFFER_WRITE_U32BE_U32_OFFSET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_write_u32be_u32_offset_fn() {
    ACTIVE_BUFFER_WRITE_U32BE_U32_OFFSET_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_write_u32le_u32_offset_fn(f: BufferWriteU32LeU32OffsetFn) {
    ACTIVE_BUFFER_WRITE_U32LE_U32_OFFSET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_write_u32le_u32_offset_fn() {
    ACTIVE_BUFFER_WRITE_U32LE_U32_OFFSET_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_write_u8_u32_offset_fn(f: BufferWriteU8U32OffsetFn) {
    ACTIVE_BUFFER_WRITE_U8_U32_OFFSET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_write_u8_u32_offset_fn() {
    ACTIVE_BUFFER_WRITE_U8_U32_OFFSET_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_write_u16be_u32_offset_fn(f: BufferWriteU16BeU32OffsetFn) {
    ACTIVE_BUFFER_WRITE_U16BE_U32_OFFSET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_write_u16be_u32_offset_fn() {
    ACTIVE_BUFFER_WRITE_U16BE_U32_OFFSET_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_write_u16le_u32_offset_fn(f: BufferWriteU16LeU32OffsetFn) {
    ACTIVE_BUFFER_WRITE_U16LE_U32_OFFSET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_write_u16le_u32_offset_fn() {
    ACTIVE_BUFFER_WRITE_U16LE_U32_OFFSET_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_backing_epoch_fn(f: BufferBackingEpochFn) {
    ACTIVE_BUFFER_BACKING_EPOCH_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_backing_epoch_fn() {
    ACTIVE_BUFFER_BACKING_EPOCH_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_read_u32be_fn(f: BufferReadU32BeFn) {
    ACTIVE_BUFFER_READ_U32BE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_read_u32be_fn() {
    ACTIVE_BUFFER_READ_U32BE_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_read_u8_integer_offset_fn(f: BufferReadIntegerOffsetFn) {
    ACTIVE_BUFFER_READ_U8_INTEGER_OFFSET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_read_u8_integer_offset_fn() {
    ACTIVE_BUFFER_READ_U8_INTEGER_OFFSET_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_read_u16be_integer_offset_fn(f: BufferReadIntegerOffsetFn) {
    ACTIVE_BUFFER_READ_U16BE_INTEGER_OFFSET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_read_u16be_integer_offset_fn() {
    ACTIVE_BUFFER_READ_U16BE_INTEGER_OFFSET_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_read_u16le_integer_offset_fn(f: BufferReadIntegerOffsetFn) {
    ACTIVE_BUFFER_READ_U16LE_INTEGER_OFFSET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_read_u16le_integer_offset_fn() {
    ACTIVE_BUFFER_READ_U16LE_INTEGER_OFFSET_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_read_u32be_integer_offset_fn(f: BufferReadIntegerOffsetFn) {
    ACTIVE_BUFFER_READ_U32BE_INTEGER_OFFSET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_read_u32be_integer_offset_fn() {
    ACTIVE_BUFFER_READ_U32BE_INTEGER_OFFSET_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_read_u32le_integer_offset_fn(f: BufferReadIntegerOffsetFn) {
    ACTIVE_BUFFER_READ_U32LE_INTEGER_OFFSET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_read_u32le_integer_offset_fn() {
    ACTIVE_BUFFER_READ_U32LE_INTEGER_OFFSET_FN.with(|c| c.set(None));
}
pub fn set_active_buffer_read_i32be_integer_offset_fn(f: BufferReadIntegerOffsetFn) {
    ACTIVE_BUFFER_READ_I32BE_INTEGER_OFFSET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_buffer_read_i32be_integer_offset_fn() {
    ACTIVE_BUFFER_READ_I32BE_INTEGER_OFFSET_FN.with(|c| c.set(None));
}
pub fn set_active_host_construct1_objret_fn(f: HostConstruct1ObjRetFn) {
    ACTIVE_HOST_CONSTRUCT1_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_host_construct1_objarg_objret_fn(f: HostConstruct1ObjArgObjRetFn) {
    ACTIVE_HOST_CONSTRUCT1_OBJARG_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_host_construct0_objret_fn(f: HostConstruct0ObjRetFn) {
    ACTIVE_HOST_CONSTRUCT0_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_construct0_objret_fn() {
    ACTIVE_HOST_CONSTRUCT0_OBJRET_FN.with(|c| c.set(None));
}
pub fn clear_active_host_construct1_objret_fn() {
    ACTIVE_HOST_CONSTRUCT1_OBJRET_FN.with(|c| c.set(None));
}
pub fn clear_active_host_construct1_objarg_objret_fn() {
    ACTIVE_HOST_CONSTRUCT1_OBJARG_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_host_construct2_num_num_objret_fn(f: HostConstruct2NumNumObjRetFn) {
    ACTIVE_HOST_CONSTRUCT2_NUM_NUM_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_construct2_num_num_objret_fn() {
    ACTIVE_HOST_CONSTRUCT2_NUM_NUM_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_host_construct3_obj_num_num_objret_fn(f: HostConstruct3ObjNumNumObjRetFn) {
    ACTIVE_HOST_CONSTRUCT3_OBJ_NUM_NUM_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_construct3_obj_num_num_objret_fn() {
    ACTIVE_HOST_CONSTRUCT3_OBJ_NUM_NUM_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_host_construct4_obj_mixed_num_num_objret_fn(
    f: HostConstruct4ObjMixedNumNumObjRetFn,
) {
    ACTIVE_HOST_CONSTRUCT4_OBJ_MIXED_NUM_NUM_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_host_construct4_obj_mixed_num_num_objret_fn() {
    ACTIVE_HOST_CONSTRUCT4_OBJ_MIXED_NUM_NUM_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct1_obj_fn(f: CallDirect1ObjFn) {
    ACTIVE_CALL_DIRECT1_OBJ_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct1_obj_fn() {
    ACTIVE_CALL_DIRECT1_OBJ_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct1_obj_objret_fn(f: CallDirect1ObjObjRetFn) {
    ACTIVE_CALL_DIRECT1_OBJ_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct1_obj_objret_fn() {
    ACTIVE_CALL_DIRECT1_OBJ_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method1_obj_bool_fn(f: CallObjectMethod1ObjBoolFn) {
    ACTIVE_CALL_OBJECT_METHOD1_OBJ_BOOL_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method1_obj_bool_fn() {
    ACTIVE_CALL_OBJECT_METHOD1_OBJ_BOOL_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method1_mixed_bool_fn(f: CallObjectMethod1MixedBoolFn) {
    ACTIVE_CALL_OBJECT_METHOD1_MIXED_BOOL_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method1_mixed_bool_fn() {
    ACTIVE_CALL_OBJECT_METHOD1_MIXED_BOOL_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method1_mixed_numret_fn(f: CallObjectMethod1MixedNumRetFn) {
    ACTIVE_CALL_OBJECT_METHOD1_MIXED_NUMRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method1_mixed_numret_fn() {
    ACTIVE_CALL_OBJECT_METHOD1_MIXED_NUMRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method1_mixed_objret_fn(f: CallObjectMethod1MixedObjRetFn) {
    ACTIVE_CALL_OBJECT_METHOD1_MIXED_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method1_mixed_objret_fn() {
    ACTIVE_CALL_OBJECT_METHOD1_MIXED_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method1_mixed_void_fn(f: CallObjectMethod1MixedVoidFn) {
    ACTIVE_CALL_OBJECT_METHOD1_MIXED_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method1_mixed_void_fn() {
    ACTIVE_CALL_OBJECT_METHOD1_MIXED_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method2_mixed_bool_fn(f: CallObjectMethod2MixedBoolFn) {
    ACTIVE_CALL_OBJECT_METHOD2_MIXED_BOOL_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method2_mixed_bool_fn() {
    ACTIVE_CALL_OBJECT_METHOD2_MIXED_BOOL_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method2_mixed_objret_fn(f: CallObjectMethod2MixedObjRetFn) {
    ACTIVE_CALL_OBJECT_METHOD2_MIXED_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method2_mixed_objret_fn() {
    ACTIVE_CALL_OBJECT_METHOD2_MIXED_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method2_mixed_void_fn(f: CallObjectMethod2MixedVoidFn) {
    ACTIVE_CALL_OBJECT_METHOD2_MIXED_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method2_mixed_void_fn() {
    ACTIVE_CALL_OBJECT_METHOD2_MIXED_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method3_mixed_bool_fn(f: CallObjectMethod3MixedBoolFn) {
    ACTIVE_CALL_OBJECT_METHOD3_MIXED_BOOL_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method3_mixed_bool_fn() {
    ACTIVE_CALL_OBJECT_METHOD3_MIXED_BOOL_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method3_mixed_objret_fn(f: CallObjectMethod3MixedObjRetFn) {
    ACTIVE_CALL_OBJECT_METHOD3_MIXED_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method3_mixed_objret_fn() {
    ACTIVE_CALL_OBJECT_METHOD3_MIXED_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method5_mixed_objret_fn(f: CallObjectMethod5MixedObjRetFn) {
    ACTIVE_CALL_OBJECT_METHOD5_MIXED_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method5_mixed_objret_fn() {
    ACTIVE_CALL_OBJECT_METHOD5_MIXED_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method4_mixed_objret_fn(f: CallObjectMethod4MixedObjRetFn) {
    ACTIVE_CALL_OBJECT_METHOD4_MIXED_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method4_mixed_objret_fn() {
    ACTIVE_CALL_OBJECT_METHOD4_MIXED_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method4_mixed_bool_fn(f: CallObjectMethod4MixedBoolFn) {
    ACTIVE_CALL_OBJECT_METHOD4_MIXED_BOOL_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method4_mixed_bool_fn() {
    ACTIVE_CALL_OBJECT_METHOD4_MIXED_BOOL_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method4_mixed_void_fn(f: CallObjectMethod4MixedVoidFn) {
    ACTIVE_CALL_OBJECT_METHOD4_MIXED_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method4_mixed_void_fn() {
    ACTIVE_CALL_OBJECT_METHOD4_MIXED_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method6_mixed_void_fn(f: CallObjectMethod6MixedVoidFn) {
    ACTIVE_CALL_OBJECT_METHOD6_MIXED_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method6_mixed_void_fn() {
    ACTIVE_CALL_OBJECT_METHOD6_MIXED_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_stable_function_call3_mixed_fn(f: StableFunctionCall3MixedFn) {
    ACTIVE_STABLE_FUNCTION_CALL3_MIXED_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_stable_function_call3_mixed_fn() {
    ACTIVE_STABLE_FUNCTION_CALL3_MIXED_FN.with(|c| c.set(None));
}
pub fn set_active_stable_function_call2_mixed_fn(f: StableFunctionCall2MixedFn) {
    ACTIVE_STABLE_FUNCTION_CALL2_MIXED_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_stable_function_call2_mixed_fn() {
    ACTIVE_STABLE_FUNCTION_CALL2_MIXED_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method1_obj_void_fn(f: CallObjectMethod1ObjVoidFn) {
    ACTIVE_CALL_OBJECT_METHOD1_OBJ_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method1_obj_void_fn() {
    ACTIVE_CALL_OBJECT_METHOD1_OBJ_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method0_void_fn(f: CallObjectMethod0VoidFn) {
    ACTIVE_CALL_OBJECT_METHOD0_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method0_void_fn() {
    ACTIVE_CALL_OBJECT_METHOD0_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method0_objret_fn(f: CallObjectMethod0ObjRetFn) {
    ACTIVE_CALL_OBJECT_METHOD0_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method0_objret_fn() {
    ACTIVE_CALL_OBJECT_METHOD0_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_object_method0_numret_fn(f: CallObjectMethod0NumRetFn) {
    ACTIVE_CALL_OBJECT_METHOD0_NUMRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_object_method0_numret_fn() {
    ACTIVE_CALL_OBJECT_METHOD0_NUMRET_FN.with(|c| c.set(None));
}
pub fn set_active_forof_fastnext_object_fn(f: ForOfFastNextObjectFn) {
    ACTIVE_FOROF_FASTNEXT_OBJECT_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_forof_fastnext_object_fn() {
    ACTIVE_FOROF_FASTNEXT_OBJECT_FN.with(|c| c.set(None));
}
pub fn set_active_forof_fastnext_collection_commit_fn(f: ForOfFastNextCollectionCommitFn) {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_COMMIT_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_forof_fastnext_collection_commit_fn() {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_COMMIT_FN.with(|c| c.set(None));
}
pub fn set_active_forof_fastnext_collection_pair_destructure_fn(
    f: ForOfFastNextCollectionPairDestructureFn,
) {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_PAIR_DESTRUCTURE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_forof_fastnext_collection_pair_destructure_fn() {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_PAIR_DESTRUCTURE_FN.with(|c| c.set(None));
}
pub fn set_active_forof_fastnext_collection_pair_publish_commit_fn(
    f: ForOfFastNextCollectionPairPublishCommitFn,
) {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_PAIR_PUBLISH_COMMIT_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_forof_fastnext_collection_pair_publish_commit_fn() {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_PAIR_PUBLISH_COMMIT_FN.with(|c| c.set(None));
}
pub fn set_active_forof_fastnext_collection_map_entry_parts_publish_commit_fn(
    f: ForOfFastNextCollectionMapEntryPartsPublishCommitFn,
) {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_ENTRY_PARTS_PUBLISH_COMMIT_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_forof_fastnext_collection_map_entry_parts_publish_commit_fn() {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_ENTRY_PARTS_PUBLISH_COMMIT_FN.with(|c| c.set(None));
}
pub fn set_active_forof_fastnext_collection_map_storage_entry_publish_fn(
    f: ForOfFastNextCollectionMapStorageEntryPublishFn,
) {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISH_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_forof_fastnext_collection_map_storage_entry_publish_fn() {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISH_FN.with(|c| c.set(None));
}
pub fn set_active_forof_fastnext_collection_map_storage_entry_publish_direct_carrier_fn(
    f: ForOfFastNextCollectionMapStorageEntryPublishDirectCarrierFn,
) {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISH_DIRECT_CARRIER_FN
        .with(|c| c.set(Some(f)));
}
pub fn clear_active_forof_fastnext_collection_map_storage_entry_publish_direct_carrier_fn() {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISH_DIRECT_CARRIER_FN
        .with(|c| c.set(None));
}
pub fn set_active_forof_fastnext_collection_map_storage_entry_published_commit_fn(
    f: ForOfFastNextCollectionMapStorageEntryPublishedCommitFn,
) {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISHED_COMMIT_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_forof_fastnext_collection_map_storage_entry_published_commit_fn() {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISHED_COMMIT_FN.with(|c| c.set(None));
}
pub fn set_active_forof_fastnext_collection_map_storage_generated_cursor_commit_fn(
    f: ForOfFastNextCollectionMapStorageGeneratedCursorCommitFn,
) {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_GENERATED_CURSOR_COMMIT_FN
        .with(|c| c.set(Some(f)));
}
pub fn clear_active_forof_fastnext_collection_map_storage_generated_cursor_commit_fn() {
    ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_GENERATED_CURSOR_COMMIT_FN.with(|c| c.set(None));
}
pub fn set_active_forof_fastnext_scalar_fn(f: ForOfFastNextScalarFn) {
    ACTIVE_FOROF_FASTNEXT_SCALAR_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_forof_fastnext_scalar_fn() {
    ACTIVE_FOROF_FASTNEXT_SCALAR_FN.with(|c| c.set(None));
}
pub fn set_active_destructuring_iter_open_obj_fn(f: DestructuringIterOpenObjFn) {
    ACTIVE_DESTRUCTURING_ITER_OPEN_OBJ_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_destructuring_iter_open_obj_fn() {
    ACTIVE_DESTRUCTURING_ITER_OPEN_OBJ_FN.with(|c| c.set(None));
}
pub fn set_active_destructuring_iter_close_fn(f: DestructuringIterCloseFn) {
    ACTIVE_DESTRUCTURING_ITER_CLOSE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_destructuring_iter_close_fn() {
    ACTIVE_DESTRUCTURING_ITER_CLOSE_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_obj_num_fn(f: CallDirect2ObjNumFn) {
    ACTIVE_CALL_DIRECT2_OBJ_NUM_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_obj_num_fn() {
    ACTIVE_CALL_DIRECT2_OBJ_NUM_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_obj_num_void_fn(f: CallDirect2ObjNumVoidFn) {
    ACTIVE_CALL_DIRECT2_OBJ_NUM_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_obj_num_void_fn() {
    ACTIVE_CALL_DIRECT2_OBJ_NUM_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_mixed_void_fn(f: CallDirect2MixedVoidFn) {
    ACTIVE_CALL_DIRECT2_MIXED_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_mixed_void_fn() {
    ACTIVE_CALL_DIRECT2_MIXED_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_nbody_advance_many_obj_num_void_fn(f: NbodyAdvanceManyObjNumVoidFn) {
    ACTIVE_NBODY_ADVANCE_MANY_OBJ_NUM_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_nbody_advance_many_obj_num_void_fn() {
    ACTIVE_NBODY_ADVANCE_MANY_OBJ_NUM_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct3_diag_obj_num_mixed_void_fn(f: CallDirect3DiagObjNumMixedVoidFn) {
    ACTIVE_CALL_DIRECT3_DIAG_OBJ_NUM_MIXED_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct3_diag_obj_num_mixed_void_fn() {
    ACTIVE_CALL_DIRECT3_DIAG_OBJ_NUM_MIXED_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct3_obj_obj_obj_void_fn(f: CallDirect3ObjObjObjVoidFn) {
    ACTIVE_CALL_DIRECT3_OBJ_OBJ_OBJ_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct3_obj_obj_obj_void_fn() {
    ACTIVE_CALL_DIRECT3_OBJ_OBJ_OBJ_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct3_obj_obj_obj_objret_fn(f: CallDirect3ObjObjObjObjRetFn) {
    ACTIVE_CALL_DIRECT3_OBJ_OBJ_OBJ_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct3_obj_obj_obj_objret_fn() {
    ACTIVE_CALL_DIRECT3_OBJ_OBJ_OBJ_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_obj_num_objret_fn(f: CallDirect2ObjNumObjRetFn) {
    ACTIVE_CALL_DIRECT2_OBJ_NUM_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_obj_num_objret_fn() {
    ACTIVE_CALL_DIRECT2_OBJ_NUM_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_num_num_objret_fn(f: CallDirect2NumNumObjRetFn) {
    ACTIVE_CALL_DIRECT2_NUM_NUM_OBJRET_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_num_num_objret_fn() {
    ACTIVE_CALL_DIRECT2_NUM_NUM_OBJRET_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_num_num_fn(f: CallDirect2NumNumFn) {
    ACTIVE_CALL_DIRECT2_NUM_NUM_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_num_num_fn() {
    ACTIVE_CALL_DIRECT2_NUM_NUM_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_num_obj_fn(f: CallDirect2NumObjFn) {
    ACTIVE_CALL_DIRECT2_NUM_OBJ_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_num_obj_fn() {
    ACTIVE_CALL_DIRECT2_NUM_OBJ_FN.with(|c| c.set(None));
}
pub fn set_active_packed_range_membership_dense_ptr_fn(f: PackedRangeMembershipDensePtrFn) {
    ACTIVE_PACKED_RANGE_MEMBERSHIP_DENSE_PTR_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_packed_range_membership_dense_ptr_fn() {
    ACTIVE_PACKED_RANGE_MEMBERSHIP_DENSE_PTR_FN.with(|c| c.set(None));
}
pub fn set_active_packed_range_membership_dense_len_fn(f: PackedRangeMembershipDenseLenFn) {
    ACTIVE_PACKED_RANGE_MEMBERSHIP_DENSE_LEN_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_packed_range_membership_dense_len_fn() {
    ACTIVE_PACKED_RANGE_MEMBERSHIP_DENSE_LEN_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_num_num_void_fn(f: CallDirect2NumNumVoidFn) {
    ACTIVE_CALL_DIRECT2_NUM_NUM_VOID_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_num_num_void_fn() {
    ACTIVE_CALL_DIRECT2_NUM_NUM_VOID_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_obj_obj_predicate_fn(f: CallDirect2ObjObjPredicateFn) {
    ACTIVE_CALL_DIRECT2_OBJ_OBJ_PREDICATE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_obj_obj_predicate_fn() {
    ACTIVE_CALL_DIRECT2_OBJ_OBJ_PREDICATE_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_obj_num_predicate_fn(f: CallDirect2ObjNumPredicateFn) {
    ACTIVE_CALL_DIRECT2_OBJ_NUM_PREDICATE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_obj_num_predicate_fn() {
    ACTIVE_CALL_DIRECT2_OBJ_NUM_PREDICATE_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_obj_string_predicate_fn(f: CallDirect2ObjStringPredicateFn) {
    ACTIVE_CALL_DIRECT2_OBJ_STRING_PREDICATE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_obj_string_predicate_fn() {
    ACTIVE_CALL_DIRECT2_OBJ_STRING_PREDICATE_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_num_obj_predicate_fn(f: CallDirect2NumObjPredicateFn) {
    ACTIVE_CALL_DIRECT2_NUM_OBJ_PREDICATE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_num_obj_predicate_fn() {
    ACTIVE_CALL_DIRECT2_NUM_OBJ_PREDICATE_FN.with(|c| c.set(None));
}
pub fn set_active_call_captured_add_arg_store_fn(f: CallCapturedAddArgStoreFn) {
    ACTIVE_CALL_CAPTURED_ADD_ARG_STORE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_captured_add_arg_store_fn() {
    ACTIVE_CALL_CAPTURED_ADD_ARG_STORE_FN.with(|c| c.set(None));
}
pub fn set_active_call_captured_numeric_guard_fn(f: CallCapturedNumericGuardFn) {
    ACTIVE_CALL_CAPTURED_NUMERIC_GUARD_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_captured_numeric_guard_fn() {
    ACTIVE_CALL_CAPTURED_NUMERIC_GUARD_FN.with(|c| c.set(None));
}
pub fn set_active_call_captured_lcg_ratio_fn(f: CallCapturedLcgRatioFn) {
    ACTIVE_CALL_CAPTURED_LCG_RATIO_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_captured_lcg_ratio_fn() {
    ACTIVE_CALL_CAPTURED_LCG_RATIO_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct0_value_store_dead_fn(f: CallDirect0ValueStoreDeadFn) {
    ACTIVE_CALL_DIRECT0_VALUE_STORE_DEAD_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct0_value_store_dead_fn() {
    ACTIVE_CALL_DIRECT0_VALUE_STORE_DEAD_FN.with(|c| c.set(None));
}
pub fn set_active_captured_upvalue_call0_value_store_dead_fn(
    f: CapturedUpvalueCall0ValueStoreDeadFn,
) {
    ACTIVE_CAPTURED_UPVALUE_CALL0_VALUE_STORE_DEAD_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_upvalue_call0_pop_token_return_fn(
    f: CapturedUpvalueCall0PopTokenReturnFn,
) {
    ACTIVE_CAPTURED_UPVALUE_CALL0_POP_TOKEN_RETURN_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_upvalue_call1_bool_value_store_keep_fn(
    f: CapturedUpvalueCall1BoolValueStoreKeepFn,
) {
    ACTIVE_CAPTURED_UPVALUE_CALL1_BOOL_VALUE_STORE_KEEP_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_call_direct1_value_store_dead_lanes_fn(f: CallDirect1ValueStoreDeadLanesFn) {
    ACTIVE_CALL_DIRECT1_VALUE_STORE_DEAD_LANES_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct1_value_store_dead_lanes_fn() {
    ACTIVE_CALL_DIRECT1_VALUE_STORE_DEAD_LANES_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct2_value_store_dead_lanes_fn(f: CallDirect2ValueStoreDeadLanesFn) {
    ACTIVE_CALL_DIRECT2_VALUE_STORE_DEAD_LANES_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct2_value_store_dead_lanes_fn() {
    ACTIVE_CALL_DIRECT2_VALUE_STORE_DEAD_LANES_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct3_numret_lanes_fn(f: CallDirect3NumRetLanesFn) {
    ACTIVE_CALL_DIRECT3_NUMRET_LANES_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct3_numret_lanes_fn() {
    ACTIVE_CALL_DIRECT3_NUMRET_LANES_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct3_value_store_dead_lanes_fn(f: CallDirect3ValueStoreDeadLanesFn) {
    ACTIVE_CALL_DIRECT3_VALUE_STORE_DEAD_LANES_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct3_value_store_dead_lanes_fn() {
    ACTIVE_CALL_DIRECT3_VALUE_STORE_DEAD_LANES_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct4_value_store_dead_fn(f: CallDirect4ValueStoreDeadFn) {
    ACTIVE_CALL_DIRECT4_VALUE_STORE_DEAD_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct4_value_store_dead_fn() {
    ACTIVE_CALL_DIRECT4_VALUE_STORE_DEAD_FN.with(|c| c.set(None));
}
pub fn set_active_call_direct4_value_store_dead_lanes_fn(f: CallDirect4ValueStoreDeadLanesFn) {
    ACTIVE_CALL_DIRECT4_VALUE_STORE_DEAD_LANES_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_call_direct4_value_store_dead_lanes_fn() {
    ACTIVE_CALL_DIRECT4_VALUE_STORE_DEAD_LANES_FN.with(|c| c.set(None));
}
pub fn set_active_value_store_dead_lane_fn(f: ValueStoreDeadLaneFn) {
    ACTIVE_VALUE_STORE_DEAD_LANE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_value_store_dead_lane_fn() {
    ACTIVE_VALUE_STORE_DEAD_LANE_FN.with(|c| c.set(None));
}
pub fn set_active_captured_upvalue_copy_dead_fn(f: CapturedUpvalueCopyDeadFn) {
    ACTIVE_CAPTURED_UPVALUE_COPY_DEAD_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_captured_upvalue_copy_dead_fn() {
    ACTIVE_CAPTURED_UPVALUE_COPY_DEAD_FN.with(|c| c.set(None));
}
pub fn set_active_captured_upvalue_ge_fn(f: CapturedUpvalueGeFn) {
    ACTIVE_CAPTURED_UPVALUE_GE_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_captured_upvalue_ge_fn() {
    ACTIVE_CAPTURED_UPVALUE_GE_FN.with(|c| c.set(None));
}
pub fn set_active_captured_upvalue_lt_fn(f: CapturedUpvalueLtFn) {
    ACTIVE_CAPTURED_UPVALUE_LT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_local_captured_upvalue_lt_fn(f: LocalCapturedUpvalueLtFn) {
    ACTIVE_LOCAL_CAPTURED_UPVALUE_LT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_local_captured_upvalue_scaled_lt_fn(f: LocalCapturedUpvalueScaledLtFn) {
    ACTIVE_LOCAL_CAPTURED_UPVALUE_SCALED_LT_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_upvalue_const_strict_eq_fn(f: CapturedUpvalueConstStrictEqFn) {
    ACTIVE_CAPTURED_UPVALUE_CONST_STRICT_EQ_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_captured_upvalue_const_strict_eq_fn() {
    ACTIVE_CAPTURED_UPVALUE_CONST_STRICT_EQ_FN.with(|c| c.set(None));
}
pub fn set_active_captured_upvalue_string_const_strict_eq_fn(
    f: CapturedUpvalueStringConstStrictEqFn,
) {
    ACTIVE_CAPTURED_UPVALUE_STRING_CONST_STRICT_EQ_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_captured_upvalue_string_const_strict_eq_fn() {
    ACTIVE_CAPTURED_UPVALUE_STRING_CONST_STRICT_EQ_FN.with(|c| c.set(None));
}
pub fn set_active_captured_upvalue_bitmask_truthy_fn(f: CapturedUpvalueBitmaskTruthyFn) {
    ACTIVE_CAPTURED_UPVALUE_BITMASK_TRUTHY_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_captured_upvalue_bitmask_truthy_fn() {
    ACTIVE_CAPTURED_UPVALUE_BITMASK_TRUTHY_FN.with(|c| c.set(None));
}
pub fn set_active_captured_upvalue_numeric_truthy_bitmask_keep_chain_fn(
    f: CapturedUpvalueNumericTruthyBitmaskKeepChainFn,
) {
    ACTIVE_CAPTURED_UPVALUE_NUMERIC_TRUTHY_BITMASK_KEEP_CHAIN_FN.with(|c| c.set(Some(f)));
}
pub fn set_active_captured_upvalue_bitor_store_dead_fn(f: CapturedUpvalueBitOrStoreDeadFn) {
    ACTIVE_CAPTURED_UPVALUE_BITOR_STORE_DEAD_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_captured_upvalue_bitor_store_dead_fn() {
    ACTIVE_CAPTURED_UPVALUE_BITOR_STORE_DEAD_FN.with(|c| c.set(None));
}
pub fn set_active_captured_upvalue_add_store_dead_fn(f: CapturedUpvalueAddStoreDeadFn) {
    ACTIVE_CAPTURED_UPVALUE_ADD_STORE_DEAD_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_captured_upvalue_add_store_dead_fn() {
    ACTIVE_CAPTURED_UPVALUE_ADD_STORE_DEAD_FN.with(|c| c.set(None));
}
pub fn set_active_captured_upvalue_post_inc_store_dead_fn(f: CapturedUpvaluePostIncStoreDeadFn) {
    ACTIVE_CAPTURED_UPVALUE_POST_INC_STORE_DEAD_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_captured_upvalue_post_inc_store_dead_fn() {
    ACTIVE_CAPTURED_UPVALUE_POST_INC_STORE_DEAD_FN.with(|c| c.set(None));
}
pub fn set_active_captured_upvalue_bool_fn(f: CapturedUpvalueBoolFn) {
    ACTIVE_CAPTURED_UPVALUE_BOOL_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_captured_upvalue_bool_fn() {
    ACTIVE_CAPTURED_UPVALUE_BOOL_FN.with(|c| c.set(None));
}
pub fn set_active_captured_upvalue_not_fn(f: CapturedUpvalueNotFn) {
    ACTIVE_CAPTURED_UPVALUE_NOT_FN.with(|c| c.set(Some(f)));
}
pub fn clear_active_captured_upvalue_not_fn() {
    ACTIVE_CAPTURED_UPVALUE_NOT_FN.with(|c| c.set(None));
}

pub fn set_current_value_writeback_cells(cells: &[(i64, i64)]) {
    let _ = replace_current_value_writeback_cells(cells);
}

pub fn replace_current_value_writeback_cells(cells: &[(i64, i64)]) -> Vec<(i64, i64)> {
    CURRENT_VALUE_WRITEBACK_CELLS
        .with(|slot_cells| std::mem::replace(&mut *slot_cells.borrow_mut(), cells.to_vec()))
}

pub fn restore_current_value_writeback_cells(cells: Vec<(i64, i64)>) {
    CURRENT_VALUE_WRITEBACK_CELLS.with(|slot_cells| {
        *slot_cells.borrow_mut() = cells;
    });
}

pub fn clear_current_value_writeback_cells() {
    CURRENT_VALUE_WRITEBACK_CELLS.with(|slot_cells| slot_cells.borrow_mut().clear());
}

pub fn current_value_writeback_cell_ptr(upvalue_slot: i64) -> Option<i64> {
    CURRENT_VALUE_WRITEBACK_CELLS.with(|slot_cells| {
        slot_cells
            .borrow()
            .iter()
            .find_map(|(slot, cell_ptr)| (*slot == upvalue_slot).then_some(*cell_ptr))
    })
}

pub fn set_current_value_writeback_owner_id(owner_id: i64) {
    let _ = replace_current_value_writeback_owner_id((owner_id > 0).then_some(owner_id));
}

pub fn replace_current_value_writeback_owner_id(owner_id: Option<i64>) -> Option<i64> {
    CURRENT_VALUE_WRITEBACK_OWNER_ID.with(|owner| {
        let previous = owner.replace(owner_id.unwrap_or(0));
        (previous > 0).then_some(previous)
    })
}

pub fn clear_current_value_writeback_owner_id() {
    CURRENT_VALUE_WRITEBACK_OWNER_ID.with(|owner| owner.set(0));
}

pub fn current_value_writeback_owner_id() -> Option<i64> {
    CURRENT_VALUE_WRITEBACK_OWNER_ID.with(|owner| {
        let owner = owner.get();
        (owner > 0).then_some(owner)
    })
}

#[no_mangle]
pub extern "C" fn jit_setprop_on_object(receiver_idx: i64, prop_name_idx: i64, value: f64) {
    if let Some(f) = ACTIVE_SETPROP_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx, value);
    }

}

#[no_mangle]
pub extern "C" fn jit_setprop_on_object_status(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) -> i64 {
    if deopt_env_truthy("CRUFT_LEJIT_SETPROP_STATUS_HELPER_COUNT") {
        let n =
            SETPROP_STATUS_HELPER_CALL_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[setprop-status-helper-count] calls={n}");
        }
    }
    if !value.is_finite() {
        LAST_DEOPT_FRAME.with(|c| *c.borrow_mut() = None);
        return JIT_SETPROP_STATUS_MISS;
    }
    LAST_DEOPT_FRAME.with(|c| *c.borrow_mut() = None);
    if let Some(f) = ACTIVE_SETPROP_SHAPE_NUMERIC_POST_WRITE_STATUS_FN.with(|c| c.get()) {
        if f(receiver_idx, prop_name_idx, value) == JIT_SETPROP_POST_WRITE_STATUS_OK {
            return JIT_SETPROP_STATUS_OK;
        }
    }
    jit_setprop_on_object(receiver_idx, prop_name_idx, value);
    let bailed = LAST_DEOPT_FRAME.with(|c| c.borrow_mut().take().is_some());
    if bailed {
        clear_osr_deopt_flag();
        JIT_SETPROP_STATUS_MISS
    } else {
        JIT_SETPROP_STATUS_OK
    }
}

#[no_mangle]
pub extern "C" fn jit_setprop_on_object_post_write_status(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) -> i64 {
    if deopt_env_truthy("CRUFT_LEJIT_SETPROP_STATUS_HELPER_COUNT") {
        let n =
            SETPROP_STATUS_HELPER_CALL_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[setprop-status-helper-count] calls={n}");
        }
    }
    if !value.is_finite() {
        LAST_DEOPT_FRAME.with(|c| *c.borrow_mut() = None);
        return JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS;
    }
    LAST_DEOPT_FRAME.with(|c| *c.borrow_mut() = None);
    jit_setprop_on_object(receiver_idx, prop_name_idx, value);
    let bailed = LAST_DEOPT_FRAME.with(|c| c.borrow_mut().take().is_some());
    if bailed {
        clear_osr_deopt_flag();
        JIT_SETPROP_POST_WRITE_STATUS_AFTER_WRITE_MISS
    } else {
        JIT_SETPROP_POST_WRITE_STATUS_OK
    }
}

#[no_mangle]
pub extern "C" fn jit_setprop_shape_numeric_post_write_status(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) -> i64 {
    if let Some(f) = ACTIVE_SETPROP_SHAPE_NUMERIC_POST_WRITE_STATUS_FN.with(|c| c.get()) {
        return f(receiver_idx, prop_name_idx, value);
    }
    JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS
}

#[no_mangle]
pub extern "C" fn jit_setprop_fresh_data_add_on_object(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) {
    if let Some(f) = ACTIVE_SETPROP_FRESH_DATA_ADD_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx, value);
    }

}

#[no_mangle]
pub extern "C" fn jit_setprop_fresh_data_add_on_object_status(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) -> i64 {
    if deopt_env_truthy("CRUFT_LEJIT_SETPROP_STATUS_HELPER_COUNT") {
        let n =
            SETPROP_STATUS_HELPER_CALL_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[setprop-status-helper-count] calls={n}");
        }
    }
    if !value.is_finite() {
        if deopt_env_truthy("CRUFT_LEJIT_SETPROP_VALUE_TRACE") {
            eprintln!(
                "[setprop-fresh-status-dispatch] kind=numeric active=skipped reason=nonfinite receiver={} prop_idx={} value={}",
                receiver_idx, prop_name_idx, value
            );
        }
        return JIT_SETPROP_STATUS_MISS;
    }
    if let Some(f) = ACTIVE_SETPROP_FRESH_DATA_ADD_STATUS_FN.with(|c| c.get()) {
        if deopt_env_truthy("CRUFT_LEJIT_SETPROP_VALUE_TRACE") {
            eprintln!(
                "[setprop-fresh-status-dispatch] kind=numeric active=true receiver={} prop_idx={} value={}",
                receiver_idx, prop_name_idx, value
            );
        }
        return f(receiver_idx, prop_name_idx, value);
    }
    if deopt_env_truthy("CRUFT_LEJIT_SETPROP_VALUE_TRACE") {
        eprintln!(
            "[setprop-fresh-status-dispatch] kind=numeric active=false receiver={} prop_idx={} value={}",
            receiver_idx, prop_name_idx, value
        );
    }
    LAST_DEOPT_FRAME.with(|c| *c.borrow_mut() = None);
    jit_setprop_fresh_data_add_on_object(receiver_idx, prop_name_idx, value);
    let bailed = LAST_DEOPT_FRAME.with(|c| c.borrow_mut().take().is_some());
    if bailed {
        clear_osr_deopt_flag();
        JIT_SETPROP_STATUS_MISS
    } else {
        JIT_SETPROP_STATUS_OK
    }
}

#[no_mangle]
pub extern "C" fn jit_setprop_fresh_string_data_add_on_object_status(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) -> i64 {
    if deopt_env_truthy("CRUFT_LEJIT_SETPROP_STATUS_HELPER_COUNT") {
        let n =
            SETPROP_STATUS_HELPER_CALL_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[setprop-status-helper-count] calls={n}");
        }
    }
    if let Some(f) = ACTIVE_SETPROP_FRESH_STRING_DATA_ADD_STATUS_FN.with(|c| c.get()) {
        if deopt_env_truthy("CRUFT_LEJIT_SETPROP_VALUE_TRACE") {
            eprintln!(
                "[setprop-fresh-status-dispatch] kind=string active=true receiver={} prop_idx={} value={}",
                receiver_idx, prop_name_idx, value
            );
        }
        return f(receiver_idx, prop_name_idx, value);
    }
    if deopt_env_truthy("CRUFT_LEJIT_SETPROP_VALUE_TRACE") {
        eprintln!(
            "[setprop-fresh-status-dispatch] kind=string active=false receiver={} prop_idx={} value={}",
            receiver_idx, prop_name_idx, value
        );
    }
    JIT_SETPROP_STATUS_MISS
}

#[no_mangle]
pub extern "C" fn jit_setprop_fresh_value_data_add_on_object_status(
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) -> i64 {
    if deopt_env_truthy("CRUFT_LEJIT_SETPROP_STATUS_HELPER_COUNT") {
        let n =
            SETPROP_STATUS_HELPER_CALL_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[setprop-status-helper-count] calls={n}");
        }
    }
    if let Some(f) = ACTIVE_SETPROP_FRESH_VALUE_DATA_ADD_STATUS_FN.with(|c| c.get()) {
        if deopt_env_truthy("CRUFT_LEJIT_SETPROP_VALUE_TRACE") {
            eprintln!(
                "[setprop-fresh-status-dispatch] kind=value active=true receiver={} prop_idx={} value_bits=0x{:016x}",
                receiver_idx,
                prop_name_idx,
                value.to_bits()
            );
        }
        return f(receiver_idx, prop_name_idx, value);
    }
    if deopt_env_truthy("CRUFT_LEJIT_SETPROP_VALUE_TRACE") {
        eprintln!(
            "[setprop-fresh-status-dispatch] kind=value active=false receiver={} prop_idx={} value_bits=0x{:016x}",
            receiver_idx,
            prop_name_idx,
            value.to_bits()
        );
    }
    JIT_SETPROP_STATUS_MISS
}

#[no_mangle]
pub extern "C" fn jit_setprop_fresh_tagged_value_data_add_on_object_status(
    receiver_idx: i64,
    prop_name_idx: i64,
    value_tag: i64,
    value_lane: f64,
) -> i64 {
    if deopt_env_truthy("CRUFT_LEJIT_SETPROP_STATUS_HELPER_COUNT") {
        let n =
            SETPROP_STATUS_HELPER_CALL_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[setprop-status-helper-count] calls={n}");
        }
    }
    if let Some(f) = ACTIVE_SETPROP_FRESH_TAGGED_VALUE_DATA_ADD_STATUS_FN.with(|c| c.get()) {
        if deopt_env_truthy("CRUFT_LEJIT_SETPROP_VALUE_TRACE") {
            eprintln!(
                "[setprop-fresh-tagged-value-status-dispatch] active=true receiver={} prop_idx={} tag={} lane_bits=0x{:016x}",
                receiver_idx,
                prop_name_idx,
                value_tag,
                value_lane.to_bits()
            );
        }
        return f(receiver_idx, prop_name_idx, value_tag, value_lane);
    }
    if deopt_env_truthy("CRUFT_LEJIT_SETPROP_VALUE_TRACE") {
        eprintln!(
            "[setprop-fresh-tagged-value-status-dispatch] active=false receiver={} prop_idx={} tag={} lane_bits=0x{:016x}",
            receiver_idx,
            prop_name_idx,
            value_tag,
            value_lane.to_bits()
        );
    }
    JIT_SETPROP_STATUS_MISS
}

#[no_mangle]
pub extern "C" fn jit_setprop_value_on_object_status(
    receiver_idx: i64,
    prop_name_idx: i64,
    value_tag: i64,
    value_lane: f64,
) -> i64 {
    if deopt_env_truthy("CRUFT_LEJIT_SETPROP_STATUS_HELPER_COUNT") {
        let n =
            SETPROP_STATUS_HELPER_CALL_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        if n == 1 || n % 1_000_000 == 0 {
            eprintln!("[setprop-status-helper-count] calls={n}");
        }
    }
    if let Some(f) = ACTIVE_SETPROP_VALUE_STATUS_FN.with(|c| c.get()) {
        if deopt_env_truthy("CRUFT_LEJIT_SETPROP_VALUE_TRACE") {
            eprintln!(
                "[setprop-value-status-dispatch] active=true receiver={} prop_idx={} tag={} lane_bits=0x{:016x}",
                receiver_idx,
                prop_name_idx,
                value_tag,
                value_lane.to_bits()
            );
        }
        return f(receiver_idx, prop_name_idx, value_tag, value_lane);
    }
    if deopt_env_truthy("CRUFT_LEJIT_SETPROP_VALUE_TRACE") {
        eprintln!(
            "[setprop-value-status-dispatch] active=false receiver={} prop_idx={} tag={} lane_bits=0x{:016x}",
            receiver_idx,
            prop_name_idx,
            value_tag,
            value_lane.to_bits()
        );
    }
    JIT_SETPROP_STATUS_MISS
}

#[no_mangle]
pub extern "C" fn jit_set_this_prop_bool(receiver_idx: i64, prop_name_idx: i64, value: i64) {
    if let Some(f) = ACTIVE_SET_THIS_PROP_BOOL_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx, value);
    }

}

#[no_mangle]
pub extern "C" fn jit_mwor_setprop_on_object(receiver_idx: i64, prop_name_idx: i64, value: f64) {
    if let Some(f) = ACTIVE_MWOR_SETPROP_FN.with(|c| c.get()) {
        f(receiver_idx, prop_name_idx, value);
    }
}

#[no_mangle]
pub extern "C" fn jit_setindex_on_object(receiver_idx: i64, index_i64: i64, value: f64) {
    if let Some(f) = ACTIVE_SETINDEX_STATUS_FN.with(|c| c.get()) {
        let _ = f(receiver_idx, index_i64, value);
    } else if let Some(f) = ACTIVE_SETINDEX_FN.with(|c| c.get()) {
        f(receiver_idx, index_i64, value);
    }
}

#[no_mangle]
pub extern "C" fn jit_setindex_on_object_status(
    receiver_idx: i64,
    index_i64: i64,
    value: f64,
) -> i64 {
    if let Some(f) = ACTIVE_SETINDEX_STATUS_FN.with(|c| c.get()) {
        f(receiver_idx, index_i64, value)
    } else {
        JIT_SETINDEX_STATUS_MISS
    }
}

#[no_mangle]
pub extern "C" fn jit_setindex_obj_on_object(receiver_idx: i64, index_i64: i64, value: i64) {
    if let Some(f) = ACTIVE_SETINDEX_OBJ_FN.with(|c| c.get()) {
        f(receiver_idx, index_i64, value);
    }
}

#[no_mangle]
pub extern "C" fn jit_setglobal_var(name_idx: i64, value: f64) {
    if let Some(f) = ACTIVE_SETGLOBAL_VAR_FN.with(|c| c.get()) {
        f(name_idx, value);
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct1(callee_payload: i64, arg0: f64) -> f64 {
    if let Some(f) = ACTIVE_CALL_DIRECT1_FN.with(|c| c.get()) {
        f(callee_payload, arg0)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_call1(
    callee_upvalue_slot: i64,
    arg_upvalue_slot: i64,
) -> f64 {
    let Some(callee_cell_ptr) = current_value_writeback_cell_ptr(callee_upvalue_slot) else {
        return f64::NAN;
    };
    let Some(arg_cell_ptr) = current_value_writeback_cell_ptr(arg_upvalue_slot) else {
        return f64::NAN;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_CALL1_FN.with(|c| c.get()) {
        f(callee_cell_ptr, arg_cell_ptr)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_call1_const(callee_upvalue_slot: i64, arg0: f64) -> f64 {
    let Some(callee_cell_ptr) = current_value_writeback_cell_ptr(callee_upvalue_slot) else {
        return f64::NAN;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_CALL1_CONST_FN.with(|c| c.get()) {
        f(callee_cell_ptr, arg0)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_call0(callee_upvalue_slot: i64) -> f64 {
    let Some(callee_cell_ptr) = current_value_writeback_cell_ptr(callee_upvalue_slot) else {
        return f64::NAN;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_CALL0_FN.with(|c| c.get()) {
        f(callee_cell_ptr)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_call0_objret(callee_upvalue_slot: i64) -> i64 {
    let Some(callee_cell_ptr) = current_value_writeback_cell_ptr(callee_upvalue_slot) else {
        return 0;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_CALL0_OBJRET_FN.with(|c| c.get()) {
        f(callee_cell_ptr)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_predicate_call2(
    callee_upvalue_slot: i64,
    arg0_upvalue_slot: i64,
    arg1_upvalue_slot: i64,
) -> i64 {
    let Some(callee_cell_ptr) = current_value_writeback_cell_ptr(callee_upvalue_slot) else {
        return -1;
    };
    let Some(arg0_cell_ptr) = current_value_writeback_cell_ptr(arg0_upvalue_slot) else {
        return -1;
    };
    let Some(arg1_cell_ptr) = current_value_writeback_cell_ptr(arg1_upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_PREDICATE_CALL2_FN.with(|c| c.get()) {
        f(callee_cell_ptr, arg0_cell_ptr, arg1_cell_ptr)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_affine_charcode_strict_eq(
    pos_upvalue_slot: i64,
    end_upvalue_slot: i64,
    callee_upvalue_slot: i64,
    offset: i64,
    eq_const: i64,
) -> i64 {
    let Some(pos_cell_ptr) = current_value_writeback_cell_ptr(pos_upvalue_slot) else {
        return -1;
    };
    let Some(end_cell_ptr) = current_value_writeback_cell_ptr(end_upvalue_slot) else {
        return -1;
    };
    let Some(callee_cell_ptr) = current_value_writeback_cell_ptr(callee_upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_AFFINE_CHARCODE_STRICT_EQ_FN.with(|c| c.get()) {
        f(
            pos_cell_ptr,
            end_cell_ptr,
            callee_cell_ptr,
            offset,
            eq_const,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_range_helper_predicate(
    pos_upvalue_slot: i64,
    end_upvalue_slot: i64,
    outer_callee_upvalue_slot: i64,
    inner_callee_upvalue_slot: i64,
) -> i64 {
    let Some(pos_cell_ptr) = current_value_writeback_cell_ptr(pos_upvalue_slot) else {
        return -1;
    };
    let Some(end_cell_ptr) = current_value_writeback_cell_ptr(end_upvalue_slot) else {
        return -1;
    };
    let Some(outer_callee_cell_ptr) = current_value_writeback_cell_ptr(outer_callee_upvalue_slot)
    else {
        return -1;
    };
    let Some(inner_callee_cell_ptr) = current_value_writeback_cell_ptr(inner_callee_upvalue_slot)
    else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_RANGE_HELPER_PREDICATE_FN.with(|c| c.get()) {
        f(
            pos_cell_ptr,
            end_cell_ptr,
            outer_callee_cell_ptr,
            inner_callee_cell_ptr,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_affine_helper_const_strict_eq(
    callee_upvalue_slot: i64,
    pos_upvalue_slot: i64,
    offset: i64,
    eq_const: i64,
) -> i64 {
    let Some(callee_cell_ptr) = current_value_writeback_cell_ptr(callee_upvalue_slot) else {
        return -1;
    };
    let Some(pos_cell_ptr) = current_value_writeback_cell_ptr(pos_upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_AFFINE_HELPER_CONST_STRICT_EQ_FN.with(|c| c.get()) {
        f(callee_cell_ptr, pos_cell_ptr, offset, eq_const)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_affine_helper_predicate(
    outer_callee_upvalue_slot: i64,
    inner_callee_upvalue_slot: i64,
    pos_upvalue_slot: i64,
    offset: i64,
) -> i64 {
    let Some(outer_callee_cell_ptr) = current_value_writeback_cell_ptr(outer_callee_upvalue_slot)
    else {
        return -1;
    };
    let Some(inner_callee_cell_ptr) = current_value_writeback_cell_ptr(inner_callee_upvalue_slot)
    else {
        return -1;
    };
    let Some(pos_cell_ptr) = current_value_writeback_cell_ptr(pos_upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_AFFINE_HELPER_PREDICATE_FN.with(|c| c.get()) {
        f(
            outer_callee_cell_ptr,
            inner_callee_cell_ptr,
            pos_cell_ptr,
            offset,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_comment_directive_helper(
    callee_upvalue_slot: i64,
    target_upvalue_slot: i64,
    directives_upvalue_slot: i64,
    text_upvalue_slot: i64,
    token_start_upvalue_slot: i64,
    pos_upvalue_slot: i64,
    regex_upvalue_slot: i64,
    slice_prop_idx: i64,
) -> i64 {
    let Some(callee_cell_ptr) = current_value_writeback_cell_ptr(callee_upvalue_slot) else {
        return -1;
    };
    let Some(target_cell_ptr) = current_value_writeback_cell_ptr(target_upvalue_slot) else {
        return -1;
    };
    let Some(directives_cell_ptr) = current_value_writeback_cell_ptr(directives_upvalue_slot)
    else {
        return -1;
    };
    let Some(text_cell_ptr) = current_value_writeback_cell_ptr(text_upvalue_slot) else {
        return -1;
    };
    let Some(token_start_cell_ptr) = current_value_writeback_cell_ptr(token_start_upvalue_slot)
    else {
        return -1;
    };
    let Some(pos_cell_ptr) = current_value_writeback_cell_ptr(pos_upvalue_slot) else {
        return -1;
    };
    let Some(regex_cell_ptr) = current_value_writeback_cell_ptr(regex_upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_COMMENT_DIRECTIVE_HELPER_FN.with(|c| c.get()) {
        f(
            callee_cell_ptr,
            target_cell_ptr,
            directives_cell_ptr,
            text_cell_ptr,
            token_start_cell_ptr,
            pos_cell_ptr,
            regex_cell_ptr,
            slice_prop_idx,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_indexed_direct1(
    receiver_payload: i64,
    callee_payload: i64,
    arg0: f64,
) -> f64 {
    if let Some(f) = ACTIVE_CALL_INDEXED_DIRECT1_FN.with(|c| c.get()) {
        f(receiver_payload, callee_payload, arg0)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct1_void(callee_payload: i64, arg0: f64) -> f64 {
    if let Some(f) = ACTIVE_CALL_DIRECT1_VOID_FN.with(|c| c.get()) {
        f(callee_payload, arg0)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct0(callee_payload: i64) -> f64 {
    if let Some(f) = ACTIVE_CALL_DIRECT0_FN.with(|c| c.get()) {
        f(callee_payload)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct0_objret(callee_payload: i64) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT0_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct1_objret(callee_payload: i64, arg0: f64) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT1_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload, arg0)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct1_objret_nonnull_guard(callee_payload: i64, arg0: f64) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT1_OBJRET_NONNULL_GUARD_FN.with(|c| c.get()) {
        f(callee_payload, arg0)
    } else if let Some(f) = ACTIVE_CALL_DIRECT1_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload, arg0)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_host_method1_objret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
) -> i64 {
    if let Some(f) = ACTIVE_HOST_METHOD1_OBJRET_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_host_method2_objret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
    arg1: f64,
) -> i64 {
    if let Some(f) = ACTIVE_HOST_METHOD2_OBJRET_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0, arg1)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_host_method2_void(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: i64,
    arg1: i64,
) -> i64 {
    if let Some(f) = ACTIVE_HOST_METHOD2_VOID_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0, arg1)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_host_map_string_key_increment(
    receiver_payload: i64,
    key_payload: i64,
) -> i64 {
    if deopt_env_truthy("CRUFT_LEJIT_MAP_INCREMENT_WRAPPER_TRACE") {
        static CALLS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        static ACTIVE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        static MISSING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        static OK: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        static NEGATIVE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        static EVERY: std::sync::OnceLock<u64> = std::sync::OnceLock::new();

        let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let active_fn = ACTIVE_HOST_MAP_STRING_KEY_INCREMENT_FN.with(|c| c.get());
        let status = if let Some(f) = active_fn {
            ACTIVE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            f(receiver_payload, key_payload)
        } else {
            MISSING.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            -1
        };
        if status < 0 {
            NEGATIVE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        } else {
            OK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        let every = *EVERY.get_or_init(|| {
            std::env::var("CRUFT_LEJIT_MAP_INCREMENT_WRAPPER_TRACE_EVERY")
                .ok()
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|n| *n > 0)
                .unwrap_or(50_000)
        });
        if call <= 8 || call % every == 0 {
            eprintln!(
                "[lejit-map-increment-wrapper-trace] calls={} active={} missing={} ok={} negative={} last_status={} receiver_payload={} key_payload={}",
                call,
                ACTIVE.load(std::sync::atomic::Ordering::Relaxed),
                MISSING.load(std::sync::atomic::Ordering::Relaxed),
                OK.load(std::sync::atomic::Ordering::Relaxed),
                NEGATIVE.load(std::sync::atomic::Ordering::Relaxed),
                status,
                receiver_payload,
                key_payload
            );
        }
        status
    } else if let Some(f) = ACTIVE_HOST_MAP_STRING_KEY_INCREMENT_FN.with(|c| c.get()) {
        f(receiver_payload, key_payload)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_host_map_substr_key_increment(
    receiver_payload: i64,
    string_payload: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
) -> i64 {
    if let Some(f) = ACTIVE_HOST_MAP_SUBSTR_KEY_INCREMENT_FN.with(|c| c.get()) {
        let status = f(
            receiver_payload,
            string_payload,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
        );
        if host_map_substr_key_increment_wrapper_trace_enabled() {
            trace_host_map_substr_key_increment_wrapper(
                true,
                status,
                receiver_payload,
                string_payload,
                arg0_tag,
                arg1_tag,
            );
        }
        status
    } else {
        if host_map_substr_key_increment_wrapper_trace_enabled() {
            trace_host_map_substr_key_increment_wrapper(
                false,
                -1,
                receiver_payload,
                string_payload,
                arg0_tag,
                arg1_tag,
            );
        }
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_host_map_substr_key_increment_num(
    receiver_payload: i64,
    string_payload: i64,
    start: f64,
    count: f64,
) -> i64 {
    if let Some(f) = ACTIVE_HOST_MAP_SUBSTR_KEY_INCREMENT_NUM_FN.with(|c| c.get()) {
        f(receiver_payload, string_payload, start, count)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_host_map_substr_key_increment_batch(
    receiver_payload: i64,
    string_payload: i64,
    start: f64,
    count: f64,
    bound: f64,
) -> i64 {
    if let Some(f) = ACTIVE_HOST_MAP_SUBSTR_KEY_INCREMENT_BATCH_FN.with(|c| c.get()) {
        f(receiver_payload, string_payload, start, count, bound)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_host_map_storage_identity(receiver_payload: i64) -> i64 {
    if let Some(f) = ACTIVE_HOST_MAP_STORAGE_IDENTITY_FN.with(|c| c.get()) {
        f(receiver_payload)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_host_map_storage_slice_key_increment(
    receiver_or_storage_payload: i64,
    source_root_payload: i64,
    key_ptr: i64,
    key_len: i64,
) -> i64 {
    if let Some(f) = ACTIVE_HOST_MAP_STORAGE_SLICE_KEY_INCREMENT_FN.with(|c| c.get()) {
        f(
            receiver_or_storage_payload,
            source_root_payload,
            key_ptr,
            key_len,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_destr_iter_open_obj(source_payload: i64) -> i64 {
    if let Some(f) = ACTIVE_DESTRUCTURING_ITER_OPEN_OBJ_FN.with(|c| c.get()) {
        f(source_payload)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_destr_iter_close(iter_payload: i64) -> i64 {
    if let Some(f) = ACTIVE_DESTRUCTURING_ITER_CLOSE_FN.with(|c| c.get()) {
        f(iter_payload)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_host_method0_numret(prop_name_idx: i64) -> f64 {
    if let Some(f) = ACTIVE_HOST_METHOD0_NUMRET_FN.with(|c| c.get()) {
        f(prop_name_idx)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_host_method1_numret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: i64,
) -> f64 {
    if let Some(f) = ACTIVE_HOST_METHOD1_NUMRET_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_host_method2_tagged_numret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: i64,
    arg0_tag: i64,
    arg1: i64,
    arg1_tag: i64,
) -> f64 {
    ACTIVE_HOST_METHOD2_TAGGED_NUMRET_FN
        .with(|c| c.get())
        .map(|f| {
            f(
                receiver_payload,
                prop_name_idx,
                arg0,
                arg0_tag,
                arg1,
                arg1_tag,
            )
        })
        .unwrap_or(f64::NAN)
}

#[no_mangle]
pub extern "C" fn jit_host_method3_tagged_numret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: i64,
    arg0_tag: i64,
    arg1: i64,
    arg1_tag: i64,
    arg2: i64,
    arg2_tag: i64,
) -> f64 {
    ACTIVE_HOST_METHOD3_TAGGED_NUMRET_FN
        .with(|c| c.get())
        .map(|f| {
            f(
                receiver_payload,
                prop_name_idx,
                arg0,
                arg0_tag,
                arg1,
                arg1_tag,
                arg2,
                arg2_tag,
            )
        })
        .unwrap_or(f64::NAN)
}

#[no_mangle]
pub extern "C" fn jit_host_method1_obj_numret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_payload: i64,
) -> f64 {
    if let Some(f) = ACTIVE_HOST_METHOD1_OBJ_NUMRET_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0_payload)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_host_method1_string(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
) -> f64 {
    if let Some(f) = ACTIVE_HOST_METHOD1_STRING_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_host_method2_string(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
    arg1: f64,
) -> f64 {
    if let Some(f) = ACTIVE_HOST_METHOD2_STRING_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0, arg1)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_host_method2_string_len(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
    arg1: f64,
) -> f64 {
    if let Some(f) = ACTIVE_HOST_METHOD2_STRING_LEN_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0, arg1)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_host_method4_string(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
    arg1: f64,
    arg2: f64,
    arg3: f64,
) -> f64 {
    if let Some(f) = ACTIVE_HOST_METHOD4_STRING_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0, arg1, arg2, arg3)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_host_global_object(global_name_idx: i64, global_kind_tag: i64) -> i64 {
    if let Some(f) = ACTIVE_HOST_GLOBAL_OBJECT_FN.with(|c| c.get()) {
        f(global_name_idx, global_kind_tag)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_host_global_instanceof(
    value_payload: i64,
    constructor_payload: i64,
    global_kind_tag: i64,
) -> f64 {
    if let Some(f) = ACTIVE_HOST_GLOBAL_INSTANCEOF_FN.with(|c| c.get()) {
        f(value_payload, constructor_payload, global_kind_tag)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_host_object_prop_string(receiver_payload: i64, prop_name_idx: i64) -> f64 {
    if let Some(f) = ACTIVE_HOST_OBJECT_PROP_STRING_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_host_object_prop_numret(receiver_payload: i64, prop_name_idx: i64) -> f64 {
    if let Some(f) = ACTIVE_HOST_OBJECT_PROP_NUMRET_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_host_object_method0_string(receiver_payload: i64, prop_name_idx: i64) -> f64 {
    if let Some(f) = ACTIVE_HOST_OBJECT_METHOD0_STRING_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_host_object_method1_string(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
) -> f64 {
    if let Some(f) = ACTIVE_HOST_OBJECT_METHOD1_STRING_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_write_u32be(receiver_payload: i64, value: f64, offset: f64) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_WRITE_U32BE_FN.with(|c| c.get()) {
        f(receiver_payload, value, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_write_u32be_u32_offset(
    receiver_payload: i64,
    value_u32: i64,
    offset: i64,
) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_WRITE_U32BE_U32_OFFSET_FN.with(|c| c.get()) {
        f(receiver_payload, value_u32, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_write_u32le_u32_offset(
    receiver_payload: i64,
    value_u32: i64,
    offset: i64,
) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_WRITE_U32LE_U32_OFFSET_FN.with(|c| c.get()) {
        f(receiver_payload, value_u32, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_write_u8_u32_offset(
    receiver_payload: i64,
    value_u32: i64,
    offset: i64,
) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_WRITE_U8_U32_OFFSET_FN.with(|c| c.get()) {
        f(receiver_payload, value_u32, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_write_u16be_u32_offset(
    receiver_payload: i64,
    value_u32: i64,
    offset: i64,
) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_WRITE_U16BE_U32_OFFSET_FN.with(|c| c.get()) {
        f(receiver_payload, value_u32, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_write_u16le_u32_offset(
    receiver_payload: i64,
    value_u32: i64,
    offset: i64,
) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_WRITE_U16LE_U32_OFFSET_FN.with(|c| c.get()) {
        f(receiver_payload, value_u32, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_read_u32be(receiver_payload: i64, offset: f64) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_READ_U32BE_FN.with(|c| c.get()) {
        f(receiver_payload, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_read_u8_integer_offset(receiver_payload: i64, offset: i64) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_READ_U8_INTEGER_OFFSET_FN.with(|c| c.get()) {
        f(receiver_payload, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_read_u16be_integer_offset(receiver_payload: i64, offset: i64) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_READ_U16BE_INTEGER_OFFSET_FN.with(|c| c.get()) {
        f(receiver_payload, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_read_u16le_integer_offset(receiver_payload: i64, offset: i64) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_READ_U16LE_INTEGER_OFFSET_FN.with(|c| c.get()) {
        f(receiver_payload, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_read_u32be_integer_offset(receiver_payload: i64, offset: i64) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_READ_U32BE_INTEGER_OFFSET_FN.with(|c| c.get()) {
        f(receiver_payload, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_read_u32le_integer_offset(receiver_payload: i64, offset: i64) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_READ_U32LE_INTEGER_OFFSET_FN.with(|c| c.get()) {
        f(receiver_payload, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_buffer_read_i32be_integer_offset(receiver_payload: i64, offset: i64) -> f64 {
    if let Some(f) = ACTIVE_BUFFER_READ_I32BE_INTEGER_OFFSET_FN.with(|c| c.get()) {
        f(receiver_payload, offset)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_host_construct0_objret(callee_payload: i64) -> i64 {
    if let Some(f) = ACTIVE_HOST_CONSTRUCT0_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_host_construct1_objret(callee_payload: i64, arg0: f64) -> i64 {
    if let Some(f) = ACTIVE_HOST_CONSTRUCT1_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload, arg0)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_host_construct1_objarg_objret(callee_payload: i64, arg0_payload: i64) -> i64 {
    if let Some(f) = ACTIVE_HOST_CONSTRUCT1_OBJARG_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_host_construct2_num_num_objret(
    callee_payload: i64,
    arg0: f64,
    arg1: f64,
) -> i64 {
    if let Some(f) = ACTIVE_HOST_CONSTRUCT2_NUM_NUM_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload, arg0, arg1)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_host_construct3_obj_num_num_objret(
    callee_payload: i64,
    arg0_payload: i64,
    arg1: f64,
    arg2: f64,
) -> i64 {
    if let Some(f) = ACTIVE_HOST_CONSTRUCT3_OBJ_NUM_NUM_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload, arg1, arg2)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_host_construct4_obj_mixed_num_num_objret(
    callee_payload: i64,
    arg0_payload: i64,
    arg1: f64,
    arg2: f64,
    arg3: f64,
) -> i64 {
    if let Some(f) = ACTIVE_HOST_CONSTRUCT4_OBJ_MIXED_NUM_NUM_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload, arg1, arg2, arg3)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct1_obj(callee_payload: i64, arg0_payload: i64) -> f64 {
    if std::env::var_os("CRUFT_LEJIT_DIRECT1_OBJ_WRAPPER_TRACE").is_some() {
        eprintln!(
            "[direct-obj-trace] wrapper=jit_call_direct1_obj callee={callee_payload} arg0={arg0_payload}"
        );
    }
    if let Some(f) = ACTIVE_CALL_DIRECT1_OBJ_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct1_obj_objret(callee_payload: i64, arg0_payload: i64) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT1_OBJ_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method1_obj_bool(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_payload: i64,
) -> f64 {
    residual_helper_frequency_trace("call-object-method1-obj-bool", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD1_OBJ_BOOL_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0_payload)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method1_mixed_bool(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
) -> f64 {
    residual_helper_frequency_trace("call-object-method1-mixed-bool", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD1_MIXED_BOOL_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method1_mixed_numret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
) -> f64 {
    residual_helper_frequency_trace("call-object-method1-mixed-numret", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD1_MIXED_NUMRET_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method1_mixed_objret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
) -> i64 {
    residual_helper_frequency_trace("call-object-method1-mixed-objret", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD1_MIXED_OBJRET_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method2_mixed_bool(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
) -> f64 {
    residual_helper_frequency_trace("call-object-method2-mixed-bool", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD2_MIXED_BOOL_FN.with(|c| c.get()) {
        f(
            receiver_payload,
            prop_name_idx,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
        )
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method2_mixed_objret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
) -> i64 {
    residual_helper_frequency_trace("call-object-method2-mixed-objret", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD2_MIXED_OBJRET_FN.with(|c| c.get()) {
        f(
            receiver_payload,
            prop_name_idx,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
        )
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method2_mixed_void(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
) -> i64 {
    residual_helper_frequency_trace("call-object-method2-mixed-void", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD2_MIXED_VOID_FN.with(|c| c.get()) {
        f(
            receiver_payload,
            prop_name_idx,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method3_mixed_bool(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
    arg2_tag: i64,
    arg2: f64,
) -> f64 {
    residual_helper_frequency_trace("call-object-method3-mixed-bool", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD3_MIXED_BOOL_FN.with(|c| c.get()) {
        f(
            receiver_payload,
            prop_name_idx,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
            arg2_tag,
            arg2,
        )
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method3_mixed_objret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
    arg2_tag: i64,
    arg2: f64,
) -> i64 {
    residual_helper_frequency_trace("call-object-method3-mixed-objret", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD3_MIXED_OBJRET_FN.with(|c| c.get()) {
        f(
            receiver_payload,
            prop_name_idx,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
            arg2_tag,
            arg2,
        )
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method5_mixed_objret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
    arg2_tag: i64,
    arg2: f64,
    arg3_tag: i64,
    arg3: f64,
    arg4_tag: i64,
    arg4: f64,
) -> i64 {
    residual_helper_frequency_trace("call-object-method5-mixed-objret", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD5_MIXED_OBJRET_FN.with(|c| c.get()) {
        f(
            receiver_payload,
            prop_name_idx,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
            arg2_tag,
            arg2,
            arg3_tag,
            arg3,
            arg4_tag,
            arg4,
        )
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method4_mixed_objret(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
    arg2_tag: i64,
    arg2: f64,
    arg3_tag: i64,
    arg3: f64,
) -> i64 {
    residual_helper_frequency_trace("call-object-method4-mixed-objret", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD4_MIXED_OBJRET_FN.with(|c| c.get()) {
        f(
            receiver_payload,
            prop_name_idx,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
            arg2_tag,
            arg2,
            arg3_tag,
            arg3,
        )
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method4_mixed_bool(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
    arg2_tag: i64,
    arg2: f64,
    arg3_tag: i64,
    arg3: f64,
) -> f64 {
    residual_helper_frequency_trace("call-object-method4-mixed-bool", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD4_MIXED_BOOL_FN.with(|c| c.get()) {
        f(
            receiver_payload,
            prop_name_idx,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
            arg2_tag,
            arg2,
            arg3_tag,
            arg3,
        )
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method4_mixed_void(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
    arg2_tag: i64,
    arg2: f64,
    arg3_tag: i64,
    arg3: f64,
) -> i64 {
    residual_helper_frequency_trace("call-object-method4-mixed-void", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD4_MIXED_VOID_FN.with(|c| c.get()) {
        f(
            receiver_payload,
            prop_name_idx,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
            arg2_tag,
            arg2,
            arg3_tag,
            arg3,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method6_mixed_void(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
    arg2_tag: i64,
    arg2: f64,
    arg3_tag: i64,
    arg3: f64,
    arg4_tag: i64,
    arg4: f64,
    arg5_tag: i64,
    arg5: f64,
) -> i64 {
    residual_helper_frequency_trace("call-object-method6-mixed-void", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD6_MIXED_VOID_FN.with(|c| c.get()) {
        f(
            receiver_payload,
            prop_name_idx,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
            arg2_tag,
            arg2,
            arg3_tag,
            arg3,
            arg4_tag,
            arg4,
            arg5_tag,
            arg5,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_stable_function_call3_mixed(
    callee_payload: i64,
    this_payload: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
) -> f64 {
    if let Some(f) = ACTIVE_STABLE_FUNCTION_CALL3_MIXED_FN.with(|c| c.get()) {
        f(callee_payload, this_payload, arg0_tag, arg0, arg1_tag, arg1)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_stable_function_call2_mixed(
    callee_payload: i64,
    this_payload: i64,
    arg0_tag: i64,
    arg0: f64,
) -> f64 {
    if let Some(f) = ACTIVE_STABLE_FUNCTION_CALL2_MIXED_FN.with(|c| c.get()) {
        f(callee_payload, this_payload, arg0_tag, arg0)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method1_obj_void(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0_payload: i64,
) -> i64 {
    residual_helper_frequency_trace("call-object-method1-obj-void", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD1_OBJ_VOID_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0_payload)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method1_mixed_void(
    receiver_payload: i64,
    prop_name_idx: i64,
    arg0: f64,
) -> i64 {
    residual_helper_frequency_trace("call-object-method1-mixed-void", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD1_MIXED_VOID_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx, arg0)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method0_void(receiver_payload: i64, prop_name_idx: i64) -> i64 {
    residual_helper_frequency_trace("call-object-method0-void", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD0_VOID_FN.with(|c| c.get()) {
        f(receiver_payload, prop_name_idx)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method0_objret(receiver_payload: i64, prop_name_idx: i64) -> i64 {
    residual_helper_frequency_trace("call-object-method0-objret", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD0_OBJRET_FN.with(|c| c.get()) {
        let result = f(receiver_payload, prop_name_idx);
        if deopt_env_truthy("CRUFT_LEJIT_METHOD0_OBJRET_SHIM_TRACE") {
            eprintln!(
                "[method0-objret-shim-trace] outcome=active receiver={receiver_payload} prop={prop_name_idx} result={result}"
            );
        }
        result
    } else {
        if deopt_env_truthy("CRUFT_LEJIT_METHOD0_OBJRET_SHIM_TRACE") {
            eprintln!(
                "[method0-objret-shim-trace] outcome=missing-active-fn receiver={receiver_payload} prop={prop_name_idx}"
            );
        }
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_object_method0_numret(
    receiver_payload: i64,
    method_payload: i64,
    prop_name_idx: i64,
) -> f64 {
    residual_helper_frequency_trace("call-object-method0-numret", prop_name_idx);
    if let Some(f) = ACTIVE_CALL_OBJECT_METHOD0_NUMRET_FN.with(|c| c.get()) {
        f(receiver_payload, method_payload, prop_name_idx)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_object(iter_payload: i64) -> i64 {
    if let Some(f) = ACTIVE_FOROF_FASTNEXT_OBJECT_FN.with(|c| c.get()) {
        f(iter_payload)
    } else {
        set_forof_fastnext_object_status(-1);
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_object_status() -> i64 {
    get_forof_fastnext_object_status()
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_collection_commit(iter_payload: i64) -> i64 {
    if let Some(f) = ACTIVE_FOROF_FASTNEXT_COLLECTION_COMMIT_FN.with(|c| c.get()) {
        f(iter_payload)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_collection_pair_destructure(iter_payload: i64) -> i64 {
    if let Some(f) = ACTIVE_FOROF_FASTNEXT_COLLECTION_PAIR_DESTRUCTURE_FN.with(|c| c.get()) {
        f(iter_payload)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_collection_pair_publish_commit(iter_payload: i64) -> i64 {
    let call_count = FOROF_FASTNEXT_PAIR_PUBLISH_COMMIT_HELPER_CALL_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if let Some(f) = ACTIVE_FOROF_FASTNEXT_COLLECTION_PAIR_PUBLISH_COMMIT_FN.with(|c| c.get()) {
        let status = f(iter_payload);
        trace_forof_pair_helper_crossing(
            "publish_commit",
            call_count,
            format_args!("iter_payload={iter_payload} status={status}"),
        );
        status
    } else {
        trace_forof_pair_helper_crossing(
            "publish_commit",
            call_count,
            format_args!("iter_payload={iter_payload} status=-1 active=false"),
        );
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_collection_map_entry_parts_publish_commit(
    iter_payload: i64,
) -> i64 {
    let call_count = FOROF_FASTNEXT_MAP_ENTRY_PARTS_HELPER_CALL_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if let Some(f) =
        ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_ENTRY_PARTS_PUBLISH_COMMIT_FN.with(|c| c.get())
    {
        let status = f(iter_payload);
        trace_forof_pair_helper_crossing(
            "map_entry_parts_publish_commit",
            call_count,
            format_args!("iter_payload={iter_payload} status={status}"),
        );
        status
    } else {
        trace_forof_pair_helper_crossing(
            "map_entry_parts_publish_commit",
            call_count,
            format_args!("iter_payload={iter_payload} status=-1 active=false"),
        );
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_collection_map_storage_entry_publish(
    iter_payload: i64,
) -> i64 {
    let call_count = FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PUBLISH_HELPER_CALL_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if let Some(f) = ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISH_FN.with(|c| c.get())
    {
        let status = f(iter_payload);
        trace_forof_pair_helper_crossing(
            "map_storage_entry_publish",
            call_count,
            format_args!("iter_payload={iter_payload} status={status}"),
        );
        status
    } else {
        trace_forof_pair_helper_crossing(
            "map_storage_entry_publish",
            call_count,
            format_args!("iter_payload={iter_payload} status=-1 active=false"),
        );
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_collection_map_storage_entry_publish_direct_carrier(
    iter_payload: i64,
    key_handle_out: i64,
    value_bits_out: i64,
    cursor_ptr_out: i64,
) -> i64 {
    let call_count = FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PUBLISH_HELPER_CALL_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if let Some(f) = ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISH_DIRECT_CARRIER_FN
        .with(|c| c.get())
    {
        let status = f(iter_payload, key_handle_out, value_bits_out, cursor_ptr_out);
        if status == 1 {
            record_forof_fastnext_map_storage_direct_carrier_abi();
        }
        trace_forof_pair_helper_crossing(
            "map_storage_entry_publish_direct_carrier",
            call_count,
            format_args!(
                "iter_payload={iter_payload} status={status} key_out={key_handle_out} value_bits_out={value_bits_out} cursor_ptr_out={cursor_ptr_out} producer=direct"
            ),
        );
        return status;
    }
    if let Some(f) = ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISH_FN.with(|c| c.get())
    {
        let status = f(iter_payload);
        if status == 1 && key_handle_out != 0 && value_bits_out != 0 {
            let key_handle = FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_KEY_HANDLE
                .load(std::sync::atomic::Ordering::Relaxed);
            let value_bits = FOROF_FASTNEXT_MAP_STORAGE_PAYLOAD_SOURCE_VALUE_BITS
                .load(std::sync::atomic::Ordering::Relaxed);
            let cursor_ptr = if cursor_ptr_out != 0 && iter_payload > 0 {
                forof_fastnext_cursor_index_value_cell_ptr_for_object(iter_payload as u32) as i64
            } else {
                0
            };
            unsafe {
                (key_handle_out as *mut i64).write(key_handle);
                (value_bits_out as *mut i64).write(value_bits as i64);
                if cursor_ptr_out != 0 {
                    (cursor_ptr_out as *mut i64).write(cursor_ptr);
                }
            }
            record_forof_fastnext_map_storage_direct_carrier_abi();
        }
        trace_forof_pair_helper_crossing(
            "map_storage_entry_publish_direct_carrier",
            call_count,
            format_args!(
                "iter_payload={iter_payload} status={status} key_out={key_handle_out} value_bits_out={value_bits_out} cursor_ptr_out={cursor_ptr_out}"
            ),
        );
        status
    } else {
        trace_forof_pair_helper_crossing(
            "map_storage_entry_publish_direct_carrier",
            call_count,
            format_args!("iter_payload={iter_payload} status=-1 active=false"),
        );
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_collection_map_storage_entry_published_commit(
    iter_payload: i64,
) -> i64 {
    let call_count = FOROF_FASTNEXT_MAP_STORAGE_ENTRY_PUBLISHED_COMMIT_HELPER_CALL_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if let Some(f) =
        ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_ENTRY_PUBLISHED_COMMIT_FN.with(|c| c.get())
    {
        let status = f(iter_payload);
        trace_forof_pair_helper_crossing(
            "map_storage_entry_published_commit",
            call_count,
            format_args!("iter_payload={iter_payload} status={status}"),
        );
        status
    } else {
        trace_forof_pair_helper_crossing(
            "map_storage_entry_published_commit",
            call_count,
            format_args!("iter_payload={iter_payload} status=-1 active=false"),
        );
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_collection_map_storage_stable_producer_handoff_witness(
    target: i64,
    storage: i64,
    index: i64,
    kind: i64,
    payload_status: i64,
    key_handle: i64,
    value_bits: i64,
) -> i64 {
    let _ = target;
    let _ = storage;
    let _ = index;
    let _ = kind;
    if payload_status != 1 {
        return 0;
    }
    let _ = key_handle;
    let _ = value_bits;
    record_forof_fastnext_map_storage_stable_producer_generated_handoff_witness() as i64
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_collection_map_storage_generated_cursor_commit(
    iter_payload: i64,
    next_index: i64,
) -> i64 {
    let call_count = FOROF_FASTNEXT_MAP_STORAGE_GENERATED_CURSOR_COMMIT_HELPER_CALL_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    if let Some(f) =
        ACTIVE_FOROF_FASTNEXT_COLLECTION_MAP_STORAGE_GENERATED_CURSOR_COMMIT_FN.with(|c| c.get())
    {
        let status = f(iter_payload, next_index);
        trace_forof_pair_helper_crossing(
            "map_storage_generated_cursor_commit",
            call_count,
            format_args!("iter_payload={iter_payload} next_index={next_index} status={status}"),
        );
        status
    } else {
        trace_forof_pair_helper_crossing(
            "map_storage_generated_cursor_commit",
            call_count,
            format_args!(
                "iter_payload={iter_payload} next_index={next_index} status=-1 active=false"
            ),
        );
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_scalar(iter_payload: i64) -> f64 {
    if let Some(f) = ACTIVE_FOROF_FASTNEXT_SCALAR_FN.with(|c| c.get()) {
        f(iter_payload)
    } else {
        set_forof_fastnext_scalar_status(-1);
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_scalar_status() -> i64 {
    get_forof_fastnext_scalar_status()
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_pair_payload_status() -> i64 {
    let call_count = FOROF_FASTNEXT_PAIR_PAYLOAD_STATUS_HELPER_CALL_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    let status = get_forof_fastnext_pair_payload_status();
    trace_forof_pair_helper_crossing(
        "payload_status",
        call_count,
        format_args!("status={status}"),
    );
    status
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_pair_key_handle() -> i64 {
    let call_count = FOROF_FASTNEXT_PAIR_KEY_HANDLE_HELPER_CALL_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    let key_handle = get_forof_fastnext_pair_key_handle();
    trace_forof_pair_helper_crossing(
        "key_handle",
        call_count,
        format_args!("key_handle={key_handle}"),
    );
    key_handle
}

#[no_mangle]
pub extern "C" fn jit_forof_fastnext_pair_value() -> f64 {
    let call_count = FOROF_FASTNEXT_PAIR_VALUE_HELPER_CALL_COUNT
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        + 1;
    let value = get_forof_fastnext_pair_value();
    trace_forof_pair_helper_crossing("value", call_count, format_args!("value={value}"));
    value
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_obj_num(
    callee_payload: i64,
    arg0_payload: i64,
    arg1: f64,
) -> f64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_OBJ_NUM_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload, arg1)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_obj_num_void(
    callee_payload: i64,
    arg0_payload: i64,
    arg1: f64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_OBJ_NUM_VOID_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload, arg1)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_mixed_void(
    callee_payload: i64,
    arg0_tag: i64,
    arg0_payload: f64,
    arg1_tag: i64,
    arg1_payload: f64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_MIXED_VOID_FN.with(|c| c.get()) {
        f(
            callee_payload,
            arg0_tag,
            arg0_payload,
            arg1_tag,
            arg1_payload,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_nbody_advance_many_obj_num_void(
    callee_payload: i64,
    arg0_payload: i64,
    arg1: f64,
    repeat_count: i64,
) -> i64 {
    if let Some(f) = ACTIVE_NBODY_ADVANCE_MANY_OBJ_NUM_VOID_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload, arg1, repeat_count)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct3_diag_obj_num_mixed_void(
    callee_payload: i64,
    arg0_payload: i64,
    arg1: f64,
    arg2_tag: i64,
    arg2_payload: f64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT3_DIAG_OBJ_NUM_MIXED_VOID_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload, arg1, arg2_tag, arg2_payload)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct3_obj_obj_obj_void(
    callee_payload: i64,
    arg0_payload: i64,
    arg1_payload: i64,
    arg2_payload: i64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT3_OBJ_OBJ_OBJ_VOID_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload, arg1_payload, arg2_payload)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct3_obj_obj_obj_objret(
    callee_payload: i64,
    arg0_payload: i64,
    arg1_payload: i64,
    arg2_payload: i64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT3_OBJ_OBJ_OBJ_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload, arg1_payload, arg2_payload)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_obj_num_objret(
    callee_payload: i64,
    arg0_payload: i64,
    arg1: f64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_OBJ_NUM_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload, arg1)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_num_num_objret(
    callee_payload: i64,
    arg0: f64,
    arg1: f64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_NUM_NUM_OBJRET_FN.with(|c| c.get()) {
        f(callee_payload, arg0, arg1)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_num_num(callee_payload: i64, arg0: f64, arg1: f64) -> f64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_NUM_NUM_FN.with(|c| c.get()) {
        f(callee_payload, arg0, arg1)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_num_num_void(callee_payload: i64, arg0: f64, arg1: f64) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_NUM_NUM_VOID_FN.with(|c| c.get()) {
        f(callee_payload, arg0, arg1)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_obj_obj_predicate(
    callee_payload: i64,
    arg0_payload: i64,
    arg1_payload: i64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_OBJ_OBJ_PREDICATE_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload, arg1_payload)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_obj_num_predicate(
    callee_payload: i64,
    arg0_payload: i64,
    arg1: f64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_OBJ_NUM_PREDICATE_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload, arg1)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_obj_string_predicate(
    callee_payload: i64,
    arg0_payload: i64,
    arg1_owned_string: f64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_OBJ_STRING_PREDICATE_FN.with(|c| c.get()) {
        f(callee_payload, arg0_payload, arg1_owned_string)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_num_obj_predicate(
    callee_payload: i64,
    arg0: f64,
    arg1_payload: i64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_NUM_OBJ_PREDICATE_FN.with(|c| c.get()) {
        f(callee_payload, arg0, arg1_payload)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_num_obj(
    callee_payload: i64,
    arg0: f64,
    arg1_payload: i64,
) -> f64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_NUM_OBJ_FN.with(|c| c.get()) {
        f(callee_payload, arg0, arg1_payload)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_packed_range_membership_dense_ptr(receiver_payload: i64) -> i64 {
    if let Some(f) = ACTIVE_PACKED_RANGE_MEMBERSHIP_DENSE_PTR_FN.with(|c| c.get()) {
        f(receiver_payload)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_packed_range_membership_dense_len(receiver_payload: i64) -> i64 {
    if let Some(f) = ACTIVE_PACKED_RANGE_MEMBERSHIP_DENSE_LEN_FN.with(|c| c.get()) {
        f(receiver_payload)
    } else {
        0
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_prop_predicate(
    callee_payload: i64,
    arg0_receiver_payload: i64,
    arg1_receiver_payload: i64,
    prop_name_idx: i64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT2_PROP_PREDICATE_FN.with(|c| c.get()) {
        f(
            callee_payload,
            arg0_receiver_payload,
            arg1_receiver_payload,
            prop_name_idx,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_aria_parent_predicate_fusion(
    constraints_callee_payload: i64,
    attributes_callee_payload: i64,
    arg0_receiver_payload: i64,
    arg1_receiver_payload: i64,
    name_prop_idx: i64,
    constraints_prop_idx: i64,
    attributes_prop_idx: i64,
) -> i64 {
    let timing_t0 =
        aria_parent_predicate_fusion_boundary_timing_enabled().then(std::time::Instant::now);
    let result = if aria_parent_predicate_fusion_stub_true_enabled() {
        1
    } else if let Some(f) = ACTIVE_ARIA_PARENT_PREDICATE_FUSION_FN.with(|c| c.get()) {
        f(
            constraints_callee_payload,
            attributes_callee_payload,
            arg0_receiver_payload,
            arg1_receiver_payload,
            name_prop_idx,
            constraints_prop_idx,
            attributes_prop_idx,
        )
    } else {
        -1
    };
    if let Some(t0) = timing_t0 {
        record_aria_parent_predicate_fusion_boundary_timing(result, t0.elapsed().as_nanos());
    }
    result
}

#[no_mangle]
pub extern "C" fn jit_call_captured_add_arg_store(cell_ptr: i64, arg0: f64) -> f64 {
    if let Some(f) = ACTIVE_CALL_CAPTURED_ADD_ARG_STORE_FN.with(|c| c.get()) {
        f(cell_ptr, arg0)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_captured_numeric_guard(cell_ptr: i64, expected_bits: i64) -> i64 {
    if let Some(f) = ACTIVE_CALL_CAPTURED_NUMERIC_GUARD_FN.with(|c| c.get()) {
        f(cell_ptr, expected_bits)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_captured_lcg_ratio(
    seed_cell_ptr: i64,
    mul_cell_ptr: i64,
    add_cell_ptr: i64,
    modulus_cell_ptr: i64,
) -> f64 {
    if let Some(f) = ACTIVE_CALL_CAPTURED_LCG_RATIO_FN.with(|c| c.get()) {
        f(seed_cell_ptr, mul_cell_ptr, add_cell_ptr, modulus_cell_ptr)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_captured_string_char_code_at(cell_ptr: i64, arg0: f64) -> f64 {
    if let Some(f) = ACTIVE_CAPTURED_STRING_CHAR_CODE_AT_FN.with(|c| c.get()) {
        f(cell_ptr, arg0)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_captured_string_char_code_at_upvalue_index(
    text_cell_ptr: i64,
    cursor_cell_ptr: i64,
) -> f64 {
    if let Some(f) = ACTIVE_CAPTURED_STRING_CHAR_CODE_AT_UPVALUE_INDEX_FN.with(|c| c.get()) {
        f(text_cell_ptr, cursor_cell_ptr)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_captured_charcode_eq_advance(
    text_cell_ptr: i64,
    cursor_cell_ptr: i64,
    owner_payload: i64,
    cursor_upvalue_slot: i64,
    expected: f64,
) -> f64 {
    if let Some(f) = ACTIVE_CAPTURED_CHARCODE_EQ_ADVANCE_FN.with(|c| c.get()) {
        f(
            text_cell_ptr,
            cursor_cell_ptr,
            owner_payload,
            cursor_upvalue_slot,
            expected,
        )
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_captured_ascii_ident_advance(
    calls_cell_ptr: i64,
    text_cell_ptr: i64,
    cursor_cell_ptr: i64,
    ident_owner_payload: i64,
) -> f64 {
    if let Some(f) = ACTIVE_CAPTURED_ASCII_IDENT_ADVANCE_FN.with(|c| c.get()) {
        f(
            calls_cell_ptr,
            text_cell_ptr,
            cursor_cell_ptr,
            ident_owner_payload,
        )
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_captured_numeric_set(cell_ptr: i64, value: f64) {
    if let Some(f) = ACTIVE_CAPTURED_NUMERIC_SET_FN.with(|c| c.get()) {
        f(cell_ptr, value);
    }
}

#[no_mangle]
pub extern "C" fn jit_call_captured_numeric_get(cell_ptr: i64) -> f64 {
    if let Some(f) = ACTIVE_CAPTURED_NUMERIC_GET_FN.with(|c| c.get()) {
        f(cell_ptr)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_captured_charcode_eq_advance_i64(
    text_cell_ptr: i64,
    cursor_cell_ptr: i64,
    owner_payload: i64,
    cursor_upvalue_slot: i64,
    expected: i64,
) -> f64 {
    if let Some(f) = ACTIVE_CAPTURED_CHARCODE_EQ_ADVANCE_I64_FN.with(|c| c.get()) {
        f(
            text_cell_ptr,
            cursor_cell_ptr,
            owner_payload,
            cursor_upvalue_slot,
            expected,
        )
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct0_value_store_dead(callee_payload: i64, cell_ptr: i64) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT0_VALUE_STORE_DEAD_FN.with(|c| c.get()) {
        f(callee_payload, cell_ptr)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct0_value_store_dead_upvalue(
    callee_payload: i64,
    upvalue_slot: i64,
) -> i64 {
    if let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) {
        if std::env::var_os("CRUFT_LEJIT_DIRECT_VALUE_STORE_DEAD_TRACE").is_some() {
            eprintln!(
                "[jit-value-store-dead-trace] call0_upvalue outcome=cell-found callee={callee_payload} upvalue_slot={upvalue_slot} cell_ptr=0x{cell_ptr:x}"
            );
        }
        jit_call_direct0_value_store_dead(callee_payload, cell_ptr)
    } else {
        if std::env::var_os("CRUFT_LEJIT_DIRECT_VALUE_STORE_DEAD_TRACE").is_some() {
            eprintln!(
                "[jit-value-store-dead-trace] call0_upvalue outcome=missing-cell callee={callee_payload} upvalue_slot={upvalue_slot}"
            );
        }
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_call0_value_store_dead(
    callee_upvalue_slot: i64,
    target_upvalue_slot: i64,
) -> i64 {
    let Some(callee_cell_ptr) = current_value_writeback_cell_ptr(callee_upvalue_slot) else {
        if std::env::var_os("CRUFT_LEJIT_DIRECT_VALUE_STORE_DEAD_TRACE").is_some() {
            eprintln!(
                "[jit-value-store-dead-trace] captured_call0 outcome=missing-callee-cell callee_upvalue_slot={callee_upvalue_slot} target_upvalue_slot={target_upvalue_slot}"
            );
        }
        return -1;
    };
    let Some(target_cell_ptr) = current_value_writeback_cell_ptr(target_upvalue_slot) else {
        if std::env::var_os("CRUFT_LEJIT_DIRECT_VALUE_STORE_DEAD_TRACE").is_some() {
            eprintln!(
                "[jit-value-store-dead-trace] captured_call0 outcome=missing-target-cell callee_upvalue_slot={callee_upvalue_slot} target_upvalue_slot={target_upvalue_slot}"
            );
        }
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_CALL0_VALUE_STORE_DEAD_FN.with(|c| c.get()) {
        if std::env::var_os("CRUFT_LEJIT_DIRECT_VALUE_STORE_DEAD_TRACE").is_some() {
            eprintln!(
                "[jit-value-store-dead-trace] captured_call0 outcome=cells-found callee_upvalue_slot={callee_upvalue_slot} target_upvalue_slot={target_upvalue_slot} callee_cell_ptr=0x{callee_cell_ptr:x} target_cell_ptr=0x{target_cell_ptr:x}"
            );
        }
        f(callee_cell_ptr, target_cell_ptr)
    } else {
        if std::env::var_os("CRUFT_LEJIT_DIRECT_VALUE_STORE_DEAD_TRACE").is_some() {
            eprintln!(
                "[jit-value-store-dead-trace] captured_call0 outcome=missing-active-helper callee_upvalue_slot={callee_upvalue_slot} target_upvalue_slot={target_upvalue_slot}"
            );
        }
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_call0_pop_token_return(
    callee_upvalue_slot: i64,
    target_upvalue_slot: i64,
    token_const: i64,
) -> i64 {
    let Some(callee_cell_ptr) = current_value_writeback_cell_ptr(callee_upvalue_slot) else {
        return -1;
    };
    let Some(target_cell_ptr) = current_value_writeback_cell_ptr(target_upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_CALL0_POP_TOKEN_RETURN_FN.with(|c| c.get()) {
        f(callee_cell_ptr, target_cell_ptr, token_const)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_call1_bool_value_store_keep(
    callee_upvalue_slot: i64,
    target_upvalue_slot: i64,
    arg_bool: i64,
) -> f64 {
    let Some(callee_cell_ptr) = current_value_writeback_cell_ptr(callee_upvalue_slot) else {
        return f64::NAN;
    };
    let Some(target_cell_ptr) = current_value_writeback_cell_ptr(target_upvalue_slot) else {
        return f64::NAN;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_CALL1_BOOL_VALUE_STORE_KEEP_FN.with(|c| c.get()) {
        f(callee_cell_ptr, target_cell_ptr, arg_bool)
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct4_value_store_dead(
    callee_payload: i64,
    cell_ptr: i64,
    arg0_ptr: i64,
    arg1_ptr: i64,
    arg2_ptr: i64,
    arg3_ptr: i64,
) -> i64 {
    if let Some(f) = ACTIVE_CALL_DIRECT4_VALUE_STORE_DEAD_FN.with(|c| c.get()) {
        f(
            callee_payload,
            cell_ptr,
            arg0_ptr,
            arg1_ptr,
            arg2_ptr,
            arg3_ptr,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct4_value_store_dead_upvalue(
    callee_payload: i64,
    upvalue_slot: i64,
    arg0_ptr: i64,
    arg1_ptr: i64,
    arg2_ptr: i64,
    arg3_ptr: i64,
) -> i64 {
    if let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) {
        jit_call_direct4_value_store_dead(
            callee_payload,
            cell_ptr,
            arg0_ptr,
            arg1_ptr,
            arg2_ptr,
            arg3_ptr,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct1_value_store_dead_lanes_upvalue(
    callee_payload: i64,
    upvalue_slot: i64,
    arg0_tag: i64,
    arg0: f64,
) -> i64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CALL_DIRECT1_VALUE_STORE_DEAD_LANES_FN.with(|c| c.get()) {
        f(callee_payload, cell_ptr, arg0_tag, arg0)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct2_value_store_dead_lanes_upvalue(
    callee_payload: i64,
    upvalue_slot: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
) -> i64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CALL_DIRECT2_VALUE_STORE_DEAD_LANES_FN.with(|c| c.get()) {
        f(callee_payload, cell_ptr, arg0_tag, arg0, arg1_tag, arg1)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct3_numret_lanes(
    callee_payload: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
    arg2_tag: i64,
    arg2: f64,
) -> f64 {
    if let Some(f) = ACTIVE_CALL_DIRECT3_NUMRET_LANES_FN.with(|c| c.get()) {
        f(
            callee_payload,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
            arg2_tag,
            arg2,
        )
    } else {
        f64::NAN
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct3_value_store_dead_lanes_upvalue(
    callee_payload: i64,
    upvalue_slot: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
    arg2_tag: i64,
    arg2: f64,
) -> i64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CALL_DIRECT3_VALUE_STORE_DEAD_LANES_FN.with(|c| c.get()) {
        f(
            callee_payload,
            cell_ptr,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
            arg2_tag,
            arg2,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_call_direct4_value_store_dead_lanes_upvalue(
    callee_payload: i64,
    upvalue_slot: i64,
    arg0_tag: i64,
    arg0: f64,
    arg1_tag: i64,
    arg1: f64,
    arg2_tag: i64,
    arg2: f64,
    arg3_tag: i64,
    arg3: f64,
) -> i64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CALL_DIRECT4_VALUE_STORE_DEAD_LANES_FN.with(|c| c.get()) {
        f(
            callee_payload,
            cell_ptr,
            arg0_tag,
            arg0,
            arg1_tag,
            arg1,
            arg2_tag,
            arg2,
            arg3_tag,
            arg3,
        )
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_value_store_dead_lane_upvalue(
    upvalue_slot: i64,
    value_tag: i64,
    value: f64,
) -> i64 {
    let cell_ptr = current_value_writeback_cell_ptr(upvalue_slot).unwrap_or(0);
    if let Some(f) = ACTIVE_VALUE_STORE_DEAD_LANE_FN.with(|c| c.get()) {
        f(upvalue_slot, cell_ptr, value_tag, value)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_copy_dead(
    source_upvalue_slot: i64,
    target_upvalue_slot: i64,
) -> i64 {
    let Some(source_cell_ptr) = current_value_writeback_cell_ptr(source_upvalue_slot) else {
        return -1;
    };
    let Some(target_cell_ptr) = current_value_writeback_cell_ptr(target_upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_COPY_DEAD_FN.with(|c| c.get()) {
        f(source_cell_ptr, target_cell_ptr)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_ge(lhs_upvalue_slot: i64, rhs_upvalue_slot: i64) -> i64 {
    let Some(lhs_cell_ptr) = current_value_writeback_cell_ptr(lhs_upvalue_slot) else {
        return -1;
    };
    let Some(rhs_cell_ptr) = current_value_writeback_cell_ptr(rhs_upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_GE_FN.with(|c| c.get()) {
        f(lhs_cell_ptr, rhs_cell_ptr)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_lt(lhs_upvalue_slot: i64, rhs_upvalue_slot: i64) -> i64 {
    let Some(lhs_cell_ptr) = current_value_writeback_cell_ptr(lhs_upvalue_slot) else {
        return -1;
    };
    let Some(rhs_cell_ptr) = current_value_writeback_cell_ptr(rhs_upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_LT_FN.with(|c| c.get()) {
        f(lhs_cell_ptr, rhs_cell_ptr)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_local_captured_upvalue_lt(lhs: f64, rhs_upvalue_slot: i64) -> i64 {
    let Some(rhs_cell_ptr) = current_value_writeback_cell_ptr(rhs_upvalue_slot) else {
        if deopt_env_truthy("CRUFT_LEJIT_SCANNER_PC2804_FRAMEARRAY_INVOKE_PROBE") {
            eprintln!(
                "[scanner-pc2804-local-captured-upvalue-lt-helper] status=refused-missing-cell lhs={lhs} rhs_upvalue_slot={rhs_upvalue_slot} execute=false next=P-LEJIT-SCANNER-PC2804-CAPTURED-END-LT-RUNTIME-CELL-PUBLICATION-FBM147"
            );
        }
        return -1;
    };
    if let Some(f) = ACTIVE_LOCAL_CAPTURED_UPVALUE_LT_FN.with(|c| c.get()) {
        let status = f(lhs, rhs_cell_ptr);
        if status < 0 && deopt_env_truthy("CRUFT_LEJIT_SCANNER_PC2804_FRAMEARRAY_INVOKE_PROBE") {
            eprintln!(
                "[scanner-pc2804-local-captured-upvalue-lt-helper] status=refused-callback lhs={lhs} rhs_upvalue_slot={rhs_upvalue_slot} rhs_cell_ptr={rhs_cell_ptr} execute=false next=P-LEJIT-SCANNER-PC2804-CAPTURED-END-LT-RUNTIME-VALUE-DOMAIN-FBM147"
            );
        }
        status
    } else {
        if deopt_env_truthy("CRUFT_LEJIT_SCANNER_PC2804_FRAMEARRAY_INVOKE_PROBE") {
            eprintln!(
                "[scanner-pc2804-local-captured-upvalue-lt-helper] status=refused-missing-callback lhs={lhs} rhs_upvalue_slot={rhs_upvalue_slot} rhs_cell_ptr={rhs_cell_ptr} execute=false next=P-LEJIT-SCANNER-PC2804-CAPTURED-END-LT-RUNTIME-CALLBACK-PUBLICATION-FBM147"
            );
        }
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_local_captured_upvalue_scaled_lt(
    lhs: f64,
    scale: f64,
    rhs_upvalue_slot: i64,
) -> i64 {
    let Some(rhs_cell_ptr) = current_value_writeback_cell_ptr(rhs_upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_LOCAL_CAPTURED_UPVALUE_SCALED_LT_FN.with(|c| c.get()) {
        f(lhs, scale, rhs_cell_ptr)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_const_strict_eq(upvalue_slot: i64, const_i32: i64) -> i64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_CONST_STRICT_EQ_FN.with(|c| c.get()) {
        f(cell_ptr, const_i32)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_string_const_strict_eq(
    upvalue_slot: i64,
    ptr: i64,
    len: i64,
) -> i64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_STRING_CONST_STRICT_EQ_FN.with(|c| c.get()) {
        f(cell_ptr, ptr, len)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_bitmask_truthy(upvalue_slot: i64, mask: i64) -> i64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_BITMASK_TRUTHY_FN.with(|c| c.get()) {
        f(cell_ptr, mask)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_numeric_truthy_bitmask_keep_chain(
    truthy_upvalue_slot: i64,
    flags_upvalue_slot: i64,
    zero_mask: i64,
    truthy_mask: i64,
) -> i64 {
    let Some(truthy_cell_ptr) = current_value_writeback_cell_ptr(truthy_upvalue_slot) else {
        return -1;
    };
    let Some(flags_cell_ptr) = current_value_writeback_cell_ptr(flags_upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_NUMERIC_TRUTHY_BITMASK_KEEP_CHAIN_FN.with(|c| c.get())
    {
        f(truthy_cell_ptr, flags_cell_ptr, zero_mask, truthy_mask)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_bitor_store_dead(upvalue_slot: i64, mask: i64) -> i64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_BITOR_STORE_DEAD_FN.with(|c| c.get()) {
        f(cell_ptr, mask)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_add_store_dead(upvalue_slot: i64, delta: i64) -> i64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_ADD_STORE_DEAD_FN.with(|c| c.get()) {
        f(cell_ptr, delta)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_post_inc_store_dead(upvalue_slot: i64) -> i64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        if std::env::var_os("CRUFT_LEJIT_CAPTURED_POSTINC_STATUS_TRACE").is_some() {
            eprintln!(
                "[lejit-captured-postinc-status] upvalue_slot={upvalue_slot} outcome=missing-cell"
            );
        }
        return -1;
    };
    if std::env::var_os("CRUFT_LEJIT_CAPTURED_POSTINC_STATUS_TRACE").is_some() {
        eprintln!(
            "[lejit-captured-postinc-status] upvalue_slot={upvalue_slot} outcome=cell-found cell_ptr=0x{cell_ptr:x}"
        );
    }
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_POST_INC_STORE_DEAD_FN.with(|c| c.get()) {
        f(cell_ptr)
    } else {
        if std::env::var_os("CRUFT_LEJIT_CAPTURED_POSTINC_STATUS_TRACE").is_some() {
            eprintln!(
                "[lejit-captured-postinc-status] upvalue_slot={upvalue_slot} outcome=missing-active-helper"
            );
        }
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_bool(upvalue_slot: i64) -> i64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_BOOL_FN.with(|c| c.get()) {
        f(cell_ptr)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_captured_upvalue_not(upvalue_slot: i64) -> i64 {
    let Some(cell_ptr) = current_value_writeback_cell_ptr(upvalue_slot) else {
        return -1;
    };
    if let Some(f) = ACTIVE_CAPTURED_UPVALUE_NOT_FN.with(|c| c.get()) {
        f(cell_ptr)
    } else {
        -1
    }
}

#[no_mangle]
pub extern "C" fn jit_number_mod(lhs: f64, rhs: f64) -> f64 {
    lhs % rhs
}

pub type IcObserveFn = extern "C" fn(site_id: i64, receiver_idx: i64, prop_name_idx: i64);

thread_local! {
    static ACTIVE_IC_OBSERVE_FN: std::cell::Cell<Option<IcObserveFn>> =
        const { std::cell::Cell::new(None) };
}

pub fn set_active_ic_observe_fn(f: IcObserveFn) {
    ACTIVE_IC_OBSERVE_FN.with(|c| c.set(Some(f)));
}

pub fn clear_active_ic_observe_fn() {
    ACTIVE_IC_OBSERVE_FN.with(|c| c.set(None));
}

pub type IcFastGetFn =
    extern "C" fn(receiver_idx: i64, cached_shape_ptr_usize: i64, cached_slot: i64) -> i64;

pub const IC_FAST_MISS_SENTINEL: i64 = i64::MIN;

thread_local! {
    static ACTIVE_IC_FAST_GET_FN: std::cell::Cell<Option<IcFastGetFn>> =
        const { std::cell::Cell::new(None) };
}

pub fn set_active_ic_fast_get_fn(f: IcFastGetFn) {
    ACTIVE_IC_FAST_GET_FN.with(|c| c.set(Some(f)));
}

pub fn clear_active_ic_fast_get_fn() {
    ACTIVE_IC_FAST_GET_FN.with(|c| c.set(None));
}

#[no_mangle]
pub extern "C" fn jit_getprop_with_ic(site_id: i64, receiver_idx: i64, prop_name_idx: i64) -> i64 {
    residual_helper_frequency_trace("ic-getprop", prop_name_idx);

    let (cached_shape_ptr, cached_slot, is_warm_mono) =
        crate::stub_aarch64::IC_STUB_CACHE.with(|cell| {
            let cache = cell.borrow();
            let e = cache.entry(site_id as u32);
            (
                e.cached_shape as i64,
                e.cached_slot as i64,
                matches!(e.state(), crate::stub_aarch64::ICState::WarmMono),
            )
        });
    if is_warm_mono && cached_shape_ptr != 0 {
        if let Some(fast_get) = ACTIVE_IC_FAST_GET_FN.with(|c| c.get()) {
            let v = fast_get(receiver_idx, cached_shape_ptr, cached_slot);
            if v != IC_FAST_MISS_SENTINEL {
                return v;
            }

        }
    }

    let result = jit_getprop_on_object(receiver_idx, prop_name_idx);
    if let Some(observe) = ACTIVE_IC_OBSERVE_FN.with(|c| c.get()) {
        observe(site_id, receiver_idx, prop_name_idx);
    }
    result
}

pub type IcFastSetFn = extern "C" fn(
    receiver_idx: i64,
    cached_shape_ptr_usize: i64,
    cached_slot: i64,
    value: f64,
) -> i64;

thread_local! {
    static ACTIVE_IC_FAST_SET_FN: std::cell::Cell<Option<IcFastSetFn>> =
        const { std::cell::Cell::new(None) };
}

pub fn set_active_ic_fast_set_fn(f: IcFastSetFn) {
    ACTIVE_IC_FAST_SET_FN.with(|c| c.set(Some(f)));
}

pub fn clear_active_ic_fast_set_fn() {
    ACTIVE_IC_FAST_SET_FN.with(|c| c.set(None));
}

#[no_mangle]
pub extern "C" fn jit_setprop_with_ic(
    site_id: i64,
    receiver_idx: i64,
    prop_name_idx: i64,
    value: f64,
) {
    let (cached_shape_ptr, cached_slot, is_warm_mono) =
        crate::stub_aarch64::IC_STUB_CACHE.with(|cell| {
            let cache = cell.borrow();
            let e = cache.entry(site_id as u32);
            (
                e.cached_shape as i64,
                e.cached_slot as i64,
                matches!(e.state(), crate::stub_aarch64::ICState::WarmMono),
            )
        });
    if is_warm_mono && cached_shape_ptr != 0 {
        if let Some(fast_set) = ACTIVE_IC_FAST_SET_FN.with(|c| c.get()) {
            if fast_set(receiver_idx, cached_shape_ptr, cached_slot, value) != IC_FAST_MISS_SENTINEL
            {
                return;
            }

        }
    }
    jit_setprop_on_object(receiver_idx, prop_name_idx, value);
    if let Some(observe) = ACTIVE_IC_OBSERVE_FN.with(|c| c.get()) {
        observe(site_id, receiver_idx, prop_name_idx);
    }
}

#[no_mangle]
pub extern "C" fn deopt_trip(site_id: i64, r0: i64, r1: i64, r2: i64, r3: i64) -> i64 {
    if deopt_trip_trace_enabled() {
        eprintln!("[deopt-trip-trace] deopt_trip site_id={site_id} regs=[{r0}, {r1}, {r2}, {r3}]");
    }
    let frame = DeoptCallFrame {
        site_id: site_id as u32,
        regs: [r0, r1, r2, r3, 0, 0, 0, 0],
        frame_base: 0,
    };
    record_deopt_frame(frame)
}

#[no_mangle]
pub extern "C" fn deopt_trip_with_frame_base(
    site_id: i64,
    r0: i64,
    r1: i64,
    r2: i64,
    r3: i64,
    r4: i64,
    r5: i64,
    r6: i64,
    r7: i64,
    frame_base: i64,
) -> i64 {
    if deopt_trip_trace_enabled() {
        eprintln!(
            "[deopt-trip-trace] deopt_trip_with_frame_base site_id={site_id} regs=[{r0}, {r1}, {r2}, {r3}, {r4}, {r5}, {r6}, {r7}] frame_base={frame_base}"
        );
    }
    let frame = DeoptCallFrame {
        site_id: site_id as u32,
        regs: [r0, r1, r2, r3, r4, r5, r6, r7],
        frame_base,
    };
    record_deopt_frame(frame)
}

fn record_deopt_frame(frame: DeoptCallFrame) -> i64 {
    let sites_ptr = CURRENT_DEOPT_SITES.with(|c| c.get());
    if deopt_trip_trace_enabled() {
        eprintln!(
            "[deopt-trip-trace] record_deopt_frame pre-reconstruct site_id={} sites_ptr={:p} frame_base={} regs={:?}",
            frame.site_id,
            sites_ptr,
            frame.frame_base,
            frame.regs,
        );
    }
    if sites_ptr.is_null() {
        if deopt_trip_trace_enabled() {
            eprintln!(
                "[deopt-trip-trace] record_deopt_frame site_id={} missing current site table",
                frame.site_id
            );
        }

        return 0;
    }

    let sites: &DeoptSiteTable = unsafe { &*sites_ptr };
    if let Some(state) = reconstruct_state(sites, &frame) {
        if deopt_trip_trace_enabled() {
            let site_layout = sites
                .get(frame.site_id as usize)
                .map(|site| {
                    format!(
                        "live_locals={:?} stack_depth={} stack_slots={:?}",
                        site.live_locals, site.stack_depth, site.stack_slots
                    )
                })
                .unwrap_or_else(|| "<missing-site>".to_string());
            eprintln!(
                "[deopt-trip-trace] record_deopt_frame site_id={} recovered reason={:?} resume_pc={} locals={:?} stack_values={:?} site_layout=\"{}\"",
                frame.site_id,
                state.reason,
                state.resume_pc,
                state.local_values,
                state.stack_values,
                site_layout.replace('"', "'")
            );
        }

        LAST_DEOPT_FRAME.with(|c| *c.borrow_mut() = Some((frame.site_id, state)));
        set_osr_deopt_flag();
    } else if deopt_trip_trace_enabled() {
        eprintln!(
            "[deopt-trip-trace] record_deopt_frame site_id={} reconstruct_state returned none",
            frame.site_id
        );
    }
    0
}

fn deopt_trip_trace_enabled() -> bool {
    std::env::var("CRUFT_LEJIT_DEOPT_TRIP_TRACE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn trace_current_deopt_sites_scope(
    action: &str,
    ptr: *const DeoptSiteTable,
    caller: &'static std::panic::Location<'static>,
) {
    if std::env::var_os("CRUFT_LEJIT_DEOPT_SITE_SCOPE_TRACE").is_none() {
        return;
    }
    static TRACE_COUNT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let count = TRACE_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if count < 256 {
        eprintln!(
            "[deopt-site-scope-trace] action={} ptr=0x{:x} caller={}:{}",
            action,
            ptr as usize,
            caller.file(),
            caller.line(),
        );
    }
}

#[track_caller]
pub fn set_current_deopt_sites(sites: &DeoptSiteTable) {
    let ptr = sites as *const _;
    trace_current_deopt_sites_scope("set", ptr, std::panic::Location::caller());
    CURRENT_DEOPT_SITES.with(|c| c.set(ptr));
}

pub fn get_current_deopt_sites_ptr() -> *const DeoptSiteTable {
    CURRENT_DEOPT_SITES.with(|c| c.get())
}

#[track_caller]
pub fn restore_current_deopt_sites_ptr(sites: *const DeoptSiteTable) {
    trace_current_deopt_sites_scope("restore", sites, std::panic::Location::caller());
    CURRENT_DEOPT_SITES.with(|c| c.set(sites));
}

#[track_caller]
pub fn clear_current_deopt_sites() {
    trace_current_deopt_sites_scope("clear", std::ptr::null(), std::panic::Location::caller());
    CURRENT_DEOPT_SITES.with(|c| c.set(std::ptr::null()));
}

pub fn take_last_deopt() -> Option<DeoptRecoveredState> {
    take_last_deopt_with_site_id().map(|(_, state)| state)
}

pub fn take_last_deopt_with_site_id() -> Option<(u32, DeoptRecoveredState)> {
    LAST_DEOPT_FRAME.with(|c| c.borrow_mut().take())
}

#[no_mangle]
pub extern "C" fn jit_helper_deopt_pending() -> i64 {
    LAST_DEOPT_FRAME.with(|c| i64::from(c.borrow().is_some()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum DirectCallCompletion {
    Number = 0,
    Exception = 1,
    Bailout = 2,
}

thread_local! {
    static DIRECT_CALL_COMPLETION: std::cell::Cell<DirectCallCompletion> =
        const { std::cell::Cell::new(DirectCallCompletion::Bailout) };
}

pub fn set_direct_call_completion(completion: DirectCallCompletion) {
    DIRECT_CALL_COMPLETION.with(|slot| slot.set(completion));
}

#[no_mangle]
pub extern "C" fn jit_direct_call_begin() {
    set_direct_call_completion(DirectCallCompletion::Number);
}

#[no_mangle]
pub extern "C" fn jit_direct_call_completion_status() -> i64 {
    DIRECT_CALL_COMPLETION.with(|slot| slot.get() as i64)
}

#[cfg(test)]
mod thunk_tests {
    use super::*;

    #[test]
    fn exact_force_request_matches_only_the_compiled_exit_coordinate() {
        let helper = DeoptSite {
            reason: DeoptReason::RuntimeHelperBailout { helper_id: 69 },
            resume_pc: 153,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        };
        let overflow = DeoptSite {
            reason: DeoptReason::IntegerOverflow { op_pc: 27 },
            resume_pc: 28,
            live_locals: Vec::new(),
            stack_depth: 1,
            stack_slots: Vec::new(),
        };
        assert!(ExactDeoptForceRequest::RuntimeHelperBailout {
            helper_id: 69,
            resume_pc: 153,
        }
        .matches(&helper));
        assert!(ExactDeoptForceRequest::IntegerOverflow {
            op_pc: 27,
            resume_pc: 28,
        }
        .matches(&overflow));
        assert!(!ExactDeoptForceRequest::RuntimeHelperBailout {
            helper_id: 69,
            resume_pc: 153,
        }
        .matches(&overflow));
        assert!(!ExactDeoptForceRequest::IntegerOverflow {
            op_pc: 27,
            resume_pc: 29,
        }
        .matches(&overflow));
    }

    #[test]
    fn exact_helper_force_consumes_only_one_matching_current_site() {
        let sites = vec![DeoptSite {
            reason: DeoptReason::RuntimeHelperBailout { helper_id: 69 },
            resume_pc: 153,
            live_locals: Vec::new(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }];
        EXACT_HELPER_DEOPT_FORCE_CONSUMED.with(|consumed| consumed.set(false));
        set_current_deopt_sites(&sites);

        let request = ExactDeoptForceRequest::RuntimeHelperBailout {
            helper_id: 69,
            resume_pc: 153,
        };
        assert!(take_exact_helper_deopt_force_request(0, request));
        assert!(
            !take_exact_helper_deopt_force_request(0, request),
            "the diagnostic request must remain one-shot"
        );

        EXACT_HELPER_DEOPT_FORCE_CONSUMED.with(|consumed| consumed.set(false));
        assert!(
            !take_exact_helper_deopt_force_request(
                0,
                ExactDeoptForceRequest::RuntimeHelperBailout {
                    helper_id: 69,
                    resume_pc: 154,
                },
            ),
            "a shifted resume coordinate must not consume the request"
        );
        clear_current_deopt_sites();
    }

    #[test]
    fn deopt_trip_populates_last_frame() {
        let sites = vec![DeoptSite {
            reason: DeoptReason::IntegerOverflow { op_pc: 8 },
            resume_pc: 10,
            live_locals: vec![DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: vec![],
        }];
        set_current_deopt_sites(&sites);
        let result = deopt_trip(0, 42, 0, 0, 0);
        assert_eq!(result, 0, "thunk returns sentinel 0");
        let (site_id, recovered) = take_last_deopt_with_site_id().expect("trip recorded");
        assert_eq!(site_id, 0);
        assert_eq!(recovered.resume_pc, 10);
        assert_eq!(recovered.local_values, vec![(0, 42)]);
        clear_current_deopt_sites();
    }

    #[test]
    fn deopt_trip_sets_fast_flag_until_dispatcher_clears_it() {
        clear_osr_deopt_flag();
        let sites = vec![DeoptSite {
            reason: DeoptReason::IntegerOverflow { op_pc: 8 },
            resume_pc: 10,
            live_locals: vec![DeoptLiveLocal {
                interp_slot: 0,
                jit_location: JitLocation::Register(0),
            }],
            stack_depth: 0,
            stack_slots: vec![],
        }];
        set_current_deopt_sites(&sites);
        let _ = deopt_trip(0, 42, 0, 0, 0);
        assert!(osr_deopt_flag_set(), "deopt trip should set the fast flag");
        let recovered = take_last_deopt().expect("trip recorded");
        assert_eq!(recovered.local_values, vec![(0, 42)]);
        assert!(
            osr_deopt_flag_set(),
            "taking the frame does not clear the dispatcher-owned flag"
        );
        clear_osr_deopt_flag();
        assert!(!osr_deopt_flag_set());
        clear_current_deopt_sites();
    }

    #[test]
    fn deopt_trip_populates_side_effect_fixed_register_payload() {
        let sites = vec![DeoptSite {
            reason: DeoptReason::SideEffectCallError { call_pc: 306 },
            resume_pc: 309,
            live_locals: vec![
                DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(1),
                },
                DeoptLiveLocal {
                    interp_slot: 5,
                    jit_location: JitLocation::Register(2),
                },
                DeoptLiveLocal {
                    interp_slot: 6,
                    jit_location: JitLocation::Register(3),
                },
            ],
            stack_depth: 0,
            stack_slots: vec![],
        }];
        set_current_deopt_sites(&sites);
        let result = deopt_trip(0, 10, 11, 15, 16);
        assert_eq!(result, 0, "thunk returns sentinel 0");
        let recovered = take_last_deopt().expect("trip recorded");
        assert!(matches!(
            recovered.reason,
            DeoptReason::SideEffectCallError { call_pc: 306 }
        ));
        assert_eq!(recovered.resume_pc, 309);
        assert_eq!(
            recovered.local_values,
            vec![(0, 10), (1, 11), (5, 15), (6, 16)]
        );
        assert!(recovered.stack_values.is_empty());
        clear_current_deopt_sites();
    }

    #[test]
    fn deopt_trip_reconstructs_register_add_payload() {
        let sites = vec![DeoptSite {
            reason: DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                call_pc: 121,
                loop_head_pc: 100,
                induction_slot: 7,
                committed_prefix_count: 0,
            },
            resume_pc: 100,
            live_locals: vec![DeoptLiveLocal {
                interp_slot: 7,
                jit_location: JitLocation::RegisterAdd { lhs: 0, rhs: 1 },
            }],
            stack_depth: 0,
            stack_slots: vec![],
        }];
        set_current_deopt_sites(&sites);
        let result = deopt_trip(0, 40, 3, 0, 0);
        assert_eq!(result, 0, "thunk returns sentinel 0");
        let recovered = take_last_deopt().expect("trip recorded");
        assert_eq!(
            recovered.reason,
            DeoptReason::CountedCallRegionSideEffectPrefixBailout {
                call_pc: 121,
                loop_head_pc: 100,
                induction_slot: 7,
                committed_prefix_count: 3,
            }
        );
        assert_eq!(recovered.resume_pc, 100);
        assert_eq!(recovered.local_values, vec![(7, 43)]);
        assert!(recovered.stack_values.is_empty());
        clear_current_deopt_sites();
    }

    #[test]
    fn deopt_trip_with_frame_base_populates_stack_slot_frame() {
        let spill = [9001_i64];
        let sites = vec![DeoptSite {
            reason: DeoptReason::BoundaryArgMismatch,
            resume_pc: 109,
            live_locals: vec![
                DeoptLiveLocal {
                    interp_slot: 11,
                    jit_location: JitLocation::Register(7),
                },
                DeoptLiveLocal {
                    interp_slot: 12,
                    jit_location: JitLocation::StackSlot(0),
                },
            ],
            stack_depth: 0,
            stack_slots: vec![],
        }];
        set_current_deopt_sites(&sites);
        let result = deopt_trip_with_frame_base(0, 0, 0, 0, 0, 0, 0, 0, 777, spill.as_ptr() as i64);
        assert_eq!(result, 0, "thunk returns sentinel 0");
        let recovered = take_last_deopt().expect("trip recorded");
        assert_eq!(recovered.resume_pc, 109);
        assert_eq!(recovered.local_values, vec![(11, 777), (12, 9001)]);
        clear_current_deopt_sites();
    }

    extern "C" fn getprop_number_nan_for_deopt_test(
        _receiver_idx: i64,
        _prop_name_idx: i64,
    ) -> f64 {
        f64::NAN
    }

    extern "C" fn getprop_number_value_for_deopt_test(
        receiver_idx: i64,
        prop_name_idx: i64,
    ) -> f64 {
        receiver_idx as f64 + prop_name_idx as f64
    }

    extern "C" fn getprop_object_zero_for_deopt_test(
        _receiver_idx: i64,
        _prop_name_idx: i64,
    ) -> i64 {
        0
    }

    extern "C" fn getprop_object_value_for_deopt_test(
        receiver_idx: i64,
        prop_name_idx: i64,
    ) -> i64 {
        (receiver_idx << 8) ^ prop_name_idx
    }

    #[test]
    fn getprop_number_with_deopt_site_turns_nan_into_site_table_deopt() {
        let spill = [321_i64];
        let sites = vec![DeoptSite {
            reason: DeoptReason::RuntimeHelperBailout {
                helper_id: RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT,
            },
            resume_pc: 249,
            live_locals: vec![DeoptLiveLocal {
                interp_slot: 12,
                jit_location: JitLocation::StackSlot(0),
            }],
            stack_depth: 0,
            stack_slots: vec![],
        }];

        set_current_deopt_sites(&sites);
        set_active_getprop_number_f64_fn(getprop_number_nan_for_deopt_test);
        let result =
            jit_getprop_number_f64_on_object_with_deopt_site(7, 3, 0, spill.as_ptr() as i64);
        assert_eq!(result, 0.0);
        let recovered = take_last_deopt().expect("site-aware getprop-number helper recorded deopt");
        assert!(matches!(
            recovered.reason,
            DeoptReason::RuntimeHelperBailout { helper_id }
                if helper_id == RUNTIME_HELPER_BAILOUT_DIRECT_OBJECT_FIELD_RMW_SEGMENT
        ));
        assert_eq!(recovered.resume_pc, 249);
        assert_eq!(recovered.local_values, vec![(12, 321)]);
        assert!(recovered.stack_values.is_empty());

        clear_active_getprop_number_f64_fn();
        clear_current_deopt_sites();
    }

    #[test]
    fn getprop_number_sentinel_nan_does_not_record_synthetic_deopt() {
        set_active_getprop_number_f64_sentinel_fn(getprop_number_nan_for_deopt_test);
        let result = jit_getprop_number_f64_on_object_sentinel(7, 3);
        assert!(result.is_nan());
        assert!(
            take_last_deopt().is_none(),
            "sentinel helper leaves exact deopt payload ownership to generated code"
        );
        clear_active_getprop_number_f64_sentinel_fn();
    }

    #[test]
    fn getprop_number_with_deopt_site_passes_through_numeric_value() {
        let sites = vec![DeoptSite {
            reason: DeoptReason::BoundaryArgMismatch,
            resume_pc: 109,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        }];

        set_current_deopt_sites(&sites);
        set_active_getprop_number_f64_fn(getprop_number_value_for_deopt_test);
        let result = jit_getprop_number_f64_on_object_with_deopt_site(7, 3, 0, 0);
        assert_eq!(result, 10.0);
        assert!(
            take_last_deopt().is_none(),
            "numeric helper result must not record a deopt"
        );

        clear_active_getprop_number_f64_fn();
        clear_current_deopt_sites();
    }

    #[test]
    fn getprop_object_with_deopt_site_turns_zero_into_site_table_deopt() {
        let spill = [654_i64];
        let sites = vec![DeoptSite {
            reason: DeoptReason::RuntimeHelperBailout { helper_id: 68 },
            resume_pc: 38,
            live_locals: vec![DeoptLiveLocal {
                interp_slot: 4,
                jit_location: JitLocation::StackSlot(0),
            }],
            stack_depth: 0,
            stack_slots: vec![],
        }];

        set_current_deopt_sites(&sites);
        set_active_getprop_object_fn(getprop_object_zero_for_deopt_test);
        let result = jit_getprop_object_on_object_with_deopt_site(7, 68, 0, spill.as_ptr() as i64);
        assert_eq!(result, 0);
        let recovered = take_last_deopt().expect("site-aware getprop-object helper recorded deopt");
        assert!(matches!(
            recovered.reason,
            DeoptReason::RuntimeHelperBailout { helper_id } if helper_id == 68
        ));
        assert_eq!(recovered.resume_pc, 38);
        assert_eq!(recovered.local_values, vec![(4, 654)]);
        assert!(recovered.stack_values.is_empty());

        clear_active_getprop_object_fn();
        clear_current_deopt_sites();
    }

    #[test]
    fn getprop_object_with_deopt_site_passes_through_object_payload() {
        let sites = vec![DeoptSite {
            reason: DeoptReason::BoundaryArgMismatch,
            resume_pc: 109,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        }];

        set_current_deopt_sites(&sites);
        set_active_getprop_object_fn(getprop_object_value_for_deopt_test);
        let result = jit_getprop_object_on_object_with_deopt_site(7, 68, 0, 0);
        assert_eq!(result, (7 << 8) ^ 68);
        assert!(
            take_last_deopt().is_none(),
            "object helper payload must not record a deopt"
        );

        clear_active_getprop_object_fn();
        clear_current_deopt_sites();
    }

    #[test]
    fn deopt_trip_with_frame_base_populates_side_effect_spill_register_payload() {
        let sites = vec![DeoptSite {
            reason: DeoptReason::SideEffectCallError { call_pc: 100 },
            resume_pc: 193,
            live_locals: vec![
                DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(1),
                },
                DeoptLiveLocal {
                    interp_slot: 5,
                    jit_location: JitLocation::Register(2),
                },
                DeoptLiveLocal {
                    interp_slot: 6,
                    jit_location: JitLocation::Register(3),
                },
                DeoptLiveLocal {
                    interp_slot: 9,
                    jit_location: JitLocation::Register(4),
                },
                DeoptLiveLocal {
                    interp_slot: 10,
                    jit_location: JitLocation::Register(5),
                },
            ],
            stack_depth: 0,
            stack_slots: vec![],
        }];
        set_current_deopt_sites(&sites);
        let result = deopt_trip_with_frame_base(0, 10, 11, 15, 16, 19, 20, 0, 0, 0);
        assert_eq!(result, 0, "thunk returns sentinel 0");
        let recovered = take_last_deopt().expect("trip recorded");
        assert!(matches!(
            recovered.reason,
            DeoptReason::SideEffectCallError { call_pc: 100 }
        ));
        assert_eq!(recovered.resume_pc, 193);
        assert_eq!(
            recovered.local_values,
            vec![(0, 10), (1, 11), (5, 15), (6, 16), (9, 19), (10, 20)]
        );
        assert!(recovered.stack_values.is_empty());
        clear_current_deopt_sites();
    }

    #[test]
    fn deopt_trip_without_table_no_panic() {
        clear_current_deopt_sites();

        let result = deopt_trip(0, 0, 0, 0, 0);
        assert_eq!(result, 0);

        assert!(take_last_deopt().is_none());
    }

    #[test]
    fn last_deopt_clears_after_take() {
        let sites = vec![DeoptSite {
            reason: DeoptReason::BoundaryArgMismatch,
            resume_pc: 0,
            live_locals: vec![],
            stack_depth: 0,
            stack_slots: vec![],
        }];
        set_current_deopt_sites(&sites);
        deopt_trip(0, 0, 0, 0, 0);
        assert!(take_last_deopt().is_some());
        assert!(take_last_deopt().is_none(), "second take returns None");
        clear_current_deopt_sites();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn method0_numret_stable_entry_cell_test_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
        LOCK.get_or_init(|| std::sync::Mutex::new(()))
            .lock()
            .expect("method0 stable entry cell test lock poisoned")
    }

    #[test]
    fn value_writeback_context_replaces_and_restores_nested_entry_state() {
        clear_current_value_writeback_cells();
        clear_current_value_writeback_owner_id();

        let outer = replace_current_value_writeback_cells(&[(0, 101)]);
        assert!(outer.is_empty());
        assert_eq!(current_value_writeback_cell_ptr(0), Some(101));
        assert_eq!(replace_current_value_writeback_owner_id(Some(11)), None);

        let caller_cells = replace_current_value_writeback_cells(&[(0, 202), (1, 303)]);
        let caller_owner = replace_current_value_writeback_owner_id(Some(22));
        assert_eq!(current_value_writeback_cell_ptr(0), Some(202));
        assert_eq!(current_value_writeback_cell_ptr(1), Some(303));
        assert_eq!(current_value_writeback_owner_id(), Some(22));

        restore_current_value_writeback_cells(caller_cells);
        let _ = replace_current_value_writeback_owner_id(caller_owner);
        assert_eq!(current_value_writeback_cell_ptr(0), Some(101));
        assert_eq!(current_value_writeback_cell_ptr(1), None);
        assert_eq!(current_value_writeback_owner_id(), Some(11));

        restore_current_value_writeback_cells(outer);
        clear_current_value_writeback_owner_id();
        assert_eq!(current_value_writeback_cell_ptr(0), None);
        assert_eq!(current_value_writeback_owner_id(), None);
    }

    fn site_with_locals(
        reason: DeoptReason,
        resume_pc: u32,
        locals: Vec<(u16, JitLocation)>,
    ) -> DeoptSite {
        DeoptSite {
            reason,
            resume_pc,
            live_locals: locals
                .into_iter()
                .map(|(slot, loc)| DeoptLiveLocal {
                    interp_slot: slot,
                    jit_location: loc,
                })
                .collect(),
            stack_depth: 0,
            stack_slots: Vec::new(),
        }
    }

    #[test]
    fn exact_integer_overflow_force_request_requires_two_u32_coordinates() {
        assert_eq!(
            exact_integer_overflow_deopt_force_request(Some("23@24")),
            Some((23, 24))
        );
        assert_eq!(
            exact_integer_overflow_deopt_force_request(Some(" 68@69 ")),
            Some((68, 69))
        );
        assert_eq!(exact_integer_overflow_deopt_force_request(None), None);
        assert_eq!(exact_integer_overflow_deopt_force_request(Some("23")), None);
        assert_eq!(
            exact_integer_overflow_deopt_force_request(Some("x@24")),
            None
        );
        assert_eq!(
            exact_integer_overflow_deopt_force_request(Some("23@24@25")),
            None
        );
    }

    #[test]
    fn exact_integer_overflow_force_arms_only_its_matching_coordinate() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        let key = "CRUFT_LEJIT_FORCE_EXACT_INTEGER_OVERFLOW_DEOPT";
        let saved = std::env::var(key).ok();
        std::env::remove_var(key);
        JIT_FORCE_EXACT_INTEGER_OVERFLOW_DEOPT.store(0, std::sync::atomic::Ordering::Relaxed);

        assert!(!arm_exact_integer_overflow_deopt_force(23, 24));
        assert_eq!(
            JIT_FORCE_EXACT_INTEGER_OVERFLOW_DEOPT.load(std::sync::atomic::Ordering::Relaxed),
            0
        );

        std::env::set_var(key, "23@24");
        assert!(!arm_exact_integer_overflow_deopt_force(68, 69));
        assert_eq!(
            JIT_FORCE_EXACT_INTEGER_OVERFLOW_DEOPT.load(std::sync::atomic::Ordering::Relaxed),
            0
        );
        assert!(arm_exact_integer_overflow_deopt_force(23, 24));
        assert_eq!(
            JIT_FORCE_EXACT_INTEGER_OVERFLOW_DEOPT.load(std::sync::atomic::Ordering::Relaxed),
            1
        );

        JIT_FORCE_EXACT_INTEGER_OVERFLOW_DEOPT.store(0, std::sync::atomic::Ordering::Relaxed);
        match saved {
            Some(value) => std::env::set_var(key, value),
            None => std::env::remove_var(key),
        }
    }

    #[test]
    fn empty_site_reconstructs_to_empty_state() {
        let site = site_with_locals(DeoptReason::IntegerOverflow { op_pc: 42 }, 16, vec![]);
        let frame = DeoptCallFrame {
            site_id: 0,
            regs: [0; 8],
            frame_base: 0,
        };
        let r = reconstruct_state(&[site], &frame).expect("site found");
        assert_eq!(r.reason, DeoptReason::IntegerOverflow { op_pc: 42 });
        assert_eq!(r.resume_pc, 16);
        assert!(r.local_values.is_empty());
        assert!(r.stack_values.is_empty());
    }

    #[test]
    fn register_locations_reconstruct() {
        let site = site_with_locals(
            DeoptReason::BoundaryArgMismatch,
            0,
            vec![
                (0, JitLocation::Register(0)),
                (1, JitLocation::Register(2)),
                (2, JitLocation::Constant(99)),
            ],
        );
        let frame = DeoptCallFrame {
            site_id: 0,
            regs: [100, 0, 200, 0, 0, 0, 0, 0],
            frame_base: 0,
        };
        let r = reconstruct_state(&[site], &frame).expect("site found");
        assert_eq!(r.local_values, vec![(0, 100), (1, 200), (2, 99)]);
    }

    #[test]
    fn missing_site_id_returns_none() {
        let frame = DeoptCallFrame {
            site_id: 5,
            regs: [0; 8],
            frame_base: 0,
        };
        let r = reconstruct_state(&[], &frame);
        assert!(r.is_none());
    }

    #[test]
    fn thunk_routes_to_reconstructor() {
        let site = site_with_locals(
            DeoptReason::ICShapeMismatch { ic_id: 7 },
            128,
            vec![(0, JitLocation::Register(0))],
        );
        let frame = DeoptCallFrame {
            site_id: 0,
            regs: [42, 0, 0, 0, 0, 0, 0, 0],
            frame_base: 0,
        };
        let r = jit_deopt_thunk(&[site], frame).expect("thunk recovered");
        assert_eq!(r.reason, DeoptReason::ICShapeMismatch { ic_id: 7 });
        assert_eq!(r.resume_pc, 128);
        assert_eq!(r.local_values, vec![(0, 42)]);
    }

    #[test]
    fn method0_numret_stable_entry_cell_push_lookup_and_clear() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        method0_numret_stable_entry_cell_clear();

        assert_eq!(method0_numret_stable_entry_cell_len(), 0);
        assert_eq!(jit_method0_numret_stable_entry_cell_lookup(100, 71), 0);
        assert_eq!(
            method0_numret_stable_entry_cell_push(100, 71, 0x1234),
            Some(0)
        );
        assert_eq!(method0_numret_stable_entry_cell_len(), 1);
        assert_eq!(
            method0_numret_stable_entry_cell_entry_for_test(0),
            Some((100, 71, 0x1234))
        );
        assert_eq!(
            method0_numret_stable_entry_cell_lookup(100, 71),
            Some(0x1234)
        );
        assert_eq!(jit_method0_numret_stable_entry_cell_lookup(100, 71), 0x1234);
        assert_eq!(jit_method0_numret_stable_entry_cell_lookup(100, 72), 0);
        assert_eq!(jit_method0_numret_stable_entry_cell_lookup(101, 71), 0);
        assert_eq!(jit_method0_numret_stable_entry_cell_lookup(0, 71), 0);
        assert_eq!(jit_method0_numret_stable_entry_cell_lookup(100, -1), 0);

        method0_numret_stable_entry_cell_clear();
        assert_eq!(method0_numret_stable_entry_cell_len(), 0);
        assert_eq!(method0_numret_stable_entry_cell_entry_for_test(0), None);
        assert_eq!(jit_method0_numret_stable_entry_cell_lookup(100, 71), 0);
    }

    #[test]
    fn method0_numret_stable_entry_cell_exposes_generated_read_bases() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        method0_numret_stable_entry_cell_clear();
        method0_numret_stable_entry_cell_push(200, 71, 0x5678).expect("entry cell should publish");

        assert_ne!(method0_numret_stable_entry_cell_receiver_base_addr(), 0);
        assert_ne!(method0_numret_stable_entry_cell_prop_base_addr(), 0);
        assert_ne!(method0_numret_stable_entry_cell_ptr_base_addr(), 0);
        assert_ne!(method0_numret_stable_entry_cell_len_addr(), 0);
        assert_eq!(
            method0_numret_stable_entry_cell_lookup(200, 71),
            Some(0x5678)
        );

        method0_numret_stable_entry_cell_clear();
    }

    #[test]
    fn method1_void_stable_entry_cell_push_lookup_update_and_clear() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        method1_void_stable_entry_cell_clear();

        assert_eq!(method1_void_stable_entry_cell_len(), 0);
        assert_eq!(jit_method1_void_stable_entry_cell_lookup(100, 74), 0);
        assert_eq!(
            method1_void_stable_entry_cell_push(100, 74, 0x1234),
            Some(0)
        );
        assert_eq!(method1_void_stable_entry_cell_len(), 1);
        assert_eq!(
            method1_void_stable_entry_cell_entry_for_test(0),
            Some((100, 74, 0x1234))
        );
        assert_eq!(method1_void_stable_entry_cell_lookup(100, 74), Some(0x1234));
        assert_eq!(jit_method1_void_stable_entry_cell_lookup(100, 74), 0x1234);
        assert_eq!(
            method1_void_stable_entry_cell_push(100, 74, 0x5678),
            Some(0)
        );
        assert_eq!(method1_void_stable_entry_cell_len(), 1);
        assert_eq!(method1_void_stable_entry_cell_lookup(100, 74), Some(0x5678));
        assert_eq!(method1_void_stable_entry_cell_lookup(101, 74), None);
        assert_eq!(method1_void_stable_entry_cell_lookup(100, 75), None);
        assert_eq!(jit_method1_void_stable_entry_cell_lookup(0, 74), 0);

        method1_void_stable_entry_cell_clear();
        assert_eq!(method1_void_stable_entry_cell_len(), 0);
        assert_eq!(method1_void_stable_entry_cell_entry_for_test(0), None);
    }

    #[test]
    fn getprop_string_value_cell_push_lookup_update_and_clear() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        getprop_string_value_cell_clear();

        assert_eq!(getprop_string_value_cell_len(), 0);
        assert_eq!(jit_getprop_string_value_cell_lookup(100, 66), 0);
        assert_eq!(
            getprop_string_value_cell_push(0xAAAA, 100, 66, 0x1234),
            Some(0)
        );
        assert_eq!(getprop_string_value_cell_len(), 1);
        assert_eq!(
            getprop_string_value_cell_entry_for_test(0),
            Some((0xAAAA, 100, 66, 0x1234))
        );
        assert_eq!(
            getprop_string_value_cell_lookup(0xAAAA, 100, 66),
            Some(0x1234)
        );
        assert_eq!(getprop_string_value_cell_lookup(0xBBBB, 100, 66), None);
        assert_eq!(
            getprop_string_value_cell_push(0xAAAA, 100, 66, 0x5678),
            Some(0)
        );
        assert_eq!(getprop_string_value_cell_len(), 1);
        assert_eq!(
            getprop_string_value_cell_lookup(0xAAAA, 100, 66),
            Some(0x5678)
        );
        assert_eq!(getprop_string_value_cell_lookup(0xAAAA, 100, 67), None);
        assert_eq!(getprop_string_value_cell_lookup(0xAAAA, 101, 66), None);
        assert_eq!(getprop_string_value_cell_lookup(0, 100, 66), None);

        getprop_string_value_cell_clear();
        assert_eq!(getprop_string_value_cell_len(), 0);
        assert_eq!(getprop_string_value_cell_entry_for_test(0), None);
    }

    #[test]
    fn getprop_plain_value_cell_push_lookup_update_and_clear() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        getprop_plain_value_cell_clear();

        assert_eq!(getprop_plain_value_cell_len(), 0);
        assert_eq!(
            getprop_plain_value_cell_push(0xAAAA, 100, 66, 0x1234),
            Some(0)
        );
        assert_eq!(getprop_plain_value_cell_len(), 1);
        assert_eq!(
            getprop_plain_value_cell_entry_for_test(0),
            Some((0xAAAA, 100, 66, 0x1234))
        );
        assert_eq!(
            getprop_plain_value_cell_lookup(0xAAAA, 100, 66),
            Some(0x1234)
        );
        assert_eq!(getprop_plain_value_cell_lookup(0xBBBB, 100, 66), None);
        assert_eq!(
            getprop_plain_value_cell_push(0xAAAA, 100, 66, 0x5678),
            Some(0)
        );
        assert_eq!(getprop_plain_value_cell_len(), 1);
        assert_eq!(
            getprop_plain_value_cell_lookup(0xAAAA, 100, 66),
            Some(0x5678)
        );
        assert_eq!(getprop_plain_value_cell_lookup(0xAAAA, 100, 67), None);
        assert_eq!(getprop_plain_value_cell_lookup(0xAAAA, 101, 66), None);
        assert_eq!(getprop_plain_value_cell_lookup(0, 100, 66), None);

        getprop_plain_value_cell_clear();
        assert_eq!(getprop_plain_value_cell_len(), 0);
        assert_eq!(getprop_plain_value_cell_entry_for_test(0), None);
    }

    #[test]
    fn getprop_string_payload_cell_push_lookup_update_and_clear() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        getprop_string_payload_cell_clear();
        set_current_proto(0xAAAA);

        assert_eq!(getprop_string_payload_cell_len(), 0);
        assert_eq!(jit_getprop_string_payload_cell_lookup(100, 66), 0);
        assert_eq!(
            getprop_string_payload_cell_push(0xAAAA, 100, 66, 0x1234),
            Some(0)
        );
        assert_eq!(getprop_string_payload_cell_len(), 1);
        assert_eq!(jit_getprop_string_payload_cell_lookup(100, 66), 0x1234);
        assert_eq!(
            getprop_string_payload_cell_entry_for_test(0),
            Some((0xAAAA, 100, 66, 0x1234))
        );

        set_current_proto(0xBBBB);
        assert_eq!(jit_getprop_string_payload_cell_lookup(100, 66), 0);
        set_current_proto(0xAAAA);
        assert_eq!(
            getprop_string_payload_cell_push(0xAAAA, 100, 66, 0x5678),
            Some(0)
        );
        assert_eq!(getprop_string_payload_cell_len(), 1);
        assert_eq!(jit_getprop_string_payload_cell_lookup(100, 66), 0x5678);
        assert_eq!(getprop_string_payload_cell_lookup(0xAAAA, 100, 67), None);
        assert_eq!(getprop_string_payload_cell_lookup(0xAAAA, 101, 66), None);
        assert_eq!(getprop_string_payload_cell_lookup(0, 100, 66), None);

        set_current_proto(0);
        getprop_string_payload_cell_clear();
        assert_eq!(getprop_string_payload_cell_len(), 0);
        assert_eq!(getprop_string_payload_cell_entry_for_test(0), None);
    }

    #[test]
    fn getprop_string_boolean_cell_push_lookup_update_and_clear() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        getprop_string_boolean_cell_clear();
        set_current_proto(0xAAAA);

        assert_eq!(getprop_string_boolean_cell_len(), 0);
        assert_eq!(jit_getprop_string_boolean_cell_lookup(100, 66), 0);
        assert_eq!(
            getprop_string_boolean_cell_push(0xAAAA, 100, 66, false),
            Some(0)
        );
        assert_eq!(getprop_string_boolean_cell_len(), 1);
        assert_eq!(jit_getprop_string_boolean_cell_lookup(100, 66), 1);
        assert_eq!(
            getprop_string_boolean_cell_entry_for_test(0),
            Some((0xAAAA, 100, 66, false))
        );

        set_current_proto(0xBBBB);
        assert_eq!(jit_getprop_string_boolean_cell_lookup(100, 66), 0);
        set_current_proto(0xAAAA);
        assert_eq!(
            getprop_string_boolean_cell_push(0xAAAA, 100, 66, true),
            Some(0)
        );
        assert_eq!(getprop_string_boolean_cell_len(), 1);
        assert_eq!(jit_getprop_string_boolean_cell_lookup(100, 66), 2);
        assert_eq!(
            getprop_string_boolean_cell_entry_for_test(0),
            Some((0xAAAA, 100, 66, true))
        );
        assert_eq!(getprop_string_boolean_cell_lookup(0xAAAA, 100, 67), None);
        assert_eq!(getprop_string_boolean_cell_lookup(0xAAAA, 101, 66), None);
        assert_eq!(getprop_string_boolean_cell_lookup(0, 100, 66), None);

        set_current_proto(0);
        getprop_string_boolean_cell_clear();
        assert_eq!(getprop_string_boolean_cell_len(), 0);
        assert_eq!(getprop_string_boolean_cell_entry_for_test(0), None);
    }

    #[test]
    fn getprop_object_payload_cell_push_lookup_update_and_clear() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        getprop_object_payload_cell_clear();
        set_current_proto(0xAAAA);
        set_active_getprop_object_payload_cell_validate_fn(
            test_getprop_object_payload_cell_always_valid,
        );

        assert_eq!(getprop_object_payload_cell_len(), 0);
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 69), 0);
        assert_eq!(
            getprop_object_payload_cell_push(0xAAAA, 100, 69, 4145),
            Some(0)
        );
        assert_eq!(getprop_object_payload_cell_len(), 1);
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 69), 4145);
        assert_eq!(getprop_object_payload_cell_last_index_for_test(), Some(0));
        assert_eq!(
            getprop_object_payload_cell_entry_for_test(0),
            Some((0xAAAA, 100, 69, 4145, 0))
        );

        set_current_proto(0xBBBB);
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 69), 0);
        set_current_proto(0xAAAA);
        assert_eq!(
            getprop_object_payload_cell_push(0xAAAA, 100, 69, 5000),
            Some(0)
        );
        assert_eq!(getprop_object_payload_cell_len(), 1);
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 69), 5000);
        assert_eq!(
            getprop_object_payload_cell_entry_for_test(0),
            Some((0xAAAA, 100, 69, 5000, 0))
        );
        assert_eq!(getprop_object_payload_cell_lookup(0xAAAA, 100, 70), None);
        assert_eq!(getprop_object_payload_cell_lookup(0xAAAA, 101, 69), None);
        assert_eq!(getprop_object_payload_cell_lookup(0, 100, 69), None);

        set_current_proto(0);
        clear_active_getprop_object_payload_cell_validate_fn();
        getprop_object_payload_cell_clear();
        assert_eq!(getprop_object_payload_cell_len(), 0);
        assert_eq!(getprop_object_payload_cell_entry_for_test(0), None);
        assert_eq!(getprop_object_payload_cell_last_index_for_test(), None);
    }

    #[test]
    fn getprop_object_payload_cell_last_index_tracks_repeated_hot_lookup() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        getprop_object_payload_cell_clear();
        set_current_proto(0xAAAA);
        set_active_getprop_object_payload_cell_validate_fn(
            test_getprop_object_payload_cell_always_valid,
        );

        assert_eq!(
            getprop_object_payload_cell_push(0xAAAA, 100, 66, 4100),
            Some(0)
        );
        assert_eq!(
            getprop_object_payload_cell_push(0xAAAA, 200, 69, 4200),
            Some(1)
        );
        assert_eq!(getprop_object_payload_cell_last_index_for_test(), Some(1));

        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 66), 4100);
        assert_eq!(getprop_object_payload_cell_last_index_for_test(), Some(0));
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 66), 4100);
        assert_eq!(getprop_object_payload_cell_last_index_for_test(), Some(0));

        clear_active_getprop_object_payload_cell_validate_fn();
        set_current_proto(0);
        getprop_object_payload_cell_clear();
    }

    #[test]
    fn getprop_object_payload_cell_last_index_lookup_refuses_scan_fallback() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        getprop_object_payload_cell_clear();
        set_current_proto(0xAAAA);
        set_active_getprop_object_payload_cell_validate_fn(
            test_getprop_object_payload_cell_always_valid,
        );
        assert_eq!(
            getprop_object_payload_cell_push(0xAAAA, 100, 66, 4100),
            Some(0)
        );
        assert_eq!(
            getprop_object_payload_cell_push(0xAAAA, 200, 69, 4200),
            Some(1)
        );
        assert_eq!(getprop_object_payload_cell_last_index_for_test(), Some(1));

        assert_eq!(
            getprop_object_payload_cell_last_index_lookup(0xAAAA, 200, 69),
            Some(4200)
        );
        assert_eq!(
            jit_getprop_object_payload_cell_last_index_lookup(200, 69),
            4200
        );
        assert_eq!(
            getprop_object_payload_cell_last_index_lookup(0xAAAA, 100, 66),
            None,
            "last-index carrier must not scan older matching rows"
        );
        assert_eq!(getprop_object_payload_cell_last_index_for_test(), Some(1));
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 66), 4100);
        assert_eq!(
            getprop_object_payload_cell_last_index_for_test(),
            Some(0),
            "full lookup remains responsible for scan fallback and cache update"
        );

        clear_active_getprop_object_payload_cell_validate_fn();
        set_current_proto(0);
        getprop_object_payload_cell_clear();
    }

    #[test]
    fn getprop_object_payload_cell_helper_boundary_census_counts_exact_helper_kinds() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        residual_helper_frequency_clear_for_test();
        residual_helper_frequency_set_force_for_test(true);
        getprop_object_payload_cell_clear();
        set_current_proto(0xAAAA);
        set_active_getprop_object_payload_cell_validate_fn(
            test_getprop_object_payload_cell_always_valid,
        );
        assert_eq!(
            getprop_object_payload_cell_push(0xAAAA, 100, 66, 4100),
            Some(0)
        );

        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 66), 4100);
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 66), 4100);
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 66), 4100);
        assert_eq!(
            residual_helper_frequency_count_for_test("getprop-object-payload-cell", 66),
            3
        );
        assert_eq!(
            residual_helper_frequency_count_for_test("getprop-object-deopt", 66),
            0
        );

        assert_ne!(
            jit_getprop_object_on_object_with_deopt_site(7, 66, 10, 0),
            0
        );
        assert_ne!(
            jit_getprop_object_on_object_with_deopt_site(7, 66, 10, 0),
            0
        );
        assert_eq!(
            residual_helper_frequency_count_for_test("getprop-object-deopt", 66),
            2
        );
        assert_eq!(
            residual_helper_frequency_count_for_test("getprop-object-payload", 66),
            2
        );

        clear_active_getprop_object_payload_cell_validate_fn();
        residual_helper_frequency_set_force_for_test(false);
        set_current_proto(0);
        getprop_object_payload_cell_clear();
        residual_helper_frequency_clear_for_test();
    }

    #[test]
    fn getprop_object_payload_cell_last_index_execution_census_separates_helper_kinds() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        residual_helper_frequency_clear_for_test();
        residual_helper_frequency_set_force_for_test(true);
        getprop_object_payload_cell_clear();
        set_current_proto(0xAAAA);
        set_active_getprop_object_payload_cell_validate_fn(
            test_getprop_object_payload_cell_always_valid,
        );
        assert_eq!(
            getprop_object_payload_cell_push(0xAAAA, 100, 66, 4100),
            Some(0)
        );
        assert_eq!(
            getprop_object_payload_cell_push(0xAAAA, 200, 69, 4200),
            Some(1)
        );

        assert_eq!(
            jit_getprop_object_payload_cell_last_index_lookup(200, 69),
            4200
        );
        assert_eq!(
            jit_getprop_object_payload_cell_last_index_lookup(100, 66),
            0
        );
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 66), 4100);
        assert_eq!(
            jit_getprop_object_payload_cell_last_index_lookup(100, 66),
            4100
        );
        assert_eq!(
            residual_helper_frequency_count_for_test("getprop-object-payload-cell-last-index", 66),
            2
        );
        assert_eq!(
            residual_helper_frequency_count_for_test("getprop-object-payload-cell-last-index", 69),
            1
        );
        assert_eq!(
            residual_helper_frequency_count_for_test("getprop-object-payload-cell", 66),
            1
        );

        clear_active_getprop_object_payload_cell_validate_fn();
        residual_helper_frequency_set_force_for_test(false);
        set_current_proto(0);
        getprop_object_payload_cell_clear();
        residual_helper_frequency_clear_for_test();
    }

    #[test]
    fn getprop_object_payload_cell_direct_inline_candidate_routes_to_last_index_carrier() {
        let candidate = getprop_object_payload_cell_direct_inline_candidate();
        assert!(candidate.last_index_fast_path_available);
        assert!(candidate.requires_current_proto_tls);
        assert!(candidate.requires_runtime_validation_callback);
        assert!(candidate.requires_scan_fallback);
        assert_eq!(candidate.atomic_table_rows, GETPROP_OBJECT_PAYLOAD_CELL_MAX);
        assert!(!candidate.direct_inline_admitted);
        assert_eq!(
            candidate.first_missing,
            "generated-last-index-fast-path-carrier-before-full-helper-inline"
        );
        assert_eq!(
            candidate.next_pipeline,
            "P-LEJIT-V8-WEBTOOLING-PRETTIER-PAYLOAD-CELL-LAST-INDEX-GENERATED-FAST-PATH-CARRIER-2026-10-08"
        );
    }

    extern "C" fn test_getprop_object_payload_cell_valid(
        receiver_idx: i64,
        prop_idx: i64,
        object_idx: i64,
        _holder_idx: i64,
    ) -> i64 {
        if receiver_idx == 100 && prop_idx == 69 && object_idx == 5000 {
            0
        } else {
            1
        }
    }

    extern "C" fn test_getprop_object_payload_cell_always_valid(
        _receiver_idx: i64,
        _prop_idx: i64,
        _object_idx: i64,
        _holder_idx: i64,
    ) -> i64 {
        1
    }

    extern "C" fn test_getprop_object_payload_cell_holder_valid(
        receiver_idx: i64,
        prop_idx: i64,
        object_idx: i64,
        holder_idx: i64,
    ) -> i64 {
        if receiver_idx == 100 && prop_idx == 69 && object_idx == 4145 && holder_idx == 100 {
            1
        } else {
            0
        }
    }

    #[test]
    fn getprop_object_payload_cell_lookup_requires_runtime_validation() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        getprop_object_payload_cell_clear();
        set_current_proto(0xAAAA);
        clear_active_getprop_object_payload_cell_validate_fn();

        assert_eq!(
            getprop_object_payload_cell_push(0xAAAA, 100, 69, 4145),
            Some(0)
        );
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 69), 0);

        set_active_getprop_object_payload_cell_validate_fn(test_getprop_object_payload_cell_valid);
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 69), 4145);
        assert_eq!(
            getprop_object_payload_cell_push(0xAAAA, 100, 69, 5000),
            Some(0)
        );
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 69), 0);

        clear_active_getprop_object_payload_cell_validate_fn();
        set_current_proto(0);
        getprop_object_payload_cell_clear();
    }

    #[test]
    fn getprop_object_payload_cell_lookup_passes_holder_to_validator() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        getprop_object_payload_cell_clear();
        set_current_proto(0xAAAA);
        set_active_getprop_object_payload_cell_validate_fn(
            test_getprop_object_payload_cell_holder_valid,
        );

        assert_eq!(
            getprop_object_payload_cell_push_with_holder(0xAAAA, 100, 69, 4145, 100),
            Some(0)
        );
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 69), 4145);
        assert_eq!(
            getprop_object_payload_cell_entry_for_test(0),
            Some((0xAAAA, 100, 69, 4145, 100))
        );

        assert_eq!(
            getprop_object_payload_cell_push_with_holder(0xAAAA, 100, 69, 4145, 200),
            Some(0)
        );
        assert_eq!(jit_getprop_object_payload_cell_lookup(100, 69), 0);

        clear_active_getprop_object_payload_cell_validate_fn();
        set_current_proto(0);
        getprop_object_payload_cell_clear();
    }

    #[test]
    fn getprop_truthy_boolean_cell_push_lookup_update_and_clear() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        getprop_truthy_boolean_cell_clear();
        set_current_proto(0xAAAA);

        assert_eq!(getprop_truthy_boolean_cell_len(), 0);
        assert!(jit_getprop_truthy_boolean_cell_lookup(4145, 70).is_nan());
        assert_eq!(
            getprop_truthy_boolean_cell_push(0xAAAA, 4145, 70, true),
            Some(0)
        );
        assert_eq!(getprop_truthy_boolean_cell_len(), 1);
        assert_eq!(jit_getprop_truthy_boolean_cell_lookup(4145, 70), 1.0);
        assert_eq!(
            getprop_truthy_boolean_cell_entry_for_test(0),
            Some((0xAAAA, 4145, 70, true))
        );

        set_current_proto(0xBBBB);
        assert!(jit_getprop_truthy_boolean_cell_lookup(4145, 70).is_nan());
        set_current_proto(0xAAAA);
        assert_eq!(
            getprop_truthy_boolean_cell_push(0xAAAA, 4145, 70, false),
            Some(0)
        );
        assert_eq!(getprop_truthy_boolean_cell_len(), 1);
        assert_eq!(jit_getprop_truthy_boolean_cell_lookup(4145, 70), 0.0);
        assert_eq!(
            getprop_truthy_boolean_cell_entry_for_test(0),
            Some((0xAAAA, 4145, 70, false))
        );
        assert_eq!(getprop_truthy_boolean_cell_lookup(0xAAAA, 4145, 71), None);
        assert_eq!(getprop_truthy_boolean_cell_lookup(0xAAAA, 4146, 70), None);
        assert_eq!(getprop_truthy_boolean_cell_lookup(0, 4145, 70), None);

        set_current_proto(0);
        getprop_truthy_boolean_cell_clear();
        assert_eq!(getprop_truthy_boolean_cell_len(), 0);
        assert_eq!(getprop_truthy_boolean_cell_entry_for_test(0), None);
    }

    #[test]
    fn getprop_truthy_boolean_cell_receiver_invalidation_is_targeted() {
        let _guard = method0_numret_stable_entry_cell_test_lock();
        getprop_truthy_boolean_cell_clear();
        set_current_proto(0xAAAA);

        assert_eq!(
            getprop_truthy_boolean_cell_push(0xAAAA, 4145, 70, true),
            Some(0)
        );
        assert_eq!(
            getprop_truthy_boolean_cell_push(0xAAAA, 4146, 70, false),
            Some(1)
        );
        getprop_truthy_boolean_cell_invalidate_receiver(4145);

        assert!(jit_getprop_truthy_boolean_cell_lookup(4145, 70).is_nan());
        assert_eq!(jit_getprop_truthy_boolean_cell_lookup(4146, 70), 0.0);

        set_current_proto(0);
        getprop_truthy_boolean_cell_clear();
    }

    #[test]
    fn site135_hole_prototype_miss_reason_round_trips() {
        let site = DeoptSite {
            reason: DeoptReason::Site135HolePrototypeMiss { read_pc: 135 },
            resume_pc: 135,
            live_locals: vec![
                DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(1),
                },
            ],
            stack_depth: 2,
            stack_slots: vec![
                DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(2),
                },
                DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Constant(17),
                },
            ],
        };
        let frame = DeoptCallFrame {
            site_id: 0,
            regs: [44, 17, 9, 0, 0, 0, 0, 0],
            frame_base: 0,
        };
        let r = reconstruct_state(&[site], &frame).expect("site found");
        assert_eq!(
            r.reason,
            DeoptReason::Site135HolePrototypeMiss { read_pc: 135 }
        );
        assert_eq!(r.resume_pc, 135);
        assert_eq!(r.local_values, vec![(0, 44), (1, 17)]);
        assert_eq!(r.stack_values, vec![(0, 9), (1, 17)]);
    }

    #[test]
    fn stack_slot_locations_reconstruct() {
        let site = DeoptSite {
            reason: DeoptReason::IntegerOverflow { op_pc: 10 },
            resume_pc: 12,
            live_locals: vec![],
            stack_depth: 2,
            stack_slots: vec![
                DeoptLiveLocal {
                    interp_slot: 0,
                    jit_location: JitLocation::Register(0),
                },
                DeoptLiveLocal {
                    interp_slot: 1,
                    jit_location: JitLocation::Register(1),
                },
            ],
        };
        let frame = DeoptCallFrame {
            site_id: 0,
            regs: [7, 11, 0, 0, 0, 0, 0, 0],
            frame_base: 0,
        };
        let r = reconstruct_state(&[site], &frame).expect("site found");
        assert_eq!(r.stack_values, vec![(0, 7), (1, 11)]);
    }

    #[test]
    fn stack_slot_frame_base_locations_reconstruct() {
        let spill = [701_i64, 809_i64];
        let site = site_with_locals(
            DeoptReason::BoundaryArgMismatch,
            109,
            vec![
                (11, JitLocation::Register(7)),
                (12, JitLocation::StackSlot(0)),
                (13, JitLocation::StackSlot(8)),
            ],
        );
        let frame = DeoptCallFrame {
            site_id: 0,
            regs: [0, 0, 0, 0, 0, 0, 0, 611],
            frame_base: spill.as_ptr() as i64,
        };
        let r = reconstruct_state(&[site], &frame).expect("site found");
        assert_eq!(r.local_values, vec![(11, 611), (12, 701), (13, 809)]);
    }

    #[test]
    fn stack_slot_without_frame_base_reconstructs_zero() {
        let site = site_with_locals(
            DeoptReason::BoundaryArgMismatch,
            109,
            vec![(12, JitLocation::StackSlot(0))],
        );
        let frame = DeoptCallFrame {
            site_id: 0,
            regs: [0; DEOPT_CALL_FRAME_REGISTER_CAPACITY],
            frame_base: 0,
        };
        let r = reconstruct_state(&[site], &frame).expect("site found");
        assert_eq!(r.local_values, vec![(12, 0)]);
    }

    #[test]
    fn outcome_enum_discriminates() {
        let returned = JitCallOutcome::Returned(42);
        let deopted = JitCallOutcome::Deopted(3);
        match returned {
            JitCallOutcome::Returned(v) => assert_eq!(v, 42),
            _ => panic!("wrong variant"),
        }
        match deopted {
            JitCallOutcome::Deopted(id) => assert_eq!(id, 3),
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn direct2_obj_obj_predicate_bridge_defaults_to_deopt_sentinel() {
        clear_active_call_direct2_obj_obj_predicate_fn();
        assert_eq!(jit_call_direct2_obj_obj_predicate(1, 2, 3), -1);
    }

    static STATUS_SETPROP_HIT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
    static STATUS_SETINDEX_HIT: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

    extern "C" fn test_status_setprop(receiver: i64, prop: i64, value: f64) {
        let encoded = receiver + prop + value as i64;
        STATUS_SETPROP_HIT.store(encoded, std::sync::atomic::Ordering::SeqCst);
    }

    extern "C" fn test_status_setprop_records_deopt(receiver: i64, prop: i64, value: f64) {
        test_status_setprop(receiver, prop, value);
        LAST_DEOPT_FRAME.with(|c| {
            *c.borrow_mut() = Some((
                0,
                DeoptRecoveredState {
                    reason: DeoptReason::RuntimeHelperBailout {
                        helper_id: prop as u32,
                    },
                    resume_pc: prop as u32,
                    local_values: vec![],
                    stack_values: vec![],
                },
            ));
        });
    }

    extern "C" fn test_fresh_status_setprop(receiver: i64, prop: i64, value: f64) -> i64 {
        test_status_setprop(receiver, prop, value);
        JIT_SETPROP_STATUS_OK
    }

    extern "C" fn test_fresh_status_setprop_miss(receiver: i64, prop: i64, value: f64) -> i64 {
        test_status_setprop(receiver, prop, value);
        JIT_SETPROP_STATUS_MISS
    }

    extern "C" fn test_fresh_string_status_setprop(receiver: i64, prop: i64, value: f64) -> i64 {
        test_status_setprop(receiver, prop, value);
        JIT_SETPROP_STATUS_OK
    }

    #[test]
    fn setprop_status_helper_delegates_and_returns_ok() {
        clear_active_setprop_fn();
        assert_eq!(
            jit_setprop_on_object_status(11, 13, 17.0),
            JIT_SETPROP_STATUS_OK
        );

        STATUS_SETPROP_HIT.store(0, std::sync::atomic::Ordering::SeqCst);
        set_active_setprop_fn(test_status_setprop);
        assert_eq!(
            jit_setprop_on_object_status(11, 13, 17.0),
            JIT_SETPROP_STATUS_OK
        );
        assert_eq!(
            STATUS_SETPROP_HIT.load(std::sync::atomic::Ordering::SeqCst),
            41
        );
        clear_active_setprop_fn();
    }

    #[test]
    fn setprop_status_helper_refuses_nonfinite_value_without_write() {
        STATUS_SETPROP_HIT.store(0, std::sync::atomic::Ordering::SeqCst);
        set_active_setprop_fn(test_status_setprop);

        assert_eq!(
            jit_setprop_on_object_status(11, 13, f64::NAN),
            JIT_SETPROP_STATUS_MISS
        );
        assert_eq!(
            STATUS_SETPROP_HIT.load(std::sync::atomic::Ordering::SeqCst),
            0
        );

        clear_active_setprop_fn();
    }

    #[test]
    fn fresh_data_add_status_helper_delegates_and_returns_status() {
        STATUS_SETPROP_HIT.store(0, std::sync::atomic::Ordering::SeqCst);
        set_active_setprop_fresh_data_add_status_fn(test_fresh_status_setprop);
        assert_eq!(
            jit_setprop_fresh_data_add_on_object_status(11, 13, 17.0),
            JIT_SETPROP_STATUS_OK
        );
        assert_eq!(
            STATUS_SETPROP_HIT.load(std::sync::atomic::Ordering::SeqCst),
            41
        );

        STATUS_SETPROP_HIT.store(0, std::sync::atomic::Ordering::SeqCst);
        set_active_setprop_fresh_data_add_status_fn(test_fresh_status_setprop_miss);
        assert_eq!(
            jit_setprop_fresh_data_add_on_object_status(11, 13, 17.0),
            JIT_SETPROP_STATUS_MISS
        );
        assert_eq!(
            STATUS_SETPROP_HIT.load(std::sync::atomic::Ordering::SeqCst),
            41
        );
        clear_active_setprop_fresh_data_add_status_fn();
    }

    #[test]
    fn fresh_data_add_status_helper_refuses_nonfinite_value_without_write() {
        STATUS_SETPROP_HIT.store(0, std::sync::atomic::Ordering::SeqCst);
        set_active_setprop_fresh_data_add_status_fn(test_fresh_status_setprop);

        assert_eq!(
            jit_setprop_fresh_data_add_on_object_status(11, 13, f64::NAN),
            JIT_SETPROP_STATUS_MISS
        );
        assert_eq!(
            STATUS_SETPROP_HIT.load(std::sync::atomic::Ordering::SeqCst),
            0
        );

        clear_active_setprop_fresh_data_add_status_fn();
    }

    #[test]
    fn fresh_string_data_add_status_helper_accepts_boxed_nan_payload_lane() {
        STATUS_SETPROP_HIT.store(0, std::sync::atomic::Ordering::SeqCst);
        set_active_setprop_fresh_string_data_add_status_fn(test_fresh_string_status_setprop);

        let boxed_string_lane = f64::from_bits(0xFFF2_0000_0000_0001);
        assert_eq!(
            jit_setprop_fresh_string_data_add_on_object_status(11, 13, boxed_string_lane),
            JIT_SETPROP_STATUS_OK
        );
        assert_eq!(
            STATUS_SETPROP_HIT.load(std::sync::atomic::Ordering::SeqCst),
            24
        );

        clear_active_setprop_fresh_string_data_add_status_fn();
    }

    #[test]
    fn setprop_post_write_status_helper_returns_three_way_lattice() {
        clear_active_setprop_fn();
        LAST_DEOPT_FRAME.with(|c| *c.borrow_mut() = None);
        assert_eq!(
            jit_setprop_on_object_post_write_status(11, 13, 17.0),
            JIT_SETPROP_POST_WRITE_STATUS_OK
        );

        STATUS_SETPROP_HIT.store(0, std::sync::atomic::Ordering::SeqCst);
        set_active_setprop_fn(test_status_setprop);
        assert_eq!(
            jit_setprop_on_object_post_write_status(11, 13, f64::NAN),
            JIT_SETPROP_POST_WRITE_STATUS_NO_WRITE_MISS
        );
        assert_eq!(
            STATUS_SETPROP_HIT.load(std::sync::atomic::Ordering::SeqCst),
            0
        );

        STATUS_SETPROP_HIT.store(0, std::sync::atomic::Ordering::SeqCst);
        set_active_setprop_fn(test_status_setprop_records_deopt);
        set_osr_deopt_flag();
        assert_eq!(
            jit_setprop_on_object_post_write_status(11, 13, 17.0),
            JIT_SETPROP_POST_WRITE_STATUS_AFTER_WRITE_MISS
        );
        assert_eq!(
            STATUS_SETPROP_HIT.load(std::sync::atomic::Ordering::SeqCst),
            41
        );
        assert!(LAST_DEOPT_FRAME.with(|c| c.borrow().is_none()));
        assert_eq!(
            OSR_DEOPT_FLAG.load(std::sync::atomic::Ordering::Relaxed),
            0,
            "post-write status helper consumes the side-channel flag when it consumes the deopt frame"
        );

        clear_active_setprop_fn();
    }

    extern "C" fn test_status_setindex(receiver: i64, index: i64, value: f64) -> i64 {
        let encoded = receiver + index + value as i64;
        STATUS_SETINDEX_HIT.store(encoded, std::sync::atomic::Ordering::SeqCst);
        JIT_SETINDEX_STATUS_OK
    }

    #[test]
    fn setindex_status_helper_delegates_and_reports_miss_without_runtime() {
        clear_active_setindex_status_fn();
        assert_eq!(
            jit_setindex_on_object_status(11, 13, 17.0),
            JIT_SETINDEX_STATUS_MISS
        );

        STATUS_SETINDEX_HIT.store(0, std::sync::atomic::Ordering::SeqCst);
        set_active_setindex_status_fn(test_status_setindex);
        assert_eq!(
            jit_setindex_on_object_status(11, 13, 17.0),
            JIT_SETINDEX_STATUS_OK
        );
        assert_eq!(
            STATUS_SETINDEX_HIT.load(std::sync::atomic::Ordering::SeqCst),
            41
        );
        clear_active_setindex_status_fn();
    }

    extern "C" fn test_nbody_advance_many_status_carrier(
        callee_payload: i64,
        arg0_payload: i64,
        arg1: f64,
        repeat_count: i64,
    ) -> i64 {
        if callee_payload == 0 || arg0_payload == 0 || !arg1.is_finite() || repeat_count < 0 {
            return encode_counted_call_region_failure(
                COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT,
                0,
            )
            .expect("precommit failure status should encode");
        }
        if repeat_count == 13 {
            return encode_counted_call_region_failure(
                COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION,
                13,
            )
            .expect("postcommit prefix failure status should encode");
        }
        0
    }

    #[test]
    fn nbody_advance_many_helper_shim_preserves_tagged_status_carrier() {
        clear_active_nbody_advance_many_obj_num_void_fn();
        assert_eq!(
            jit_nbody_advance_many_obj_num_void(11, 17, 0.02, 3),
            -1,
            "missing active runtime helper remains an ambiguous legacy status that the generated consumer refuses"
        );

        set_active_nbody_advance_many_obj_num_void_fn(test_nbody_advance_many_status_carrier);
        assert_eq!(jit_nbody_advance_many_obj_num_void(11, 17, 0.02, 3), 0);

        assert_eq!(
            jit_nbody_advance_many_obj_num_void(0, 17, 0.02, 3),
            encode_counted_call_region_failure(COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT, 0)
                .expect("precommit failure status should encode")
        );
        assert_eq!(
            jit_nbody_advance_many_obj_num_void(11, 17, 0.02, 13),
            encode_counted_call_region_failure(
                COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION,
                13,
            )
            .expect("postcommit prefix failure status should encode")
        );
        assert_eq!(
            jit_nbody_advance_many_obj_num_void(11, 17, f64::NAN, 3),
            encode_counted_call_region_failure(COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT, 0)
                .expect("nonfinite precommit failure status should encode")
        );

        clear_active_nbody_advance_many_obj_num_void_fn();
    }

    extern "C" fn test_array_push1_obj_status_carrier(
        receiver_payload: i64,
        value_payload: i64,
    ) -> i64 {
        if receiver_payload == 0 || value_payload == 0 {
            return encode_counted_call_region_failure(
                COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT,
                0,
            )
            .expect("precommit failure status should encode");
        }
        if value_payload == 13 {
            return encode_counted_call_region_failure(
                COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION,
                1,
            )
            .expect("postcommit prefix failure status should encode");
        }
        0
    }

    extern "C" fn test_array_push1_status_carrier(receiver_payload: i64, value: f64) -> i64 {
        if receiver_payload == 0 || !value.is_finite() {
            return encode_counted_call_region_failure(
                COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT,
                0,
            )
            .expect("precommit failure status should encode");
        }
        if value == 13.0 {
            return encode_counted_call_region_failure(
                COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION,
                1,
            )
            .expect("postcommit prefix failure status should encode");
        }
        0
    }

    #[test]
    fn array_push1_status_helper_shim_preserves_numeric_status_carrier() {
        clear_active_array_push1_status_fn();
        assert_eq!(
            jit_array_push1_status(11, 17.0),
            -1,
            "missing active runtime helper remains an ambiguous legacy status"
        );

        set_active_array_push1_status_fn(test_array_push1_status_carrier);
        assert_eq!(jit_array_push1_status(11, 17.0), 0);
        assert_eq!(
            jit_array_push1_status(0, 17.0),
            encode_counted_call_region_failure(COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT, 0)
                .expect("precommit failure status should encode")
        );
        assert_eq!(
            jit_array_push1_status(11, 13.0),
            encode_counted_call_region_failure(
                COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION,
                1,
            )
            .expect("postcommit prefix failure status should encode")
        );

        clear_active_array_push1_status_fn();
    }

    #[test]
    fn array_push1_obj_status_helper_shim_preserves_tagged_status_carrier() {
        clear_active_array_push1_obj_status_fn();
        assert_eq!(
            jit_array_push1_obj_status(11, 17),
            -1,
            "missing active runtime helper remains an ambiguous legacy status"
        );

        set_active_array_push1_obj_status_fn(test_array_push1_obj_status_carrier);
        assert_eq!(jit_array_push1_obj_status(11, 17), 0);
        assert_eq!(
            jit_array_push1_obj_status(0, 17),
            encode_counted_call_region_failure(COUNTED_CALL_REGION_FAIL_BEFORE_ANY_COMMIT, 0)
                .expect("precommit failure status should encode")
        );
        assert_eq!(
            jit_array_push1_obj_status(11, 13),
            encode_counted_call_region_failure(
                COUNTED_CALL_REGION_PREFIX_COMMITTED_BEFORE_NEXT_ITERATION,
                1,
            )
            .expect("postcommit prefix failure status should encode")
        );

        clear_active_array_push1_obj_status_fn();
    }

    #[test]
    fn regexp_exec_result_kind_separates_normal_null_from_deopt() {
        assert_eq!(
            regexp_exec_ic_result_kind(17),
            RegexpExecIcResultKind::ObjectId
        );
        assert_eq!(
            regexp_exec_ic_result_kind(REGEXP_EXEC_NORMAL_NULL_SENTINEL),
            RegexpExecIcResultKind::NormalNull
        );
        assert_eq!(
            regexp_exec_ic_result_kind(REGEXP_EXEC_DEOPT_SENTINEL),
            RegexpExecIcResultKind::Deopt
        );
        assert_eq!(
            regexp_exec_ic_result_kind(-99),
            RegexpExecIcResultKind::Deopt
        );
        assert_ne!(REGEXP_EXEC_NORMAL_NULL_SENTINEL, REGEXP_EXEC_DEOPT_SENTINEL);
    }

    extern "C" fn test_regexp_exec_global_object_or_null(_receiver: i64, arg: f64) -> i64 {
        if arg == 1.0 {
            REGEXP_EXEC_NORMAL_NULL_SENTINEL
        } else {
            42
        }
    }

    #[test]
    fn regexp_exec_global_object_or_null_has_distinct_active_entry() {
        set_active_regexp_exec_global_object_or_null_ic_fn(test_regexp_exec_global_object_or_null);
        assert_eq!(call_regexp_exec_global_object_or_null_ic(7, 0.0), 42);
        assert_eq!(
            call_regexp_exec_global_object_or_null_ic(7, 1.0),
            REGEXP_EXEC_NORMAL_NULL_SENTINEL
        );
        assert_eq!(
            call_regexp_exec_ic(7, 1.0),
            REGEXP_EXEC_DEOPT_SENTINEL,
            "legacy exec IC must not be implicitly wired to the /g object-or-null entry"
        );
    }

    #[test]
    fn site320_typed_array_full_continuation_kernel_publishes_final_storeback_lanes() {
        let mut i32_data = (0..64).map(|i| i * 3 - 77).collect::<Vec<i32>>();
        let u32_data = (0..64)
            .map(|i| (i as u32).wrapping_mul(2_654_435_761))
            .collect::<Vec<u32>>();
        let f64_data = (0..64).map(|i| i as f64 * 0.5 + 0.25).collect::<Vec<f64>>();
        let mut expected_i32 = i32_data.clone();
        let mut expected_s = 543_688i32;
        let mut expected_f = 3652.0;
        let mut expected_j = 1000i64;
        while expected_j < 50000 {
            let k = ((expected_j * 9 + 5) & 63) as usize;
            expected_i32[k] = expected_i32[k].wrapping_add(1);
            expected_s = expected_s
                .wrapping_add(expected_i32[k])
                .wrapping_add((u32_data[k] & 1023) as i32);
            expected_f += f64_data[k];
            if expected_f > 4096.0 {
                expected_f -= 4096.0;
            }
            expected_j += 1;
        }

        let mut out = [0i64; 3];
        let status = cruft_lejit_site320_typed_array_full_continuation_kernel(
            i32_data.as_mut_ptr() as i64,
            i32_data.len() as i64,
            u32_data.as_ptr() as i64,
            u32_data.len() as i64,
            f64_data.as_ptr() as i64,
            f64_data.len() as i64,
            543_688,
            3652.0,
            1000,
            ((1000i64 * 9 + 5) & 63),
            out.as_mut_ptr() as i64,
        );

        assert_eq!(status, 1);
        assert_eq!(i32_data, expected_i32);
        assert_eq!(out[0], i64::from(expected_s));
        assert_eq!(f64::from_bits(out[1] as u64), expected_f);
        assert_eq!(out[2], expected_j);
    }

    #[test]
    fn shape_trip_frame_base_carrier_request_requires_one_rooted_storeback_slot() {
        let request = ShapeTripFrameBaseCarrierRequest::new(5, 0, 5, 82, 5)
            .expect("aligned rooted object storeback request should be accepted");
        assert_eq!(request.interp_slot, 5);
        assert_eq!(request.spill_offset, 0);
        assert_eq!(request.synthetic_resume_pc, 82);
        let site = request.deopt_site();
        assert!(matches!(
            site.reason,
            DeoptReason::ICShapeMismatch { ic_id: 0 }
        ));
        assert_eq!(site.resume_pc, 82);
        assert_eq!(
            site.live_locals,
            vec![DeoptLiveLocal {
                interp_slot: 5,
                jit_location: JitLocation::StackSlot(0),
            }]
        );

        assert!(ShapeTripFrameBaseCarrierRequest::new(5, 4, 5, 82, 5).is_none());
        assert!(ShapeTripFrameBaseCarrierRequest::new(5, 0, 4, 82, 5).is_none());
        assert!(ShapeTripFrameBaseCarrierRequest::new(5, 0, 5, 82, 4).is_none());
    }

    #[test]
    fn canonical_numeric_property_key_recovery_is_bounded_and_decimal() {
        let key = CanonicalNumericPropertyKeyRecovery::new(7, 12_345)
            .expect("non-negative safe integer should have canonical key spelling");
        assert_eq!(key.interp_slot, 7);
        assert_eq!(key.raw_safe_i64(), 12_345);
        assert_eq!(key.decimal_text(), "12345");
        assert_eq!(
            CanonicalNumericPropertyKeyRecovery::new(
                7,
                CanonicalNumericPropertyKeyRecovery::MAX_SAFE_INTEGER
            )
            .expect("safe-integer endpoint is still decimal"),
            CanonicalNumericPropertyKeyRecovery {
                interp_slot: 7,
                raw_safe_i64: CanonicalNumericPropertyKeyRecovery::MAX_SAFE_INTEGER,
            }
        );
        assert!(CanonicalNumericPropertyKeyRecovery::new(7, -1).is_none());
    }
}
