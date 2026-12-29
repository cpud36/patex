use std::{
    fmt, mem,
    ops::{ControlFlow, Range, RangeBounds},
    str::FromStr,
};

use fearless_simd::{Simd, SimdBase};

use crate::{align_down, broadword, div_ceil, normalize_range};

use super::{block_cap, testcase};

#[derive(Clone, Copy)]
pub struct BitSlice<'a> {
    skip: usize,
    limbs: &'a [Limb],
    len: usize,
}

#[derive(Clone, Copy)]
pub struct AlignedBitSlice<'a> {
    limbs: &'a [Limb],
    len: usize,
}

#[derive(Clone, Copy)]
pub struct ExactBitSlice<'a> {
    limbs: &'a [Limb],
}

impl<'a> From<AlignedBitSlice<'a>> for BitSlice<'a> {
    fn from(value: AlignedBitSlice<'a>) -> Self {
        BitSlice {
            skip: 0,
            limbs: value.limbs,
            len: value.len,
        }
    }
}

impl<'a> From<ExactBitSlice<'a>> for AlignedBitSlice<'a> {
    fn from(value: ExactBitSlice<'a>) -> Self {
        AlignedBitSlice {
            limbs: value.limbs,
            len: value.len(),
        }
    }
}

impl<'a> From<ExactBitSlice<'a>> for BitSlice<'a> {
    fn from(value: ExactBitSlice<'a>) -> Self {
        AlignedBitSlice::from(value).into()
    }
}

impl fmt::Debug for AlignedBitSlice<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&BitSlice::from(*self), f)
    }
}

impl fmt::Debug for ExactBitSlice<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&BitSlice::from(*self), f)
    }
}

impl fmt::Debug for BitSlice<'_> {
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

impl<'a> AlignedBitSlice<'a> {
    fn new(limbs: &'a [Limb], len: usize) -> Self {
        assert!(len <= limbs.len() * Limb::SIZE);
        AlignedBitSlice { limbs, len }
    }

    fn new_whole(limbs: &'a [Limb]) -> Self {
        AlignedBitSlice {
            limbs,
            len: limbs.len() * Limb::SIZE,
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

    pub fn slice(self, range: impl RangeBounds<usize>) -> BitSlice<'a> {
        BitSlice::from(self).slice(range)
    }

    fn aligned_slice(self, range: impl RangeBounds<usize>) -> AlignedBitSlice<'a> {
        let range = normalize_range(range, 0..self.len());
        assert!(range.start.is_multiple_of(Limb::SIZE));

        AlignedBitSlice {
            limbs: &self.limbs[range.start / Limb::SIZE..div_ceil(range.end, Limb::SIZE)],
            len: range.end - range.start,
        }
    }

    pub(crate) fn count1(&self) -> usize {
        self.limbs.iter().map(|it| it.count1()).sum()
    }

    pub(crate) fn rank1(&self, range: Range<usize>) -> usize {
        assert!(range.start.is_multiple_of(Limb::SIZE), "rank1({range:?})");
        assert!(range.start <= range.end);
        assert!(range.end <= self.len());

        // technically we can switch to these generic versions
        // I am a bit worried about perf-impact of those, though
        // So I'll leave them disabled for the time being.
        if false {
            return rank1(self.aligned_slice(range));
        }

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

    pub(crate) fn select1(&self, base_index: usize, mut rank: usize) -> usize {
        assert!(base_index.is_multiple_of(Limb::SIZE));
        // see comment in rank1 above for details why it is disabled
        if false {
            return base_index + select1(self.aligned_slice(base_index..), rank);
        }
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
    pub(crate) fn chunks_exact(&self, chunk_size: usize) -> BitChunksExact<'a> {
        assert!(chunk_size.is_multiple_of(Limb::SIZE));
        BitChunksExact::new(self.limbs, self.len, chunk_size)
    }

    #[track_caller]
    pub(crate) fn chunks(&self, chunk_size: usize) -> BitChunks<'a> {
        BitChunks::new(self.limbs, self.len, chunk_size)
    }

