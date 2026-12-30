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
    fn children(&self, u: &mut arbitrary::Unstructured<'_>, max: u32) -> arbitrary::Result<u32> {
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
