//! The actual implementation of syntax operations.
//!
//! Here we implement all of the tree walking using a few succinct rank-select data structures.

use std::{fmt, marker::PhantomData};

use text_size::{TextRange, TextSize};

use crate::{Language, TokenAtOffset, cursor, succinct};

/// Represents a continuous chunk of text that spans a single subtree.
///
/// There are a few keyspaces involved:
/// 1. TextSize, or char offset - represents each byte offset in the string, like regular indexes to `&str`.
/// 2. Element index - a continuous index of nodes and tokens in their preorder.
/// 3. Element handle - indexes a node or a token in the tree. It is not continuous. See [`ElementId`].
pub(crate) struct ParseChunk<L: Language> {
    str: String,
    /// Indexed by TextSize. Puts 1 on all positions where a token starts.
    token_start: succinct::RankSelect,

    /// The tree itself, indexed by element handles.
    tree: succinct::BpTree,
    /// Is element a token or a node. Indexed by element handles.
    ///
    /// For invalid handles puts 0; for tokens puts 1.
    is_token: succinct::RankSelect,
    /// The kind of an element. Indexed by element index.
    kinds: Vec<L::Kind>,

    lang: PhantomData<L>,
}

pub(crate) struct ParseBuilder<L: Language> {
    str: String,
    token_start: succinct::BitVecBuilder,

    tree: succinct::BpTreeBuilder,
    is_token: succinct::BitVecBuilder,
    kinds: Vec<L::Kind>,

    lang: PhantomData<L>,
}

impl<L: Language> ParseBuilder<L> {
    pub(crate) fn new() -> ParseBuilder<L> {
        ParseBuilder {
            str: String::new(),
            token_start: succinct::BitVecBuilder::default(),
            tree: succinct::BpTreeBuilder::default(),
            is_token: succinct::BitVecBuilder::default(),
            kinds: Vec::new(),
            lang: PhantomData,
        }
    }

    /// Creates a new builder with preallocated capacity.
    ///
    /// The `text_cap` corresponds to length of text (as str).
    /// The `elem_cap` corresponds to total number of nodes and tokens.
    ///
    /// Can be overestimated. Either way all buffers will be shrunk at [`Self::finish`].
    pub(crate) fn with_capacity(text_cap: usize, elem_cap: usize) -> ParseBuilder<L> {
        ParseBuilder {
            str: String::with_capacity(text_cap),
            token_start: succinct::BitVecBuilder::with_capacity(text_cap),
            tree: succinct::BpTreeBuilder::with_capacity(elem_cap),
            is_token: succinct::BitVecBuilder::with_capacity(elem_cap * 2),
            kinds: Vec::with_capacity(elem_cap),
            lang: PhantomData,
        }
    }

    /// Tests if nothing has been added to the chunk
    pub(crate) fn is_empty(&self) -> bool {
        self.kinds.is_empty()
    }

    pub(crate) fn finish(mut self) -> ParseChunk<L> {
        self.kinds.shrink_to_fit();
        self.str.shrink_to_fit();
        ParseChunk {
            str: self.str,
            token_start: self.token_start.finish(),
            tree: self.tree.finish(),
            is_token: self.is_token.finish(),
            kinds: self.kinds,
            lang: self.lang,
        }
    }

    pub(crate) fn token(&mut self, kind: L::Kind, text: &str) {
        debug_assert!(!text.is_empty());
        let len = TextSize::of(text);
        self.str.push_str(text);
        self.token_start.push1();
        for _ in 1u32..len.into() {
            self.token_start.push0();
        }
        self.is_token.push1();
        self.tree.open();
        self.is_token.push0();
        self.tree.close();
        self.kinds.push(kind);
    }

    pub(crate) fn enter(&mut self, kind: L::Kind) {
        self.is_token.push0();
        self.tree.open();
        self.kinds.push(kind);
    }

    pub(crate) fn leave(&mut self) {
        self.is_token.push0();
        self.tree.close();
    }
}

impl<L: Language> ParseChunk<L> {
    pub(crate) fn kind(&self, el: ElementId) -> L::Kind {
        let idx = self.tree.index(el.handle());
        self.kinds[idx]
    }

    pub(crate) fn text_range(&self, el: ElementId) -> TextRange {
        let first_token = self.is_token.rank1(el.handle());
        let last_token = {
            let close = self.tree.close(el.handle());
            self.is_token.rank1(close)
        };
        let start = TextSize::new(self.token_start.select1(first_token) as u32);
        let end = TextSize::new(self.token_start.select1(last_token) as u32);
        TextRange::new(start, end)
    }

