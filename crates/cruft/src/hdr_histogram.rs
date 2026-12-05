
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HdrLayout {
    pub lowest: u64,
    pub highest: u64,
    pub figures: u32,
    unit_magnitude: u32,
    sub_bucket_half_count_magnitude: u32,
    sub_bucket_count: u64,
    sub_bucket_half_count: u64,
    sub_bucket_mask: u64,
    bucket_count: u32,
    counts_len: usize,
}

impl HdrLayout {

    pub fn new(lowest: u64, highest: u64, figures: u32) -> Self {
        let lowest = lowest.max(1);
        let largest_single_unit = 2 * 10u64.pow(figures);
        let sub_bucket_count_magnitude = 64 - (largest_single_unit - 1).leading_zeros();
        let sub_bucket_half_count_magnitude = sub_bucket_count_magnitude.max(1) - 1;
        let unit_magnitude = 63 - lowest.leading_zeros();
        let sub_bucket_count = 1u64 << (sub_bucket_half_count_magnitude + 1);
        let sub_bucket_half_count = sub_bucket_count / 2;
        let sub_bucket_mask = (sub_bucket_count - 1) << unit_magnitude;
        let mut smallest_untrackable = sub_bucket_count << unit_magnitude;
        let mut bucket_count = 1u32;
        while smallest_untrackable <= highest {
            if smallest_untrackable > (i64::MAX as u64) / 2 {
                bucket_count += 1;
                break;
            }
            smallest_untrackable <<= 1;
            bucket_count += 1;
        }
        let counts_len = (bucket_count as usize + 1) * sub_bucket_half_count as usize;
        Self {
            lowest,
            highest,
            figures,
            unit_magnitude,
            sub_bucket_half_count_magnitude,
            sub_bucket_count,
            sub_bucket_half_count,
            sub_bucket_mask,
            bucket_count,
            counts_len,
        }
    }

    pub fn counts_len(&self) -> usize {
        self.counts_len
    }

    fn bucket_index(&self, value: u64) -> u32 {
        let pow2_ceiling = 64 - (value | self.sub_bucket_mask).leading_zeros();
        pow2_ceiling - self.unit_magnitude - (self.sub_bucket_half_count_magnitude + 1)
    }

    fn sub_bucket_index(&self, value: u64, bucket_index: u32) -> u64 {
        value >> (bucket_index + self.unit_magnitude)
    }

    fn index_for(&self, bucket_index: u32, sub_bucket_index: u64) -> usize {
        let bucket_base = ((bucket_index as u64) + 1) << self.sub_bucket_half_count_magnitude;
        (bucket_base + sub_bucket_index - self.sub_bucket_half_count) as usize
    }

    pub fn counts_index(&self, value: u64) -> usize {
        let bucket = self.bucket_index(value);
        self.index_for(bucket, self.sub_bucket_index(value, bucket))
    }

    pub fn value_from_index(&self, index: usize) -> u64 {
        let mut bucket = (index as i64 >> self.sub_bucket_half_count_magnitude) - 1;
        let mut sub =
            (index as u64 & (self.sub_bucket_half_count - 1)) + self.sub_bucket_half_count;
        if bucket < 0 {
            sub -= self.sub_bucket_half_count;
            bucket = 0;
        }
        sub << (bucket as u32 + self.unit_magnitude)
    }

    pub fn size_of_equivalent_range(&self, value: u64) -> u64 {
        let bucket = self.bucket_index(value);
        let sub = self.sub_bucket_index(value, bucket);
        let adjusted = if sub >= self.sub_bucket_count {
            bucket + 1
        } else {
            bucket
        };
        1u64 << (self.unit_magnitude + adjusted)
    }

    pub fn lowest_equivalent(&self, value: u64) -> u64 {
        let bucket = self.bucket_index(value);
        let sub = self.sub_bucket_index(value, bucket);
        sub << (bucket + self.unit_magnitude)
    }

    pub fn highest_equivalent(&self, value: u64) -> u64 {
        let next = self
            .lowest_equivalent(value)
            .saturating_add(self.size_of_equivalent_range(value));
        next - 1
    }

    pub fn median_equivalent(&self, value: u64) -> u64 {
        self.lowest_equivalent(value) + (self.size_of_equivalent_range(value) >> 1)
    }

    pub fn bucket_count(&self) -> u32 {
        self.bucket_count
    }
}

pub type Buckets = [(usize, u64)];

pub fn buckets_from_values(
    layout: &HdrLayout,
    values: impl IntoIterator<Item = u64>,
) -> Vec<(usize, u64)> {
    let mut map = std::collections::BTreeMap::new();
    for value in values {
        *map.entry(layout.counts_index(value)).or_insert(0u64) += 1;
    }
    map.into_iter().collect()
}

