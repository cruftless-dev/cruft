use super::bytecode_utils::{
    instruction_pcs, jump_target_at, local_operand_at, op_at_pc, op_window_trace, push_i32_is,
};
use super::lejit_env::{
    lejit_site338_post343_condition_pc_reachability_witness,
    lejit_site338_post343_dynamic_continuation_pc_dispatch_probe,
    lejit_site338_post343_hot_segment_trace,
    lejit_site338_post343_outer_induction_backedge_segment_execute,
    lejit_site338_post343_pc343_escape_state_parity_witness,
    lejit_site338_post343_tail_reachability_probe,
};
use super::lejit_osr_invoke_telemetry::{
    trace_site338_post343_condition_pc_reachability_witness,
    trace_site338_post343_outer_induction_backedge_segment_executed,
    trace_site338_post343_outer_induction_backedge_segment_refused,
    trace_site338_post343_tail_reachability,
};
use super::lejit_osr_types::{OsrInvokeKind, Site338MandelbrotSlotMap};
use super::osr_admission::first_write_before_read_slots;
use super::runtime_env::runtime_env_truthy;
use super::{Frame, Runtime};
use crate::value::Value;
use rusty_js_bytecode::compiler::LocalDescriptor;
use rusty_js_bytecode::op::{encode_i32, encode_op, encode_u16, Op};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

static MANDELBROT_STRUCTURAL_FULL_TAIL_PRE_GUARD_WITNESS_ROWS: AtomicUsize = AtomicUsize::new(0);
static SITE338_POST343_BOUNDARY_REINVOKE_WITNESS_EMITTED: AtomicBool = AtomicBool::new(false);
static SITE338_POST343_CONDITION_PC_ROWS: AtomicUsize = AtomicUsize::new(0);
static SITE338_POST343_CONDITION_PC_GENERATED_FIRST_ROW_MATCHES: AtomicUsize = AtomicUsize::new(0);
static SITE338_POST343_CONDITION_PC_GENERATED_CORE_PHASE_MATCHES: AtomicUsize = AtomicUsize::new(0);
static SITE338_POST343_PC507_ROWS: AtomicUsize = AtomicUsize::new(0);
static SITE338_POST343_PC516_ROWS: AtomicUsize = AtomicUsize::new(0);
static SITE338_POST343_PC569_ROWS: AtomicUsize = AtomicUsize::new(0);
static SITE338_POST343_PC600_ROWS: AtomicUsize = AtomicUsize::new(0);

pub(super) struct Site338MandelbrotFullTailStructuralWitness {
    pub(super) resume_pc: usize,
    pub(super) tail_jump_count: usize,
    pub(super) outer_exit_jump_count: usize,
}

pub(super) struct Site338MandelbrotFullTailBodyClassWitness {
    pub(super) internal_n_slot: usize,
    pub(super) internal_sum_slot: usize,
    pub(super) internal_y_slot: usize,
    pub(super) internal_byte_acc_slot: usize,
    pub(super) internal_bit_num_slot: usize,
    pub(super) internal_x_slot: usize,
    pub(super) body_spec: rusty_js_jit::MandelbrotGeneratedFullTailBodySpec,
}

pub(super) enum Site338Pc343TransferDisposition {
    NotApplicable,
    Refuse,
    Admit { condition: Value },
}

pub(super) fn maybe_emit_site338_post343_condition_pc_reachability_witness(
    frame: &Frame<'_>,
    pc: usize,
    op: Op,
) {
    if !(lejit_site338_post343_condition_pc_reachability_witness()
        && matches!(
            pc,
            126 | 129 | 130 | 132 | 139 | 144 | 149 | 338 | 343 | 502
        )
        && op_at_pc(frame.bytecode, 502) == Some(Op::Jump)
        && jump_target_at(frame.bytecode, 502, Op::Jump) == Some(130)
        && op_at_pc(frame.bytecode, 600) == Some(Op::Jump)
        && jump_target_at(frame.bytecode, 600, Op::Jump) == Some(51))
    {
        return;
    }

    let rows = SITE338_POST343_CONDITION_PC_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    let generated_core_phase_match = pc == 130
        && matches!(frame.locals.get(7), Some(Value::Number(n)) if *n == 0.0)
        && matches!(frame.locals.get(10), Some(Value::Number(n)) if *n == 4.0)
        && matches!(frame.locals.get(11), Some(Value::Number(n)) if *n == 292.0);
    let generated_tag1_original502_match = pc == 502
        && matches!(frame.locals.get(7), Some(Value::Number(n)) if *n == 0.0)
        && matches!(frame.locals.get(9), Some(Value::Number(n)) if *n == 1.0)
        && matches!(frame.locals.get(10), Some(Value::Number(n)) if *n == 4.0)
        && matches!(frame.locals.get(11), Some(Value::Number(n)) if *n == 292.0);
    let generated_tag1_original502_core_match = pc == 502
        && matches!(frame.locals.get(7), Some(Value::Number(n)) if *n == 0.0)
        && matches!(frame.locals.get(10), Some(Value::Number(n)) if *n == 4.0)
        && matches!(frame.locals.get(11), Some(Value::Number(n)) if *n == 292.0);
    let generated_tag1_entry_payload_match = matches!(pc, 338 | 343)
        && matches!(frame.locals.get(7), Some(Value::Number(n)) if *n == 0.0)
        && matches!(frame.locals.get(9), Some(Value::Number(n)) if *n == 0.0)
        && matches!(frame.locals.get(10), Some(Value::Number(n)) if *n == 3.0)
        && matches!(frame.locals.get(11), Some(Value::Number(n)) if *n == 291.0)
        && matches!(frame.locals.get(15), Some(Value::Number(n)) if (*n - 1.5281176867155046).abs() < 0.000000000001)
        && matches!(frame.locals.get(16), Some(Value::Number(n)) if (*n - 2.447742812083395).abs() < 0.000000000001);
    let payload_condition_sum_15_16 = frame.locals.get(15).and_then(|left| match left {
        Value::Number(left) => frame.locals.get(16).and_then(|right| match right {
            Value::Number(right) => Some(left + right),
            _ => None,
        }),
        _ => None,
    });
    let payload_condition_bit_15_16 =
        payload_condition_sum_15_16.map(|sum| if sum <= 4.0 { 1 } else { 0 });
    let generated_first_row_match = pc == 130
        && matches!(frame.locals.get(7), Some(Value::Number(n)) if *n == 0.0)
        && matches!(frame.locals.get(9), Some(Value::Number(n)) if *n == 1.0)
        && matches!(frame.locals.get(10), Some(Value::Number(n)) if *n == 4.0)
        && matches!(frame.locals.get(11), Some(Value::Number(n)) if *n == 292.0);
    let generated_core_phase_matches = if generated_core_phase_match {
        SITE338_POST343_CONDITION_PC_GENERATED_CORE_PHASE_MATCHES.fetch_add(1, Ordering::Relaxed)
            + 1
    } else {
        SITE338_POST343_CONDITION_PC_GENERATED_CORE_PHASE_MATCHES.load(Ordering::Relaxed)
    };
    let generated_first_row_matches = if generated_first_row_match {
        SITE338_POST343_CONDITION_PC_GENERATED_FIRST_ROW_MATCHES.fetch_add(1, Ordering::Relaxed) + 1
    } else {
        SITE338_POST343_CONDITION_PC_GENERATED_FIRST_ROW_MATCHES.load(Ordering::Relaxed)
    };
    if rows <= 24
        || rows.is_power_of_two()
        || generated_core_phase_match
        || generated_tag1_original502_core_match
        || generated_tag1_original502_match
        || generated_tag1_entry_payload_match
        || generated_first_row_match
    {
        trace_site338_post343_condition_pc_reachability_witness(
            pc,
            op,
            rows,
            frame.locals.get(6),
            frame.locals.get(7),
            frame.locals.get(9),
            frame.locals.get(10),
            frame.locals.get(11),
            frame.locals.get(13..18),
            frame.locals.get(24),
            frame.locals.get(25),
            payload_condition_sum_15_16,
            payload_condition_bit_15_16,
            frame.operand_stack.len(),
            generated_core_phase_match,
            generated_core_phase_matches,
            generated_tag1_entry_payload_match,
            generated_tag1_original502_core_match,
            generated_tag1_original502_match,
            generated_first_row_match,
            generated_first_row_matches,
            jump_target_at(frame.bytecode, 502, Op::Jump),
            jump_target_at(frame.bytecode, 600, Op::Jump),
        );
    }
}

