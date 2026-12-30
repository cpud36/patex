use std::ops::Range;

use fearless_simd::{Select, Simd, SimdBase, SimdMask};

#[inline(always)]
#[rustfmt::skip]
pub(crate) fn prefix_sum<S: Simd, T: SimdBase<S>>(mut v: T) -> T {
    let zero = T::Element::default();
    if T::LEN > 1 { v += v.shift_elements_right::<1>(zero); }
    if T::LEN > 2 { v += v.shift_elements_right::<2>(zero); }
    if T::LEN > 4 { v += v.shift_elements_right::<4>(zero); }
    if T::LEN > 8 { v += v.shift_elements_right::<8>(zero); }
    if T::LEN > 16 { v += v.shift_elements_right::<16>(zero); }
    if T::LEN > 32 { v += v.shift_elements_right::<32>(zero); }
    assert!(T::LEN <= 64, "unsupported len={}", T::LEN);
    v
}

#[inline(always)]
pub(crate) fn select_range<S: Simd, T: SimdBase<S>>(
    value: T,
    range: Range<usize>,
    default: T::Element,
) -> T {
    assert!(range.start <= range.end && range.end <= T::LEN);
    let simd = value.token();
    let mask = range_mask(range);
    let mask = T::Mask::from_bitmask(simd, mask);
    mask.select(value, T::splat(simd, default))
}

#[inline(always)]
pub(crate) const fn range_mask(range: Range<usize>) -> u64 {
    let full = (1 << range.end) - 1;
    (full << range.start) & full
}

/// Returns the index of the first set lane in the mask.
/// Assumes there is at least one lane set.
#[inline(always)]
pub(crate) fn first_set<S: Simd, M: SimdMask<S>>(mask: M) -> usize {
    let bits = mask.to_bitmask();
    debug_assert!(bits != 0);
    bits.trailing_zeros() as usize
}

/// Like [`first_set`], but for `a.combine(b)`.
///
/// This is usefull, in case `SimdCombine` is not available.
#[inline(always)]
pub(crate) fn first_set2<S: Simd, M: SimdMask<S>>(a: M, b: M) -> usize {
    if M::LEN < 32 {
        let bits = a.to_bitmask() + (b.to_bitmask() << M::LEN);
        debug_assert!(bits != 0);
        return bits.trailing_zeros() as usize;
    }
    if a.to_bitmask() != 0 {
        first_set(a)
    } else {
        M::LEN + first_set(b)
    }
}
