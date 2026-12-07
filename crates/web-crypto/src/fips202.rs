
const ROUND_CONSTANTS: [u64; 24] = [
    0x0000_0000_0000_0001,
    0x0000_0000_0000_8082,
    0x8000_0000_0000_808a,
    0x8000_0000_8000_8000,
    0x0000_0000_0000_808b,
    0x0000_0000_8000_0001,
    0x8000_0000_8000_8081,
    0x8000_0000_0000_8009,
    0x0000_0000_0000_008a,
    0x0000_0000_0000_0088,
    0x0000_0000_8000_8009,
    0x0000_0000_8000_000a,
    0x0000_0000_8000_808b,
    0x8000_0000_0000_008b,
    0x8000_0000_0000_8089,
    0x8000_0000_0000_8003,
    0x8000_0000_0000_8002,
    0x8000_0000_0000_0080,
    0x0000_0000_0000_800a,
    0x8000_0000_8000_000a,
    0x8000_0000_8000_8081,
    0x8000_0000_0000_8080,
    0x0000_0000_8000_0001,
    0x8000_0000_8000_8008,
];

const ROTATIONS: [u32; 25] = [
    0, 1, 62, 28, 27, 36, 44, 6, 55, 20, 3, 10, 43, 25, 39, 41, 45, 15, 21, 8, 18, 2, 61, 56, 14,
];

fn keccak_f1600(state: &mut [u64; 25]) {
    keccak_p1600(state, 24);
}

fn keccak_p1600(state: &mut [u64; 25], rounds: usize) {
    for &round_constant in &ROUND_CONSTANTS[24 - rounds..] {
        let mut column = [0u64; 5];
        for x in 0..5 {
            column[x] = state[x] ^ state[x + 5] ^ state[x + 10] ^ state[x + 15] ^ state[x + 20];
        }
        for x in 0..5 {
            let delta = column[(x + 4) % 5] ^ column[(x + 1) % 5].rotate_left(1);
            for y in 0..5 {
                state[x + 5 * y] ^= delta;
            }
        }

        let previous = *state;
        for x in 0..5 {
            for y in 0..5 {
                let source = x + 5 * y;
                let destination_x = y;
                let destination_y = (2 * x + 3 * y) % 5;
                state[destination_x + 5 * destination_y] =
                    previous[source].rotate_left(ROTATIONS[source]);
            }
        }

        let previous = *state;
        for x in 0..5 {
            for y in 0..5 {
                state[x + 5 * y] = previous[x + 5 * y]
                    ^ ((!previous[(x + 1) % 5 + 5 * y]) & previous[(x + 2) % 5 + 5 * y]);
            }
        }
        state[0] ^= round_constant;
    }
}

struct Sponge {
    state: [u64; 25],
    rate: usize,
    rounds: usize,
    position: usize,
    finalized: bool,
}

impl Sponge {
    fn new(rate: usize) -> Self {
        Self::with_rounds(rate, 24)
    }

    fn with_rounds(rate: usize, rounds: usize) -> Self {
        Self {
            state: [0; 25],
            rate,
            rounds,
            position: 0,
            finalized: false,
        }
    }

    fn absorb(&mut self, input: &[u8]) {
        assert!(!self.finalized, "cannot absorb after FIPS 202 finalization");
        for &byte in input {
            self.state[self.position / 8] ^= (byte as u64) << (8 * (self.position % 8));
            self.position += 1;
            if self.position == self.rate {
                keccak_p1600(&mut self.state, self.rounds);
                self.position = 0;
            }
        }
    }

    fn finalize(&mut self, suffix: u8) {
        assert!(!self.finalized, "FIPS 202 sponge finalized twice");
        self.state[self.position / 8] ^= (suffix as u64) << (8 * (self.position % 8));
        self.state[(self.rate - 1) / 8] ^= 0x80u64 << (8 * ((self.rate - 1) % 8));
        keccak_p1600(&mut self.state, self.rounds);
        self.position = 0;
        self.finalized = true;
    }

