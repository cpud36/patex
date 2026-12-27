use patex_succinct::RankSelect;
use patex_succinct_support::rank::{
    CheckedRankSelect, full_check, full_test_bits, full_test_rs, replicate,
};

#[test]
fn simple_usage() {
    let rs = CheckedRankSelect::parse("0001 0100");

    assert_eq!(rs.is1(3), true);
    assert_eq!(rs.is0(5), false);
    assert_eq!(rs.rank1(..4), 1);
    assert_eq!(rs.select1(1), 5);
    assert_eq!(rs.successor1(3), Some(5));
    assert_eq!(rs.predecessor1(3), None);
}

#[test]
fn smoke_full() {
    full_check("0001 1000");
}

#[test]
fn empty() {
    full_check("");
}

#[test]
fn single_bit() {
    full_check("1");
}

#[test]
fn bit_order() {
    full_check("10");
    full_check("01");
    full_check("101");
    full_check("010");
}

#[test]
fn all_ones() {
    full_check("1111 1111");
    full_check("1111");
}

#[test]
fn block_size() {
    full_test_bits(replicate(0b0, 1, 512));
    full_test_bits(replicate(0b1, 1, 512));
    full_test_bits(replicate(0b10, 2, 512));
}

#[test]
fn block_size_minus1() {
    full_test_bits(replicate(0b0, 1, 511));
    full_test_bits(replicate(0b1, 1, 511));
    full_test_bits(replicate(0b10, 2, 511));
}

#[test]
fn block_size_plus1() {
    full_test_bits(replicate(0b0, 1, 513));
    full_test_bits(replicate(0b1, 1, 513));
    full_test_bits(replicate(0b10, 2, 513));
}

#[test]
fn super_size() {
    full_test_bits(replicate(0b0, 1, 8192));
    full_test_bits(replicate(0b1, 1, 8192));
    full_test_bits(replicate(0b10, 2, 8192));
}

#[test]
fn super_size_plus1() {
    full_test_bits(replicate(0b0, 1, 8193));
    full_test_bits(replicate(0b1, 1, 8193));
    full_test_bits(replicate(0b10, 2, 8193));
}

#[test]
fn super_size_minus1() {
    full_test_bits(replicate(0b0, 1, 8191));
    full_test_bits(replicate(0b1, 1, 8191));
    full_test_bits(replicate(0b10, 2, 8191));
}

#[test]
fn arbitrary() {
    arbtest::arbtest(|u| {
        let data = u.arbitrary()?;
        let rs = RankSelect::from_bits(data);
        full_test_rs(&rs);
        Ok(())
    });
}
