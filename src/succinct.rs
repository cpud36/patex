//! Wraps existing succinct data structures. We will likely need to implement custom variations at some point.

use std::mem;

use vers_vecs::{LevelTree, Tree, TreeBuilder};

pub(crate) struct RankSelect {
    vec: vers_vecs::RsVec,
}

#[derive(Default)]
pub(crate) struct BitVecBuilder {
    vec: vers_vecs::BitVec,
}

impl Eq for RankSelect {}

impl PartialEq for RankSelect {
    fn eq(&self, other: &Self) -> bool {
        self.vec == other.vec
    }
}

impl BitVecBuilder {
    pub(crate) fn with_capacity(capacity: usize) -> BitVecBuilder {
        BitVecBuilder {
            vec: vers_vecs::BitVec::with_capacity(capacity),
        }
    }

    pub(crate) fn push1(&mut self) {
        self.vec.append_bit(1);
    }

    pub(crate) fn push0(&mut self) {
        self.vec.append_bit(0);
    }

    pub(crate) fn finish(self) -> RankSelect {
        RankSelect {
            vec: vers_vecs::RsVec::from_bit_vec(self.vec),
        }
    }
}

impl RankSelect {
    #[expect(unused)]
    pub(crate) fn len(&self) -> usize {
        self.vec.len()
    }

    /// Returns if the entry at idx is `1`
    pub(crate) fn is1(&self, idx: usize) -> bool {
        self.vec.get(idx) == Some(1)
    }

    /// Returns if the entry at idx is `0`
    pub(crate) fn is0(&self, idx: usize) -> bool {
        !self.is1(idx)
    }

    /// Returns a number of 0s in first idx entries
    #[expect(unused)]
    pub(crate) fn rank0(&self, idx: usize) -> usize {
        self.vec.rank0(idx)
    }

    /// Returns a number of 1s in first idx entries
    pub(crate) fn rank1(&self, idx: usize) -> usize {
        self.vec.rank1(idx)
    }

    /// Returns an index of idx-th `0`.
    #[expect(unused)]
    pub(crate) fn select0(&self, idx: usize) -> usize {
        self.vec.select0(idx)
    }

    /// Returns an index of idx-th `1`.
    pub(crate) fn select1(&self, idx: usize) -> usize {
        self.vec.select1(idx)
    }

    pub(crate) fn successor1(&self, idx: usize) -> Option<usize> {
        Some(self.vec.successor1(idx)? as usize)
    }

    pub(crate) fn predecessor1(&self, idx: usize) -> Option<usize> {
        Some(self.vec.predecessor1(idx)? as usize)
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
