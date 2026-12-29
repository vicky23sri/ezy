use crate::error::Pos;

#[derive(Debug, Default)]
pub struct App {
    /// `title "..."`: the name on the browser tab.
    pub title: Option<String>,
    /// The addresses of the `page`s. Their content is already part of `view`.
    pub pages: Vec<String>,
    /// `js "file.js"` lines: your own JavaScript, kept in `public/`.
    pub scripts: Vec<(String, Pos)>,
    /// `use "path"` lines.
    pub uses: Vec<(String, Pos)>,
    pub has_view: bool,
    pub components: Vec<Component>,
    /// Plain CSS from `style { ... }`.
    pub styles: String,
    pub keyframes: Vec<Keyframes>,
    pub states: Vec<State>,
    pub view: Vec<Node>,
    /// `post name = "url"` lines: where `send` sends to.
    pub posts: Vec<Post>,
    /// `every 1s: ...` and `after 3s: ...`.
    pub timers: Vec<Timer>,
}

#[derive(Debug, Clone)]
pub struct Post {
    pub name: String,
    pub url: String,
    /// Changes made once the server has accepted it.
    pub then: Vec<Action>,
    pub pos: Pos,
}

#[derive(Debug, Clone)]
pub struct Timer {
    /// `every`, rather than once `after`.
    pub repeats: bool,
    pub ms: u32,
    pub actions: Vec<Action>,
}

/// The names in an address such as `/users/:id`.
pub fn params(pattern: &str) -> impl Iterator<Item = &str> {
    pattern.split('/').filter_map(|part| part.strip_prefix(':'))
}

/// Whether the address of a link leads to the page declared as `pattern`.
pub fn path_matches(pattern: &str, path: &str) -> bool {
    let (mut wanted, mut given) = (pattern.split('/'), path.split('/'));
    loop {
        match (wanted.next(), given.next()) {
            (None, None) => return true,
            (Some(a), Some(b)) if a.starts_with(':') && !b.is_empty() && !b.starts_with(':') => {}
            (Some(a), Some(b)) if a == b && !a.starts_with(':') => {}
            _ => return false,
        }
    }
}

/// The state that holds the current address. Nothing you write can have a `$`.
pub const ROUTE: &str = "route$";

#[derive(Debug, Clone)]
pub struct State {
    /// `computed`: worked out from other values, and never changed by hand.
    pub computed: bool,
    /// `saved` instead of `state`: the browser remembers it.
    pub saved: bool,
    /// The address, for `load name = "url"`.
    pub load: Option<String>,
    /// What `as ...` says an empty list will hold.
    pub of: Option<Item>,
    pub name: String,
    pub value: Expr,
    pub pos: Pos,
}

