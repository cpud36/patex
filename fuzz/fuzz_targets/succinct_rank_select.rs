#![no_main]

use arbitrary::Unstructured;
use libfuzzer_sys::fuzz_target;
use patex_succinct_support::rank;

fuzz_target!(|data: &[u8]| {
    let _ = check(&mut Unstructured::new(data));
});

fn check(u: &mut Unstructured) -> arbitrary::Result<()> {
    let data = u.arbitrary()?;
    let rs = patex_succinct::RankSelect::from_bits(data);
    rank::full_test_rs(&rs);
    Ok(())
}