pub(super) fn maybe_emit_site338_post343_tail_reachability_witness(
    frame: &Frame<'_>,
    pc: usize,
    op: Op,
) {
    if !(lejit_site338_post343_tail_reachability_probe()
        && matches!(pc, 507 | 516 | 569 | 600)
        && op_at_pc(frame.bytecode, 343) == Some(Op::LoadLocal)
        && local_operand_at(frame.bytecode, 343, Op::LoadLocal) == Some(9)
        && op_at_pc(frame.bytecode, 502) == Some(Op::Jump)
        && jump_target_at(frame.bytecode, 502, Op::Jump) == Some(130)
        && op_at_pc(frame.bytecode, 507) == Some(Op::LoadLocal)
        && local_operand_at(frame.bytecode, 507, Op::LoadLocal) == Some(10)
        && op_at_pc(frame.bytecode, 516) == Some(Op::JumpIfFalse)
        && jump_target_at(frame.bytecode, 516, Op::JumpIfFalse) == Some(569)
        && op_at_pc(frame.bytecode, 569) == Some(Op::LoadLocal)
        && local_operand_at(frame.bytecode, 569, Op::LoadLocal) == Some(7)
        && op_at_pc(frame.bytecode, 600) == Some(Op::Jump)
        && jump_target_at(frame.bytecode, 600, Op::Jump) == Some(51))
    {
        return;
    }

    let rows = match pc {
        507 => SITE338_POST343_PC507_ROWS.fetch_add(1, Ordering::Relaxed) + 1,
        516 => SITE338_POST343_PC516_ROWS.fetch_add(1, Ordering::Relaxed) + 1,
        569 => SITE338_POST343_PC569_ROWS.fetch_add(1, Ordering::Relaxed) + 1,
        600 => SITE338_POST343_PC600_ROWS.fetch_add(1, Ordering::Relaxed) + 1,
        _ => 0,
    };
    if rows <= 8 || rows.is_power_of_two() || rows % 100 == 0 {
        trace_site338_post343_tail_reachability(
            pc,
            op,
            rows,
            frame.locals.get(10),
            frame.locals.get(9),
            frame.locals.get(6),
            frame.locals.get(7),
        );
    }
}

pub(super) fn try_execute_site338_post343_outer_induction_backedge_segment(
    frame: &mut Frame<'_>,
    pc: usize,
) -> bool {
    if !(lejit_site338_post343_outer_induction_backedge_segment_execute()
        && pc == 507
        && op_at_pc(frame.bytecode, 343) == Some(Op::LoadLocal)
        && local_operand_at(frame.bytecode, 343, Op::LoadLocal) == Some(9)
        && op_at_pc(frame.bytecode, 502) == Some(Op::Jump)
        && jump_target_at(frame.bytecode, 502, Op::Jump) == Some(130)
        && op_at_pc(frame.bytecode, 507) == Some(Op::LoadLocal)
        && local_operand_at(frame.bytecode, 507, Op::LoadLocal) == Some(10)
        && op_at_pc(frame.bytecode, 516) == Some(Op::JumpIfFalse)
        && jump_target_at(frame.bytecode, 516, Op::JumpIfFalse) == Some(569)
        && op_at_pc(frame.bytecode, 569) == Some(Op::LoadLocal)
        && local_operand_at(frame.bytecode, 569, Op::LoadLocal) == Some(7)
        && op_at_pc(frame.bytecode, 600) == Some(Op::Jump)
        && jump_target_at(frame.bytecode, 600, Op::Jump) == Some(51))
    {
        return false;
    }

    let bitnum_zero = matches!(frame.locals.get(10), Some(Value::Number(n)) if *n == 0.0);
    let outer_before = match frame.locals.get(7) {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    };
    if bitnum_zero && outer_before.is_some() && frame.locals.len() > 25 {
        let outer_before = outer_before.unwrap();
        let outer_after = outer_before + 1.0;
        if frame.local_cells.len() > 7 {
            frame.local_cells[7] = None;
        }
        frame.write_local(7, Value::Number(outer_before));
        frame.write_local(24, Value::Number(outer_before));
        frame.write_local(25, Value::Number(outer_after));
        frame.write_local(7, Value::Number(outer_after));
        frame.pc = 51;
        if lejit_site338_post343_hot_segment_trace() {
            trace_site338_post343_outer_induction_backedge_segment_executed(
                outer_before,
                outer_after,
            );
        }
        return true;
    }

    trace_site338_post343_outer_induction_backedge_segment_refused(
        bitnum_zero,
        outer_before.is_some(),
        frame.locals.len(),
        op_window_trace(frame.bytecode, 569, 48),
    );
    false
}

