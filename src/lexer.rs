//! Splits source text into tokens. What a character means depends on where
//! it is (code, inside a tag, or between tags), so the lexer keeps a stack of modes.

use crate::error::{Error, Pos};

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
    Colon,
    Percent,
    Comma,
    LBracket,
    RBracket,
    /// `{#`, the start of a block.
    BlockOpen,
    /// `{/`, the end of a block.
    BlockClose,
    LBrace,
    RBrace,
    Lt,
    LtSlash,
    Gt,
    SlashGt,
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
    let mut lexer = Lexer {
        chars: source.chars().collect(),
        at: 0,
        pos: Pos { line: 1, col: 1 },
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
                '=' => Token::Assign,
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
                '%' => Token::Percent,
                ',' => Token::Comma,
                '[' => Token::LBracket,
                ']' => Token::RBracket,
                '{' if mode == Mode::Tag && self.after_animate() => {
                    let raw = self.take_while(|c| c != '}');
                    if self.bump().is_none() {
                        return Err(Error::new(pos, "this `{` is never closed"));
                    }
                    Token::Raw(raw)
                }
                '{' => {
                    // `view {` opens markup; any other `{` opens code.
                    let is_view = self.modes.len() == 1
                        && matches!(self.tokens.last(), Some((Token::Ident(s), _)) if s == "view");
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
                    self.modes.push(Mode::Children);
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
