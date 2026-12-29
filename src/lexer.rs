//! Splits source text into tokens. What a character means depends on where
//! it is (code, inside a tag, or between tags), so the lexer keeps a stack of modes.

use crate::error::{Error, Pos};

/// Tags that are never closed.
pub const VOID_TAGS: &[&str] = &["br", "hr", "img", "input", "meta", "link"];

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Ident(String),
    Number(String),
    Str(String),
    /// Text between tags.
    Text(String),
    /// The inside of `animate:name={...}`.
    Raw(String),
    Assign,
    PlusAssign,
    MinusAssign,
    Plus,
    Minus,
    Star,
    Slash,
    Colon,
    Dot,
    Percent,
    Comma,
    LParen,
    RParen,
    LBracket,
    RBracket,
    /// `{#`, the start of a block.
    BlockOpen,
    /// `{/`, the end of a block.
    BlockClose,
    /// `{:`, the middle of a block.
    BlockElse,
    LBrace,
    RBrace,
    Lt,
    LtSlash,
    Gt,
    SlashGt,
    EqEq,
    NotEq,
    Le,
    Ge,
    Eof,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Code,
    Tag,
    CloseTag,
    Children,
}

struct Lexer {
    chars: Vec<char>,
    at: usize,
    pos: Pos,
    modes: Vec<Mode>,
    tokens: Vec<(Token, Pos)>,
}

pub fn lex(source: &str) -> Result<Vec<(Token, Pos)>, Error> {
    lex_file(source, 0)
}

/// `file` is stamped on every position, to name the file in errors.
pub fn lex_file(source: &str, file: usize) -> Result<Vec<(Token, Pos)>, Error> {
    let mut lexer = Lexer {
        chars: source.chars().collect(),
        at: 0,
        pos: Pos { line: 1, col: 1, file },
        modes: vec![Mode::Code],
        tokens: Vec::new(),
    };
    while lexer.at < lexer.chars.len() {
        if lexer.mode() == Mode::Children {
            lexer.children()?;
        } else {
            lexer.code()?;
        }
    }
    lexer.tokens.push((Token::Eof, lexer.pos));
    Ok(lexer.tokens)
}

impl Lexer {
    fn mode(&self) -> Mode {
        *self.modes.last().unwrap_or(&Mode::Code)
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek(0)?;
        self.at += 1;
        if c == '\n' {
            self.pos.line += 1;
            self.pos.col = 1;
        } else {
            self.pos.col += 1;
        }
        Some(c)
    }

    fn push(&mut self, token: Token, pos: Pos) {
        self.tokens.push((token, pos));
    }

    fn take_while(&mut self, keep: impl Fn(char) -> bool) -> String {
        let mut out = String::new();
        while self.peek(0).is_some_and(&keep) {
            out.extend(self.bump());
        }
        out
    }

    /// Whether the tag being read is one that is never closed.
    fn in_void_tag(&self) -> bool {
        let start = self.tokens.iter().rposition(|(token, _)| *token == Token::Lt);
        matches!(start.and_then(|i| self.tokens.get(i + 1)), Some((Token::Ident(tag), _)) if VOID_TAGS.contains(&tag.as_str()))
    }

    /// True right after `animate : name =`.
    fn after_animate(&self) -> bool {
        let n = self.tokens.len();
        n >= 4
            && matches!(&self.tokens[n - 4].0, Token::Ident(s) if s == "animate" || s == "leave")
            && self.tokens[n - 3].0 == Token::Colon
            && self.tokens[n - 1].0 == Token::Assign
    }

    fn children(&mut self) -> Result<(), Error> {
        let pos = self.pos;
        match self.peek(0) {
            Some('<') => {
                self.bump();
                if self.peek(0) == Some('/') {
                    self.bump();
                    self.modes.pop();
                    self.modes.push(Mode::CloseTag);
                    self.push(Token::LtSlash, pos);
                } else {
                    self.modes.push(Mode::Tag);
                    self.push(Token::Lt, pos);
                }
            }
            Some('{') => {
                self.bump();
                let token = match self.peek(0) {
                    Some('#') => Token::BlockOpen,
                    Some('/') => Token::BlockClose,
                    Some(':') => Token::BlockElse,
                    _ => Token::LBrace,
                };
                if token != Token::LBrace {
                    self.bump();
                }
                self.modes.push(Mode::Code);
                self.push(token, pos);
            }
            Some('}') => {
                self.bump();
                self.modes.pop();
                self.push(Token::RBrace, pos);
            }
            _ => {
                let text = self.take_while(|c| !matches!(c, '<' | '{' | '}'));
                self.push(Token::Text(text), pos);
            }
        }
        Ok(())
    }

