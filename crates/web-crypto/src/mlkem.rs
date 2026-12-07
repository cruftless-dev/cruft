
#![allow(dead_code)]

use crate::{sha3_256, sha3_512, Shake128, Shake256};

pub const ML_KEM_N: usize = 256;
pub const ML_KEM_Q: i32 = 3329;
pub const ML_KEM_768_K: usize = 3;
pub const ML_KEM_768_ENCRYPTION_KEY_BYTES: usize = 1184;
pub const ML_KEM_768_DECRYPTION_KEY_BYTES: usize = 1152;
pub const ML_KEM_768_CIPHERTEXT_BYTES: usize = 1088;
pub const ML_KEM_768_DECAPSULATION_KEY_BYTES: usize = 2400;
pub(crate) const TLS_GROUP_X25519_MLKEM768: u16 = 0x11ec;
pub(crate) const X25519_MLKEM768_CLIENT_SHARE_BYTES: usize = 1216;
pub(crate) const X25519_MLKEM768_SERVER_SHARE_BYTES: usize = 1120;
pub(crate) const X25519_MLKEM768_SHARED_SECRET_BYTES: usize = 64;

pub type MlKemPolynomial = [i16; ML_KEM_N];

#[derive(PartialEq, Eq)]
pub(crate) struct MlKem768PkeKeyPair {
    pub encryption_key: [u8; ML_KEM_768_ENCRYPTION_KEY_BYTES],
    pub decryption_key: [u8; ML_KEM_768_DECRYPTION_KEY_BYTES],
}

impl MlKem768PkeKeyPair {

    fn into_key_material(
        mut self,
    ) -> (
        [u8; ML_KEM_768_ENCRYPTION_KEY_BYTES],
        [u8; ML_KEM_768_DECRYPTION_KEY_BYTES],
    ) {
        (
            std::mem::replace(
                &mut self.encryption_key,
                [0u8; ML_KEM_768_ENCRYPTION_KEY_BYTES],
            ),
            std::mem::replace(
                &mut self.decryption_key,
                [0u8; ML_KEM_768_DECRYPTION_KEY_BYTES],
            ),
        )
    }

    fn zeroize(&mut self) {
        crate::zeroize_bytes(&mut self.encryption_key);
        crate::zeroize_bytes(&mut self.decryption_key);
    }
}

impl Drop for MlKem768PkeKeyPair {
    fn drop(&mut self) {
        self.zeroize();
    }
}

#[derive(PartialEq, Eq)]
pub(crate) struct MlKem768KeyPair {
    pub encapsulation_key: [u8; ML_KEM_768_ENCRYPTION_KEY_BYTES],
    pub decapsulation_key: [u8; ML_KEM_768_DECAPSULATION_KEY_BYTES],
}

impl MlKem768KeyPair {
    fn zeroize(&mut self) {
        crate::zeroize_bytes(&mut self.encapsulation_key);
        crate::zeroize_bytes(&mut self.decapsulation_key);
    }
}