    fn squeeze(&mut self, output: &mut [u8]) {
        assert!(
            self.finalized,
            "must finalize FIPS 202 sponge before squeezing"
        );
        for byte in output {
            *byte = (self.state[self.position / 8] >> (8 * (self.position % 8))) as u8;
            self.position += 1;
            if self.position == self.rate {
                keccak_p1600(&mut self.state, self.rounds);
                self.position = 0;
            }
        }
    }

    fn volatile_wipe(&mut self) {
        for lane in &mut self.state {
            unsafe {
                std::ptr::write_volatile(lane, 0);
            }
        }
        self.rate = 0;
        self.position = 0;
        self.finalized = false;
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    }
}

impl Drop for Sponge {
    fn drop(&mut self) {
        self.volatile_wipe();
    }
}

pub struct Shake128(Sponge);

impl Shake128 {
    pub fn new() -> Self {
        Self(Sponge::new(168))
    }
    pub fn absorb(&mut self, input: &[u8]) {
        self.0.absorb(input);
    }
    pub fn finalize(&mut self) {
        self.0.finalize(0x1f);
    }
    pub fn squeeze(&mut self, output: &mut [u8]) {
        self.0.squeeze(output);
    }
}

impl Default for Shake128 {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Shake256(Sponge);

impl Shake256 {
    pub fn new() -> Self {
        Self(Sponge::new(136))
    }
    pub fn absorb(&mut self, input: &[u8]) {
        self.0.absorb(input);
    }
    pub fn finalize(&mut self) {
        self.0.finalize(0x1f);
    }
    pub fn squeeze(&mut self, output: &mut [u8]) {
        self.0.squeeze(output);
    }
}

impl Default for Shake256 {
    fn default() -> Self {
        Self::new()
    }
}

pub fn shake128(input: &[u8], output: &mut [u8]) {
    let mut xof = Shake128::new();
    xof.absorb(input);
    xof.finalize();
    xof.squeeze(output);
}

pub fn shake256(input: &[u8], output: &mut [u8]) {
    let mut xof = Shake256::new();
    xof.absorb(input);
    xof.finalize();
    xof.squeeze(output);
}

pub fn sha3_256(input: &[u8]) -> [u8; 32] {
    let mut sponge = Sponge::new(136);
    sponge.absorb(input);
    sponge.finalize(0x06);
    let mut output = [0u8; 32];
    sponge.squeeze(&mut output);
    output
}

pub fn sha3_384(input: &[u8]) -> [u8; 48] {
    let mut sponge = Sponge::new(104);
    sponge.absorb(input);
    sponge.finalize(0x06);
    let mut output = [0u8; 48];
    sponge.squeeze(&mut output);
    output
}

pub fn sha3_512(input: &[u8]) -> [u8; 64] {
    let mut sponge = Sponge::new(72);
    sponge.absorb(input);
    sponge.finalize(0x06);
    let mut output = [0u8; 64];
    sponge.squeeze(&mut output);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn sha3_known_answers() {
        assert_eq!(
            hex(&sha3_256(b"")),
            "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a"
        );
        assert_eq!(
            hex(&sha3_512(b"abc")),
            "b751850b1a57168a5693cd924b6b096e08f621827444f70d884f5d0240d2712e10e116e9192af3c91a7ec57647e3934057340b4cf408d5a56592f8274eec53f0"
        );
        assert_eq!(
            hex(&sha3_384(b"abc")),
            "ec01498288516fc926459f58e2c6ad8d".to_string()
                + "f9b473cb0fc08c2596da7cf0e49be4b2"
                + "98d88cea927ac7f539f1edf228376d25"
        );
    }

    #[test]
    fn shake_known_answers() {
        let mut output = [0u8; 32];
        shake128(b"", &mut output);
        assert_eq!(
            hex(&output),
            "7f9c2ba4e88f827d616045507605853ed73b8093f6efbc88eb1a6eacfa66ef26"
        );

        let mut output = [0u8; 64];
        shake256(b"", &mut output);
        assert_eq!(hex(&output), "46b9dd2b0ba88d13233b3feb743eeb243fcd52ea62b81b82b50c27646ed5762fd75dc4ddd8c0f200cb05019d67b592f6fc821c49479ab48640292eacb3b7c4be");
    }

    #[test]
    fn shake_incremental_absorb_and_squeeze_match_one_shot() {
        let input = b"ML-KEM needs structured incremental XOF inputs";
        let mut expected = [0u8; 257];
        shake256(input, &mut expected);

        let mut xof = Shake256::new();
        xof.absorb(&input[..5]);
        xof.absorb(&input[5..17]);
        xof.absorb(&input[17..]);
        xof.finalize();
        let mut actual = [0u8; 257];
        xof.squeeze(&mut actual[..13]);
        xof.squeeze(&mut actual[13..]);
        assert_eq!(actual, expected);
    }

    #[test]
    fn sponge_owner_wipes_absorbed_state() {
        let mut sponge = Sponge::new(136);
        sponge.absorb(b"private ML-KEM seed-derived material");
        assert!(sponge.state.iter().any(|lane| *lane != 0));
        sponge.volatile_wipe();
        assert_eq!(sponge.state, [0u64; 25]);
        assert_eq!(sponge.rate, 0);
        assert_eq!(sponge.position, 0);
        assert!(!sponge.finalized);
    }
}

pub struct KeccakSponge(Sponge);

impl KeccakSponge {

