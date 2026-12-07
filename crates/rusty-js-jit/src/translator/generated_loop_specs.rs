#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MandelbrotGeneratedFullTailAbiSlots {
    pub n: i32,
    pub sum: i32,
    pub y: i32,
    pub byte_acc: i32,
    pub bit_num: i32,
    pub x: i32,
}

impl MandelbrotGeneratedFullTailAbiSlots {
    pub const NEUTRAL_TOP_LEVEL: Self = Self {
        n: 1,
        sum: 2,
        y: 3,
        byte_acc: 5,
        bit_num: 6,
        x: 7,
    };

    pub(super) fn as_live_slots(self) -> Vec<usize> {
        [
            self.n,
            self.sum,
            self.y,
            self.byte_acc,
            self.bit_num,
            self.x,
        ]
        .into_iter()
        .map(|slot| slot as usize)
        .collect()
    }

    pub(super) fn as_storeback_slots(self) -> Vec<usize> {
        [self.sum, self.y, self.byte_acc, self.bit_num, self.x]
            .into_iter()
            .map(|slot| slot as usize)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GeneratedFullTailInductionSpec {
    pub row_scale_numerator: u32,
    pub row_offset: i32,
    pub column_scale_numerator: u32,
    pub column_offset_numerator: i32,
    pub column_offset_denominator: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GeneratedNumericRecurrenceKind {
    MandelbrotEscape,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GeneratedNumericRecurrenceSpec {
    pub kind: GeneratedNumericRecurrenceKind,
    pub state_lanes: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GeneratedBoundedPredicateSpec {
    pub max_iter: u32,
    pub escape_radius_squared: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GeneratedBitPackReductionSpec {
    pub bit_pack_width: u32,
    pub byte_mask: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MandelbrotGeneratedFullTailBodySpec {
    pub induction: GeneratedFullTailInductionSpec,
    pub recurrence: GeneratedNumericRecurrenceSpec,
    pub predicate: GeneratedBoundedPredicateSpec,
    pub reduction: GeneratedBitPackReductionSpec,
}

impl MandelbrotGeneratedFullTailBodySpec {
    pub const MANDELBROT_ESCAPE_BITPACK: Self = Self {
        induction: GeneratedFullTailInductionSpec {
            row_scale_numerator: 2,
            row_offset: -1,
            column_scale_numerator: 2,
            column_offset_numerator: -3,
            column_offset_denominator: 2,
        },
        recurrence: GeneratedNumericRecurrenceSpec {
            kind: GeneratedNumericRecurrenceKind::MandelbrotEscape,
            state_lanes: 4,
        },
        predicate: GeneratedBoundedPredicateSpec {
            max_iter: 50,
            escape_radius_squared: 4,
        },
        reduction: GeneratedBitPackReductionSpec {
            bit_pack_width: 8,
            byte_mask: 255,
        },
    };
}

pub fn mandelbrot_generated_full_tail_body_spec() -> MandelbrotGeneratedFullTailBodySpec {
    MandelbrotGeneratedFullTailBodySpec::MANDELBROT_ESCAPE_BITPACK
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Site119RangeMembershipGeneratedLoopSpec {
    pub code_slot: u16,
    pub set_slot: u16,
    pub pos_slot: u16,
    pub index_slot: u16,
    pub range_pair_stride: usize,
}

impl Site119RangeMembershipGeneratedLoopSpec {
    pub const ACORN_ASTRAL_SITE119: Self = Self {
        code_slot: 0,
        set_slot: 1,
        pos_slot: 2,
        index_slot: 3,
        range_pair_stride: 2,
    };

    pub fn live_slots(self) -> [u16; 4] {
        [
            self.code_slot,
            self.set_slot,
            self.pos_slot,
            self.index_slot,
        ]
    }

    pub fn storeback_slots(self) -> [u16; 2] {
        [self.pos_slot, self.index_slot]
    }

    pub fn execute_raw_slice_for_test(
        self,
        set: &[f64],
        code: f64,
        pos: f64,
        index: f64,
    ) -> Option<bool> {
        let code = site119_safe_integer_f64(code)?;
        let mut pos = site119_safe_integer_f64(pos)?;
        let mut i = site119_exact_usize_f64(index)?;
        loop {
            if i >= set.len() {
                return Some(false);
            }
            let lower_delta = site119_safe_integer_f64(*set.get(i)?)?;
            pos = pos.checked_add(lower_delta)?;
            if pos > code {
                return Some(false);
            }
            let upper_delta = site119_safe_integer_f64(*set.get(i.checked_add(1)?)?)?;
            pos = pos.checked_add(upper_delta)?;
            if pos >= code {
                return Some(true);
            }
            i = i.checked_add(self.range_pair_stride)?;
        }
    }
}

pub fn site119_range_membership_generated_loop_spec() -> Site119RangeMembershipGeneratedLoopSpec {
    Site119RangeMembershipGeneratedLoopSpec::ACORN_ASTRAL_SITE119
}

fn site119_safe_integer_f64(number: f64) -> Option<i64> {
    if !number.is_finite()
        || number.fract() != 0.0
        || number < -9_007_199_254_740_992.0
        || number > 9_007_199_254_740_992.0
    {
        return None;
    }
    Some(number as i64)
}

fn site119_exact_usize_f64(number: f64) -> Option<usize> {
    if !number.is_finite() || number < 0.0 || number.fract() != 0.0 {
        return None;
    }
    let index = number as usize;
    ((index as f64) == number).then_some(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mandelbrot_generated_full_tail_body_spec_names_current_non_general_body() {
        let spec = mandelbrot_generated_full_tail_body_spec();
        assert_eq!(spec.reduction.bit_pack_width, 8);
        assert_eq!(spec.reduction.byte_mask, 255);
        assert_eq!(spec.predicate.max_iter, 50);
        assert_eq!(spec.predicate.escape_radius_squared, 4);
        assert_eq!(spec.induction.row_scale_numerator, 2);
        assert_eq!(spec.induction.row_offset, -1);
        assert_eq!(spec.induction.column_scale_numerator, 2);
        assert_eq!(spec.induction.column_offset_numerator, -3);
        assert_eq!(spec.induction.column_offset_denominator, 2);
        assert_eq!(
            spec.recurrence.kind,
            GeneratedNumericRecurrenceKind::MandelbrotEscape
        );
        assert_eq!(spec.recurrence.state_lanes, 4);
    }

    #[test]
    fn site119_generated_range_membership_spec_names_acorn_contract() {
        let spec = site119_range_membership_generated_loop_spec();
        assert_eq!(
            spec,
            Site119RangeMembershipGeneratedLoopSpec::ACORN_ASTRAL_SITE119
        );
        assert_eq!(spec.live_slots(), [0, 1, 2, 3]);
        assert_eq!(spec.storeback_slots(), [2, 3]);
        assert_eq!(spec.range_pair_stride, 2);
    }

    #[test]
    fn site119_generated_range_membership_spec_matches_raw_slice_semantics() {
        let spec = site119_range_membership_generated_loop_spec();
        let set = [10.0, 5.0, 20.0, 5.0];

        assert_eq!(
            spec.execute_raw_slice_for_test(&set, 12.0, 0.0, 0.0),
            Some(true),
            "upper delta crosses code after the first admitted range"
        );
        assert_eq!(
            spec.execute_raw_slice_for_test(&set, 9.0, 0.0, 0.0),
            Some(false),
            "lower delta steps past code before an upper bound can match"
        );
        assert_eq!(
            spec.execute_raw_slice_for_test(&set, 41.0, 0.0, 0.0),
            Some(false),
            "loop exhausts the raw range slice without membership"
        );
        assert_eq!(
            spec.execute_raw_slice_for_test(&set, 24.0, 0.0, 2.0),
            Some(true),
            "nonzero i live-in starts at the selected range pair"
        );
        assert_eq!(
            spec.execute_raw_slice_for_test(&set, 12.5, 0.0, 0.0),
            None,
            "code live-in must preserve safe-integer semantics"
        );
        assert_eq!(
            spec.execute_raw_slice_for_test(&[10.0, f64::NAN], 12.0, 0.0, 0.0),
            None,
            "range deltas must preserve safe-integer semantics"
        );
        assert_eq!(
            spec.execute_raw_slice_for_test(&set, 12.0, 0.0, -1.0),
            None,
            "index live-in must be an exact usize"
        );
    }
}
