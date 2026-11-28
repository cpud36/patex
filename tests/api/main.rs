mod slang;
mod support;

mod tree;
mod traversal;

#[test]
fn tree_handles_are_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<slang::ParseText>();
    // These are not guaranteed to be send:
    // assert_send_sync::<slang::SyntaxNode>();
    // assert_send_sync::<slang::SyntaxToken>();
    // assert_send_sync::<slang::SyntaxElement>();
}
