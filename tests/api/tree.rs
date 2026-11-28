//! Relationship between parsed texts and their source.
//! Text ranges, lossless, smoke tests for kinds.

use expect_test::expect;
use text_size::TextSize;

use crate::{slang, support::check_iter_full};

#[test]
fn smoke() {
    check_lossless("(a + b)");
}

#[test]
fn root_snapshot() {
    let root = slang::parse("(a b) c").syntax();
    expect![[r#"
        ROOT@0..7
          LIST@0..5
            L_PAREN@0..1 "("
            ATOM@1..2
              WORD@1..2 "a"
            WHITESPACE@2..3 " "
            ATOM@3..4
              WORD@3..4 "b"
            R_PAREN@4..5 ")"
          WHITESPACE@5..6 " "
          ATOM@6..7
            WORD@6..7 "c"

    "#]]
    .assert_debug_eq(&root);
}

#[test]
fn elements_snapshot() {
    let root = slang::parse("(a) b").syntax();
    let els = root.children_with_tokens();
    check_iter_full(
        els,
        expect![[r#"
        Node(
            LIST@0..3
              L_PAREN@0..1 "("
              ATOM@1..2
                WORD@1..2 "a"
              R_PAREN@2..3 ")"
            ,
        )
        Token(
            WHITESPACE@3..4 " ",
        )
        Node(
            ATOM@4..5
              WORD@4..5 "b"
            ,
        )
    "#]],
    );
}

#[test]
fn tokens_tile_the_source() {
    check_lossless("(a + b)");
    check_lossless("(a b) c");
    check_lossless("(a b)");
    check_lossless("ä + ö");
    check_lossless("((a))");
}

#[track_caller]
fn check_lossless(source: &str) {
    let root = slang::parse(source).syntax();
    for el in root.descendants_with_tokens() {
        assert_eq!(el.text().to_string(), &source[el.text_range()]);
    }

    let tokens = || {
        root.descendants_with_tokens()
            .filter_map(|it| it.into_token())
    };

    let joined: String = tokens().map(|t| t.text().to_string()).collect();
    assert_eq!(joined, source);

    // Token ranges are contiguous and cover the source without gaps.
    assert_eq!(
        root.first_token().unwrap().text_range().start(),
        TextSize::new(0)
    );
    let mut iter = tokens();
    let mut prev = iter.next().unwrap();
    for cur in iter {
        assert_eq!(prev.text_range().end(), cur.text_range().start());
        prev = cur;
    }
    assert_eq!(
        root.last_token().unwrap().text_range().end(),
        TextSize::of(source)
    );
}

#[test]
fn utf8_tokens() {
    // Byte offsets: "ä" is 2 bytes, "ö" is 2 bytes.
    let root = slang::parse("ä + ö").syntax();
    expect![[r#"
        ROOT@0..7
          ATOM@0..2
            WORD@0..2 "ä"
          WHITESPACE@2..3 " "
          ERROR@3..4 "+"
          WHITESPACE@4..5 " "
          ATOM@5..7
            WORD@5..7 "ö"

    "#]]
    .assert_debug_eq(&root);
}
