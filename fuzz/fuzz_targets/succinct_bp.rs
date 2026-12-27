#![no_main]

use std::panic;

use arbitrary::Unstructured;
use libfuzzer_sys::fuzz_target;
use patex::succinct_fuzz::bp_support;

fuzz_target!(|data: &[u8]| {
    let _ = check(&mut Unstructured::new(data));
});

fn check(u: &mut Unstructured) -> arbitrary::Result<()> {
    let bp = u.arbitrary()?;
    let result = panic::catch_unwind(|| {
        // eprintln!("{bp:#?}");
        bp_support::full_test(&bp);
    });
    if let Err(payload) = result {
        // eprintln!("{bp:#?}");
        panic::resume_unwind(payload);
    }
    Ok(())
}
