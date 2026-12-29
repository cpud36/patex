use std::fmt;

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

struct Query<'a> {
    meth: &'static str,
    args: &'a [&'a dyn fmt::Debug],
}

impl<'a> fmt::Display for Query<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}(", self.meth)?;
        for (i, arg) in self.args.iter().enumerate() {
            if i > 0 {
                write!(f, ", ")?;
            }
            write!(f, "{arg:?}")?;
        }
        write!(f, ")")?;
        Ok(())
    }
}

macro_rules! check {
    ($bp:ident.$meth:ident($($arg:expr),*) == $expected:expr) => {
        let result = std::panic::catch_unwind(|| $bp.$meth($($arg),*));
        let query = Query { meth: stringify!($meth), args: &[$(&$arg),*] };
        let expected = $expected;
        match result {
            Ok(value) => {
                assert!(value == expected, "{query} = {value:?}, expected {expected:?}");
            }
            Err(payload) => {
                eprintln!("{query} = panicked, expected {expected:?}");
                std::panic::resume_unwind(payload)
            }
        }
    };
}

pub fn full_test(bp: &BalancedParenthesis) {
    let mut stack = Vec::new();
    let mut node_index = 0;

    // avoid running exhastive test on large input
    // the values here were hand-picked to make running test suite
    // in reasonable time
    let total_budget = 500_000_000;
    let guaranteed_budget = 32;
    let budget = {
        // our suite requires ~`len^3 / 6` ops for full run
        // so we should run roughly `total * 6 / len^2` tests

        let test_budget = total_budget * 6 / (bp.len() * bp.len());
        Some(test_budget.max(guaranteed_budget))
    };

    for (idx, paren) in bp.iter().enumerate() {
        let parent = stack.last().copied();
        match paren {
            Parenthesis::Open => {
                check!(bp.enclose(idx) == parent);
                check!(bp.paren_index(idx) == node_index);
                check!(bp.index_paren(node_index) == idx);
                stack.push(idx);
                node_index += 1;
                test_double_enclose(bp, &stack, budget);
            }
            Parenthesis::Close => {
                let open = stack.pop().unwrap();
                check!(bp.close(open) == idx);
                check!(bp.open(idx) == open);
            }
        }
    }
}

pub fn full_double_enclose(bp: &BalancedParenthesis) {
    let mut stack = Vec::new();
    for (idx, paren) in bp.iter().enumerate() {
        match paren {
            Parenthesis::Open => {
                stack.push(idx);
                test_double_enclose(bp, &stack, None);
            }
            Parenthesis::Close => {
                stack.pop().unwrap();
            }
        }
    }
}

/// Executes O(budget) worth of double_enclose tests. If budget is None - executes all tests.
fn test_double_enclose(bp: &BalancedParenthesis, stack: &[usize], budget: Option<usize>) {
    let (&lhs, stack) = stack.split_last().unwrap();

    let len = bp.len() - lhs;
    let budget = budget.unwrap_or(usize::MAX);
    let max_width = 5;

    let (step, width) = if len <= budget {
        // exhaustive
        (1, None)
    } else if len / budget <= max_width {
        (len / budget, None)
    } else {
        let budget = (budget / max_width).max(1);
        (len / budget, Some(max_width))
    };

    for rhs_base in (lhs..bp.len()).step_by(step) {
        let range = if let Some(width) = width {
            lhs.max(rhs_base.saturating_sub(width))..=rhs_base + width
        } else {
            rhs_base..=rhs_base
        };
        for rhs in range {
            if bp.is_open(rhs) {
                check!(bp.double_enclose(lhs, rhs) == double_enclose(bp, stack, rhs));
            }
        }
    }
}

fn double_enclose(bp: &BalancedParenthesis, stack: &[usize], target: usize) -> Option<usize> {
    if stack.is_empty() || !bp.covers(stack[0], target) {
        return None;
    }
    let mut pos = 0;
    let mut step = stack.len();
    // invariant: ans is always in `pos..pos + step`
    while step > 1 {
        let half = step / 2;
        let mid = pos + half;
        step -= half;

        if bp.covers(stack[mid], target) {
            pos = mid;
        }
    }

    Some(stack[pos])
}
