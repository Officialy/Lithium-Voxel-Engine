//! Experimental lossless 8³ leaf codec, independent of the legacy Brick.
//!
//! Canonical V1 byte records use little-endian fields, x-fastest cell order
//! and zero padding. Presence means non-air, not collision solidity.

use crate::cm_scale::LEAF_CELL_COUNT;
use std::fmt;

/// Dense logical leaf, using the existing 8-bit material namespace.
pub type DenseLeaf = [u8; LEAF_CELL_COUNT];

const VERSION: u8 = 1;
const HEADER: usize = 4;
const MASK_BYTES: usize = LEAF_CELL_COUNT / 8;
const RAW_BYTES: usize = HEADER + LEAF_CELL_COUNT;

/// Canonical V1 encoding tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum LeafCodec {
    /// All 512 cells have one material, including air.
    Uniform = 0,
    /// Two material IDs followed by one selector bit per cell.
    Binary = 1,
    /// Three or four palette IDs, two bits per cell.
    Palette2 = 2,
    /// Five to sixteen palette IDs, four bits per cell.
    Palette4 = 3,
    /// Explicit material bytes.
    Raw8 = 4,
    /// One default material and sorted exceptional cell indices.
    Sparse = 5,
}

impl LeafCodec {
    fn from_tag(tag: u8) -> Result<Self, LeafError> {
        match tag {
            0 => Ok(Self::Uniform),
            1 => Ok(Self::Binary),
            2 => Ok(Self::Palette2),
            3 => Ok(Self::Palette4),
            4 => Ok(Self::Raw8),
            5 => Ok(Self::Sparse),
            _ => Err(LeafError::UnknownCodec),
        }
    }
}

/// Invalid leaf record or edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeafError {
    /// Header or payload length does not match the codec.
    Length,
    /// The record version is unsupported.
    Version,
    /// The encoding tag is unsupported.
    UnknownCodec,
    /// A field, palette index, or sparse entry violates the format.
    InvalidField,
    /// The record decodes but is not the unique canonical representation.
    NonCanonical,
    /// The requested cell index is outside the leaf.
    Index,
}

impl fmt::Display for LeafError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Length => "invalid leaf record length",
            Self::Version => "unsupported leaf record version",
            Self::UnknownCodec => "unsupported leaf codec",
            Self::InvalidField => "invalid leaf field",
            Self::NonCanonical => "noncanonical leaf record",
            Self::Index => "leaf index out of bounds",
        })
    }
}

impl std::error::Error for LeafError {}

/// Immutable, validated canonical bytes. Equality and hashing are over
/// the record bytes, not pointer identity. Registry identity and attributes
/// must be incorporated separately by a future deduplication layer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CompressedLeaf(Box<[u8]>);

fn aligned4(n: usize) -> usize {
    (n + 3) & !3
}

fn header(codec: LeafCodec, aux: u16, len: usize) -> Vec<u8> {
    let [lo, hi] = aux.to_le_bytes();
    let mut record = vec![0; len];
    record[..HEADER].copy_from_slice(&[VERSION, codec as u8, lo, hi]);
    record
}

fn aux(bytes: &[u8]) -> usize {
    usize::from(u16::from_le_bytes([bytes[2], bytes[3]]))
}

fn sparse_index(bytes: &[u8], entry: usize) -> usize {
    let offset = 8 + entry * 4;
    usize::from(u16::from_le_bytes([bytes[offset], bytes[offset + 1]]))
}

