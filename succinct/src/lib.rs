//! Wraps existing succinct data structures. We will likely need to implement custom variations at some point.

#![allow(missing_docs)]

mod broadword;
mod util;

mod bitvec;
mod block_rank;
mod block_select;
mod rmm_tree;
mod bp;

use std::fmt;

pub use self::{
    bitvec::BitVec,
    bp::{BalancedParenthesis, BalancedParenthesisBuilder, Parenthesis},
};
pub(self) use self::{bitvec::Limb, util::testcase};
use block_rank::BlockRank;
use block_select::BlockSelect;

#[inline]
pub(self) fn block_cap(capacity: usize, block_size: usize) -> usize {
    assert!(block_size.is_power_of_two());
    (capacity + block_size - 1) / block_size
}

#[inline]
pub(self) fn div_ceil(lhs: usize, rhs: usize) -> usize {
    (lhs + rhs - 1) / rhs
}

#[inline]
pub(self) fn align_up(index: usize, block_size: usize) -> usize {
    assert!(block_size.is_power_of_two());
    (index + block_size - 1) & !(block_size - 1)
}

#[inline]
pub(self) fn align_down(index: usize, block_size: usize) -> usize {
    assert!(block_size.is_power_of_two());
    index & !(block_size - 1)
}

pub(self) fn normalize_range(
    range: impl std::ops::RangeBounds<usize>,
    allowed: std::ops::Range<usize>,
) -> std::ops::Range<usize> {
    use std::ops::Bound;
    let start = match range.start_bound() {
        Bound::Included(it) => *it,
        Bound::Excluded(it) => *it + 1,
        Bound::Unbounded => allowed.start,
    };
    let end = match range.end_bound() {
        Bound::Included(it) => *it + 1,
        Bound::Excluded(it) => *it,
        Bound::Unbounded => allowed.end,
    };
    assert!(allowed.start <= start && start <= end && end <= allowed.end);
    start..end
}

pub struct RankSelect {
    data: BitVec,
    block_rank: BlockRank,
    block_select: BlockSelect,
    rank1: usize,
}

impl std::ops::Deref for RankSelect {
    type Target = BitVec;

    fn deref(&self) -> &Self::Target {
        &self.data
    }
}

#[derive(Default)]
pub struct RankSelectBuilder {
    data: BitVec,
    rank1: usize,
    vs: vers_vecs::BitVec,
}

impl fmt::Debug for RankSelect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.data, f)
    }
}

impl Eq for RankSelect {}

impl PartialEq for RankSelect {
    fn eq(&self, other: &Self) -> bool {
        // first compare the rank1 - just for fast check
        self.rank1 == other.rank1 && self.data == other.data
    }
}

impl RankSelectBuilder {
    pub fn with_capacity(capacity: usize) -> RankSelectBuilder {
        RankSelectBuilder {
            data: BitVec::with_capacity(capacity),
            rank1: 0,
            vs: vers_vecs::BitVec::with_capacity(capacity),
        }
    }

    pub fn finish(self) -> RankSelect {
        RankSelect::new(self.data, Some(self.rank1))
    }

    pub fn push1(&mut self) {
        self.push(1);
    }

    pub fn push0(&mut self) {
        self.push(0);
    }

    fn push(&mut self, bit: u8) {
        self.data.push(bit);
        self.rank1 += (bit & 1) as usize;
        self.vs.append_bit_u8(bit);
    }
}

impl RankSelect {
    #[allow(unused)]
    pub fn from_bits(data: BitVec) -> RankSelect {
        Self::new(data, None)
    }

    fn new(data: BitVec, rank1: Option<usize>) -> RankSelect {
        let rank1 = rank1.unwrap_or_else(|| data.as_slice().count1());
        let block_rank = BlockRank::from_bits(data.as_slice());
        let block_select =
            BlockSelect::from_bits(data.as_slice(), rank1, block_rank::SUPER_BLOCK_SIZE);
        RankSelect {
            block_rank,
            block_select,
            data,
            rank1,
        }
    }

    /// Returns whether there are no bits
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Returns the total number of bits in this
    pub fn len(&self) -> usize {
        self.data.len()
    }

    /// Gets bit at given position
    pub fn get(&self, index: usize) -> Option<u8> {
        self.data.get(index)
    }

    /// Returns if the entry at idx is `1`
    pub fn is1(&self, index: usize) -> bool {
        self.data.is1(index)
    }

    /// Returns if the entry at idx is `0`
    pub fn is0(&self, index: usize) -> bool {
        !self.is1(index)
    }

    /// Returns the total number of 1s
    pub fn count1(&self) -> usize {
        self.rank1
    }

