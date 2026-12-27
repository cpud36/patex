/// Tells fuzzer/coverage that given condition is valueable.
/// This way fuzzers will try to get both: cases when it is true, and when it is false.
///
/// Outside of fuzzers/coverage it is a no-op.
///
/// Can be used in expression position, but only for other testconds.
/// When fuzzing is enabled, returns the condition value.
/// Otherwise, always returns false.
macro_rules! testcase {
    ($cond:expr) => {
        if cfg!(fuzzing) {
            if $cond {
                ::std::hint::black_box(());
                true
            } else {
                ::std::hint::black_box(());
                false
            }
        } else {
            false
        }
    };
}

pub(crate) use testcase;
