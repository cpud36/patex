//! Wraps existing succinct data structures. We will likely need to implement custom variations at some point.

mod broadword;
mod bitvec;
mod block_rank;

use std::{fmt, mem};

pub(self) use self::bitvec::{BitVec, Limb};
use block_rank::BlockRank;
use vers_vecs::{LevelTree, Tree, TreeBuilder};

#[inline]
pub(self) fn block_cap(capacity: usize, block_size: usize) -> usize {
    assert!(block_size.is_power_of_two());
    (capacity + block_size - 1) / block_size
}

pub(crate) struct RankSelect1 {
    data: BitVec,
    block_rank: BlockRank,
    rank1: usize,
}

#[derive(Default)]
pub(crate) struct RankSelectBuilder {
    data: BitVec,
    rank1: usize,
    vs: vers_vecs::BitVec,
}

impl fmt::Debug for RankSelect1 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.data, f)
    }
}

impl Eq for RankSelect1 {}

impl PartialEq for RankSelect1 {
    fn eq(&self, other: &Self) -> bool {
        // first compare the rank1 - just for fast check
        self.rank1 == other.rank1 && self.data == other.data
    }
}

impl RankSelectBuilder {
    pub(crate) fn with_capacity(capacity: usize) -> RankSelectBuilder {
        RankSelectBuilder {
            data: BitVec::with_capacity(capacity),
            rank1: 0,
            vs: vers_vecs::BitVec::with_capacity(capacity),
        }
    }

    pub(crate) fn finish(self) -> RankSelect {
        RankSelect {
            rs: RankSelect1 {
                block_rank: BlockRank::from_bits(&self.data),
                data: self.data,
                rank1: self.rank1,
            },
            vs: vers_vecs::RsVec::from_bit_vec(self.vs),
        }
    }

    pub(crate) fn push1(&mut self) {
        self.push(1);
    }

    pub(crate) fn push0(&mut self) {
        self.push(0);
    }

    fn push(&mut self, bit: u8) {
        self.data.push(bit);
        self.rank1 += (bit & 1) as usize;
        self.vs.append_bit_u8(bit);
    }
}

impl RankSelect1 {
    /// Returns whether there are no bits
    pub(crate) fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// Returns the total number of bits in this
    pub(crate) fn len(&self) -> usize {
        self.data.len()
    }

    /// Gets bit at given position
    pub(crate) fn get(&self, index: usize) -> Option<u8> {
        self.data.get(index)
    }

    /// Returns if the entry at idx is `1`
    pub(crate) fn is1(&self, index: usize) -> bool {
        self.data.is1(index)
    }

    /// Returns if the entry at idx is `0`
    pub(crate) fn is0(&self, index: usize) -> bool {
        !self.is1(index)
    }

    /// Returns the total number of 1s
    pub(crate) fn count1(&self) -> usize {
        self.rank1
    }

    /// Returns the number of 1s in given range
    ///
    /// On out of bounds returns the total number of 1s.
    pub(crate) fn rank1(&self, range: std::ops::RangeTo<usize>) -> usize {
        if range.end >= self.len() {
            return self.count1();
        }

        let mut range = 0..range.end;
        let mut rank = 0;
        rank += self.block_rank.rank1(&mut range);
        rank += self.data.rank1(range);

        rank
    }

    /// Returns insert position of the nth 0-bit.
    ///
    /// That is a bit with given rank, or returns the len if the rank is too large.
    pub(crate) fn select1(&self, rank: usize) -> usize {
        if rank >= self.rank1 {
            return self.len();
        }

        self.data.select1(0, rank)
    }

    pub(crate) fn successor1(&self, idx: usize) -> Option<usize> {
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

    pub(crate) fn predecessor1(&self, idx: usize) -> Option<usize> {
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

pub(crate) struct RankSelect {
    rs: RankSelect1,
    vs: vers_vecs::RsVec,
}

impl fmt::Debug for RankSelect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (idx, (x, y)) in self.rs.data.iter().zip(self.vs.iter()).enumerate() {
            if idx > 0 && idx.is_multiple_of(8) {
                write!(f, "_")?;
            }
            let c = match (x != 0, y != 0) {
                (true, true) => '1',
                (false, false) => '0',
                (true, false) => 'A',
                (false, true) => 'B',
            };
            write!(f, "{c}")?;
        }
        Ok(())
    }
}

impl Eq for RankSelect {}

impl PartialEq for RankSelect {
    fn eq(&self, other: &Self) -> bool {
        self.rs == other.rs
    }
}

macro_rules! check {
    ($self:ident.rs.$f:ident($($args:expr),* $(,)?), $vs:expr) => {{
        let vs = $vs;
        let rs = $self.rs.$f($($args),*);
        if vs != rs {
            let args = vec![$(format!("{:?}", $args)),*].join(", ");
            panic!(
                "behaviour difference on {}({}): rs={rs:?} vs={vs:?}\n\tbits=[{:?}]\n\tnote: A, B - bit present only in rs/vs",
                stringify!($f), args, $self
            );
        }
        rs
    }};
}

impl RankSelect {
    /// Returns if the entry at idx is `1`
    pub(crate) fn is1(&self, index: usize) -> bool {
        check!(self.rs.is1(index), self.vs.get(index) == Some(1))
    }

