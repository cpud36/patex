//! This module mostly implements fancy API wrappers.
//! All the heavy lifting is done by [`crate::chunk`].

use std::fmt;

use text_size::{TextRange, TextSize};

use crate::{
    ElementId, Language, NodeOrToken, ParseText, TextSlice, TokenAtOffset, WalkEvent,
    cursor::ParseCursor,
};

/// Primary usage of [`NodeOrToken`]. The simplest representation of the tree element.
pub type SyntaxElement<L> = NodeOrToken<SyntaxNode<L>, SyntaxToken<L>>;

impl<L: Language> From<SyntaxNode<L>> for SyntaxElement<L> {
    fn from(value: SyntaxNode<L>) -> Self {
        SyntaxElement::Node(value)
    }
}

impl<L: Language> From<SyntaxToken<L>> for SyntaxElement<L> {
    fn from(value: SyntaxToken<L>) -> Self {
        SyntaxElement::Token(value)
    }
}

/// An owned cursor to some node in the [`ParseText`].
///
/// Retains its position, parent and siblings. Allows tree traversals.
///
/// A node contains other nodes and tokens.
/// A node does not contain a text directly.
/// All text inside a node is composed from the text of descendant tokens.
///
/// # Equality
///
/// It implements identity-based equality.
/// That is syntax nodes are only equal if they belong to the same tree,
/// and the same element in this tree.
/// If they come from different trees, even if the tree contains the same contents,
/// they are not equal.
/// Likewise, if two syntax nodes have equal text content, but are located at different offsets in a tree - they are not equal.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SyntaxNode<L: Language> {
    chunk: ParseCursor<L>,
    node: ElementId,
}

/// An owned cursor to a token in the [`ParseText`].
///
/// Like [`SyntaxNode`], but represents the token itself.
/// Actually contains some text. Cannot have nodes as children.
///
/// Identity-based equality and cursor semantics like [`SyntaxNode`].
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SyntaxToken<L: Language> {
    chunk: ParseCursor<L>,
    token: ElementId,
}

impl<L: Language> SyntaxNode<L> {
    /// Creates a syntax node for the root node in the [`ParseText`].
    pub fn new_root(text: ParseText<L>) -> SyntaxNode<L> {
        SyntaxNode {
            chunk: ParseCursor::new(text),
            node: ElementId::ROOT,
        }
    }

    /// Returns this node's kind.
    pub fn kind(&self) -> L::Kind {
        self.chunk.kind(self.node)
    }

    /// Returns the text range that this node corresponds to.
    ///
    /// Matches the text range of all children.
    pub fn text_range(&self) -> TextRange {
        self.chunk.text_range(self.node)
    }

    /// Returns the actual string contents of this node.
    ///
    /// The string contents are equal to the text of the children combined sequentially.
    pub fn text(&self) -> TextSlice<L> {
        TextSlice::new(self.chunk.clone(), self.text_range())
    }

    /// Finds a parent node. Returns None for the root.
    pub fn parent(&self) -> Option<SyntaxNode<L>> {
        let node = self.chunk.parent(self.node)?;
        Some(SyntaxNode {
            chunk: self.chunk.clone(),
            node,
        })
    }

    /// Root node of the tree.
    ///
    /// For the root, returns itself.
    pub fn tree_root(&self) -> SyntaxNode<L> {
        self.ancestors().last().unwrap()
    }

    /// All ancestor nodes starting from self. Never empty.
    ///
    /// That is this node, parent node, grandparent node, and so on up to the root.
    pub fn ancestors(&self) -> SyntaxAncestors<L> {
        SyntaxAncestors::new(self.clone())
    }

    /// Finds first direct child node.
    pub fn first_child(&self) -> Option<SyntaxNode<L>> {
        Some(SyntaxNode {
            chunk: self.chunk.clone(),
            node: self.chunk.first_child_node(self.node)?,
        })
    }

    /// Finds last direct child node.
    pub fn last_child(&self) -> Option<SyntaxNode<L>> {
        Some(SyntaxNode {
            chunk: self.chunk.clone(),
            node: self.chunk.last_child_node(self.node)?,
        })
    }

