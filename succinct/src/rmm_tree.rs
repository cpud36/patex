use std::ops::{self, Range, RangeBounds, RangeFrom, RangeTo};

use crate::{Limb, bitvec::AlignedBitSlice, block_cap};

use super::testcase;

pub(crate) const BLOCK_SIZE: usize = 512;

/// Speed-up data structure for the [`super::BalancedParenthesis`] queries.
#[derive(Clone, Debug)]
pub(crate) struct RmmTree {
    nodes: Vec<Node>,
    first_leaf: NodeIndex,
}

/// Each node describes some range `i..j` of values
#[derive(Clone, PartialEq, Eq, Debug)]
struct Node {
    /// `excess(i..j)`
    total: i64,
    /// minumum value of `excess(i..k)` for all k in `i+1..=j`
    min: i64,
    /// maximum value of `excess(i..k)` for all k in `i+1..=j`
    max: i64,
}

impl Node {
    fn from_chunk(chunk: &[Limb], mut nbits: usize) -> Node {
        let mut total = 0;
        // initialized in reverse, this is intentional
        let (mut min, mut max) = (i64::MAX, i64::MIN);
        let mut total_bits = 0;
        for limb in chunk {
            for bit in 0..Limb::SIZE.min(nbits) {
                total += 2 * limb.get(bit) as i64 - 1;
                min = min.min(total);
                max = max.max(total);
                total_bits += 1;
            }
            nbits = nbits.saturating_sub(Limb::SIZE);
        }
        assert!(min != max, "invalid node of len {total_bits}");
        assert!(
            (min..=max).contains(&total),
            "invalid node of len {total_bits}"
        );
        Node { total, min, max }
    }

    #[track_caller]
    fn merge(children: &[Node]) -> Node {
        assert!(children.len() > 0);
        let mut iter = children.iter();
        let mut acc = iter.next().unwrap().clone();
        for child in iter {
            acc = acc.then(child);
        }
        acc
    }

    #[track_caller]
    fn then(&self, rhs: &Node) -> Node {
        let result = Node {
            total: self.total + rhs.total,
            min: self.min.min(self.total + rhs.min),
            max: self.max.max(self.total + rhs.max),
        };
        if cfg!(debug_assertions) {
            if rhs.is_null() {
                assert!(*self == result, "merge({self:?}, null) = {result:?}");
            }
            if self.is_null() {
                assert!(rhs.is_null(), "null nodes are only allowed at the end");
            } else {
                assert!(
                    !result.is_null() && result.contains_leading(result.total),
                    "invalid merge({self:?}, {rhs:?}) = {result:?}"
                );
            }
        }
        result
    }

    fn is_null(&self) -> bool {
        self.min == self.max
    }

    /// Returns whether there exists `k`, such that `excess(i..k) = e`.
    fn contains_leading(&self, excess: i64) -> bool {
        (self.min..=self.max).contains(&excess)
    }

    /// Returns whether there exists `k`, such that `excess(k..j) = e`.
    fn contains_trailing(&self, excess: i64) -> bool {
        // we only know about values of `excess(i..k)`,
        // but since `excess(i..k) + excess(k..j) = excess(i..j) = total`,
        // we can transform the query
        //
        // this idea has one subtlety, though.
        // Since we only store min for k in `i+1..=j`,
        // we would miss the case of `k = i`.
        // So we test explicitly for such case
        self.total == excess || self.contains_leading(self.total - excess)
    }
}

