use std::{
    fmt::{self, Write},
    mem,
    ops::{Range, RangeFrom, RangeTo},
    str::FromStr,
};

use crate::{bitvec::AlignedBitSlice, block_rank::BlockRank, testcase};

use super::{
    BitVec, align_down, align_up,
    rmm_tree::{self, RmmTree},
};

/// Useful for debugging rmm. Forces obviously correct implementations of `find_first` and `find_last`.
const FORCE_LINEAR_SEARCH: bool = false;

/// Implements queries over balanced parens sequence, like:
/// ```text
/// (()(()))
/// ```
/// We store this parens sequence in a bitvec.
/// The opening paren `(` is represented as 1 bit, and the closing paren `)` as 0 bit.
///
/// The parens sequence is balanced, means that every opening paren has (unique) matching closing paren.
/// Moreover, paren pairs are either nested, or disjoint (well, for single kind of parens this is always true).
///
/// Many our queries accept an index of an opening paren to identify a paren pair.
/// But some can accept a closing paren, or just any index.
///
/// # Excess
///
/// The important notion is the excess value.
/// The `excess(range)` is the number of opening parens minus the number of closing parens in the given range.
/// In other words `excess(range) = rank1(range) - rank0(range) = 2*rank1(range) - range.len()`.
/// Since our tree is balanced, we have `excess(0..j) >= 0` for all j.
/// We also have `excess(i..j) + excess(j..k) = excess(i..k)`.
///
/// **N.B.** clasically excess is defined as a function of single index as `excess(i) := excess(0..=i)`. Also they define "relative excess" as `excess(i, j) = excess(j) - excess(i - 1) = excess(i..=j)`.
///
///
/// For matching parens i and j, we have `excess(i..=j) = 0`.
/// Inside it, we have `excess(i..k) > 0` for `i < k < j`.
/// The value `excess(0..i) = depth(i)` - the number of ancestors excluding self.
/// For its matching close `j`, `excess(0..j) = depth(i) + 1`.
///
/// # Excess search
///
/// Many our queries are implemented in terms of [`Self::find_first`] and [`Self::find_last`] queries.
/// These search for a given excess value in forward and backward direction.
///
/// The `find_first(i.., d)` finds first index `k > i`, with `excess(i..=k) = d`.
/// Likewise, `find_last(..=i, d)` finds last index `k < i`, with `excess(k..=i) = d`.
///
/// Their naive implementation can be found in [`self::find_first_naive`] and [`self::find_last_naive`].
///
/// This datastructure provides an implementation in `O(log D)`, where `D = find_first(i) - i` (or likewise for `find_last`).
#[derive(Clone)]
pub struct BalancedParenthesis {
    parens: BitVec,
    rmm: RmmTree,
    block_rank: BlockRank,
}

#[derive(Default)]
pub struct BalancedParenthesisBuilder {
    parens: BitVec,
    excess: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parenthesis {
    Open,
    Close,
}

impl Eq for BalancedParenthesis {}

impl PartialEq for BalancedParenthesis {
    fn eq(&self, other: &Self) -> bool {
        self.parens == other.parens
    }
}

impl fmt::Debug for BalancedParenthesis {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.alternate() {
            compact_fmt(self, f)?;
        } else {
            for paren in self.iter() {
                f.write_char(paren.as_char())?;
            }
        }
        Ok(())
    }
}

fn compact_fmt(bp: &BalancedParenthesis, f: &mut fmt::Formatter<'_>) -> Result<(), fmt::Error> {
    let mut iter = bp.iter();
    let mut prev = None;
    let mut count = 0;
    Ok(loop {
        let paren = iter.next();
        if prev == paren {
            count += 1;
            continue;
        } else if count > 3 {
            write!(f, "^{count}")?;
        } else if let Some(prev) = prev {
            for _ in 1..count {
                f.write_char(prev.as_char())?;
            }
        }

        if let Some(paren) = paren {
            f.write_char(paren.as_char())?;
        } else {
            break;
        }

        if let (Some(Parenthesis::Open), Some(Parenthesis::Close)) = (prev, paren) {
            let expected = [Parenthesis::Open, Parenthesis::Close];
            let mut fwd = iter.clone();
            // avoid too many nodes to be swallowed under `*` syntax
            let max = 20_000;
            // note: we have already output first sequence
            // so we substract
            let n = (0..max - 1)
                .find(|_| !fwd.by_ref().take(expected.len()).eq(expected))
                .unwrap_or(max - 1);
            if n > 1 {
                iter.nth(n * expected.len() - 1);
                write!(f, "*{}", n + 1)?;
            }
        }

        prev = paren;
        count = 1;
    })
}

