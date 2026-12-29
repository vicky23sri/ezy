//! Finds unknown names and number/text mix-ups before any code is written.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::error::{Error, Pos};

#[derive(Clone, Copy, PartialEq)]
enum Scalar {
    Number,
    Text,
    /// An index into `Names::shapes`.
    Record(usize),
}

#[derive(Clone, Copy, PartialEq)]
enum Type {
    One(Scalar),
    List(Scalar),
    /// `[]`, which fits any list.
    Empty,
}

const NUMBER: Type = Type::One(Scalar::Number);
const TEXT: Type = Type::One(Scalar::Text);

#[derive(Default)]
struct Names {
    types: HashMap<String, Type>,
    computed: HashSet<String>,
    posts: HashSet<String>,
    /// Each different set of record fields, sorted by name.
    shapes: RefCell<Vec<Vec<Field>>>,
}

impl Names {
    fn record(&self, mut fields: Vec<Field>) -> Scalar {
        fields.sort_by(|a, b| a.name.cmp(&b.name));
        let mut shapes = self.shapes.borrow_mut();
        let index = shapes.iter().position(|s| *s == fields).unwrap_or_else(|| {
            shapes.push(fields);
            shapes.len() - 1
        });
        Scalar::Record(index)
    }
}

/// The kind of every state, which the code generator needs.
#[derive(Default)]
pub struct Kinds {
    pub numbers: HashSet<String>,
    pub lists: HashSet<String>,
    /// What each `saved` value must look like when it is read back:
    /// whether it is a list, and what it (or each item) holds.
    pub saved: HashMap<String, (bool, Item)>,
}

fn declare(state: &State, names: &mut Names, kinds: &mut Kinds) -> Result<(), Error> {
    // A starting value may use only what is declared above it.
    let kind = match type_of(&state.value, names)? {
        // An empty starting list holds text, unless `as` says otherwise.
        Type::Empty => Type::List(match &state.of {
            None | Some(Item::Text) => Scalar::Text,
            Some(Item::Number) => Scalar::Number,
            Some(Item::Record(fields)) => names.record(fields.clone()),
        }),
        kind => kind,
    };
    if state.computed {
        if !matches!(kind, Type::One(Scalar::Number | Scalar::Text)) {
            return Err(Error::new(state.pos, "`computed` gives a number or text"));
        }
        names.computed.insert(state.name.clone());
    }
    if state.saved {
        let (list, scalar) = match kind {
            Type::One(scalar) => (false, scalar),
            Type::List(scalar) => (true, scalar),
            Type::Empty => unreachable!("an empty list was given a kind above"),
        };
        let item = match scalar {
            Scalar::Number => Item::Number,
            Scalar::Text => Item::Text,
            Scalar::Record(shape) => Item::Record(names.shapes.borrow()[shape].clone()),
        };
        kinds.saved.insert(state.name.clone(), (list, item));
    }
    match kind {
        NUMBER => kinds.numbers.insert(state.name.clone()),
        Type::List(_) => kinds.lists.insert(state.name.clone()),
        _ => false,
    };
    if names.types.insert(state.name.clone(), kind).is_some() {
        return Err(Error::new(state.pos, format!("`{}` is declared twice", state.name)));
    }
    Ok(())
}

pub fn check(app: &App) -> Result<Kinds, Error> {
    let mut kinds = Kinds::default();
    let mut names = Names::default();
    for state in &app.states {
        declare(state, &mut names, &mut kinds)?;
    }
    for post in &app.posts {
        names.posts.insert(post.name.clone());
    }
    let mut animations = HashSet::new();
    for keyframes in &app.keyframes {
        if !animations.insert(keyframes.name.as_str()) {
            return Err(Error::new(keyframes.pos, format!("animation `{}` is declared twice", keyframes.name)));
        }
    }
    check_animations(&app.view, &animations, false)?;
    check_links(&app.view, &app.pages)?;
    let mut states: HashSet<String> = names.types.keys().cloned().collect();
    // Before the page, where a component's own names are not yet declared.
    let later = app.posts.iter().flat_map(|post| &post.then).chain(app.timers.iter().flat_map(|timer| &timer.actions));
    for action in later {
        check_action(action, &names, &states)?;
    }
    check_nodes(&app.view, &mut names, &mut states, &mut kinds)?;
    Ok(kinds)
}

