use crate::{Language, NodeOrToken, SyntaxElement, SyntaxNode, SyntaxToken};

/// A convenience trait for types that are essentially a syntax element.
///
/// Notable implementations are [`SyntaxNode`] and [`SyntaxToken`].
///
/// All syntax_element functions must return semantically the same element.
///
/// See also [`AsNode`] and [`AsToken`].
pub trait AsElement {
    /// Language this element belongs to.
    type Lang: Language;

    /// The underlying syntax element, by ref.
    ///
    /// If you have e.g. a [`SyntaxNode`], you can call `node.syntax_element()` in this method implementation.
    fn syntax_element(&self) -> NodeOrToken<&SyntaxNode<Self::Lang>, &SyntaxToken<Self::Lang>>;

    /// Convenience to get owned syntax element.
    fn to_syntax_element(&self) -> SyntaxElement<Self::Lang> {
        self.syntax_element().cloned()
    }
}
impl<T: AsElement> AsElement for &'_ T {
    type Lang = T::Lang;

    fn syntax_element(&self) -> NodeOrToken<&SyntaxNode<Self::Lang>, &SyntaxToken<Self::Lang>> {
        T::syntax_element(self)
    }
}

/// A convenience for types that are actually a SyntaxNode.
///
/// # Invariant
///
/// The [`AsElement::syntax_element`] must be equal to [`AsNode::syntax`].
pub trait AsNode: AsElement {
    /// The underlying syntax node.
    fn syntax(&self) -> &SyntaxNode<Self::Lang> {
        self.syntax_element().as_node().unwrap()
    }
}

/// A convenience for types that are actually a SyntaxToken.
///
/// # Invariant
///
/// The [`AsElement::syntax_element`] must be equal to [`AsToken::syntax`].
pub trait AsToken: AsElement {
    /// The underlying syntax token.
    fn syntax(&self) -> &SyntaxToken<Self::Lang> {
        self.syntax_element().as_token().unwrap()
    }
}

impl<T: AsNode> AsNode for &'_ T {
    fn syntax(&self) -> &SyntaxNode<Self::Lang> {
        T::syntax(self)
    }
}

impl<T: AsToken> AsToken for &'_ T {
    fn syntax(&self) -> &SyntaxToken<Self::Lang> {
        T::syntax(self)
    }
}

impl<L: Language> AsElement for SyntaxElement<L> {
    type Lang = L;

    fn syntax_element(&self) -> NodeOrToken<&SyntaxNode<Self::Lang>, &SyntaxToken<Self::Lang>> {
        self.as_ref()
    }
}

impl<L: Language> AsNode for SyntaxNode<L> {}
impl<L: Language> AsElement for SyntaxNode<L> {
    type Lang = L;

    fn syntax_element(&self) -> NodeOrToken<&SyntaxNode<Self::Lang>, &SyntaxToken<Self::Lang>> {
        NodeOrToken::Node(self)
    }
}

impl<L: Language> AsToken for SyntaxToken<L> {}
impl<L: Language> AsElement for SyntaxToken<L> {
    type Lang = L;

    fn syntax_element(&self) -> NodeOrToken<&SyntaxNode<Self::Lang>, &SyntaxToken<Self::Lang>> {
        NodeOrToken::Token(self)
    }
}

impl<L: Language> PartialEq<SyntaxNode<L>> for SyntaxElement<L> {
    fn eq(&self, other: &SyntaxNode<L>) -> bool {
        self.syntax_element() == other.syntax_element()
    }
}

impl<L: Language> PartialEq<SyntaxToken<L>> for SyntaxElement<L> {
    fn eq(&self, other: &SyntaxToken<L>) -> bool {
        self.syntax_element() == other.syntax_element()
    }
}

impl<L: Language> PartialEq<SyntaxElement<L>> for SyntaxNode<L> {
    fn eq(&self, other: &SyntaxElement<L>) -> bool {
        self.syntax_element() == other.syntax_element()
    }
}

impl<L: Language> PartialEq<SyntaxToken<L>> for SyntaxNode<L> {
    fn eq(&self, other: &SyntaxToken<L>) -> bool {
        self.syntax_element() == other.syntax_element()
    }
}