impl Drop for MlKem768KeyPair {
    fn drop(&mut self) {
        self.zeroize();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MlKemError {
    InvalidCenteredBinomialInput,
    InvalidBitWidth,
    InvalidByteEncodingLength,
    CoefficientOutOfRange,
    InvalidMessageLength,
    InvalidKeyLength,
    InvalidEncapsulationKey,
    InvalidCiphertextLength,
    InvalidHybridShareLength,
    RandomnessUnavailable,
    InvalidHybridX25519SharedSecret,
}

pub struct X25519MlKem768SharedSecret([u8; X25519_MLKEM768_SHARED_SECRET_BYTES]);

impl X25519MlKem768SharedSecret {
    fn new(bytes: [u8; X25519_MLKEM768_SHARED_SECRET_BYTES]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; X25519_MLKEM768_SHARED_SECRET_BYTES] {
        &self.0
    }

    fn zeroize(&mut self) {
        crate::zeroize_bytes(&mut self.0);
    }
}

impl Drop for X25519MlKem768SharedSecret {
    fn drop(&mut self) {
        self.zeroize();
    }
}

pub struct X25519MlKem768ClientKeyShare {
    kem: MlKem768KeyPair,
    x25519_scalar: [u8; 32],
    public_share: [u8; X25519_MLKEM768_CLIENT_SHARE_BYTES],
}

impl X25519MlKem768ClientKeyShare {
    pub const GROUP: u16 = TLS_GROUP_X25519_MLKEM768;

    pub fn generate() -> Result<Self, MlKemError> {
        let mut d = Wiped::new([0u8; 32]);
        let mut z = Wiped::new([0u8; 32]);
        let mut x25519_scalar = Wiped::new([0u8; 32]);
        if crate::get_random_values(&mut d[..]).is_err() {
            return Err(MlKemError::RandomnessUnavailable);
        }
        if crate::get_random_values(&mut z[..]).is_err() {
            return Err(MlKemError::RandomnessUnavailable);
        }
        if crate::get_random_values(&mut x25519_scalar[..]).is_err() {
            return Err(MlKemError::RandomnessUnavailable);
        }

        let kem = mlkem768_keygen_internal(&d, &z);
        let x25519_public: [u8; 32] = crate::x25519_base(&x25519_scalar[..])
            .try_into()
            .expect("x25519 base multiplication has a fixed 32-byte result");
        let public_share =
            encode_x25519_mlkem768_client_share(&kem.encapsulation_key, &x25519_public);
        Ok(Self {
            kem,
            x25519_scalar: x25519_scalar.into_bytes(),
            public_share,
        })
    }

    pub fn public_share(&self) -> &[u8; X25519_MLKEM768_CLIENT_SHARE_BYTES] {
        &self.public_share
    }

    pub fn shared_secret(
        &self,
        server_share: &[u8],
    ) -> Result<X25519MlKem768SharedSecret, MlKemError> {
        let (ciphertext, x25519_public) = decode_x25519_mlkem768_server_share(server_share)?;
        let x25519_secret = Wiped::new(crate::x25519_fixed(&self.x25519_scalar, &x25519_public));
        if crate::x25519_all_zero_mask(&x25519_secret) == 0xff {
            return Err(MlKemError::InvalidHybridX25519SharedSecret);
        }
        let mlkem_secret = mlkem768_decaps_internal(&self.kem.decapsulation_key, &ciphertext)?;
        let combined = combine_x25519_mlkem768_shared_secrets(&mlkem_secret, &x25519_secret);
        Ok(combined)
    }

    fn zeroize(&mut self) {
        self.kem.zeroize();
        crate::zeroize_bytes(&mut self.x25519_scalar);
    }
}

impl Drop for X25519MlKem768ClientKeyShare {
    fn drop(&mut self) {
        self.zeroize();
    }
}

pub struct X25519MlKem768ServerKeyShare {
    public_share: [u8; X25519_MLKEM768_SERVER_SHARE_BYTES],
    shared_secret: X25519MlKem768SharedSecret,
}

impl X25519MlKem768ServerKeyShare {
    pub fn respond(client_share: &[u8]) -> Result<Self, MlKemError> {
        let (encapsulation_key, client_x25519_public) =
            decode_x25519_mlkem768_client_share(client_share)?;
        let encapsulation_key = Wiped::new(encapsulation_key);
        if let Err(error) = mlkem768_encapsulation_key_check(&encapsulation_key[..]) {
            return Err(error);
        }

        let mut message = Wiped::new([0u8; 32]);
        let mut x25519_scalar = Wiped::new([0u8; 32]);
        if crate::get_random_values(&mut message[..]).is_err()
            || crate::get_random_values(&mut x25519_scalar[..]).is_err()
        {
            return Err(MlKemError::RandomnessUnavailable);
        }

        let x25519_secret = Wiped::new(crate::x25519_fixed(&*x25519_scalar, &client_x25519_public));
        if crate::x25519_all_zero_mask(&x25519_secret) == 0xff {
            return Err(MlKemError::InvalidHybridX25519SharedSecret);
        }
        let (mlkem_secret, ciphertext) =
            mlkem768_encaps_internal(&encapsulation_key[..], &message)?;
        let x25519_public: [u8; 32] = crate::x25519_base(&x25519_scalar[..])
            .try_into()
            .expect("x25519 base multiplication has a fixed 32-byte result");
        let public_share = encode_x25519_mlkem768_server_share(&ciphertext, &x25519_public);
        let shared_secret = combine_x25519_mlkem768_shared_secrets(&mlkem_secret, &x25519_secret);
        Ok(Self {
            public_share,
            shared_secret,
        })
    }

    pub fn public_share(&self) -> &[u8; X25519_MLKEM768_SERVER_SHARE_BYTES] {
        &self.public_share
    }

    pub fn shared_secret(&self) -> &X25519MlKem768SharedSecret {
        &self.shared_secret
    }

    fn zeroize(&mut self) {
        self.shared_secret.zeroize();
    }
}

impl Drop for X25519MlKem768ServerKeyShare {
    fn drop(&mut self) {
        self.zeroize();
    }
}

pub(crate) fn encode_x25519_mlkem768_client_share(
    encapsulation_key: &[u8; ML_KEM_768_ENCRYPTION_KEY_BYTES],
    x25519_public: &[u8; 32],
) -> [u8; X25519_MLKEM768_CLIENT_SHARE_BYTES] {
    let mut share = [0u8; X25519_MLKEM768_CLIENT_SHARE_BYTES];
    share[..ML_KEM_768_ENCRYPTION_KEY_BYTES].copy_from_slice(encapsulation_key);
    share[ML_KEM_768_ENCRYPTION_KEY_BYTES..].copy_from_slice(x25519_public);
    share
}

pub(crate) fn decode_x25519_mlkem768_client_share(
    share: &[u8],
) -> Result<([u8; ML_KEM_768_ENCRYPTION_KEY_BYTES], [u8; 32]), MlKemError> {
    if share.len() != X25519_MLKEM768_CLIENT_SHARE_BYTES {
        return Err(MlKemError::InvalidHybridShareLength);
    }
    let mut encapsulation_key = [0u8; ML_KEM_768_ENCRYPTION_KEY_BYTES];
    let mut x25519_public = [0u8; 32];
    encapsulation_key.copy_from_slice(&share[..ML_KEM_768_ENCRYPTION_KEY_BYTES]);
    x25519_public.copy_from_slice(&share[ML_KEM_768_ENCRYPTION_KEY_BYTES..]);
    Ok((encapsulation_key, x25519_public))
}

pub(crate) fn encode_x25519_mlkem768_server_share(
    ciphertext: &[u8; ML_KEM_768_CIPHERTEXT_BYTES],
    x25519_public: &[u8; 32],
) -> [u8; X25519_MLKEM768_SERVER_SHARE_BYTES] {
    let mut share = [0u8; X25519_MLKEM768_SERVER_SHARE_BYTES];
    share[..ML_KEM_768_CIPHERTEXT_BYTES].copy_from_slice(ciphertext);
    share[ML_KEM_768_CIPHERTEXT_BYTES..].copy_from_slice(x25519_public);
    share
}

pub(crate) fn decode_x25519_mlkem768_server_share(
    share: &[u8],
) -> Result<([u8; ML_KEM_768_CIPHERTEXT_BYTES], [u8; 32]), MlKemError> {
    if share.len() != X25519_MLKEM768_SERVER_SHARE_BYTES {
        return Err(MlKemError::InvalidHybridShareLength);
    }
    let mut ciphertext = [0u8; ML_KEM_768_CIPHERTEXT_BYTES];
    let mut x25519_public = [0u8; 32];
    ciphertext.copy_from_slice(&share[..ML_KEM_768_CIPHERTEXT_BYTES]);
    x25519_public.copy_from_slice(&share[ML_KEM_768_CIPHERTEXT_BYTES..]);
    Ok((ciphertext, x25519_public))
}

pub(crate) fn combine_x25519_mlkem768_shared_secrets(
    mlkem_secret: &[u8; 32],
    x25519_secret: &[u8; 32],
) -> X25519MlKem768SharedSecret {
    let mut shared_secret = [0u8; X25519_MLKEM768_SHARED_SECRET_BYTES];
    shared_secret[..32].copy_from_slice(mlkem_secret);
    shared_secret[32..].copy_from_slice(x25519_secret);
    X25519MlKem768SharedSecret::new(shared_secret)
}

#[inline(never)]
fn mod_q(value: i32) -> i16 {

    const BARRETT_RECIPROCAL: i64 = 20_159;
    let quotient = ((value as i64 * BARRETT_RECIPROCAL + (1 << 25)) >> 26) as i64;
    let mut reduced = value as i64 - quotient * ML_KEM_Q as i64;
    for _ in 0..8 {
        let negative_mask = reduced >> 63;
        reduced += ML_KEM_Q as i64 & negative_mask;
        let at_least_modulus_mask = !((reduced - ML_KEM_Q as i64) >> 63);
        reduced -= ML_KEM_Q as i64 & at_least_modulus_mask;
    }
    reduced as i16
}

fn mod_pow(mut base: i32, mut exponent: u32) -> i16 {
    let mut result = 1i32;
    while exponent != 0 {
        if exponent & 1 == 1 {
            result = mod_q(result * base) as i32;
        }
        base = mod_q(base * base) as i32;
        exponent >>= 1;
    }
    result as i16
}

fn bit_reverse_7(value: usize) -> u32 {
    debug_assert!(value < 128);
    let mut value = value as u32;
    let mut reversed = 0u32;
    for _ in 0..7 {
        reversed = (reversed << 1) | (value & 1);
        value >>= 1;
    }
    reversed
}

fn zeta(index: usize) -> i16 {
    mod_pow(17, bit_reverse_7(index))
}

fn validate_bit_width(bits: usize) -> Result<(), MlKemError> {
    if (1..=12).contains(&bits) {
        Ok(())
    } else {
        Err(MlKemError::InvalidBitWidth)
    }
}

pub fn byte_encode(input: &MlKemPolynomial, bits: usize) -> Result<Vec<u8>, MlKemError> {
    validate_bit_width(bits)?;
    let modulus = if bits == 12 { ML_KEM_Q } else { 1 << bits };
    if input
        .iter()
        .any(|&coefficient| coefficient < 0 || coefficient as i32 >= modulus)
    {
        return Err(MlKemError::CoefficientOutOfRange);
    }

    Ok(byte_encode_unchecked(input, bits))
}

fn byte_encode_unchecked(input: &MlKemPolynomial, bits: usize) -> Vec<u8> {
    let mut output = vec![0u8; 32 * bits];
    for (index, &coefficient) in input.iter().enumerate() {
        let coefficient = coefficient as u16;
        for bit in 0..bits {
            let offset = index * bits + bit;
            output[offset / 8] |= (((coefficient >> bit) & 1) as u8) << (offset % 8);
        }
    }
    output
}

pub fn byte_decode(input: &[u8], bits: usize) -> Result<MlKemPolynomial, MlKemError> {
    validate_bit_width(bits)?;
    if input.len() != 32 * bits {
        return Err(MlKemError::InvalidByteEncodingLength);
    }

    let mut output = [0i16; ML_KEM_N];
    for (index, destination) in output.iter_mut().enumerate() {
        let mut coefficient = 0i32;
        for bit in 0..bits {
            let offset = index * bits + bit;
            coefficient |= (((input[offset / 8] >> (offset % 8)) & 1) as i32) << bit;
        }
        *destination = if bits == 12 {
            mod_q(coefficient)
        } else {
            coefficient as i16
        };
    }
    Ok(output)
}

fn compress_coefficient(value: i16, bits: usize) -> i16 {
    let scale = 1i32 << bits;
    let numerator = value as i64 * scale as i64 + (ML_KEM_Q / 2) as i64;
    (reciprocal_divide_by_q(numerator) as i32 & (scale - 1)) as i16
}

fn decompress_coefficient(value: i16, bits: usize) -> i16 {
    let scale = 1i32 << bits;
    ((ML_KEM_Q * value as i32 + scale / 2) >> bits) as i16
}

#[inline(never)]
fn reciprocal_divide_by_q(value: i64) -> i64 {
    const BARRETT_RECIPROCAL: i64 = 20_159;
    let mut quotient = (value * BARRETT_RECIPROCAL + (1 << 25)) >> 26;
    let mut remainder = value - quotient * ML_KEM_Q as i64;

    for _ in 0..2 {
        let negative_mask = remainder >> 63;
        quotient += negative_mask;
        remainder += ML_KEM_Q as i64 & negative_mask;
        let at_least_modulus_mask = !((remainder - ML_KEM_Q as i64) >> 63);
        quotient -= at_least_modulus_mask & 1;
        remainder -= ML_KEM_Q as i64 & at_least_modulus_mask;
    }
    quotient
}

pub fn mlkem_h(input: &[u8]) -> [u8; 32] {
    sha3_256(input)
}

struct MlKemGOutput {
    first: Wiped<[u8; 32]>,
    second: Wiped<[u8; 32]>,
}

fn mlkem_g_owned(input: &[u8]) -> MlKemGOutput {

    let expanded = Wiped::new(sha3_512(input));
    let mut first = Wiped::new([0u8; 32]);
    let mut second = Wiped::new([0u8; 32]);
    first.copy_from_slice(&expanded[..32]);
    second.copy_from_slice(&expanded[32..]);
    MlKemGOutput { first, second }
}

pub fn mlkem_g(input: &[u8]) -> ([u8; 32], [u8; 32]) {
    let MlKemGOutput { first, second } = mlkem_g_owned(input);
    (*first, *second)
}

pub fn mlkem_prf(seed: &[u8; 32], nonce: u8, output: &mut [u8]) {
    let mut xof = Shake256::new();
    xof.absorb(seed);
    xof.absorb(&[nonce]);
    xof.finalize();
    xof.squeeze(output);
}

fn mlkem_j(input: &[u8]) -> Wiped<[u8; 32]> {
    let mut output = Wiped::new([0u8; 32]);
    crate::shake256(input, &mut output[..]);
    output
}

pub fn message_to_poly(message: &[u8]) -> Result<MlKemPolynomial, MlKemError> {
    if message.len() != 32 {
        return Err(MlKemError::InvalidMessageLength);
    }
    let bits = byte_decode(message, 1)?;
    Ok(decompress_unchecked(&bits, 1))
}

pub fn poly_to_message(input: &MlKemPolynomial) -> Result<[u8; 32], MlKemError> {
    let bits = compress(input, 1)?;
    Ok(poly_bits_to_message(&bits))
}

fn poly_to_message_trusted(input: &MlKemPolynomial) -> Wiped<[u8; 32]> {
    let bits = Wiped::new(compress_unchecked(input, 1));
    let encoded = Wiped::new(byte_encode_unchecked(&bits, 1));
    let mut output = Wiped::new([0u8; 32]);
    output.copy_from_slice(&encoded[..]);
    output
}

fn poly_bits_to_message(bits: &MlKemPolynomial) -> [u8; 32] {
    let encoded = byte_encode_unchecked(bits, 1);
    let mut output = [0u8; 32];
    output.copy_from_slice(&encoded);
    output
}

pub fn compress(input: &MlKemPolynomial, bits: usize) -> Result<MlKemPolynomial, MlKemError> {
    if !(1..12).contains(&bits) {
        return Err(MlKemError::InvalidBitWidth);
    }
    if input
        .iter()
        .any(|&coefficient| coefficient < 0 || coefficient as i32 >= ML_KEM_Q)
    {
        return Err(MlKemError::CoefficientOutOfRange);
    }
    Ok(compress_unchecked(input, bits))
}

fn compress_unchecked(input: &MlKemPolynomial, bits: usize) -> MlKemPolynomial {
    input.map(|coefficient| compress_coefficient(coefficient, bits))
}

pub fn decompress(input: &MlKemPolynomial, bits: usize) -> Result<MlKemPolynomial, MlKemError> {
    if !(1..12).contains(&bits) {
        return Err(MlKemError::InvalidBitWidth);
    }
    let bound = 1i16 << bits;
    if input
        .iter()
        .any(|&coefficient| coefficient < 0 || coefficient >= bound)
    {
        return Err(MlKemError::CoefficientOutOfRange);
    }
    Ok(decompress_unchecked(input, bits))
}

fn decompress_unchecked(input: &MlKemPolynomial, bits: usize) -> MlKemPolynomial {
    input.map(|coefficient| decompress_coefficient(coefficient, bits))
}

pub fn sample_ntt(seed_and_indices: &[u8; 34]) -> MlKemPolynomial {
    let mut xof = Shake128::new();
    xof.absorb(seed_and_indices);
    xof.finalize();

    let mut output = [0i16; ML_KEM_N];
    let mut accepted = 0;
    while accepted < ML_KEM_N {
        let mut bytes = [0u8; 3];
        xof.squeeze(&mut bytes);
        let first = bytes[0] as i32 + 256 * ((bytes[1] & 0x0f) as i32);
        let second = ((bytes[1] >> 4) as i32) + 16 * (bytes[2] as i32);
        if first < ML_KEM_Q {
            output[accepted] = first as i16;
            accepted += 1;
        }
        if second < ML_KEM_Q && accepted < ML_KEM_N {
            output[accepted] = second as i16;
            accepted += 1;
        }
    }
    output
}

pub fn sample_poly_cbd(input: &[u8], eta: usize) -> Result<MlKemPolynomial, MlKemError> {
    if !matches!(eta, 2 | 3) || input.len() != 64 * eta {
        return Err(MlKemError::InvalidCenteredBinomialInput);
    }

    let mut output = [0i16; ML_KEM_N];
    for (coefficient, destination) in output.iter_mut().enumerate() {
        let bit_offset = 2 * coefficient * eta;
        let mut left = 0i32;
        let mut right = 0i32;
        for bit in 0..eta {
            left += ((input[(bit_offset + bit) / 8] >> ((bit_offset + bit) % 8)) & 1) as i32;
            let right_offset = bit_offset + eta + bit;
            right += ((input[right_offset / 8] >> (right_offset % 8)) & 1) as i32;
        }
        *destination = mod_q(left - right);
    }
    Ok(output)
}

fn sample_poly_cbd_eta2_trusted(input: &[u8; 128]) -> MlKemPolynomial {
    let mut output = [0i16; ML_KEM_N];
    for (coefficient, destination) in output.iter_mut().enumerate() {
        let bit_offset = 4 * coefficient;
        let left = ((input[bit_offset / 8] >> (bit_offset % 8)) & 1) as i32
            + ((input[(bit_offset + 1) / 8] >> ((bit_offset + 1) % 8)) & 1) as i32;
        let right = ((input[(bit_offset + 2) / 8] >> ((bit_offset + 2) % 8)) & 1) as i32
            + ((input[(bit_offset + 3) / 8] >> ((bit_offset + 3) % 8)) & 1) as i32;
        *destination = mod_q(left - right);
    }
    output
}

pub fn ntt(input: &MlKemPolynomial) -> MlKemPolynomial {
    let mut output = *input;
    let mut index = 1usize;
    let mut len = 128usize;
    while len >= 2 {
        for start in (0..ML_KEM_N).step_by(2 * len) {
            let multiplier = zeta(index) as i32;
            index += 1;
            for coefficient in start..start + len {
                let value = mod_q(multiplier * output[coefficient + len] as i32);
                let current = output[coefficient] as i32;
                output[coefficient + len] = mod_q(current - value as i32);
                output[coefficient] = mod_q(current + value as i32);
            }
        }
        len /= 2;
    }
    output
}

pub fn inverse_ntt(input: &MlKemPolynomial) -> MlKemPolynomial {
    let mut output = *input;
    let mut index = 127usize;
    let mut len = 2usize;
    while len <= 128 {
        for start in (0..ML_KEM_N).step_by(2 * len) {
            let multiplier = zeta(index) as i32;
            index -= 1;
            for coefficient in start..start + len {
                let current = output[coefficient] as i32;
                let paired = output[coefficient + len] as i32;
                output[coefficient] = mod_q(current + paired);
                output[coefficient + len] = mod_q(multiplier * (paired - current));
            }
        }
        len *= 2;
    }
    for coefficient in &mut output {
        *coefficient = mod_q(*coefficient as i32 * 3303);
    }
    output
}

pub fn multiply_ntts(left: &MlKemPolynomial, right: &MlKemPolynomial) -> MlKemPolynomial {
    let mut output = [0i16; ML_KEM_N];
    for coordinate in 0..128 {
        let offset = 2 * coordinate;
        let gamma = mod_pow(17, 2 * bit_reverse_7(coordinate) + 1) as i32;
        let a0 = left[offset] as i32;
        let a1 = left[offset + 1] as i32;
        let b0 = right[offset] as i32;
        let b1 = right[offset + 1] as i32;

        let twisted_product = mod_q(mod_q(a1 * b1) as i32 * gamma) as i32;
        output[offset] = mod_q(a0 * b0 + twisted_product);
        output[offset + 1] = mod_q(a0 * b1 + a1 * b0);
    }
    output
}

fn add_polynomials(left: &MlKemPolynomial, right: &MlKemPolynomial) -> MlKemPolynomial {
    std::array::from_fn(|index| mod_q(left[index] as i32 + right[index] as i32))
}

fn subtract_polynomials(left: &MlKemPolynomial, right: &MlKemPolynomial) -> MlKemPolynomial {
    std::array::from_fn(|index| mod_q(left[index] as i32 - right[index] as i32))
}

fn zeroize_polynomial(polynomial: &mut MlKemPolynomial) {
    for coefficient in polynomial {
        unsafe {
            std::ptr::write_volatile(coefficient, 0);
        }
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

fn zeroize_polynomials(polynomials: &mut [MlKemPolynomial]) {
    for polynomial in polynomials {
        zeroize_polynomial(polynomial);
    }
}

trait VolatileWipe {
    fn volatile_wipe(&mut self);
}

impl VolatileWipe for MlKemPolynomial {
    fn volatile_wipe(&mut self) {
        zeroize_polynomial(self);
    }
}

impl<const N: usize> VolatileWipe for [MlKemPolynomial; N] {
    fn volatile_wipe(&mut self) {
        zeroize_polynomials(self);
    }
}

impl<const N: usize> VolatileWipe for [u8; N] {
    fn volatile_wipe(&mut self) {
        crate::zeroize_bytes(self);
    }
}

impl VolatileWipe for Vec<u8> {
    fn volatile_wipe(&mut self) {
        crate::zeroize_bytes(self);
    }
}

impl VolatileWipe for Vec<MlKemPolynomial> {
    fn volatile_wipe(&mut self) {
        zeroize_polynomials(self);
    }
}

struct Wiped<T: VolatileWipe>(T);

impl<T: VolatileWipe> Wiped<T> {
    fn new(value: T) -> Self {
        Self(value)
    }
}

impl<const N: usize> Wiped<[u8; N]> {
    fn into_bytes(mut self) -> [u8; N] {
        std::mem::replace(&mut self.0, [0u8; N])
    }
}

impl<T: VolatileWipe> std::ops::Deref for Wiped<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T: VolatileWipe> std::ops::DerefMut for Wiped<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl<T: VolatileWipe> Drop for Wiped<T> {
    fn drop(&mut self) {
        self.0.volatile_wipe();
    }
}

fn sample_noise(seed: &[u8; 32], nonce: u8) -> MlKemPolynomial {
    let mut bytes = Wiped::new([0u8; 128]);
    mlkem_prf(seed, nonce, &mut bytes[..]);
    sample_poly_cbd_eta2_trusted(&*bytes)
}

fn matrix_entry(seed: &[u8; 32], row: usize, column: usize) -> MlKemPolynomial {
    let mut input = [0u8; 34];
    input[..32].copy_from_slice(seed);

    input[32] = column as u8;
    input[33] = row as u8;
    sample_ntt(&input)
}

fn encode_vector(vector: &[MlKemPolynomial], bits: usize) -> Result<Vec<u8>, MlKemError> {
    if !(1..=12).contains(&bits) {
        return Err(MlKemError::InvalidBitWidth);
    }
    if vector.iter().any(|polynomial| {
        polynomial.iter().any(|&coefficient| {
            coefficient < 0 || coefficient as i32 >= if bits == 12 { ML_KEM_Q } else { 1 << bits }
        })
    }) {
        return Err(MlKemError::CoefficientOutOfRange);
    }
    Ok(encode_vector_unchecked(vector, bits))
}

fn encode_vector_unchecked(vector: &[MlKemPolynomial], bits: usize) -> Vec<u8> {
    let mut output = Vec::with_capacity(vector.len() * 32 * bits);
    for polynomial in vector {
        output.extend_from_slice(&byte_encode_unchecked(polynomial, bits));
    }
    output
}

fn encode_polynomials_fixed<const BYTES: usize>(
    polynomials: &[MlKemPolynomial],
    bits: usize,
) -> [u8; BYTES] {
    debug_assert_eq!(BYTES, polynomials.len() * 32 * bits);
    let mut output = [0u8; BYTES];
    for (polynomial_index, polynomial) in polynomials.iter().enumerate() {
        for (coefficient_index, &coefficient) in polynomial.iter().enumerate() {
            let coefficient = coefficient as u16;
            for bit in 0..bits {
                let offset = (polynomial_index * ML_KEM_N + coefficient_index) * bits + bit;
                output[offset / 8] |= (((coefficient >> bit) & 1) as u8) << (offset % 8);
            }
        }
    }
    output
}

fn decode_vector(
    input: &[u8],
    count: usize,
    bits: usize,
) -> Result<Vec<MlKemPolynomial>, MlKemError> {
    let polynomial_bytes = 32 * bits;
    if input.len() != count * polynomial_bytes {
        return Err(MlKemError::InvalidByteEncodingLength);
    }
    input
        .chunks_exact(polynomial_bytes)
        .map(|encoded| byte_decode(encoded, bits))
        .collect()
}

fn decode_mlkem768_vector(
    input: &[u8],
    bits: usize,
) -> Result<[MlKemPolynomial; ML_KEM_768_K], MlKemError> {
    let polynomial_bytes = 32 * bits;
    if input.len() != ML_KEM_768_K * polynomial_bytes {
        return Err(MlKemError::InvalidByteEncodingLength);
    }
    Ok(std::array::from_fn(|index| {
        byte_decode(
            &input[index * polynomial_bytes..(index + 1) * polynomial_bytes],
            bits,
        )
        .expect("fixed ML-KEM-768 vector slice")
    }))
}

fn ntt_dot(left: &[MlKemPolynomial], right: &[MlKemPolynomial]) -> MlKemPolynomial {
    let mut output = [0i16; ML_KEM_N];
    for (left, right) in left.iter().zip(right) {
        output = add_polynomials(&output, &multiply_ntts(left, right));
    }
    output
}

#[inline(never)]
pub(crate) fn mlkem768_pke_keygen(seed: &[u8; 32]) -> MlKem768PkeKeyPair {
    let mut g_input = Wiped::new([0u8; 33]);
    g_input[..32].copy_from_slice(seed);
    g_input[32] = ML_KEM_768_K as u8;
    let MlKemGOutput {
        first: rho,
        second: sigma,
    } = mlkem_g_owned(&g_input[..]);

    let matrix: [[MlKemPolynomial; ML_KEM_768_K]; ML_KEM_768_K] =
        std::array::from_fn(|row| std::array::from_fn(|column| matrix_entry(&rho, row, column)));
    let secret: Wiped<[MlKemPolynomial; ML_KEM_768_K]> = Wiped::new(std::array::from_fn(|index| {
        sample_noise(&sigma, index as u8)
    }));
    let error: Wiped<[MlKemPolynomial; ML_KEM_768_K]> = Wiped::new(std::array::from_fn(|index| {
        sample_noise(&sigma, (ML_KEM_768_K + index) as u8)
    }));
    let secret_ntt: Wiped<[MlKemPolynomial; ML_KEM_768_K]> =
        Wiped::new(std::array::from_fn(|index| ntt(&secret[index])));
    let error_ntt: Wiped<[MlKemPolynomial; ML_KEM_768_K]> =
        Wiped::new(std::array::from_fn(|index| ntt(&error[index])));
    let public_ntt: [MlKemPolynomial; ML_KEM_768_K] = std::array::from_fn(|row| {
        add_polynomials(&ntt_dot(&matrix[row], &secret_ntt[..]), &error_ntt[row])
    });

    let mut encryption_key = [0u8; ML_KEM_768_ENCRYPTION_KEY_BYTES];
    encryption_key[..1152].copy_from_slice(&encode_polynomials_fixed::<1152>(&public_ntt, 12));
    encryption_key[1152..].copy_from_slice(&rho[..]);
    let mut decryption_key = [0u8; ML_KEM_768_DECRYPTION_KEY_BYTES];
    decryption_key.copy_from_slice(&encode_polynomials_fixed::<1152>(&secret_ntt[..], 12));
    let result = MlKem768PkeKeyPair {
        encryption_key,
        decryption_key,
    };
    result
}

#[inline(never)]
pub(crate) fn mlkem768_pke_encrypt(
    encryption_key: &[u8],
    message: &[u8; 32],
    randomness: &[u8; 32],
) -> Result<[u8; ML_KEM_768_CIPHERTEXT_BYTES], MlKemError> {
    if encryption_key.len() != ML_KEM_768_ENCRYPTION_KEY_BYTES {
        return Err(MlKemError::InvalidKeyLength);
    }
    let public_ntt = decode_mlkem768_vector(&encryption_key[..1152], 12)?;
    let mut rho = [0u8; 32];
    rho.copy_from_slice(&encryption_key[1152..]);
    let y: Wiped<[MlKemPolynomial; ML_KEM_768_K]> = Wiped::new(std::array::from_fn(|index| {
        sample_noise(randomness, index as u8)
    }));
    let e1: Wiped<[MlKemPolynomial; ML_KEM_768_K]> = Wiped::new(std::array::from_fn(|index| {
        sample_noise(randomness, (ML_KEM_768_K + index) as u8)
    }));
    let e2 = Wiped::new(sample_noise(randomness, (2 * ML_KEM_768_K) as u8));
    let y_ntt: Wiped<[MlKemPolynomial; ML_KEM_768_K]> =
        Wiped::new(std::array::from_fn(|index| ntt(&y[index])));
    let u: Wiped<[MlKemPolynomial; ML_KEM_768_K]> = Wiped::new(std::array::from_fn(|column| {
        let transposed: [MlKemPolynomial; ML_KEM_768_K] =
            std::array::from_fn(|row| matrix_entry(&rho, row, column));
        add_polynomials(&inverse_ntt(&ntt_dot(&transposed, &y_ntt[..])), &e1[column])
    }));
    let mu = Wiped::new(message_to_poly(message)?);
    let v = Wiped::new(add_polynomials(
        &add_polynomials(&inverse_ntt(&ntt_dot(&public_ntt, &y_ntt[..])), &e2),
        &mu,
    ));
    let u_compressed: Wiped<[MlKemPolynomial; ML_KEM_768_K]> =
        Wiped::new(std::array::from_fn(|index| {
            compress_unchecked(&u[index], 10)
        }));
    let v_compressed = Wiped::new(compress_unchecked(&v, 4));
    let mut ciphertext = [0u8; ML_KEM_768_CIPHERTEXT_BYTES];
    let encoded_u = encode_polynomials_fixed::<960>(&u_compressed[..], 10);
    let encoded_v = encode_polynomials_fixed::<128>(std::slice::from_ref(&*v_compressed), 4);
    ciphertext[..960].copy_from_slice(&encoded_u);
    ciphertext[960..].copy_from_slice(&encoded_v);
    Ok(ciphertext)
}

#[inline(never)]
fn mlkem768_pke_decrypt(
    decryption_key: &[u8],
    ciphertext: &[u8],
) -> Result<Wiped<[u8; 32]>, MlKemError> {
    if decryption_key.len() != ML_KEM_768_DECRYPTION_KEY_BYTES {
        return Err(MlKemError::InvalidKeyLength);
    }
    if ciphertext.len() != ML_KEM_768_CIPHERTEXT_BYTES {
        return Err(MlKemError::InvalidCiphertextLength);
    }
    let secret_ntt = Wiped::new(decode_mlkem768_vector(decryption_key, 12)?);
    let encoded_u = decode_mlkem768_vector(&ciphertext[..960], 10)?;
    let u = Wiped::new(encoded_u.map(|value| decompress_unchecked(&value, 10)));
    let encoded_v = byte_decode(&ciphertext[960..], 4)?;
    let v = Wiped::new(decompress_unchecked(&encoded_v, 4));
    let u_ntt: Wiped<[MlKemPolynomial; ML_KEM_768_K]> =
        Wiped::new(std::array::from_fn(|index| ntt(&u[index])));
    let w = Wiped::new(subtract_polynomials(
        &v,
        &inverse_ntt(&ntt_dot(&secret_ntt[..], &u_ntt[..])),
    ));
    Ok(poly_to_message_trusted(&w))
}

pub(crate) fn mlkem768_keygen_internal(d: &[u8; 32], z: &[u8; 32]) -> MlKem768KeyPair {
    let (encapsulation_key, pke_decryption_key) = mlkem768_pke_keygen(d).into_key_material();
    let pke_decryption_key = Wiped::new(pke_decryption_key);
    let mut decapsulation_key = [0u8; ML_KEM_768_DECAPSULATION_KEY_BYTES];
    decapsulation_key[..1152].copy_from_slice(&pke_decryption_key[..]);
    decapsulation_key[1152..2336].copy_from_slice(&encapsulation_key);
    decapsulation_key[2336..2368].copy_from_slice(&mlkem_h(&encapsulation_key));
    decapsulation_key[2368..].copy_from_slice(z);
    MlKem768KeyPair {
        encapsulation_key,
        decapsulation_key,
    }
}

pub(crate) fn mlkem768_encapsulation_key_check(encapsulation_key: &[u8]) -> Result<(), MlKemError> {
    if encapsulation_key.len() != ML_KEM_768_ENCRYPTION_KEY_BYTES {
        return Err(MlKemError::InvalidKeyLength);
    }

    for encoded_polynomial in encapsulation_key[..1152].chunks_exact(384) {
        let polynomial = byte_decode(encoded_polynomial, 12)?;
        if byte_encode(&polynomial, 12)?.as_slice() != encoded_polynomial {
            return Err(MlKemError::InvalidEncapsulationKey);
        }
    }

    Ok(())
}

#[inline(never)]
fn mlkem768_encaps_internal(
    encapsulation_key: &[u8],
    message: &[u8; 32],
) -> Result<(Wiped<[u8; 32]>, [u8; ML_KEM_768_CIPHERTEXT_BYTES]), MlKemError> {
    if encapsulation_key.len() != ML_KEM_768_ENCRYPTION_KEY_BYTES {
        return Err(MlKemError::InvalidKeyLength);
    }
    let mut input = Wiped::new([0u8; 64]);
    input[..32].copy_from_slice(message);
    input[32..].copy_from_slice(&mlkem_h(encapsulation_key));
    let MlKemGOutput {
        first: shared_secret,
        second: randomness,
    } = mlkem_g_owned(&input[..]);
    let ciphertext = mlkem768_pke_encrypt(encapsulation_key, message, &randomness);
    ciphertext.map(|ciphertext| (shared_secret, ciphertext))
}

fn constant_time_match(left: &[u8], right: &[u8]) -> u8 {
    if left.len() != right.len() {
        return 0;
    }
    let mut difference = 0u8;
    for (&left, &right) in left.iter().zip(right) {
        difference |= left ^ right;
    }
    let nonzero = (((difference as u16) | (0u16.wrapping_sub(difference as u16))) >> 8) as u8 & 1;
    0u8.wrapping_sub(nonzero ^ 1)
}

fn constant_time_match_ciphertext(
    left: &[u8; ML_KEM_768_CIPHERTEXT_BYTES],
    right: &[u8; ML_KEM_768_CIPHERTEXT_BYTES],
) -> u8 {
    let mut difference = 0u8;
    for (&left, &right) in left.iter().zip(right) {
        difference |= left ^ right;
    }
    let nonzero = (((difference as u16) | (0u16.wrapping_sub(difference as u16))) >> 8) as u8 & 1;
    0u8.wrapping_sub(nonzero ^ 1)
}

#[inline(never)]
fn mlkem768_decaps_internal(
    decapsulation_key: &[u8],
    ciphertext: &[u8],
) -> Result<Wiped<[u8; 32]>, MlKemError> {
    if decapsulation_key.len() != ML_KEM_768_DECAPSULATION_KEY_BYTES {
        return Err(MlKemError::InvalidKeyLength);
    }
    if ciphertext.len() != ML_KEM_768_CIPHERTEXT_BYTES {
        return Err(MlKemError::InvalidCiphertextLength);
    }
    let ciphertext: &[u8; ML_KEM_768_CIPHERTEXT_BYTES] =
        ciphertext.try_into().expect("length checked above");
    let pke_key = &decapsulation_key[..1152];
    let encapsulation_key = &decapsulation_key[1152..2336];
    let key_hash = &decapsulation_key[2336..2368];
    let z = &decapsulation_key[2368..];
    let message = mlkem768_pke_decrypt(pke_key, ciphertext)?;
    let mut input = Wiped::new([0u8; 64]);
    input[..32].copy_from_slice(&message[..]);
    input[32..].copy_from_slice(key_hash);
    let MlKemGOutput {
        first: candidate,
        second: randomness,
    } = mlkem_g_owned(&input[..]);

    let reproduced = Wiped::new(mlkem768_pke_encrypt(
        encapsulation_key,
        &message,
        &randomness,
    )?);
    let mut rejection_input = Wiped::new([0u8; 1120]);
    rejection_input[..32].copy_from_slice(z);
    rejection_input[32..].copy_from_slice(ciphertext);
    let rejected = mlkem_j(&rejection_input[..]);
    let accepted_mask = constant_time_match_ciphertext(ciphertext, &reproduced);
    let result = Wiped::new(std::array::from_fn(|index| {
        (candidate[index] & accepted_mask) | (rejected[index] & !accepted_mask)
    }));
    Ok(result)
}

#[used]
static MLKEM768_DECAPS_AUDIT_ENTRY: fn(&[u8], &[u8]) -> Result<Wiped<[u8; 32]>, MlKemError> =
    mlkem768_decaps_internal;

#[used]
static MLKEM768_PKE_ENCRYPT_AUDIT_ENTRY: fn(
    &[u8],
    &[u8; 32],
    &[u8; 32],
) -> Result<
    [u8; ML_KEM_768_CIPHERTEXT_BYTES],
    MlKemError,
> = mlkem768_pke_encrypt;

#[used]
static MLKEM768_PKE_DECRYPT_AUDIT_ENTRY: fn(&[u8], &[u8]) -> Result<Wiped<[u8; 32]>, MlKemError> =
    mlkem768_pke_decrypt;

#[used]
static MLKEM768_PKE_KEYGEN_AUDIT_ENTRY: fn(&[u8; 32]) -> MlKem768PkeKeyPair = mlkem768_pke_keygen;

#[used]
static MLKEM768_ENCAPS_AUDIT_ENTRY: fn(
    &[u8],
    &[u8; 32],
) -> Result<
    (Wiped<[u8; 32]>, [u8; ML_KEM_768_CIPHERTEXT_BYTES]),
    MlKemError,
> = mlkem768_encaps_internal;

#[cfg(test)]
mod tests {
    use super::*;

    fn reference_mod_q(value: i32) -> i16 {
        let reduced = value % ML_KEM_Q;
        if reduced < 0 {
            (reduced + ML_KEM_Q) as i16
        } else {
            reduced as i16
        }
    }

    fn reference_compress_coefficient(value: i16, bits: usize) -> i16 {
        let scale = 1i32 << bits;
        (((value as i32 * scale + ML_KEM_Q / 2) / ML_KEM_Q) & (scale - 1)) as i16
    }

    fn reference_decompress_coefficient(value: i16, bits: usize) -> i16 {
        let scale = 1i32 << bits;
        ((ML_KEM_Q * value as i32 + scale / 2) / scale) as i16
    }

    fn decode_hex<const N: usize>(value: &str) -> [u8; N] {
        assert_eq!(value.len(), N * 2);
        std::array::from_fn(|index| {
            u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).expect("valid ACVP hex")
        })
    }

    fn deterministic_polynomial(seed: i32) -> MlKemPolynomial {
        let mut output = [0i16; ML_KEM_N];
        for (index, coefficient) in output.iter_mut().enumerate() {
            *coefficient = mod_q(seed * index as i32 * index as i32 + 17 * index as i32 + 3);
        }
        output
    }

    #[test]
    fn branchless_mod_q_matches_reference_across_i32_domain_samples() {
        for value in [
            i32::MIN,
            i32::MIN + 1,
            -25_000_000,
            -3329,
            -1,
            0,
            1,
            3328,
            3329,
            25_000_000,
            i32::MAX - 1,
            i32::MAX,
        ] {
            assert_eq!(mod_q(value), reference_mod_q(value), "value={value}");
        }

        let mut state = 0x9e37_79b9u32;
        for _ in 0..100_000 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let value = state as i32;
            assert_eq!(mod_q(value), reference_mod_q(value), "value={value}");
        }
    }

    #[test]
    fn reciprocal_compression_matches_reference_for_every_admitted_coefficient() {
        for bits in 1..12 {
            for value in 0..ML_KEM_Q as i16 {
                assert_eq!(
                    compress_coefficient(value, bits),
                    reference_compress_coefficient(value, bits),
                    "bits={bits}, value={value}"
                );
            }
            for value in 0..(1i16 << bits) {
                assert_eq!(
                    decompress_coefficient(value, bits),
                    reference_decompress_coefficient(value, bits),
                    "bits={bits}, value={value}"
                );
            }
        }
    }

    #[test]
    fn mlkem_key_owners_wipe_key_material() {
        let mut pke = mlkem768_pke_keygen(&[0x31; 32]);
        assert!(pke.decryption_key.iter().any(|byte| *byte != 0));
        pke.zeroize();
        assert!(pke.encryption_key.iter().all(|byte| *byte == 0));
        assert!(pke.decryption_key.iter().all(|byte| *byte == 0));

        let mut kem = mlkem768_keygen_internal(&[0x18; 32], &[0xe7; 32]);
        assert!(kem.decapsulation_key.iter().any(|byte| *byte != 0));
        kem.zeroize();
        assert!(kem.encapsulation_key.iter().all(|byte| *byte == 0));
        assert!(kem.decapsulation_key.iter().all(|byte| *byte == 0));
    }

    #[test]
    fn mlkem_polynomial_wipe_clears_secret_coefficients() {
        let mut polynomials = [[7i16; ML_KEM_N]; ML_KEM_768_K];
        zeroize_polynomials(&mut polynomials);
        assert!(polynomials
            .iter()
            .flatten()
            .all(|coefficient| *coefficient == 0));
    }

    #[test]
    fn mlkem_reproduced_ciphertext_wipe_clears_fixed_buffer() {
        let mut ciphertext = [0x5au8; ML_KEM_768_CIPHERTEXT_BYTES];
        ciphertext.volatile_wipe();
        assert!(ciphertext.iter().all(|byte| *byte == 0));
    }

    fn direct_negacyclic_product(
        left: &MlKemPolynomial,
        right: &MlKemPolynomial,
    ) -> MlKemPolynomial {
        let mut output = [0i16; ML_KEM_N];
        for i in 0..ML_KEM_N {
            for j in 0..ML_KEM_N {
                let product = left[i] as i32 * right[j] as i32;
                let target = i + j;
                if target < ML_KEM_N {
                    output[target] = mod_q(output[target] as i32 + product);
                } else {
                    output[target - ML_KEM_N] = mod_q(output[target - ML_KEM_N] as i32 - product);
                }
            }
        }
        output
    }

    #[test]
    fn ntt_round_trip_recovers_polynomial() {
        let input = deterministic_polynomial(19);
        assert_eq!(inverse_ntt(&ntt(&input)), input);
    }

    #[test]
    fn ntt_multiplication_matches_direct_negacyclic_product() {
        let left = deterministic_polynomial(7);
        let right = deterministic_polynomial(23);
        let product = inverse_ntt(&multiply_ntts(&ntt(&left), &ntt(&right)));
        assert_eq!(product, direct_negacyclic_product(&left, &right));
    }

    #[test]
    fn sampling_is_bounded_deterministic_and_rejects_wrong_cbd_size() {
        let sample = sample_ntt(&[0x5a; 34]);
        assert!(sample
            .iter()
            .all(|coefficient| (0..ML_KEM_Q as i16).contains(coefficient)));
        assert_eq!(sample, sample_ntt(&[0x5a; 34]));
        assert_eq!(sample_poly_cbd(&[0xff; 128], 2).unwrap(), [0; ML_KEM_N]);
        assert_eq!(
            sample_poly_cbd(&[0; 191], 3),
            Err(MlKemError::InvalidCenteredBinomialInput)
        );
    }

    #[test]
    fn byte_encoding_round_trips_and_reduces_noncanonical_12_bit_values() {
        let field = deterministic_polynomial(11);
        let encoded = byte_encode(&field, 12).unwrap();
        assert_eq!(byte_decode(&encoded, 12).unwrap(), field);

        for bits in [1usize, 5, 10, 11] {
            let mut input = [0i16; ML_KEM_N];
            let modulus = 1i16 << bits;
            for (index, coefficient) in input.iter_mut().enumerate() {
                *coefficient = index as i16 % modulus;
            }
            assert_eq!(
                byte_decode(&byte_encode(&input, bits).unwrap(), bits).unwrap(),
                input
            );
        }

        let mut noncanonical = vec![0u8; 384];
        noncanonical[0] = 0xff;
        noncanonical[1] = 0x0f;
        assert_eq!(byte_decode(&noncanonical, 12).unwrap()[0], 766);
    }

    #[test]
    fn compression_round_trips_all_compressed_values() {
        for bits in 1..12 {
            for value in 0..(1i16 << bits) {
                assert_eq!(
                    compress_coefficient(decompress_coefficient(value, bits), bits),
                    value,
                    "bits={bits}, value={value}"
                );
            }
        }
    }

    #[test]
    fn trusted_codecs_match_validating_codecs_for_canonical_polynomials() {
        let field = deterministic_polynomial(29);
        for bits in [1usize, 4, 10, 11] {
            let compressed = compress(&field, bits).unwrap();
            assert_eq!(compress_unchecked(&field, bits), compressed);
            assert_eq!(
                byte_encode_unchecked(&compressed, bits),
                byte_encode(&compressed, bits).unwrap()
            );
            assert_eq!(
                decompress_unchecked(&compressed, bits),
                decompress(&compressed, bits).unwrap()
            );
        }
    }

    #[test]
    fn conversion_rejects_invalid_widths_lengths_and_coefficients() {
        assert_eq!(byte_decode(&[], 0), Err(MlKemError::InvalidBitWidth));
        assert_eq!(
            byte_decode(&[0; 31], 1),
            Err(MlKemError::InvalidByteEncodingLength)
        );
        assert_eq!(
            byte_encode(&[3329; ML_KEM_N], 12),
            Err(MlKemError::CoefficientOutOfRange)
        );
        assert_eq!(
            compress(&[0; ML_KEM_N], 12),
            Err(MlKemError::InvalidBitWidth)
        );
        assert_eq!(
            decompress(&[2; ML_KEM_N], 1),
            Err(MlKemError::CoefficientOutOfRange)
        );
    }

    #[test]
    fn auxiliary_hashes_prf_and_message_embedding_are_deterministic() {
        let input = [0x42u8; 33];
        let (first, second) = mlkem_g(&input);
        let expanded = sha3_512(&input);
        assert_eq!(first, expanded[..32]);
        assert_eq!(second, expanded[32..]);
        assert_eq!(mlkem_h(&input), sha3_256(&input));

        let seed = [0xa5u8; 32];
        let mut first_prf = [0u8; 128];
        let mut second_prf = [0u8; 128];
        let mut other_nonce = [0u8; 128];
        mlkem_prf(&seed, 7, &mut first_prf);
        mlkem_prf(&seed, 7, &mut second_prf);
        mlkem_prf(&seed, 8, &mut other_nonce);
        assert_eq!(first_prf, second_prf);
        assert_ne!(first_prf, other_nonce);

        let message = [0b1010_0110u8; 32];
        assert_eq!(
            poly_to_message(&message_to_poly(&message).unwrap()).unwrap(),
            message
        );
        assert_eq!(
            message_to_poly(&[0; 31]),
            Err(MlKemError::InvalidMessageLength)
        );
    }

    #[test]
    fn pke_768_deterministic_keygen_encrypt_decrypt_round_trip() {
        let key_seed = [0x31u8; 32];
        let randomness = [0x72u8; 32];
        let message = [0xa6u8; 32];
        let first = mlkem768_pke_keygen(&key_seed);
        let second = mlkem768_pke_keygen(&key_seed);
        assert_eq!(first.encryption_key, second.encryption_key);
        assert_eq!(first.decryption_key, second.decryption_key);
        let ciphertext =
            mlkem768_pke_encrypt(&first.encryption_key, &message, &randomness).unwrap();
        assert_eq!(
            ciphertext,
            mlkem768_pke_encrypt(&first.encryption_key, &message, &randomness).unwrap()
        );
        assert_eq!(
            *mlkem768_pke_decrypt(&first.decryption_key, &ciphertext).unwrap(),
            message
        );
        assert_eq!(
            mlkem768_pke_encrypt(&first.encryption_key[..1183], &message, &randomness),
            Err(MlKemError::InvalidKeyLength)
        );
        assert!(matches!(
            mlkem768_pke_decrypt(&first.decryption_key, &ciphertext[..1087]),
            Err(MlKemError::InvalidCiphertextLength)
        ));
    }

    #[test]
    fn kem_768_round_trip_and_implicit_rejection() {
        let d = [0x18u8; 32];
        let z = [0xe7u8; 32];
        let message = [0x5cu8; 32];
        let keys = mlkem768_keygen_internal(&d, &z);
        let (shared_secret, ciphertext) =
            mlkem768_encaps_internal(&keys.encapsulation_key, &message).unwrap();
        assert_eq!(
            *shared_secret,
            *mlkem768_decaps_internal(&keys.decapsulation_key, &ciphertext).unwrap()
        );

        let mut tampered = ciphertext;
        tampered[0] ^= 1;
        let rejected = mlkem768_decaps_internal(&keys.decapsulation_key, &tampered).unwrap();
        assert_ne!(*rejected, *shared_secret);
        assert_eq!(
            *rejected,
            *mlkem768_decaps_internal(&keys.decapsulation_key, &tampered).unwrap()
        );
        assert_eq!(constant_time_match(&ciphertext, &ciphertext), 0xff);
        assert_eq!(constant_time_match(&ciphertext, &tampered), 0);
    }

    #[test]
    fn kem_shared_secret_return_owners_wipe() {
        let keys = mlkem768_keygen_internal(&[0x18; 32], &[0xe7; 32]);
        let (mut encapsulated, ciphertext) =
            mlkem768_encaps_internal(&keys.encapsulation_key, &[0x5c; 32]).unwrap();
        assert!(encapsulated.iter().any(|byte| *byte != 0));
        encapsulated.0.volatile_wipe();
        assert_eq!(*encapsulated, [0u8; 32]);

        let mut decapsulated =
            mlkem768_decaps_internal(&keys.decapsulation_key, &ciphertext).unwrap();
        assert!(decapsulated.iter().any(|byte| *byte != 0));
        decapsulated.0.volatile_wipe();
        assert_eq!(*decapsulated, [0u8; 32]);
    }

    #[test]
    #[ignore = "timing posture is a release-gate classification witness"]
    fn mlkem768_decapsulation_timing_posture() {
        const SAMPLES_PER_CASE: usize = 32;
        const KEY_CASES: usize = 4;
        const SAMPLES: usize = SAMPLES_PER_CASE * KEY_CASES;

        fn quantile(samples: &mut [u128], percentile: usize) -> u128 {
            samples.sort_unstable();
            samples[(samples.len().saturating_sub(1) * percentile) / 100]
        }

        fn mean_and_variance(samples: &[u128]) -> (f64, f64) {
            let count = samples.len() as f64;
            let mean = samples.iter().map(|sample| *sample as f64).sum::<f64>() / count;
            let variance = samples
                .iter()
                .map(|sample| {
                    let delta = *sample as f64 - mean;
                    delta * delta
                })
                .sum::<f64>()
                / (count - 1.0);
            (mean, variance)
        }

        fn decaps_timing(decapsulation_key: &[u8], ciphertext: &[u8]) -> u128 {
            let started = std::time::Instant::now();
            std::hint::black_box(
                mlkem768_decaps_internal(
                    std::hint::black_box(decapsulation_key),
                    std::hint::black_box(ciphertext),
                )
                .unwrap(),
            );
            started.elapsed().as_nanos()
        }

        let mut accepted = Vec::with_capacity(SAMPLES);
        let mut rejected = Vec::with_capacity(SAMPLES);
        let mut pair_abs_delta = Vec::with_capacity(SAMPLES);
        for case_index in 0..KEY_CASES {
            let case = case_index as u8;
            let keys = mlkem768_keygen_internal(&[0x18 ^ case; 32], &[0xe7 ^ case; 32]);
            let (_, ciphertext) =
                mlkem768_encaps_internal(&keys.encapsulation_key, &[0x5c ^ case; 32]).unwrap();
            let mut tampered = ciphertext;
            tampered[case_index] ^= 1;

            for sample in 0..SAMPLES_PER_CASE {
                let (accepted_ns, rejected_ns) = if (case_index + sample) % 2 == 0 {
                    let accepted = decaps_timing(&keys.decapsulation_key, &ciphertext);
                    let rejected = decaps_timing(&keys.decapsulation_key, &tampered);
                    (accepted, rejected)
                } else {
                    let rejected = decaps_timing(&keys.decapsulation_key, &tampered);
                    let accepted = decaps_timing(&keys.decapsulation_key, &ciphertext);
                    (accepted, rejected)
                };
                accepted.push(accepted_ns);
                rejected.push(rejected_ns);
                pair_abs_delta.push(accepted_ns.abs_diff(rejected_ns));
            }
        }
        let accepted_median = quantile(&mut accepted, 50);
        let accepted_p95 = quantile(&mut accepted, 95);
        let rejected_median = quantile(&mut rejected, 50);
        let rejected_p95 = quantile(&mut rejected, 95);
        let pair_median = quantile(&mut pair_abs_delta, 50);
        let pair_p95 = quantile(&mut pair_abs_delta, 95);
        let (accepted_mean, accepted_variance) = mean_and_variance(&accepted);
        let (rejected_mean, rejected_variance) = mean_and_variance(&rejected);
        let standard_error = ((accepted_variance + rejected_variance) / SAMPLES as f64).sqrt();
        let welch_t_milli = if standard_error == 0.0 {
            0
        } else {
            ((accepted_mean - rejected_mean).abs() / standard_error * 1000.0) as u64
        };

        println!(
            "MLKEM_TIMING case=accepted samples={SAMPLES} median_ns={accepted_median} p95_ns={accepted_p95} posture=classified-not-proved-ct"
        );
        println!(
            "MLKEM_TIMING case=implicit_rejection samples={SAMPLES} median_ns={rejected_median} p95_ns={rejected_p95} posture=classified-not-proved-ct"
        );
        println!(
            "MLKEM_TIMING_PAIR samples={SAMPLES} median_abs_delta_ns={pair_median} p95_abs_delta_ns={pair_p95} posture=classified-not-proved-ct"
        );
        println!(
            "MLKEM_TIMING_EFFECT samples={SAMPLES} accepted_mean_ns={accepted_mean:.0} rejected_mean_ns={rejected_mean:.0} welch_t_milli={welch_t_milli} posture=classified-not-proved-ct"
        );
    }

    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    #[test]
    #[ignore = "cycle posture is a target-specific release-gate classification witness"]
    fn mlkem768_decapsulation_cycle_posture() {
        const DEFAULT_SAMPLES_PER_CASE: usize = 32;
        const KEY_CASES: usize = 4;
        let samples_per_case = std::env::var("MLKEM_CYCLE_SAMPLES_PER_CASE")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| (2..=4096).contains(value))
            .unwrap_or(DEFAULT_SAMPLES_PER_CASE);
        let samples = samples_per_case * KEY_CASES;

        fn quantile(samples: &mut [u64], percentile: usize) -> u64 {
            samples.sort_unstable();
            samples[(samples.len().saturating_sub(1) * percentile) / 100]
        }

        fn mean_and_variance(samples: &[u64]) -> (f64, f64) {
            let count = samples.len() as f64;
            let mean = samples.iter().map(|sample| *sample as f64).sum::<f64>() / count;
            let variance = samples
                .iter()
                .map(|sample| {
                    let delta = *sample as f64 - mean;
                    delta * delta
                })
                .sum::<f64>()
                / (count - 1.0);
            (mean, variance)
        }

        #[cfg(target_arch = "x86_64")]
        fn cycle_counter() -> (&'static str, u64) {
            ("rdtsc", 0)
        }

        #[cfg(target_arch = "aarch64")]
        fn cycle_counter() -> (&'static str, u64) {
            let frequency: u64;
            unsafe {
                std::arch::asm!("mrs {f}, cntfrq_el0", f = out(reg) frequency, options(nomem, nostack, preserves_flags));
            }
            ("cntvct_el0", frequency)
        }

        #[cfg(target_arch = "x86_64")]
        fn decaps_cycles(decapsulation_key: &[u8], ciphertext: &[u8]) -> u64 {

            unsafe {
                std::arch::x86_64::_mm_lfence();
                let started = std::arch::x86_64::_rdtsc();
                std::hint::black_box(
                    mlkem768_decaps_internal(
                        std::hint::black_box(decapsulation_key),
                        std::hint::black_box(ciphertext),
                    )
                    .unwrap(),
                );
                std::arch::x86_64::_mm_lfence();
                std::arch::x86_64::_rdtsc().wrapping_sub(started)
            }
        }

        #[cfg(target_arch = "aarch64")]
        fn decaps_cycles(decapsulation_key: &[u8], ciphertext: &[u8]) -> u64 {

            fn read_counter() -> u64 {
                let ticks: u64;
                unsafe {
                    std::arch::asm!("isb", "mrs {t}, cntvct_el0", t = out(reg) ticks, options(nostack, preserves_flags));
                }
                ticks
            }
            let started = read_counter();
            std::hint::black_box(
                mlkem768_decaps_internal(
                    std::hint::black_box(decapsulation_key),
                    std::hint::black_box(ciphertext),
                )
                .unwrap(),
            );
            read_counter().wrapping_sub(started)
        }

        let mut accepted = Vec::with_capacity(samples);
        let mut rejected = Vec::with_capacity(samples);
        let mut pair_abs_delta = Vec::with_capacity(samples);
        let mut order_state = 0x9e37_79b9u32;
        for case_index in 0..KEY_CASES {
            let case = case_index as u8;
            let keys = mlkem768_keygen_internal(&[0x71 ^ case; 32], &[0x2e ^ case; 32]);
            let (_, ciphertext) =
                mlkem768_encaps_internal(&keys.encapsulation_key, &[0xac ^ case; 32]).unwrap();
            let mut tampered = ciphertext;
            tampered[case_index] ^= 1;

            for _ in 0..samples_per_case {

                order_state = order_state
                    .wrapping_mul(1_664_525)
                    .wrapping_add(1_013_904_223);
                let (accepted_cycles, rejected_cycles) = if order_state >> 31 == 0 {
                    let accepted = decaps_cycles(&keys.decapsulation_key, &ciphertext);
                    let rejected = decaps_cycles(&keys.decapsulation_key, &tampered);
                    (accepted, rejected)
                } else {
                    let rejected = decaps_cycles(&keys.decapsulation_key, &tampered);
                    let accepted = decaps_cycles(&keys.decapsulation_key, &ciphertext);
                    (accepted, rejected)
                };
                accepted.push(accepted_cycles);
                rejected.push(rejected_cycles);
                pair_abs_delta.push(accepted_cycles.abs_diff(rejected_cycles));
            }
        }

        let accepted_median = quantile(&mut accepted, 50);
        let accepted_p95 = quantile(&mut accepted, 95);
        let rejected_median = quantile(&mut rejected, 50);
        let rejected_p95 = quantile(&mut rejected, 95);
        let pair_median = quantile(&mut pair_abs_delta, 50);
        let pair_p95 = quantile(&mut pair_abs_delta, 95);
        let (accepted_mean, accepted_variance) = mean_and_variance(&accepted);
        let (rejected_mean, rejected_variance) = mean_and_variance(&rejected);
        let standard_error = ((accepted_variance + rejected_variance) / samples as f64).sqrt();
        let welch_t_milli = if standard_error == 0.0 {
            0
        } else {
            ((accepted_mean - rejected_mean).abs() / standard_error * 1000.0) as u64
        };

        let (counter_source, counter_frequency) = cycle_counter();
        println!(
            "MLKEM_CYCLE_COUNTER source={counter_source} freq_hz={counter_frequency} posture=classified-not-proved-ct"
        );
        println!(
            "MLKEM_CYCLES case=accepted samples={samples} median_cycles={accepted_median} p95_cycles={accepted_p95} posture=classified-not-proved-ct"
        );
        println!(
            "MLKEM_CYCLES case=implicit_rejection samples={samples} median_cycles={rejected_median} p95_cycles={rejected_p95} posture=classified-not-proved-ct"
        );
        println!(
            "MLKEM_CYCLES_PAIR samples={samples} median_abs_delta_cycles={pair_median} p95_abs_delta_cycles={pair_p95} posture=classified-not-proved-ct"
        );
        println!(
            "MLKEM_CYCLES_EFFECT samples={samples} accepted_mean_cycles={accepted_mean:.0} rejected_mean_cycles={rejected_mean:.0} welch_t_milli={welch_t_milli} posture=classified-not-proved-ct"
        );
    }

    #[test]
    fn kem_768_keygen_matches_acvp_fips203_vector_26() {

        let d = [
            0xe5, 0x82, 0xb7, 0xd7, 0x5e, 0x6c, 0x80, 0xb0, 0x5a, 0xe3, 0x92, 0xa1, 0xfc, 0x9f,
            0x71, 0x53, 0xb1, 0x23, 0x90, 0xfd, 0x99, 0x93, 0x03, 0x68, 0xcc, 0x67, 0xa7, 0x68,
            0xba, 0xeb, 0xc8, 0xa0,
        ];
        let z = [
            0x1c, 0xda, 0xcb, 0x87, 0x40, 0xc0, 0xb8, 0x7c, 0x4a, 0x37, 0x95, 0x75, 0xf1, 0x87,
            0xb3, 0x67, 0xcb, 0xfa, 0x3b, 0x30, 0x0b, 0xf5, 0x91, 0xb1, 0x09, 0xf7, 0x98, 0x16,
            0xe9, 0xcb, 0xe8, 0xf0,
        ];
        let keys = mlkem768_keygen_internal(&d, &z);

        assert_eq!(
            crate::digest_sha256(&keys.encapsulation_key),
            [
                0x41, 0x58, 0xf6, 0xaf, 0xb5, 0xe5, 0x16, 0xc9, 0x9f, 0x1d, 0xa0, 0x7d, 0xa8, 0xc6,
                0x51, 0x34, 0x84, 0x22, 0xb1, 0x7c, 0x1f, 0x4e, 0x9a, 0x08, 0xad, 0x73, 0xfb, 0x1f,
                0x91, 0x24, 0x9b, 0x3e,
            ]
        );
        assert_eq!(
            crate::digest_sha256(&keys.decapsulation_key),
            [
                0x7a, 0xab, 0x35, 0x83, 0x92, 0x07, 0xf7, 0x2b, 0x31, 0x0a, 0xbe, 0x36, 0xe2, 0xda,
                0xa1, 0xcc, 0x7f, 0xf6, 0xf7, 0xfa, 0x89, 0x41, 0xe4, 0x39, 0x96, 0x7c, 0xd4, 0x7d,
                0x9b, 0x43, 0x70, 0x79,
            ]
        );
    }

    #[test]
    fn kem_768_encaps_matches_acvp_fips203_vector_26() {

        let mut vector =
            include_str!("../tests/fixtures/mlkem768-acvp-encaps-tg2-tc26.txt").lines();
        let encapsulation_key =
            decode_hex::<ML_KEM_768_ENCRYPTION_KEY_BYTES>(vector.next().unwrap());
        let message = decode_hex::<32>(vector.next().unwrap());
        let expected_shared_secret = decode_hex::<32>(vector.next().unwrap());
        assert!(vector.next().is_none());

        assert_eq!(mlkem768_encapsulation_key_check(&encapsulation_key), Ok(()));

        let (shared_secret, ciphertext) =
            mlkem768_encaps_internal(&encapsulation_key, &message).unwrap();
        assert_eq!(*shared_secret, expected_shared_secret);
        assert_eq!(
            crate::digest_sha256(&ciphertext),
            [
                0x6a, 0xa5, 0x61, 0x8f, 0xa7, 0xe3, 0x24, 0x46, 0x60, 0x3b, 0x9b, 0x82, 0x8f, 0x03,
                0x67, 0xfd, 0xe9, 0x29, 0x30, 0x5f, 0x42, 0x2d, 0x29, 0xfb, 0xbd, 0x5e, 0x36, 0xe9,
                0x8c, 0x94, 0xf0, 0x7c,
            ]
        );
    }

    #[test]
    fn encapsulation_key_check_refuses_noncanonical_polynomials() {
        let keys = mlkem768_keygen_internal(&[0x18; 32], &[0xe7; 32]);
        assert_eq!(
            mlkem768_encapsulation_key_check(&keys.encapsulation_key),
            Ok(())
        );
        assert_eq!(
            mlkem768_encapsulation_key_check(&keys.encapsulation_key[..1183]),
            Err(MlKemError::InvalidKeyLength)
        );

        let mut noncanonical = keys.encapsulation_key;
        noncanonical[0] = 0xff;
        noncanonical[1] = (noncanonical[1] & 0xf0) | 0x0f;
        assert_eq!(
            mlkem768_encapsulation_key_check(&noncanonical),
            Err(MlKemError::InvalidEncapsulationKey)
        );
    }

    #[test]
    fn kem_768_decaps_matches_acvp_fips203_vector_86() {

        let mut vector =
            include_str!("../tests/fixtures/mlkem768-acvp-decaps-tg5-tc86.txt").lines();
        let decapsulation_key =
            decode_hex::<ML_KEM_768_DECAPSULATION_KEY_BYTES>(vector.next().unwrap());
        let ciphertext = decode_hex::<ML_KEM_768_CIPHERTEXT_BYTES>(vector.next().unwrap());
        let expected_shared_secret = decode_hex::<32>(vector.next().unwrap());
        assert!(vector.next().is_none());

        assert_eq!(
            *mlkem768_decaps_internal(&decapsulation_key, &ciphertext).unwrap(),
            expected_shared_secret
        );
    }

    #[test]
    fn x25519_mlkem768_hybrid_encoding_preserves_rfc10024_order() {
        assert_eq!(TLS_GROUP_X25519_MLKEM768, 0x11ec);
        let encapsulation_key = [0xa1u8; ML_KEM_768_ENCRYPTION_KEY_BYTES];
        let ciphertext = [0xb2u8; ML_KEM_768_CIPHERTEXT_BYTES];
        let x25519_public = [0xc3u8; 32];
        let mlkem_secret = [0xd4u8; 32];
        let x25519_secret = [0xe5u8; 32];

        let client_share = encode_x25519_mlkem768_client_share(&encapsulation_key, &x25519_public);
        assert_eq!(client_share.len(), 1216);
        assert_eq!(&client_share[..1184], &encapsulation_key);
        assert_eq!(&client_share[1184..], &x25519_public);
        assert_eq!(
            decode_x25519_mlkem768_client_share(&client_share).unwrap(),
            (encapsulation_key, x25519_public)
        );

        let server_share = encode_x25519_mlkem768_server_share(&ciphertext, &x25519_public);
        assert_eq!(server_share.len(), 1120);
        assert_eq!(&server_share[..1088], &ciphertext);
        assert_eq!(&server_share[1088..], &x25519_public);
        assert_eq!(
            decode_x25519_mlkem768_server_share(&server_share).unwrap(),
            (ciphertext, x25519_public)
        );
        assert_eq!(
            decode_x25519_mlkem768_client_share(&client_share[..1215]),
            Err(MlKemError::InvalidHybridShareLength)
        );
        assert_eq!(
            decode_x25519_mlkem768_server_share(&server_share[..1119]),
            Err(MlKemError::InvalidHybridShareLength)
        );

        let secret = combine_x25519_mlkem768_shared_secrets(&mlkem_secret, &x25519_secret);
        assert_eq!(&secret.as_bytes()[..32], &mlkem_secret);
        assert_eq!(&secret.as_bytes()[32..], &x25519_secret);
    }

    #[test]
    fn hybrid_client_owner_rejects_an_all_zero_x25519_component() {
        let client = X25519MlKem768ClientKeyShare::generate().unwrap();
        assert_eq!(X25519MlKem768ClientKeyShare::GROUP, 0x11ec);
        assert_eq!(client.public_share().len(), 1216);

        let server_share =
            encode_x25519_mlkem768_server_share(&[0u8; ML_KEM_768_CIPHERTEXT_BYTES], &[0u8; 32]);
        assert!(matches!(
            client.shared_secret(&server_share),
            Err(MlKemError::InvalidHybridX25519SharedSecret)
        ));
    }

    #[test]
    fn hybrid_client_owner_combines_the_two_agreements_in_rfc10024_order() {
        let client = X25519MlKem768ClientKeyShare::generate().unwrap();
        let (encapsulation_key, client_x25519_public) =
            decode_x25519_mlkem768_client_share(client.public_share()).unwrap();
        let (mlkem_secret, ciphertext) =
            mlkem768_encaps_internal(&encapsulation_key, &[0x6a; 32]).unwrap();
        let server_x25519_scalar = [0x37; 32];
        let server_x25519_public: [u8; 32] = crate::x25519_base(&server_x25519_scalar)
            .try_into()
            .expect("x25519 base multiplication has a fixed 32-byte result");
        let server_x25519_secret =
            crate::x25519_fixed(&server_x25519_scalar, &client_x25519_public);
        let server_share = encode_x25519_mlkem768_server_share(&ciphertext, &server_x25519_public);

        assert_eq!(
            client.shared_secret(&server_share).unwrap().as_bytes(),
            combine_x25519_mlkem768_shared_secrets(&*mlkem_secret, &server_x25519_secret)
                .as_bytes()
        );
    }

    #[test]
    fn hybrid_key_share_owners_agree_without_tls_admission() {
        let client = X25519MlKem768ClientKeyShare::generate().unwrap();
        let server = X25519MlKem768ServerKeyShare::respond(client.public_share()).unwrap();
        assert_eq!(server.public_share().len(), 1120);
        assert_eq!(
            client
                .shared_secret(server.public_share())
                .unwrap()
                .as_bytes(),
            server.shared_secret().as_bytes()
        );
    }

    #[test]
    fn hybrid_key_share_owners_wipe_retained_private_state() {
        let mut client = X25519MlKem768ClientKeyShare::generate().unwrap();
        assert!(client.kem.decapsulation_key.iter().any(|byte| *byte != 0));
        assert!(client.x25519_scalar.iter().any(|byte| *byte != 0));
        client.zeroize();
        assert!(client.kem.decapsulation_key.iter().all(|byte| *byte == 0));
        assert!(client.x25519_scalar.iter().all(|byte| *byte == 0));

        let client = X25519MlKem768ClientKeyShare::generate().unwrap();
        let mut server = X25519MlKem768ServerKeyShare::respond(client.public_share()).unwrap();
        assert!(server
            .shared_secret
            .as_bytes()
            .iter()
            .any(|byte| *byte != 0));
        server.zeroize();
        assert!(server
            .shared_secret
            .as_bytes()
            .iter()
            .all(|byte| *byte == 0));
    }

    #[test]
    fn hybrid_shared_secret_owner_wipes_combined_secret() {
        let client = X25519MlKem768ClientKeyShare::generate().unwrap();
        let server = X25519MlKem768ServerKeyShare::respond(client.public_share()).unwrap();
        let mut shared_secret = client.shared_secret(server.public_share()).unwrap();
        assert!(shared_secret.as_bytes().iter().any(|byte| *byte != 0));
        shared_secret.zeroize();
        assert!(shared_secret.as_bytes().iter().all(|byte| *byte == 0));
    }
}

pub const ML_KEM_SEED_BYTES: usize = 64;
pub const ML_KEM_SHARED_SECRET_BYTES: usize = 32;

pub fn mlkem768_keygen(
    seed: &[u8],
) -> Result<([u8; ML_KEM_768_ENCRYPTION_KEY_BYTES], Vec<u8>), MlKemError> {
    if seed.len() != ML_KEM_SEED_BYTES {
        return Err(MlKemError::InvalidKeyLength);
    }
    let mut d = Wiped::new([0u8; 32]);
    let mut z = Wiped::new([0u8; 32]);
    d.copy_from_slice(&seed[..32]);
    z.copy_from_slice(&seed[32..]);
    let pair = mlkem768_keygen_internal(&d, &z);
    Ok((pair.encapsulation_key, pair.decapsulation_key.to_vec()))
}

pub fn mlkem768_encapsulate(
    encapsulation_key: &[u8],
) -> Result<([u8; ML_KEM_SHARED_SECRET_BYTES], Vec<u8>), MlKemError> {
    let mut m = Wiped::new([0u8; 32]);
    if crate::get_random_values(&mut m[..]).is_err() {
        return Err(MlKemError::RandomnessUnavailable);
    }
    mlkem768_encapsulate_derand(encapsulation_key, &m)
}

pub fn mlkem768_encapsulate_derand(
    encapsulation_key: &[u8],
    m: &[u8; 32],
) -> Result<([u8; ML_KEM_SHARED_SECRET_BYTES], Vec<u8>), MlKemError> {
    mlkem768_encapsulation_key_check(encapsulation_key)?;
    let (shared, ciphertext) = mlkem768_encaps_internal(encapsulation_key, m)?;
    Ok((*shared, ciphertext.to_vec()))
}

pub fn mlkem768_decapsulate(
    decapsulation_key: &[u8],
    ciphertext: &[u8],
) -> Result<[u8; ML_KEM_SHARED_SECRET_BYTES], MlKemError> {
    if decapsulation_key.len() != ML_KEM_768_DECAPSULATION_KEY_BYTES {
        return Err(MlKemError::InvalidKeyLength);
    }
    if mlkem_h(&decapsulation_key[1152..2336])[..] != decapsulation_key[2336..2368] {
        return Err(MlKemError::InvalidKeyLength);
    }
    let shared = mlkem768_decaps_internal(decapsulation_key, ciphertext)?;
    Ok(*shared)
}

#[cfg(test)]
mod public_kem_contract_tests {
    use super::*;
    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    const NODE_V26_MLKEM768: &[(&str, &str, &str, &str)] = &[
        ("e717c9f1037d6d7cb4d461064a73cdad47f4d153c90fb322e769991dba3f8888420661b828f42f1b56e622000741ddd53273a1da3395a568179b2da1bf666b96", "0d8c3b9d7196fef1b347e9dab7fd7d1df91945469ada85633f1dacbdcc35489f", "6eb296634d1c1debbdd926201546a489056f7a8322a549d0f7081344a0c60aca2ae0bcc3a423c379ecbd2bb4fc537c8b88627e772fe5a3c3de1dc8102c428d49d16dac39a6c52640dbe91d432167f484b3cf125788b712386145976d6fabeeb4c98aa6ff8cf8846930adae0c86065f85eef057edf0d5d67bdaf7036e44d0eb18d807efea9a4a0f209f9b0bdbdd9bc070af19c0d018736d7403bdf9a9b06aeeca93d466201641d3f3f63574aab93aac5df4dbc63d8b2a7a6f19b396903312eadf459940256ebd574571bbb25ed671643d4e543bc2bbfb960352fcf092aa57baceba416293142a577619d9a02cccd0919c718da68273d3977f51bbebd10f3f532e10cf8f2d7b4951ab18285bb8411ac646fbc7e79bb77fc576dd968aa4746aa7ce933463f327617897aac79636137c9b9017e18817a69d706a303be049168b8e1c1075e4d67a11b65011202e6122d435461a3af872d6bd6b71f097780377ee5436644b1e1ba912e3bf95a4c5e227dd9fbbb6ea1dbda83684e5211f92d891b13f27b1f24f3e2864ac231d6a7fdf06f9606acd8f1b16ffe5933197cf42c03c4ebd5a5f9274a4037f6dd315eac7059eb7e92c08ddc7032fc1c3f402eeacab1aa68ed82d6a7f43ff07e76896f0859cf2570d955141f095d2ef9f2717150fa6d03b10ff0064311b67ce014675323210a7feadc816b04e0e4db5116440a82c5ef61f5d89a5b22ef904e9e8b052cf953952a8ea40a53380d09863f1ab1aee85a2b012ca87ead42adfb81a75e02c3691cffb34b4dfbc5868655649011ff88e136b293ab921e153159e19215410f0b48405ad7fcd071b9a8db150c00269960ba04cea3caf0aeb997d85793319ed89dd6eb73d1dbe94f78f657e0a2a7d1a2fb21cf776c9149b47b74e367cfba521c6006f2e1e642b954e35f0a7c53d26225bd1a250c9e9d1b88e24203eb45686f206cbf85176c4cebfe3a64ecfb27f75fd8bfc2f546cd8d1160e43518a8182328068117e0fcedcfb7a172ba83adda15b2539423689501b825d6eead81eac98317227dee8ee7fc160537a6c2c5b272d9a049220e11c71649e6de78f73d105d3f39440a1c47d3eee4bb136bb1cd1eb6e1323caad2aabe6127e60e52dd05b5494940cec5e5e7d4c2107680cf300a89e1de27b02e88149dbbab93a3af66a8a0302e629382868bd0a208e291fb2d2a76584c1781addfd5a1ae2ff6f9d287052885adc58a2e8e5a33310589544ba9e91ca3619380e78eb36194940d7790ed6bf99485bccb883210e23727bd17152ae4bd75ed5546d7e381f6e1176bfe0d8ec990d9144ab5e079284224a66cc845f76c34b5d6dfd7199a619b7e103befa44278e183476251dd2625f7b8ff4efc1d9de149914d071be37647324514ff5359b35c15b83fefe74fbc6ff5de6bdf0f09b27a2cb976b1410c17b9614fafeb3bece4eb311a53dab7cc975edb0b72e59e443577fdba3861b776ddb639ff2515693c6910b68d73755b7f11e1374843cad4fc8c792f6daf91af82b94f93f80ff29", "6b2043176bbc9927f8fe7cf265f713e35955a3ddcfe9db620ceea3b7844f6ad4"),
        ("a46bdbdc5bdd456c3ed9d9eae9466dcecf29c76688cbeb0b6db100ac8b8400ce5618aab1dc733f3aa11e53bba93112596306ed1c4b9301648f3d6afac5fc26c1", "a6434608881cafa870ac378c69d03b6febb2e70dec049f8e4df3b81b09a31afb", "d78c2975ff63a016214ced97034187e4a3526f64fbf82a0b16f705ef2d87e1fc7b28def043738d3001ca288745fc820a0522d2431a4d2d3f55d22356ca9dd6510e0a9172275f6a3ef46a4a0a5c558fa8bae69ed20a3cc79cf1a7a861b830bd85c6358a29d7be91b98b73a06601a1bbb8c99ac3cac3665cfbeea9425a7adf7697616b186208e147061a426e605c3e94641f375b19b98000b1e57e8c1fb402ee7a64afca85ef035aaa5a63c2e4fe1496c065daf9db801834409051d3972a198e0814314146108c71c09895b2207bd23209455da31d7f6b6620b0a642649dc4c9a77fa08f23e10b49989c4061f5267626d652453d28e8b3d53e00eb881b806581038bad3bf1237cabd38c6bfd4dfa4857b00585755088e423924a0c8468e2d3071b4c20b45d8f4f9f610071bfe98065b73e55c82942bacdf5f09727bb97b1e86aa938c47e762f3d710193e43772b428b2fbf284764035fe0bf6cb78ca7d74ebc772e54102501221da7eb60582274eb9cfb27249f6df1782ac6b1faa223467a76c52937c93cf26b9a952bc2337e3dd22cb58345a74437a526154b85d383ea7386360451aa8b2e6a9b1fedecdf9184f2621a7c0db154941ebb0c0af17dee1ca78a77b8163b9688b59a93e03b29517917785a53b688eefe77a601fe5a4c7c17175c4a25c64b787badd065ba8906fef4080042c86f676514ac68c75d519b198bfcb2955fdd8f2a706d3b6247e39c459db3874a9aec14c236da7f6c3542667cf6e6259f1f8a786d1205ca01bc598e25626d20acfc6f8dfa54675de1101ef8b28182ebdb919de215e7541f8dc347d24c3ad8c9b05a5d1ad4516b399e1c38b1a6660731dd06b3e7c5aadb8b88ec5b900b92da1e4eae7bdecaccbffe6241f611665041ccabb564e37c5520bf5fc3fea3da71929b4a09ca7039a1764663b7b29d78410b7984423e29324e52a0185a361f83c8bdaf96a7d2f367271edd548b9a0180bf0cc564e18dc4ebe82ba19372939571a8473f699fd04e14335387a8c313e7841651015d19b1178964152ff9a8c964406782cc3ca195e3ae2412a75f640a9ad00a7ba7702c53d0f5e3f685df5cf2469c11ff47faeb47ebaebe3024f737793ea0e23f4b409d0ddb67631f5e9530e32291216deb71c64c2dbde218ed3a5ba8f9315de45ad5a7f0a5b1c1c2d5178098c0833525a3718810a96f47ed81fe986c35ac62eb9adf9f6cf7728c4bca0f48cf40f81c6003698d7ce76c4547471c6d9ef96fa372261b299c113aa25889e473fce6d389aa8121145584bcdb2136c6435b2ed7e25da24dd14fd2579a761c139848def3d45d026071c26752843de978a1d2292c6856d4cad137a17e61d92f3c126c1b92f9dad5dba09458a78cb16b172b6bdb2c5c50f8ae4540256c053a7b3fa2306c127b42930cd5065fcbfd7f1f6c3179ad0ba5164b9e233fedbd9da7a28ebdc9067a12d49fd59a91a28307fac712d354a758fbd9e50d1017edb030aaaec5334b8e9e760282928736a790366a0f3b319d3a238a59bae85", "52bcb1a990a8dd85de3b04ce7e29d06494129594769a0afd105f82f5c98d8717"),
        ("dd17efd482ba46636388afff8ad292c372253939bca609fe3e8e46fd0eacd05cd7248c8e0545e67568e698d85a6db5975bb032da342f2c6f4d22e0ab285a77c5", "d855f8412890f50bfc5961047133e1587dafc26e6ad1359a06f574de1b712535", "3c1613698803226b56c54a2ea24c404ff3399d24999cf013789363295aa8c89938d56a8739b7b140bda8315c69edebdfe99dc5723927f7153bc3236aeff1348fa4122f1cf46147b156c0d7647ff0ca495153a2613ea6f429a342399346dc1a2e011a136035b91fe7de1e88b57837e360fe7c7bbd4ed6c2272a2137cc338b374a3188512894bfb51cb7a3247631b17e68bb2a3915574d7b6fb2693e941fd0f04322f08c3b6a3267e38f950a55aab904793b803c30e616ca79315ddc4e21457d45af9c2bb94d8a0b4fb941b63cd15b25bb215b9f299878b5369c4bc1a36d6e126f28463e67c42fa5344b2e889e6df47b4cc544130e5ec21eed60f1cea526a3a90be7b3a0970ebd02bbe9544165e6c7572c2037964dad7196adf1aa99e717a3db31366b48073d82e604c80082e8484101a2138d68f6c664681febcd44023487607b3d3d045410c637e9ccb6374d33598385888460fa87ae5a880fc827798a8f7a72600f84d3d0c0058da45bf1bb46ab9aff6f6c57ecdb2670f9aa96abf2eb0a0541d4f7e311d3d97bab419cec583d3fe89e4a7cf76df12a31e4c7eba3b68b6e69c595a227089dd2495fe8d19debaae59608e62bd1cf5e4a78d82e3babf32f5ee6eff9890201dd3e55186c0f60611dd8ac8ec49427155cd8786228455d5f630477b0ba898a231223bf509f9a7bf2ae8b9536fbdfd8623865362a484623385677c70a952965220dc43e976ac7203d200a834af752db9716d928025dea7ee5b95c0253416f0350b15ebdd8c4a770fdd483af2f98291ffcdc15f1071ecaa5927fb621554b31a20b78c8e44b99e681aae6f6a9890d380566a129082a3c9f137ad8e32bd245bda858e0d95d1a3a616ad3c8143f2e556e4b6954568f58b9acadb90eef865e78234f351c413eae4f355538f0b88f8679f6223e7156cad5c2617a251f674303281dd370e6b987c628068bec9c00bc8c0b6714090d861e9bafe98d1783105989631dcf56793307d97eebdef2519c79cfe239334853d288586bce4519835e22d8d335c1bc8ca0001b228aa358ce21302d9bf5a408d599d3c953cc9ae640b1c5770667e7cc3e2e8618f48021356aed6685e51c01cfd46f8b96130293b07fdaaf22a62c6d13da71a649cd9a0c27f5fd4901800c3922b5fba8d00f77ab8dabf1409552d839db792bc82a68f5a37381098c4b81fda3a74d5ecf3ebbddc6fe6eebdb8b64fd0a8eeb4f9e08ab7e22ec2d85e17b8fa25716fbd36d73ceed82291509e34a4c31e5406d4047dfaeb29208e84cc4df38a83da4eda711a4667b985c9bf31fe55e729b55d153a44024dfc1963bf518231426190241a4db071a582f1c965fc27614890cf2e25e7ae402376df5256f4124453548457db797749c289f457a127d6f49a7dbe456b61a62de9e65c0e97619466686213a6cb8adf3539a862561f78641ae4fb52b9313d0aae88942c24aafcf350eba9b82d5fa08aba60b4e8ab05c72399b6b5eea89b6ca6fb18744e2464d0d36c295867630973bc3ffb81c2f531eeb4d", "591930a5873f3573901f275072ab8dc8314c20a1efd09c4d6c54a757c8cec565"),
        ("075b2e6bbc043df3222d24205d79ecfe1dda0020e49d7ab6cc61e013c487e12417767cb0a28fc15bdfb254965e531a6eb2bfa1ff1fa9d653e744747baf545375", "4457425bec9cd4fed284a3d6a5c3f26416657aee431f99205145e0fef8c47b8e", "3d33cdec4e1053130ba2dffae7c216d8b8eef15dfeee2f7992c00816d69251d166364a671332eb03473f0943f354578108ac77b7df7c367525e3fadaf41961c06e0705e10f7b26167e337945f25647a3171c7570c6985962c742c77c97ec53bd980761fd9ac982aef74ed93f77cebb9628f93ff4fa7e86e2adf387e0e616d8542845258bb6b2d00ef1ede12698eb701e6490eede424fec88561b44f0c5e7644d1e504346f3a96c7197b5128346e437d8367021a66c2ade515ae91a33d1a4e2311f08bf239826f0cc10742c27a3ee53cabb1421e188cee05712d49dc5bfb4d5c51d2675dc6532e613003387891ab490e9d5503f2c317240b5c2e9ef1fd8901888b6c64010feea34d3cb760dd7aa958afc601b0d3f8f7df1faad5f07bb6940eead89140ed2c14295d2a7d68a6ce8b61addc2641bf76e1d380256ee449f5718151fbbbf0d259e81d4780c82af8837ec18908d0b1c761ac17dd7a3529796b01280f57479b7eb1e4db3bb0ee0a61c081cfb518697d0d4f6bf6553db8a168f3d601b71c85d11390d654e930dcfc8f9b55759c90ed25a7cdde79d77983d35ed6142c88caa69156a658675678e277ac40098e8dd25dcc3e2b54161e3c74e62e46c36b87e452fb41dcad3abf873c76a327dca25efca49fd4da02c6756b23b6bd089e7cf8feab85fc80c429b05bf04bad16748167fe362ba278c2745ed2fb11e1e6053f0cc0a37981634cd2564ca58c191d550525e9116849f692f2555597938f84a70845a9c69474664287511f61d9e1db9e481d134a038dfa2603f51654af4a1b8719cfe494e582410f1a4ec29dbf7606ea6dd2608d5b8fc17f316cbf7dff6af4c8af097d8abfc62a96a594796cdac299700a4388c9c391e8687483e2cad0ba0f4ad3373ba007fa3fbb0b241dbf05085821f29d10e1f635b025a2640b39e288b619896680231d46a36997441266d4e766820fe6cd5f8683bcf2a894564273b6e504a751b666b6a348736bba1750eaec503cb1cae0e7c8187df7f1be9664e95378b3d9f2e00a951adffc208cb63c2d169877e7cada96fcf99ec511537e0bf2ba7331d1a190ebf7b1ca70dd75b4af24c5b4d881adef3ba0d12632e9df59175fdaade0ec9df2cf09fd7be926fbbc980831a4ee53ff1496eaf86fefe83660da877327dee84a06de237988c58f9e46e16067bd4498a8c5f6ad47318aae677d02d09e2a6fde6a7958205f24071c03c7033e5bc689577dcdba1f1c370a8a7c0c7150f2213b6f4f11e9b2aad387d27a11f8c1d29a91615828dcdb7271d776e83eee90487ac92593f2bb7954aa929a8ba67b25169abe8bdf6c240ca2531960dad2ea9a415cdfb99a85f4cd8b6482a63b916d8e740ff535ef8ec54524265faab09109dc19dcdab31f5feb45e91cee06298d2cbd4ca161b81b42a6a8f260649bbfab8c9f292e93f3b2ae8cb2ec0b8dcd910602c1a52bbe4b223dbfbb21f92f140afcf78e422816afb420280d62c8a0bfe305c980a446ef34c3f55f3775cf777a0877a581c55b82e2e18", "3fcd55e5088485189ca01d36645fe7ed5d76fbf7da6fd19c53f5b0de190c4531"),
    ];

