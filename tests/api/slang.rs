#![allow(unused)]

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(non_camel_case_types)]
pub enum SyntaxKind {
    L_PAREN,
    R_PAREN,
    WORD,
    WHITESPACE,
    ERROR,

    // composite nodes
    ROOT,
    LIST,
    ATOM,
}
pub use SyntaxKind::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SLang;

impl patex::Language for SLang {
    type Kind = SyntaxKind;
}

pub type ParseText = patex::ParseText<SLang>;
pub type ParseBuilder = patex::ParseBuilder<SLang>;
pub type SyntaxNode = patex::SyntaxNode<SLang>;
pub type SyntaxToken = patex::SyntaxToken<SLang>;
pub type SyntaxElement = patex::SyntaxElement<SLang>;

pub struct Parse {
    tree: ParseText,
}

impl Parse {
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.tree.clone())
    }
}

pub fn parse(text: &str) -> Parse {
    let mut tokens = lex(text);
    tokens.reverse();
    let mut p = Parser {
        tokens,
        builder: ParseText::builder(),
    };

    let mut depth = 0;
    p.enter(ROOT);
    while !p.eof() {
        match p.cur() {
            L_PAREN => {
                p.enter(LIST);
                p.bump();
                depth += 1;
            }
            R_PAREN => {
                assert!(depth > 0);
                p.bump();
                p.leave();
                depth -= 1;
            }
            WORD => {
                p.enter(ATOM);
                p.bump();
                p.leave();
            }
            _ => {
                p.bump();
            }
        }
    }
    // close unmatched braces
    while depth > 0 {
        p.leave();
        depth -= 1;
    }
    p.eat_all(WHITESPACE);
    p.leave();

    Parse {
        tree: p.builder.finish(),
    }
}

struct Parser<'a> {
    /// input tokens, including whitespace,
    /// in *reverse* order.
    tokens: Vec<(SyntaxKind, &'a str)>,
    /// the in-progress tree.
    builder: ParseBuilder,
}

impl<'a> Parser<'a> {
    fn new(mut tokens: Vec<(SyntaxKind, &'a str)>) -> Self {
        tokens.reverse();
        Self {
            tokens,
            builder: ParseText::builder(),
        }
    }

    fn enter(&mut self, kind: SyntaxKind) {
        self.builder.enter(kind);
    }

    fn leave(&mut self) {
        self.builder.leave();
    }

    #[track_caller]
    fn bump(&mut self) {
        let (kind, text) = self.tokens.pop().unwrap();
        self.builder.token(kind, text);
    }

    fn eat_all(&mut self, kind: SyntaxKind) {
        while self.eat(kind) {}
    }

    fn eat(&mut self, kind: SyntaxKind) -> bool {
        if self.cur() == kind {
            self.bump();
            true
        } else {
            false
        }
    }

    fn eof(&self) -> bool {
        self.tokens.is_empty()
    }

    fn cur(&self) -> SyntaxKind {
        self.tokens.last().map_or(ERROR, |it| it.0)
    }
}

/// Split the input string into a flat list of tokens
/// (such as L_PAREN, WORD, and WHITESPACE)
fn lex(text: &str) -> Vec<(SyntaxKind, &str)> {
    struct Lexer<'a> {
        text: &'a str,
        pos: usize,
        tokens: Vec<(SyntaxKind, &'a str)>,
    }

    impl<'a> Lexer<'a> {
        fn new(text: &'a str) -> Lexer<'a> {
            Lexer {
                text,
                pos: 0,
                tokens: Vec::new(),
            }
        }

        fn push(&mut self, kind: SyntaxKind, idx: usize) {
            self.tokens.push((kind, &self.text[self.pos..idx]));
            self.pos = idx;
        }
    }

    fn class_of(ch: char) -> SyntaxKind {
        match ch {
            '(' => L_PAREN,
            ')' => R_PAREN,
            _ if ch.is_whitespace() => WHITESPACE,
            _ if ch.is_alphabetic() => WORD,
            _ => ERROR,
        }
    }

    let mut chars = text.char_indices().peekable();
    let mut acc = Lexer::new(text);

    while let Some((idx, ch)) = chars.next() {
        let cls = class_of(ch);
        let mut end = idx + ch.len_utf8();
        if !matches!(cls, L_PAREN | R_PAREN) {
            while let Some((idx, ch)) = chars.peek()
                && class_of(*ch) == cls
            {
                end = *idx + ch.len_utf8();
                chars.next();
            }
        }
        acc.push(cls, end);
    }
    debug_assert!(acc.pos == text.len());

    acc.tokens
}