    /// Finds first direct child.
    pub fn first_child_or_token(&self) -> Option<SyntaxElement<L>> {
        let child = self.chunk.first_child_element(self.node)?;
        Some(self.chunk.new_element(child))
    }

    /// Finds last direct child.
    pub fn last_child_or_token(&self) -> Option<SyntaxElement<L>> {
        let child = self.chunk.last_child_element(self.node)?;
        Some(self.chunk.new_element(child))
    }

    /// Finds first token in the subtree.
    ///
    /// May find tokens that are not directly attached to this node.
    /// For example, if the first child is a node, then the first token is likely inside the child (the child might be empty).
    pub fn first_token(&self) -> Option<SyntaxToken<L>> {
        Some(SyntaxToken {
            chunk: self.chunk.clone(),
            token: self.chunk.first_token(self.node)?,
        })
    }

    /// Find last token in the subtree.
    ///
    /// May find tokens that are not directly attached to this node.
    /// For example, if the last child is a node, then the last token is likely inside the child.
    pub fn last_token(&self) -> Option<SyntaxToken<L>> {
        Some(SyntaxToken {
            chunk: self.chunk.clone(),
            token: self.chunk.last_token(self.node)?,
        })
    }

    /// Finds next sibling node inside the parent.
    ///
    /// Only limited to the children of our parent, does not walk past them.
    pub fn next_sibling(&self) -> Option<SyntaxNode<L>> {
        Some(SyntaxNode {
            chunk: self.chunk.clone(),
            node: self.chunk.next_sibling_node(self.node)?,
        })
    }

    /// Finds previous sibling node inside the parent.
    ///
    /// Only limited to the children of our parent, does not walk past them.
    pub fn prev_sibling(&self) -> Option<SyntaxNode<L>> {
        Some(SyntaxNode {
            chunk: self.chunk.clone(),
            node: self.chunk.prev_sibling_node(self.node)?,
        })
    }

    /// Finds next sibling element inside the parent.
    ///
    /// Only limited to the children of our parent, does not walk past them.
    pub fn next_sibling_or_token(&self) -> Option<SyntaxElement<L>> {
        let sibling = self.chunk.next_sibling_element(self.node)?;
        Some(self.chunk.new_element(sibling))
    }

    /// Finds previous sibling element inside the parent.
    ///
    /// Only limited to the children of our parent, does not walk past them.
    pub fn prev_sibling_or_token(&self) -> Option<SyntaxElement<L>> {
        let sibling = self.chunk.prev_sibling_element(self.node)?;
        Some(self.chunk.new_element(sibling))
    }

    /// All (direct) children nodes. May be empty.
    ///
    /// If you are also interested in directly attached tokens, see [`Self::children_with_tokens`].
    pub fn children(&self) -> SyntaxChildren<L> {
        SyntaxChildren::new(self.clone())
    }

    /// All (direct) children nodes and tokens, in order.
    ///
    /// Only includes tokens directly attached to this node.
    pub fn children_with_tokens(&self) -> SyntaxElementChildren<L> {
        SyntaxElementChildren::new(self.clone())
    }

    /// All descendants in the subtree of this node, in preorder.
    /// Starts with the current node.
    ///
    /// Tokens are skipped: only nodes are visited, unlike [`Self::descendants_with_tokens`].
    pub fn descendants(&self) -> Descendants<L> {
        Descendants::new(self.clone())
    }

    /// All descendants in the subtree of this node, in preorder.
    /// Starts with the current node.
    ///
    /// Includes direct children, their children, and so on.
    /// A node is output before its children.
    pub fn descendants_with_tokens(&self) -> DescendantsWithTokens<L> {
        DescendantsWithTokens::new(self.clone())
    }

    /// Walks the whole subtree and outputs Enter/Leave events for all descendant nodes, excluding tokens.
    /// Starts with the current node.
    ///
    /// If you are also interested in tokens, see [`Self::preorder_with_tokens`].
    pub fn preorder(&self) -> Preorder<L> {
        Preorder::new(self.clone())
    }

    /// Walks the whole subtree and outputs Enter/Leave events for all descendants.
    /// Starts with the current node.
    ///
    /// If you are only interested in the elements, see [`Self::descendants_with_tokens`].
    pub fn preorder_with_tokens(&self) -> PreorderWithTokens<L> {
        PreorderWithTokens::new(self.clone())
    }