    pub fn new(rate: usize, rounds: usize) -> Self {
        assert!(
            rate > 0 && rate < 200,
            "Keccak rate must be in 1..200 bytes"
        );
        assert!(
            (1..=24).contains(&rounds),
            "Keccak-p rounds must be in 1..=24"
        );
        KeccakSponge(Sponge::with_rounds(rate, rounds))
    }
    pub fn absorb(&mut self, input: &[u8]) {
        self.0.absorb(input);
    }

    pub fn finalize(&mut self, suffix: u8) {
        self.0.finalize(suffix);
    }
    pub fn squeeze(&mut self, output: &mut [u8]) {
        self.0.squeeze(output);
    }
}

pub fn left_encode(x: u64) -> Vec<u8> {
    let bytes = x.to_be_bytes();
    let skip = bytes.iter().position(|&b| b != 0).unwrap_or(7);
    let mut out = vec![(8 - skip) as u8];
    out.extend_from_slice(&bytes[skip..]);
    out
}

pub fn right_encode(x: u64) -> Vec<u8> {
    let bytes = x.to_be_bytes();
    let skip = bytes.iter().position(|&b| b != 0).unwrap_or(7);
    let mut out = bytes[skip..].to_vec();
    out.push((8 - skip) as u8);
    out
}

pub fn encode_string(s: &[u8]) -> Vec<u8> {
    let mut out = left_encode((s.len() as u64) * 8);
    out.extend_from_slice(s);
    out
}

pub fn bytepad(x: &[u8], w: usize) -> Vec<u8> {
    let mut out = left_encode(w as u64);
    out.extend_from_slice(x);
    while out.len() % w != 0 {
        out.push(0);
    }
    out
}

fn cshake(
    rate: usize,
    input: &[u8],
    function_name: &[u8],
    customization: &[u8],
    output: &mut [u8],
) {
    let mut sponge = KeccakSponge::new(rate, 24);
    if function_name.is_empty() && customization.is_empty() {

        sponge.absorb(input);
        sponge.finalize(0x1F);
    } else {
        let mut prefix = encode_string(function_name);
        prefix.extend_from_slice(&encode_string(customization));
        sponge.absorb(&bytepad(&prefix, rate));
        sponge.absorb(input);
        sponge.finalize(0x04);
    }
    sponge.squeeze(output);
}

pub fn cshake128(input: &[u8], function_name: &[u8], customization: &[u8], output: &mut [u8]) {
    cshake(168, input, function_name, customization, output);
}

pub fn cshake256(input: &[u8], function_name: &[u8], customization: &[u8], output: &mut [u8]) {
    cshake(136, input, function_name, customization, output);
}

fn kmac(rate: usize, key: &[u8], data: &[u8], customization: &[u8], output: &mut [u8], xof: bool) {
    let mut x = bytepad(&encode_string(key), rate);
    x.extend_from_slice(data);
    x.extend_from_slice(&right_encode(if xof {
        0
    } else {
        (output.len() as u64) * 8
    }));
    cshake(rate, &x, b"KMAC", customization, output);
}

pub fn kmac128(key: &[u8], data: &[u8], customization: &[u8], output: &mut [u8], xof: bool) {
    kmac(168, key, data, customization, output, xof);
}

pub fn kmac256(key: &[u8], data: &[u8], customization: &[u8], output: &mut [u8], xof: bool) {
    kmac(136, key, data, customization, output, xof);
}

fn turboshake(rate: usize, input: &[u8], domain: u8, output: &mut [u8]) {
    assert!(
        (0x01..=0x7F).contains(&domain),
        "TurboSHAKE domain byte must be 0x01..=0x7F"
    );
    let mut sponge = KeccakSponge::new(rate, 12);
    sponge.absorb(input);
    sponge.finalize(domain);
    sponge.squeeze(output);
}

pub fn turboshake128(input: &[u8], domain: u8, output: &mut [u8]) {
    turboshake(168, input, domain, output);
}

pub fn turboshake256(input: &[u8], domain: u8, output: &mut [u8]) {
    turboshake(136, input, domain, output);
}

fn length_encode(x: u64) -> Vec<u8> {
    let bytes = x.to_be_bytes();
    let skip = bytes.iter().position(|&b| b != 0).unwrap_or(8);
    let mut out = bytes[skip..].to_vec();
    out.push((8 - skip) as u8);
    out
}

fn kangarootwelve(
    rate: usize,
    cv_len: usize,
    input: &[u8],
    customization: &[u8],
    output: &mut [u8],
) {
    const CHUNK: usize = 8192;
    let mut s = input.to_vec();
    s.extend_from_slice(customization);
    s.extend_from_slice(&length_encode(customization.len() as u64));
    if s.len() <= CHUNK {
        turboshake(rate, &s, 0x07, output);
        return;
    }

    let mut node = s[..CHUNK].to_vec();
    node.extend_from_slice(&[0x03, 0, 0, 0, 0, 0, 0, 0]);
    let mut leaves = 0u64;
    for chunk in s[CHUNK..].chunks(CHUNK) {
        let mut cv = vec![0u8; cv_len];
        turboshake(rate, chunk, 0x0B, &mut cv);
        node.extend_from_slice(&cv);
        leaves += 1;
    }
    node.extend_from_slice(&length_encode(leaves));
    node.extend_from_slice(&[0xFF, 0xFF]);
    turboshake(rate, &node, 0x06, output);
}

pub fn kt128(input: &[u8], customization: &[u8], output: &mut [u8]) {
    kangarootwelve(168, 32, input, customization, output);
}

pub fn kt256(input: &[u8], customization: &[u8], output: &mut [u8]) {
    kangarootwelve(136, 64, input, customization, output);
}

#[cfg(test)]
mod sp800_185_rfc9861_tests {
    use super::*;