    /// Iterates over limbs in this bitvec
    pub(crate) fn limbs_indices(&self) -> impl Iterator<Item = (usize, Limb)> + 'a + use<'a> {
        self.limbs
            .iter()
            .copied()
            .enumerate()
            .map(|(idx, limb)| (idx * Limb::SIZE, limb))
    }

    pub fn iter(&self) -> BitIter<'a> {
        BitIter::new(&self.limbs, 0..self.len)
    }
}

impl<'a> ExactBitSlice<'a> {
    fn new(limbs: &'a [Limb]) -> Self {
        ExactBitSlice { limbs }
    }

    #[expect(unused)]
    pub(crate) fn is_empty(&self) -> bool {
        self.limbs.is_empty()
    }

    /// Returns length in bits
    pub(crate) fn len(&self) -> usize {
        self.limbs.len() * Limb::SIZE
    }

    pub(crate) fn count1(&self) -> usize {
        self.limbs.iter().map(|it| it.count1()).sum()
    }
}

impl<'a> BitSlice<'a> {
    #[expect(unused)]
    fn new(limbs: &'a [Limb], len: usize) -> Self {
        AlignedBitSlice::new(limbs, len).into()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Returns length in bits
    pub fn len(&self) -> usize {
        self.len - self.skip
    }

    pub fn get(&self, mut index: usize) -> Option<u8> {
        if index >= self.len() {
            return None;
        }
        index += self.skip;
        let limb = index / Limb::SIZE;
        Some(self.limbs[limb].get(index % Limb::SIZE))
    }

    pub fn is1(&self, index: usize) -> bool {
        self.get(index) == Some(1)
    }

    pub fn is0(&self, index: usize) -> bool {
        self.get(index) == Some(0)
    }

    pub fn slice(mut self, range: impl RangeBounds<usize>) -> BitSlice<'a> {
        let range = normalize_range(range, 0..self.len());
        self.len = range.end;
        self.limbs = &self.limbs[..div_ceil(range.end, Limb::SIZE)];

        self.skip += range.start;
        let drop_limbs = self.skip / Limb::SIZE;
        let drop_bits = align_down(self.skip, Limb::SIZE);
        self.skip -= drop_bits;
        self.limbs = &self.limbs[drop_limbs..];
        self.len -= drop_bits;

        self
    }

    pub fn iter(&self) -> BitIter<'a> {
        BitIter::new(&self.limbs, self.skip..self.len)
    }
}

#[derive(Clone, Copy)]
pub struct WordBitSlice {
    limb: Limb,
    len: usize,
}

impl WordBitSlice {
    pub fn new(word: u64, nbits: usize) -> WordBitSlice {
        debug_assert!(nbits > 0 && nbits <= Limb::SIZE, "invalid nbits={nbits}");
        debug_assert!(
            word.unbounded_shr(nbits as u32) == 0,
            "word contains bits outside of nbits={nbits}: {word:#x}"
        );
        WordBitSlice {
            limb: Limb(word as LimbBase),
            len: nbits,
        }
    }

    fn from_limb(limb: Limb, nbits: usize) -> WordBitSlice {
        WordBitSlice {
            limb: limb.take(nbits),
            len: nbits,
        }
    }

    #[expect(unused)]
    fn is_empty(&self) -> bool {
        self.len != 0
    }

    fn len(&self) -> usize {
        self.len
    }

    fn skip(self, skip: usize) -> WordBitSlice {
        WordBitSlice {
            limb: self.limb.skip(skip),
            len: self.len.saturating_sub(skip),
        }
    }
}