    #[test]
    fn node_v26_keygen_and_decapsulation_interop() {
        for &(seed, ek_sha256, ct, ss) in NODE_V26_MLKEM768 {
            let (ek, dk) = mlkem768_keygen(&unhex(seed)).unwrap();
            assert_eq!(
                hex(&crate::digest_sha256(&ek)),
                ek_sha256,
                "encapsulation key differs from Node"
            );
            assert_eq!(
                hex(&mlkem768_decapsulate(&dk, &unhex(ct)).unwrap()),
                ss,
                "shared secret differs from Node"
            );

            let mut bad = unhex(ct);
            bad[0] ^= 1;
            assert_ne!(hex(&mlkem768_decapsulate(&dk, &bad).unwrap()), ss);
        }
    }

    #[test]
    fn encapsulate_decapsulate_round_trip_and_checks() {
        let seed: Vec<u8> = (0..64u8).collect();
        let (ek, dk) = mlkem768_keygen(&seed).unwrap();
        let (ss1, ct) = mlkem768_encapsulate(&ek).unwrap();
        assert_eq!(mlkem768_decapsulate(&dk, &ct).unwrap(), ss1);
        let (ss2, ct2) = mlkem768_encapsulate_derand(&ek, &[7u8; 32]).unwrap();
        assert_eq!(
            mlkem768_encapsulate_derand(&ek, &[7u8; 32]).unwrap(),
            (ss2, ct2.clone())
        );
        assert_eq!(mlkem768_decapsulate(&dk, &ct2).unwrap(), ss2);

        let mut bad_ek = ek;
        bad_ek[0] = 0xff;
        bad_ek[1] |= 0x0f;
        assert!(mlkem768_encapsulate(&bad_ek).is_err());

        let mut bad_dk = dk.clone();
        bad_dk[2336] ^= 1;
        assert!(mlkem768_decapsulate(&bad_dk, &ct).is_err());
        assert!(mlkem768_keygen(&seed[..63]).is_err());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MlKemParams {
    pub k: usize,
    pub eta1: usize,
    pub eta2: usize,
    pub du: usize,
    pub dv: usize,
}

pub const ML_KEM_512: MlKemParams = MlKemParams {
    k: 2,
    eta1: 3,
    eta2: 2,
    du: 10,
    dv: 4,
};
pub const ML_KEM_768: MlKemParams = MlKemParams {
    k: 3,
    eta1: 2,
    eta2: 2,
    du: 10,
    dv: 4,
};
pub const ML_KEM_1024: MlKemParams = MlKemParams {
    k: 4,
    eta1: 2,
    eta2: 2,
    du: 11,
    dv: 5,
};

impl MlKemParams {

    pub fn encapsulation_key_bytes(&self) -> usize {
        384 * self.k + 32
    }

    pub fn decapsulation_key_bytes(&self) -> usize {
        768 * self.k + 96
    }

    pub fn ciphertext_bytes(&self) -> usize {
        32 * (self.du * self.k + self.dv)
    }
}

fn noise(seed: &[u8; 32], nonce: u8, eta: usize) -> MlKemPolynomial {
    let mut bytes = Wiped::new(vec![0u8; 64 * eta]);
    mlkem_prf(seed, nonce, &mut bytes[..]);
    sample_poly_cbd(&bytes, eta).expect("PRF output length matches eta")
}

fn encode_polys(polys: &[MlKemPolynomial], bits: usize) -> Vec<u8> {
    encode_vector_unchecked(polys, bits)
}

fn decode_polys(bytes: &[u8], k: usize, bits: usize) -> Result<Vec<MlKemPolynomial>, MlKemError> {
    let per = 32 * bits;
    if bytes.len() != per * k {
        return Err(MlKemError::InvalidByteEncodingLength);
    }
    bytes
        .chunks_exact(per)
        .map(|c| byte_decode(c, bits))
        .collect()
}

fn pke_keygen(p: MlKemParams, d: &[u8; 32]) -> (Vec<u8>, Wiped<Vec<u8>>) {
    let mut g_input = Wiped::new([0u8; 33]);
    g_input[..32].copy_from_slice(d);
    g_input[32] = p.k as u8;
    let MlKemGOutput {
        first: rho,
        second: sigma,
    } = mlkem_g_owned(&g_input[..]);
    let s: Wiped<Vec<MlKemPolynomial>> =
        Wiped::new((0..p.k).map(|i| noise(&sigma, i as u8, p.eta1)).collect());
    let e: Wiped<Vec<MlKemPolynomial>> = Wiped::new(
        (0..p.k)
            .map(|i| noise(&sigma, (p.k + i) as u8, p.eta1))
            .collect(),
    );
    let s_ntt: Wiped<Vec<MlKemPolynomial>> = Wiped::new(s.iter().map(ntt).collect());
    let e_ntt: Wiped<Vec<MlKemPolynomial>> = Wiped::new(e.iter().map(ntt).collect());
    let t: Vec<MlKemPolynomial> = (0..p.k)
        .map(|row| {
            let a_row: Vec<MlKemPolynomial> =
                (0..p.k).map(|col| matrix_entry(&rho, row, col)).collect();
            add_polynomials(&ntt_dot(&a_row, &s_ntt), &e_ntt[row])
        })
        .collect();
    let mut ek = encode_polys(&t, 12);
    ek.extend_from_slice(&rho[..]);
    (ek, Wiped::new(encode_polys(&s_ntt, 12)))
}

fn pke_encrypt(
    p: MlKemParams,
    ek: &[u8],
    m: &[u8; 32],
    r: &[u8; 32],
) -> Result<Vec<u8>, MlKemError> {
    let t = decode_polys(&ek[..384 * p.k], p.k, 12)?;
    let rho: [u8; 32] = ek[384 * p.k..]
        .try_into()
        .map_err(|_| MlKemError::InvalidKeyLength)?;
    let y: Wiped<Vec<MlKemPolynomial>> =
        Wiped::new((0..p.k).map(|i| noise(r, i as u8, p.eta1)).collect());
    let e1: Wiped<Vec<MlKemPolynomial>> = Wiped::new(
        (0..p.k)
            .map(|i| noise(r, (p.k + i) as u8, p.eta2))
            .collect(),
    );
    let e2 = Wiped::new(noise(r, (2 * p.k) as u8, p.eta2));
    let y_ntt: Wiped<Vec<MlKemPolynomial>> = Wiped::new(y.iter().map(ntt).collect());
    let u: Wiped<Vec<MlKemPolynomial>> = Wiped::new(
        (0..p.k)
            .map(|col| {
                let a_col: Vec<MlKemPolynomial> =
                    (0..p.k).map(|row| matrix_entry(&rho, row, col)).collect();
                add_polynomials(&inverse_ntt(&ntt_dot(&a_col, &y_ntt)), &e1[col])
            })
            .collect(),
    );
    let mu = Wiped::new(message_to_poly(m)?);
    let v = Wiped::new(add_polynomials(
        &add_polynomials(&inverse_ntt(&ntt_dot(&t, &y_ntt)), &e2),
        &mu,
    ));
    let u_c: Wiped<Vec<MlKemPolynomial>> =
        Wiped::new(u.iter().map(|x| compress_unchecked(x, p.du)).collect());
    let v_c = Wiped::new(compress_unchecked(&v, p.dv));
    let mut ct = encode_polys(&u_c, p.du);
    ct.extend_from_slice(&encode_polys(std::slice::from_ref(&*v_c), p.dv));
    Ok(ct)
}

fn pke_decrypt(p: MlKemParams, dk_pke: &[u8], ct: &[u8]) -> Result<Wiped<[u8; 32]>, MlKemError> {
    let s_ntt = Wiped::new(decode_polys(dk_pke, p.k, 12)?);
    let split = 32 * p.du * p.k;
    let u = Wiped::new(
        decode_polys(&ct[..split], p.k, p.du)?
            .iter()
            .map(|x| decompress_unchecked(x, p.du))
            .collect::<Vec<_>>(),
    );
    let v = Wiped::new(decompress_unchecked(
        &byte_decode(&ct[split..], p.dv)?,
        p.dv,
    ));
    let u_ntt: Wiped<Vec<MlKemPolynomial>> = Wiped::new(u.iter().map(ntt).collect());
    let w = Wiped::new(subtract_polynomials(
        &v,
        &inverse_ntt(&ntt_dot(&s_ntt, &u_ntt)),
    ));
    Ok(poly_to_message_trusted(&w))
}

pub fn mlkem_keygen(p: MlKemParams, seed: &[u8]) -> Result<(Vec<u8>, Vec<u8>), MlKemError> {
    if seed.len() != ML_KEM_SEED_BYTES {
        return Err(MlKemError::InvalidKeyLength);
    }
    let d: [u8; 32] = seed[..32].try_into().unwrap();
    let d = Wiped::new(d);
    let (ek, dk_pke) = pke_keygen(p, &d);
    let mut dk = Vec::with_capacity(p.decapsulation_key_bytes());
    dk.extend_from_slice(&dk_pke);
    dk.extend_from_slice(&ek);
    dk.extend_from_slice(&mlkem_h(&ek));
    dk.extend_from_slice(&seed[32..]);
    Ok((ek, dk))
}

pub fn mlkem_encapsulation_key_check(p: MlKemParams, ek: &[u8]) -> Result<(), MlKemError> {
    if ek.len() != p.encapsulation_key_bytes() {
        return Err(MlKemError::InvalidKeyLength);
    }
    for chunk in ek[..384 * p.k].chunks_exact(384) {
        if byte_encode(&byte_decode(chunk, 12)?, 12)?.as_slice() != chunk {
            return Err(MlKemError::InvalidEncapsulationKey);
        }
    }
    Ok(())
}

pub fn mlkem_encapsulate_derand(
    p: MlKemParams,
    ek: &[u8],
    m: &[u8; 32],
) -> Result<([u8; ML_KEM_SHARED_SECRET_BYTES], Vec<u8>), MlKemError> {
    mlkem_encapsulation_key_check(p, ek)?;
    let mut input = Wiped::new([0u8; 64]);
    input[..32].copy_from_slice(m);
    input[32..].copy_from_slice(&mlkem_h(ek));
    let MlKemGOutput {
        first: shared,
        second: r,
    } = mlkem_g_owned(&input[..]);
    let ct = pke_encrypt(p, ek, m, &r)?;
    Ok((*shared, ct))
}

pub fn mlkem_encapsulate(
    p: MlKemParams,
    ek: &[u8],
) -> Result<([u8; ML_KEM_SHARED_SECRET_BYTES], Vec<u8>), MlKemError> {
    let mut m = Wiped::new([0u8; 32]);
    if crate::get_random_values(&mut m[..]).is_err() {
        return Err(MlKemError::RandomnessUnavailable);
    }
    mlkem_encapsulate_derand(p, ek, &m)
}

pub fn mlkem_decapsulate(
    p: MlKemParams,
    dk: &[u8],
    ct: &[u8],
) -> Result<[u8; ML_KEM_SHARED_SECRET_BYTES], MlKemError> {
    if dk.len() != p.decapsulation_key_bytes() {
        return Err(MlKemError::InvalidKeyLength);
    }
    if ct.len() != p.ciphertext_bytes() {
        return Err(MlKemError::InvalidCiphertextLength);
    }
    let (dk_pke, rest) = dk.split_at(384 * p.k);
    let (ek, rest) = rest.split_at(384 * p.k + 32);
    let (h, z) = rest.split_at(32);
    if mlkem_h(ek)[..] != *h {
        return Err(MlKemError::InvalidKeyLength);
    }
    let m = pke_decrypt(p, dk_pke, ct)?;
    let mut input = Wiped::new([0u8; 64]);
    input[..32].copy_from_slice(&m[..]);
    input[32..].copy_from_slice(h);
    let MlKemGOutput {
        first: candidate,
        second: r,
    } = mlkem_g_owned(&input[..]);
    let reproduced = Wiped::new(pke_encrypt(p, ek, &m, &r)?);
    let mut rej_input = Wiped::new(Vec::with_capacity(32 + ct.len()));
    rej_input.extend_from_slice(z);
    rej_input.extend_from_slice(ct);
    let rejected = mlkem_j(&rej_input);
    let accept = constant_time_match(ct, &reproduced);
    Ok(std::array::from_fn(|i| {
        (candidate[i] & accept) | (rejected[i] & !accept)
    }))
}

#[cfg(test)]
mod parameterized_kem_tests {
    use super::*;
    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    const NODE_V26_MLKEM: &[(MlKemParams, &str, &str, &str, &str)] = &[
        (ML_KEM_512, "538ec2fc3d3cc8257bbe963672b8599033b103da6de951f44e34e718eeeeda6e9e134be431d65f391ae0d0fd8f8192c9d0624e77a3ad9efb951446377250cdf7", "1568b48a5261cab4ddc7314926d336ae927f33fdd035705de3abbca20a939374", "df7168b1e9fe0479ab64d6282b8ef18eba363aedc1506f9f9f96f595158015c9c9dea98d59c97c29d17d3ea1283a7060cfd3e57e896475558c58cfcf5a3d1532726fb16454bae30ebcafe797a2d703188ebb1480778e89fc893438afd277cb4466811acb1307fd5394d3bb121231f082152f9bb62bc72d445b22cbce91e650b5c0db6de3335d6658f75dcb62a929d5bc52567407cc5ae0a3cc1f1388cbd0d469c19911c1d81fa6de88015cb6b504567307856aa1202e2e0d3031f48bd6b7b24c837c6aca7fabcfb1a075af54a6c3955987bd80b5a640f2946cdffda775f67924192f9c3fdf65d37670fd9bc8e7b59e973201934703462a61edb56bec89b22df2760cf0a7f3e9d6099d01563be242adb6c943bb9fc0cb7b1c7ee53272f6f9aa0ff3eeb6991ca5495a6fc0fc031ee8c1552fd416f22758e8d6f0ceb1556ba7d56093e776a3512d5f366fc12d8b397dfcbc0965fa18f090a42b64cd73befb42a6fcc1f8ac498e613f79e5450873e4dfc29079a276b43976dc3bb8369ea3e94439bb12290d56d678bec8b642ccff77a55e8394f9d602d804e570fdf646e9ddbfd270d0b7bcc08b6f253e7e1b2f88a07bae4efbfb0e0ded3a25b0e4affc5ee4e9968bce9fba2044d99f37aa903a8b12e8cedb2e3139ae41b7412e0deb5108626ab0f345ed1a5a8cfe92097ae9be09b43ec250722550fc5a30c313cdabbcf1336ce1f063ba3c4fdb4eb5e04ad7b6cf9220af9c7509feecdd04c5d57d4b19d0edb8baf97067e073629bd1696dcf5b72676a1714160cd5d659887624f7b1b1ab4fe44492ad55ebcb6951139e1d2706959754d5240d1ddc090835c21c4ac826abfdb15bb32124464fa69a14548cf38328e17ba913a07ede970fc0921aa3b250c1746fd8c3c3be342d7596567a8ebe1d72f665b9ad51432089a4ce7d3cd3643fe6fdc561a92418d1e48df8d802f53ab9b98cc64a2130264a28c05b97ea7f660b2ed9bfd44f44b4fa5947959ebd47363026d1dc605535d9249b2541304ba36d626d0ee16f6045e9e202b5b404c9cc1b6bd523bf68a2f1ec6534cacea457978d8cce66f35bed", "e699e8e45048ca365d64ca93c83dbd472349cc0c6be08b3b0239822c60015e16"),
        (ML_KEM_512, "9567d5cdf59bbc054c53bdfdd15d14c41e67debd9eb27933599ff2263b5401c60d24ca96a59fea3262dd9839f6f6fbbd80e34dfa4ddd6c4d85ff3dbde6aa6b8a", "9af199ea7e993a78e5275a499e8a6eeeeb5125e9f57ac850ecf67f237d00c473", "f1e9aa886a5d97a0ea588dcc73c7d2613ebd5df95ebc089aa6643788197bb517c7f8728a85e3c3734c45a0fdc690ea628f4ae4ef040167611aebee491b8f8cd96273c1dadb31292d5d0b203706c00361fb25d17a547685fbd687f6fda749805f47ee57ffb4465d3a624bb7ba9ffa016beccda5cbdba75174718a00fe14246fa2ce2ff40e37778238461297567384930967575ccf9a93745c82d89b1021880cc72c3ee5cc6de33e52cc542d25b39a6dc8cd38755a5aa12af16edb4b6db267651afe7af780d10584a7935717d444e5ba4567b3808d8fbdc76d818c28f4ae8b481c173ff69da023ef44978567d3edcedbd76f865cca32448dd7f8f30290ce1feb7d7dfb8de62924c3ab0b223ef889e34507b6e10f20e63a9953fffa34c1cbac15d8cfeebbc70540157ab07be4b00dadb7c8633846a2d526ea3b478db1f8320f1b43ba81dcd393bcc4a9f0a8cd7e50fe1f8a5312d8fc376ab9193f49018a846e3d26cae66f318ebb0de35c08dfcff4e816caedce6ce26e728cb0f958b6ad4b8dc9e4de2044df4772b4fc06ee328d3482bd89abcc73acf5ca4a7c19b91664466bb9f4bac3d18421ca1ed648b2324998e866aa2c06e2c10fa00a138aebee367f53037380c5d875cce1cd68441f0096d4c6dbcdb6ebcf696465f2277ddc05001e1b84bcf9280e3238cc855fec27e438fb4b531afa67f89e9fe29b50f68380c91ae5cec87afabe0eecd0ba0b50ad5a50470c684558f91f93e78e00ae84b60205a0bb9afbc557dc1179d4b77cc857c5e9589ff993a00c0236d2609b2301f6397a045f0a2bc58b3bc4506a8e665bad0299098d534a62e5f49599e556780292f9aea47f05e595be3fcf70935e4cdafc261f44024a15852838407607fd5ad12ee858ebd8dd53da63c74ef3f2c1661692893aed9738e8905bfc478442aa9ca21bd00deb7a2473ba341b6d1863939a7bd215a8edd6ea4aac6a6ad2da953a1ec45f019a3db7c7174738a17520d5d31988a652614d2655934754f778d36ee68f3bc903ad6bf3b25df64e9d1f17158f004eae4a57a342ee961ed5d32964a34cd1c50815cd288ff1b7", "2a459530df6a73dcc6ea5d21d631ec0eba6fa2b7d0a5a1c5aee22809ac4a52a0"),
        (ML_KEM_512, "c5af9552c9914bfce9e9d97d34194870a754857428b60b523bbef48fc7acbad4d352eca6d81fa78952941fc059202d3ce858463f269b919f6acc53b53aba891a", "31c7cdf795301e85bc6f4fe68858a172d96ec0b3c4b6c8a7659cab92f4c55af3", "4e5a4fba8222680e656e48a3a77cdb2780cd5c44c83976ed54a0e7d544250fc1cdd727aaa0216187f995277a7740e10b314ee496f8a1f4de77ed47b51647a1e3de3ab5740d0966fc78f422d8058d2260c59c74e978fee7b5efd475f8268349ed6d984b790f0cae4099d8024c2b0618a401b900c1ecfb9884576b1d2b86b09b8e79e8caf497cf933055f364f976e88ee0432039614245c773a5c66b7e0d516e383106430eb7ba23e6f32cf12456babd0fb8769aa91414c661323572d0ab9afd352021035a5292d37811dd57b39f8975cd2520fd016b6e8c1cd7435be32ddc136640c2b3cf23c666ecb3117a41946f925b33238365144d8e5bbb60b2b87131bd00ba4b9e17fa9a82a0c8988c91f0243f8067a32a8a61886f44e6f214e7622893a772c91c3ce3ff4638e8b679647ce1662d66ba7d3d41b2a4303bf58ce6ad64bbc8800a4d19e45b813a56ea9e97da03b1b32a046e4dd03d6476d3084836f103d1073130fdfd5007e70403130889e53437b961c45661fc149993100c83701e1258d0aaf584de1205c782f2972cb89c7184fc7da2e807385494ebdea511055bcc15e9b69d8889973f366bbb5c862bb2c59e3543e6fb5268048c7e36261feba9cb84b6678c622126c550c37746bd0d6b5bc6f650c1107a0719e761a17d20f32b1d377d968b4fa2097aa40e85c98568598d1bb5f798933790e6ad78f2a6befe8ee111e7479af64ab72fff9478ac1ed3de1856e8f0ca085399846716c58b722661a6f1118ce80a811991b7c97c930db4126994f378e80e5a6d86b73058b685b76eb538e393225fc463c1312ab30d3dc4f94c84e09e9392644b8677a922259b8166381f664d6e0064cd8153214a3e35427830b9ce1bbef42bfb73b28909ffd11d756b7e96a0ddbd731ddd18ffbf25d0c44c4322da9eafd13124effb1eb7923d5d3e1e66b835f6d9180c8c408d3aa617801bf17395410bfd3c6a2d4381d3cee48e588f7758f49f01e0f9e1aad95527f7725b780b30df775ab6f22757edea4338cfdfa4432ac2d881d40bb298a76f2638403464cf9d59b497627256fbfa03732768299f7671", "590829ec42c520a5c428639ef54fc5189098253434720514689a5aedb4032b35"),
        (ML_KEM_768, "4d68b9806ee44a081df33ce48d9fc05caa73e6a9850116c304b4300a35dc9ef48316a4dcebc813072b6bd03bda6e3e8931cb34f216c19f8df670261a20e051e4", "a80f0aa70fe46850a9e7e204aa64b5ef13705734f157f5a0665fa04fce3431aa", "bf97240082c91402df06c181b88eefbcc56b45a57307ece4e4f3731b6d176fd87d69042e59be85f7fbe62cd72a204a6617cf4ea02f56f618bfcca228ff41b437c5424d748a9907d69a12c74b19e57f49126da7acfff4ebf5c535c19ea1e0ac9392b9fb3a29d64e3c3a63ade638bfaf6f775c5fc674f816920d159a1ff40e7ca72b0c9bd0829defc254d0e24c53eccc06e6b9545b6c4724444eff211d6186dfa0e1a67b30848ff22b18f1deadfb37c07a9da4425aac34095364df860a9150e1991c8dfe8be33aa913b474bf289fecfc11e0175e4b7cae8e084ecb6fc12e64edd43edb815d697efcc10b1b5cb2bb4e1c2a17d11929cfd7161b780a9f8a04c387d116dadec3afa18f7c66220c110ddacef90ae371e50d408ee02d6ed1aa33513ca7701bbb3a10225ff858960720182e6bb5673c2bcb514a2292cd234063a53494a701501273568d078c88cc4753c7a38c9e22b1605d2ac1d77c61eb9ffa3408bbe87c85ad28aed312752b21ad42f622635aa1907bbe81afd4d2200418352f3098bd21eda80116b4cb35af65bf25f0e2be5fbfe82db62626becd484264d82e94efcba8f15cbbf840ef967b8f0f1c656dc20be0b418e90bcd3cff4b67f45267f169b1b3e2e1b175d4da794774f2a18666a8f5c73504b8de93120f1ec96503ae8cf0a8fb026173e0c666b15bdcdfbe232419dd104b126f4495e4d5c51d415d7b5d1847dffdabca29cee6c797be5c8478637bf9cbc2d0f6b58e0f2a2e28fca2cddc031256490c4129e6cc552339d3b564fc8637182340f9435d8177a107c86de1afed42284655f6b659905a8d26262ea6b55f5d0818a7ee361c2ac4fddfb0b581fa3780f28045dc248fd5ef59851c1e61ea1bc5158bf70d259ec32acacb14ab98272263bca5de6eec5139ceb32eebb5cb64a960422bcab6e4f544d0699c5862965365bcdd4ee6b8a496db3c342665fa75558f4921bb81fa740557974a599749acfcc90ea691872f268412e6bee286406d8b967ca5f81754b7aa1f3ea50792586ffba6a90ad4ab2321317c2d0dba3cca4df985a198f5d59ff6fa7c51b3012b4b3957bdcb6e7428ff12cdccfd11052957a1749896d0fc9c797cc981ff261ac9eedfc4ad399614d165c03fdceba10ed490f75cc8becf9cfbb395ecb074da0bd0944d80fee9e5ea26bfca4032d8aba2d8ebb6e824aafe5b1829d7d87424f5052fc7c76dc15a2fa29f52f6bdb2699f51c1170367c325ab57500082f4761e066254c07817f628163a5686251dc61c91ca84114ad6fa42f95f294d2d0b0ff75f3b8f7f9668ba5e22516da3c11c7d7d4155574ea194d19692fa4f4d2c69c9597db7fbd5ba5700f1ebcecf642a4d764e0886f50dbae89bcd1abb3d8557f7f9d191acbe05e8a1c01cfaecef43e6cdf319d911c40be9de8cd07e7837b68b8b9179ab49cf802f5e61123ddf1591c9f845348215ae2b066a1a5fef60f5618b3926c927600b70ba682b1d0146dd06272415a143e0e228f49e1507be3ad98358841e3a2b40e67f095df11b", "c0aa9e93abbda9e38004c7ed55a97be2cbaf95bded4b943bf390db17ea45806b"),
        (ML_KEM_768, "de5c9a3ef5c3b11c393e1b7c40f26c6778d684f2dc1c731e3fd1a0d6136f2e778cf2b4a19d7ff20d5c736a01861fc64f5fb414dc2119f54f3cb2a9d3a4151c30", "8e008679f08c26018b4e40e129b42c09e620e5f72837efaae1ea0c8b5731c59f", "9bb14f3283820a069b2ca6dc881ef15d752106943909ae443e86d8ad7e6839287519bcbee35a71e83bafbf74584849c5a602ff92a18c741ba8576de86bee2a13f3ae47cf5af0747b1de74c61935619eb35d54c05620bdf63637e60dc7ee586a81ce078aae824b746c258f623dec543c908be4e3a78916d62cf84b38617525a85ca2c0a46c359d11fe991a3bff42021401cab0d089ac9a28ea230c6d004c2a9086a8ce28203cf62842866690d235f6bfbc1091afe03527a2df58b8165118ac1c51f18b3512e88642da8146825781912a4c492bf72b4c3ae5784170d0a3b1123ba0d563022281d10abc6d56f7559cfd73376a5caa1a705cddd45c28c0ada592c3c16afa90d9729359d3865b3144ee77c6981efa65474590ad808fb55c7e349b337e8aa521760c62b236a75da9f4cc5625d51d77c829c94fee95d1110cb9bd8e8101c495b0ca1c0973bb2d694cee1c35f9ca4e08fb21b21c7b9532f8eca733a5a4bdecd5c27773d7dd8da613805d2c9851f1a99b7a776d9284f6414d6bffcb937fcdae9e86041c78bb613b9e92b3c9e48df54514542c494f0d897aa00285c22680e5b1c4ea09ffe5bca9b45a5ddb17dc47094056d22022811b6b164f7628631dbeb07daad384059dcb93036762fc9abfd0b20d0bd9f6741cb75212eb15eeea9b1d145e1f5b2ea3d79cfff445057b14bad74b51ac317a42394a0cca3d45840a4b2ab95ba9d1a88b2860a3d31070776895c986c12a3756a1e753185630cc4f5e05b5ae32e9baf6d427bfa6ca3ff2b23fc162daf6e4c2d63b7275a506220721d1d57cd5505d8f9c0fb9e56a2e306176cd8cd6c1f6c4d9b8832405618e564656741f21750c2e5c7447052683879c0c521b83e0079a21bc39cecbd2cff69088d6b92f202c48816a70f3cfe4c3ddb57b60c93da6cb68aabb7d0b42390ddfe5831e98366e915597da0ef7011e22c6111823338513d7446f4a4a91547714a93930c7ce35582fe8ba143b77bc4072344d7c734be85f143f94003988a3f34b177ee356ada49c127cb4e61da2bbee5b50907a19ff9aa0a5c59a24deb62b0f207c1cebe60dd17bb80e7768097290dcbc8ebbc96856b634ec26a38b35f449eb9f76fc80b68622dcedf7b23956b99c681036dc5ef7dc1b7d60cd1d241b6ae7e43b8a3614ada9f6606a292e81d7784956220bafb852db31dcf2f265bb7a0b000e3bf953acdf2b755e663c66d8544583289cc617178db4518d35f33aa8918a4ea2022b853c967fbde201071c29b65f9e258212ab40225728a0bcf5aed278047628adf2938d7352f7d6e4653f9732a0cdd04f210ccca9e1d5ffcd6506aedc54381ce4377203dc883dbbb726e35cd7a10ab57b3b4a3b69af0ede9efd3d674f839915484e3f8d62a6b2e26522c99e63a1489ec32991bff9d46b57290ca5f95cb8968184cfce1ad85406c83a2a53af51ea8d330e065ad94a02872a1fcb88594a9b9dacd952614726afbdef04f867c0536b1685094d0bd72f50bb186c7d0b8ca9688ca830010885ac4744578", "3c9fafa3aa38c1b8ab0a1089ac40a7233270d680285361c6b620592259d80583"),
        (ML_KEM_768, "799f9274c50773ca516e696e1868895d6f902dfd8b293cf8ad43054fa67717fb89815b2b24b4843baa146e6e13ef5b78f0f28f26a96713e261411e95e9dcedcd", "7403d8fa4ab338454a9d7cff3cfb6f3ee184dedce09fbb446742752016c86c0e", "4ee7e69e078833ba81b4e07212554ce4f8a91d730ce1be90b3502b0cef2920ee2ef3ce48d23d471674802be2ef24f95c2cb810babc74a23dd707eadba12df3b2596b2daa1b7129ed3facfb39e2b679f80597e68b34c83ac2b52c2c767af52d2b6d986d2237eab5650ed69396938fb92882a6f53bdf1d8afb10e3926c1a0f1f1e19ac1a767f85e74c7e09a72952baf4cc9e36394d414654bf57b15f5eece48940f646e3ba9691538764ca1f5b2b498adc30cdf1de4445803eaec25f0ce836ab632c28cb45bd01ccb4f8dcde14761ae2d34cb241ad70ba4ee4138c73b4528a19235c411556054384b58cfed930fd640b8837a8917eedadf7e1f148948a86f4bca9259d8c789c4b90b6fc4ed5dcd9be73d83b785e7346ef153128dac4d6134e2a08750bed712b04e8a7115a109405922badd8c7521017b8db3e9ce14db0c81df7c46fc489050abcb8dce447f9783c191892be072f9b2a57c32d810aadd7c83f19d3d8ffc3ff7011632480fdfa64384f3e8517d26aab0976199540b6584cf62768491a8fd2f1e6ca0787b287f89140472822636edeed29a9363974874f2511d5dd1a6ec427125fdb9b80e1636502a15f4abfe763d261674964bc9086b6c746d0c85dfa5891fa70318ff07ef8ebd5e1b4ea879a8a812b573d1d2a5e12147f0395886bf7556584c402f69e8055225fde96581ce9f9ca1ca9e276e8874b31afac4da452b81fda1a61dc9f98f031021c71c4dec9d17bd5a5ba10efde6fa60c0b12c280ec901a7ae95bd7d1d4967a3eced6c37ab9b3c70e7bbc7cb96f5121c92099c5f6e079c10dff30a13aab67928a12e2ba95540b251079f64ecbed03bf4adea8d557e619c0b62fb9ff733e6d570f707dff3b4c13de1a53fe1a7166e0402e48b12960caad0c75f847f790e65858ffe42271f3818cdb14f1878e130e229a149a7c61cff913dfe630d8b59b80b52fd46b11542e830212c8eaa0a73e8990b60cab3d9979255590303f2899874d1197170ade4a87508aa1170c4895f4bbd9032327dbe7e19f7d703ef6b672d3573425baa94f3777f9448f2133c6b2a63f1159f08091043afe9e20c206b294ab9ed0bea7e1c2e6f5bc8ce5d98de700620569a11e94666b8a4fd5a79b5be9e04022ffbdf1442d54f396ee44ce6c08b03c345484f592bce582798f1f5e630d073497e2339c5bcbc1f2a3b18282ef4c40fabb448034ff5ee6c23593ad5cfeabd3397c794d8159acc816cecf9b899c09f12a66390aef30f0545e2ccb335795824eb866f8e59c34dc2eabe0f746501dd328b4c9c3766d014d66cedc75a1e4130900ecef4967dd0d9bc086e8ce59181d2c9f29bc33cb926091d8ebc7486b0c54d685317ece71bc4f7590817c6011dbe9827b9ff6a7be73c91d003bc6d413e9a7d66a508738d1813ecdd77ef7b60da1c8628604e4690103c07c4c517156e8c4aadb025169ae3b9c53b8ce2aff1ba004c146d942c02f1b2e289049136b95723a064035cbbdf652c3b5911458dbf2c8f82a553db12ca5d5bba5ab950cf0", "169f19fee75f75a9979c6818171a448f097c1115631be9bae3b4e793415ca53c"),
        (ML_KEM_1024, "38cb3dfed58f40a66197f08130590af0124ceeb0413c89161d9dec77cf5bc3431e0654449a62de5f9f06114597bd594547ac49531376a83c870b11a3841119f6", "676cd85318aa92104257120b8d102ccce267975c839f3184d17ee5ae718a8b82", "97323a2f0d8541e2a3abe625032cbc9cad83bb1b8671aa5929d6ecbd659037c4c40a872105e63361fe337c144c34611f2697f339282586371997d979c0762806c4784986e7c96f905adba655b4fce0f58e82a9e30f657caa49aed6b599c2d59bd85664dd7b8f61a113954695ec214ea7470f227436fea3302261d7639bcb70edcfc29803e2ba3a643bf18f4b0cb922958f6879b1e291f9ccd206e6de2151c8d1f0466e22e51aa3909b718562c6d140538dbbcf96676ddf5d9268768886ee94941a76faf699b7aae0edab4ce1d69ada03401c65064bc7f8d2261defcf04cedf503df836dcc6e456e98ff1766553132459fcea960b24c4975a2b6fb3d6e5cb9c397b0957c7db9d3ce4ff5d33f2db65a6c41551c68446a4485f76f75e794748708f7570225cf0e118c9efb22a2fc7dbe7eb9bef5f5071a5e50f16fef5cd6112487d36a95eceb2f0842b746d8c75f6ad286dd124f512b20015999886102f73d184a7050af05905636ac33198ef5239893477f648e6fb0e3c8b1f9f7161d71df8ada27e34d0feac2be449b26fdb5fb3708a8060fb27596ae4245c7e4773a914c3b7e458df61a4625b631705aaa8a087869701eb06eb51fd29a7cc6e3410bf59eb3f85624e829e5695109a59db9b5c8415fce2b9ff3006215227c9774e5e0f9cd07633ad696db1b70fcef903fa834e6aa05f2f82903b17aee4ca7e4eef1f78d4df955815774e48f6ae31c18bb5658f6f3f028fc295f9b7ab56c12a9b9969446861fc747307bef8eba4a7fef97d6c42f776b5ebb59384f136ab7a280898a54d37c7256fe9411f19824252c700140e1422ad43b17012655ad9a067be7f55bc9f2ee1f3472975f52cd83cc82b109c7140bd313eac161a3e073fbaab276beaf2e7cc7b7249fee2650235f7d1bb90354a2486dfde59b9c415cd56e8344305feda4293e7f34b9c1c1564428683ed98d56092dab3cdafbb3aaa4153e1e30d0578a0b14ca277d01a321cef03ade4c849f1ef6fce3f954ff57a9558ce8353254239bb125f0e7d8830623c9a5c74b47af9a0b0fb870a6de4796be4b5754f8f6f80c73daf874f8072d553f01bacfe4654ea156ad87325f070bcd144289a438b3311af60ecdcbafb0ec39ff61887c821d45e469e9f8deed206ab566852177ce5e0413a869aac22081c47529ee4d06b3245c8718472515d51242da808b882f17ac36b444b48d2fe6db4a3bf91f64affdf3d5f20f59f5a216c5f1a91f3b9b07928430c4e1ff6c622d51966afb3ecdca955fa042aebd695a65f9e222d12ca3792cd84e01c8a28c6371b10e0784ac7d50390f3accd16d70c344d35cf4ef765b0254dc1edf8eb278b8cf18e799ba7bfb15d5dff8710a24386551b3f3e28b060062195fcbb0b0111b64d327a5ebb0fd1bab05ae01811b94a50c543894bcb5cfaff2149e851772916566d446a1af37cd1033f40268c3d19d863d54ef1583eea6456820b297489eb5553e296b908d6bdc770bcd23d6a8f3263765a1ff5c402e276c9985f3d44bd4fe3f17f808fbad30057d8d706172cbd4821b2cf2725cd49f92d4c991ee272a24d2e3d2a0087ef038ac68a4ed8838b0ee5e13f422f2109f96057c8227ca5a9e102ef85eb9c1f5b4567356c750449f9f9ac3a92a71c08e6eb671762e9ed85d071749ef6ead333659db21fa23f08ba8e92dd444cac823c1d01f7667dca2fd47054edbad08faa04368d5ee861dab789a0baa7ee5d2403105c3ebf198cc920d530933b3e49fa39089ef3c126d29acbaca6fd7a228e1c9be0c347ea24ab670c556584337667e0087f5564915887093ed38fd86663d0d60ec4164a87e193954b09adebf3d753942819f4587e7122f0f6b796d2808811a7332a6ab12fa47c3668fc3c3818bea15294a5ad5b3f81c3b9d5503f75d13d3b0cacc428ff47070a6f305f096cc2fbd451564893c2da96210271d8ee3371a03db1e6e54bcaae591c93eebd7d356c571aaf6179a4f419c1335a3d6e683dea71a7d9d5575366a1ebca392a93e40cab54e4fda2498683025a0c7c34727f5273ef889375f46993490560df415c693ef7657673acd7936cf07ab06909509b4de85798ec31c0654c6c308322d08c73ae2b8bfe69073200fffbd7becc2e7744bcd9e7ecf62d4348594f870a33cf633c05e52086707d64cfddfb08a3a0eb362eada9b4357cf30a1a0d66f219cfd53c0232bec95444e488", "8225b3079fab7dc0846acfb1fba900ca9c814902561f171ff2ebbcc24ebce1e8"),
        (ML_KEM_1024, "04682d85bdc7a1e49d1df24499f64ed526ab3502ca74cd253089a9c17c4766b2eca2b285c1e819672c81353786356adeb82e4ad20980d5f1ed107725c501d312", "f9561bd7746000fa256cf6edbf3a2d06e18539123f2b5f14b8fd2bdb107b5ede", "b937a71b21eacd0106326c7538844e0d3c60a2001314dafb5bde89f3324e7818c57bd24663d0746a6c52d9bdadc20e348dc35d9277ee6e3cd950b4fb5440cc23119023d5319e6e3fa15f2fd6d9515f54c3070ebbf966ab7c7a3a40d643215d428c3176f5cdb410b4ff717d282b82f0b2e6588fe5dec365faaba0babe18480cd7803ce9aa71b9191d7dc4a4d062d5d78e99d66b6ee694ae6525396aeb07d7c961ae86a070006581c08c105bca4567801635bdd5d0ebb6ff7351bc0a2d576d55fce3814dd9eff4250a09122a2506b840538d368f6f972ea3887904f8094e75d9a42e5599cd8e9766797fce0831d3d8ccb95f85c02c180ff51f3bc95db7026e0e7187163cfc6d6ee4d84c6f44559cc80b32bc96eabd6d8004fcdaf262e338917596672c0e83f1d313c6f7a69ef21b96c97f15d95640df08fd149276c72d18e7271bccace8a060e1e3d4c6507d5d9f37f7e2a0897c6bb85b481ca1a87c8d0066f650d1382b8ac77c1b9f46b2d2405a14c8a6c164eb875139849de5481fe05cd22612cc88cdb2f54e83a041978622ffc9d5536dcefea402ddb3a0a81418e3fbfba54edc101332612fb0ba50f8faceda3203d0c24ceb80161f29f9d499373fb6fb46e85789f7d56399175b4e070d8d3aac8a617ce3e2e37f53331a9d1242d675be5c327db80bdd080040b124326f90415a059d6775d42edac191e91f7953e5c7528984150ebd78689cd75adfea2be7babc549bda2a40ac3dd9753e0fb120873e77900a04819a614182ff8a8a57ac6d3a77b1671abe8f41289d99aab97875b1b1059755b29f0685a44af6eab343f1620ba179a5183e6e97c422378fe597203037cc1dec08bb1aa2d3b61760a1a1dda5ac27ff94fc258ba27b9bfd64f29699ddd161bfa1c311882271d9733e10238e2e1e6f834f29515c3ae39b0e01789357d6410867070095e15bdaa13f6d76cae6b68f90d4bf7165e5ce5815efc5d56a9f6ee30702ce168879170868eb0ad47eb96dfa99d999bbc2d0327eab962281009cf766d56d5027f12e9dd88e332fe368891bbc756f601b8a4f468c2803c625779f5575b22c1774f6cc4ad17c16be36310b430dc8b127af9a600b46af018304de64d6a31d4acfe67d8c00eeccdf7c58cb3e9fcbaa0225fe4dc55dceeca0b830036dd075b3003f7b1a21d4597029129fc60520e0179324cd367cbe9adbcbd8920b4c6a0fe00e36d312bc1f97097f260d08002550d2e241019725d295af7acb3d28f576ea7942a0db2ffa1d6a9826a701301f05efa10500df7f4b1f140d1ef2f112474ed9769f59e4013d7a443948cdefe8cad75df64189c90957d09f2a61db31dcd55e19b6375cbeb7bdf44dce31112c389c853c7eb824a9a7bf88451bce7238c7ac9b7f90ca29937df75bf786a6340866af1833b02bb616d5c72f1647dfb465b2ee4d1d3f4970c2a27c342bc8b6ce4a4060d0991987073b779d5a09f791a2ec4813102be4d9d11274218a8068e087e0b0723f26b35370e5053364f75884c3459f31b9651daebd487c8d0589a01ef79bfd6719b9fec2b2fe849660e55e1a1f6243aa170ee4f330c67d44d6dc752277038975a3fd27a8e4bb02b0586b4d3b92bf2f1fd3b1a7a7e06ab579d1865a5334f63fc1fd9fa9e22213465f7c91fbd346357adfe6afc83f36fdd3ac9cf3babed93d26da2adeb9dc598b8387d5975dfd7121d3aa4f10fdbaa0dc027838e434d499b6d6bf729156306b08332687909e9fa4c75539251c31f05868214482b71b15f9d71d7037fa1a0d0ce3ca178196ef6706da4615dd85ebe94ff0594bed93d57583aea6a2268cdb38d455fff1f587b371f76c71d82e5b1aa3cb514901bb8136a88fc7cf3c971bcb18ef173a26971c208a5e5d1b14a7d00c307c26ada31274c5d995183751c2dbb72b0eed4dfa9242b983382931c94f2355b489486cb047f00e928042072cdb1b4ce782b5bb92e578434979751ce9de25a47b98bfb15f4a729663881e06256f72e082942d5c42709ddb199d3f01010e763604740672bec2b2fdaa59e1ab2cae41ec5e3aead8b7a6fa63ec86c7e5bdbe960ab3f53985712c7d88a431e86fd6fa6602a5d92bae1055665173672f5d26f11a4c46fdf4821cd695fe70f264771b9a2d09f43ba452a5af1ee8e3e11ee03beb32c69702cd51c3c423d7a45bd883b2bc8878a6d3ea677b512ac1ba00a8e7c2de480caf8e", "50dfa85e9acabf1bd4fa9bcbe06efa2df70074552f71580a06e2cef68f543e5f"),
        (ML_KEM_1024, "9d0ac1ed7ec91b4e74424daa6a58cf9339a939bbadd9de89e2090032959e18a1c0c3d4eda0a406a8b7dfe2b3773e46f2493093890834ec42212f31a0f4881b7d", "e4ac3baa74f2e458f732be1a917c926d24b2a4d633121b00408c62833eed51dc", "4fcbe588e9a5ae9fbbdb2790bda693f94cb92844e55d61e48599017dbc66436a6b8c0e5d8f8453a655d2aa042974fce573c09cafdcac9d8f247ded9e43324951f797ffc8c0746a64e89aacb9a298a599170bb2dad851694e62e4116e33211c6806e0eaaad8d8841b5e3caece52337aeb71f6bc98fa2820b11c7f9c94618a528f80822b97072772f817bcac10dbafa2e1a30561573771fecceaacb5e6d6baf579a0568dcf4d30355fae2b53a7f6f8d5575d1d4430653df8099156017a3baddb7a717aa86c93eaccf98a6a1d76989cb069c6c69d612e5ed7c00e974d062a884214204a3678462be82e5ea366ec4065993a2117ddbc14717277c214c49803a09c3c9620ffaf14988ed88bb4f6cd172cee11f92afd750840cd8a4f72368dfaf680fabc4b45d371164ebf80b40f2fa40e3d1824fbca9b562e9d0771f1014e97299220d414c74ee65d06e4b53c201a9391051f66df1c1de58450933680235cc681bc15d4ac753a15127415c980e43f81045d0def57aa0f4b6a89626c9263193af57f1ab1ce30b0788d1b9f82384f083fea6bffa0c6a9a212ce92154d125f9c5b3083f79572e9151b71aa2d8d4487909b16a3b6e6c3de5db86ef82db0434ca625e04c1bb432b212849756dfa9cb28b4b13a6a963b2b689c1de391f62b84dfe74b4cfca94d4352a9cb96f3c9d11e145161b9ba60c3015e01b6e2612a8c3438e1e916dd0f59120cb5a537015c20b41f8d5c5e435c2899fee221dbc853535e8c72b13c2d2adb1657019c2b66a8ca2ec781d0a514f6695cea1aa92b53f66098ae24332c00ff832681e055c7a2cb85ee23db99ccee89ee3917dfcf07f9ba5d7f3a0197e2fff36cd91479f03c2bd6681bddd1602cb56285c4a939a608d21197bf1327fd1257924e7c49ce2ecf1f646283876618883e5bebe2d4401cc3ef0bf6079bb795d29a7140584e43f02b0db030a08e2a3d56fd2e172b52df98c4c993f7848c3d84aa8ce0a8963d5611b5d4b13b10f82f1c61ea9ad43a6b7dc4c465719172223c4d487a9de080f2f8016cd95fd5c1c34af832a61a52e29fbba573d84158e4892e21e7ebaaa851b4e1b75f2d0472ea7f84f105927c7167d82530ffc3e962ef6314a1295cf80aff240d194a1c21c3f5a8ca311f16c60c7b18a348f8488d53704514d13905a8b2dcd26ec5abe45dda4973ca88618804e170ff1ad551581e0d578fbead19cfc548f85cbe6e6ba7b4bca2a57cdebdd5fbb3d6cf6cefaf462668168279a94be3ee6246068cbb883c81272ade0070fb1d8cd87cdfb81f33df12740237c0af3c573a60439b332db22d056da73f4e6c8dcb5bdec7c280a30ffec66916ce5148124b8c1fd4218f575f32ee739cd30effebd5584e93207f81ce0dcc14dd57b9fa66ad77016c18930bd84845935dde5ba8737a5f0d395571a2d26523b0e75d3a6832f0400871030e694fc242d788e1aca92d89cd755b8a47141d92fbeb6d3c5d9bd38d2ed32d88328cdca6329a1a4eff09f87f83a07a57fd6dcb40eb51ee2f91671d6612d01c22ffff7949876b606db53349677311797154c6dbf55f6943fcc2cde18bf70d933b503c42b3733aa361c6a1c292d96008bb3367176465b767d58ad03ed103c320299539d47e30b17da4bca08f104750206902d765e75a615305c919bb9752e138be4a4a192d185f8fea853086f0fcb7e08675b326308e0ce889b7b3ac66a43393a156c7db6cc1e9da387685e7de090eeea6a13a38e6dcfe9b9ce3ad2e1893f68b0fc8acbfa19cd4f84a62d945c95e63d99e617fa1288cd4f29a1dae03e8bf5c0ae0ffaac89a4b733c8eb272815dc925a0564325263788da2310d7a550a71984883afbb4322502ef55ba7f85e3713e571077a1580f0820a576b3816848862d1530fa09cc69483f70b47e45b42df494a427066f35c00cfd3d589a94eb80ce0ef4f08086c911385e5392f04c7f243444a117a6dd00eea5ea20233df0b5c1309ab1b1cbaddf7cdd6ffa07eb8fd53b95e1542b6f25cecfb91d19948bd38313cfff4ce6c854163e87d16be82c525e40e6b241161347fe285b904badb495a5aabac86d1838c83c3ce41d279935105686408229cfba32e1296e91c8fda58cb6e95de4cb50a4b332d61f3411241d7fffd76b3a539c666342a9bb2ca84847b8ca568d6d07c9c4d4f349b9d2d8d2b8ad75afdf3059c854ce46febb09bf343d660e3cad91", "77267099506617f28ef40dbe02f8708e33f5f791888695715637fb396171c1a7"),
    ];

    #[test]
    fn node_v26_interop_all_parameter_sets() {
        for &(p, seed, ek_sha256, ct, ss) in NODE_V26_MLKEM {
            let (ek, dk) = mlkem_keygen(p, &unhex(seed)).unwrap();
            assert_eq!(ek.len(), p.encapsulation_key_bytes());
            assert_eq!(dk.len(), p.decapsulation_key_bytes());
            assert_eq!(hex(&crate::digest_sha256(&ek)), ek_sha256, "{p:?} ek");
            assert_eq!(unhex(ct).len(), p.ciphertext_bytes());
            assert_eq!(
                hex(&mlkem_decapsulate(p, &dk, &unhex(ct)).unwrap()),
                ss,
                "{p:?} ss"
            );
            let (ss2, ct2) = mlkem_encapsulate(p, &ek).unwrap();
            assert_eq!(mlkem_decapsulate(p, &dk, &ct2).unwrap(), ss2);
            let mut bad = unhex(ct);
            bad[3] ^= 0x10;
            assert_ne!(hex(&mlkem_decapsulate(p, &dk, &bad).unwrap()), ss);
        }
    }

    #[test]
    fn generic_768_matches_fixed_768() {
        let seed: Vec<u8> = (0..64u8).map(|b| b.wrapping_mul(37)).collect();
        let (ek, dk) = mlkem_keygen(ML_KEM_768, &seed).unwrap();
        let (ek_fixed, dk_fixed) = mlkem768_keygen(&seed).unwrap();
        assert_eq!(ek, ek_fixed.to_vec());
        assert_eq!(dk, dk_fixed);
        let m = [9u8; 32];
        assert_eq!(
            mlkem_encapsulate_derand(ML_KEM_768, &ek, &m).unwrap(),
            mlkem768_encapsulate_derand(&ek_fixed, &m).unwrap()
        );
    }
}
