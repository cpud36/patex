use std::fmt;

use expect_test::Expect;

#[track_caller]
pub fn check_iter_short<D: fmt::Debug>(iter: impl Iterator<Item = D>, expect: Expect) {
    let actual = iter
        .map(|it| format!("{it:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    expect.assert_eq(&actual);
}

#[track_caller]
pub fn check_iter_nl<D: fmt::Debug>(iter: impl Iterator<Item = D>, expect: Expect) {
    let actual = iter.map(|it| format!("{it:?}\n")).collect::<String>();
    expect.assert_eq(&actual);
}

#[track_caller]
pub fn check_iter_full<D: fmt::Debug>(iter: impl Iterator<Item = D>, expect: Expect) {
    let actual = iter.map(|it| format!("{it:#?}\n")).collect::<String>();
    expect.assert_eq(&actual);
}
