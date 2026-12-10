use std::{fmt, sync::Arc};

use crate::{Language, chunk};

/// Represents a text string with syntax info attached.
///
/// Text is immutable, created via [`Self::builder`].
/// It is also intended to be shared, contains an Arc inside.
///
/// The syntax tree must have a single root, and it must be a node.
#[derive(Clone, PartialEq, Eq)]
pub struct ParseText<L: Language> {
    chunk: Arc<chunk::ParseChunk<L>>,
}

impl<L: Language> fmt::Debug for ParseText<L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.chunk.as_str(), f)
    }
}

impl<L: Language> ParseText<L> {
    /// Primary way to construct new [`ParseText`].
    ///
    /// If capacity is known beforehand, see [`ParseBuilder::with_capacity`]
    #[inline]
    pub fn builder() -> ParseBuilder<L> {
        ParseBuilder::new()
    }

    pub(crate) fn from_chunk(chunk: chunk::ParseChunk<L>) -> ParseText<L> {
        ParseText {
            chunk: Arc::new(chunk),
        }
    }

    pub(crate) fn key(&self) -> *const () {
        Arc::as_ptr(&self.chunk).cast()
    }

    pub(crate) fn chunk(&self) -> &chunk::ParseChunk<L> {
        &self.chunk
    }
}

impl<L: Language> Default for ParseBuilder<L> {
    fn default() -> Self {
        Self::new()
    }
}

/// An in-progress builder for [`ParseText`].
///
/// Created either via [`ParseText::builder`], or [`Self::with_capacity`] if capacity estimate is known.
///
/// The parse tree must have a single node root.
pub struct ParseBuilder<L: Language> {
    chunk: chunk::ParseBuilder<L>,
    depth: usize,
}

impl<L: Language> ParseBuilder<L> {
    #[inline]
    fn new() -> ParseBuilder<L> {
        ParseBuilder {
            chunk: chunk::ParseBuilder::new(),
            depth: 0,
        }
    }

    /// Creates a new builder with preallocated capacity.
    ///
    /// The `text_cap` corresponds to length of text (as str).
    /// The `elem_cap` corresponds to total number of nodes and tokens.
    ///
    /// Can be overestimated. Either way all buffers will be shrunk at [`Self::finish`].
    #[inline]
    pub fn with_capacity(text_cap: usize, elem_cap: usize) -> ParseBuilder<L> {
        ParseBuilder {
            chunk: chunk::ParseBuilder::with_capacity(text_cap, elem_cap),
            depth: 0,
        }
    }

    /// Finally builds the [`ParseText`] from all the data fed into it.
    ///
    /// Text is immutable afterwards.
    ///
    /// # Panics
    ///
    /// * All [`Self::enter`] must be paired with [`Self::leave`].
    /// * There must be exactly one root node
    #[track_caller]
    #[inline]
    pub fn finish(self) -> ParseText<L> {
        assert!(self.depth == 0, "unclosed syntax tree");
        assert!(!self.chunk.is_empty(), "empty syntax tree");
        ParseText::from_chunk(self.chunk.finish())
    }

    /// Appends a token with given kind and corresponding text to the current open node.
    #[track_caller]
    #[inline]
    pub fn token(&mut self, kind: L::Kind, text: &str) {
        assert!(self.depth > 0, "token must be inside some node");
        self.chunk.token(kind, text);
    }

    /// Starts a node with given kind.
    ///
    /// The node must be closed afterwards with [`Self::leave`].
    /// All nodes and tokens between this enter and the corresponding leave will be contained within this node.
    #[track_caller]
    #[inline]
    pub fn enter(&mut self, kind: L::Kind) {
        if self.depth == 0 {
            assert!(self.chunk.is_empty(), "only one node can be at the root");
        }
        self.depth += 1;
        self.chunk.enter(kind);
    }

    /// Finishes current node. Must be paired with a corresponding [`Self::enter`].
    #[track_caller]
    #[inline]
    pub fn leave(&mut self) {
        assert!(self.depth > 0, "unbalanced ParseBuilder::leave");
        self.depth -= 1;
        self.chunk.leave();
    }
}