    fn code(&mut self) -> Result<(), Error> {
        let pos = self.pos;
        let mode = self.mode();
        let Some(c) = self.peek(0) else { return Ok(()) };

        if c.is_whitespace() {
            self.bump();
        } else if c == '/' && self.peek(1) == Some('/') {
            self.take_while(|c| c != '\n');
        } else if c.is_alphabetic() || c == '_' {
            let in_tag = matches!(mode, Mode::Tag | Mode::CloseTag);
            let word = self.take_while(|c| c.is_alphanumeric() || c == '_' || (in_tag && c == '-'));
            self.push(Token::Ident(word), pos);
        } else if c.is_ascii_digit() {
            let mut number = self.take_while(|c| c.is_ascii_digit());
            if self.peek(0) == Some('.') && self.peek(1).is_some_and(|c| c.is_ascii_digit()) {
                number.extend(self.bump());
                number.push_str(&self.take_while(|c| c.is_ascii_digit()));
            }
            self.push(Token::Number(number), pos);
        } else if c == '"' {
            let text = self.string(pos)?;
            self.push(Token::Str(text), pos);
        } else {
            self.bump();
            let next = self.peek(0);
            let token = match c {
                '=' if next == Some('=') => {
                    self.bump();
                    Token::EqEq
                }
                '=' => Token::Assign,
                '!' if next == Some('=') => {
                    self.bump();
                    Token::NotEq
                }
                '<' | '>' if mode == Mode::Code && next == Some('=') => {
                    self.bump();
                    if c == '<' { Token::Le } else { Token::Ge }
                }
                '<' if mode == Mode::Code => Token::Lt,
                '>' if mode == Mode::Code => Token::Gt,
                '+' if next == Some('=') => {
                    self.bump();
                    Token::PlusAssign
                }
                '+' => Token::Plus,
                '-' if next == Some('=') => {
                    self.bump();
                    Token::MinusAssign
                }
                '-' => Token::Minus,
                ':' => Token::Colon,
                '.' => Token::Dot,
                '%' => Token::Percent,
                '*' => Token::Star,
                '/' if next != Some('>') => Token::Slash,
                ',' => Token::Comma,
                '(' => Token::LParen,
                ')' => Token::RParen,
                '[' => Token::LBracket,
                ']' => Token::RBracket,
                '{' if mode == Mode::Tag && self.after_animate() => {
                    let raw = self.take_while(|c| c != '}');
                    if self.bump().is_none() {
                        return Err(Error::new(pos, "this `{` is never closed"));
                    }
                    Token::Raw(raw)
                }
                // `style {` holds CSS, which is kept exactly as written.
                '{' if self.modes.len() == 1 && matches!(self.tokens.last(), Some((Token::Ident(s), _)) if s == "style") => {
                    Token::Raw(self.css(pos)?)
                }
                '{' => {
                    // `view {` and `page "/" {` open markup; any other `{` opens code.
                    let is_view = mode == Mode::Code
                        && match self.tokens.as_slice() {
                            [.., (Token::Ident(word), _), (Token::Str(_), _)] => word == "page" && self.modes.len() == 1,
                            [.., (Token::Ident(word), _)] => word == "view",
                            _ => false,
                        };
                    self.modes.push(if is_view { Mode::Children } else { Mode::Code });
                    Token::LBrace
                }
                '}' if mode == Mode::Code && self.modes.len() > 1 => {
                    self.modes.pop();
                    Token::RBrace
                }
                '/' if mode == Mode::Tag && next == Some('>') => {
                    self.bump();
                    self.modes.pop();
                    Token::SlashGt
                }
                '>' if mode == Mode::Tag => {
                    self.modes.pop();
                    // A tag such as `<br>` has no inside, so the text around it continues.
                    if !self.in_void_tag() {
                        self.modes.push(Mode::Children);
                    }
                    Token::Gt
                }
                '>' if mode == Mode::CloseTag => {
                    self.modes.pop();
                    Token::Gt
                }
                other => return Err(Error::new(pos, format!("unexpected character `{other}`"))),
            };
            self.push(token, pos);
        }
        Ok(())
    }

    /// Reads up to the `}` that matches, skipping braces in quotes and comments.
    fn css(&mut self, start: Pos) -> Result<String, Error> {
        let mut out = String::new();
        let mut depth = 0usize;
        let mut quote = None;
        // Where the text of an open comment starts, just after its `/*`.
        let mut comment = None;
        while let Some(c) = self.bump() {
            if let Some(body) = comment {
                // `/*/` is not a whole comment: the closing `*` must come after the opening one.
                if c == '/' && out.len() > body && out.ends_with('*') {
                    comment = None;
                }
            } else if let Some(q) = quote {
                if c == '\\' {
                    out.push(c);
                    out.extend(self.bump());
                    continue;
                }
                if c == q {
                    quote = None;
                }
            } else if c == '"' || c == '\'' {
                quote = Some(c);
            } else if c == '*' && out.ends_with('/') {
                comment = Some(out.len() + 1);
            } else if c == '{' {
                depth += 1;
            } else if c == '}' {
                if depth == 0 {
                    return Ok(out);
                }
                depth -= 1;
            }
            out.push(c);
        }
        Err(Error::new(start, "`style {` is never closed"))
    }

    fn string(&mut self, start: Pos) -> Result<String, Error> {
        self.bump();
        let mut out = String::new();
        loop {
            match self.bump() {
                Some('"') => return Ok(out),
                Some('\\') => match self.bump() {
                    Some('n') => out.push('\n'),
                    Some(c @ ('"' | '\\')) => out.push(c),
                    _ => return Err(Error::new(start, "unknown escape in this text")),
                },
                Some(c) if c != '\n' => out.push(c),
                _ => return Err(Error::new(start, "this text is missing its closing quote")),
            }
        }
    }
}
