use super::{Runtime, RuntimeError};
use crate::value::Value;

pub(super) fn seed_math_random_state() -> u64 {
    let mut bytes = [0u8; 8];
    if rusty_web_crypto::get_random_values(&mut bytes).is_ok() {
        let seed = u64::from_le_bytes(bytes);
        if seed != 0 {
            return seed;
        }
    }
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E37_79B9_7F4A_7C15);
    let thread_tag = format!("{:?}", std::thread::current().id())
        .bytes()
        .fold(0u64, |acc, b| acc.rotate_left(5) ^ b as u64);
    let seed = nanos ^ thread_tag ^ 0x9E37_79B9_7F4A_7C15;
    if seed == 0 {
        0xA076_1D64_78BD_642F
    } else {
        seed
    }
}

pub(super) fn math_random_next_u64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Runtime {

    pub fn math_random_via(&mut self) -> Result<Value, RuntimeError> {

        if self.timetravel {
            self.tt_rng_state = self
                .tt_rng_state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);

            let bits = self.tt_rng_state >> 11;
            return Ok(Value::Number(bits as f64 / (1u64 << 53) as f64));
        }
        let next = math_random_next_u64(&mut self.math_random_state);
        let bits = next >> 11;
        Ok(Value::Number(bits as f64 / (1u64 << 53) as f64))
    }
}