pub(super) fn site338_post343_pc343_transfer_disposition(
    rt: &Runtime,
    frame: &Frame<'_>,
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) -> Site338Pc343TransferDisposition {
    if site_pc != 338 || source_entry_pc != 343 || source_end_pc != 605 {
        return Site338Pc343TransferDisposition::NotApplicable;
    }

    let shape_ok = op_at_pc(frame.bytecode, site_pc) == Some(Op::JumpIfTrue)
        && jump_target_at(frame.bytecode, site_pc, Op::JumpIfTrue) == Some(130)
        && op_at_pc(frame.bytecode, source_entry_pc) == Some(Op::LoadLocal)
        && frame.operand_stack.len() == 1;
    if !shape_ok {
        if lejit_site338_post343_pc343_escape_state_parity_witness() {
            eprintln!(
                "[site338-post343-pc343-entry-transfer-adapter] site={site_pc} status=refused-shape source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} op={:?} jump_target={:?} operand_stack_depth={} execute=false next=derive-pc343-entry-transfer-shape",
                op_at_pc(frame.bytecode, site_pc),
                jump_target_at(frame.bytecode, site_pc, Op::JumpIfTrue),
                frame.operand_stack.len(),
            );
        }
        return Site338Pc343TransferDisposition::Refuse;
    }

    let condition = frame
        .operand_stack
        .last()
        .cloned()
        .expect("shape_ok requires one operand stack value");
    let truthy = rt.value_to_boolean(&condition);
    if truthy {
        if lejit_site338_post343_pc343_escape_state_parity_witness() {
            eprintln!(
                "[site338-post343-pc343-entry-transfer-adapter] site={site_pc} status=refused-branch-taken source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} condition={condition:?} condition_truthy=true operand_stack_depth={} execute=false next=let-interpreter-take-site338-branch",
                frame.operand_stack.len(),
            );
        }
        return Site338Pc343TransferDisposition::Refuse;
    }

    if lejit_site338_post343_pc343_escape_state_parity_witness() {
        eprintln!(
            "[site338-post343-pc343-entry-transfer-adapter] site={site_pc} status=admitted-fallthrough source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} condition={condition:?} condition_truthy=false operand_stack_depth={} execute=true next=consume-condition-and-invoke-pc343-generated-suffix",
            frame.operand_stack.len(),
        );
    }
    Site338Pc343TransferDisposition::Admit { condition }
}

pub(super) fn emit_site338_post343_boundary_reinvoke_witness(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    invoke_kind: &OsrInvokeKind,
    osr_storeback_slots: &[usize],
    osr_storeback_suffix_literal_len: usize,
) {
    if site_pc != 338
        || source_entry_pc != 226
        || !lejit_site338_post343_dynamic_continuation_pc_dispatch_probe()
    {
        return;
    }
    if !SITE338_POST343_BOUNDARY_REINVOKE_WITNESS_EMITTED.swap(true, Ordering::Relaxed) {
        eprintln!(
            "[site338-post343-boundary-lowered-reinvoke-witness] site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} invoke_kind={invoke_kind:?} storeback_slots={osr_storeback_slots:?} suffix_literal_len={osr_storeback_suffix_literal_len} boundary_lowered_reentered={} execute=false next={}",
            source_end_pc == 605,
            if source_end_pc == 605 {
                "force-dynamic-continuation-pc-dispatch-row"
            } else {
                "derive-boundary-lowered-cache-reentry"
            },
        );
    }
}

pub(super) fn site338_mandelbrot_numeric_domain_boundary_slots(
    source_entry_pc: usize,
    source_end_pc: usize,
    i64_slots: &[u16],
    f64_slots: &[u16],
) -> Option<(&'static [u16], &'static [u16])> {
    const FIRST_WRITE_I64_SLOTS: &[u16] = &[13, 14];
    const LIVE_IN_NUMERIC_DOMAIN_SLOTS: &[u16] = &[8, 9, 10, 11, 12];
    if source_entry_pc == 226
        && source_end_pc == 343
        && i64_slots == [12, 13, 14]
        && f64_slots == [8, 9, 10, 11]
    {
        Some((FIRST_WRITE_I64_SLOTS, LIVE_IN_NUMERIC_DOMAIN_SLOTS))
    } else {
        None
    }
}

pub(super) fn site338_post343_generated_temp_storeback_slots_owned_by_suffix(
    i64_slots: &[u16],
    f64_slots: &[u16],
    live_in_numeric_domain_slots: &[u16],
    osr_storeback_slots: &[usize],
) -> bool {
    i64_slots
        .iter()
        .chain(f64_slots.iter())
        .copied()
        .filter(|slot| !live_in_numeric_domain_slots.contains(slot))
        .all(|slot| osr_storeback_slots.contains(&(slot as usize)))
}

fn undecorated_local_name(name: &str) -> &str {
    name.strip_prefix("<scoped@")
        .and_then(|rest| rest.split_once('>').map(|(_, tail)| tail))
        .unwrap_or(name)
}

pub(super) fn site338_mandelbrot_slot_map_from_locals(
    locals: &[LocalDescriptor],
) -> Option<Site338MandelbrotSlotMap> {
    let find = |wanted: &str| {
        locals
            .iter()
            .position(|local| undecorated_local_name(&local.name) == wanted)
    };
    Some(Site338MandelbrotSlotMap {
        n: find("N")?,
        sum: find("sum")?,
        y: find("y")?,
        ci: find("ci")?,
        byte_acc: find("byteAcc")?,
        bit_num: find("bitNum")?,
        x: find("x")?,
        cr: find("cr")?,
        zr: find("zr")?,
        zi: find("zi")?,
        tr: find("tr")?,
        ti: find("ti")?,
        i: find("i")?,
    })
}

pub(super) fn site338_mandelbrot_function_frame_slot_map_from_locals(
    locals: &[LocalDescriptor],
) -> Option<Site338MandelbrotSlotMap> {
    let find = |wanted: &str| {
        locals
            .iter()
            .position(|local| undecorated_local_name(&local.name) == wanted)
    };
    Some(Site338MandelbrotSlotMap {
        n: usize::MAX,
        sum: find("sum")?,
        y: find("y")?,
        ci: find("ci")?,
        byte_acc: find("byteAcc")?,
        bit_num: find("bitNum")?,
        x: find("x")?,
        cr: find("cr")?,
        zr: find("zr")?,
        zi: find("zi")?,
        tr: find("tr")?,
        ti: find("ti")?,
        i: find("i")?,
    })
}

