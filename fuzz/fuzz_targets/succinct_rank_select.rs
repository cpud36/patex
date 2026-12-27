#![no_main]

use arbitrary::Unstructured;
use libfuzzer_sys::fuzz_target;
use patex::succinct_fuzz::{self as succinct, rank_support};

fuzz_target!(|data: &[u8]| {
    let _ = check(&mut Unstructured::new(data));
});

fn check(u: &mut Unstructured) -> arbitrary::Result<()> {
    let data = u.arbitrary()?;
    let rs = succinct::RankSelect::from_bits(data);
    rank_support::full_test_rs(&rs);
    Ok(())
}
