use std::{fmt, ops::Deref};

/// Represents either a node or a token. E.g. `NodeOrToken<SyntaxNode, SyntaxToken>`.
///
/// Primarily used as [`crate::SyntaxElement`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeOrToken<N, T> {
    /// A node.
    Node(N),
    /// A token.
    Token(T),
}

impl<N, T> NodeOrToken<N, T> {
    /// Converts into corresponding node, discarding token.
    pub fn into_node(self) -> Option<N> {
        match self {
            NodeOrToken::Node(node) => Some(node),
            NodeOrToken::Token(_) => None,
        }
    }

    /// Converts into corresponding token, discarding node.
    pub fn into_token(self) -> Option<T> {
        match self {
            NodeOrToken::Node(_) => None,
            NodeOrToken::Token(token) => Some(token),
        }
    }

    /// Get corresponding node variant, by ref.
    pub fn as_node(&self) -> Option<&N> {
        match self {
            NodeOrToken::Node(node) => Some(node),
            NodeOrToken::Token(_) => None,
        }
    }

    /// Get corresponding token variant, by ref.
    pub fn as_token(&self) -> Option<&T> {
        match self {
            NodeOrToken::Node(_) => None,
            NodeOrToken::Token(token) => Some(token),
        }
    }

    /// Projects outer reference to the inner variants. Like [`Option::as_ref`].
    pub fn as_ref(&self) -> NodeOrToken<&N, &T> {
        match self {
            NodeOrToken::Node(node) => NodeOrToken::Node(node),
            NodeOrToken::Token(token) => NodeOrToken::Token(token),
        }
    }

    /// Projects outer reference to the inner variants. Like [`Option::as_deref`].
    pub fn as_deref(&self) -> NodeOrToken<&N::Target, &T::Target>
    where
        N: Deref,
        T: Deref,
    {
        match self {
            NodeOrToken::Node(node) => NodeOrToken::Node(node.deref()),
            NodeOrToken::Token(token) => NodeOrToken::Token(token.deref()),
        }
    }
}

impl<N: Clone, T: Clone> NodeOrToken<&N, &T> {
    /// Clones corresponding inner variants.
    pub fn cloned(&self) -> NodeOrToken<N, T> {
        match *self {
            NodeOrToken::Node(node) => NodeOrToken::Node(node.clone()),
            NodeOrToken::Token(token) => NodeOrToken::Token(token.clone()),
        }
    }
}

impl<N: fmt::Display, T: fmt::Display> fmt::Display for NodeOrToken<N, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NodeOrToken::Node(node) => fmt::Display::fmt(node, f),
            NodeOrToken::Token(token) => fmt::Display::fmt(token, f),
        }
    }
}
