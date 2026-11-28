// We reuse the parser in integration tests
// so go there for details on defining and constructing the tree.
#[path = "../tests/api/slang.rs"]
mod slang;

fn main() {
    run().unwrap();
}

fn run() -> Option<()> {
    let root = slang::parse("(a (b c))").syntax();
    eprintln!("{root:#?}");

    let node_bc = root.last_token()?.prev_sibling_or_token()?.into_node()?;
    eprintln!("{node_bc:#?}");

    Some(())
}
