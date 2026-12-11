//! Lossless syntax tree inspired by Rowan.
//!
//! This crate focuses on (worst case) performance and memory usage.
//! Rowan separately allocated each node and token in an Arc-y pointer style.
//! We instead try to group multiple nodes in a single allocation.
//! See [Comparison with Rowan](#comparison-with-rowan) section for details on how, why and consequences.
//!
//! **N.B.** in fact, currently all of the nodes share a single "allocation".
//! But we plan to migrate to rope-y style tree in the future.
//!
//! The syntax API is mostly a drop-in replacement for Rowan.
//! But instead of green nodes we use [`ParseText`].
//! You can see example usage in `examples/s_expressions.rs`.
//! ```
//! # // Define a language
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
//! # pub struct MyLang;
//! #
//! # impl patex::Language for MyLang {
//! #     type Kind = SyntaxKind;
//! # }
//! #
//! # pub type ParseText = patex::ParseText<MyLang>;
//! # pub type ParseBuilder = patex::ParseBuilder<MyLang>;
//! # pub type SyntaxNode = patex::SyntaxNode<MyLang>;
//! # pub type SyntaxToken = patex::SyntaxToken<MyLang>;
//! # pub type SyntaxElement = patex::SyntaxElement<MyLang>;
//! #
//! # #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
//! # #[allow(non_camel_case_types)]
//! # pub enum SyntaxKind {
//! #     IDENT,
//! #     WHITESPACE,
//! #     ERROR,
//! #
//! #     ROOT,
//! #     NAME,
//! # }
//! # use SyntaxKind::*;
//! let mut builder = ParseText::builder();
//! // build the tree, like with GreenNodeBuilder
//! {
//!     builder.enter(ROOT);
//!     builder.token(WHITESPACE, "  \n");
//!     {
//!         builder.enter(NAME);
//!         builder.token(WHITESPACE, "  ");
//!         builder.token(IDENT, "hello");
//!         builder.leave();
//!     }
//!     builder.leave();
//! }
//! let text: ParseText = builder.finish();
//!
//! let root: SyntaxNode = SyntaxNode::new_root(text);
//! let name = root.first_child().unwrap();
//! assert_eq!(name.to_string(), "  hello");
//! ```
//!
//! The notable exceptions to Rowan are the following API:
//! * `SyntaxNode::green` - we don't have green nodes, so there is no point
//! * `SyntaxNode::index` - it is unclear, if still makes sense; but can be implemented.
//!
//! # Current limitations
//!
//! We currently implement the initial Rowan model with syntax nodes and tokens.
//! We don't yet support things like leading/trailing trivia, or node holes.
//! May consider implementing them, once the overall design is settled.
//!
//! # Comparison with Rowan
//!
//! The main difference is the perspective change.
//! Rowan stores syntax trees with attached text fragments.
//! In this crate we instead store text strings, annotated with syntax information.
//! Although it may seem superficial at first, it is not.
//!
//! ## `log n` traversal
//!
//! One of the pain-points with Rowan is the complexity of operations.
//! It performs many operations, like `first_token` in the `O(depth)` time.
//! This is okay most of the time, since syntax trees tend to be flat in practice (with `depth < 20`).
//! Yet concerning.
//!
//! In practice, this problem is not too hard to trigger. Consider an expression like:
//! ```ignore
//! a + a + a + a + ... + a;
//! ```
//! If we parse this as a left-recursive binary tree, then we get `depth = Θ(len)`.
//! This bites in practice, since it can easily result in accidental quadratic,
//! or worse it may overflow the stack (related [tree-falls-in-a-forest]).
//!
//! [tree-falls-in-a-forest]: https://matklad.github.io/2022/11/18/if-a-tree-falls-in-a-forest-does-it-overflow-the-stack.html
//!
//! So the primary goal of this crate was to make all common operations run in guaranteed `O(log n)` time.
//! It is hard to achieve this in the Rowan data structure, since we anyway have to traverse our tree in some cases.
//! Instead, we can decouple the structure of syntax tree from the allocation structure.
//! Our goal is to get to rope-like btree, but at first let's just store the whole tree in the flat buffer.
//!
//! We can store the whole syntax tree in a single data structure.
//! We store full text in a single `String`.
//! Separately store tokens in a vector - their offsets and lengths.
//! And store all syntax elements in a preorder structure.
//! Conceptually:
//! ```ignore (rust)
//! // + wrapped in an arc
//! pub struct ParseText {
//!     text: String,
//!     // sorted, in preorder
//!     elements: Vec<WalkEvent<Element>>,
//! }
//! struct Element {
//!     text_range: TextRange,
//!     // number of tokens before it
//!     tokens_before: usize,
//!     is_token: bool,
//!     kind: SyntaxKind,
//! }
//! ```
//! Similar structure allows us to execute most of the queries like `token_at_offset`, `first_token` and similar in `O(log n)` time, regardless of the depth of the syntax tree.
//!
//! In practice, we can do even better.
//! Our `ParseText` is immutable, so we can use optimized read-only data structures.
//! Specifically, we use succinct data structures to store both the tree structure and element text ranges.
//! This allows us to drastically decrease memory usage compared to Rowan.
//!
//! N.B. unlike Rowan we can't share green nodes inside a single tree.
//! But my hunch is that this storage format should use an order of magnitude less memory than Rowan, so deduping doesn't matter.
//!
//! ## Mutation
//!
//! The above structure is great for read-only scenarios.
//! But unlike Rowan, we have to recreate the whole tree on mutation.
//! This might be a problem in a mutation heavy use cases.
//!
//! The idea to allow mutation is quite simple.
//! We can just store the above immutable text chunks in a rope, or a btree.
//! It introduces a bit of a pointer chasing, but allows partial mutation.
//! Mutation will still likely be slower, since we have the whole chunks,
//! but nevertheless it should execute in `O(log n + change_size)` time, which is good.
//! Moreover, this will bring back structural sharing for large files.
//!
//! Yet currently this rope approach is not implemented.
//! Mainly because this is an initial version of the crate.
//!
//! The other reason is that mutation is rarely needed.
//! This library targets both batch-compiler and IDE compiler use cases.
//! In batch compiler obviously syntax trees are never mutated.
//! But even in IDE compilers, vast majority of trees stay as is.
//! Specifically, it can be boiled down to:
//! 1. Library files are usually not mutated
//! 2. On large changes, like `git checkout` or an LLM edit, there is no point in incremental mutation. It is easier to just reparse the file.
//! So incremental mutation is mostly needed only for user working set, which is usually quite small.
//!
//! The goal is to somehow support both use cases.
//! Ideally, we should dynamically rebalance btree to collapse to a single (overoccupied) node in read-only scenarios, and to break into balanced tree when mutating.
//! But the btree part is still to be done.