    /// Returns if the entry at idx is `0`
    pub(crate) fn is0(&self, index: usize) -> bool {
        check!(self.rs.is0(index), self.vs.get(index) != Some(1))
    }

    /// Returns the number of 1s in given range
    ///
    /// On out of bounds returns the total number of 1s.
    pub(crate) fn rank1(&self, range: std::ops::RangeTo<usize>) -> usize {
        check!(self.rs.rank1(range), self.vs.rank1(range.end))
    }

    /// Returns insert position of the nth 1-bit.
    ///
    /// That is a bit with given rank, or returns the len if the rank is too large.
    pub(crate) fn select1(&self, rank: usize) -> usize {
        check!(self.rs.select1(rank), self.vs.select1(rank))
    }

    pub(crate) fn successor1(&self, idx: usize) -> Option<usize> {
        check!(
            self.rs.successor1(idx),
            self.vs.successor1(idx).map(|it| it as usize)
        )
    }

    pub(crate) fn predecessor1(&self, idx: usize) -> Option<usize> {
        check!(
            self.rs.predecessor1(idx),
            self.vs.predecessor1(idx).map(|it| it as usize)
        )
    }
}

pub(crate) struct BpTree {
    bp: vers_vecs::BpTree,
}

#[derive(Default)]
pub(crate) struct BpTreeBuilder {
    bp: vers_vecs::BpBuilder,
}

impl Eq for BpTree {}

impl PartialEq for BpTree {
    fn eq(&self, other: &Self) -> bool {
        self.bp.iter().eq(other.bp.iter())
    }
}

impl BpTreeBuilder {
    pub(crate) fn with_capacity(capacity: usize) -> BpTreeBuilder {
        BpTreeBuilder {
            bp: vers_vecs::BpBuilder::with_capacity(capacity as u64),
        }
    }

    pub(crate) fn open(&mut self) {
        self.bp.enter_node();
    }

    pub(crate) fn close(&mut self) {
        self.bp.leave_node();
    }

    pub(crate) fn finish(self) -> BpTree {
        BpTree {
            bp: self.bp.build().unwrap(),
        }
    }
}

impl BpTree {
    pub(crate) fn index(&self, open: usize) -> usize {
        self.bp.node_index(open)
    }

    #[expect(unused)]
    pub(crate) fn is_leaf(&self, open: usize) -> bool {
        self.bp.is_leaf(open)
    }

    pub(crate) fn parent(&self, open: usize) -> Option<usize> {
        self.bp.enclose(open)
    }

    pub(crate) fn first_child(&self, open: usize) -> Option<usize> {
        self.bp.first_child(open)
    }

    pub(crate) fn last_child(&self, open: usize) -> Option<usize> {
        self.bp.last_child(open)
    }

    pub(crate) fn next_sibling(&self, open: usize) -> Option<usize> {
        self.bp.next_sibling(open)
    }

    pub(crate) fn prev_sibling(&self, open: usize) -> Option<usize> {
        self.bp.previous_sibling(open)
    }

    pub(crate) fn close(&self, open: usize) -> usize {
        self.bp.close(open).unwrap()
    }

    #[expect(unused)]
    pub(crate) fn parent_close(&self, open: usize) -> Option<usize> {
        let parent = self.bp.enclose(open)?;
        self.bp.close(parent)
    }

    pub(crate) fn lca(&self, mut left_open: usize, mut right_open: usize) -> usize {
        // TODO: this is poorly optimized, since it executes in log^2 n
        //       ideally we should run rmq-like query here
        //       but for now it is hard to achieve over a third party
        if left_open == right_open {
            return left_open;
        }
        if left_open > right_open {
            mem::swap(&mut left_open, &mut right_open);
        }
        let left_depth = self.bp.depth(left_open);
        let right_depth = self.bp.depth(right_open);
        let depth = left_depth.min(right_depth);
        let mut l = self
            .bp
            .level_ancestor(left_open, left_depth - depth)
            .unwrap();
        let mut r = self
            .bp
            .level_ancestor(right_open, right_depth - depth)
            .unwrap();

        if l == r {
            return l;
        }

        let mut step = depth;
        while step > 1 {
            let half = step / 2;
            step -= half;
            let la = self.bp.level_ancestor(l, half).unwrap();
            let ra = self.bp.level_ancestor(r, half).unwrap();
            if la != ra {
                l = la;
                r = ra;
            }
        }
        if l != r {
            l = self.bp.enclose(l).unwrap();
            r = self.bp.enclose(r).unwrap();
        }
        assert!(l == r);
        l
    }
}