pub fn value_at_percentile(
    layout: &HdrLayout,
    counts: &Buckets,
    total: u64,
    percentile: f64,
) -> u64 {
    if total == 0 {
        return 0;
    }
    let requested = percentile.clamp(0.0, 100.0);
    let target = (((requested / 100.0) * total as f64) + 0.5) as u64;
    let target = target.max(1);
    let mut running = 0u64;
    for &(index, count) in counts {
        running += count;
        if running >= target {
            return layout.highest_equivalent(layout.value_from_index(index));
        }
    }
    0
}

pub fn mean(layout: &HdrLayout, counts: &Buckets, total: u64) -> f64 {
    if total == 0 {
        return f64::NAN;
    }
    let sum: f64 = counts
        .iter()
        .map(|&(index, count)| {
            layout.median_equivalent(layout.value_from_index(index)) as f64 * count as f64
        })
        .sum();
    sum / total as f64
}

pub fn stddev(layout: &HdrLayout, counts: &Buckets, total: u64) -> f64 {
    if total == 0 {
        return f64::NAN;
    }
    let mean = mean(layout, counts, total);
    let deviation: f64 = counts
        .iter()
        .map(|&(index, count)| {
            let delta = layout.median_equivalent(layout.value_from_index(index)) as f64 - mean;
            delta * delta * count as f64
        })
        .sum();
    (deviation / total as f64).sqrt()
}

pub fn percentile_map(layout: &HdrLayout, counts: &Buckets, total: u64) -> Vec<(f64, u64)> {
    let mut out = Vec::new();
    if total == 0 {
        return out;
    }
    let mut to_iterate = 0.0f64;
    let mut cumulative = 0u64;
    let mut last_value = 0u64;
    for &(index, count) in counts {
        cumulative += count;
        let value = layout.value_from_index(index);
        last_value = value;
        let current = 100.0 * cumulative as f64 / total as f64;
        while to_iterate <= current {
            out.push((to_iterate, value));
            let exponent = ((100.0 / (100.0 - to_iterate)).ln() / 2f64.ln()) as i64 + 1;
            let half_distance = 2f64.powi(exponent as i32);
            to_iterate += 100.0 / half_distance;
            if cumulative >= total {
                break;
            }
        }
        if cumulative >= total {
            break;
        }
    }
    out.push((100.0, last_value));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_HIGHEST: u64 = 9_007_199_254_740_991;

    #[test]
    fn layout_matches_oracle_export_sizes() {
        for (lowest, highest, figures, expected) in [
            (1, 100, 1, 64),
            (1, 1000, 1, 112),
            (1, 100, 2, 256),
            (1, 100, 3, 2048),
            (1, DEFAULT_HIGHEST, 1, 800),
            (1, DEFAULT_HIGHEST, 2, 6016),
            (1, DEFAULT_HIGHEST, 3, 45056),
            (1, 1u64 << 40, 3, 32768),
            (1000, 1 << 20, 2, 768),
        ] {
            assert_eq!(
                HdrLayout::new(lowest, highest, figures).counts_len(),
                expected,
                "({lowest}, {highest}, {figures})"
            );
        }
    }

    fn fill(layout: &HdrLayout, values: &[u64]) -> (Vec<(usize, u64)>, u64) {
        (
            buckets_from_values(layout, values.iter().copied()),
            values.len() as u64,
        )
    }

    fn count_at(layout: &HdrLayout, counts: &Buckets, value: u64) -> u64 {
        let index = layout.counts_index(value);
        counts
            .iter()
            .find(|(i, _)| *i == index)
            .map_or(0, |(_, c)| *c)
    }

    #[test]
    fn projections_match_oracle_default_layout() {
        let layout = HdrLayout::new(1, DEFAULT_HIGHEST, 3);
        let (counts, total) = fill(&layout, &[987654321, 1234567891, 5000, 5001, 70000]);
        assert_eq!(layout.lowest_equivalent(5000), 5000);
        assert_eq!(layout.highest_equivalent(1234567891), 1235222527);
        assert_eq!(value_at_percentile(&layout, &counts, total, 50.0), 70015);
        assert_eq!(
            value_at_percentile(&layout, &counts, total, 100.0),
            1235222527
        );
        assert_eq!(value_at_percentile(&layout, &counts, total, 1.0), 5003);
        assert!((mean(&layout, &counts, total) - 444454935.2).abs() < 1e-3);
        assert!((stddev(&layout, &counts, total) - 549895996.8032743).abs() < 1e-3);
        assert_eq!(
            percentile_map(&layout, &counts, total),
            vec![
                (0.0, 5000),
                (50.0, 69952),
                (75.0, 987234304),
                (87.5, 1234173952),
                (100.0, 1234173952),
            ]
        );
    }

    #[test]
    fn projections_match_oracle_one_figure() {
        let layout = HdrLayout::new(1, DEFAULT_HIGHEST, 1);
        let (counts, total) = fill(&layout, &[1, 2, 3, 40, 41, 1000]);
        assert_eq!(layout.highest_equivalent(1000), 1023);
        assert_eq!(value_at_percentile(&layout, &counts, total, 50.0), 3);
        assert_eq!(value_at_percentile(&layout, &counts, total, 90.0), 41);
        assert_eq!(value_at_percentile(&layout, &counts, total, 100.0), 1023);
        assert!((mean(&layout, &counts, total) - 182.66666666666666).abs() < 1e-9);
        assert_eq!(count_at(&layout, &counts, 40), 2);
        assert_eq!(layout.counts_index(40), layout.counts_index(41));
    }

    #[test]
    fn small_layout_indices_are_identity_below_sub_bucket_count() {
        let layout = HdrLayout::new(1, 100, 1);
        for value in [0u64, 5, 8, 31] {
            assert_eq!(layout.value_from_index(layout.counts_index(value)), value);
        }
    }
}