    fn pat(n: usize) -> Vec<u8> {
        (0..n).map(|i| (i % 251) as u8).collect()
    }
    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[allow(clippy::type_complexity)]
    const NODE_V26_VECTORS: &[(&str, usize, usize, usize, &str, u8, usize, &str)] = &[
        ("cSHAKE128", 0, 0, 0, "", 0, 32, "7f9c2ba4e88f827d616045507605853ed73b8093f6efbc88eb1a6eacfa66ef26"),
        ("cSHAKE128", 3, 0, 0, "", 0, 64, "203d4b7543731ad58bce7697b39a48eafc4fee548891d1cf94bffd231022a89627b84d6ea94edcf86cfbc98cca95987cee442bd10b3049820345202b697a9de0"),
        ("cSHAKE128", 200, 0, 0, "", 0, 32, "0c4234ca1e31801ae606f8b8d8e0665c66f42a21d601c2681858a92c79ad5d69"),
        ("cSHAKE128", 500, 0, 0, "", 0, 48, "ed9a5f1ed895f8f7cbad5bf512be2d884ffc10ee917ab8d4188b846b8063f5334c84b81305d237c17be1f2149a09c0bc"),
        ("cSHAKE128", 1, 0, 0, "", 0, 100, "0b784469a0628e03861cd8a196dfafa0e9e8056d04cddcc49f0746b9ad43ccb291e0c86535ff6254400d4df18bc0b840d8d505d37fd1b211c20af49fd8c8ee604299a5ece841b097b58b6bf541f9e38062ed091aa6258edf998c34b125199668da92d870"),
        ("cSHAKE256", 0, 0, 0, "", 0, 32, "46b9dd2b0ba88d13233b3feb743eeb243fcd52ea62b81b82b50c27646ed5762f"),
        ("cSHAKE256", 3, 0, 0, "", 0, 64, "714501167ead924ea87e422993eea1e67df0ead7b93140c1109470fb66d50aaaff04ddafd104b481b98b1f4a81be29fa10e54a51b2cf5f804c158a95202ced09"),
        ("cSHAKE256", 200, 0, 0, "", 0, 32, "4ee1ca03272b05d3bfb1e1c79a967f823b9fc5e4bb3987b1ba9e9cb5afb07a5e"),
        ("cSHAKE256", 500, 0, 0, "", 0, 48, "20a1c001eb6aee7535706c02dbe70f2a39d87d3fda665f89706bea621102565795a44c9347d59b0cb70ea20fae3a4b31"),
        ("cSHAKE256", 1, 0, 0, "", 0, 100, "b8d01df855f7075882c636f6ddeacf41e5de0bbf30042ef0a86e36f4b8600d546c516501a6a3c821678d3d9943fa9e74b9b99fccd47aecc91dd1f4946b8355b30a500d7bd8081e67ad4599a5c8e23706803f955aeff1686e54cdf48840e32dd2342c1a26"),
        ("TurboSHAKE128", 0, 0, 0, "", 31, 64, "1e415f1c5983aff2169217277d17bb538cd945a397ddec541f1ce41af2c1b74c3e8ccae2a4dae56c84a04c2385c03c15e8193bdf58737363321691c05462c8df"),
        ("TurboSHAKE128", 17, 0, 0, "", 31, 32, "9c97d036a3bac819db70ede0ca554ec6e4c2a1a4ffbfd9ec269ca6a111161233"),
        ("TurboSHAKE128", 289, 0, 0, "", 31, 32, "96c77c279e0126f7fc07c9b07f5cdae1e0be60bdbe10620040e75d7223a624d2"),
        ("TurboSHAKE128", 8191, 0, 0, "", 7, 48, "da6ee1d9b8f89966e87631de14d4b1bf42ae8eeb2a32a8896de1aaa876ecfd2b2cd3aa69dc6ffabc2fa2a8fdb0ef4959"),
        ("TurboSHAKE128", 1000, 0, 0, "", 1, 200, "235dd90ce894221983116705879af2391fad26361563de0698e5812407113dfd3adeca2b54121f1b865928cf95b479aadc7f67086b419cf10d6fa075287661dc864a00e8c8c2494d2a8c95148515aac2ec295a04648b1fb82e80224a09fb191966b2b6058307a61067b7565c19737de42016c745ac6995043a494df53976875c848ba6a67768f12afe09ebdfa847afc811192de7b661018c9a84c4a997447053a474ae34b74237f91702d03681357688a5bd2bc6f6d61ea4579000df5f5563bbca11499f859600b7"),
        ("TurboSHAKE256", 0, 0, 0, "", 31, 64, "367a329dafea871c7802ec67f905ae13c57695dc2c6663c61035f59a18f8e7db11edc0e12e91ea60eb6b32df06dd7f002fbafabb6e13ec1cc20d995547600db0"),
        ("TurboSHAKE256", 17, 0, 0, "", 31, 32, "b3bab0300e6a191fbe6137939835923578794ea54843f5011090fa2f3780a9e5"),
        ("TurboSHAKE256", 289, 0, 0, "", 31, 32, "66b810db8e90780424c0847372fdc95710882fde31c6df75beb9d4cd9305cfca"),
        ("TurboSHAKE256", 8191, 0, 0, "", 7, 48, "770413e8d074a747a546722b671bebec5b2a95629fd1fb3b9e00f956ff4edf084ad0b2d244e81c93bba0091dbf999f09"),
        ("TurboSHAKE256", 1000, 0, 0, "", 1, 200, "74a33d2e84a581fddfd1a9a28fc5d3707c8f1ec595e83529662c0204002091c530abb79a71286b1babf415e99f262935ad79d4e6e370fd7a3adaf2c02cf0f2ac023cfa51d10bb5f982f73775ee9baead046d9edc937b82ba31dffaca1c2378b166e072daaa065ab0133c565649427b7087b74b7834c7de24244a4fabae28831449cc8d75ea865af73e567d303d0659c5a40c722bd295c2f3db34f5cd947473edf058ae2e5e0b564c161cb0872aab6f6a4ccc4593c06554ade69294dc38be437152101be6054a7332"),
        ("KT128", 0, 0, 0, "", 0, 32, "1ac2d450fc3b4205d19da7bfca1b37513c0803577ac7167f06fe2ce1f0ef39e5"),
        ("KT128", 17, 0, 0, "", 0, 64, "6bf75fa2239198db4772e36478f8e19b0f371205f6a9a93a273f51df37122888b4b7a3a2b598ed4bd8fcf4cd38e03dd86474e48eed8db6418dfe39a3d07b8567"),
        ("KT128", 8191, 0, 0, "", 0, 32, "1b577636f723643e990cc7d6a659837436fd6a103626600eb8301cd1dbe553d6"),
        ("KT128", 8192, 0, 0, "", 0, 32, "48f256f6772f9edfb6a8b661ec92dc93b95ebd05a08a17b39ae3490870c926c3"),
        ("KT128", 8193, 0, 0, "", 0, 32, "bb66fe72eaea5179418d5295ee1344854d8ad7f3fa17efcb467ec152341284cf"),
        ("KT128", 4913, 0, 0, "", 0, 32, "cb552e2ec77d9910701d578b457ddf772c12e322e4ee7fe417f92c758f0d59d0"),
        ("KT128", 83521, 0, 0, "", 0, 48, "8701045e22205345ff4dda05555cbb5c3af1a771c2b89baef37db43d9998b9fee5788027f15e50079905bd723b3aca6b"),
        ("KT128", 0, 41, 0, "", 0, 32, "76f06e60fba37414e0dc56d9d1e5d03b2d38c672b70c8c51d2e00a4fa959f1aa"),
        ("KT128", 1, 1, 0, "", 0, 16, "77ae32dcdd5c47e772dd86509251eeac"),
        ("KT128", 24581, 17, 0, "", 0, 64, "035242282243ed34fdbb042699e788394c4515b9c3fcbba9570375cae5e61028f4447987e1dd77be387f026f455c5e6e3a9237c1c85e4d6977a06845844c3e90"),
        ("KT256", 0, 0, 0, "", 0, 32, "b23d2e9cea9f4904e02bec06817fc10ce38ce8e93ef4c89e6537076af8646404"),
        ("KT256", 17, 0, 0, "", 0, 64, "1ba3c02b1fc514474f06c8979978a9056c8483f4a1b63d0dccefe3a28a2f323e1cdcca40ebf006ac76ef0397152346837b1277d3e7faa9c9653b19075098527b"),
        ("KT256", 8191, 0, 0, "", 0, 32, "3081434d93a4108d8d8a3305b89682cebedc7ca4ea8a3ce869fbb73cbe4a58ee"),
        ("KT256", 8192, 0, 0, "", 0, 32, "c6ee8e2ad3200c018ac87aaa031cdac22121b412d07dc6e0dccbb53423747e9a"),
        ("KT256", 8193, 0, 0, "", 0, 32, "65ff03335900e5197acbd5f41b797f0e7e36ad4ff7d89c09fa6f28ae58d1e8bc"),
        ("KT256", 4913, 0, 0, "", 0, 32, "647efb49fe9d717500171b41e7f11bd491544443209997ce1c2530d15eb1ffbb"),
        ("KT256", 83521, 0, 0, "", 0, 48, "b06275d284cd1cf205bcbe57dccd3ec1ff6686e3ed15776383e1f2fa3c6ac8f08bf8a162829db1a44b2a43ff83dd89c3"),
        ("KT256", 0, 41, 0, "", 0, 32, "81ae09c22e6d0c37b49f2c514140f9e3b389844a3a5103f16f0baed145719b77"),
        ("KT256", 1, 1, 0, "", 0, 16, "ddb555bd645d26a360f2549a647dd25b"),
        ("KT256", 24581, 17, 0, "", 0, 64, "802fb79dcf710fd7bd1045919620b6c6ee6777d0a5782700c2983a35516e45d39f6ce48e3b88abba4f6f9bf4a786e8086d42be1fd444cba0438fba13c822417d"),
        ("KMAC128", 4, 0, 32, "", 0, 32, "e5780b0d3ea6f7d3a429c5706aa43a00fadbd7d49628839e3187243f456ee14e"),
        ("KMAC128", 200, 0, 32, "My Tagged Application", 0, 64, "bc834ff753cb4fce2b44658f71c62c1e5b5cf3ade4f4383c5f09316532f0730b833af6d4f2b018d5d216a41c331c81ba1012ede8c62777caa665ee74e18b4d3c"),
        ("KMAC128", 0, 0, 16, "", 0, 20, "b7ade5688d3a0d2d31a2d4730dd24df86970f96b"),
        ("KMAC128", 1000, 0, 64, "x", 0, 48, "6ec7d7a5524466b64fc97160174f31484998e8807be72f9d7174fb080b8f004941ed1d53d59d14ae89a650e7f1f26ff7"),
        ("KMAC256", 4, 0, 32, "", 0, 32, "b423798ac38d465560a058b982f56f7ff5d62a5cfa813ab8522998ed32e00a38"),
        ("KMAC256", 200, 0, 32, "My Tagged Application", 0, 64, "b58618f71f92e1d56c1b8c55ddd7cd188b97b4ca4d99831eb2699a837da2e4d970fbacfde50033aea585f1a2708510c32d07880801bd182898fe476876fc8965"),
        ("KMAC256", 0, 0, 16, "", 0, 20, "a2f0d0aa793d536c1432034f5b78d918f9e5f768"),
        ("KMAC256", 1000, 0, 64, "x", 0, 48, "c176acc563832d2b5c61d44ca828e909001996ff0a222a57d067faf9492bdffde8f4852c18c5d622e3fba869a7b641ed"),
    ];