    /// Only needed to implement [`crate::SyntaxToken::text_str`]
    pub(crate) fn text_for_range(&self, range: TextRange) -> &str {
        &self.str[range]
    }

    pub(crate) fn is_node(&self, el: ElementId) -> bool {
        self.is_token.is0(el.handle())
    }

    pub(crate) fn parent(&self, el: ElementId) -> Option<ElementId> {
        let parent = self.tree.parent(el.handle())?;
        Some(ElementId::new(parent))
    }

    pub(crate) fn first_child_element(&self, el: ElementId) -> Option<ElementId> {
        let idx = self.tree.first_child(el.handle())?;
        Some(ElementId::new(idx))
    }

    pub(crate) fn last_child_element(&self, el: ElementId) -> Option<ElementId> {
        let idx = self.tree.last_child(el.handle())?;
        Some(ElementId::new(idx))
    }

    pub(crate) fn first_child_node(&self, el: ElementId) -> Option<ElementId> {
        let mut child = self.tree.first_child(el.handle())?;
        while self.is_token.is1(child) {
            child = self.tree.next_sibling(child)?;
        }
        Some(ElementId::new(child))
    }

    pub(crate) fn last_child_node(&self, el: ElementId) -> Option<ElementId> {
        let mut child = self.tree.last_child(el.handle())?;
        while self.is_token.is1(child) {
            child = self.tree.prev_sibling(child)?;
        }
        Some(ElementId::new(child))
    }

    pub(crate) fn first_token(&self, el: ElementId) -> Option<ElementId> {
        let close = self.tree.close(el.handle());
        let token = self.is_token.successor1(el.handle())?;
        (token < close).then_some(ElementId::new(token))
    }

    pub(crate) fn last_token(&self, el: ElementId) -> Option<ElementId> {
        let close = self.tree.close(el.handle());
        let token = self.is_token.predecessor1(close)?;
        (el.handle() < token).then_some(ElementId::new(token))
    }

    pub(crate) fn next_sibling_element(&self, el: ElementId) -> Option<ElementId> {
        let idx = self.tree.next_sibling(el.handle())?;
        Some(ElementId::new(idx))
    }

    pub(crate) fn prev_sibling_element(&self, el: ElementId) -> Option<ElementId> {
        let idx = self.tree.prev_sibling(el.handle())?;
        Some(ElementId::new(idx))
    }

    pub(crate) fn next_sibling_node(&self, el: ElementId) -> Option<ElementId> {
        let mut sibling = self.next_sibling_element(el)?;
        while self.is_token.is1(sibling.handle()) {
            sibling = self.next_sibling_element(sibling)?;
        }
        Some(sibling)
    }

    pub(crate) fn prev_sibling_node(&self, el: ElementId) -> Option<ElementId> {
        let mut sibling = self.prev_sibling_element(el)?;
        while self.is_token.is1(sibling.handle()) {
            sibling = self.prev_sibling_element(sibling)?;
        }
        Some(sibling)
    }

    pub(crate) fn next_token(&self, el: ElementId) -> Option<ElementId> {
        self.is_token.successor1(el.handle()).map(ElementId::new)
    }

    pub(crate) fn prev_token(&self, el: ElementId) -> Option<ElementId> {
        self.is_token.predecessor1(el.handle()).map(ElementId::new)
    }

    pub(crate) fn token_at_offset_in_subtree(
        &self,
        el: ElementId,
        offset: TextSize,
    ) -> TokenAtOffset<ElementId> {
        self.token_at_offset(offset).filter(|&token| {
            el.handle() < token.handle() && token.handle() < self.tree.close(el.handle())
        })
    }

    fn token_at_offset(&self, offset: TextSize) -> TokenAtOffset<ElementId> {
        let token_rank = self.token_start.rank1(u32::from(offset) as usize);
        let boundary = self.token_start.is1(u32::from(offset) as usize);
        let token_index = token_rank.saturating_sub(!boundary as usize);
        let right = ElementId::new(self.is_token.select1(token_index));
        if boundary
            && let Some(left) = self
                .is_token
                .predecessor1(right.handle())
                .map(ElementId::new)
        {
            TokenAtOffset::Between(left, right)
        } else {
            TokenAtOffset::Single(right)
        }
    }

    pub(crate) fn covering_element(&self, el: ElementId, range: TextRange) -> ElementId {
        let lhs = self.token_at_offset_in_subtree(el, range.start());
        if range.is_empty() {
            return lhs.right_biased().unwrap_or(el);
        }
        let lhs = lhs.right_biased().unwrap();
        let rhs = self
            .token_at_offset_in_subtree(el, range.end())
            .left_biased()
            .unwrap();
        ElementId::new(self.tree.lca(lhs.handle(), rhs.handle()))
    }
}

