//! Traversal of the tree.

use std::iter;

use expect_test::expect;
use patex::{AsElement, NodeOrToken, WalkEvent};
use text_size::{TextRange, TextSize};

use crate::{
    slang::{self, SyntaxKind::*, SyntaxNode, SyntaxToken},
    support::check_iter_full,
};

use super::{
    slang::SyntaxElement,
    support::{check_iter_nl, check_iter_short},
};

#[test]
fn smoke() {
    check("(a b c d)");
}

#[test]
fn smoke_manual() {
    let src = "(a b) (c d)";
    let root = slang::parse(src).syntax();
    // eprintln!("root = {root:#?}");

    check_covering_element(&root, TextRange::new(TextSize::new(0), TextSize::new(6)));
}

#[test]
fn common_cases() {
    check("(a b) (c d)");
}

#[test]
fn empty_source() {
    check("");
}

#[test]
fn empty_source_lookup() {
    let root = slang::parse("").syntax();
    let token = root.token_at_offset(TextSize::new(0));
    assert!(matches!(token, patex::TokenAtOffset::None));
}

#[test]
fn whitespace_only() {
    check("  ");
}

#[test]
fn long_ident_bare() {
    check("ab");
    check("abc");
    check("abcd");
    check("abc abc abc");
}

#[test]
fn long_ident_in_paren() {
    check("(abc)");
    check("(a abc)");
    check("(abc a)");
    check("(a abc d)");
}

#[test]
fn token_only_children() {
    check("() (a)");
}

#[test]
fn auto_closed_nesting() {
    check("((");
}

#[test]
fn root_mixed_children() {
    check("a + b");
}

#[test]
fn children_returns_only_node_children() {
    let root = slang::parse("(a b) c").syntax();
    let kinds = root.children().map(|n| n.kind());
    check_iter_short(kinds, expect!["LIST, ATOM"]);
}