#![warn(missing_docs)]
#![forbid(rustdoc::all)]

mod succinct;

#[cfg(fuzzing)]
#[allow(missing_docs)]
pub mod succinct_fuzz {
    pub use crate::succinct::*;
}

mod chunk;
mod cursor;
mod parse;
mod syntax;

mod node_or_token;
mod walk;
mod shortcuts;
mod traits;

/// Primary configuration for the syntax trees.
///
/// ```
/// #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
/// #[allow(non_camel_case_types)]
/// pub enum SyntaxKind {
///     IDENT,
///     // other tokens
///     WHITESPACE,
///     ERROR,
///
///     // composite nodes
///     ROOT,
///     NAME,
///     NAME_REF,
///     // etc
/// }
///
/// #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
/// struct MyLanguage;
///
/// impl patex::Language for MyLanguage {
///     type Kind = SyntaxKind;
/// }
/// ```
pub trait Language: Sized + Copy + Eq + Ord + std::hash::Hash + std::fmt::Debug {
    /// Kinds attached to all elements. Expected to be newtyped integers, or small enums.
    type Kind: Sized + Copy + Eq + Ord + std::hash::Hash + std::fmt::Debug;
}

pub(crate) use crate::chunk::ElementId;

pub use crate::{
    chunk::TextSlice,
    node_or_token::NodeOrToken,
    parse::{ParseBuilder, ParseText},
    shortcuts::TokenAtOffset,
    syntax::{
        Descendants, DescendantsWithTokens, Preorder, PreorderWithTokens, SyntaxAncestors,
        SyntaxChildren, SyntaxElement, SyntaxElementChildren, SyntaxNode, SyntaxNodePtr,
        SyntaxToken,
    },
    traits::{AsElement, AsNode, AsToken},
    walk::WalkEvent,
};
