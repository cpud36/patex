use patex_succinct::{BalancedParenthesis, Parenthesis};

#[track_caller]
pub fn parse(s: &str) -> BalancedParenthesis {
    let bp: BalancedParenthesis = s.parse().unwrap();
    let normalized = format!("{bp:?}");
    let reparsed: BalancedParenthesis = normalized.parse().unwrap();
    assert!(
        normalized == format!("{reparsed:?}"),
        "parsed {s} into {bp:#?}"
    );

    bp
}

#[track_caller]
pub fn full_check(s: &str) {
    let bp = parse(s);
    let normalized = format!("{bp:#?}");
    if normalized != s {
        eprintln!("normalize {s:?} => {normalized:?}");
    }
    full_test(&bp);
}

macro_rules! check {
    ($bp:ident.$meth:ident($arg:expr) == $expected:expr) => {
        let result = std::panic::catch_unwind(|| $bp.$meth($arg));
        match result {
            Ok(value) => {
                assert!(
                    value == $expected,
                    "{meth}({arg:?}) = {value:?}, expected {expected:?}",
                    meth = stringify!($meth),
                    arg = $arg,
                    expected = $expected,
                );
            }
            Err(payload) => {
                eprintln!(
                    "{meth}({arg:?}) = panicked, expected {expected:?}",
                    meth = stringify!($meth),
                    arg = $arg,
                    expected = $expected,
                );
                std::panic::resume_unwind(payload)
            }
        }
    };
}

pub fn full_test(bp: &BalancedParenthesis) {
    let mut stack = Vec::new();
    let mut node_index = 0;
    for (idx, paren) in bp.iter().enumerate() {
        let parent = stack.last().copied();
        match paren {
            Parenthesis::Open => {
                check!(bp.enclose(idx) == parent);
                check!(bp.paren_index(idx) == node_index);
                check!(bp.index_paren(node_index) == idx);
                stack.push(idx);
                node_index += 1;
            }
            Parenthesis::Close => {
                let open = stack.pop().unwrap();
                check!(bp.close(open) == idx);
                check!(bp.open(idx) == open);
            }
        }
    }
}
