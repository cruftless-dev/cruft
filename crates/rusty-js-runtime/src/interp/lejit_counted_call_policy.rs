#[derive(Clone, Copy, Debug)]
pub(crate) struct Roles {
    pub callee: usize,
    pub argument: usize,
    pub bound: usize,
    pub induction: usize,
}

impl Roles {
    pub fn ready(
        self,
        payload: &[usize],
        objects: &[usize],
        numbers: &[usize],
        storeback: &[usize],
        stable_binding: impl Fn(usize) -> bool,
    ) -> bool {
        let roles = [self.callee, self.argument, self.bound, self.induction];
        roles
            .iter()
            .enumerate()
            .all(|(i, slot)| !roles[..i].contains(slot))
            && payload.len() == 4
            && roles
                .iter()
                .all(|slot| payload.contains(slot) && stable_binding(*slot))
            && objects.len() == 2
            && objects.contains(&self.callee)
            && objects.contains(&self.argument)
            && numbers.len() == 2
            && numbers.contains(&self.bound)
            && numbers.contains(&self.induction)
            && storeback == [self.induction]
    }
}

pub(crate) fn exception_induction(initial: f64, prefix: u64, recovered: i64) -> Option<f64> {
    let expected = initial + prefix as f64;
    (initial.is_finite()
        && initial.fract() == 0.0
        && initial.abs() <= 9_007_199_254_740_991.0
        && prefix <= 9_007_199_254_740_991
        && expected.abs() <= 9_007_199_254_740_991.0
        && recovered as f64 == expected)
        .then_some(expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exception_packet_commits_exact_completed_prefix() {
        assert_eq!(exception_induction(1000.0, 0, 1000), Some(1000.0));
        assert_eq!(exception_induction(1000.0, 499, 1499), Some(1499.0));
        assert_eq!(exception_induction(1000.0, 499, 1000), None);
        for initial in [f64::NAN, f64::INFINITY, 1.5, 9_007_199_254_740_992.0] {
            assert_eq!(exception_induction(initial, 0, 0), None);
        }
        assert_eq!(exception_induction(9_007_199_254_740_991.0, 1, 0), None);
        assert_eq!(exception_induction(0.0, u64::MAX, -1), None);
    }

    #[test]
    fn roles_not_counts_license_publication() {
        let roles = Roles {
            callee: 2,
            argument: 5,
            bound: 9,
            induction: 12,
        };
        let ready =
            |p: &[usize], o: &[usize], n: &[usize], s: &[usize]| roles.ready(p, o, n, s, |_| true);
        assert!(ready(&[2, 5, 9, 12], &[2, 5], &[9, 12], &[12]));
        assert!(ready(&[12, 9, 5, 2], &[5, 2], &[12, 9], &[12]));
        assert!(!ready(&[2, 5, 9, 13], &[2, 5], &[9, 13], &[13]));
        assert!(!ready(&[2, 5, 9, 12], &[2, 9], &[5, 12], &[12]));
        assert!(!ready(&[2, 5, 9, 12], &[2, 5], &[9, 12], &[9]));
        assert!(!ready(&[2, 5, 9, 12, 13], &[2, 5], &[9, 12], &[12]));
        for unstable in [2, 5, 9, 12] {
            assert!(
                !roles.ready(&[2, 5, 9, 12], &[2, 5], &[9, 12], &[12], |slot| slot
                    != unstable)
            );
        }
        assert!(!Roles {
            argument: 2,
            ..roles
        }
        .ready(&[2, 2, 9, 12], &[2, 2], &[9, 12], &[12], |_| true));
    }
}