pub(super) fn site338_mandelbrot_neutral_top_level_slot_map_from_locals(
    locals: &[LocalDescriptor],
) -> Option<Site338MandelbrotSlotMap> {
    site338_mandelbrot_slot_map_from_locals(locals)
}

fn structural_neutral_top_level_mandelbrot_slot_map(
    bytecode: &[u8],
    entry_pc: usize,
    suffix_exit_pc: usize,
) -> Option<Site338MandelbrotSlotMap> {
    let refuse = |reason: &str| {
        if std::env::var_os("CRUFT_LEJIT_MANDELBROT_STRUCTURAL_ROUTE_TRACE").is_some() {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static REFUSAL_TRACE_COUNT: AtomicUsize = AtomicUsize::new(0);
            let trace_index = REFUSAL_TRACE_COUNT.fetch_add(1, Ordering::Relaxed);
            if trace_index < 32 || trace_index.is_power_of_two() {
                eprintln!(
                    "[mandelbrot-structural-slot-map] status=refused reason={reason} entry={entry_pc} end={suffix_exit_pc} trace_index={trace_index} execute=false next=P-LEJIT-MANDELBROT-SOURCE-INDEPENDENT-SLOT-INFERENCE-2026-09-02"
                );
            }
        }
        None
    };
    let (row_head_pc, column_head_pc, column_backedge_pc, row_backedge_pc) =
        match (entry_pc, suffix_exit_pc) {
            (279, 396) => (104, 183, 555, 653),
            (291, 408) => (116, 195, 567, 665),
            _ => return refuse("unsupported-entry-end"),
        };

    let loop_backedge_pc = suffix_exit_pc.checked_sub(5)?;
    if op_at_pc(bytecode, loop_backedge_pc) != Some(Op::JumpIfTrue)
        || jump_target_at(bytecode, loop_backedge_pc, Op::JumpIfTrue) != Some(entry_pc)
        || op_at_pc(bytecode, suffix_exit_pc) != Some(Op::LoadLocal)
        || op_at_pc(bytecode, column_backedge_pc) != Some(Op::Jump)
        || jump_target_at(bytecode, column_backedge_pc, Op::Jump) != Some(column_head_pc)
        || op_at_pc(bytecode, row_backedge_pc) != Some(Op::Jump)
        || jump_target_at(bytecode, row_backedge_pc, Op::Jump) != Some(row_head_pc)
    {
        return refuse("control-skeleton");
    }

    let y = local_operand_at(bytecode, row_head_pc, Op::LoadLocal)?;
    let n = local_operand_at(bytecode, row_head_pc + 3, Op::LoadLocal)?;
    if local_operand_at(bytecode, column_head_pc + 3, Op::LoadLocal) != Some(n) {
        return refuse("row-column-size-slot-mismatch");
    }
    let x = local_operand_at(bytecode, column_head_pc, Op::LoadLocal)?;
    let ci = local_operand_at(bytecode, entry_pc + 13, Op::LoadLocal)?;
    let byte_acc = local_operand_at(bytecode, suffix_exit_pc, Op::LoadLocal)?;
    let bit_num = local_operand_at(bytecode, suffix_exit_pc + 70, Op::LoadLocal)?;
    let sum = local_operand_at(bytecode, suffix_exit_pc + 84, Op::LoadLocal)?;
    let cr = local_operand_at(bytecode, entry_pc + 29, Op::LoadLocal)?;
    let zr = local_operand_at(bytecode, entry_pc + 5, Op::LoadLocal)?;
    let zi = local_operand_at(bytecode, entry_pc + 9, Op::LoadLocal)?;
    let tr = local_operand_at(bytecode, entry_pc + 38, Op::LoadLocal)?;
    let ti = local_operand_at(bytecode, entry_pc + 41, Op::LoadLocal)?;
    let i = local_operand_at(bytecode, entry_pc + 62, Op::LoadLocal)?;

    if op_at_pc(bytecode, suffix_exit_pc + 73) != Some(Op::PushI32)
        || op_at_pc(bytecode, suffix_exit_pc + 78) != Some(Op::StrictEq)
        || op_at_pc(bytecode, suffix_exit_pc + 90) != Some(Op::PushI32)
        || op_at_pc(bytecode, suffix_exit_pc + 95) != Some(Op::BitAnd)
        || op_at_pc(bytecode, suffix_exit_pc + 102) != Some(Op::UShr)
        || op_at_pc(bytecode, suffix_exit_pc + 140) != Some(Op::ToNumeric)
        || op_at_pc(bytecode, entry_pc + 87) != Some(Op::PushI32)
        || op_at_pc(bytecode, entry_pc + 92) != Some(Op::Lt)
    {
        return refuse("body-or-flush-shape");
    }

    Some(Site338MandelbrotSlotMap {
        n,
        sum,
        y,
        ci,
        byte_acc,
        bit_num,
        x,
        cr,
        zr,
        zi,
        tr,
        ti,
        i,
    })
}

pub(super) fn site338_neutral_top_level_mandelbrot_coordinate(
    bytecode: &[u8],
    entry_pc: usize,
    suffix_exit_pc: usize,
    locals: &[LocalDescriptor],
) -> Option<Site338MandelbrotSlotMap> {
    let slots =
        site338_mandelbrot_neutral_top_level_slot_map_from_locals(locals).or_else(|| {
            structural_neutral_top_level_mandelbrot_slot_map(bytecode, entry_pc, suffix_exit_pc)
        })?;
    let shifted_scale_coordinate = entry_pc == 291
        && suffix_exit_pc == 408
        && op_at_pc(bytecode, 403) == Some(Op::JumpIfTrue)
        && jump_target_at(bytecode, 403, Op::JumpIfTrue) == Some(entry_pc)
        && op_at_pc(bytecode, 408) == Some(Op::LoadLocal)
        && local_operand_at(bytecode, 408, Op::LoadLocal) == Some(slots.byte_acc)
        && op_at_pc(bytecode, 567) == Some(Op::Jump)
        && jump_target_at(bytecode, 567, Op::Jump) == Some(195)
        && op_at_pc(bytecode, 665) == Some(Op::Jump)
        && jump_target_at(bytecode, 665, Op::Jump) == Some(116);
    let canonical_scale_one_coordinate = entry_pc == 279
        && suffix_exit_pc == 396
        && op_at_pc(bytecode, 391) == Some(Op::JumpIfTrue)
        && jump_target_at(bytecode, 391, Op::JumpIfTrue) == Some(entry_pc)
        && op_at_pc(bytecode, 396) == Some(Op::LoadLocal)
        && local_operand_at(bytecode, 396, Op::LoadLocal) == Some(slots.byte_acc)
        && op_at_pc(bytecode, 555) == Some(Op::Jump)
        && jump_target_at(bytecode, 555, Op::Jump) == Some(183)
        && op_at_pc(bytecode, 653) == Some(Op::Jump)
        && jump_target_at(bytecode, 653, Op::Jump) == Some(104);
    if shifted_scale_coordinate || canonical_scale_one_coordinate {
        Some(slots)
    } else {
        None
    }
}