pub mod cbor {
    #[derive(Clone, Debug, PartialEq)]
    pub enum Item {
        Uint(u64),

        Neg(u64),
        Bytes(Vec<u8>),
        Text(String),
        Array(Vec<Item>),
        Map(Vec<(Item, Item)>),
        Tag(u64, Box<Item>),
        Float(f64),
        Simple(u8),
    }

    pub const MAX_DEPTH: usize = 16;

    pub fn decode(bytes: &[u8]) -> Option<Item> {
        let mut pos = 0;
        let item = decode_item(bytes, &mut pos, 0)?;
        (pos == bytes.len()).then_some(item)
    }

    fn take<'a>(bytes: &'a [u8], pos: &mut usize, n: usize) -> Option<&'a [u8]> {
        let slice = bytes.get(*pos..pos.checked_add(n)?)?;
        *pos += n;
        Some(slice)
    }

    fn argument(bytes: &[u8], pos: &mut usize, info: u8) -> Option<u64> {
        Some(match info {
            0..=23 => info as u64,
            24 => take(bytes, pos, 1)?[0] as u64,
            25 => u16::from_be_bytes(take(bytes, pos, 2)?.try_into().ok()?) as u64,
            26 => u32::from_be_bytes(take(bytes, pos, 4)?.try_into().ok()?) as u64,
            27 => u64::from_be_bytes(take(bytes, pos, 8)?.try_into().ok()?),

            _ => return None,
        })
    }

    fn f16_to_f64(bits: u16) -> f64 {
        let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
        let exponent = ((bits >> 10) & 0x1f) as i32;
        let fraction = (bits & 0x3ff) as f64;
        sign * match exponent {
            0 => fraction * 2f64.powi(-24),
            31 => {
                if fraction == 0.0 {
                    f64::INFINITY
                } else {
                    f64::NAN
                }
            }
            _ => (1.0 + fraction / 1024.0) * 2f64.powi(exponent - 15),
        }
    }

    fn decode_item(bytes: &[u8], pos: &mut usize, depth: usize) -> Option<Item> {
        let initial = *bytes.get(*pos)?;
        *pos += 1;
        let major = initial >> 5;
        let info = initial & 0x1f;
        if major == 7 {
            return Some(match info {
                0..=23 => Item::Simple(info),
                24 => Item::Simple(take(bytes, pos, 1)?[0]),
                25 => Item::Float(f16_to_f64(u16::from_be_bytes(
                    take(bytes, pos, 2)?.try_into().ok()?,
                ))),
                26 => Item::Float(f32::from_be_bytes(take(bytes, pos, 4)?.try_into().ok()?) as f64),
                27 => Item::Float(f64::from_be_bytes(take(bytes, pos, 8)?.try_into().ok()?)),
                _ => return None,
            });
        }
        let value = argument(bytes, pos, info)?;
        let nested = |depth: usize| (depth <= MAX_DEPTH).then_some(depth + 1);
        Some(match major {
            0 => Item::Uint(value),
            1 => Item::Neg(value),
            2 => Item::Bytes(take(bytes, pos, usize::try_from(value).ok()?)?.to_vec()),
            3 => Item::Text(
                String::from_utf8(take(bytes, pos, usize::try_from(value).ok()?)?.to_vec()).ok()?,
            ),
            4 => {
                let depth = nested(depth)?;
                let len = usize::try_from(value).ok()?;
                if len > bytes.len() {
                    return None;
                }
                let mut items = Vec::with_capacity(len);
                for _ in 0..len {
                    items.push(decode_item(bytes, pos, depth)?);
                }
                Item::Array(items)
            }
            5 => {
                let depth = nested(depth)?;
                let len = usize::try_from(value).ok()?;
                if len > bytes.len() {
                    return None;
                }
                let mut entries = Vec::with_capacity(len);
                for _ in 0..len {
                    let key = decode_item(bytes, pos, depth)?;
                    let value = decode_item(bytes, pos, depth)?;
                    entries.push((key, value));
                }
                Item::Map(entries)
            }
            6 => Item::Tag(value, Box::new(decode_item(bytes, pos, nested(depth)?)?)),
            _ => return None,
        })
    }

    fn head(out: &mut Vec<u8>, major: u8, value: u64) {
        let major = major << 5;
        if value < 24 {
            out.push(major | value as u8);
        } else if value <= 0xff {
            out.extend([major | 24, value as u8]);
        } else if value <= 0xffff {
            out.push(major | 25);
            out.extend((value as u16).to_be_bytes());
        } else if value <= 0xffff_ffff {
            out.push(major | 26);
            out.extend((value as u32).to_be_bytes());
        } else {
            out.push(major | 27);
            out.extend(value.to_be_bytes());
        }
    }

    pub fn encode(item: &Item, out: &mut Vec<u8>) {
        match item {
            Item::Uint(v) => head(out, 0, *v),
            Item::Neg(v) => head(out, 1, *v),
            Item::Bytes(b) => {
                head(out, 2, b.len() as u64);
                out.extend(b);
            }
            Item::Text(t) => {
                head(out, 3, t.len() as u64);
                out.extend(t.as_bytes());
            }
            Item::Array(items) => {
                head(out, 4, items.len() as u64);
                for item in items {
                    encode(item, out);
                }
            }
            Item::Map(entries) => {
                head(out, 5, entries.len() as u64);
                for (k, v) in entries {
                    encode(k, out);
                    encode(v, out);
                }
            }
            Item::Tag(tag, item) => {
                head(out, 6, *tag);
                encode(item, out);
            }
            Item::Float(f) => {
                out.push(0xfb);
                out.extend(f.to_be_bytes());
            }
            Item::Simple(s) => {
                if *s < 24 {
                    out.push(0xe0 | s);
                } else {
                    out.extend([0xf8, *s]);
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExportEwma {
    pub alpha: f64,
    pub mean: f64,
    pub variance: f64,
    pub error_rate: f64,
    pub threshold: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportState {
    pub layout: HdrLayout,
    pub total: u64,
    pub min: u64,
    pub max: u64,
    pub buckets: Vec<(usize, u64)>,
    pub ewma: Option<ExportEwma>,
}

pub fn export_v2(state: &ExportState) -> Vec<u8> {
    use cbor::Item::{Array, Float, Map, Uint};
    let mut counts = Vec::with_capacity(state.buckets.len() * 2);
    let mut previous = None::<usize>;
    for &(index, count) in &state.buckets {
        let delta = match previous {
            None => index,
            Some(previous) => index - previous,
        };
        counts.push(Uint(delta as u64));
        counts.push(Uint(count));
        previous = Some(index);
    }
    let mut entries = vec![
        (Uint(0), Uint(2)),
        (Uint(1), Uint(state.layout.lowest)),
        (Uint(2), Uint(state.layout.highest)),
        (Uint(3), Uint(state.layout.figures as u64)),
        (Uint(4), Uint(state.total)),
        (Uint(5), Uint(state.min)),
        (Uint(6), Uint(state.max)),
        (Uint(7), Uint(0)),
        (Uint(8), Float(1.0)),
        (Uint(9), Uint(state.layout.counts_len() as u64)),
        (Uint(10), Array(counts)),
    ];
    if let Some(ewma) = state.ewma {
        entries.push((
            Uint(11),
            Map(vec![
                (Uint(0), Float(ewma.alpha)),
                (Uint(1), Float(ewma.mean)),
                (Uint(2), Float(ewma.variance)),
                (Uint(3), Float(ewma.error_rate)),
                (Uint(4), Uint(ewma.threshold)),
            ]),
        ));
    }
    let mut out = Vec::new();
    cbor::encode(&Map(entries), &mut out);
    out
}

pub fn import(bytes: &[u8]) -> Option<ExportState> {
    use cbor::Item;
    let Item::Map(entries) = cbor::decode(bytes)? else {
        return None;
    };
    let mut fields: [Option<&Item>; 12] = Default::default();
    let mut unknown = false;
    for (key, value) in &entries {
        let Item::Uint(key) = key else {
            return None;
        };
        match usize::try_from(*key).ok().filter(|k| *k < 12) {
            Some(key) => {
                if fields[key].replace(value).is_some() {
                    return None;
                }
            }
            None => unknown = true,
        }
    }
    let version = match fields[0] {
        None => 1,
        Some(Item::Uint(v @ (1 | 2))) => *v,
        Some(_) => return None,
    };
    if unknown && version != 2 {
        return None;
    }
    let uint = |item: Option<&Item>| match item {
        Some(Item::Uint(v)) => Some(*v),
        _ => None,
    };
    let lowest = match fields[1] {
        None => 1,
        item => uint(item)?,
    };
    let highest = uint(fields[2])?;
    let figures = uint(fields[3])?;
    let counts_len = uint(fields[9])?;
    if lowest < 1
        || highest < 2 * lowest
        || !(1..=5).contains(&figures)
        || highest > i64::MAX as u64
    {
        return None;
    }
    let layout = HdrLayout::new(lowest, highest, figures as u32);
    if counts_len != layout.counts_len() as u64 {
        return None;
    }
    if let Some(item) = fields[7] {
        if uint(Some(item))? != 0 {
            return None;
        }
    }
    if let Some(item) = fields[8] {
        if !matches!(item, Item::Float(f) if *f == 1.0) {
            return None;
        }
    }
    let mut buckets = Vec::new();
    let mut total = 0u64;
    match fields[10] {
        None => {}
        Some(Item::Array(items)) => {
            if items.len() % 2 != 0 {
                return None;
            }
            let mut previous = None::<u64>;
            for pair in items.chunks(2) {
                let delta = uint(Some(&pair[0]))?;
                let count = uint(Some(&pair[1]))?;
                let index = match previous {
                    None => delta,
                    Some(previous) => {
                        if delta == 0 {
                            return None;
                        }
                        previous.checked_add(delta)?
                    }
                };
                if index >= counts_len || count > i64::MAX as u64 {
                    return None;
                }
                total = total.checked_add(count).filter(|t| *t <= i64::MAX as u64)?;
                if count != 0 {
                    buckets.push((index as usize, count));
                }
                previous = Some(index);
            }
        }
        Some(_) => return None,
    }
    if let Some(item) = fields[4] {
        if uint(Some(item))? != total {
            return None;
        }
    }
    let min = match fields[5] {
        None => buckets
            .first()
            .map_or(i64::MAX as u64, |(i, _)| layout.value_from_index(*i)),
        item => uint(item)?,
    };
    let max = match fields[6] {
        None => buckets
            .last()
            .map_or(0, |(i, _)| layout.value_from_index(*i)),
        item => uint(item)?,
    };
    let ewma = match fields[11] {
        None => None,
        Some(Item::Map(entries)) => {
            let mut ewma = ExportEwma::default();
            let mut seen = [false; 5];
            for (key, value) in entries {
                let Item::Uint(key) = key else {
                    return None;
                };
                let Some(slot) = usize::try_from(*key).ok().filter(|k| *k < 5) else {
                    if version != 2 {
                        return None;
                    }
                    continue;
                };
                if std::mem::replace(&mut seen[slot], true) {
                    return None;
                }
                match (slot, value) {
                    (0, Item::Float(f)) => ewma.alpha = *f,
                    (1, Item::Float(f)) => ewma.mean = *f,
                    (2, Item::Float(f)) => ewma.variance = *f,
                    (3, Item::Float(f)) => ewma.error_rate = *f,
                    (4, Item::Uint(t)) => ewma.threshold = *t,
                    _ => return None,
                }
            }
            Some(ewma)
        }
        Some(_) => return None,
    };
    Some(ExportState {
        layout,
        total,
        min,
        max,
        buckets,
        ewma,
    })
}

#[cfg(test)]
mod export_tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn export_matches_oracle_bytes() {
        let layout = HdrLayout::new(1, 100, 1);
        let buckets = buckets_from_values(&layout, [5u64, 5, 8]);
        let state = ExportState {
            layout,
            total: 3,
            min: 5,
            max: 8,
            buckets,
            ewma: Some(ExportEwma {
                alpha: 1.0 - 2f64.powf(-0.25),
                mean: f64::from_bits(0x4015e8c4267df09f),
                variance: f64::from_bits(0x3ff3440564dc2b75),
                error_rate: 0.0,
                threshold: 50,
            }),
        };
        assert_eq!(
            export_v2(&state),
            hex("ac000201010218640301040305050608070008fb3ff00000000000000918400a84050203010ba500fb3fc45d819a94b14c01fb4015e8c4267df09f02fb3ff3440564dc2b7503fb0000000000000000041832")
        );
        let empty = ExportState {
            layout: HdrLayout::new(1, 9_007_199_254_740_991, 3),
            total: 0,
            min: i64::MAX as u64,
            max: 0,
            buckets: vec![],
            ewma: None,
        };
        assert_eq!(
            export_v2(&empty),
            hex("ab00020101021b001fffffffffffff03030400051b7fffffffffffffff0600070008fb3ff00000000000000919b0000a80")
        );
    }

    #[test]
    fn imports_oracle_v1_fixture() {
        let v1 = hex("ac00010101021b001fffffffffffff030304070501061a075bcd15070008fb3ff00000000000000919b0000a8c010101010101190bfd02191fa101191bba010ba500fb3fc45d819a94b14c01fb4172dc620791dc2002fb431ce79e5650942003fb3fd2bec33301886804191388");
        let state = import(&v1).expect("valid v1");
        assert_eq!(state.total, 7);
        assert_eq!(state.min, 1);
        assert_eq!(state.layout.highest_equivalent(state.max), 123469823);
        assert_eq!(
            value_at_percentile(&state.layout, &state.buckets, state.total, 50.0),
            4099
        );
        assert_eq!(
            mean(&state.layout, &state.buckets, state.total),
            17777921.42857143
        );
        assert_eq!(
            stddev(&state.layout, &state.buckets, state.total),
            43136537.01467338
        );
        assert_eq!(state.ewma.unwrap().threshold, 5000);
    }

    #[test]
    fn nesting_limit_is_sixteen_below_root() {
        let mut ok = vec![0xa1u8, 0x0c];
        ok.extend(vec![0x81u8; 16]);
        ok.push(0);
        assert!(cbor::decode(&ok).is_some());
        let mut deep = vec![0xa1u8, 0x0c];
        deep.extend(vec![0x81u8; 17]);
        deep.push(0);
        assert!(cbor::decode(&deep).is_none());
        for bad in [
            &[0x5f, 0x41, 0x00, 0xff][..],
            &[0x9f, 0x00, 0xff],
            &[0x1c],
            &[0xfc],
            &[0xff],
            &[0x6a, 0x61],
            &[0xfb, 0, 0],
            &[0x85],
        ] {
            assert!(cbor::decode(bad).is_none(), "{bad:x?}");
        }
    }
}

pub mod qrde {

    #[derive(Clone, Copy, Debug)]
    pub struct Bucket {
        pub value: f64,
        pub resolution: f64,
        pub count: f64,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Dequantize {
        None,
        All,
        Hdr,
    }

    const LN_SQRT_2PI: f64 = 0.918_938_533_204_672_7;

    fn ln_gamma(x: f64) -> f64 {

        const G: f64 = 7.0;
        const C: [f64; 9] = [
            0.999_999_999_999_809_9,
            676.520_368_121_885_1,
            -1_259.139_216_722_402_8,
            771.323_428_777_653_1,
            -176.615_029_162_140_6,
            12.507_343_278_686_905,
            -0.138_571_095_265_720_12,
            9.984_369_578_019_572e-6,
            1.505_632_735_149_311_6e-7,
        ];
        if x < 0.5 {
            return (std::f64::consts::PI / (std::f64::consts::PI * x).sin()).ln()
                - ln_gamma(1.0 - x);
        }
        let x = x - 1.0;
        let mut a = C[0];
        let t = x + G + 0.5;
        for (i, c) in C.iter().enumerate().skip(1) {
            a += c / (x + i as f64);
        }
        LN_SQRT_2PI + (x + 0.5) * t.ln() - t + a.ln()
    }

    fn stirlerr(z: f64) -> f64 {

        if z > 15.0 {
            let z2 = z * z;
            (1.0 / 12.0
                - (1.0 / 360.0 - (1.0 / 1260.0 - (1.0 / 1680.0 - 1.0 / (1188.0 * z2)) / z2) / z2)
                    / z2)
                / z
        } else {
            ln_gamma(z) - ((z - 0.5) * z.ln() - z + LN_SQRT_2PI)
        }
    }

    fn bd0(k: f64, mu: f64) -> f64 {
        if k == 0.0 {
            return mu;
        }
        if (k - mu).abs() < 0.1 * (k + mu) {
            let v = (k - mu) / (k + mu);
            let mut sum = (k - mu) * v;
            let mut ej = 2.0 * k * v;
            let v2 = v * v;
            for j in 1..1000 {
                ej *= v2;
                let next = sum + ej / (2 * j + 1) as f64;
                if next == sum {
                    return sum;
                }
                sum = next;
            }
            sum
        } else {
            k * (k / mu).ln() + mu - k
        }
    }

    fn ln_front(x: f64, a: f64, b: f64) -> f64 {
        let n = a + b;
        0.5 * (a * b / n).ln() - LN_SQRT_2PI + stirlerr(n)
            - stirlerr(a)
            - stirlerr(b)
            - bd0(a, n * x)
            - bd0(b, n * (1.0 - x))
    }

    pub fn beta_front(x: f64, a: f64, b: f64) -> f64 {
        if x <= 0.0 || x >= 1.0 {
            return 0.0;
        }
        ln_front(x, a, b).exp()
    }

    fn beta_cf(x: f64, a: f64, b: f64) -> f64 {
        const TINY: f64 = 1e-300;
        let qab = a + b;
        let qap = a + 1.0;
        let qam = a - 1.0;
        let mut c = 1.0;
        let mut d = 1.0 - qab * x / qap;
        if d.abs() < TINY {
            d = TINY;
        }
        d = 1.0 / d;
        let mut h = d;
        let max_iterations = 400_000_000u64;
        for m in 1..=max_iterations {
            let m = m as f64;
            let m2 = 2.0 * m;
            let aa = m * (b - m) * x / ((qam + m2) * (a + m2));
            d = 1.0 + aa * d;
            if d.abs() < TINY {
                d = TINY;
            }
            c = 1.0 + aa / c;
            if c.abs() < TINY {
                c = TINY;
            }
            d = 1.0 / d;
            h *= d * c;
            let aa = -(a + m) * (qab + m) * x / ((a + m2) * (qap + m2));
            d = 1.0 + aa * d;
            if d.abs() < TINY {
                d = TINY;
            }
            c = 1.0 + aa / c;
            if c.abs() < TINY {
                c = TINY;
            }
            d = 1.0 / d;
            let delta = d * c;
            h *= delta;
            if (delta - 1.0).abs() < 1e-16 {
                break;
            }
        }
        h
    }

    fn bd0_with_residual(k: f64, mu: f64, residual: f64) -> f64 {
        if k == 0.0 {
            return mu;
        }
        if residual.abs() < 0.1 * (k + mu) {
            let v = residual / (k + mu);
            let mut sum = residual * v;
            let mut ej = 2.0 * k * v;
            let v2 = v * v;
            for j in 1..1000 {
                ej *= v2;
                let next = sum + ej / (2 * j + 1) as f64;
                if next == sum {
                    return sum;
                }
                sum = next;
            }
            sum
        } else {
            k * (k / mu).ln() + mu - k
        }
    }

    fn erfc_nonnegative(z: f64) -> f64 {
        let two_over_sqrt_pi = std::f64::consts::FRAC_2_SQRT_PI;
        if z < 3.0 {
            let mut term = z;
            let mut sum = z;
            let mut n = 0.0;
            loop {
                n += 1.0;
                term *= 2.0 * z * z / (2.0 * n + 1.0);
                let next = sum + term;
                if next == sum {
                    break;
                }
                sum = next;
            }
            return 1.0 - two_over_sqrt_pi * (-z * z).exp() * sum;
        }
        const TINY: f64 = 1e-300;
        let mut f = z;
        let mut c = z;
        let mut d = 0.0;
        for k in 1..5000 {
            let ak = k as f64 / 2.0;
            d = z + ak * d;
            if d == 0.0 {
                d = TINY;
            }
            d = 1.0 / d;
            c = z + ak / c;
            if c == 0.0 {
                c = TINY;
            }
            let delta = c * d;
            f *= delta;
            if (delta - 1.0).abs() < 1e-16 {
                break;
            }
        }
        (-z * z).exp() * (two_over_sqrt_pi / 2.0) / f
    }

    fn erfc(z: f64) -> f64 {
        if z >= 0.0 {
            erfc_nonnegative(z)
        } else {
            2.0 - erfc_nonnegative(-z)
        }
    }

    const TEMME_MIN_SHAPE: f64 = 1e7;

    fn pbeta_temme(x: f64, a: f64, b: f64) -> f64 {
        let r = a + b;
        let rx = r * x;
        let rounding = r.mul_add(x, -rx);
        let residual = (a - rx) - rounding;
        let rh = bd0_with_residual(a, rx + rounding, residual)
            + bd0_with_residual(b, r * (1.0 - x), -residual);
        let t = rh.max(0.0).sqrt().copysign(-residual);
        let p = a / r;
        let q = b / r;
        let w = -residual / r;
        let pq = p * q;
        let c0 = if w.abs() < 1e-6 * p.min(q) {
            (q - p) / (3.0 * pq.sqrt()) - (1.0 - pq) / (12.0 * pq.powf(1.5)) * w
        } else {
            let eta = t * (2.0 / r).sqrt();
            1.0 / eta - pq.sqrt() / w
        };
        0.5 * erfc(-t) + (-t * t).exp() / (2.0 * std::f64::consts::PI * r).sqrt() * c0
    }

    pub fn pbeta(x: f64, a: f64, b: f64) -> f64 {
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        if a.min(b) >= TEMME_MIN_SHAPE {
            return pbeta_temme(x, a, b).clamp(0.0, 1.0);
        }

        if x < (a + 1.0) / (a + b + 2.0) {
            beta_front(x, a, b) * beta_cf(x, a, b) / a
        } else {
            let y = 1.0 - x;
            1.0 - beta_front(y, b, a) * beta_cf(y, b, a) / b
        }
    }

    fn ranges(buckets: &[Bucket], mode: Dequantize) -> Vec<(f64, f64, bool)> {
        let last = buckets.len().saturating_sub(1);
        buckets
            .iter()
            .enumerate()
            .map(|(i, bucket)| {
                let spread = bucket.count > 1.0
                    && (mode == Dequantize::All
                        || (mode == Dequantize::Hdr && bucket.resolution > 1.0));
                let half = bucket.resolution / 2.0;
                let mut lower = if spread {
                    bucket.value - half
                } else {
                    bucket.value
                };
                let mut upper = if spread {
                    bucket.value + half
                } else {
                    bucket.value
                };
                if buckets.len() > 1 {
                    if i == 0 && spread {
                        lower = bucket.value;
                    }
                    if i == last && spread {
                        upper = bucket.value;
                    }
                }
                (lower, upper, spread)
            })
            .collect()
    }

    pub fn support_lower(buckets: &[Bucket], mode: Dequantize) -> f64 {
        ranges(buckets, mode).first().map_or(0.0, |r| r.0)
    }

    pub fn support_upper(buckets: &[Bucket], mode: Dequantize) -> f64 {
        ranges(buckets, mode).last().map_or(0.0, |r| r.1)
    }

    pub fn hd_quantile(buckets: &[Bucket], p: f64, mode: Dequantize) -> f64 {
        let n: f64 = buckets.iter().map(|b| b.count).sum();
        let a = (n + 1.0) * p;
        let b = (n + 1.0) * (1.0 - p);
        let threshold = (a + 1.0) / (a + b + 2.0);
        let ranges = ranges(buckets, mode);
        let any_spread = ranges.iter().any(|r| r.2);
        let mut cumulative = 0.0;
        let mut total = 0.0;
        for (bucket, range) in buckets.iter().zip(&ranges) {
            let u0 = cumulative / n;
            cumulative += bucket.count;
            let u1 = cumulative / n;
            let mass = if u1 <= threshold {
                pbeta(u1, a, b) - pbeta(u0, a, b)
            } else if u0 >= threshold {
                pbeta(1.0 - u0, b, a) - pbeta(1.0 - u1, b, a)
            } else {
                1.0 - pbeta(u0, a, b) - pbeta(1.0 - u1, b, a)
            };
            if !any_spread || !range.2 {
                total += bucket.value * mass;
                continue;
            }
            let rank_width = bucket.count / n;
            let local = (p - u0) * mass - (beta_front(u1, a, b) - beta_front(u0, a, b)) / (a + b);
            let local = local.min(rank_width * mass).max(0.0);
            total += range.0 * mass + (range.1 - range.0) * local / rank_width;
        }
        total
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn temme_branch_matches_high_precision_oracle() {

            let cases = [
                (1e7, 1e7, 0.4999, 0.18554668535934216),
                (1e8, 1e8, 0.49997, 0.19807195465889841),
                (
                    4503599627370496.0,
                    4503599627370496.0,
                    0.5 + f64::EPSILON / 2.0,
                    0.5000000084070799,
                ),
                (4503599627370496.0, 4503599627370496.0, 0.5, 0.5),
                (3e9, 7e9, 0.30001, 0.9854514303876817),
                (1e12, 1e12, 0.500002, 0.999999992291371),
            ];
            for (a, b, x, expected) in cases {
                let got = pbeta(x, a, b);
                assert!(
                    (got - expected).abs() <= 2e-16,
                    "pbeta({x}, {a}, {b}) = {got}, want {expected}"
                );
            }
        }

        fn unit(values: &[(f64, f64)]) -> Vec<Bucket> {
            values
                .iter()
                .map(|&(value, count)| Bucket {
                    value,
                    resolution: 1.0,
                    count,
                })
                .collect()
        }

        fn close(actual: f64, expected: f64, tolerance: f64) {
            assert!(
                (actual - expected).abs() <= tolerance,
                "{actual} != {expected}"
            );
        }

        #[test]
        fn small_cases_match_r_oracle() {
            let buckets = unit(&[
                (1.0, 1.0),
                (2.0, 2.0),
                (4.0, 5.0),
                (16.0, 3.0),
                (100.0, 1.0),
            ]);
            close(
                hd_quantile(&buckets, 0.1, Dequantize::None),
                1.596500892756119,
                1e-11,
            );
            close(
                hd_quantile(&buckets, 0.5, Dequantize::None),
                5.295290187325783,
                1e-11,
            );
            close(
                hd_quantile(&buckets, 0.1, Dequantize::All),
                1.5164508130154255,
                1e-11,
            );
            close(
                hd_quantile(&buckets, 0.5, Dequantize::All),
                5.318057981439431,
                1e-11,
            );
        }

        #[test]
        fn three_sample_median_is_122_over_27() {
            let buckets = unit(&[(3.0, 1.0), (4.0, 1.0), (7.0, 1.0)]);
            close(
                hd_quantile(&buckets, 0.5, Dequantize::None),
                122.0 / 27.0,
                1e-12,
            );
        }

        #[test]
        fn large_parameter_cases_match_r_oracle() {

            let threshold = unit(&[(1.0, 26239.0), (131071.0, 973761.0)]);
            close(
                hd_quantile(&threshold, 0.026, Dequantize::None),
                8767.650531569616,
                131070.0 * 2e-8,
            );
            close(
                hd_quantile(&threshold, 0.027, Dequantize::None),
                131070.85769690933,
                131070.0 * 2e-8,
            );

            let huge = unit(&[(1.0, 2f64.powi(50)), (1000.0, 2f64.powi(51))]);
            close(
                hd_quantile(&huge, 1.0 / 3.0, Dequantize::None),
                500.4999983836746,
                999.0 * 2e-8,
            );
        }
    }
}
