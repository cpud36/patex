use std::ops::{Range, RangeBounds, RangeFrom};

use fearless_simd::prelude::*;
use fearless_simd::{Level, dispatch, mask8x16, u8x16};

use crate::bitvec::AlignedBitSlice;
use crate::bitvec::BitIter;

use super::ExcessPosition;

/// Find minimum excess position k in `cur..end`, such that `excess(start..k)` is minimal. (start := cur + skip)
///
/// Specifically, it computes excess in `cur..end`.
/// Among these excess values finds minimal one.
/// But, does not consider first `skip` positions for the minimum.
///
/// Updates:
/// 1. cur to be total excess after traversing `cur..end`
/// 2. best_min to be the minimum position (and value, like `cur`).
///
/// Notes:
/// 1. Although we minimize `excess(start..k)`, the best contains value `excess(cur..k)`.
/// 2. Might return `k = start` (with possibly non-zero excess).
/// 3. In this doc `cur` usually means the starting position of cur.
pub(crate) fn range_min(
    bp: AlignedBitSlice,
    skip: usize,
    end: usize,
    cur: &mut ExcessPosition,
    best_min: &mut ExcessPosition,
) {
    assert!(cur.pos + skip <= end);
    let mut bits = bp.slice(cur.pos..end).iter();
    if bits.len() >= 128 {
        let level = Level::new();
        dispatch!(level, s => simd(s, &mut bits, skip, cur, best_min));
    } else {
        naive(&mut bits, skip, cur, best_min);
    }
    assert!(bits.next().is_none());
}

/// Naive, bit by bit implementation of [`range_min`].
fn naive(bits: &mut BitIter, skip: usize, cur: &mut ExcessPosition, best_min: &mut ExcessPosition) {
    skip_prefix(bits, skip, cur, best_min);
    update_naive(bits, cur, best_min);
}

/// Traverses first skip positions and updates current excess.
/// Initializes best_min.
fn skip_prefix(
    bits: &mut BitIter,
    skip: usize,
    cur: &mut ExcessPosition,
    best_min: &mut ExcessPosition,
) {
    for bit in bits.take(skip) {
        cur.pos += 1;
        cur.excess += (bit as i64) * 2 - 1;
    }
    // we need to consider `k = start`
    // in this case, base_min is set to position just before the first active one.
    // this is done here.
    best_min.update_min(*cur);
}

/// Naive, bit by bit implementation of [`range_min`] with `skip = 0`.
fn update_naive(bits: &mut BitIter, cur: &mut ExcessPosition, best_min: &mut ExcessPosition) {
    for bit in bits {
        cur.pos += 1;
        cur.excess += (bit as i64) * 2 - 1;
        best_min.update_min(*cur);
    }
}

/// Computes [`range_min`] using simd.
#[inline(always)]
fn simd<S: Simd>(
    simd: S,
    bits: &mut BitIter,
    skip: usize,
    cur: &mut ExcessPosition,
    best_min: &mut ExcessPosition,
) {
    if skip > 0 {
        // our first chunk is partial
        // so we use special processing here
        if let Some(word) = bits.next_chunk(simd) {
            let word: u8x16<S> = word;
            let (min, total) = word_range_min(simd, word, skip - 1..);
            debug_assert!(skip <= min.pos);
            best_min.update_min(*cur + min);

            cur.excess += total;
            cur.pos += 128;
        } else {
            skip_prefix(bits, skip, cur, best_min);
        }
    } else {
        // we don't skip here, so we must initialize best_min
        // see comment in range_min_skip_prefix for details why this is needed.
        best_min.update_min(*cur);
    }

    // these chunks are whole, so just process them as is
    while let Some(word) = bits.next_chunk(simd) {
        // using u8x16 seems to be faster, even if avx is available
        let word: u8x16<S> = word;
        let (min, total) = word_range_min(simd, word, ..);
        best_min.update_min(*cur + min);
        cur.excess += total;
        cur.pos += 128;
    }

    update_naive(bits, cur, best_min);
}