impl BitsSequence for WordBitSlice {
    fn try_for_each<T>(&self, mut f: impl FnMut(BitChunk) -> ControlFlow<T>) -> ControlFlow<T> {
        f(BitChunk::Word(*self))
    }
}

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

    pub fn as_slice(&self) -> AlignedBitSlice<'_> {
        AlignedBitSlice::new(&self.limbs, self.len)
    }

    pub fn slice(&self, range: impl RangeBounds<usize>) -> BitSlice<'_> {
        self.as_slice().slice(range)
    }

    pub fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }

    /// Returns length in bits
    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    pub fn get(&self, index: usize) -> Option<u8> {
        self.as_slice().get(index)
    }

    pub fn is1(&self, index: usize) -> bool {
        self.as_slice().is1(index)
    }

    pub fn is0(&self, index: usize) -> bool {
        self.as_slice().is0(index)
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
        self.extend(WordBitSlice::new(word, nbits));
    }

    pub fn extend(&mut self, iter: impl BitsSequence) {
        iter.for_each(|chunk| match chunk {
            BitChunk::Word(word) => {
                if self.len.is_multiple_of(Limb::SIZE) {
                    self.limbs.push(word.limb);
                } else {
                    let limb = self.len / Limb::SIZE;
                    let idx = self.len % Limb::SIZE;
                    if let Some(rest) = self.limbs[limb].push_word(idx, word) {
                        self.limbs.push(rest.limb);
                    }
                }
                self.len += word.len();
            }
            BitChunk::Chunk(chunk) => {
                if self.len.is_multiple_of(Limb::SIZE) {
                    self.limbs.extend_from_slice(chunk.limbs);
                } else {
                    self.limbs.reserve(chunk.limbs.len());

                    let idx = self.len % Limb::SIZE;
                    let skip = Limb::SIZE - idx;
                    for &limb in chunk.limbs {
                        let slot = self.limbs.last_mut().unwrap();
                        slot.push_limb(idx, limb);
                        self.limbs.push(limb.skip(skip));
                    }
                }
                self.len += chunk.len();
            }
        });
    }

    pub fn iter(&self) -> BitIter<'_> {
        self.as_slice().iter()
    }
}

/// Iterates over the bits of a [`BitSlice`].
#[derive(Clone)]
pub struct BitIter<'a> {
    limbs: &'a [Limb],
    /// Bits to be yielded
    range: Range<usize>,
}

impl<'a> BitIter<'a> {
    fn new(limbs: &'a [Limb], range: Range<usize>) -> Self {
        Self { limbs, range }
    }

    fn bit(&self, idx: usize) -> u8 {
        self.limbs[idx / Limb::SIZE].get(idx % Limb::SIZE)
    }

    pub(crate) fn next_chunk<S: Simd, T: SimdBase<S, Element = u8>>(
        &mut self,
        simd: S,
    ) -> Option<T> {
        let bits = T::LEN * 8;
        assert!(bits.is_multiple_of(mem::size_of::<Limb>()));

        if self.range.start + bits > self.range.end {
            return None;
        }
        assert!(
            self.range.start.is_multiple_of(8),
            "range {:?} bits={bits}",
            self.range
        );
        assert!(
            self.range.start.is_multiple_of(bits),
            "range {:?} bits={bits}",
            self.range
        );

        let start = self.range.start / Limb::SIZE;
        self.range.start += bits;

        let chunk = unsafe {
            let ptr = self.limbs[start..].as_ptr().cast::<u8>();
            let data = std::slice::from_raw_parts(ptr, T::LEN);
            T::from_slice(simd, data)
        };
        if cfg!(target_endian = "big") {
            todo!()
        }
        Some(chunk)
    }
}

impl<'a> Iterator for BitIter<'a> {
    type Item = u8;

    fn next(&mut self) -> Option<Self::Item> {
        let idx = self.range.next()?;
        Some(self.bit(idx))
    }

    fn nth(&mut self, n: usize) -> Option<Self::Item> {
        let idx = self.range.nth(n)?;
        Some(self.bit(idx))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len(), Some(self.len()))
    }
}

