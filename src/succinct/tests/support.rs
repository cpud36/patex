#![allow(missing_docs)]

use std::fmt;

use super::succinct::{BitVec, RankSelect};

#[track_caller]
pub fn parse_rs(s: &str) -> RankSelect {
    let rs = RankSelect::from_bits(s.parse().unwrap());
    let actual = format!("{rs:?}");
    assert!(clean(&actual) == clean(s), "parsed {s} into {actual}");

    fn clean(s: &str) -> String {
        s.replace(['_', '[', ']', ' '], "")
    }

    rs
}

#[track_caller]
pub fn full_check(s: &str) {
    let rs = parse_rs(s);
    full_test_rs(&rs);
}

#[track_caller]
pub fn full_test_bits(bits: BitVec) {
    full_test_rs(&RankSelect::from_bits(bits));
}

#[track_caller]
pub fn full_test_rs(rs: &RankSelect) {
    let mut total_ones = 0;
    let mut pred1 = None;
    // successor1 ignores first bit, so we have to manually specify it
    let mut succ1 = rs.is1(0).then_some(0).or(rs.successor1(0));
    assert!(rs.rank1(..0) == total_ones);
    assert!(rs.select1(total_ones) == succ1.unwrap_or(rs.len()));
    for (idx, bit) in rs.data.iter().enumerate() {
        assert!(bit <= 1);
        assert!(rs.rank1(..idx) == total_ones);
        assert!(rs.predecessor1(idx) == pred1);

        if bit == 1 {
            assert!(succ1 == Some(idx));
            pred1 = Some(idx);
            succ1 = rs.successor1(idx);
            total_ones += 1;
            assert!(rs.select1(total_ones) == succ1.unwrap_or(rs.len()));
        } else {
            assert!(rs.successor1(idx) == succ1);
        }
    }
    assert!(succ1.is_none());
    assert!(total_ones == rs.count1());
    // test for out of bounds
    assert!(rs.rank1(..rs.len()) == total_ones);
    assert!(rs.rank1(..rs.len() + 1) == total_ones);
    assert!(rs.select1(total_ones) == rs.len());
    assert!(rs.select1(total_ones + 1) == rs.len());
}

/// Replicates a value in big-endian
pub fn replicate(value: u64, nbits: usize, len: usize) -> BitVec {
    assert!(nbits > 0);
    let mut iter = (0..).flat_map(|_| {
        (0..nbits)
            .rev()
            .map(|i| (value >> i) & 1)
            .map(|it| it as u8)
    });
    let mut bits = BitVec::with_capacity(len);
    while bits.len() < len {
        bits.push(iter.next().unwrap());
    }
    assert!(bits.len() == len);
    bits
}

pub struct CheckedRankSelect {
    rs: RankSelect,
    vs: vers_vecs::RsVec,
}

impl fmt::Debug for CheckedRankSelect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (idx, (x, y)) in self.rs.data.iter().zip(self.vs.iter()).enumerate() {
            if idx > 0 && idx.is_multiple_of(8) {
                write!(f, "_")?;
            }
            let c = match (x != 0, y != 0) {
                (true, true) => '1',
                (false, false) => '0',
                (true, false) => 'A',
                (false, true) => 'B',
            };
            write!(f, "{c}")?;
        }
        Ok(())
    }
}

impl Eq for CheckedRankSelect {}

impl PartialEq for CheckedRankSelect {
    fn eq(&self, other: &Self) -> bool {
        self.rs == other.rs
    }
}

macro_rules! check {
    ($self:ident.rs.$f:ident($($args:expr),* $(,)?), $vs:expr) => {{
        let vs = $vs;
        let rs = $self.rs.$f($($args),*);
        if vs != rs {
            let args = vec![$(format!("{:?}", $args)),*].join(", ");
            panic!(
                "behaviour difference on {}({}): rs={rs:?} vs={vs:?}\n\tbits=[{:?}]\n\tnote: A, B - bit present only in rs/vs",
                stringify!($f), args, $self
            );
        }
        rs
    }};
}

impl CheckedRankSelect {
    pub fn parse(s: &str) -> CheckedRankSelect {
        CheckedRankSelect::new(parse_rs(s))
    }

    pub fn new(rs: RankSelect) -> CheckedRankSelect {
        let bits = vers_vecs::BitVec::from_bool_iter(rs.data.iter().map(|it| it != 0));
        CheckedRankSelect {
            rs,
            vs: vers_vecs::RsVec::from_bit_vec(bits),
        }
    }

    /// Returns if the entry at idx is `1`
    pub fn is1(&self, index: usize) -> bool {
        check!(self.rs.is1(index), self.vs.get(index) == Some(1))
    }

    /// Returns if the entry at idx is `0`
    pub fn is0(&self, index: usize) -> bool {
        check!(self.rs.is0(index), self.vs.get(index) != Some(1))
    }

    /// Returns the number of 1s in given range
    ///
    /// On out of bounds returns the total number of 1s.
    pub fn rank1(&self, range: std::ops::RangeTo<usize>) -> usize {
        check!(self.rs.rank1(range), self.vs.rank1(range.end))
    }

    /// Returns insert position of the nth 1-bit.
    ///
    /// That is a bit with given rank, or returns the len if the rank is too large.
    pub fn select1(&self, rank: usize) -> usize {
        check!(self.rs.select1(rank), self.vs.select1(rank))
    }

    /// Finds index of the next 1-bit.
    pub fn successor1(&self, idx: usize) -> Option<usize> {
        check!(
            self.rs.successor1(idx),
            self.vs.successor1(idx).map(|it| it as usize)
        )
    }

    /// Finds index of the prev 1-bit.
    pub fn predecessor1(&self, idx: usize) -> Option<usize> {
        check!(
            self.rs.predecessor1(idx),
            self.vs.predecessor1(idx).map(|it| it as usize)
        )
    }
}
