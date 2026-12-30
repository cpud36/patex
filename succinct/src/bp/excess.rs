use core::fmt;
use std::ops;

use fearless_simd::{Simd, SimdBase, SimdInt, SimdInto, SimdMask};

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

    pub(crate) const fn update_max(&mut self, cur: ExcessPosition) {
        if self.excess < cur.excess {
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

pub(crate) fn lut_total<S: Simd, T>(nibbles: T) -> T::Signed
where
    T: SimdBase<S, Element = u8> + SimdInt<S> + SimdInto<T::Bytes, S>,
{
    debug_assert!(only_lo_nibbles(nibbles), "expects only lo nibbles to set");
    let simd = nibbles.token();
    let lut = T::from_fn(simd, |v| scalar_byte_excess(v as u8, 4) as u8);
    lut.swizzle_dyn(nibbles).cast_signed()
}

pub(crate) fn lut_min<S: Simd, T>(nibbles: T) -> T::Signed
where
    T: SimdBase<S, Element = u8> + SimdInt<S> + SimdInto<T::Bytes, S>,
{
    debug_assert!(only_lo_nibbles(nibbles), "expects only lo nibbles to set");
    let simd = nibbles.token();
    let lut = T::from_fn(simd, |v| scalar_byte_min(v as u8, 4).excess as u8);
    lut.swizzle_dyn(nibbles).cast_signed()
}

#[expect(unused)]
pub(crate) fn lut_max<S: Simd, T>(nibbles: T) -> T::Signed
where
    T: SimdBase<S, Element = u8> + SimdInt<S> + SimdInto<T::Bytes, S>,
{
    debug_assert!(only_lo_nibbles(nibbles), "expects only lo nibbles to set");
    let simd = nibbles.token();
    let lut = T::from_fn(simd, |v| scalar_byte_max(v as u8, 4).excess as u8);
    lut.swizzle_dyn(nibbles).cast_signed()
}

pub(crate) fn lut_minpos(nibble: u8) -> usize {
    let lut: [u8; 16] = std::array::from_fn(|v| scalar_byte_min(v as u8, 4).pos as u8);
    lut[nibble as usize] as usize
}

#[expect(unused)]
pub(crate) fn lut_maxpos(nibble: u8) -> usize {
    let lut: [u8; 16] = std::array::from_fn(|v| scalar_byte_max(v as u8, 4).pos as u8);
    lut[nibble as usize] as usize
}

fn only_lo_nibbles<S: Simd, T>(nibbles: T) -> bool
where
    T: SimdBase<S, Element = u8> + SimdInt<S>,
{
    (nibbles & 0xF0).simd_ne(0).to_bitmask() == 0
}

const fn scalar_byte_excess(v: u8, len: usize) -> i8 {
    scalar_byte_range(v, len).2
}

const fn scalar_byte_min(v: u8, len: usize) -> ExcessPosition {
    scalar_byte_range(v, len).0
}

const fn scalar_byte_max(v: u8, len: usize) -> ExcessPosition {
    scalar_byte_range(v, len).1
}

const fn scalar_byte_range(mut v: u8, len: usize) -> (ExcessPosition, ExcessPosition, i8) {
    assert!(len <= 8);
    let mut excess = 0;
    let mut min = ExcessPosition::new_empty(0);
    let mut max = ExcessPosition::new_empty(0);
    let mut pos = 0;
    while pos < len {
        let bit = v & 1;
        pos += 1;
        excess += (bit as i8 * 2) - 1;
        v >>= 1;
        let cur = ExcessPosition {
            excess: excess as i64,
            pos,
        };
        min.update_min(cur);
        max.update_max(cur);
    }
    let cur = ExcessPosition {
        excess: excess as i64,
        pos: len,
    };
    min.update_min(cur);
    max.update_max(cur);
    (min, max, excess)
}
