#![no_main]

use arbitrary::Unstructured;
use libfuzzer_sys::fuzz_target;
use patex::succinct_fuzz::{self as succinct, support};

fuzz_target!(|data: &[u8]| {
    // fuzzed code goes here
    let mut rng = Unstructured::new(data);
    let _ = check(&mut rng);
});

fn check(rng: &mut Unstructured) -> arbitrary::Result<()> {
    let len = rng.int_in_range(0..=32768)?;
    let mut bits = succinct::BitVec::with_capacity(len);
    for _ in 0..len {
        let bit = rng.int_in_range(0..=1)?;
        bits.push(bit);
    }

    let rs = succinct::RankSelect::from_bits(bits);
    support::full_test_rs(&rs);
    Ok(())
}