pub(super) fn site338_neutral_top_level_mandelbrot_full_tail_coordinate(
    bytecode: &[u8],
    entry_pc: usize,
    suffix_exit_pc: usize,
    locals: &[LocalDescriptor],
) -> Option<(Site338MandelbrotSlotMap, usize)> {
    site338_neutral_top_level_mandelbrot_full_tail_structural_witness(
        bytecode,
        entry_pc,
        suffix_exit_pc,
        locals,
    )
    .map(|(slots, witness)| (slots, witness.resume_pc))
}

pub(super) fn site338_neutral_top_level_mandelbrot_full_tail_structural_witness(
    bytecode: &[u8],
    entry_pc: usize,
    suffix_exit_pc: usize,
    locals: &[LocalDescriptor],
) -> Option<(
    Site338MandelbrotSlotMap,
    Site338MandelbrotFullTailStructuralWitness,
)> {
    let slots =
        site338_mandelbrot_neutral_top_level_slot_map_from_locals(locals).or_else(|| {
            structural_neutral_top_level_mandelbrot_slot_map(bytecode, entry_pc, suffix_exit_pc)
        })?;
    let loop_backedge_pc = suffix_exit_pc.checked_sub(5)?;
    if op_at_pc(bytecode, loop_backedge_pc) != Some(Op::JumpIfTrue)
        || jump_target_at(bytecode, loop_backedge_pc, Op::JumpIfTrue) != Some(entry_pc)
        || op_at_pc(bytecode, suffix_exit_pc) != Some(Op::LoadLocal)
        || local_operand_at(bytecode, suffix_exit_pc, Op::LoadLocal) != Some(slots.byte_acc)
    {
        return None;
    }
    let witness =
        structural_mandelbrot_full_tail_resume_witness(bytecode, suffix_exit_pc, entry_pc)?;
    Some((slots, witness))
}

pub(super) fn site338_neutral_top_level_mandelbrot_full_tail_body_class_witness(
    bytecode: &[u8],
    entry_pc: usize,
    suffix_exit_pc: usize,
    locals: &[LocalDescriptor],
) -> Option<(
    Site338MandelbrotSlotMap,
    Site338MandelbrotFullTailStructuralWitness,
    Site338MandelbrotFullTailBodyClassWitness,
)> {
    let (slots, structural) = site338_neutral_top_level_mandelbrot_full_tail_structural_witness(
        bytecode,
        entry_pc,
        suffix_exit_pc,
        locals,
    )?;
    let body_spec =
        classify_site338_mandelbrot_escape_bitpack_body(bytecode, entry_pc, suffix_exit_pc)?;
    Some((
        slots,
        structural,
        Site338MandelbrotFullTailBodyClassWitness {
            internal_n_slot: slots.n,
            internal_sum_slot: slots.sum,
            internal_y_slot: slots.y,
            internal_byte_acc_slot: slots.byte_acc,
            internal_bit_num_slot: slots.bit_num,
            internal_x_slot: slots.x,
            body_spec,
        },
    ))
}