/// Finds minimum excess within a word. Only considers positions specified by range.
/// Returns the minimum excess and a total excess within this word.
///
/// Usually used as `word_range_min(simd, word, ..)`.
///
/// We use generics for range here, to generate separate copies for `..` and `a..`.
/// It is expected to improve perf on large ranges.
#[inline(always)]
fn word_range_min<S: Simd, T>(
    simd: S,
    word: T,
    range: impl RangeBounds<usize>,
) -> (ExcessPosition, i64)
where
    T: SimdBase<S, Element = u8> + SimdInt<S> + SimdInto<T::Bytes, S>,
{
    use crate::normalize_range;

    let lut_delta = T::from_fn(simd, |v| scalar_byte_excess(v as u8, 4) as u8);
    let lut_min = T::from_fn(simd, |v| scalar_byte_min(v as u8, 4).excess as u8);
    let lut_minpos = T::from_fn(simd, |v| scalar_byte_min(v as u8, 4).pos as u8);

    let active_range = normalize_range(range, 0..128);
    let active_bytes = {
        // assert!(active_range.start.is_multiple_of(8));
        assert!(active_range.end.is_multiple_of(8));

        let a = (active_range.start + 7) / 8;
        let b = active_range.end / 8;
        a..b
    };

    let lo_nibbles = word & 0x0F;
    let hi_nibbles = (word >> 4) & 0x0F;

    let lo_delta = lut_delta.swizzle_dyn(lo_nibbles).cast_signed();
    let hi_delta = lut_delta.swizzle_dyn(hi_nibbles).cast_signed();
    let byte_delta = lo_delta + hi_delta;
    let byte_prefix = prefix_sum(byte_delta);
    let byte_prefix1 = byte_prefix.shift_elements_right::<1>(0);
    // FIXME: this can overflow on a all 1s chunk
    //        we should figure something out here..
    // let excess = byte_prefix.to_array()[15] as i64;
    // cast u64 gives the same performance
    let excess = word.count_ones().reduce_sum() as i64 * 2 - 128;

    let lo_byte_min = lut_min.swizzle_dyn(lo_nibbles).cast_signed();
    let hi_byte_min = lut_min.swizzle_dyn(hi_nibbles).cast_signed();
    let lo_min = byte_prefix1 + lo_byte_min;
    let hi_min = byte_prefix1 + lo_delta + hi_byte_min;

    let lo_cand = select_range(lo_min, active_bytes.clone(), i8::MAX);
    let hi_cand = select_range(hi_min, active_bytes.clone(), i8::MAX);
    let local_min = lo_cand.min(hi_cand).reduce_min();

    if !active_range.start.is_multiple_of(8) {
        let byte_idx = active_range.start / 8;
        let (min, bit) = byte_range_min(simd, word[byte_idx], active_range.start % 8..);
        let min = byte_prefix1[byte_idx] + min;
        if min <= local_min {
            let ep = ExcessPosition {
                excess: min as i64,
                pos: byte_idx * 8 + bit + 1,
            };
            return (ep, excess);
        }
    }

    let nibble_index = {
        let (a, b) = lo_cand.interleave(hi_cand);
        let a = a.simd_eq(local_min);
        let b = b.simd_eq(local_min);
        first_set2(a, b)
    };
    debug_assert!(
        active_range.contains(&(nibble_index * 4)),
        "active range {active_range:?} nibble_index={nibble_index} local_min={local_min}\nlo_min={lo_min:?} hi_min={hi_min:?}\nlo_candidates={lo_cand:?} hi_candidates={hi_cand:?}\nactive_bytes={active_bytes:?}"
    );
    let nibble = word[nibble_index / 2] >> ((nibble_index % 2) * 4) & 0x0f;
    (
        ExcessPosition {
            excess: local_min as i64,
            pos: nibble_index * 4 + lut_minpos[nibble as usize] as usize,
        },
        excess,
    )
}

#[inline(always)]
fn byte_range_min<S: Simd>(simd: S, byte: u8, active_bits: RangeFrom<usize>) -> (i8, usize) {
    let byte = mask8x16::from_bitmask(simd, byte as u64).to_vector();
    let shifts = -1 - byte * 2;
    let sums = prefix_sum(shifts);
    let active_sums = select_range(sums, active_bits.start..8, i8::MAX);
    let min = active_sums.reduce_min();
    let bit = first_set(active_sums.simd_eq(min));
    (min, bit)
}

#[inline(always)]
#[rustfmt::skip]
fn prefix_sum<S: Simd, T: SimdBase<S>>(mut v: T) -> T {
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
fn select_range<S: Simd, T: SimdBase<S>>(value: T, range: Range<usize>, default: T::Element) -> T {
    assert!(range.start <= range.end && range.end <= T::LEN);
    let simd = value.token();
    let mask = range_mask(range);
    let mask = T::Mask::from_bitmask(simd, mask);
    mask.select(value, T::splat(simd, default))
}

const fn range_mask(range: Range<usize>) -> u64 {
    let full = (1 << range.end) - 1;
    (full << range.start) & full
}

/// Returns the index of the first set lane in the mask.
/// Assumes there is at least one lane set.
fn first_set<S: Simd, M: SimdMask<S>>(mask: M) -> usize {
    let bits = mask.to_bitmask();
    debug_assert!(bits != 0);
    bits.trailing_zeros() as usize
}

fn first_set2<S: Simd, M: SimdMask<S>>(a: M, b: M) -> usize {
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

const fn scalar_byte_excess(v: u8, len: usize) -> i8 {
    scalar_byte_range_min(v, len).1
}

const fn scalar_byte_min(v: u8, len: usize) -> ExcessPosition {
    scalar_byte_range_min(v, len).0
}

const fn scalar_byte_range_min(mut v: u8, len: usize) -> (ExcessPosition, i8) {
    assert!(len <= 8);
    let mut excess = 0;
    let mut best = ExcessPosition::new_empty(0);
    let mut pos = 0;
    while pos < len {
        let bit = v & 1;
        pos += 1;
        excess += (bit as i8 * 2) - 1;
        v >>= 1;
        best.update_min(ExcessPosition {
            excess: excess as i64,
            pos,
        });
    }
    best.update_min(ExcessPosition {
        excess: excess as i64,
        pos: len,
    });
    (best, excess)
}