impl RmmTree {
    pub(crate) fn new(bp: AlignedBitSlice) -> RmmTree {
        let n_leaves = block_cap(bp.len(), BLOCK_SIZE);
        let n_nodes = NodeIndex::heap_size(n_leaves);

        let mut nodes = vec![
            Node {
                total: 0,
                min: 0,
                max: 0
            };
            n_nodes
        ];
        let first_leaf = NodeIndex(n_nodes - n_leaves);
        let mut leaves = nodes[first_leaf.0..].iter_mut();
        let mut chunks = bp.chunks_exact2(BLOCK_SIZE);
        let mut nbits = bp.len();
        while let Some(chunk) = chunks.next() {
            let leaf = leaves.next().unwrap();
            *leaf = Node::from_chunk(chunk, nbits);
            if nbits < BLOCK_SIZE {
                debug_assert!(chunks.remainder().is_empty());
                debug_assert!(chunks.next().is_none());
                break;
            }
            nbits -= BLOCK_SIZE;
        }
        if !chunks.remainder().is_empty() {
            let last = chunks.remainder();
            let leaf = leaves.next().unwrap();
            *leaf = Node::from_chunk(last, nbits);
        }
        assert!(leaves.next().is_none());

        if let Some(start) = first_leaf.parent() {
            assert!(first_leaf.level_index() == 0);

            testcase!(first_leaf.level_index() == 0);
            testcase!(first_leaf.level_index() == 1);
            testcase!(first_leaf.is_last_in_level());
            let last_leaf = first_leaf + (n_leaves - 1);
            let last = last_leaf.parent().unwrap();
            for node in NodeIndex::iter(start..=last).rev() {
                nodes[node] = Node::merge(node.get_children(&nodes));
            }

            testcase!(start.0 == 0);
            for node in NodeIndex::iter(NodeIndex(0)..start).rev() {
                nodes[node] = Node::merge(node.get_children(&nodes));
            }
        }

        RmmTree { nodes, first_leaf }
    }

    /// Forward search for next position `k` with `excess(index..k) = delta` up to a block boundary (here `index := range.start`).
    /// Returns block range that contains `k`.
    /// Adjusts the `delta` along the value.
    ///
    /// Expects `index` to be a multiple of block size.
    ///
    /// # Invariants
    ///
    /// Suppose `k` is the true forward position, `d1` and `d2` are delta values before and after the call.
    /// And let `x` be the returned value.
    /// Then we have:
    /// 1. `excess(index..k) = d1`
    /// 2. `excess(x..k) = d2`
    /// 3. `x <= k`
    /// 4. `x` is a multiple of block size.
    /// 5. `excess(index..x) = d1 - d2`
    pub(crate) fn find_first(
        &self,
        range: RangeFrom<usize>,
        delta: &mut i64,
    ) -> Option<Range<usize>> {
        // we search in two steps:
        // 1. We find a node which contains the answer (walk up)
        // 2. Then we find a child leaf, which contains the answer (walk down).

        // upwards search.
        // We maintain an invariant, that the current node down *not* contain the answer.
        // Specifically, we have `excess(node.end..k) = relative_excess`.
        // Thus we substract the total excess while we skip the nodes.
        let mut node = self.index_leaf(range.start)?;
        if self[node].contains_leading(*delta) {
            return Some(range.start..range.start + BLOCK_SIZE);
        } else {
            *delta -= self[node].total;
        }

        loop {
            // FIXME: the following is currently is not true: we only check for siblings
            //
            // we check for 1 next node, even if it is not a direct sibling
            // This adds constant extra work.
            // But actually improves our assymptotics in case where the answer is close.
            //
            // Cautions:
            // 1. Do not go to the next level - infinite loop
            // 2. Only check for 1 next node - linear time
            if let Some(sibling) = node.next_sibling() {
                node = sibling.in_bounds(self)?;
                if self[node].contains_leading(*delta) {
                    break;
                }
                *delta -= self[node].total;
            }
            node = node.parent()?;
        }

        // downwards search.
        // Here we have a node covering our answer.
        // So our invariant is that `excess(node.start..k) = relative_excess`.
        // Again, when we skip over nodes, we adjust the relative excess.
        loop {
            debug_assert!(self[node].contains_leading(*delta));
            if let Some(leaf) = self.leaf_index(node) {
                return Some(leaf..leaf + BLOCK_SIZE);
            }

            for child_idx in node.children() {
                let child = &self[child_idx];
                if child.contains_leading(*delta) {
                    node = child_idx;
                    break;
                }
                *delta -= child.total;
            }
        }
    }

