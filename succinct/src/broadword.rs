use std::ops;

pub(crate) fn select1(value: u64, rank: usize) -> usize {
    select1::select1(value, rank)
}

mod select1 {
    use super::u8x8;

    pub(crate) fn select1(value: u64, rank: usize) -> usize {
        cfg_select! {
            all(
                any(target_arch = "x86_64", target_arch = "x86"),
                target_feature = "bmi2"
            ) => unsafe { select_pdep(value, rank) },
            any(target_arch = "x86_64", target_arch = "x86") => {
                if has_fast_pdep::has_fast_pdep() {
                    return unsafe { select_pdep(value, rank) };
                }
                select1_soft(value, rank as u8)
            }
            _ => select1_soft(value, rank as u8),
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "bmi2")]
    fn select_pdep(value: u64, rank: usize) -> usize {
        use core::arch::x86_64::_pdep_u64;
        _pdep_u64(1 << rank, value).trailing_zeros() as usize
    }

    #[cfg(target_arch = "x86")]
    #[target_feature(enable = "bmi2")]
    fn select_pdep(value: u64, rank: usize) -> usize {
        #[target_feature(enable = "bmi2")]
        fn select_pdep_u32(value: u32, rank: usize) -> usize {
            use core::arch::x86::_pdep_u32;
            _pdep_u32(1 << rank, value).trailing_zeros() as usize
        }

        let lo = value as u32;
        let hi = (value >> 32) as u32;
        if let Some(rank) = rank.checked_sub(lo.count_ones() as usize) {
            32 + select_pdep_u32(hi, rank)
        } else {
            select_pdep_u32(lo, rank)
        }
    }

    fn select1_soft(value: u64, rank: u8) -> usize {
        let word = u8x8::from_repr(value);
        let count_psum = word.count_ones().prefix_sum();
        let index = count_psum.insertion_point(rank) * 8;
        let byte_rank = (count_psum << 8).by_bitidx(index);
        index as usize + select1_byte(word.by_bitidx(index), rank - byte_rank) as usize
    }

    fn select1_byte(value: u8, rank: u8) -> u8 {
        let mask = u8x8::from_repr(0x8040_2010_0804_0201);
        let bit_ranks = (u8x8::splat(value) & mask).non_zero().prefix_sum();
        bit_ranks.insertion_point(rank)
    }
}

#[derive(Clone, Copy)]
#[allow(non_camel_case_types)]
struct u8x8(u64);

impl std::fmt::Debug for u8x8 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (idx, &b) in self.0.to_le_bytes().iter().enumerate() {
            if idx % 2 == 0 && idx > 0 {
                write!(f, "_")?;
            }
            write!(f, "{:02x}", b)?;
        }
        Ok(())
    }
}

impl u8x8 {
    fn from_repr(value: u64) -> u8x8 {
        u8x8(value)
    }

    #[expect(unused)]
    fn repr(self) -> u64 {
        self.0
    }

    fn splat(value: u8) -> u8x8 {
        u8x8((value as u64).wrapping_mul(0x0101_0101_0101_0101))
    }

    fn by_bitidx(self, bitidx: u8) -> u8 {
        (self.0 >> bitidx) as u8
    }

    fn count_ones(self) -> u8x8 {
        // computes popcount via word & word
        let mut x = self;
        // the first one computes the
        x = x - ((x >> 1) & 0b01010101);
        x = (x & 0b00110011) + ((x >> 2) & 0b00110011);
        x = (x + (x >> 4)) & 0b00001111;
        x
    }

    fn cmul(self, rhs: u8x8) -> u8x8 {
        u8x8(self.0.wrapping_mul(rhs.0))
    }

    fn prefix_sum(self) -> u8x8 {
        self.cmul(u8x8::splat(0x01))
    }

    fn sum(self) -> u8 {
        (self.prefix_sum() >> 56).0 as u8
    }

    fn le(self, rhs: u8x8) -> u8x8 {
        let a = self & 0x7f;
        let b = rhs | 0x80;

        let carry = ((b - a) ^ self ^ rhs) & 0x80;
        carry >> 7
    }

    fn non_zero(self) -> u8x8 {
        let dec = (self | 0x80) - u8x8::splat(0x01);
        let carry = (self | dec) & 0x80;
        carry >> 7
    }

    fn insertion_point(self, index: u8) -> u8 {
        self.le(u8x8::splat(index)).sum()
    }
}

impl ops::Add for u8x8 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        u8x8(self.0.wrapping_add(rhs.0))
    }
}
impl ops::AddAssign for u8x8 {
    fn add_assign(&mut self, rhs: Self) {
        *self = *self + rhs;
    }
}
impl ops::Sub for u8x8 {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        u8x8(self.0.wrapping_sub(rhs.0))
    }
}
impl ops::SubAssign for u8x8 {
    fn sub_assign(&mut self, rhs: Self) {
        *self = *self - rhs;
    }
}
impl ops::BitAnd for u8x8 {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        u8x8(self.0 & rhs.0)
    }
}
impl ops::BitAnd<u8> for u8x8 {
    type Output = Self;

    fn bitand(self, rhs: u8) -> Self::Output {
        self & u8x8::splat(rhs)
    }
}
impl ops::BitOr for u8x8 {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        u8x8(self.0 | rhs.0)
    }
}
impl ops::BitOr<u8> for u8x8 {
    type Output = Self;

    fn bitor(self, rhs: u8) -> Self::Output {
        self | u8x8::splat(rhs)
    }
}
impl ops::BitXor for u8x8 {
    type Output = Self;

    fn bitxor(self, rhs: Self) -> Self::Output {
        u8x8(self.0 ^ rhs.0)
    }
}
impl ops::Shr<usize> for u8x8 {
    type Output = Self;

    fn shr(self, rhs: usize) -> Self::Output {
        u8x8(self.0 >> rhs)
    }
}
impl ops::Shl<usize> for u8x8 {
    type Output = Self;

    fn shl(self, rhs: usize) -> Self::Output {
        u8x8(self.0 << rhs)
    }
}