    /// Find a token in the subtree corresponding to this node, which covers the offset.
    ///
    /// Precondition: offset must be withing node's range.
    pub fn token_at_offset(&self, offset: TextSize) -> TokenAtOffset<SyntaxToken<L>> {
        let range = self.text_range();
        assert!(
            range.contains_inclusive(offset),
            "Bad offset: range {range:?} offset {offset:?}"
        );
        if range.is_empty() {
            return TokenAtOffset::None;
        }
        self.chunk
            .token_at_offset_in_subtree(self.node, offset)
            .map(|token| SyntaxToken {
                chunk: self.chunk.clone(),
                token,
            })
    }

    /// Return the deepest node or token in the current subtree that fully
    /// contains the range. If the range is empty and is contained in two leaf
    /// nodes, either one can be returned.
    ///
    /// Precondition: range must be contained withing the current node
    pub fn covering_element(&self, range: TextRange) -> SyntaxElement<L> {
        let node_range = self.text_range();
        assert!(
            node_range.contains_range(range),
            "Bad offset: node range {node_range:?} range {range:?}"
        );
        let el = self.chunk.covering_element(self.node, range);
        self.chunk.new_element(el)
    }
}

impl<L: Language> SyntaxToken<L> {
    /// Returns this token's kind.
    pub fn kind(&self) -> L::Kind {
        self.chunk.kind(self.token)
    }

    /// Text range that this token represents.
    pub fn text_range(&self) -> TextRange {
        self.chunk.text_range(self.token)
    }

    /// Text attached to this token.
    pub fn text(&self) -> TextSlice<L> {
        TextSlice::new(self.chunk.clone(), self.text_range())
    }

    /// Text as a single continious string.
    #[deprecated = "In the future we might split large tokens into multiple chunks. Use Self::text instead"]
    pub fn text_str(&self) -> &str {
        self.chunk.text_for_range(self.text_range())
    }

    /// Parent node of this token. Always exists, since a token cannot be root.
    pub fn parent(&self) -> SyntaxNode<L> {
        let parent = self.chunk.parent(self.token).unwrap();
        SyntaxNode {
            chunk: self.chunk.clone(),
            node: parent,
        }
    }

    /// Root node of the tree.
    pub fn tree_root(&self) -> SyntaxNode<L> {
        self.ancestors().last().unwrap()
    }

    /// All ancestor nodes starting from the parent.
    pub fn ancestors(&self) -> SyntaxAncestors<L> {
        self.parent().ancestors()
    }

    /// Finds next sibling element inside the parent.
    ///
    /// Only limited to the children of our parent, does not walk past them.
    pub fn next_sibling_or_token(&self) -> Option<SyntaxElement<L>> {
        let sibling = self.chunk.next_sibling_element(self.token)?;
        Some(self.chunk.new_element(sibling))
    }

    /// Finds previous sibling element inside the parent.
    ///
    /// Only limited to the children of our parent, does not walk past them.
    pub fn prev_sibling_or_token(&self) -> Option<SyntaxElement<L>> {
        let sibling = self.chunk.prev_sibling_element(self.token)?;
        Some(self.chunk.new_element(sibling))
    }

    /// Finds next token in the whole tree.
    ///
    /// May walk past the parent.
    pub fn next_token(&self) -> Option<SyntaxToken<L>> {
        Some(SyntaxToken {
            chunk: self.chunk.clone(),
            token: self.chunk.next_token(self.token)?,
        })
    }

    /// Finds previous token in the whole tree.
    ///
    /// May walk past the parent.
    pub fn prev_token(&self) -> Option<SyntaxToken<L>> {
        Some(SyntaxToken {
            chunk: self.chunk.clone(),
            token: self.chunk.prev_token(self.token)?,
        })
    }
}

impl<L: Language> ParseCursor<L> {
    fn new_element(&self, el: ElementId) -> SyntaxElement<L> {
        if self.is_node(el) {
            NodeOrToken::Node(SyntaxNode {
                chunk: self.clone(),
                node: el,
            })
        } else {
            NodeOrToken::Token(SyntaxToken {
                chunk: self.clone(),
                token: el,
            })
        }
    }
}

