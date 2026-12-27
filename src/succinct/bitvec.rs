use std::{fmt, mem, ops::Range, slice, str::FromStr};

use crate::succinct::broadword;

use super::{block_cap, testcase};

#[derive(Clone, PartialEq, Eq)]
pub struct BitVec {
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
pub struct BitVecParseError;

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
    pub fn new() -> BitVec {
        BitVec {
            limbs: Vec::new(),
            len: 0,
        }
    }

    /// Creates an empty bit vector with the given capacity in bits.
    pub fn with_capacity(capacity: usize) -> BitVec {
        let limb_cap = block_cap(capacity, Limb::SIZE);
        BitVec {
            limbs: Vec::with_capacity(limb_cap),
            len: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns length in bits
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn get(&self, index: usize) -> Option<u8> {
        if index >= self.len() {
            return None;
        }
        let limb = index / Limb::SIZE;
        Some(self.limbs[limb].get(index % Limb::SIZE))
    }

    pub fn is1(&self, index: usize) -> bool {
        self.get(index) == Some(1)
    }

    pub fn is0(&self, index: usize) -> bool {
        self.get(index) == Some(0)
    }

    /// Pushes a single bit to the vec.
    ///
    /// Bit must be 0 or 1.
    pub fn push(&mut self, bit: u8) {
        debug_assert!(bit <= 1, "push allows only passing 0 and 1");
        if self.len.is_multiple_of(Limb::SIZE) {
            self.limbs.push(Limb(0));
        }
        let limb = self.len / Limb::SIZE;
        self.limbs[limb].push(self.len % Limb::SIZE, bit);
        self.len += 1;
    }

    /// Pushes nbits lower bits from a word in little endian order.
    pub fn push_bits(&mut self, word: u64, nbits: usize) {
        debug_assert!(nbits > 0 && nbits <= 64, "invalid nbits={nbits}");
        debug_assert!(
            word.unbounded_shr(nbits as u32) == 0,
            "word contains bits outside of nbits={nbits}: {word:#x}"
        );
        if self.len.is_multiple_of(Limb::SIZE) {
            self.limbs.push(Limb(0));
        }
        let limb = self.len / Limb::SIZE;
        let idx = self.len % Limb::SIZE;
        let bitcap = Limb::SIZE - idx;
        if nbits <= bitcap {
            self.limbs[limb].push_bits(idx, word);
        } else {
            self.limbs[limb].push_bits(idx, word);
            self.limbs.push(Limb(0));
            self.limbs[limb + 1].push_bits(0, word >> bitcap);
        }
        self.len += nbits;
    }

    pub fn rank1(&self, range: Range<usize>) -> usize {
        assert!(range.start.is_multiple_of(Limb::SIZE), "rank1({range:?})");
        assert!(range.start <= range.end);
        assert!(range.end <= self.len());
        let limb_start = range.start / Limb::SIZE;
        let limb_end = range.end / Limb::SIZE;

        testcase!(limb_start == limb_end);
        testcase!(limb_start + 1 == limb_end);
        testcase!(limb_start + 2 == limb_end);
        testcase!(limb_start + 3 == limb_end);
        testcase!(limb_start == 0);
        testcase!(limb_end + 1 == self.len());
        testcase!(range.end.is_multiple_of(Limb::SIZE));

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

    pub fn select1(&self, base_index: usize, mut rank: usize) -> usize {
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
        testcase!(base_limb == last_limb);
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

    /// Iterates over limbs in this bitvec
    pub(crate) fn limbs_indices(&self) -> impl Iterator<Item = (usize, Limb)> {
        self.limbs
            .iter()
            .copied()
            .enumerate()
            .map(|(idx, limb)| (idx * Limb::SIZE, limb))
    }

    pub(crate) fn iter(&self) -> BitIter<'_> {
        BitIter::new(&self.limbs, 0..self.len)
    }

    pub(crate) fn iter_enumerated(&self, range: Range<usize>) -> BitIterEnumerated<'_> {
        debug_assert!(
            range.start <= range.end && range.end <= self.len,
            "range={range:?} exceeds len"
        );
        BitIterEnumerated::new(&self.limbs, range)
    }
}

/// Iterates over the bits of a [`BitVec`].
#[derive(Clone)]
pub(crate) struct BitIter<'a> {
    iter: BitIterEnumerated<'a>,
}

/// Iterates over the bits of a [`BitVec`].
#[derive(Clone)]
pub(crate) struct BitIterEnumerated<'a> {
    limbs: &'a [Limb],
    /// Bits to be yielded
    range: Range<usize>,
}