/// An opaque handle to some element
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct ElementId {
    handle: u32,
}

impl ElementId {
    pub(crate) const ROOT: ElementId = ElementId { handle: 0 };

    fn new(idx: usize) -> ElementId {
        debug_assert!(idx <= u32::MAX as usize);
        ElementId { handle: idx as u32 }
    }

    fn handle(&self) -> usize {
        self.handle as usize
    }
}

/// Reference to text in some [`ParseText`]. Basically, a fancy `&str`.
///
/// Currently, the primary way to consume this text slice is to call [`ToString::to_string`].
///
/// The reason there is no `as_str` conversion is that this text might be represented by a non-continuous buffer.
/// Maybe we will add iteration over these chunks in the future.
/// This will be specifically important once we introduce tree/rope to the [`ParseText`].
///
/// [`ParseText`]: crate::ParseText
#[derive(Clone)]
pub struct TextSlice<L: Language> {
    chunk: cursor::ParseCursor<L>,
    range: TextRange,
}

impl<L: Language> Eq for TextSlice<L> {}

impl<L: Language> PartialEq for TextSlice<L> {
    fn eq(&self, other: &Self) -> bool {
        if self.range.len() != other.range.len() {
            return false;
        }
        if self.range == other.range && self.chunk == other.chunk {
            return true;
        }
        self.as_str() == other.as_str()
    }
}

impl<L: Language> TextSlice<L> {
    pub(crate) fn new(chunk: cursor::ParseCursor<L>, range: TextRange) -> Self {
        Self { chunk, range }
    }

    /// Length of this text
    pub fn len(&self) -> TextSize {
        self.range.len()
    }

    /// Is this text empty
    pub fn is_empty(&self) -> bool {
        self.range.is_empty()
    }

    fn as_str(&self) -> &str {
        &self.chunk.str[self.range]
    }

    /// Slices this text slice to a given range.
    /// Range is specified relative to the slice: 0..self.len().
    pub fn slice(&self, range: TextRange) -> TextSlice<L> {
        let range = range + self.range.start();
        assert!(
            self.range.contains_range(range),
            "invalid slice, range {:?}, slice {:?}",
            self.range,
            range
        );
        TextSlice {
            chunk: self.chunk.clone(),
            range,
        }
    }

    /// Runs fold over all chunks of this text.
    pub fn try_fold_chunks<T, E>(
        &self,
        init: T,
        mut f: impl FnMut(T, &str) -> Result<T, E>,
    ) -> Result<T, E> {
        f(init, self.as_str())
    }

    /// Runs falliable operation over all chunks of this text.
    pub fn try_for_each_chunk<E>(&self, mut f: impl FnMut(&str) -> Result<(), E>) -> Result<(), E> {
        f(self.as_str())
    }

    /// Runs operation over all chunks of this text.
    pub fn for_each_chunk(&self, mut f: impl FnMut(&str)) {
        f(self.as_str())
    }

    pub(crate) fn floor_char_boundary(&self, index: usize) -> usize {
        self.as_str().floor_char_boundary(index)
    }
}

impl<L: Language> fmt::Debug for TextSlice<L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        fmt::Debug::fmt(self.as_str(), f)
    }
}

impl<L: Language> fmt::Display for TextSlice<L> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.try_for_each_chunk(|chunk| fmt::Display::fmt(chunk, f))
    }
}

impl<L: Language> From<TextSlice<L>> for String {
    fn from(text: TextSlice<L>) -> String {
        text.to_string()
    }
}

impl<L: Language> PartialEq<str> for TextSlice<L> {
    fn eq(&self, mut rhs: &str) -> bool {
        self.try_for_each_chunk(|chunk| {
            if !rhs.starts_with(chunk) {
                return Err(());
            }
            rhs = &rhs[chunk.len()..];
            Ok(())
        })
        .is_ok()
            && rhs.is_empty()
    }
}

impl<L: Language> PartialEq<TextSlice<L>> for str {
    fn eq(&self, rhs: &TextSlice<L>) -> bool {
        rhs == self
    }
}

impl<L: Language> PartialEq<&'_ str> for TextSlice<L> {
    fn eq(&self, rhs: &&str) -> bool {
        self == *rhs
    }
}

impl<L: Language> PartialEq<TextSlice<L>> for &'_ str {
    fn eq(&self, rhs: &TextSlice<L>) -> bool {
        rhs == self
    }
}