impl<L: Language> SyntaxElement<L> {
    /// Kind attached to corresponding node or token.
    pub fn kind(&self) -> L::Kind {
        match self {
            NodeOrToken::Node(it) => it.kind(),
            NodeOrToken::Token(it) => it.kind(),
        }
    }

    /// Text range that this element covers.
    pub fn text_range(&self) -> TextRange {
        match self {
            NodeOrToken::Node(it) => it.text_range(),
            NodeOrToken::Token(it) => it.text_range(),
        }
    }

    /// Text that this element covers.
    pub fn text(&self) -> TextSlice<L> {
        match self {
            NodeOrToken::Node(it) => it.text(),
            NodeOrToken::Token(it) => it.text(),
        }
    }

    /// Parent node of this element.
    pub fn parent(&self) -> Option<SyntaxNode<L>> {
        match self {
            NodeOrToken::Node(it) => it.parent(),
            NodeOrToken::Token(it) => Some(it.parent()),
        }
    }

    /// Root node of the tree.
    ///
    /// If this element is the root, returns itself.
    pub fn tree_root(&self) -> SyntaxNode<L> {
        match self {
            NodeOrToken::Node(it) => it.tree_root(),
            NodeOrToken::Token(it) => it.tree_root(),
        }
    }

    /// Finds next sibling element inside the parent.
    ///
    /// Only limited to the children of our parent, does not walk past them.
    pub fn next_sibling_or_token(&self) -> Option<SyntaxElement<L>> {
        match self {
            NodeOrToken::Node(it) => it.next_sibling_or_token(),
            NodeOrToken::Token(it) => it.next_sibling_or_token(),
        }
    }

    /// Finds previous sibling element inside the parent.
    ///
    /// Only limited to the children of our parent, does not walk past them.
    pub fn prev_sibling_or_token(&self) -> Option<SyntaxElement<L>> {
        match self {
            NodeOrToken::Node(it) => it.prev_sibling_or_token(),
            NodeOrToken::Token(it) => it.prev_sibling_or_token(),
        }
    }
}

impl<L: Language> fmt::Debug for SyntaxNode<L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !f.alternate() {
            write!(f, "{:?}@{:?}", self.kind(), self.text_range())
        } else {
            let mut level = 0;
            for event in self.preorder_with_tokens() {
                match event {
                    WalkEvent::Enter(element) => {
                        for _ in 0..level {
                            write!(f, "  ")?;
                        }
                        match element {
                            NodeOrToken::Node(node) => writeln!(f, "{:?}", node)?,
                            NodeOrToken::Token(token) => writeln!(f, "{:?}", token)?,
                        }
                        level += 1;
                    }
                    WalkEvent::Leave(_) => level -= 1,
                }
            }
            assert_eq!(level, 0);
            Ok(())
        }
    }
}

impl<L: Language> fmt::Display for SyntaxNode<L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.text(), f)
    }
}

impl<L: Language> fmt::Debug for SyntaxToken<L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}@{:?}", self.kind(), self.text_range())?;
        let text = self.text();
        if text.len() < TextSize::new(25) {
            write!(f, " {text:?}")?;
        } else {
            let end = TextSize::new(text.floor_char_boundary(25) as u32);
            let range = TextRange::new(TextSize::new(0), end);
            write!(f, " {:?}", format!("{} ...", text.slice(range)))?;
        }
        Ok(())
    }
}

impl<L: Language> fmt::Display for SyntaxToken<L> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.text(), f)
    }
}

/// Iterator over ancestors of a node or element. See [`SyntaxNode::ancestors`].
#[derive(Clone)]
pub struct SyntaxAncestors<L: Language> {
    next: Option<SyntaxNode<L>>,
}

impl<L: Language> SyntaxAncestors<L> {
    fn new(first: SyntaxNode<L>) -> Self {
        Self { next: Some(first) }
    }
}

impl<L: Language> Iterator for SyntaxAncestors<L> {
    type Item = SyntaxNode<L>;

    fn next(&mut self) -> Option<Self::Item> {
        let cur = self.next.take()?;
        self.next = cur.parent();
        Some(cur)
    }
}