impl<'a> BitIter<'a> {
    fn new(limbs: &'a [Limb], range: Range<usize>) -> Self {
        Self {
            iter: BitIterEnumerated::new(limbs, range),
        }
    }
}

impl<'a> Iterator for BitIter<'a> {
    type Item = u8;

    fn next(&mut self) -> Option<Self::Item> {
        self.iter.next().map(|it| it.1)
    }

    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        self.iter.nth(n).map(|it| it.1)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len(), Some(self.len()))
    }
}

impl ExactSizeIterator for BitIter<'_> {
    fn len(&self) -> usize {
        self.iter.len()
    }
}

impl DoubleEndedIterator for BitIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.iter.next_back().map(|it| it.1)
    }
}

impl<'a> BitIterEnumerated<'a> {
    fn new(limbs: &'a [Limb], range: Range<usize>) -> Self {
        Self { limbs, range }
    }

    fn bit(&self, idx: usize) -> u8 {
        self.limbs[idx / Limb::SIZE].get(idx % Limb::SIZE)
    }
}

impl<'a> Iterator for BitIterEnumerated<'a> {
    type Item = (usize, u8);

    fn next(&mut self) -> Option<Self::Item> {
        let idx = self.range.next()?;
        Some((idx, self.bit(idx)))
    }

    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        let idx = self.range.nth(n)?;
        Some((idx, self.bit(idx)))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len(), Some(self.len()))
    }
}

impl ExactSizeIterator for BitIterEnumerated<'_> {
    fn len(&self) -> usize {
        self.range.len()
    }
}

impl DoubleEndedIterator for BitIterEnumerated<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let idx = self.range.next_back()?;
        Some((idx, self.bit(idx)))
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

    /// Pushes many bits to the limb (see [`BitVec::push_bits`]).
    ///
    /// Caveats:
    /// 1. Expects the caller to track the number of bits pushed.
    /// 2. Bits outside of [`Self::SIZE`] are silently dropped.
    pub(crate) fn push_bits(&mut self, idx: usize, word: u64) {
        self.0 |= (word as LimbBase) << idx;
    }

    pub(crate) fn get(&self, bit: usize) -> u8 {
        let is_set = self.0 & (1 << bit) != 0;
        is_set as u8
    }

    pub(crate) fn count1(&self) -> usize {
        self.0.count_ones() as usize
    }

    pub(crate) fn rank1(&self, bit: usize) -> usize {
        testcase!(bit == 0);
        testcase!(bit == Limb::SIZE - 1);
        let mask = (1 << bit) - 1;
        (self.0 & mask).count_ones() as usize
    }

    pub(crate) fn select1(&self, rank: usize) -> usize {
        debug_assert!(rank < self.count1());
        testcase!(rank == 0);
        testcase!(rank == self.count1() - 1);
        broadword::select1(self.0, rank)
    }
}

#[cfg(feature = "arbitrary")]
mod arbitrary_impls {
    use std::ops::RangeInclusive;

    use arbitrary::Arbitrary;

    use super::*;

