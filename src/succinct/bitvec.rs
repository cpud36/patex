use std::{fmt, mem, slice, str::FromStr};

use crate::succinct::broadword;

use super::block_cap;

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct BitVec {
    limbs: Vec<Limb>,
    /// Length in bits
    len: usize,
}

impl Default for BitVec {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for BitVec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[")?;
        for (idx, b) in self.iter().enumerate() {
            if idx > 0 && idx.is_multiple_of(8) {
                write!(f, "_")?;
            }
            write!(f, "{b}")?;
        }
        write!(f, "]")?;
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct BitVecParseError;

impl FromStr for BitVec {
    type Err = BitVecParseError;

    fn from_str(mut s: &str) -> Result<Self, Self::Err> {
        if let Some(rest) = s.strip_prefix('[') {
            s = rest;
        }
        if let Some(rest) = s.strip_suffix(']') {
            s = rest;
        }

        let mut acc = BitVec::with_capacity(s.len());
        for ch in s.chars() {
            match ch {
                '0' => acc.push(0),
                '1' => acc.push(1),
                ' ' | '_' => continue,
                _ => return Err(BitVecParseError),
            }
        }
        Ok(acc)
    }
}

impl BitVec {
    /// Creates a new empty bit vector
    pub(crate) fn new() -> BitVec {
        BitVec {
            limbs: Vec::new(),
            len: 0,
        }
    }

    /// Creates an empty bit vector with the given capacity in bits.
    pub(crate) fn with_capacity(capacity: usize) -> BitVec {
        let limb_cap = block_cap(capacity, Limb::SIZE);
        BitVec {
            limbs: Vec::with_capacity(limb_cap),
            len: 0,
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns length in bits
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    pub(crate) fn get(&self, index: usize) -> Option<u8> {
        if index >= self.len() {
            return None;
        }
        let limb = index / Limb::SIZE;
        Some(self.limbs[limb].get(index % Limb::SIZE))
    }

    pub(crate) fn is1(&self, index: usize) -> bool {
        self.get(index) == Some(1)
    }

    pub(crate) fn push(&mut self, bit: u8) {
        debug_assert!(bit <= 1, "push allows only passing 0 and 1");
        if self.len.is_multiple_of(Limb::SIZE) {
            self.limbs.push(Limb(0));
        }
        let limb = self.len / Limb::SIZE;
        self.limbs[limb].push(self.len % Limb::SIZE, bit);
        self.len += 1;
    }

    pub(crate) fn rank1(&self, range: std::ops::Range<usize>) -> usize {
        assert!(range.start.is_multiple_of(Limb::SIZE), "rank1({range:?})");
        assert!(range.start <= range.end);
        assert!(range.end <= self.len());
        let limb_start = range.start / Limb::SIZE;
        let limb_end = range.end / Limb::SIZE;

        let mut rank = 0;
        for limb in &self.limbs[limb_start..limb_end] {
            rank += limb.count1();
        }
        rank += self
            .limbs
            .get(limb_end)
            .copied()
            .unwrap_or_default()
            .rank1(range.end % Limb::SIZE);

        rank
    }

    pub(crate) fn select1(&self, base_index: usize, mut rank: usize) -> usize {
        assert!(base_index.is_multiple_of(Limb::SIZE));
        let base_limb = base_index / Limb::SIZE;

        let mut index = base_index;
        let last_limb = self.len.saturating_sub(1) / Limb::SIZE;
        for limb in self.limbs[base_limb..last_limb].iter() {
            if limb.count1() <= rank {
                rank -= limb.count1();
                index += Limb::SIZE;
            } else {
                return index + limb.select1(rank);
            }
        }
        if let Some(last) = self.limbs.get(last_limb)
            && rank < last.count1()
        {
            return index + last.select1(rank);
        }
        self.len
    }

    /// Splits the bitvec in chunks of the given size in bits.
    ///
    /// Size must be a multiple of Limb::SIZE.
    pub(crate) fn chunks_exact(&self, chunk_size: usize) -> slice::ChunksExact<'_, Limb> {
        assert!(chunk_size.is_multiple_of(Limb::SIZE));
        let limb_chunk_size = chunk_size / Limb::SIZE;
        self.limbs.chunks_exact(limb_chunk_size)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = u8> {
        let mut limbs = self.limbs.iter();
        let mut next_limb = move || limbs.next().map_or(0, |it| it.0);
        let mut idx = 0;
        let mut len = self.len;
        let mut cur = next_limb();
        std::iter::from_fn(move || {
            if idx == len {
                return None;
            }
            if idx == Limb::SIZE {
                cur = next_limb();
                len -= idx;
                idx = 0;
            }
            let bit = cur & 1;
            cur >>= 1;
            idx += 1;
            Some(bit as u8)
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
#[repr(transparent)]
pub(crate) struct Limb(LimbBase);

impl fmt::Debug for Limb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for b in self.0.to_le_bytes() {
            write!(f, "{:02X}", b)?;
        }
        Ok(())
    }
}
type LimbBase = u64;

impl Limb {
    pub(crate) const SIZE: usize = mem::size_of::<Self>() * 8;

    pub(crate) fn push(&mut self, idx: usize, bit: u8) {
        self.0 |= (bit as LimbBase) << idx;
    }

    pub(crate) fn get(&self, bit: usize) -> u8 {
        let is_set = self.0 & (1 << bit) != 0;
        is_set as u8
    }

    pub(crate) fn count1(&self) -> usize {
        self.0.count_ones() as usize
    }

    pub(crate) fn rank1(&self, bit: usize) -> usize {
        let mask = (1 << bit) - 1;
        (self.0 & mask).count_ones() as usize
    }

    pub(crate) fn select1(&self, rank: usize) -> usize {
        debug_assert!(rank < self.count1());
        broadword::select1(self.0, rank)
    }
}