/// A link such as `href="/about"` must lead to a page or a file.
fn check_links(nodes: &[Node], pages: &[String]) -> Result<(), Error> {
    for node in nodes {
        match node {
            Node::Element(element) => {
                if element.tag == "pages" {
                    return Err(Error::new(element.pos, "`<pages />` needs at least one `page`, and goes in `view`"));
                }
                for (name, value) in &element.attrs {
                    let internal = element.tag == "a" && name == "href" && value.starts_with('/') && !value.starts_with("//");
                    let file = value.rsplit('/').next().is_some_and(|last| last.contains('.'));
                    if internal && !pages.is_empty() && !file && !pages.iter().any(|page| path_matches(page, value)) {
                        return Err(Error::new(element.pos, format!("there is no `page \"{value}\"`")));
                    }
                }
                check_links(&element.children, pages)?;
            }
            Node::If(_, shown, hidden) => {
                check_links(shown, pages)?;
                check_links(hidden, pages)?;
            }
            Node::Each { body, .. } | Node::Component(_, body) => check_links(body, pages)?,
            Node::Text(_) | Node::Value(_) => {}
        }
    }
    Ok(())
}

/// `removable` is true inside `#if` and `#each`, the only places things leave from.
fn check_animations(nodes: &[Node], declared: &HashSet<&str>, removable: bool) -> Result<(), Error> {
    for node in nodes {
        match node {
            Node::Element(element) => {
                if let Some(leave) = element.leave.as_ref().filter(|_| !removable) {
                    return Err(Error::new(leave.pos, "`leave:` only works inside `{#if}` or `{#each}`"));
                }
                for step in element.animations.iter().flat_map(|a| &a.steps).chain(&element.leave) {
                    if let Kind::Custom(name) = &step.kind {
                        if !declared.contains(name.as_str()) {
                            let message = format!("unknown animation `{name}` (use fade, slide, scale, rotate, flip, or declare `animation {name}`)");
                            return Err(Error::new(step.pos, message));
                        }
                    }
                }
                check_animations(&element.children, declared, removable)?;
            }
            Node::If(_, shown, hidden) => {
                check_animations(shown, declared, true)?;
                check_animations(hidden, declared, true)?;
            }
            Node::Each { body, .. } => check_animations(body, declared, true)?,
            Node::Component(_, body) => check_animations(body, declared, removable)?,
            Node::Text(_) | Node::Value(_) => {}
        }
    }
    Ok(())
}

/// What `on:` accepts. `enter` is the Enter key; `hover` and `leave` are the pointer.
const EVENTS: &[&str] = &["click", "enter", "dblclick", "hover", "leave", "move", "input", "change", "focus", "blur", "submit"];