#[test]
fn children_with_tokens_interleaves_nodes_and_tokens() {
    let root = slang::parse("a+(b c)").syntax();
    let children = root.children_with_tokens();
    check_iter_full(
        children,
        expect![[r#"
        Node(
            ATOM@0..1
              WORD@0..1 "a"
            ,
        )
        Token(
            ERROR@1..2 "+",
        )
        Node(
            LIST@2..7
              L_PAREN@2..3 "("
              ATOM@3..4
                WORD@3..4 "b"
              WHITESPACE@4..5 " "
              ATOM@5..6
                WORD@5..6 "c"
              R_PAREN@6..7 ")"
            ,
        )
    "#]],
    );
}

#[test]
fn nested_children_with_tokens() {
    let root = slang::parse("(a b)").syntax();
    let list = root.first_child().unwrap();
    let children = list.children_with_tokens();
    check_iter_full(
        children,
        expect![[r#"
        Token(
            L_PAREN@0..1 "(",
        )
        Node(
            ATOM@1..2
              WORD@1..2 "a"
            ,
        )
        Token(
            WHITESPACE@2..3 " ",
        )
        Node(
            ATOM@3..4
              WORD@3..4 "b"
            ,
        )
        Token(
            R_PAREN@4..5 ")",
        )
    "#]],
    );
}

#[test]
fn first_and_last_child() {
    let root = slang::parse("(a b) ( + )").syntax();

    let first = root.first_child().unwrap();
    expect![[r#"
        LIST@0..5
          L_PAREN@0..1 "("
          ATOM@1..2
            WORD@1..2 "a"
          WHITESPACE@2..3 " "
          ATOM@3..4
            WORD@3..4 "b"
          R_PAREN@4..5 ")"

    "#]]
    .assert_debug_eq(&first);

    // The last list contains only tokens.
    let last = root.last_child().unwrap();
    expect![[r#"
        LIST@6..11
          L_PAREN@6..7 "("
          WHITESPACE@7..8 " "
          ERROR@8..9 "+"
          WHITESPACE@9..10 " "
          R_PAREN@10..11 ")"

    "#]]
    .assert_debug_eq(&last);

    assert!(last.children().next().is_none());
}

#[test]
fn first_and_last_child_or_token() {
    let root = slang::parse("(a) (b c)").syntax();

    let first = root.first_child_or_token().unwrap();
    expect![[r#"
        Node(
            LIST@0..3
              L_PAREN@0..1 "("
              ATOM@1..2
                WORD@1..2 "a"
              R_PAREN@2..3 ")"
            ,
        )
    "#]]
    .assert_debug_eq(&first);

    let last = root.last_child_or_token().unwrap();
    expect![[r#"
        Node(
            LIST@4..9
              L_PAREN@4..5 "("
              ATOM@5..6
                WORD@5..6 "b"
              WHITESPACE@6..7 " "
              ATOM@7..8
                WORD@7..8 "c"
              R_PAREN@8..9 ")"
            ,
        )
    "#]]
    .assert_debug_eq(&last);

    let list = root.first_child().unwrap();
    let first_inner = list.first_child_or_token().unwrap().into_token().unwrap();
    expect![[r#"
        L_PAREN@0..1 "("
    "#]]
    .assert_debug_eq(&first_inner);

    let last_inner = list.last_child_or_token().unwrap().into_token().unwrap();
    expect![[r#"
        R_PAREN@2..3 ")"
    "#]]
    .assert_debug_eq(&last_inner);
}

#[test]
fn node_siblings_skip_tokens() {
    let root = slang::parse("(ab) + (cd)").syntax();
    let first = root.first_child().unwrap();

    let second = first.next_sibling().unwrap();
    expect![[r#"
        LIST@7..11
          L_PAREN@7..8 "("
          ATOM@8..10
            WORD@8..10 "cd"
          R_PAREN@10..11 ")"

    "#]]
    .assert_debug_eq(&second);

    let back = second.prev_sibling().unwrap();
    expect![[r#"
        LIST@0..4
          L_PAREN@0..1 "("
          ATOM@1..3
            WORD@1..3 "ab"
          R_PAREN@3..4 ")"

    "#]]
    .assert_debug_eq(&back);

    assert!(first.prev_sibling().is_none());
    assert!(second.next_sibling().is_none());
}

#[test]
fn element_siblings_include_tokens() {
    let root = slang::parse("(ab) + (cd)").syntax();
    let first = root.first_child_or_token().unwrap();

    let chain = iter::successors(Some(first), |el| el.next_sibling_or_token());
    check_iter_full(
        chain,
        expect![[r#"
        Node(
            LIST@0..4
              L_PAREN@0..1 "("
              ATOM@1..3
                WORD@1..3 "ab"
              R_PAREN@3..4 ")"
            ,
        )
        Token(
            WHITESPACE@4..5 " ",
        )
        Token(
            ERROR@5..6 "+",
        )
        Token(
            WHITESPACE@6..7 " ",
        )
        Node(
            LIST@7..11
              L_PAREN@7..8 "("
              ATOM@8..10
                WORD@8..10 "cd"
              R_PAREN@10..11 ")"
            ,
        )
    "#]],
    );

    // Going backwards from the second list lands on the whitespace token.
    let second = root.last_child().unwrap();
    let prev = second
        .prev_sibling_or_token()
        .unwrap()
        .into_token()
        .unwrap();
    expect![[r#"
        WHITESPACE@6..7 " "
    "#]]
    .assert_debug_eq(&prev);

    let first_node = root.first_child().unwrap();
    assert!(first_node.prev_sibling_or_token().is_none());
}

#[test]
fn token_parent_chain() {
    let root = slang::parse("(a b)").syntax();
    let token = root.first_token().unwrap();
    let ancestors = iter::successors(Some(SyntaxElement::Token(token)), |it| {
        it.parent().map(|it| it.into())
    });

    check_iter_nl(
        ancestors,
        expect![[r#"
        Token(L_PAREN@0..1 "(")
        Node(LIST@0..5)
        Node(ROOT@0..5)
    "#]],
    );
}

#[test]
fn element_parent() {
    let root = slang::parse("(a b) c").syntax();
    let node = root.first_child().unwrap();

    // A node element's parent is its parent node.
    assert_eq!(node.parent().unwrap(), root);

    // A token element's parent is its node.
    let last_child = root.last_child().unwrap();
    let token = last_child.last_token().unwrap();
    assert_eq!(token.parent(), last_child);
}

#[test]
fn token_next_sibling_or_token() {
    let root = slang::parse("(a b) (c)").syntax();
    let list = root.first_child().unwrap();

    let token = list.first_token().unwrap();
    expect![[r#"
        L_PAREN@0..1 "("
    "#]]
    .assert_debug_eq(&token);

    let next = token.next_sibling_or_token().unwrap().into_node().unwrap();
    expect![[r#"
        ATOM@1..2
          WORD@1..2 "a"

    "#]]
    .assert_debug_eq(&next);

    // The last token of the list has no next sibling within the list.
    let last = list.last_token().unwrap();
    expect![[r#"
        R_PAREN@4..5 ")"
    "#]]
    .assert_debug_eq(&last);
    assert!(last.next_sibling_or_token().is_none());
}

#[test]
fn ancestors_from_deep_node() {
    let root = slang::parse("((a))").syntax();
    let atom = root
        .first_child()
        .unwrap()
        .first_child()
        .unwrap()
        .first_child()
        .unwrap();
    let kinds = atom.ancestors().map(|n| n.kind());
    check_iter_short(kinds, expect!["ATOM, LIST, LIST, ROOT"]);
}

#[test]
fn ancestors_of_root() {
    let root = slang::parse("(a)").syntax();
    let kinds = root.ancestors().map(|n| n.kind());
    check_iter_short(kinds, expect!["ROOT"]);
}

#[test]
fn tree_root_from_deep_node() {
    let root = slang::parse("((a))").syntax();
    let deep = root
        .first_child()
        .unwrap()
        .first_child()
        .unwrap()
        .first_child()
        .unwrap();
    let found = deep.tree_root();
    expect![[r#"
        ROOT@0..5
          LIST@0..5
            L_PAREN@0..1 "("
            LIST@1..4
              L_PAREN@1..2 "("
              ATOM@2..3
                WORD@2..3 "a"
              R_PAREN@3..4 ")"
            R_PAREN@4..5 ")"

    "#]]
    .assert_debug_eq(&found);
    assert_eq!(found.children().count(), root.children().count());
}

#[test]
fn first_and_last_token() {
    let root = slang::parse("(a b) (c)").syntax();
    expect![[r#"
        L_PAREN@0..1 "("
    "#]]
    .assert_debug_eq(&root.first_token().unwrap());
    expect![[r#"
        R_PAREN@8..9 ")"
    "#]]
    .assert_debug_eq(&root.last_token().unwrap());

    let list = root.first_child().unwrap();
    expect![[r#"
        L_PAREN@0..1 "("
    "#]]
    .assert_debug_eq(&list.first_token().unwrap());
    expect![[r#"
        R_PAREN@4..5 ")"
    "#]]
    .assert_debug_eq(&list.last_token().unwrap());
}

#[test]
fn next_token_walks_the_whole_tree() {
    // rowan semantics: `next_token` continues past the end of the current
    // parent, visiting every token of the tree in document order.
    let root = slang::parse("(a b) c").syntax();

    let tokens = iter::successors(root.first_token(), |it| it.next_token());
    check_iter_nl(
        tokens,
        expect![[r#"
        L_PAREN@0..1 "("
        WORD@1..2 "a"
        WHITESPACE@2..3 " "
        WORD@3..4 "b"
        R_PAREN@4..5 ")"
        WHITESPACE@5..6 " "
        WORD@6..7 "c"
    "#]],
    );
}

#[test]
fn next_token_at_end_of_tree() {
    let root = slang::parse("(a b) c").syntax();
    let last = root.last_token().unwrap();
    assert!(last.next_token().is_none());
}

#[test]
fn iterators_are_independent() {
    let root = slang::parse("(a) b").syntax();

    let mut iter = root.children();
    expect![[r#"
        LIST@0..3
          L_PAREN@0..1 "("
          ATOM@1..2
            WORD@1..2 "a"
          R_PAREN@2..3 ")"

    "#]]
    .assert_debug_eq(&iter.next().unwrap());

    // A fresh iterator from the same node is unaffected.
    let kinds = root.children();
    check_iter_nl(
        kinds,
        expect![[r#"
        LIST@0..3
        ATOM@4..5
    "#]],
    );

    let kinds = root.children_with_tokens();
    check_iter_nl(
        kinds,
        expect![[r#"
        Node(LIST@0..3)
        Token(WHITESPACE@3..4 " ")
        Node(ATOM@4..5)
    "#]],
    );
}

#[test]
fn clones_share_the_underlying_tree() {
    let root1 = slang::parse("(a b)").syntax();
    let root2 = root1.clone();
    expect![[r#"
        ROOT@0..5
          LIST@0..5
            L_PAREN@0..1 "("
            ATOM@1..2
              WORD@1..2 "a"
            WHITESPACE@2..3 " "
            ATOM@3..4
              WORD@3..4 "b"
            R_PAREN@4..5 ")"

    "#]]
    .assert_debug_eq(&root2);

    let child = root1.first_child().unwrap().clone();
    expect![[r#"
        L_PAREN@0..1 "("
    "#]]
    .assert_debug_eq(&child.first_token().unwrap());

    let parent = child.parent().unwrap();
    assert_eq!(parent.kind(), ROOT);
    // The clone's parent spans exactly the same range as the original root.
    assert_eq!(parent.text_range(), root1.text_range());
}

#[test]
fn syntax_node_equality() {
    let a1 = slang::parse("(a b)").syntax();
    let a2 = a1.clone();
    let b = slang::parse("(a b)").syntax();

    assert_eq!(a1, a2);
    assert_ne!(a1, b);
}

#[test]
fn descendants_with_tokens_walk_subtrees() {
    let root = slang::parse("(a (b c))").syntax();
    let descendants = root.descendants_with_tokens();
    check_iter_nl(
        descendants,
        expect![[r#"
        Node(ROOT@0..9)
        Node(LIST@0..9)
        Token(L_PAREN@0..1 "(")
        Node(ATOM@1..2)
        Token(WORD@1..2 "a")
        Token(WHITESPACE@2..3 " ")
        Node(LIST@3..8)
        Token(L_PAREN@3..4 "(")
        Node(ATOM@4..5)
        Token(WORD@4..5 "b")
        Token(WHITESPACE@5..6 " ")
        Node(ATOM@6..7)
        Token(WORD@6..7 "c")
        Token(R_PAREN@7..8 ")")
        Token(R_PAREN@8..9 ")")
    "#]],
    );
}

#[test]
fn preorder_visits_enter_and_leave_events() {
    let root = slang::parse("((a))").syntax();
    let events = root.preorder_with_tokens();
    check_iter_nl(
        events,
        expect![[r#"
        Enter(Node(ROOT@0..5))
        Enter(Node(LIST@0..5))
        Enter(Token(L_PAREN@0..1 "("))
        Leave(Token(L_PAREN@0..1 "("))
        Enter(Node(LIST@1..4))
        Enter(Token(L_PAREN@1..2 "("))
        Leave(Token(L_PAREN@1..2 "("))
        Enter(Node(ATOM@2..3))
        Enter(Token(WORD@2..3 "a"))
        Leave(Token(WORD@2..3 "a"))
        Leave(Node(ATOM@2..3))
        Enter(Token(R_PAREN@3..4 ")"))
        Leave(Token(R_PAREN@3..4 ")"))
        Leave(Node(LIST@1..4))
        Enter(Token(R_PAREN@4..5 ")"))
        Leave(Token(R_PAREN@4..5 ")"))
        Leave(Node(LIST@0..5))
        Leave(Node(ROOT@0..5))
    "#]],
    );
}

#[test]
fn prev_token_walks_backwards() {
    let root = slang::parse("(a b) c").syntax();
    let tokens = iter::successors(root.last_token(), |it| it.prev_token());
    check_iter_nl(
        tokens,
        expect![[r#"
        WORD@6..7 "c"
        WHITESPACE@5..6 " "
        R_PAREN@4..5 ")"
        WORD@3..4 "b"
        WHITESPACE@2..3 " "
        WORD@1..2 "a"
        L_PAREN@0..1 "("
    "#]],
    );
}

#[test]
fn ancestors_from_token() {
    let root = slang::parse("(a b)").syntax();
    let token = root.first_token().unwrap();
    let kinds = token.ancestors().map(|n| n.kind());
    check_iter_short(kinds, expect!["LIST, ROOT"]);
}

#[test]
fn last_token_descends_through_nesting() {
    // Unbalanced input: the tree ends with nested nodes, not with a token,
    // so `last_token` has to descend through several node levels.
    let root = slang::parse("((a b)").syntax();
    let last = root.last_token().unwrap();
    expect![[r#"
        R_PAREN@5..6 ")"
    "#]]
    .assert_debug_eq(&last);
}

#[test]
fn descendants_of_subtree_stay_inside() {
    let root = slang::parse("(a (b c))").syntax();
    let inner = root.first_child().unwrap().children().nth(1).unwrap();
    let descendants = inner.descendants_with_tokens();
    check_iter_nl(
        descendants,
        expect![[r#"
        Node(LIST@3..8)
        Token(L_PAREN@3..4 "(")
        Node(ATOM@4..5)
        Token(WORD@4..5 "b")
        Token(WHITESPACE@5..6 " ")
        Node(ATOM@6..7)
        Token(WORD@6..7 "c")
        Token(R_PAREN@7..8 ")")
    "#]],
    );
}

#[test]
fn preorder_of_subtree_stays_inside() {
    // The walk covers exactly the subtree and terminates with the Leave
    // event of the starting node, never escaping to its siblings.
    let root = slang::parse("(a (b c))").syntax();
    let inner = root.first_child().unwrap().children().nth(1).unwrap();
    let events = inner.preorder_with_tokens();
    check_iter_nl(
        events,
        expect![[r#"
        Enter(Node(LIST@3..8))
        Enter(Token(L_PAREN@3..4 "("))
        Leave(Token(L_PAREN@3..4 "("))
        Enter(Node(ATOM@4..5))
        Enter(Token(WORD@4..5 "b"))
        Leave(Token(WORD@4..5 "b"))
        Leave(Node(ATOM@4..5))
        Enter(Token(WHITESPACE@5..6 " "))
        Leave(Token(WHITESPACE@5..6 " "))
        Enter(Node(ATOM@6..7))
        Enter(Token(WORD@6..7 "c"))
        Leave(Token(WORD@6..7 "c"))
        Leave(Node(ATOM@6..7))
        Enter(Token(R_PAREN@7..8 ")"))
        Leave(Token(R_PAREN@7..8 ")"))
        Leave(Node(LIST@3..8))
    "#]],
    );
}

#[test]
fn descendants_walk_subtrees_skipping_tokens() {
    let root = slang::parse("(a (b c))").syntax();
    let descendants = root.descendants();
    check_iter_nl(
        descendants,
        expect![[r#"
        ROOT@0..9
        LIST@0..9
        ATOM@1..2
        LIST@3..8
        ATOM@4..5
        ATOM@6..7
    "#]],
    );
}

#[test]
fn preorder_skips_tokens() {
    let root = slang::parse("(a b)").syntax();
    let events = root.preorder();
    check_iter_nl(
        events,
        expect![[r#"
        Enter(ROOT@0..5)
        Enter(LIST@0..5)
        Enter(ATOM@1..2)
        Leave(ATOM@1..2)
        Enter(ATOM@3..4)
        Leave(ATOM@3..4)
        Leave(LIST@0..5)
        Leave(ROOT@0..5)
    "#]],
    );
}

#[test]
fn preorder_skip_subtree() {
    let root = slang::parse("(a (b c))").syntax();
    let list = root.first_child().unwrap();

    // Skipping after entering the list skips its whole subtree.
    let mut iter = root.preorder();
    assert_eq!(iter.next(), Some(WalkEvent::Enter(root.clone())));
    assert_eq!(iter.next(), Some(WalkEvent::Enter(list.clone())));
    iter.skip_subtree();
    assert_eq!(iter.next(), Some(WalkEvent::Leave(list.clone())));
    assert_eq!(iter.next(), Some(WalkEvent::Leave(root.clone())));
    assert_eq!(iter.next(), None);

    // Skipping a node without node children is a no-op.
    let atom = list.children().next().unwrap();
    let mut iter = atom.preorder();
    assert_eq!(iter.next(), Some(WalkEvent::Enter(atom.clone())));
    iter.skip_subtree();
    assert_eq!(iter.next(), Some(WalkEvent::Leave(atom.clone())));
    assert_eq!(iter.next(), None);
}

#[test]
fn preorder_with_tokens_skip_subtree() {
    let root = slang::parse("(a b)").syntax();
    let list = root.first_child().unwrap();

    let mut iter = root.preorder_with_tokens();
    assert_eq!(iter.next(), Some(WalkEvent::Enter(root.clone().into())));
    assert_eq!(iter.next(), Some(WalkEvent::Enter(list.clone().into())));
    iter.skip_subtree();
    assert_eq!(iter.next(), Some(WalkEvent::Leave(list.clone().into())));
    assert_eq!(iter.next(), Some(WalkEvent::Leave(root.clone().into())));
    assert_eq!(iter.next(), None);
}

#[test]
fn token_walk_escapes_nested_parents() {
    let root = slang::parse("(a (b))").syntax();
    let inner = root.first_child().unwrap().last_child().unwrap();
    let word = inner.first_token().unwrap().next_token().unwrap();
    expect![[r#"
        WORD@4..5 "b"
    "#]]
    .assert_debug_eq(&word);

    // The walk climbs out of the inner list and then out of the outer one.
    let next = word.next_token().unwrap();
    expect![[r#"
        R_PAREN@5..6 ")"
    "#]]
    .assert_debug_eq(&next);
    let next = next.next_token().unwrap();
    expect![[r#"
        R_PAREN@6..7 ")"
    "#]]
    .assert_debug_eq(&next);
    assert!(next.next_token().is_none());

    // ... and the mirror walk goes back through both boundaries.
    assert_eq!(next.prev_token().unwrap().prev_token().unwrap(), word);
}

#[test]
fn empty_list_has_no_node_children() {
    let root = slang::parse("() ()").syntax();
    let first = root.first_child().unwrap();
    assert_eq!(first.kind(), LIST);
    assert!(first.first_child().is_none());
    assert!(first.last_child().is_none());
    assert_eq!(first.children().count(), 0);
    // Both edges of the child list are tokens.
    assert!(first.first_child_or_token().unwrap().into_token().is_some());
    assert!(first.last_child_or_token().unwrap().into_token().is_some());

    // Node-level sibling walk still skips the whitespace between the lists.
    let second = first.next_sibling().unwrap();
    assert_eq!(second.kind(), LIST);
    assert_eq!(second.prev_sibling().unwrap(), first);
}

#[track_caller]
fn check(src: &str) {
    let root = slang::parse(src).syntax();
    assert!(root.parent().is_none());
    for el in root.descendants_with_tokens() {
        check_traversal(el);
    }
}

fn check_traversal(el: impl patex::AsElement<Lang = slang::SLang>) {
    match el.syntax_element() {
        NodeOrToken::Node(it) => check_traversal_node(it),
        NodeOrToken::Token(it) => check_traversal_token(it),
    }
}

fn check_traversal_token(token: &SyntaxToken) {
    let parent = token.parent();
    assert!(parent.tree_root() == token.tree_root());
    assert!(parent.children_with_tokens().any(|it| &it == token));
    if let Some(prev) = token.prev_token() {
        assert!(eq(prev.next_token(), Some(token)));
        if parent.text_range().contains_range(prev.text_range()) {
            assert!(prev.ancestors().any(|it| it == parent));
            let prev_sibling = token.prev_sibling_or_token().unwrap();
            assert!(prev_sibling.text_range().contains_range(prev.text_range()));
            if let Some(prev_sibling) = prev_sibling.as_token() {
                assert!(prev_sibling == &prev);
            }
        } else {
            assert!(prev.ancestors().all(|it| it != parent));
            assert!(token.prev_sibling_or_token().is_none());
        }
    }
    if let Some(next) = token.next_token() {
        assert!(eq(next.prev_token(), Some(token)));
        if parent.text_range().contains_range(next.text_range()) {
            assert!(next.ancestors().any(|it| it == parent));
            let next_sibling = token.next_sibling_or_token().unwrap();
            assert!(next_sibling.text_range().contains_range(next.text_range()));
            if let Some(next_sibling) = next_sibling.as_token() {
                assert!(next_sibling == &next);
            }
        } else {
            assert!(next.ancestors().all(|it| it != parent));
            assert!(token.next_sibling_or_token().is_none());
        }
    }
    if let Some(prev) = token.prev_sibling_or_token() {
        assert!(eq(prev.parent(), Some(&parent)));
        assert!(eq(prev.next_sibling_or_token(), Some(token)));
        if let Some(prev) = prev.as_token() {
            assert!(eq(Some(prev), token.prev_token()))
        }
    } else {
        assert!(eq(parent.first_token(), Some(token)));
    }
    if let Some(next) = token.next_sibling_or_token() {
        assert!(eq(next.parent(), Some(&parent)));
        assert!(eq(next.prev_sibling_or_token(), Some(token)));
        if let Some(next) = next.as_token() {
            assert!(eq(Some(next), token.next_token()))
        }
    } else {
        assert!(eq(parent.last_token(), Some(token)));
    }
    for ancestor in token.ancestors() {
        let range = token.text_range();
        check_token_at_offset(&ancestor, token, range.start());
        check_token_at_offset(&ancestor, token, range.end());
        let mid = range.start() + TextSize::new(1);
        if mid < range.end() {
            check_token_at_offset(&ancestor, token, mid);
        }
    }
}

fn check_token_at_offset(parent: &SyntaxNode, token: &SyntaxToken, offset: TextSize) {
    match parent.token_at_offset(offset) {
        patex::TokenAtOffset::None => {
            unreachable!("token {token:?} at offset {offset:?} was not found in {parent:#?}")
        }
        patex::TokenAtOffset::Single(it) => {
            assert!(&it == token);
            let siblings = [token.prev_token(), token.next_token()];
            for sibling in siblings.into_iter().flatten() {
                let at_offset = sibling.text_range().contains_inclusive(offset)
                    && parent.text_range().contains_range(sibling.text_range());
                assert!(!at_offset);
            }
        }
        patex::TokenAtOffset::Between(l, r) => {
            assert!(&l == token || &r == token);
            assert!(parent.text_range().contains_range(l.text_range()));
            assert!(parent.text_range().contains_range(r.text_range()));
            assert!(l.next_token().unwrap() == r);
        }
    }
}

fn check_traversal_node(node: &SyntaxNode) {
    if let Some(parent) = node.parent() {
        assert!(parent.tree_root() == node.tree_root());
        assert!(parent.children().any(|it| &it == node));
        assert!(parent.text_range().contains_range(node.text_range()));

        assert!(eq(node.parent(), node.ancestors().nth(1)));
        assert!(eq(node.ancestors().last(), Some(node.tree_root())));

        if let Some(prev) = node.prev_sibling() {
            assert!(eq(prev.parent(), Some(&parent)));
            assert!(eq(prev.next_sibling(), Some(node)));
            assert!(prev.text_range().end() <= node.text_range().start());
        } else {
            assert!(eq(parent.first_child(), Some(node)));
        }
        if let Some(next) = node.next_sibling() {
            assert!(eq(next.parent(), Some(&parent)));
            assert!(eq(next.prev_sibling(), Some(node)));
            assert!(node.text_range().end() <= next.text_range().start());
        } else {
            assert!(eq(parent.last_child(), Some(node)));
        }

        if let Some(prev) = node.prev_sibling_or_token() {
            assert!(eq(prev.parent(), Some(&parent)));
            assert!(eq(prev.next_sibling_or_token(), Some(node)));
            assert!(prev.text_range().end() == node.text_range().start());
            if let Some(prev) = prev.as_node() {
                assert!(eq(Some(prev), node.prev_sibling()));
            }
        } else {
            assert!(eq(parent.first_child(), Some(node)));
            assert!(eq(parent.first_child_or_token(), Some(node)));
        }
        if let Some(next) = node.next_sibling_or_token() {
            assert!(eq(next.parent(), Some(&parent)));
            assert!(eq(next.prev_sibling_or_token(), Some(node)));
            assert!(node.text_range().end() == next.text_range().start());
            if let Some(next) = next.as_node() {
                assert!(eq(Some(next), node.next_sibling()));
            }
        } else {
            assert!(eq(parent.last_child(), Some(node)));
            assert!(eq(parent.last_child_or_token(), Some(node)));
        }
    } else {
        assert!(&node.tree_root() == node);
        assert_eq!(node.ancestors().count(), 1);
        assert!(node.prev_sibling().is_none());
        assert!(node.next_sibling().is_none());
        assert!(node.prev_sibling_or_token().is_none());
        assert!(node.next_sibling_or_token().is_none());
    }
    assert!(node.tree_root().parent().is_none());
    assert!(eq(node.ancestors().next(), Some(node)));
    assert!(eq(node.descendants_with_tokens().next(), Some(node)));

    // `first_token`/`last_token` agree with descending into the children.
    let first = node.first_child_or_token().map(|el| match el {
        NodeOrToken::Node(it) => it.first_token(),
        NodeOrToken::Token(it) => Some(it),
    });
    assert!(eq(node.first_token(), first.flatten()));
    let last = node.last_child_or_token().map(|el| match el {
        NodeOrToken::Node(it) => it.last_token(),
        NodeOrToken::Token(it) => Some(it),
    });
    assert!(eq(node.last_token(), last.flatten()));

    // The same first/last tokens, found by walking the subtree instead of
    // by the succinct successor/predecessor queries.
    assert!(eq(
        node.descendants_with_tokens()
            .filter_map(|el| el.into_token())
            .next(),
        node.first_token(),
    ));
    assert!(eq(
        node.descendants_with_tokens()
            .filter_map(|el| el.into_token())
            .last(),
        node.last_token(),
    ));
    // Preorder emits exactly two events per element of the subtree.
    assert_eq!(
        node.preorder_with_tokens().count(),
        2 * node.descendants_with_tokens().count(),
    );
    // Nodes-only traversals agree with the element traversals.
    assert_eq!(
        node.descendants().count(),
        node.descendants_with_tokens()
            .filter_map(|it| it.into_node())
            .count(),
    );
    assert_eq!(node.preorder().count(), 2 * node.descendants().count());

    assert!(eq(
        node.first_child_or_token(),
        node.children_with_tokens().next()
    ));
    assert!(eq(
        node.last_child_or_token(),
        node.children_with_tokens().last()
    ));

    assert!(eq(node.first_child(), node.children().next()));
    assert!(eq(node.last_child(), node.children().last()));

    for el in node.children_with_tokens() {
        assert!(eq(el.parent(), Some(node)));
        assert!(node.text_range().contains_range(el.text_range()));
    }
    assert!(
        node.children()
            .eq(node.children_with_tokens().filter_map(|it| it.into_node())),
    );

    check_all_covering_element(node);
}

fn check_all_covering_element(parent: &SyntaxNode) {
    let start: u32 = parent.text_range().start().into();
    let end: u32 = parent.text_range().end().into();
    for a in start..=end {
        for b in a..=end {
            let range = TextRange::new(TextSize::new(a), TextSize::new(b));
            check_covering_element(parent, range);
        }
    }
}

fn check_covering_element(parent: &SyntaxNode, range: TextRange) {
    let el = parent.covering_element(range);
    assert!(el.text_range().contains_range(range));
    if let Some(node) = el.as_node()
        && let Some(child) = node
            .children_with_tokens()
            .find(|it| it.text_range().contains_range(range))
    {
        panic!(
            "covering element @{range:?} found element {node:?}, but its child is better {child:?}\n{parent:#?}"
        )
    }
}

fn eq<A: AsElement, B: AsElement<Lang = A::Lang>>(a: Option<A>, b: Option<B>) -> bool {
    a.map(|it| it.to_syntax_element()) == b.map(|it| it.to_syntax_element())
}