impl Parenthesis {
    fn from_bit(bit: u8) -> Parenthesis {
        if bit != 0 {
            Parenthesis::Open
        } else {
            Parenthesis::Close
        }
    }

    pub(crate) fn as_char(self) -> char {
        match self {
            Parenthesis::Open => '(',
            Parenthesis::Close => ')',
        }
    }
}

#[derive(Clone, Debug)]
pub struct BpParseError;

impl FromStr for BalancedParenthesis {
    type Err = BpParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut acc = BalancedParenthesisBuilder::with_capacity(s.len() / 2);
        let mut iter = s.chars();
        while let Some(ch) = iter.next() {
            match ch {
                '(' => match iter.peek().unwrap_or('\0') {
                    '^' => {
                        iter.next();
                        let repeat = parse_int(&mut iter).ok_or(BpParseError)?;
                        for _ in 0..repeat {
                            acc.open();
                        }
                    }
                    _ => {
                        acc.open();
                    }
                },
                ')' => match iter.peek().unwrap_or('\0') {
                    '^' => {
                        iter.next();
                        let repeat = parse_int(&mut iter).ok_or(BpParseError)?;
                        for _ in 0..repeat {
                            acc.close();
                        }
                    }
                    '*' => {
                        iter.next();
                        let repeat = parse_int(&mut iter).ok_or(BpParseError)?;
                        acc.close();
                        acc.repeat(repeat - 1);
                    }
                    _ => {
                        acc.close();
                    }
                },
                ' ' => continue,
                _ => return Err(BpParseError),
            }
        }

        fn parse_int(iter: &mut std::str::Chars) -> Option<usize> {
            let mut value = 0;
            while let Some(digit) = iter.next_if_then(|ch| ch.to_digit(10)) {
                value = (value * 10) + digit as usize;
                if value > (1 << 20) {
                    return None;
                }
            }
            (value != 0).then_some(value)
        }

        Ok(acc.finish())
    }
}

trait PeekingIterator: Iterator {
    fn peek(&self) -> Option<Self::Item>;
    fn next_if_then<R>(&mut self, f: impl FnOnce(Self::Item) -> Option<R>) -> Option<R> {
        let result = f(self.peek()?);
        if result.is_some() {
            self.next();
        }
        result
    }
}

impl PeekingIterator for std::str::Chars<'_> {
    fn peek(&self) -> Option<Self::Item> {
        self.clone().next()
    }
}

impl BalancedParenthesisBuilder {
    pub fn new() -> BalancedParenthesisBuilder {
        BalancedParenthesisBuilder {
            parens: BitVec::new(),
            excess: 0,
        }
    }

    pub fn with_capacity(pairs: usize) -> BalancedParenthesisBuilder {
        BalancedParenthesisBuilder {
            parens: BitVec::with_capacity(pairs * 2),
            excess: 0,
        }
    }

    pub fn push(&mut self, paren: Parenthesis) {
        match paren {
            Parenthesis::Open => self.open(),
            Parenthesis::Close => self.close(),
        }
    }

    pub fn open(&mut self) {
        self.parens.push(1);
        self.excess += 1;
    }

    pub fn close(&mut self) {
        assert!(self.excess > 0);
        self.parens.push(0);
        self.excess -= 1;
    }

    fn repeat(&mut self, n: usize) {
        let end = self.parens.len() - 1;
        assert!(self.parens.is0(end));
        assert!(self.parens.is1(end - 1));
        for _ in 0..n {
            self.parens.push(1);
            self.parens.push(0);
        }
    }

    pub fn finish(self) -> BalancedParenthesis {
        assert!(self.excess == 0);
        BalancedParenthesis::from_bits(self.parens)
    }
}

