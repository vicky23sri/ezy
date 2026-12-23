use crate::error::Pos;

#[derive(Debug)]
pub struct App {
    pub keyframes: Vec<Keyframes>,
    pub states: Vec<State>,
    pub view: Vec<Node>,
}

#[derive(Debug)]
pub struct State {
    pub name: String,
    pub value: Expr,
    pub pos: Pos,
}

#[derive(Debug)]
pub enum Expr {
    Number(String),
    Str(String),
    Name(String, Pos),
    Binary(Box<Expr>, Op, Box<Expr>, Pos),
    Negate(Box<Expr>, Pos),
    List(Vec<Expr>, Pos),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
    Add,
    Sub,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Assign {
    Set,
    Add,
    Sub,
}

#[derive(Debug)]
pub struct Action {
    pub target: String,
    pub op: Assign,
    pub value: Expr,
    pub pos: Pos,
}

#[derive(Debug)]
pub enum Node {
    Element(Element),
    Text(String),
    Value(Expr),
    /// `{#if condition}`: shown while the condition is not 0.
    If(Expr, Pos, Vec<Node>),
    /// `{#each list as item}`.
    Each { list: String, list_pos: Pos, item: String, item_pos: Pos, body: Vec<Node> },
}

#[derive(Debug)]
pub struct Element {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub events: Vec<(String, Action)>,
    /// At most one per trigger.
    pub animations: Vec<Animation>,
    /// Played backwards before the element is removed.
    pub leave: Option<Step>,
    /// How the element glides when the page around it changes.
    pub glide: Option<Step>,
    /// Extra delay between one child's animation and the next, in milliseconds.
    pub stagger_ms: u32,
    pub children: Vec<Node>,
}

/// Your own `animation name { from "..." to "..." }`.
#[derive(Debug)]
pub struct Keyframes {
    pub name: String,
    pub frames: Vec<Frame>,
    pub pos: Pos,
}

#[derive(Debug)]
pub struct Frame {
    pub percent: u32,
    /// CSS property (in JavaScript spelling) and value.
    pub styles: Vec<(String, String)>,
}

#[derive(Debug)]
pub struct Animation {
    pub trigger: Trigger,
    /// Played one after another.
    pub steps: Vec<Step>,
}

#[derive(Debug)]
pub struct Step {
    pub kind: Kind,
    pub duration_ms: u32,
    pub delay_ms: u32,
    pub easing: String,
    pub pos: Pos,
}

#[derive(Debug, PartialEq)]
pub enum Kind {
    Fade,
    Slide,
    Scale,
    Rotate,
    Custom(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Trigger {
    Load,
    Hover,
    Click,
    Scroll,
}