    impl<'a> Arbitrary<'a> for BitVec {
        fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
            let distr: Distribution = u.arbitrary()?;
            distr.bitvec(u)
        }
    }

    struct Distribution {
        /// List of (word, nbits)
        words: WeightedIndex<(u64, u8)>,
        /// it/255, 0 means no skips
        skip_prob: u32,
        /// it/255
        skip_zeros: u32,
        /// range of skip lengths
        skip_len: RangeInclusive<u32>,
    }

    impl Distribution {
        fn bitvec(&self, u: &mut arbitrary::Unstructured) -> arbitrary::Result<BitVec> {
            let len = self.len(u)?;
            let mut bits = BitVec::with_capacity(len);
            while bits.len() < len {
                let left = len - bits.len();
                if self.skip_prob > 0 && u.ratio(self.skip_prob, 255)? {
                    let zeros = u.ratio(self.skip_zeros, 255)?;
                    let len = std::cmp::min(u.int_in_range(self.skip_len.clone())? as usize, left);
                    let word = if zeros { 0 } else { (1 << len) - 1 };
                    bits.push_bits(word, len);
                }
                let left = len - bits.len();
                if left == 0 {
                    break;
                }

                let (word, nbits) = self.word(u)?;
                if nbits < left {
                    bits.push_bits(word, nbits);
                } else {
                    let mask = (1 << left) - 1;
                    bits.push_bits(word & mask, left);
                }
            }
            assert!(bits.len() == len);

            Ok(bits)
        }

        fn len(&self, u: &mut arbitrary::Unstructured) -> arbitrary::Result<usize> {
            // we would like to see interesting lengths, that actually exercise
            // our data structures.
            // So while usually we generate just random len,
            // sometimes we generate a specific interesting example
            if u.ratio(3, 10)? {
                // Generating interesting len.
                // For this we need length to be based on limb size, block size, super-block size
                // To simplify things, we just generate length based on a power of two.
                //
                // Then, we make little adjustments: e.g. offset by a little, *3/2, etc.
                let pow = u.int_in_range(0..=15)?;
                let mut len = 1usize << pow;
                if u.ratio(1, 6)? {
                    len = len / 2;
                }
                // adjust by a relatively large amount
                if pow > 5 && u.ratio(2, 8)? {
                    let delta = 1usize << u.int_in_range(2..=8)?;
                    if u.ratio(1, 2)? {
                        len += delta;
                    } else {
                        len = len.saturating_sub(delta);
                    }
                }
                // tiny adjustment
                if u.ratio(3, 8)? {
                    let delta = u.int_in_range(-16..=16)?;
                    len = len.saturating_sub_signed(delta);
                }
                Ok(len)
            } else {
                u.arbitrary_len::<u8>()
            }
        }

        fn word(&self, u: &mut arbitrary::Unstructured) -> arbitrary::Result<(u64, usize)> {
            let (word, nbits) = *self.words.choose(u)?;
            Ok((word, nbits as usize))
        }
    }

    impl<'a> Arbitrary<'a> for Distribution {
        fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
            let nwords = u.int_in_range(1..=20)?;
            let mut words = WeightedIndex::with_capacity(nwords);
            for _ in 0..nwords {
                let nbits = u.int_in_range(1..=32)?;
                let word_max = (1 << nbits) - 1;
                let word = u.int_in_range(0..=word_max)?;
                words.push((word, nbits), u.int_in_range(1..=50)?);
            }

            let skip_prob = u.int_in_range(0..=240)?;
            let skip_zeros = if skip_prob == 0 {
                0
            } else {
                u.int_in_range(1..=254)?
            };
            let skip_len = 1..=32;
            Ok(Distribution {
                words,
                skip_prob,
                skip_zeros,
                skip_len,
            })
        }
    }

    struct WeightedIndex<T> {
        items: Vec<(T, u32)>,
    }

    impl<T> WeightedIndex<T> {
        #[expect(unused)]
        fn new() -> Self {
            Self { items: Vec::new() }
        }

        fn with_capacity(capacity: usize) -> Self {
            Self {
                items: Vec::with_capacity(capacity),
            }
        }

        fn choose(&self, u: &mut arbitrary::Unstructured) -> arbitrary::Result<&T> {
            let weight = u.int_in_range(0..=self.total() - 1)?;
            let idx = match self.items.binary_search_by_key(&weight, |it| it.1) {
                Ok(idx) => idx + 1,
                Err(idx) => idx,
            };
            Ok(&self.items[idx].0)
        }

        fn push(&mut self, item: T, weight: u32) {
            self.items.push((item, self.total() + weight));
        }

        fn total(&self) -> u32 {
            self.items.last().map_or(0, |it| it.1)
        }
    }
}