/// Iterator over direct child nodes, excluding tokens. See [`SyntaxNode::children`].
#[derive(Clone)]
pub struct SyntaxChildren<L: Language> {
    next: Option<SyntaxNode<L>>,
}

impl<L: Language> SyntaxChildren<L> {
    fn new(parent: SyntaxNode<L>) -> Self {
        Self {
            next: parent.first_child(),
        }
    }
}

impl<L: Language> Iterator for SyntaxChildren<L> {
    type Item = SyntaxNode<L>;

    fn next(&mut self) -> Option<Self::Item> {
        let cur = self.next.take()?;
        self.next = cur.next_sibling();
        Some(cur)
    }
}

/// Iterator over direct children, includes tokens. See [`SyntaxNode::children_with_tokens`].
#[derive(Clone)]
pub struct SyntaxElementChildren<L: Language> {
    next: Option<SyntaxElement<L>>,
}

impl<L: Language> SyntaxElementChildren<L> {
    fn new(parent: SyntaxNode<L>) -> Self {
        Self {
            next: parent.first_child_or_token(),
        }
    }
}

impl<L: Language> Iterator for SyntaxElementChildren<L> {
    type Item = SyntaxElement<L>;

    fn next(&mut self) -> Option<Self::Item> {
        let cur = self.next.take()?;
        self.next = cur.next_sibling_or_token();
        Some(cur)
    }
}

/// Preorder walk over a subtree, excluding tokens. See [`SyntaxNode::preorder`].
#[derive(Clone)]
pub struct Preorder<L: Language> {
    start: SyntaxNode<L>,
    next: Option<WalkEvent<SyntaxNode<L>>>,
    skip_subtree: bool,
}

impl<L: Language> Preorder<L> {
    fn new(start: SyntaxNode<L>) -> Self {
        let next = Some(WalkEvent::Enter(start.clone()));
        Self {
            start,
            next,
            skip_subtree: false,
        }
    }

    /// Skips the subtree of the node yielded by the last [`WalkEvent::Enter`] event.
    pub fn skip_subtree(&mut self) {
        self.skip_subtree = true;
    }

    #[cold]
    fn do_skip(&mut self) {
        self.next = self.next.take().map(|next| match next {
            WalkEvent::Enter(child) => WalkEvent::Leave(child.parent().unwrap()),
            WalkEvent::Leave(node) => WalkEvent::Leave(node),
        });
    }
}

impl<L: Language> Iterator for Preorder<L> {
    type Item = WalkEvent<SyntaxNode<L>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.skip_subtree {
            self.do_skip();
            self.skip_subtree = false;
        }
        let next = self.next.take();
        self.next = next.as_ref().and_then(|next| {
            Some(match next {
                WalkEvent::Enter(node) => match node.first_child() {
                    Some(child) => WalkEvent::Enter(child),
                    None => WalkEvent::Leave(node.clone()),
                },
                WalkEvent::Leave(node) if node == &self.start => return None,
                WalkEvent::Leave(node) => match node.next_sibling() {
                    Some(sibling) => WalkEvent::Enter(sibling),
                    None => WalkEvent::Leave(node.parent()?),
                },
            })
        });
        next
    }
}

/// Preorder walk over a subtree. See [`SyntaxNode::preorder_with_tokens`].
#[derive(Clone)]
pub struct PreorderWithTokens<L: Language> {
    start: SyntaxElement<L>,
    next: Option<WalkEvent<SyntaxElement<L>>>,
    skip_subtree: bool,
}

impl<L: Language> PreorderWithTokens<L> {
    fn new(start: SyntaxNode<L>) -> Self {
        let next = Some(WalkEvent::Enter(start.clone().into()));
        Self {
            start: start.into(),
            next,
            skip_subtree: false,
        }
    }

    /// Skips the subtree of the element yielded by the last [`WalkEvent::Enter`] event.
    pub fn skip_subtree(&mut self) {
        self.skip_subtree = true;
    }

    #[cold]
    fn do_skip(&mut self) {
        self.next = self.next.take().map(|next| match next {
            WalkEvent::Enter(el) => WalkEvent::Leave(el.parent().unwrap().into()),
            WalkEvent::Leave(el) => WalkEvent::Leave(el),
        });
    }
}