fn check_nodes(nodes: &[Node], names: &mut Names, states: &mut HashSet<String>, kinds: &mut Kinds) -> Result<(), Error> {
    for node in nodes {
        match node {
            Node::Text(_) => {}
            Node::Component(own, body) => {
                for state in own {
                    declare(state, names, kinds)?;
                    states.insert(state.name.clone());
                }
                check_nodes(body, names, states, kinds)?;
            }
            Node::Value(expr) => {
                let kind = type_of(expr, names)?;
                if let Type::One(Scalar::Record(_)) = kind {
                    let pos = match expr {
                        Expr::Name(_, pos) | Expr::Record(_, pos) => *pos,
                        _ => Pos { line: 1, col: 1, file: 0 },
                    };
                    return Err(Error::new(pos, "a record cannot be shown directly; pick a field, as in `user.name`"));
                }
                if !matches!(kind, Type::One(_)) {
                    let pos = match expr {
                        Expr::Name(_, pos) | Expr::List(_, pos) => *pos,
                        _ => Pos { line: 1, col: 1, file: 0 },
                    };
                    return Err(Error::new(pos, "a list cannot be shown directly; use `{#each list as item}`"));
                }
            }
            Node::Element(element) => {
                // Data here would be run as code.
                if element.tag.eq_ignore_ascii_case("script") && !element.children.iter().all(|c| matches!(c, Node::Text(_))) {
                    return Err(Error::new(element.pos, "a value cannot go inside `<script>`; use `js \"file.js\"` and `use:`"));
                }
                for (event, actions) in &element.events {
                    let Some(first) = actions.first() else { continue };
                    if !EVENTS.contains(&event.as_str()) {
                        let known = EVENTS.join("`, `on:");
                        return Err(Error::new(first.pos, format!("there is no `on:{event}`; use `on:{known}`")));
                    }
                    if event == "enter" && element.tag != "input" {
                        return Err(Error::new(first.pos, "`on:enter` works on `<input>` only"));
                    }
                    // Only inside `on:move`: where the pointer is on this element.
                    let moving = event == "move";
                    if moving {
                        let fields = ["x", "y"].map(|name| Field { name: name.into(), number: true });
                        let pointer = Type::One(names.record(fields.to_vec()));
                        if names.types.insert("pointer".into(), pointer).is_some() {
                            return Err(Error::new(first.pos, "`on:move` gives you `pointer`, so give your own `pointer` another name"));
                        }
                    }
                    for action in actions {
                        if moving && action.target.split('.').next() == Some("pointer") {
                            return Err(Error::new(action.pos, "`pointer` can only be read"));
                        }
                        check_action(action, names, states)?;
                    }
                    if moving {
                        names.types.remove("pointer");
                    }
                }
                for value in element.actions.iter().filter_map(|(_, value, _)| value.as_ref()) {
                    type_of(value, names)?;
                }
                for (_, value) in &element.classes {
                    type_of(value, names)?;
                }
                for (name, value) in &element.live {
                    if !matches!(type_of(value, names)?, Type::One(Scalar::Number | Scalar::Text)) {
                        return Err(Error::new(element.pos, format!("`{name}={{...}}` needs a number or text")));
                    }
                }
                if let Some((target, pos)) = &element.bind {
                    check_bind(element, target, *pos, names, states)?;
                }
                check_nodes(&element.children, names, states, kinds)?;
            }
            Node::If(condition, shown, hidden) => {
                type_of(condition, names)?;
                check_nodes(shown, names, states, kinds)?;
                check_nodes(hidden, names, states, kinds)?;
            }
            Node::Each { list, list_pos, item, item_pos, body } => {
                let Type::List(kind) = lookup(list, *list_pos, names)? else {
                    return Err(Error::new(*list_pos, format!("`{list}` is not a list")));
                };
                if names.types.insert(item.clone(), Type::One(kind)).is_some() {
                    return Err(Error::new(*item_pos, format!("`{item}` is already used; pick another name")));
                }
                check_nodes(body, names, states, kinds)?;
                names.types.remove(item);
            }
        }
    }
    Ok(())
}

fn check_bind(element: &Element, target: &str, pos: Pos, names: &Names, states: &HashSet<String>) -> Result<(), Error> {
    let fail = |message: String| Err(Error::new(pos, message));
    if !matches!(element.tag.as_str(), "input" | "textarea") {
        return fail(format!("`bind` works on `<input>` and `<textarea>`, not `<{}>`", element.tag));
    }
    let kind = match target.split_once('.') {
        Some((name, field)) => field_type(name, field, pos, names)?,
        None => {
            let kind = lookup(target, pos, names)?;
            if names.computed.contains(target) {
                return fail(format!("`{target}` is computed, so it cannot be bound"));
            }
            if !states.contains(target) {
                return fail(format!("`{target}` is a list item and cannot be changed"));
            }
            kind
        }
    };
    let input_type = element.attrs.iter().find(|(name, _)| name == "type").map(|(_, value)| value.as_str());
    if matches!(input_type, Some("checkbox" | "radio" | "file")) {
        return fail("`bind` does not work with checkbox, radio or file inputs yet".into());
    }
    match kind {
        Type::One(Scalar::Text) => Ok(()),
        Type::One(Scalar::Number) if element.tag == "input" && matches!(input_type, None | Some("number" | "range")) => Ok(()),
        Type::One(Scalar::Number) => fail("a number needs `<input>` of type number or range".into()),
        Type::One(Scalar::Record(_)) => fail(format!("`{target}` is a record; bind one of its fields, as in `bind={{{target}.name}}`")),
        _ => fail(format!("`{target}` is a list; bind a text or number instead")),
    }
}