    /// Returns the number of 1s in given range
    ///
    /// On out of bounds returns the total number of 1s.
    pub fn rank1(&self, range: std::ops::RangeTo<usize>) -> usize {
        if range.end >= self.len() {
            return self.count1();
        }

        let mut range = 0..range.end;
        let mut rank = 0;
        rank += self.block_rank.rank1(&mut range);
        rank += self.data.as_slice().rank1(range);

        rank
    }

    /// Returns insert position of the nth 0-bit.
    ///
    /// That is a bit with given rank, or returns the len if the rank is too large.
    pub fn select1(&self, mut rank: usize) -> usize {
        if rank >= self.rank1 {
            testcase!(self.rank1 == 0);
            return self.len();
        }
        testcase!(rank == 0);
        testcase!(rank + 1 == self.rank1);

        let sb_range = self.block_select.select1_block_range(rank);
        let index = self.block_rank.select1(sb_range, &mut rank);
        self.data.as_slice().select1(index, rank)
    }

    pub fn successor1(&self, idx: usize) -> Option<usize> {
        if self.is_empty() {
            return None;
        }
        let one_at_idx = self.get(idx)? as usize;
        let rank = self.rank1(..idx) + one_at_idx;
        if rank >= self.rank1 {
            return None;
        }

        Some(self.select1(rank))
    }

    pub fn predecessor1(&self, idx: usize) -> Option<usize> {
        if self.is_empty() {
            return None;
        }
        let rank = self.rank1(..idx).checked_sub(1)?;
        if rank >= self.rank1 {
            return None;
        }

        Some(self.select1(rank))
    }
}

#[derive(PartialEq, Eq)]
pub struct BpTree {
    bp: bp::BalancedParenthesis,
}

#[derive(Default)]
pub struct BpTreeBuilder {
    bp: bp::BalancedParenthesisBuilder,
}

impl BpTreeBuilder {
    pub fn with_capacity(capacity: usize) -> BpTreeBuilder {
        BpTreeBuilder {
            bp: bp::BalancedParenthesisBuilder::with_capacity(capacity),
        }
    }

    pub fn open(&mut self) {
        self.bp.open();
    }

    pub fn close(&mut self) {
        self.bp.close();
    }

    pub fn finish(self) -> BpTree {
        BpTree {
            bp: self.bp.finish(),
        }
    }
}

impl BpTree {
    #[expect(unused)]
    fn from_bits(data: BitVec) -> BpTree {
        BpTree {
            bp: bp::BalancedParenthesis::from_bits(data),
        }
    }

    pub fn index(&self, open: usize) -> usize {
        self.bp.paren_index(open)
    }

    pub fn parent(&self, open: usize) -> Option<usize> {
        self.bp.enclose(open)
    }

    pub fn first_child(&self, open: usize) -> Option<usize> {
        self.bp.first_paren(open)
    }

    pub fn last_child(&self, open: usize) -> Option<usize> {
        self.bp.last_paren(open)
    }

    pub fn next_sibling(&self, open: usize) -> Option<usize> {
        self.bp.next_paren(open)
    }

    pub fn prev_sibling(&self, open: usize) -> Option<usize> {
        self.bp.prev_paren(open)
    }

    pub fn close(&self, open: usize) -> usize {
        self.bp.close(open)
    }

    pub fn contains(&self, parent: usize, child: usize) -> bool {
        parent < child && child < self.bp.close(parent)
    }

    #[expect(unused)]
    pub fn lca(&self, mut left_open: usize, mut right_open: usize) -> usize {
        todo!()
        // // TODO: this is poorly optimized, since it executes in log^2 n
        // //       ideally we should run rmq-like query here
        // //       but for now it is hard to achieve over a third party
        // if left_open == right_open {
        //     return left_open;
        // }
        // if left_open > right_open {
        //     mem::swap(&mut left_open, &mut right_open);
        // }
        // let left_depth = self.bp.depth(left_open);
        // let right_depth = self.bp.depth(right_open);
        // let depth = left_depth.min(right_depth);
        // let mut l = self
        //     .bp
        //     .level_ancestor(left_open, left_depth - depth)
        //     .unwrap();
        // let mut r = self
        //     .bp
        //     .level_ancestor(right_open, right_depth - depth)
        //     .unwrap();

        // if l == r {
        //     return l;
        // }

        // let mut step = depth;
        // while step > 1 {
        //     let half = step / 2;
        //     step -= half;
        //     let la = self.bp.level_ancestor(l, half).unwrap();
        //     let ra = self.bp.level_ancestor(r, half).unwrap();
        //     if la != ra {
        //         l = la;
        //         r = ra;
        //     }
        // }
        // if l != r {
        //     l = self.bp.enclose(l).unwrap();
        //     r = self.bp.enclose(r).unwrap();
        // }
        // assert!(l == r);
        // l
    }
}