impl<L: Language> Iterator for PreorderWithTokens<L> {
    type Item = WalkEvent<SyntaxElement<L>>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.skip_subtree {
            self.do_skip();
            self.skip_subtree = false;
        }
        let next = self.next.take();
        self.next = next.as_ref().and_then(|next| {
            Some(match next {
                WalkEvent::Enter(el) => match el {
                    NodeOrToken::Node(node) => match node.first_child_or_token() {
                        Some(child) => WalkEvent::Enter(child),
                        None => WalkEvent::Leave(el.clone()),
                    },
                    NodeOrToken::Token(_) => WalkEvent::Leave(el.clone()),
                },
                WalkEvent::Leave(el) if el == &self.start => return None,
                WalkEvent::Leave(el) => match el.next_sibling_or_token() {
                    Some(sibling) => WalkEvent::Enter(sibling),
                    None => WalkEvent::Leave(el.parent()?.into()),
                },
            })
        });
        next
    }
}

/// Iterator over all descendant nodes in a subtree, excluding tokens. See [`SyntaxNode::descendants`].
#[derive(Clone)]
pub struct Descendants<L: Language> {
    preorder: Preorder<L>,
}

impl<L: Language> Descendants<L> {
    fn new(start: SyntaxNode<L>) -> Descendants<L> {
        Descendants {
            preorder: Preorder::new(start),
        }
    }
}

impl<L: Language> Iterator for Descendants<L> {
    type Item = SyntaxNode<L>;

    fn next(&mut self) -> Option<Self::Item> {
        Some(loop {
            match self.preorder.next()? {
                WalkEvent::Enter(node) => break node,
                WalkEvent::Leave(_) => continue,
            }
        })
    }
}

/// Iterator over all descendants in a subtree. See [`SyntaxNode::descendants_with_tokens`].
#[derive(Clone)]
pub struct DescendantsWithTokens<L: Language> {
    preorder: PreorderWithTokens<L>,
}

impl<L: Language> DescendantsWithTokens<L> {
    fn new(start: SyntaxNode<L>) -> DescendantsWithTokens<L> {
        DescendantsWithTokens {
            preorder: PreorderWithTokens::new(start),
        }
    }
}

impl<L: Language> Iterator for DescendantsWithTokens<L> {
    type Item = SyntaxElement<L>;

    fn next(&mut self) -> Option<Self::Item> {
        Some(loop {
            match self.preorder.next()? {
                WalkEvent::Enter(el) => break el,
                WalkEvent::Leave(_) => continue,
            }
        })
    }
}

/// A "pointer" to a [`SyntaxNode`], via location in the source code.
#[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
pub struct SyntaxNodePtr<L: Language> {
    kind: L::Kind,
    range: TextRange,
    node: ElementId,
}

impl<L: Language> SyntaxNodePtr<L> {
    /// Returns a [`SyntaxNodePtr`] for the node.
    pub fn new(node: &SyntaxNode<L>) -> Self {
        Self {
            kind: node.kind(),
            range: node.text_range(),
            node: node.node,
        }
    }

    /// "Dereferences" the pointer to get the [`SyntaxNode`] it points to.
    ///
    /// Returns `None` if the node is not found, so make sure that the `root`
    /// syntax tree is equivalent to (i.e. is build from the same text from) the
    /// tree which was originally used to get this [`SyntaxNodePtr`].
    ///
    /// Also returns `None` if `root` is not actually a root (i.e. it has a
    /// parent).
    pub fn to_node(&self, root: &SyntaxNode<L>) -> SyntaxNode<L> {
        assert!(
            root.parent().is_none()
                && root.chunk.is_node(self.node)
                && root.chunk.kind(self.node) == self.kind,
            "can't resolve {self:?} with {root:?}"
        );
        SyntaxNode {
            chunk: root.chunk.clone(),
            node: self.node,
        }
    }

    /// Returns the kind of the syntax node this points to.
    pub fn kind(&self) -> L::Kind {
        self.kind
    }

    /// Returns the range of the syntax node this points to.
    pub fn text_range(&self) -> TextRange {
        self.range
    }
}