fn check_action(action: &Action, names: &Names, states: &HashSet<String>) -> Result<(), Error> {
    if action.op == Assign::If {
        type_of(&action.value, names)?;
        return action.body.iter().try_for_each(|inner| check_action(inner, names, states));
    }
    if action.op == Assign::Send {
        if !names.posts.contains(&action.target) {
            let name = &action.target;
            return Err(Error::new(action.pos, format!("`send {name}` needs a line like `post {name} = \"api/{name}\"`")));
        }
        return match type_of(&action.value, names)? {
            Type::Empty => Err(Error::new(action.pos, "there is nothing to send")),
            _ => Ok(()),
        };
    }
    if let Some((name, field)) = action.target.split_once('.') {
        let field_type = field_type(name, field, action.pos, names)?;
        let value = type_of(&action.value, names)?;
        let message = match (action.op, field_type, value) {
            (Assign::Set, a, b) if a == b => return Ok(()),
            (Assign::Set, _, _) => "a field cannot change between number and text",
            (Assign::Add | Assign::Sub, a, b) if a == NUMBER && b == NUMBER => return Ok(()),
            (Assign::Add, a, Type::One(Scalar::Text | Scalar::Number)) if a == TEXT => return Ok(()),
            _ => "`+=` adds numbers or text, and `-=` works only on numbers",
        };
        return Err(Error::new(action.pos, message));
    }
    let target = lookup(&action.target, action.pos, names)?;
    if names.computed.contains(&action.target) {
        return Err(Error::new(action.pos, format!("`{}` is computed, so change what it is computed from", action.target)));
    }
    if !states.contains(&action.target) {
        return Err(Error::new(action.pos, format!("`{}` is a list item and cannot be changed", action.target)));
    }
    let value = type_of(&action.value, names)?;
    let message = match (action.op, target, value) {
        (Assign::Set, a, b) if a == b => return Ok(()),
        (Assign::Set, Type::List(_), Type::Empty) => return Ok(()),
        (Assign::Set, _, _) => "cannot change a state between number, text and list",
        // A record is removed by being the same one, which a new one never is.
        (Assign::Sub, Type::List(Scalar::Record(_)), _) if !matches!(action.value, Expr::Name(..)) => {
            "remove a record by its item name, as in `users -= user`"
        }
        (Assign::Add | Assign::Sub, Type::List(a), Type::One(b)) if a == b => return Ok(()),
        (Assign::Add | Assign::Sub, Type::List(_), _) => "this list holds a different kind of item",
        (Assign::Add, Type::One(Scalar::Number), Type::One(Scalar::Number)) => return Ok(()),
        (Assign::Add, Type::One(Scalar::Text), Type::One(Scalar::Text | Scalar::Number)) => return Ok(()),
        (Assign::Add, _, _) => "these cannot be added",
        (Assign::Emit, _, _) => "`emit` works only inside a component",
        (Assign::If | Assign::Send, _, _) => unreachable!("handled above"),
        (Assign::Sub, a, b) if a == NUMBER && b == NUMBER => return Ok(()),
        (Assign::Sub, _, _) => "`-=` works only on numbers and lists",
    };
    Err(Error::new(action.pos, message))
}

/// The kind of `name.field`, where `name` is a record state or a list item.
fn field_type(name: &str, field: &str, pos: Pos, names: &Names) -> Result<Type, Error> {
    let record = Expr::Name(name.to_string(), pos);
    type_of(&Expr::Field(Box::new(record), field.to_string(), pos), names)
}

fn lookup(name: &str, pos: Pos, names: &Names) -> Result<Type, Error> {
    names
        .types
        .get(name)
        .copied()
        .ok_or_else(|| match name.split_once('$') {
            Some((list, status @ ("loading" | "failed"))) => {
                Error::new(pos, format!("`{status}({list})` needs a `load` or `post` line, such as `load {list} = \"{list}.json\"`"))
            }
            _ => Error::new(pos, format!("unknown name `{name}` (declare it with `state {name} = ...`)")),
        })
}

