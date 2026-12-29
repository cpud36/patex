use patex_succinct_support::bp::*;

#[test]
fn smoke() {
    let bp = parse("(()(()))");
    assert_eq!(bp.close(3), 6);
    assert_eq!(bp.open(6), 3);

    assert_eq!(bp.double_enclose(1, 4), Some(0));
}

#[test]
fn smoke_full() {
    full_check("(()(()))");
}

#[test]
fn basic() {
    full_check("(())");
}

#[test]
fn single_child() {
    full_check("()");
}

#[test]
fn many_children() {
    full_check("(()*4)");
}

#[test]
fn deep() {
    full_check("(^5)^5");
}

#[test]
fn complex() {
    full_check("(()(()(())())()(()())((()()(()))()(()()))())");
}

#[test]
fn forest() {
    full_check("()*9");
    full_check("()*10");
}

#[test]
fn all_ones() {
    // check how simd handles a block of all 1s/0s
    let bp = parse("((^250)^250())");
    assert_eq!(bp.double_enclose(1, 501), Some(0));

    full_check("(^257)^256())");
}

#[test]
fn invalid_enclose() {
    full_check(
        "(^25)^8())()())()())()*4)()*5)()*7)()*10)()*14)()*18)()*25)()*33)()*45)()*60)()*81)()*108)()*88))",
    );
}

#[test]
fn invalid_close() {
    full_check(
        "(^25)^8())()())()())()*4)()*5)()*7)()*10)()*14)()*18)()*25)()*33)()*45)()*60)()*81)()*108)()*53))",
    );
}

#[test]
fn rmm_size_smoke() {
    full_check("()*248");
}

#[test]
fn rmm_size_simple() {
    full_check("()*256");
    full_check("()*255");
    full_check("()*257");
    full_check("()*512");
}

#[test]
fn rmm_non_full_tree() {
    full_check("()*768");
    full_check("()*1033");
}

#[test]
fn arbitrary() {
    arbtest::arbtest(|u| {
        let bp = u.arbitrary()?;
        // eprintln!("{bp:#?}");
        full_test(&bp);
        Ok(())
    });
}