    /// Backward search for prev position `k` with `excess(k..index) = delta` up to a block boundary (here `index := range.end`).
    /// Returns block range that contains `k`.
    /// Adjusts the `delta` along the value.
    ///
    /// Expects `index` to be a multiple of block size.
    ///
    /// # Invariants
    ///
    /// Suppose `k` is the true backward position, `d1` and `d2` are delta values before and after the call.
    /// And let `x` be the returned value.
    /// Then we have:
    /// 1. `excess(k..index) = d1`
    /// 2. `excess(k..x) = d2`
    /// 3. `k <= x`
    /// 4. `x` is a multiple of block size.
    /// 5. `excess(x..index) = d1 - d2`
    pub(crate) fn find_last(&self, range: RangeTo<usize>, delta: &mut i64) -> Option<Range<usize>> {
        let first_block_start = range.end.checked_sub(BLOCK_SIZE)?;
        let mut node = self.index_leaf(first_block_start)?;

        // upwards search.
        // Like in fwd_search we maintain invariant:
        // `excess(k..node.start) = relative_excess`.
        if self[node].contains_trailing(*delta) {
            return Some(first_block_start..range.end);
        } else {
            *delta -= self[node].total;
        }

        loop {
            // We check for a prev sibling.
            // See comments in `fwd_search`.
            if let Some(sibling) = node.prev_sibling() {
                node = sibling.in_bounds(self)?;
                if self[node].contains_trailing(*delta) {
                    break;
                }
                *delta -= self[node].total;
            }
            node = node.parent()?;
        }

        // downwards search
        loop {
            debug_assert!(self[node].contains_trailing(*delta));
            if let Some(leaf) = self.leaf_index(node) {
                return Some(leaf..leaf + BLOCK_SIZE);
            }

            for child_idx in node.children().rev() {
                let child = &self[child_idx];

                if child.contains_trailing(*delta) {
                    node = child_idx;
                    break;
                }
                *delta -= child.total;
            }
        }
    }

    fn leaf_index(&self, node: NodeIndex) -> Option<usize> {
        Some(node.0.checked_sub(self.first_leaf.0)? * BLOCK_SIZE)
    }

    fn index_leaf(&self, index: usize) -> Option<NodeIndex> {
        assert!(index.is_multiple_of(BLOCK_SIZE));
        let block_index = index / BLOCK_SIZE;
        NodeIndex(self.first_leaf.0 + block_index).in_bounds(self)
    }
}

impl ops::Index<NodeIndex> for RmmTree {
    type Output = Node;

    fn index(&self, index: NodeIndex) -> &Self::Output {
        &self.nodes[index.0]
    }
}

impl ops::IndexMut<NodeIndex> for RmmTree {
    fn index_mut(&mut self, index: NodeIndex) -> &mut Self::Output {
        &mut self.nodes[index.0]
    }
}

impl ops::Index<NodeIndex> for Vec<Node> {
    type Output = Node;

    fn index(&self, index: NodeIndex) -> &Self::Output {
        &self[index.0]
    }
}

