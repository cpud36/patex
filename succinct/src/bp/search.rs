use std::ops::Range;

use crate::bitvec::{AlignedBitSlice, BitIter};

use super::ExcessPosition;

/// Finds finds first index `k in range`, such that `excess(index..=k) = delta` where `index = range.start`, does not consider the index itself.
pub(crate) fn first(bp: AlignedBitSlice, range: Range<usize>, excess: &mut i64) -> Option<usize> {
    let mut cur = ExcessPosition {
        excess: *excess,
        pos: range.start,
    };
    let mut bits = bp.slice(range.clone()).iter();
    // TODO: swar/simd/lut
    let found = first_naive(&mut bits, &mut cur);
    *excess = cur.excess;
    found.then_some(cur.pos)
}

/// Finds finds last(closest) index `k in range`, such that `excess(k..=index) = delta` where `index = range.end`.
pub(crate) fn last(bp: AlignedBitSlice, range: Range<usize>, excess: &mut i64) -> Option<usize> {
    let mut cur = ExcessPosition {
        excess: *excess,
        pos: range.end,
    };
    let mut bits = bp.slice(range.clone()).iter();
    // TODO: swar/simd/lut
    let found = last_naive(&mut bits, &mut cur);
    *excess = cur.excess;
    found.then_some(cur.pos)
}

fn first_naive(bits: &mut BitIter, cur: &mut ExcessPosition) -> bool {
    for bit in bits {
        cur.excess -= (bit as i64) * 2 - 1;
        if cur.excess == 0 {
            return true;
        }
        cur.pos += 1;
    }
    false
}

fn last_naive(bits: &mut BitIter, cur: &mut ExcessPosition) -> bool {
    for bit in bits.rev() {
        cur.pos -= 1;
        cur.excess -= (bit as i64) * 2 - 1;
        if cur.excess == 0 {
            return true;
        }
    }
    false
}
