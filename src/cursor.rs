use std::{
    hash::{Hash, Hasher},
    marker::PhantomData,
};

use crate::{Language, ParseText, chunk::ParseChunk};

/// Represents a cursor to chunk in some [`ParseText`].
///
/// Implements identity-based equality.
///
/// Since currently we store [`ParseText`] in a single chunk,
/// this is mostly equivalent to the parse text itself.
///
/// But the plan is to convert parse text to a tree.
/// Then this cursor will point to an exact chunk in the tree.
/// But it will also remember the root, and the parent.
#[derive(Clone)]
pub(crate) struct ParseCursor<L: Language> {
    text: ParseText<L>,
    // We are likely to add Rc here, so avoid implementing Send.
    non_send: PhantomData<*const ()>,
}

impl<L: Language> std::ops::Deref for ParseCursor<L> {
    type Target = ParseChunk<L>;

    fn deref(&self) -> &Self::Target {
        self.text.chunk()
    }
}

impl<L: Language> PartialEq for ParseCursor<L> {
    fn eq(&self, other: &Self) -> bool {
        self.text.key() == other.text.key()
    }
}

impl<L: Language> Eq for ParseCursor<L> {}

impl<L: Language> Hash for ParseCursor<L> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.text.key().hash(state)
    }
}

impl<L: Language> ParseCursor<L> {
    pub(crate) fn new(text: ParseText<L>) -> Self {
        Self {
            text,
            non_send: PhantomData,
        }
    }
}