impl BalancedParenthesis {
    pub(crate) fn from_bits(parens: BitVec) -> BalancedParenthesis {
        BalancedParenthesis {
            rmm: RmmTree::new(parens.as_slice()),
            block_rank: BlockRank::from_bits(parens.as_slice()),
            parens,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = Parenthesis> + Clone {
        self.parens.iter().map(Parenthesis::from_bit)
    }

    /// Returns the total number of parens
    pub fn len(&self) -> usize {
        self.parens.len()
    }

    /// Returns if there is an opening paren at given index.
    pub fn is_open(&self, index: usize) -> bool {
        self.parens.is1(index)
    }

    fn as_open(&self, index: usize) -> Option<usize> {
        self.parens.is1(index).then_some(index)
    }

    /// Returns if there is a closing paren at given index.
    pub fn is_close(&self, index: usize) -> bool {
        self.parens.is0(index)
    }

    fn as_close(&self, index: usize) -> Option<usize> {
        self.parens.is0(index).then_some(index)
    }

    /// Given an opening paren, returns a (dense) index of this paren pair.
    ///
    /// Specifically it is the preorder index of the paren pair.
    /// See [`Self::index_paren`] for the inverse.
    pub fn paren_index(&self, open: usize) -> usize {
        debug_assert!(self.is_open(open));
        debug_assert!(open < self.parens.len());
        let mut range = 0..open;
        let mut rank = 0;
        rank += self.block_rank.rank1(&mut range);
        rank += self.parens.as_slice().rank1(range);
        rank
    }

    /// Given a dense index from [`Self::paren_index`], returns the respective opening paren.
    pub fn index_paren(&self, index: usize) -> usize {
        let mut rank = index;
        let base_index = self.block_rank.select1(.., &mut rank);
        self.parens.as_slice().select1(base_index, rank)
    }

    /// Is this paren pair a leaf.
    ///
    /// A paren pair is a leaf, if it does not contain any other paren pairs.
    /// Specifically, in the list of parens it is represented as `()`.
    #[track_caller]
    pub fn is_leaf(&self, open: usize) -> bool {
        debug_assert!(self.is_open(open));
        self.is_close(open + 1)
    }

    pub fn first_paren(&self, open: usize) -> Option<usize> {
        debug_assert!(self.is_open(open));
        self.as_open(open + 1)
    }

    pub fn last_paren(&self, open: usize) -> Option<usize> {
        debug_assert!(self.is_open(open));
        if self.is_close(open + 1) {
            return None;
        }
        Some(self.open(self.close(open) - 1))
    }

    pub fn next_paren(&self, open: usize) -> Option<usize> {
        debug_assert!(self.is_open(open));
        let close = self.close(open);
        self.as_open(close + 1)
    }

    pub fn prev_paren(&self, open: usize) -> Option<usize> {
        debug_assert!(self.is_open(open));
        let close = self.as_close(open.checked_sub(1)?)?;
        Some(self.open(close))
    }

    /// Finds index of respective closing paren.
    #[track_caller]
    pub fn close(&self, open: usize) -> usize {
        debug_assert!(self.is_open(open));
        testcase!(open == 0);
        // we have `excess(open..=close) = 0`, and `excess(open..=k) > 0` for all children k.
        self.find_first(open.., 0).unwrap()
    }

    /// Finds index of respective opening paren.
    #[track_caller]
    pub fn open(&self, close: usize) -> usize {
        debug_assert!(self.is_close(close));
        testcase!(close == self.parens.len() - 1);
        // we have `excess(open..=close) = 0`, and `excess(k..=close) < 0` for all children k.
        self.find_last(..close, 1).unwrap()
    }

    /// Returns whether paren pair starting outer full encloses paren pair at inner
    #[track_caller]
    pub fn covers(&self, outer: usize, inner: usize) -> bool {
        debug_assert!(self.is_open(outer));
        debug_assert!(self.is_open(inner));
        outer < inner && inner < self.close(outer)
    }

    /// Finds closest paren pair, that contains this paren.
    ///
    /// In other words, finds parent paren pair.
    #[track_caller]
    pub fn enclose(&self, open: usize) -> Option<usize> {
        debug_assert!(self.is_open(open));
        testcase!(open == 0);
        testcase!(open == 1);
        // if p is an ancestor, we have `excess(p..open) > 0`.
        // specifically, if p is direct parent, we have `excess(p..open) = 1`.
        self.find_last(..open, 1)
    }

    /// Retunrs closest paren pair, that contains both lhs and rhs.
    pub fn double_enclose(&self, mut lhs: usize, mut rhs: usize) -> Option<usize> {
        debug_assert!(self.is_open(lhs));
        debug_assert!(self.is_open(rhs));

        if rhs < lhs {
            mem::swap(&mut lhs, &mut rhs);
        }

        let pos = self.range_min(lhs..rhs);
        let parent = self.enclose(pos);

        if cfg!(debug_assertions)
            && let Some(parent) = parent
        {
            assert!(self.covers(parent, lhs));
            assert!(self.covers(parent, rhs));
        }

        parent
    }

    /// Finds finds first index `k in range`, such that `excess(range.start..=k) = delta`. Does not consider `range.start` itself.
    ///
    /// See [`BalancedParenthesis`] docs for details.
    fn find_first(&self, range: RangeFrom<usize>, mut delta: i64) -> Option<usize> {
        let index = range.start;
        if index + 1 >= self.parens.len() {
            return None;
        }

        testcase!(index.is_multiple_of(rmm_tree::BLOCK_SIZE));
        testcase!(index % rmm_tree::BLOCK_SIZE == 1);
        testcase!(index % rmm_tree::BLOCK_SIZE == rmm_tree::BLOCK_SIZE - 1);

        if FORCE_LINEAR_SEARCH {
            return find_first(&self.parens, range.start..self.parens.len(), &mut delta);
        }

        let mut first_block = index..align_up(index, rmm_tree::BLOCK_SIZE);
        let in_last_block = self.parens.len() <= first_block.end;
        if in_last_block {
            first_block.end = self.parens.len();
        }
        let found_first_block = find_first(&self.parens, first_block.clone(), &mut delta);
        if found_first_block.is_some() || in_last_block {
            return found_first_block;
        }

        let mut block_range = self.rmm.find_first(first_block.end.., &mut delta)?;
        // the rmm returns range with answer for `excess(index..k)`,
        // but wee need `excess(index..=k)`. The two are related.
        // Specifically, our answer is either in block_range,
        // or it lies on the block boundary: `k = block_range.end`.
        // So just adjust the boundary.
        block_range.end += 1;
        if self.parens.len() <= block_range.end {
            block_range.end = self.parens.len();
        }
        find_first(&self.parens, block_range, &mut delta)
    }

    /// Finds finds last index `k in range`, such that `excess(k..index) = delta`, where `index := range.end`. Does not consider the `index` itself.
    ///
    /// Beware, unlike [`find_last`], this does not include the index in the counting!
    ///
    /// See [`BalancedParenthesis`] docs for details.
    fn find_last(&self, range: RangeTo<usize>, mut delta: i64) -> Option<usize> {
        if range.end >= self.parens.len() || range.end == 0 {
            return None;
        }

        testcase!(range.end.is_multiple_of(rmm_tree::BLOCK_SIZE));
        testcase!(range.end % rmm_tree::BLOCK_SIZE == 1);
        testcase!(range.end % rmm_tree::BLOCK_SIZE == rmm_tree::BLOCK_SIZE - 1);

        if FORCE_LINEAR_SEARCH {
            return find_last(&self.parens, 0..range.end, &mut delta);
        }

        let block_range = align_down(range.end, rmm_tree::BLOCK_SIZE)..range.end;
        if let Some(res) = find_last(&self.parens, block_range.clone(), &mut delta) {
            return Some(res);
        }

        let block_range = self.rmm.find_last(..block_range.start, &mut delta)?;
        find_last(&self.parens, block_range, &mut delta)
    }

    /// Returns position `k in range`, which minimizes `excess(range.start..k)`.
    /// If multiple positions exist, returns any of them.
    fn range_min(&self, range: Range<usize>) -> usize {
        range_min(self.parens.as_slice(), range).pos
    }
}

/// Finds finds first index `k in range`, such that `excess(index..=k) = delta` where `index = range.start`, does not consider the index itself.
pub(crate) fn find_first(bp: &BitVec, range: Range<usize>, delta: &mut i64) -> Option<usize> {
    // TODO: swar/simd/lut
    find_first_naive(bp, range, delta)
}

/// Finds finds last(closest) index `k in range`, such that `excess(k..=index) = delta` where `index = range.end`.
pub(crate) fn find_last(bp: &BitVec, range: Range<usize>, delta: &mut i64) -> Option<usize> {
    // TODO: swar/simd/lut
    find_last_naive(bp, range, delta)
}

fn find_first_naive(bp: &BitVec, range: Range<usize>, delta: &mut i64) -> Option<usize> {
    for (idx, bit) in bp.slice(range.clone()).iter().enumerate() {
        *delta -= (bit as i64) * 2 - 1;
        if *delta == 0 {
            return Some(range.start + idx);
        }
    }
    None
}

fn find_last_naive(bp: &BitVec, range: Range<usize>, delta: &mut i64) -> Option<usize> {
    for (idx, bit) in bp.slice(range.clone()).iter().enumerate().rev() {
        *delta -= (bit as i64) * 2 - 1;
        if *delta == 0 {
            return Some(range.start + idx);
        }
    }
    None
}

#[derive(Clone, Copy, Debug)]
struct MinPosition {
    val: i64,
    pos: usize,
}

impl MinPosition {
    fn combine(self, other: MinPosition) -> MinPosition {
        if self.val <= other.val { self } else { other }
    }

    fn update(&mut self, other: MinPosition) {
        *self = self.combine(other);
    }
}

fn range_min(bp: AlignedBitSlice, range: Range<usize>) -> MinPosition {
    let mut min = MinPosition {
        val: 0,
        pos: range.start,
    };
    let mut excess = 0;
    for (idx, bit) in bp.slice(range.clone()).iter().enumerate() {
        excess += (bit as i64) * 2 - 1;
        min.update(MinPosition {
            val: excess,
            pos: range.start + idx + 1,
        });
    }
    min
}

#[cfg(feature = "arbitrary")]
mod arbitrary_impls {
    use arbitrary::Arbitrary;

    use super::*;

    impl BalancedParenthesis {
        pub fn arbitrary_with_size(
            u: &mut arbitrary::Unstructured,
            size: usize,
        ) -> arbitrary::Result<Self> {
            assert!(size <= u32::MAX as usize);
            let distr: Distribution = u.arbitrary()?;
            distr.parens_with_size(u, size as u32)
        }
    }

    impl<'a> Arbitrary<'a> for BalancedParenthesis {
        fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
            let distr: Distribution = u.arbitrary()?;
            distr.parens(u)
        }
    }

    struct Distribution {
        /// A histogram over the number of children a node may have: each
        /// bucket is a count with a weight. It is swarm-sampled per input,
        /// so some inputs favor binary nodes, others - huge fan-outs.
        children: Vec<Bucket>,
        /// it/255: chance for a node to pass almost all of its budget to a
        /// single child, turning its siblings into leaves.
        skew_prob: u32,
        /// it/255: chance for a child to be a leaf, `()`.
        leaf_prob: u32,
    }

    /// A mode of the children count histogram.
    struct Bucket {
        children: u32,
        weight: u32,
    }

    impl Distribution {
        fn parens(
            &self,
            u: &mut arbitrary::Unstructured<'_>,
        ) -> arbitrary::Result<BalancedParenthesis> {
            let total = self.total(u)?;
            self.parens_with_size(u, total)
        }

        fn parens_with_size(
            &self,
            u: &mut arbitrary::Unstructured<'_>,
            total: u32,
        ) -> arbitrary::Result<BalancedParenthesis> {
            let mut b = BalancedParenthesisBuilder::with_capacity(total as usize * 2);

            // The root entry is not a paren itself: it emits a forest of trees.
            let mut stack = vec![self.entry(u, total)?];
            while let Some(entry) = stack.last_mut() {
                assert!(entry.nchildren <= entry.descendants);
                if entry.nchildren == 0 {
                    assert!(entry.descendants == 0);
                    stack.pop();
                    // we didn't open the root entry
                    if !stack.is_empty() {
                        b.close();
                    }
                    continue;
                }

                b.open();
                entry.nchildren -= 1;
                entry.descendants -= 1;

                // Reserve one pair for each remaining child slot: the rest
                // is the budget the spawned child may consume.
                let max_descendants = entry.descendants - entry.nchildren;

                let descendants = if entry.skew_at == Some(entry.nchildren) {
                    max_descendants
                } else if entry.skew_at.is_some() {
                    0
                } else if entry.nchildren == 0 {
                    // the last child takes whatever is left
                    max_descendants
                } else if max_descendants == 0 || u.ratio(self.leaf_prob, 255)? {
                    // a leaf, `()`
                    0
                } else {
                    u.int_in_range(1..=max_descendants)?
                };

                if descendants == 0 {
                    // a leaf: close the just opened paren
                    b.close();
                    continue;
                }

                entry.descendants -= descendants;
                let child = self.entry(u, descendants)?;
                stack.push(child);
            }
            Ok(b.finish())
        }

        /// Samples the number of children for a node from the histogram,
        /// clamped by the number of `descendants` pairs available.
        fn children(
            &self,
            u: &mut arbitrary::Unstructured<'_>,
            max: u32,
        ) -> arbitrary::Result<u32> {
            let last = self.children.last().unwrap();
            let total_weight = last.weight;

            let roll = u.int_in_range(1..=total_weight)?;
            let idx = self.children.binary_search_by_key(&roll, |it| it.weight);
            let children = match idx {
                Ok(idx) | Err(idx) => self.children[idx].children,
            };
            let clamped = children as u64 * 1000 * max as u64 / last.children as u64 / 1000;
            Ok((clamped as u32).max(1))
        }

        fn total(&self, u: &mut arbitrary::Unstructured<'_>) -> arbitrary::Result<u32> {
            let npairs = if u.ratio(3, 10)? {
                let pow = u.int_in_range(0..=12)?;
                let mut pairs = 1u32 << pow;
                if u.ratio(1, 6)? {
                    pairs /= 2;
                }
                // adjust by a relatively large amount, including the +1 case,
                // to straddle the block and limb boundaries
                if pairs > 8 && u.ratio(2, 8)? {
                    let delta = 1u32 << u.int_in_range(0..=6)?;
                    if u.ratio(1, 2)? {
                        pairs += delta;
                    } else {
                        pairs -= delta.min(pairs / 2);
                    }
                }
                // tiny adjustment
                if u.ratio(3, 8)? {
                    let delta = u.int_in_range(-8..=8)?;
                    pairs = pairs.saturating_sub_signed(delta);
                }
                pairs
            } else {
                u.arbitrary_len::<u8>()? as u32
            };
            Ok(npairs.max(1))
        }

        fn entry(
            &self,
            u: &mut arbitrary::Unstructured<'_>,
            descendants: u32,
        ) -> arbitrary::Result<Entry> {
            // `nchildren` counts the node itself, so the node has
            // `nchildren - 1` children at most.
            let nchildren = self.children(u, descendants)?;
            let skew_at = if u.ratio(self.skew_prob, 255)? {
                // pick uniformly which child hogs the budget
                let j = u.int_in_range(1..=nchildren)?;
                Some(nchildren - j)
            } else {
                None
            };
            Ok(Entry {
                descendants,
                nchildren,
                skew_at,
            })
        }
    }

    #[derive(Debug)]
    struct Entry {
        descendants: u32,
        nchildren: u32,
        skew_at: Option<u32>,
    }

    impl<'a> Arbitrary<'a> for Distribution {
        fn arbitrary(u: &mut arbitrary::Unstructured<'a>) -> arbitrary::Result<Self> {
            let nbuckets = u.int_in_range(1..=8)?;
            let children = {
                let mut buckets = Vec::with_capacity(nbuckets as usize);
                let mut total_weight = 0;
                let mut total_count = 0;
                for _ in 0..nbuckets {
                    // Bucket sizes span a single child up to huge fan-outs:
                    // powers of two with a small adjustment.
                    let mut count = 1u32 << u.int_in_range(0..=13)?;
                    if u.ratio(1, 4)? {
                        count /= 2;
                    }
                    if u.ratio(1, 4)? {
                        count += u.int_in_range(1..=4)?;
                    }
                    total_weight += u.int_in_range(1..=255)?;
                    total_count += count.max(1);
                    buckets.push(Bucket {
                        children: total_count,
                        weight: total_weight,
                    });
                }
                buckets
            };

            Ok(Distribution {
                children,
                skew_prob: u.int_in_range(1..=254)?,
                leaf_prob: u.int_in_range(1..=254)?,
            })
        }
    }
}