pub(super) fn emit_mandelbrot_structural_full_tail_pre_guard_witness(
    bytecode: &[u8],
    locals: &[Value],
    locals_names: &[LocalDescriptor],
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
) {
    if !runtime_env_truthy("CRUFT_LEJIT_MANDELBROT_STRUCTURAL_FULL_TAIL_WITNESS") {
        return;
    }
    let Some((slots, witness, body_class)) =
        site338_neutral_top_level_mandelbrot_full_tail_body_class_witness(
            bytecode,
            source_entry_pc,
            source_end_pc,
            locals_names,
        )
    else {
        return;
    };
    let read_frame_number = |slot: usize| match locals.get(slot) {
        Some(Value::Number(n)) => Some(*n),
        _ => None,
    };
    let size = read_frame_number(slots.n);
    let y = read_frame_number(slots.y);
    let x = read_frame_number(slots.x);
    let sum = read_frame_number(slots.sum);
    let byte_acc = read_frame_number(slots.byte_acc);
    let bit_num = read_frame_number(slots.bit_num);
    let entry_ready = matches!(
        (size, y, x, sum, byte_acc, bit_num),
        (Some(n), Some(0.0), Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            if n.is_finite() && n.fract() == 0.0 && n > 0.0
    );
    let row =
        MANDELBROT_STRUCTURAL_FULL_TAIL_PRE_GUARD_WITNESS_ROWS.fetch_add(1, Ordering::Relaxed) + 1;
    if entry_ready || row <= 8 || row.is_power_of_two() {
        eprintln!(
            "[mandelbrot-structural-full-tail-pre-guard-witness] row={row} site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} resume_pc={} tail_jump_count={} outer_exit_jump_count={} slots={{n:{},sum:{},y:{},byteAcc:{},bitNum:{},x:{},cr:{},zr:{},zi:{},tr:{},ti:{},i:{}}} entry_ready={entry_ready} execute=false next=P-LEJIT-MANDELBROT-DYNAMIC-LIVEIN-PAYLOAD-2026-09-01",
            witness.resume_pc,
            witness.tail_jump_count,
            witness.outer_exit_jump_count,
            slots.n,
            slots.sum,
            slots.y,
            slots.byte_acc,
            slots.bit_num,
            slots.x,
            slots.cr,
            slots.zr,
            slots.zi,
            slots.tr,
            slots.ti,
            slots.i,
        );
    }
    if entry_ready && runtime_env_truthy("CRUFT_LEJIT_MANDELBROT_FULL_TAIL_BODY_CLASS_WITNESS") {
        eprintln!(
            "[mandelbrot-full-tail-body-class-pre-guard-witness] row={row} site={site_pc} source_entry_pc={source_entry_pc} source_end_pc={source_end_pc} resume_pc={} semantic_slots={{n:{},sum:{},y:{},byteAcc:{},bitNum:{},x:{}}} internal_slots={{n:{},sum:{},y:{},byteAcc:{},bitNum:{},x:{}}} bit_pack_width={} byte_mask={} max_iter={} uses_mandelbrot_escape_constants={} execute=false tierf_blocker=dynamic-livein-consumed-as-constant next=P-LEJIT-MANDELBROT-DYNAMIC-LIVEIN-PAYLOAD-2026-09-01",
            witness.resume_pc,
            slots.n,
            slots.sum,
            slots.y,
            slots.byte_acc,
            slots.bit_num,
            slots.x,
            body_class.internal_n_slot,
            body_class.internal_sum_slot,
            body_class.internal_y_slot,
            body_class.internal_byte_acc_slot,
            body_class.internal_bit_num_slot,
            body_class.internal_x_slot,
            body_class.body_spec.reduction.bit_pack_width,
            body_class.body_spec.reduction.byte_mask,
            body_class.body_spec.predicate.max_iter,
            matches!(
                body_class.body_spec.recurrence.kind,
                rusty_js_jit::GeneratedNumericRecurrenceKind::MandelbrotEscape
            ),
        );
    }
}

fn classify_site338_mandelbrot_escape_bitpack_body(
    bytecode: &[u8],
    entry_pc: usize,
    suffix_exit_pc: usize,
) -> Option<rusty_js_jit::MandelbrotGeneratedFullTailBodySpec> {
    let spec = rusty_js_jit::mandelbrot_generated_full_tail_body_spec();
    if !push_i32_is(bytecode, entry_pc + 87, spec.predicate.max_iter as i32)
        || op_at_pc(bytecode, entry_pc + 92) != Some(Op::Lt)
        || !push_i32_is(
            bytecode,
            suffix_exit_pc + 73,
            spec.reduction.bit_pack_width as i32,
        )
        || op_at_pc(bytecode, suffix_exit_pc + 78) != Some(Op::StrictEq)
        || !push_i32_is(
            bytecode,
            suffix_exit_pc + 90,
            spec.reduction.byte_mask as i32,
        )
        || op_at_pc(bytecode, suffix_exit_pc + 95) != Some(Op::BitAnd)
        || op_at_pc(bytecode, suffix_exit_pc + 102) != Some(Op::UShr)
        || op_at_pc(bytecode, suffix_exit_pc + 140) != Some(Op::ToNumeric)
    {
        return None;
    }
    Some(spec)
}

fn structural_mandelbrot_full_tail_resume_witness(
    bytecode: &[u8],
    suffix_exit_pc: usize,
    entry_pc: usize,
) -> Option<Site338MandelbrotFullTailStructuralWitness> {
    let mut saw_inner_or_row_jump = false;
    let mut resume_pc = None;
    let mut tail_jump_count = 0usize;
    let mut outer_exit_jump_count = 0usize;
    for pc in instruction_pcs(bytecode, suffix_exit_pc, bytecode.len()) {
        if op_at_pc(bytecode, pc) != Some(Op::Jump) {
            continue;
        }
        tail_jump_count += 1;
        let target = jump_target_at(bytecode, pc, Op::Jump)?;
        if target < entry_pc {
            outer_exit_jump_count += 1;
            if saw_inner_or_row_jump {
                resume_pc = Some(pc);
            } else {
                saw_inner_or_row_jump = true;
            }
        }
    }
    Some(Site338MandelbrotFullTailStructuralWitness {
        resume_pc: resume_pc?,
        tail_jump_count,
        outer_exit_jump_count,
    })
}

pub(super) fn site338_neutral_top_level_mandelbrot_x_loop_coordinate(
    bytecode: &[u8],
    entry_pc: usize,
    suffix_exit_pc: usize,
    locals: &[LocalDescriptor],
) -> Option<Site338MandelbrotSlotMap> {
    let slots =
        site338_mandelbrot_neutral_top_level_slot_map_from_locals(locals).or_else(|| {
            structural_neutral_top_level_mandelbrot_slot_map(bytecode, entry_pc, suffix_exit_pc)
        })?;
    let loop_backedge_pc = suffix_exit_pc.checked_sub(5)?;
    if op_at_pc(bytecode, loop_backedge_pc) != Some(Op::Jump)
        || jump_target_at(bytecode, loop_backedge_pc, Op::Jump) != Some(entry_pc)
        || op_at_pc(bytecode, suffix_exit_pc) != Some(Op::LoadLocal)
        || local_operand_at(bytecode, suffix_exit_pc, Op::LoadLocal) != Some(slots.bit_num)
    {
        None
    } else if instruction_pcs(bytecode, suffix_exit_pc, bytecode.len())
        .into_iter()
        .any(|pc| {
            op_at_pc(bytecode, pc) == Some(Op::Jump)
                && jump_target_at(bytecode, pc, Op::Jump).is_some_and(|target| target < entry_pc)
        })
    {
        Some(slots)
    } else {
        None
    }
}

pub(super) fn site338_aligned_mandelbrot_coordinate(
    bytecode: &[u8],
    entry_pc: usize,
    suffix_exit_pc: usize,
    locals: &[LocalDescriptor],
) -> Option<Site338MandelbrotSlotMap> {
    let slots = site338_mandelbrot_slot_map_from_locals(locals)?;
    if entry_pc != 226 || suffix_exit_pc != 605 {
        return None;
    }
    if op_at_pc(bytecode, 338) != Some(Op::JumpIfTrue)
        || jump_target_at(bytecode, 338, Op::JumpIfTrue) != Some(entry_pc)
        || op_at_pc(bytecode, 343) != Some(Op::LoadLocal)
        || local_operand_at(bytecode, 343, Op::LoadLocal) != Some(slots.byte_acc)
        || op_at_pc(bytecode, 502) != Some(Op::Jump)
        || jump_target_at(bytecode, 502, Op::Jump) != Some(130)
        || op_at_pc(bytecode, 600) != Some(Op::Jump)
        || jump_target_at(bytecode, 600, Op::Jump) != Some(51)
    {
        return None;
    }
    Some(slots)
}

pub(super) fn site338_aligned_mandelbrot_update_temp_domain_owned(
    bytecode: &[u8],
    source_entry_pc: usize,
    source_end_pc: usize,
    slot: u16,
    locals: &[LocalDescriptor],
) -> bool {
    site338_aligned_mandelbrot_coordinate(bytecode, source_entry_pc, source_end_pc, locals)
        .is_some()
        && locals
            .get(usize::from(slot))
            .is_some_and(|local| local.name.starts_with("<update."))
        && first_write_before_read_slots(bytecode, source_entry_pc, source_end_pc, &[slot])
            .contains(&slot)
}

pub(super) fn site338_stale_coordinate_local_table_refused(
    site_pc: usize,
    source_entry_pc: usize,
    source_end_pc: usize,
    local_count: usize,
) -> bool {
    site_pc == 338 && source_entry_pc == 226 && source_end_pc == 343 && local_count < 26
}

pub(super) fn site338_mandelbrot_empty_suffix_binding_family(
    source_entry_pc: usize,
    source_end_pc: usize,
) -> bool {
    source_entry_pc == 226 && source_end_pc == 343
}

pub struct Site338MandelbrotFullTailClassifierWitnessSummary {
    pub label: &'static str,
    pub classified: bool,
    pub expected: bool,
}

const FULLTAIL_CLASSIFIER_ENTRY_PC: usize = 279;
const FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC: usize = 396;

fn witness_write_op(bytecode: &mut [u8], pc: usize, op: Op) {
    let mut encoded = Vec::new();
    encode_op(&mut encoded, op);
    bytecode[pc] = encoded[0];
}

fn witness_write_local(bytecode: &mut [u8], pc: usize, op: Op, slot: u16) {
    let mut encoded = Vec::new();
    encode_op(&mut encoded, op);
    encode_u16(&mut encoded, slot);
    bytecode[pc..pc + encoded.len()].copy_from_slice(&encoded);
}

fn witness_write_push_i32(bytecode: &mut [u8], pc: usize, value: i32) {
    let mut encoded = Vec::new();
    encode_op(&mut encoded, Op::PushI32);
    encode_i32(&mut encoded, value);
    bytecode[pc..pc + encoded.len()].copy_from_slice(&encoded);
}

fn witness_write_jump(bytecode: &mut [u8], pc: usize, op: Op, target: usize) {
    let mut encoded = Vec::new();
    encode_op(&mut encoded, op);
    let disp = target as i32 - (pc + encoded.len() + 4) as i32;
    encode_i32(&mut encoded, disp);
    bytecode[pc..pc + encoded.len()].copy_from_slice(&encoded);
}

fn synthetic_fulltail_classifier_bytecode() -> Vec<u8> {
    let mut bytecode = vec![0; 700];
    for pc in 0..bytecode.len() {
        witness_write_op(&mut bytecode, pc, Op::ReturnUndef);
    }

    witness_write_local(&mut bytecode, 104, Op::LoadLocal, 3);
    witness_write_local(&mut bytecode, 107, Op::LoadLocal, 1);
    witness_write_local(&mut bytecode, 183, Op::LoadLocal, 7);
    witness_write_local(&mut bytecode, 186, Op::LoadLocal, 1);
    witness_write_local(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_ENTRY_PC + 5,
        Op::LoadLocal,
        8,
    );
    witness_write_local(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_ENTRY_PC + 9,
        Op::LoadLocal,
        9,
    );
    witness_write_local(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_ENTRY_PC + 13,
        Op::LoadLocal,
        4,
    );
    witness_write_local(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_ENTRY_PC + 29,
        Op::LoadLocal,
        10,
    );
    witness_write_local(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_ENTRY_PC + 38,
        Op::LoadLocal,
        11,
    );
    witness_write_local(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_ENTRY_PC + 41,
        Op::LoadLocal,
        12,
    );
    witness_write_local(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_ENTRY_PC + 62,
        Op::LoadLocal,
        13,
    );
    witness_write_push_i32(&mut bytecode, FULLTAIL_CLASSIFIER_ENTRY_PC + 87, 50);
    witness_write_op(&mut bytecode, FULLTAIL_CLASSIFIER_ENTRY_PC + 92, Op::Lt);

    witness_write_jump(
        &mut bytecode,
        391,
        Op::JumpIfTrue,
        FULLTAIL_CLASSIFIER_ENTRY_PC,
    );
    witness_write_local(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC,
        Op::LoadLocal,
        5,
    );
    witness_write_push_i32(&mut bytecode, FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC + 73, 8);
    witness_write_op(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC + 78,
        Op::StrictEq,
    );
    witness_write_local(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC + 70,
        Op::LoadLocal,
        6,
    );
    witness_write_local(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC + 84,
        Op::LoadLocal,
        2,
    );
    witness_write_push_i32(&mut bytecode, FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC + 90, 255);
    witness_write_op(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC + 95,
        Op::BitAnd,
    );
    witness_write_op(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC + 102,
        Op::UShr,
    );
    witness_write_op(
        &mut bytecode,
        FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC + 140,
        Op::ToNumeric,
    );
    witness_write_jump(&mut bytecode, 555, Op::Jump, 183);
    witness_write_jump(&mut bytecode, 653, Op::Jump, 104);
    bytecode
}

fn synthetic_fulltail_classifier_classifies(bytecode: &[u8]) -> bool {
    site338_neutral_top_level_mandelbrot_full_tail_body_class_witness(
        bytecode,
        FULLTAIL_CLASSIFIER_ENTRY_PC,
        FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC,
        &[],
    )
    .is_some()
}

pub fn site338_mandelbrot_fulltail_classifier_witness_summary(
) -> Vec<Site338MandelbrotFullTailClassifierWitnessSummary> {
    let mut rows = Vec::new();
    let positive = synthetic_fulltail_classifier_bytecode();
    rows.push(Site338MandelbrotFullTailClassifierWitnessSummary {
        label: "positive-mandelbrot-escape-bitpack",
        classified: synthetic_fulltail_classifier_classifies(&positive),
        expected: true,
    });

    for (pc, value, label) in [
        (FULLTAIL_CLASSIFIER_ENTRY_PC + 87, 49, "mutated-max-iter"),
        (
            FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC + 73,
            7,
            "mutated-pack-width",
        ),
        (
            FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC + 90,
            127,
            "mutated-byte-mask",
        ),
    ] {
        let mut bytecode = synthetic_fulltail_classifier_bytecode();
        witness_write_push_i32(&mut bytecode, pc, value);
        rows.push(Site338MandelbrotFullTailClassifierWitnessSummary {
            label,
            classified: synthetic_fulltail_classifier_classifies(&bytecode),
            expected: false,
        });
    }

    let mut suffix_control = synthetic_fulltail_classifier_bytecode();
    witness_write_op(
        &mut suffix_control,
        FULLTAIL_CLASSIFIER_SUFFIX_EXIT_PC + 102,
        Op::BitAnd,
    );
    rows.push(Site338MandelbrotFullTailClassifierWitnessSummary {
        label: "mutated-suffix-shift",
        classified: synthetic_fulltail_classifier_classifies(&suffix_control),
        expected: false,
    });

    rows
}

pub fn lejit_mandelbrot_fulltail_classifier_witness_summary(
) -> Vec<Site338MandelbrotFullTailClassifierWitnessSummary> {
    site338_mandelbrot_fulltail_classifier_witness_summary()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusty_js_bytecode::op::{encode_i32, encode_op, encode_u16};

    const ENTRY_PC: usize = 279;
    const SUFFIX_EXIT_PC: usize = 396;

    fn write_op(bytecode: &mut [u8], pc: usize, op: Op) {
        let mut encoded = Vec::new();
        encode_op(&mut encoded, op);
        bytecode[pc] = encoded[0];
    }

    fn write_local(bytecode: &mut [u8], pc: usize, op: Op, slot: u16) {
        let mut encoded = Vec::new();
        encode_op(&mut encoded, op);
        encode_u16(&mut encoded, slot);
        bytecode[pc..pc + encoded.len()].copy_from_slice(&encoded);
    }

    fn write_push_i32(bytecode: &mut [u8], pc: usize, value: i32) {
        let mut encoded = Vec::new();
        encode_op(&mut encoded, Op::PushI32);
        encode_i32(&mut encoded, value);
        bytecode[pc..pc + encoded.len()].copy_from_slice(&encoded);
    }

    fn write_jump(bytecode: &mut [u8], pc: usize, op: Op, target: usize) {
        let mut encoded = Vec::new();
        encode_op(&mut encoded, op);
        let disp = target as i32 - (pc + encoded.len() + 4) as i32;
        encode_i32(&mut encoded, disp);
        bytecode[pc..pc + encoded.len()].copy_from_slice(&encoded);
    }

    fn synthetic_fulltail_bytecode() -> Vec<u8> {
        let mut bytecode = vec![0; 700];
        for pc in 0..bytecode.len() {
            write_op(&mut bytecode, pc, Op::ReturnUndef);
        }

        write_local(&mut bytecode, 104, Op::LoadLocal, 3);
        write_local(&mut bytecode, 107, Op::LoadLocal, 1);
        write_local(&mut bytecode, 183, Op::LoadLocal, 7);
        write_local(&mut bytecode, 186, Op::LoadLocal, 1);
        write_local(&mut bytecode, ENTRY_PC + 5, Op::LoadLocal, 8);
        write_local(&mut bytecode, ENTRY_PC + 9, Op::LoadLocal, 9);
        write_local(&mut bytecode, ENTRY_PC + 13, Op::LoadLocal, 4);
        write_local(&mut bytecode, ENTRY_PC + 29, Op::LoadLocal, 10);
        write_local(&mut bytecode, ENTRY_PC + 38, Op::LoadLocal, 11);
        write_local(&mut bytecode, ENTRY_PC + 41, Op::LoadLocal, 12);
        write_local(&mut bytecode, ENTRY_PC + 62, Op::LoadLocal, 13);
        write_push_i32(&mut bytecode, ENTRY_PC + 87, 50);
        write_op(&mut bytecode, ENTRY_PC + 92, Op::Lt);

        write_jump(&mut bytecode, 391, Op::JumpIfTrue, ENTRY_PC);
        write_local(&mut bytecode, SUFFIX_EXIT_PC, Op::LoadLocal, 5);
        write_push_i32(&mut bytecode, SUFFIX_EXIT_PC + 73, 8);
        write_op(&mut bytecode, SUFFIX_EXIT_PC + 78, Op::StrictEq);
        write_local(&mut bytecode, SUFFIX_EXIT_PC + 70, Op::LoadLocal, 6);
        write_local(&mut bytecode, SUFFIX_EXIT_PC + 84, Op::LoadLocal, 2);
        write_push_i32(&mut bytecode, SUFFIX_EXIT_PC + 90, 255);
        write_op(&mut bytecode, SUFFIX_EXIT_PC + 95, Op::BitAnd);
        write_op(&mut bytecode, SUFFIX_EXIT_PC + 102, Op::UShr);
        write_op(&mut bytecode, SUFFIX_EXIT_PC + 140, Op::ToNumeric);
        write_jump(&mut bytecode, 555, Op::Jump, 183);
        write_jump(&mut bytecode, 653, Op::Jump, 104);
        bytecode
    }

    #[test]
    fn fulltail_body_classifier_accepts_proved_escape_bitpack_skeleton() {
        let bytecode = synthetic_fulltail_bytecode();
        let (_, witness, body) = site338_neutral_top_level_mandelbrot_full_tail_body_class_witness(
            &bytecode,
            ENTRY_PC,
            SUFFIX_EXIT_PC,
            &[],
        )
        .expect("synthetic skeleton should classify");

        assert_eq!(witness.resume_pc, 653);
        assert_eq!(
            body.body_spec.recurrence.kind,
            rusty_js_jit::GeneratedNumericRecurrenceKind::MandelbrotEscape
        );
        assert_eq!(body.body_spec.predicate.max_iter, 50);
        assert_eq!(body.body_spec.reduction.bit_pack_width, 8);
        assert_eq!(body.body_spec.reduction.byte_mask, 255);
    }

    #[test]
    fn fulltail_body_classifier_refuses_perturbed_recurrence_literals() {
        let cases = [
            (ENTRY_PC + 87, 49, "max-iter"),
            (SUFFIX_EXIT_PC + 73, 7, "pack-width"),
            (SUFFIX_EXIT_PC + 90, 127, "byte-mask"),
        ];
        for (pc, value, label) in cases {
            let mut bytecode = synthetic_fulltail_bytecode();
            write_push_i32(&mut bytecode, pc, value);
            assert!(
                site338_neutral_top_level_mandelbrot_full_tail_body_class_witness(
                    &bytecode,
                    ENTRY_PC,
                    SUFFIX_EXIT_PC,
                    &[],
                )
                .is_none(),
                "perturbed {label} must not classify as MandelbrotEscape"
            );
        }
    }

    #[test]
    fn fulltail_body_classifier_refuses_perturbed_suffix_control() {
        let mut bytecode = synthetic_fulltail_bytecode();
        write_op(&mut bytecode, SUFFIX_EXIT_PC + 102, Op::BitAnd);

        assert!(
            site338_neutral_top_level_mandelbrot_full_tail_body_class_witness(
                &bytecode,
                ENTRY_PC,
                SUFFIX_EXIT_PC,
                &[],
            )
            .is_none(),
            "non-UShr suffix must not classify as the current bit-pack body"
        );
    }
}
