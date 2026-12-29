use core::fmt;
use std::ops;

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