#[derive(Debug, Clone)]
pub enum Expr {
    Number(String),
    Str(String),
    Name(String, Pos),
    Binary(Box<Expr>, Op, Box<Expr>, Pos),
    Negate(Box<Expr>, Pos),
    /// `not ready`: 1 if the value does not count as true.
    Not(Box<Expr>),
    List(Vec<Expr>, Pos),
    /// `{name: "Ann", age: 30}`
    Record(Vec<(String, Expr)>, Pos),
    /// `user.name`
    Field(Box<Expr>, String, Pos),
    /// `sum(scores)`, or `sum(expenses.price)` with the field to add up.
    Sum(Box<Expr>, Option<String>, Pos),
    /// `count(tasks)`: how many items a list has.
    Count(Box<Expr>, Pos),
    /// `if paid: "Paid" else "Unpaid"`: the condition, then one of two values.
    Choose(Box<Expr>, Box<Expr>, Box<Expr>, Pos),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    /// The remainder.
    Rem,
    /// Comparisons give 1 for true and 0 for false.
    Eq,
    Ne,
    Lt,
    Gt,
    Le,
    Ge,
    /// `and` and `or` give 1 or 0 too, counting values as `#if` does.
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Assign {
    Set,
    Add,
    Sub,
    /// `emit name`: ask the parent; `target` holds the name.
    Emit,
    /// `send name value`; `target` holds the name of the `post`.
    Send,
    /// `if condition:` in an event; `value` is the condition and `body` what it guards.
    If,
}

#[derive(Debug, Clone)]
pub struct Action {
    pub target: String,
    pub op: Assign,
    pub value: Expr,
    /// Only for `Assign::If`.
    pub body: Vec<Action>,
    pub pos: Pos,
}

#[derive(Debug, Clone)]
pub enum Node {
    /// One copy of a component: its own states, then its body.
    Component(Vec<State>, Vec<Node>),
    Element(Element),
    Text(String),
    Value(Expr),
    /// `{#if condition}`, with the nodes after `{:else}` last.
    /// Zero, blank text and an empty list count as false.
    If(Expr, Vec<Node>, Vec<Node>),
    /// `{#each list as item}`.
    Each { list: String, list_pos: Pos, item: String, item_pos: Pos, body: Vec<Node> },
}

#[derive(Debug, Clone)]
pub struct Element {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    /// `name={value}` on a `<Component />`.
    pub args: Vec<(String, Expr)>,
    pub pos: Pos,
    /// Each event runs its changes in order.
    pub events: Vec<(String, Vec<Action>)>,
    /// `bind={name}`: the state that an input box shows and changes.
    pub bind: Option<(String, Pos)>,
    /// `class:name={value}`: the class is on while the value counts as true.
    pub classes: Vec<(String, Expr)>,
    /// `name={value}`: an attribute that follows the value.
    pub live: Vec<(String, Expr)>,
    /// `use:name={value}`: your JavaScript function that is given this element.
    pub actions: Vec<(String, Option<Expr>, Pos)>,
    /// At most one per trigger.
    pub animations: Vec<Animation>,
    /// Played backwards before the element is removed.
    pub leave: Option<Step>,
    /// `animate:drag`: the pointer can move it; `true` if it then returns.
    pub drag: Option<bool>,
    /// `animate:tilt`: the most it leans toward the pointer, in degrees.
    pub tilt: Option<u32>,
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

#[derive(Debug, Clone)]
pub struct Animation {
    pub trigger: Trigger,
    /// Played one after another.
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone)]
pub struct Step {
    pub kind: Kind,
    pub duration_ms: u32,
    pub delay_ms: u32,
    pub easing: String,
    pub pos: Pos,
}

#[derive(Debug, PartialEq, Clone)]
pub enum Kind {
    Fade,
    Slide,
    Scale,
    Rotate,
    /// A turn around the upright axis, seen in 3D.
    Flip,
    Custom(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Trigger {
    Load,
    Hover,
    Click,
    Scroll,
}

#[derive(Debug)]
pub struct Component {
    pub name: String,
    pub props: Vec<String>,
    pub states: Vec<State>,
    pub view: Vec<Node>,
    pub pos: Pos,
}

impl App {
    /// The first `use:` when there is no `js` line for it to call into.
    pub fn actions_without_js(&self) -> Option<(&str, Pos)> {
        fn find(nodes: &[Node]) -> Option<(&str, Pos)> {
            nodes.iter().find_map(|node| match node {
                Node::Element(element) => {
                    element.actions.first().map(|(name, _, pos)| (name.as_str(), *pos)).or_else(|| find(&element.children))
                }
                Node::If(_, shown, hidden) => find(shown).or_else(|| find(hidden)),
                Node::Each { body, .. } | Node::Component(_, body) => find(body),
                Node::Text(_) | Node::Value(_) => None,
            })
        }
        match self.scripts.is_empty() {
            true => find(&self.view).or_else(|| self.components.iter().find_map(|c| find(&c.view))),
            false => None,
        }
    }

    /// Adds what another file declares. Later styles win, as in CSS.
    pub fn append(&mut self, other: App) {
        self.has_view |= other.has_view;
        self.components.extend(other.components);
        self.styles += &other.styles;
        self.keyframes.extend(other.keyframes);
        self.states.extend(other.states);
        self.view.extend(other.view);
        self.title = other.title.or(self.title.take());
        self.pages.extend(other.pages);
        self.scripts.extend(other.scripts);
        self.posts.extend(other.posts);
        self.timers.extend(other.timers);
    }
}

#[derive(Debug, Clone)]
pub enum Item {
    Text,
    Number,
    Record(Vec<Field>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    /// Otherwise it holds text.
    pub number: bool,
}