impl ops::IndexMut<NodeIndex> for Vec<Node> {
    fn index_mut(&mut self, index: NodeIndex) -> &mut Self::Output {
        &mut self[index.0]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct NodeIndex(usize);

impl NodeIndex {
    const BRANCH: usize = 2;

    fn heap_size(leaves: usize) -> usize {
        let internal = leaves.next_power_of_two() - 1;
        internal + leaves
    }

    fn in_bounds(self, rmm: &RmmTree) -> Option<Self> {
        (self.0 < rmm.nodes.len()).then_some(self)
    }

    fn parent(self) -> Option<NodeIndex> {
        Some(NodeIndex(self.0.checked_sub(1)? / Self::BRANCH))
    }

    fn child(self, k: usize) -> NodeIndex {
        assert!(k < Self::BRANCH);
        NodeIndex(self.0 * Self::BRANCH + 1 + k)
    }

    fn children(self) -> impl DoubleEndedIterator<Item = NodeIndex> + ExactSizeIterator {
        (0..Self::BRANCH).map(move |k| self.child(k))
    }

    fn child_index(self) -> usize {
        self.0.saturating_sub(1) % Self::BRANCH
    }

    fn prev_sibling(self) -> Option<NodeIndex> {
        if self.child_index() > 0 {
            // index is at least 2
            Some(NodeIndex(self.0 - 1))
        } else {
            None
        }
    }

    fn next_sibling(self) -> Option<NodeIndex> {
        if self.0 > 0 && self.child_index() + 1 < Self::BRANCH {
            Some(NodeIndex(self.0 + 1))
        } else {
            None
        }
    }

    #[allow(unused)]
    fn prev_within_level(self) -> Option<NodeIndex> {
        let prev = NodeIndex(self.0.saturating_sub(1));
        if !prev.is_last_in_level() {
            Some(prev)
        } else {
            None
        }
    }

    #[allow(unused)]
    fn next_within_level(self) -> Option<NodeIndex> {
        if !self.is_last_in_level() {
            Some(NodeIndex(self.0 + 1))
        } else {
            None
        }
    }

    fn level_index(self) -> usize {
        self.0 - self.level_start().0
    }

    fn is_last_in_level(self) -> bool {
        (self.0 + 2).is_power_of_two()
    }

    fn level_start(self) -> NodeIndex {
        let start = NodeIndex((self.0 + 1).isolate_highest_one() - 1);
        debug_assert!(self.depth() == start.depth());
        start
    }

    #[allow(unused)]
    fn level_size(self) -> usize {
        1 << self.depth()
    }

    fn depth(self) -> usize {
        (self.0 + 1).ilog2() as usize
    }

    fn iter(range: impl RangeBounds<NodeIndex>) -> impl DoubleEndedIterator<Item = NodeIndex> {
        let start = match range.start_bound() {
            ops::Bound::Included(it) => it.0,
            ops::Bound::Excluded(it) => it.0 + 1,
            ops::Bound::Unbounded => 0,
        };
        let end = match range.end_bound() {
            ops::Bound::Included(it) => it.0 + 1,
            ops::Bound::Excluded(it) => it.0,
            ops::Bound::Unbounded => unimplemented!(),
        };
        (start..end).map(NodeIndex)
    }

    #[track_caller]
    fn get_children(self, nodes: &[Node]) -> &[Node] {
        let first = self.child(0).0;
        let last = (first + Self::BRANCH).min(nodes.len());
        &nodes[first..last]
    }
}

impl std::ops::Add<usize> for NodeIndex {
    type Output = NodeIndex;

    fn add(self, rhs: usize) -> Self::Output {
        NodeIndex(self.0 + rhs)
    }
}

#[test]
fn node_index_accessors() {
    let levels: &[_] = &[0..=0, 1..=2, 3..=6, 7..=14, 15..=30];

    macro_rules! check {
        ($node:ident.$meth:ident() == $expected:expr) => {
            let actual = $node.$meth();
            if actual != $expected {
                panic!(
                    "{:?}.{}() = {:?}, expected {:?}",
                    $node,
                    stringify!($meth),
                    actual,
                    $expected
                );
            }
        };
    }

    for (level, nodes) in levels.iter().enumerate() {
        let mut iter = nodes.clone().map(NodeIndex).peekable();
        let first = iter.peek().copied().unwrap();
        let mut prev = None;
        let mut idx = 0;
        let mut parent = first.parent().unwrap_or(NodeIndex(0));
        let mut child_idx = 0;
        while let Some(node) = iter.next() {
            check!(node.depth() == level);
            check!(node.level_size() == *nodes.end() + 1 - *nodes.start());

            check!(node.level_index() == idx);
            check!(node.level_start() == first);

            if let Some(p) = node.parent() {
                if parent != p {
                    assert_eq!(parent.0 + 1, p.0);
                    child_idx = 0;
                    parent = p;
                }
                assert_eq!(parent.depth(), level - 1);
                check!(node.child_index() == child_idx);
                assert_eq!(parent.child(child_idx), node);
                child_idx += 1;
            } else {
                assert!(level == 0);
            }

            check!(node.is_last_in_level() == iter.peek().is_none());
            check!(node.prev_within_level() == prev);
            check!(node.next_within_level() == iter.peek().copied());

            prev = Some(node);
            idx += 1;
        }
    }
}
