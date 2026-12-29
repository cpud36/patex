use core::fmt;
use std::ops::{self, Range};

use crate::bitvec::{AlignedBitSlice, BitIter};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExcessPosition {
    pub(crate) excess: i64,
    pub(crate) pos: usize,
}

impl fmt::Debug for ExcessPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            write!(f, "none@{}", self.pos)
        } else {
            write!(f, "{:+}@{}", self.excess, self.pos)
        }
    }
}

impl ExcessPosition {
    pub(crate) const fn new_empty(pos: usize) -> ExcessPosition {
        ExcessPosition {
            excess: i64::MAX,
            pos,
        }
    }

    fn is_empty(&self) -> bool {
        self.excess == i64::MAX
    }

    pub(crate) const fn update_min(&mut self, cur: ExcessPosition) {
        if cur.excess < self.excess {
            *self = cur;
        }
    }
}

impl ops::Add for ExcessPosition {
    type Output = ExcessPosition;

    fn add(self, rhs: Self) -> Self::Output {
        ExcessPosition {
            excess: self.excess + rhs.excess,
            pos: self.pos + rhs.pos,
        }
    }
}

/// Finds finds first index `k in range`, such that `excess(index..=k) = delta` where `index = range.start`, does not consider the index itself.
pub(crate) fn find_first(
    bp: AlignedBitSlice,
    range: Range<usize>,
    excess: &mut i64,
) -> Option<usize> {
    let mut cur = ExcessPosition {
        excess: *excess,
        pos: range.start,
    };
    let mut bits = bp.slice(range.clone()).iter();
    // TODO: swar/simd/lut
    let found = find_first_naive(&mut bits, &mut cur);
    *excess = cur.excess;
    found.then_some(cur.pos)
}

/// Finds finds last(closest) index `k in range`, such that `excess(k..=index) = delta` where `index = range.end`.
pub(crate) fn find_last(
    bp: AlignedBitSlice,
    range: Range<usize>,
    excess: &mut i64,
) -> Option<usize> {
    let mut cur = ExcessPosition {
        excess: *excess,
        pos: range.end,
    };
    let mut bits = bp.slice(range.clone()).iter();
    // TODO: swar/simd/lut
    let found = find_last_naive(&mut bits, &mut cur);
    *excess = cur.excess;
    found.then_some(cur.pos)
}

fn find_first_naive(bits: &mut BitIter, cur: &mut ExcessPosition) -> bool {
    for bit in bits {
        cur.excess -= (bit as i64) * 2 - 1;
        if cur.excess == 0 {
            return true;
        }
        cur.pos += 1;
    }
    false
}

fn find_last_naive(bits: &mut BitIter, cur: &mut ExcessPosition) -> bool {
    for bit in bits.rev() {
        cur.pos -= 1;
        cur.excess -= (bit as i64) * 2 - 1;
        if cur.excess == 0 {
            return true;
        }
    }
    false
}