impl ExactSizeIterator for BitIter<'_> {
    fn len(&self) -> usize {
        self.range.len()
    }
}

impl DoubleEndedIterator for BitIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let idx = self.range.next_back()?;
        Some(self.bit(idx))
    }
}

#[derive(Clone)]
pub(crate) struct BitChunks<'a> {
    limbs: &'a [Limb],
    trailing_len: usize,
    /// In limbs
    chunk_size: usize,
}

impl<'a> BitChunks<'a> {
    #[track_caller]
    fn new(limbs: &'a [Limb], len: usize, chunk_size: usize) -> Self {
        assert!(
            chunk_size.is_multiple_of(Limb::SIZE),
            "invalid chunk size: {chunk_size} not a multiple of {}",
            Limb::SIZE
        );
        Self {
            limbs,
            trailing_len: len % Limb::SIZE,
            chunk_size: chunk_size / Limb::SIZE,
        }
    }
}

impl<'a> Iterator for BitChunks<'a> {
    type Item = AlignedBitSlice<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.limbs.len() < self.chunk_size {
            return if !self.limbs.is_empty() {
                let chunk = AlignedBitSlice::new(self.limbs, self.trailing_len);
                self.limbs = &[];
                Some(chunk)
            } else {
                None
            };
        }
        let (chunk, rest) = self.limbs.split_at(self.chunk_size);
        self.limbs = rest;
        Some(AlignedBitSlice::new_whole(chunk))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = div_ceil(self.limbs.len(), self.chunk_size);
        (len, Some(len))
    }
}

impl<'a> ExactSizeIterator for BitChunks<'a> {}

#[derive(Clone)]
pub(crate) struct BitChunksExact<'a> {
    limbs: &'a [Limb],
    rem: AlignedBitSlice<'a>,
    /// In limbs
    chunk_size: usize,
}

impl<'a> BitChunksExact<'a> {
    fn new(limbs: &'a [Limb], len: usize, chunk_size: usize) -> Self {
        assert!(chunk_size.is_multiple_of(Limb::SIZE));
        let whole_chunks = align_down(len, chunk_size) / Limb::SIZE;
        let (limbs, rem) = limbs.split_at(whole_chunks);
        let rem = AlignedBitSlice::new(rem, len % chunk_size);
        Self {
            limbs,
            rem,
            chunk_size: chunk_size / Limb::SIZE,
        }
    }

    pub(crate) fn remainder(&self) -> Option<AlignedBitSlice<'a>> {
        if !self.rem.is_empty() {
            Some(self.rem)
        } else {
            None
        }
    }
}

impl<'a> Iterator for BitChunksExact<'a> {
    type Item = ExactBitSlice<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.limbs.is_empty() {
            return None;
        }
        let (chunk, rest) = self.limbs.split_at(self.chunk_size);
        self.limbs = rest;
        Some(ExactBitSlice::new(chunk))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.limbs.len() / self.chunk_size;
        (len, Some(len))
    }
}

impl<'a> ExactSizeIterator for BitChunksExact<'a> {}

#[derive(Clone, Copy)]
pub enum BitChunk<'a> {
    Word(WordBitSlice),
    Chunk(ExactBitSlice<'a>),
}
pub trait BitsSequence {
    fn for_each(&self, mut f: impl FnMut(BitChunk)) {
        let _ = self.try_for_each(move |chunk| {
            f(chunk);
            ControlFlow::<()>::Continue(())
        });
    }
    fn try_for_each<T>(&self, f: impl FnMut(BitChunk) -> ControlFlow<T>) -> ControlFlow<T>;
}

impl<B: BitsSequence> BitsSequence for &'_ B {
    fn try_for_each<T>(&self, f: impl FnMut(BitChunk) -> ControlFlow<T>) -> ControlFlow<T> {
        B::try_for_each(self, f)
    }
}