impl CompressedLeaf {
    /// Encode exactly 512 material IDs. Choose the smallest serialized
    /// record, breaking ties by lower codec tag. Palette IDs are ascending;
    /// the most frequent default material wins, ties going to lowest ID.
    pub fn encode(cells: &DenseLeaf) -> Self {
        let mut histogram = [0_u16; 256];
        for &material in cells {
            histogram[usize::from(material)] += 1;
        }
        let mut palette = Vec::with_capacity(16);
        let mut default = 0_u8;
        let mut maximum = 0_u16;
        for (material, &count) in histogram.iter().enumerate() {
            if count != 0 {
                palette.push(material as u8);
                if count > maximum {
                    maximum = count;
                    default = material as u8;
                }
            }
        }
        let n = palette.len();
        let exceptions = LEAF_CELL_COUNT - usize::from(maximum);
        let (mut codec, mut len) = match n {
            1 => (LeafCodec::Uniform, HEADER),
            2 => (LeafCodec::Binary, HEADER + 4 + MASK_BYTES),
            3..=4 => (
                LeafCodec::Palette2,
                HEADER + aligned4(n) + LEAF_CELL_COUNT / 4,
            ),
            5..=16 => (
                LeafCodec::Palette4,
                HEADER + aligned4(n) + LEAF_CELL_COUNT / 2,
            ),
            _ => (LeafCodec::Raw8, RAW_BYTES),
        };
        let sparse_len = 8 + 4 * exceptions;
        if sparse_len < len {
            codec = LeafCodec::Sparse;
            len = sparse_len;
        }
        let record = match codec {
            LeafCodec::Uniform => header(codec, u16::from(default), len),
            LeafCodec::Binary | LeafCodec::Palette2 | LeafCodec::Palette4 => {
                let mut record = header(codec, n as u16, len);
                record[HEADER..HEADER + n].copy_from_slice(&palette);
                let start = HEADER + aligned4(n);
                let bits = match codec {
                    LeafCodec::Binary => 1,
                    LeafCodec::Palette2 => 2,
                    _ => 4,
                };
                let mut indices = [0_u8; 256];
                for (i, &material) in palette.iter().enumerate() {
                    indices[usize::from(material)] = i as u8;
                }
                for (i, &material) in cells.iter().enumerate() {
                    let bit = i * bits;
                    record[start + bit / 8] |= indices[usize::from(material)] << (bit % 8);
                }
                record
            }
            LeafCodec::Raw8 => {
                let mut record = header(codec, 0, len);
                record[HEADER..].copy_from_slice(cells);
                record
            }
            LeafCodec::Sparse => {
                let mut record = header(codec, exceptions as u16, len);
                record[4] = default;
                let mut offset = 8;
                for (i, &material) in cells.iter().enumerate() {
                    if material == default {
                        continue;
                    }
                    record[offset..offset + 2].copy_from_slice(&(i as u16).to_le_bytes());
                    record[offset + 2] = material;
                    offset += 4;
                }
                record
            }
        };
        debug_assert_eq!(record.len(), len);
        // No capacity slack in the owned representation.
        Self(record.into_boxed_slice())
    }

    /// Parse untrusted canonical V1 bytes. Bound the record size before
    /// reading any fields; reject all noncanonical alternate representations.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, LeafError> {
        let dense = decode_checked(bytes)?;
        let canonical = Self::encode(&dense);
        if canonical.as_bytes() != bytes {
            return Err(LeafError::NonCanonical);
        }
        Ok(canonical)
    }

    /// Canonical serialized record, including four-byte header.
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    /// Serialized bytes, not allocator, Arc or GPU page overhead.
    pub fn encoded_len(&self) -> usize {
        self.0.len()
    }

    /// Selected encoding tag.
    pub fn codec(&self) -> LeafCodec {
        // Only encode and checked canonical parsing can create records.
        LeafCodec::from_tag(self.0[1]).expect("validated canonical leaf codec")
    }

    /// Material at a linear x-fastest cell index. Invalid indices return None.
    pub fn get(&self, index: usize) -> Option<u8> {
        if index >= LEAF_CELL_COUNT {
            return None;
        }
        let bytes = &self.0;
        Some(match self.codec() {
            LeafCodec::Uniform => bytes[2],
            LeafCodec::Binary | LeafCodec::Palette2 | LeafCodec::Palette4 => {
                let bits = match self.codec() {
                    LeafCodec::Binary => 1,
                    LeafCodec::Palette2 => 2,
                    _ => 4,
                };
                let bit = index * bits;
                let start = HEADER + aligned4(aux(bytes));
                let code = (bytes[start + bit / 8] >> (bit % 8)) & ((1 << bits) - 1);
                bytes[HEADER + usize::from(code)]
            }
            LeafCodec::Raw8 => bytes[HEADER + index],
            LeafCodec::Sparse => {
                let mut low = 0;
                let mut high = aux(bytes);
                while low < high {
                    let mid = low + (high - low) / 2;
                    if sparse_index(bytes, mid) < index {
                        low = mid + 1;
                    } else {
                        high = mid;
                    }
                }
                if low < aux(bytes) && sparse_index(bytes, low) == index {
                    bytes[8 + low * 4 + 2]
                } else {
                    bytes[4]
                }
            }
        })
    }

    /// Decode the full logical material stream.
    pub fn decode(&self) -> DenseLeaf {
        // Private bytes cannot be mutated after validation.
        decode_checked(&self.0).expect("validated canonical leaf contents")
    }

    /// Non-air mask, one u64 per z slice, in legacy x-fastest bit order.
    /// Two non-air materials are both present regardless of selector bits.
    pub fn presence_mask(&self) -> [u64; 8] {
        let mut words = [0_u64; 8];
        for (i, material) in self.decode().into_iter().enumerate() {
            if material != 0 {
                words[i / 64] |= 1_u64 << (i % 64);
            }
        }
        words
    }

    /// Non-air cell count. No collision or fluid-material interpretation.
    pub fn present_count(&self) -> u32 {
        self.presence_mask()
            .iter()
            .map(|word| word.count_ones())
            .sum()
    }

    /// Return the uniform material if the leaf is uniform (air included).
    pub fn uniform_material(&self) -> Option<u8> {
        (self.codec() == LeafCodec::Uniform).then(|| self.0[2])
    }

    /// Apply one edit, producing new canonical bytes. The original remains
    /// unchanged for readers; batch edits should decode once and re-encode.
    pub fn with_edit(&self, index: usize, material: u8) -> Result<Self, LeafError> {
        let current = self.get(index).ok_or(LeafError::Index)?;
        if current == material {
            return Ok(self.clone());
        }
        let mut dense = self.decode();
        dense[index] = material;
        Ok(Self::encode(&dense))
    }
}