    #[test]
    fn node_v26_oracle_vectors() {
        for &(alg, n, cu, kl, cs, dom, len, want) in NODE_V26_VECTORS {
            let data = pat(n);
            let mut out = vec![0u8; len];
            match alg {
                "cSHAKE128" => cshake128(&data, b"", b"", &mut out),
                "cSHAKE256" => cshake256(&data, b"", b"", &mut out),
                "TurboSHAKE128" => turboshake128(&data, dom, &mut out),
                "TurboSHAKE256" => turboshake256(&data, dom, &mut out),
                "KT128" => kt128(&data, &pat(cu), &mut out),
                "KT256" => kt256(&data, &pat(cu), &mut out),
                "KMAC128" | "KMAC256" => {
                    let key: Vec<u8> = pat(kl).iter().map(|b| b ^ 0x40).collect();
                    if alg == "KMAC128" {
                        kmac128(&key, &data, cs.as_bytes(), &mut out, false)
                    } else {
                        kmac256(&key, &data, cs.as_bytes(), &mut out, false)
                    }
                }
                other => panic!("unknown {other}"),
            }
            assert_eq!(
                hex(&out),
                want,
                "{alg} n={n} cu={cu} kl={kl} cs={cs:?} dom={dom} len={len}"
            );
        }
    }

    #[test]
    fn nist_cshake128_sample_1() {
        let mut out = [0u8; 32];
        cshake128(&[0, 1, 2, 3], b"", b"Email Signature", &mut out);
        assert_eq!(
            hex(&out),
            "c1c36925b6409a04f1b504fcbca9d82b4017277cb5ed2b2065fc1d3814d5aaf5"
        );
    }

    #[test]
    fn sp800_185_encodings() {
        assert_eq!(left_encode(0), vec![1, 0]);
        assert_eq!(right_encode(0), vec![0, 1]);
        assert_eq!(left_encode(256), vec![2, 1, 0]);
        assert_eq!(right_encode(168 * 8), vec![5, 64, 2]);
    }
}