impl BitsSequence for ExactBitSlice<'_> {
    fn try_for_each<T>(&self, mut f: impl FnMut(BitChunk) -> ControlFlow<T>) -> ControlFlow<T> {
        f(BitChunk::Chunk(*self))
    }
}

impl BitsSequence for AlignedBitSlice<'_> {
    fn try_for_each<T>(&self, mut f: impl FnMut(BitChunk) -> ControlFlow<T>) -> ControlFlow<T> {
        let mut limbs = self.limbs;
        let last_len = self.len % Limb::SIZE;
        let last = if last_len > 0 {
            let (&last, rest) = limbs.split_last().unwrap();
            limbs = rest;
            Some(BitChunk::Word(WordBitSlice::from_limb(last, last_len)))
        } else {
            None
        };
        f(BitChunk::Chunk(ExactBitSlice::new(limbs)))?;
        if let Some(last) = last {
            f(last)?;
        }
        ControlFlow::Continue(())
    }
}

impl BitsSequence for BitSlice<'_> {
    fn try_for_each<T>(&self, mut f: impl FnMut(BitChunk) -> ControlFlow<T>) -> ControlFlow<T> {
        let mut limbs = self.limbs;
        let first = if self.skip > 0 {
            let (&limb, rest) = limbs.split_first().unwrap();
            limbs = rest;
            Some(BitChunk::Word(WordBitSlice::from_limb(
                limb.skip(self.skip),
                self.skip,
            )))
        } else {
            None
        };
        let last_len = self.len % Limb::SIZE;
        let last = if last_len > 0 {
            let (&last, rest) = limbs.split_last().unwrap();
            limbs = rest;
            Some(BitChunk::Word(WordBitSlice::from_limb(last, last_len)))
        } else {
            None
        };

        if let Some(first) = first {
            f(first)?;
        }
        f(BitChunk::Chunk(ExactBitSlice::new(limbs)))?;
        if let Some(last) = last {
            f(last)?;
        }
        ControlFlow::Continue(())
    }
}

fn rank1(bits: impl BitsSequence) -> usize {
    let mut rank = 0;
    bits.for_each(|chunk| {
        rank += match chunk {
            BitChunk::Word(word) => word.limb.count1(),
            BitChunk::Chunk(chunk) => chunk.count1(),
        };
    });
    rank
}

fn select1(bits: impl BitsSequence, mut rank: usize) -> usize {
    let mut index = 0;
    let result = bits.try_for_each(|chunk| match chunk {
        BitChunk::Word(word) => {
            if word.limb.count1() <= rank {
                rank -= word.limb.count1();
                index += word.len;
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(index + word.limb.select1(rank))
            }
        }
        BitChunk::Chunk(chunk) => {
            for limb in chunk.limbs.iter() {
                if limb.count1() <= rank {
                    rank -= limb.count1();
                    index += Limb::SIZE;
                } else {
                    return ControlFlow::Break(index + limb.select1(rank));
                }
            }
            ControlFlow::Continue(())
        }
    });
    result.break_value().unwrap_or(index)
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

    /// Pushes many bits to the limb (see [`BitVec::extend`]).
    ///
    /// Caveats:
    /// 1. Expects the caller to track the number of bits pushed.
    /// 2. Bits outside of [`Self::SIZE`] are silently dropped.
    fn push_limb(&mut self, idx: usize, limb: Limb) {
        self.0 |= limb.0 << idx;
    }

    fn push_word(&mut self, idx: usize, word: WordBitSlice) -> Option<WordBitSlice> {
        let cap = Self::SIZE - idx;
        self.push_limb(idx, word.limb);
        (word.len > cap).then_some(word.skip(cap))
    }

    fn take(self, nbits: usize) -> Limb {
        testcase!(nbits == 0);
        testcase!(nbits == Limb::SIZE - 1);
        let mask = (1 << nbits) - 1;
        Limb(self.0 & mask)
    }

    fn skip(self, skip: usize) -> Limb {
        Limb(self.0 >> skip)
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