fn decode_checked(bytes: &[u8]) -> Result<DenseLeaf, LeafError> {
    if !(HEADER..=RAW_BYTES).contains(&bytes.len()) || !bytes.len().is_multiple_of(4) {
        return Err(LeafError::Length);
    }
    if bytes[0] != VERSION {
        return Err(LeafError::Version);
    }
    let codec = LeafCodec::from_tag(bytes[1])?;
    let n = aux(bytes);
    let mut dense = [0; LEAF_CELL_COUNT];
    match codec {
        LeafCodec::Uniform => {
            if bytes.len() != HEADER {
                return Err(LeafError::Length);
            }
            let material = u8::try_from(n).map_err(|_| LeafError::InvalidField)?;
            dense.fill(material);
        }
        LeafCodec::Binary | LeafCodec::Palette2 | LeafCodec::Palette4 => {
            let bits = match codec {
                LeafCodec::Binary if n == 2 => 1,
                LeafCodec::Palette2 if (3..=4).contains(&n) => 2,
                LeafCodec::Palette4 if (5..=16).contains(&n) => 4,
                _ => return Err(LeafError::InvalidField),
            };
            let start = HEADER + aligned4(n);
            if bytes.len() != start + LEAF_CELL_COUNT * bits / 8 {
                return Err(LeafError::Length);
            }
            let palette = &bytes[HEADER..HEADER + n];
            if palette.windows(2).any(|pair| pair[0] >= pair[1])
                || bytes[HEADER + n..start].iter().any(|&byte| byte != 0)
            {
                return Err(LeafError::InvalidField);
            }
            for (i, material) in dense.iter_mut().enumerate() {
                let bit = i * bits;
                let code = (bytes[start + bit / 8] >> (bit % 8)) & ((1 << bits) - 1);
                *material = *palette
                    .get(usize::from(code))
                    .ok_or(LeafError::InvalidField)?;
            }
        }
        LeafCodec::Raw8 => {
            if n != 0 {
                return Err(LeafError::InvalidField);
            }
            if bytes.len() != RAW_BYTES {
                return Err(LeafError::Length);
            }
            dense.copy_from_slice(&bytes[HEADER..]);
        }
        LeafCodec::Sparse => {
            if n == 0 || n >= LEAF_CELL_COUNT {
                return Err(LeafError::InvalidField);
            }
            if bytes.len() != 8 + n * 4 {
                return Err(LeafError::Length);
            }
            let default = bytes[4];
            if bytes[5..8].iter().any(|&byte| byte != 0) {
                return Err(LeafError::InvalidField);
            }
            dense.fill(default);
            let mut previous = None;
            for entry in 0..n {
                let index = sparse_index(bytes, entry);
                let offset = 8 + entry * 4;
                let material = bytes[offset + 2];
                if index >= LEAF_CELL_COUNT
                    || previous.is_some_and(|p| p >= index)
                    || material == default
                    || bytes[offset + 3] != 0
                {
                    return Err(LeafError::InvalidField);
                }
                dense[index] = material;
                previous = Some(index);
            }
        }
    }
    Ok(dense)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patterned(n: usize) -> DenseLeaf {
        std::array::from_fn(|i| (i % n) as u8)
    }

    fn verify(dense: &DenseLeaf) {
        let leaf = CompressedLeaf::encode(dense);
        assert_eq!(leaf.decode(), *dense);
        assert_eq!(
            CompressedLeaf::from_bytes(leaf.as_bytes()),
            Ok(leaf.clone())
        );
        assert!(leaf.encoded_len() <= RAW_BYTES);
        let mask = leaf.presence_mask();
        for (i, &material) in dense.iter().enumerate() {
            assert_eq!(leaf.get(i), Some(material));
            assert_eq!((mask[i / 64] >> (i % 64)) & 1, u64::from(material != 0));
        }
        assert_eq!(
            leaf.present_count(),
            dense.iter().filter(|&&m| m != 0).count() as u32
        );
        assert_eq!(leaf.get(LEAF_CELL_COUNT), None);
    }

    #[test]
    fn all_codecs_sizes_and_presence() {
        for (n, codec, len) in [
            (1, LeafCodec::Uniform, 4),
            (2, LeafCodec::Binary, 72),
            (3, LeafCodec::Palette2, 136),
            (4, LeafCodec::Palette2, 136),
            (5, LeafCodec::Palette4, 268),
            (16, LeafCodec::Palette4, 276),
            (17, LeafCodec::Raw8, 516),
            (256, LeafCodec::Raw8, 516),
        ] {
            let dense = patterned(n);
            let leaf = CompressedLeaf::encode(&dense);
            assert_eq!(leaf.codec(), codec);
            assert_eq!(leaf.encoded_len(), len);
            verify(&dense);
        }
        let dense = std::array::from_fn(|i| (i % 2 + 5) as u8);
        assert_eq!(
            CompressedLeaf::encode(&dense).presence_mask(),
            [u64::MAX; 8]
        );
        verify(&dense);
        for material in 0..=u8::MAX {
            let leaf = CompressedLeaf::encode(&[material; LEAF_CELL_COUNT]);
            assert_eq!(leaf.uniform_material(), Some(material));
            verify(&[material; LEAF_CELL_COUNT]);
        }
    }

    #[test]
    fn sparse_threshold_and_golden_bytes() {
        let mut dense = [7; LEAF_CELL_COUNT];
        dense[511] = 0;
        dense[3] = 255;
        let leaf = CompressedLeaf::encode(&dense);
        assert_eq!(leaf.codec(), LeafCodec::Sparse);
        assert_eq!(
            leaf.as_bytes(),
            &[1, 5, 2, 0, 7, 0, 0, 0, 3, 0, 255, 0, 255, 1, 0, 0]
        );
        verify(&dense);
        for n in 1..=17 {
            let mut dense = [7; LEAF_CELL_COUNT];
            dense[..n].fill(0);
            let leaf = CompressedLeaf::encode(&dense);
            assert_eq!(
                leaf.codec(),
                if n < 16 {
                    LeafCodec::Sparse
                } else {
                    LeafCodec::Binary
                }
            );
            verify(&dense);
        }
        let binary = CompressedLeaf::encode(&patterned(2));
        assert_eq!(&binary.as_bytes()[..8], &[1, 1, 2, 0, 0, 1, 0, 0]);
        assert!(binary.as_bytes()[8..].iter().all(|&x| x == 0xaa));
        let palette = CompressedLeaf::encode(&patterned(4));
        assert_eq!(palette.as_bytes()[8], 0xe4);
    }

    fn next(state: &mut u32) -> u32 {
        *state ^= *state << 13;
        *state ^= *state >> 17;
        *state ^= *state << 5;
        *state
    }

    #[test]
    fn randomized_differential_roundtrip() {
        let mut seed = 0x9e37_79b9;
        for case in 0..2048 {
            let palette_size = 1 + case % 256;
            let mut dense = [0; LEAF_CELL_COUNT];
            for material in &mut dense {
                let value = next(&mut seed);
                *material = if case % 3 == 0 && value % 100 < 95 {
                    31
                } else {
                    (value as usize % palette_size) as u8
                };
            }
            verify(&dense);
        }
    }

    #[test]
    fn edits_are_exact_canonical_and_immutable() {
        let mut dense = [9; LEAF_CELL_COUNT];
        let original = CompressedLeaf::encode(&dense);
        let mut leaf = original.clone();
        let mut seed = 0xa51f_42d9;
        for _ in 0..4096 {
            let index = next(&mut seed) as usize % LEAF_CELL_COUNT;
            let material = next(&mut seed) as u8;
            leaf = leaf.with_edit(index, material).unwrap();
            dense[index] = material;
            assert_eq!(leaf.decode(), dense);
            assert_eq!(leaf, CompressedLeaf::encode(&dense));
        }
        assert_eq!(original.uniform_material(), Some(9));
        assert_eq!(leaf.with_edit(LEAF_CELL_COUNT, 1), Err(LeafError::Index));
        for i in 0..LEAF_CELL_COUNT {
            leaf = leaf.with_edit(i, 9).unwrap();
        }
        assert_eq!(leaf, original);
    }

    #[test]
    fn malformed_and_noncanonical_records() {
        assert_eq!(CompressedLeaf::from_bytes(&[]), Err(LeafError::Length));
        assert_eq!(
            CompressedLeaf::from_bytes(&[2, 0, 0, 0]),
            Err(LeafError::Version)
        );
        assert_eq!(
            CompressedLeaf::from_bytes(&[1, 255, 0, 0]),
            Err(LeafError::UnknownCodec)
        );
        assert_eq!(
            CompressedLeaf::from_bytes(&[1, 0, 0, 1]),
            Err(LeafError::InvalidField)
        );
        let mut raw = header(LeafCodec::Raw8, 0, RAW_BYTES);
        raw[HEADER..].fill(7);
        assert_eq!(
            CompressedLeaf::from_bytes(&raw),
            Err(LeafError::NonCanonical)
        );
        let binary = CompressedLeaf::encode(&patterned(2));
        let mut bytes = binary.as_bytes().to_vec();
        bytes[6] = 1;
        assert_eq!(
            CompressedLeaf::from_bytes(&bytes),
            Err(LeafError::InvalidField)
        );
        let mut bytes = CompressedLeaf::encode(&patterned(3)).as_bytes().to_vec();
        bytes[8] |= 3;
        assert_eq!(
            CompressedLeaf::from_bytes(&bytes),
            Err(LeafError::InvalidField)
        );
        let mut dense = [7; LEAF_CELL_COUNT];
        dense[3] = 8;
        dense[9] = 0;
        let mut bytes = CompressedLeaf::encode(&dense).as_bytes().to_vec();
        bytes[12] = 3;
        assert_eq!(
            CompressedLeaf::from_bytes(&bytes),
            Err(LeafError::InvalidField)
        );
        bytes[12] = 0;
        bytes[13] = 2;
        assert_eq!(
            CompressedLeaf::from_bytes(&bytes),
            Err(LeafError::InvalidField)
        );
    }

    #[test]
    fn bounded_parser_random_bytes_and_truncations() {
        let mut seed = 0x15b4_0a21;
        for len in 0..=RAW_BYTES + 8 {
            let bytes: Vec<u8> = (0..len).map(|_| next(&mut seed) as u8).collect();
            if let Ok(leaf) = CompressedLeaf::from_bytes(&bytes) {
                assert_eq!(leaf.as_bytes(), bytes);
            }
        }
        for n in [1, 2, 3, 4, 5, 16, 17, 256] {
            let leaf = CompressedLeaf::encode(&patterned(n));
            for end in 0..leaf.encoded_len() {
                assert!(CompressedLeaf::from_bytes(&leaf.as_bytes()[..end]).is_err());
            }
        }
    }
}