fn type_of(expr: &Expr, names: &Names) -> Result<Type, Error> {
    match expr {
        Expr::Number(_) => Ok(NUMBER),
        Expr::Str(_) => Ok(TEXT),
        Expr::Name(name, pos) => lookup(name, *pos, names),
        Expr::Not(inner) => {
            type_of(inner, names)?;
            Ok(NUMBER)
        }
        Expr::Negate(inner, pos) => match type_of(inner, names)? {
            t if t == NUMBER => Ok(NUMBER),
            _ => Err(Error::new(*pos, "`-` works only on numbers")),
        },
        // Anything `#if` accepts can be joined.
        Expr::Binary(left, Op::And | Op::Or, right, _) => {
            type_of(left, names)?;
            type_of(right, names)?;
            Ok(NUMBER)
        }
        Expr::Binary(left, op, right, pos) => match (type_of(left, names)?, type_of(right, names)?, op) {
            (Type::One(Scalar::Record(_)), _, _) | (_, Type::One(Scalar::Record(_)), _) => {
                Err(Error::new(*pos, "use a field of the record, as in `user.name`"))
            }
            (Type::One(a), Type::One(b), Op::Eq | Op::Ne) if a == b => Ok(NUMBER),
            (_, _, Op::Eq | Op::Ne) => Err(Error::new(*pos, "`==` and `!=` compare two numbers or two texts")),
            (a, b, Op::Lt | Op::Gt | Op::Le | Op::Ge) if a != NUMBER || b != NUMBER => {
                Err(Error::new(*pos, "`<` and `>` compare numbers only"))
            }
            (Type::One(Scalar::Number), Type::One(Scalar::Number), _) => Ok(NUMBER),
            (Type::One(_), Type::One(_), Op::Add) => Ok(TEXT),
            _ => Err(Error::new(*pos, "these cannot be combined")),
        },
        Expr::Record(fields, pos) => {
            let mut shape = Vec::new();
            for (name, value) in fields {
                let number = match type_of(value, names)? {
                    Type::One(Scalar::Number) => true,
                    Type::One(Scalar::Text) => false,
                    _ => return Err(Error::new(*pos, "a field holds a number or text")),
                };
                shape.push(Field { name: name.clone(), number });
            }
            Ok(Type::One(names.record(shape)))
        }
        Expr::Field(record, field, pos) => {
            let Type::One(Scalar::Record(shape)) = type_of(record, names)? else {
                return Err(Error::new(*pos, format!("there is no field `{field}` here, because this is not a record")));
            };
            match names.shapes.borrow()[shape].iter().find(|f| f.name == *field) {
                Some(found) => Ok(if found.number { NUMBER } else { TEXT }),
                None => Err(Error::new(*pos, format!("this record has no field `{field}`"))),
            }
        }
        Expr::Sum(list, field, pos) => {
            let kind = type_of(list, names)?;
            let adds_up = match (kind, field) {
                (Type::List(Scalar::Number) | Type::Empty, None) => true,
                (Type::List(Scalar::Record(shape)), Some(field)) => {
                    match names.shapes.borrow()[shape].iter().find(|f| f.name == *field) {
                        Some(found) => found.number,
                        None => return Err(Error::new(*pos, format!("this record has no field `{field}`"))),
                    }
                }
                _ => false,
            };
            if !adds_up {
                return Err(Error::new(*pos, "`sum` adds numbers, as in `sum(scores)` or `sum(expenses.price)`"));
            }
            Ok(NUMBER)
        }
        Expr::Count(list, pos) => match type_of(list, names)? {
            Type::List(_) | Type::Empty => Ok(NUMBER),
            _ => Err(Error::new(*pos, "`count` counts a list, as in `count(tasks)`")),
        },
        Expr::Choose(condition, yes, no, pos) => {
            type_of(condition, names)?;
            match (type_of(yes, names)?, type_of(no, names)?) {
                (Type::One(a @ (Scalar::Number | Scalar::Text)), Type::One(b)) if a == b => Ok(Type::One(a)),
                _ => Err(Error::new(*pos, "both values after `if` must be numbers, or both text")),
            }
        }
        Expr::List(items, pos) => {
            let mut kind = None;
            for item in items {
                let Type::One(next) = type_of(item, names)? else {
                    return Err(Error::new(*pos, "a list cannot hold another list"));
                };
                if kind.replace(next).is_some_and(|k| k != next) {
                    return Err(Error::new(*pos, "a list cannot mix numbers and text"));
                }
            }
            Ok(kind.map_or(Type::Empty, Type::List))
        }
    }
}
