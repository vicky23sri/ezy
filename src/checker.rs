//! Finds unknown names and number/text mix-ups before any code is written.

use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::error::{Error, Pos};

#[derive(Clone, Copy, PartialEq)]
enum Scalar {
    Number,
    Text,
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

type Names = HashMap<String, Type>;

pub fn check(app: &App) -> Result<(), Error> {
    let mut names = Names::new();
    for state in &app.states {
        // A starting value may use only the states above it.
        let kind = match type_of(&state.value, &names)? {
            // An empty starting list holds text.
            Type::Empty => Type::List(Scalar::Text),
            kind => kind,
        };
        if names.insert(state.name.clone(), kind).is_some() {
            return Err(Error::new(state.pos, format!("`{}` is declared twice", state.name)));
        }
    }
    let mut animations = HashSet::new();
    for keyframes in &app.keyframes {
        if !animations.insert(keyframes.name.as_str()) {
            return Err(Error::new(keyframes.pos, format!("animation `{}` is declared twice", keyframes.name)));
        }
    }
    check_animations(&app.view, &animations, false)?;
    let states: HashSet<String> = names.keys().cloned().collect();
    check_nodes(&app.view, &mut names, &states)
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
                            let message = format!("unknown animation `{name}` (use fade, slide, scale, rotate, or declare `animation {name}`)");
                            return Err(Error::new(step.pos, message));
                        }
                    }
                }
                check_animations(&element.children, declared, removable)?;
            }
            Node::If(_, _, body) | Node::Each { body, .. } => check_animations(body, declared, true)?,
            Node::Text(_) | Node::Value(_) => {}
        }
    }
    Ok(())
}

fn check_nodes(nodes: &[Node], names: &mut Names, states: &HashSet<String>) -> Result<(), Error> {
    for node in nodes {
        match node {
            Node::Text(_) => {}
            Node::Value(expr) => {
                if !matches!(type_of(expr, names)?, Type::One(_)) {
                    let pos = match expr {
                        Expr::Name(_, pos) | Expr::List(_, pos) => *pos,
                        _ => Pos { line: 1, col: 1 },
                    };
                    return Err(Error::new(pos, "a list cannot be shown directly; use `{#each list as item}`"));
                }
            }
            Node::Element(element) => {
                for (event, action) in &element.events {
                    if event != "click" {
                        return Err(Error::new(action.pos, format!("only `on:click` works for now, not `on:{event}`")));
                    }
                    check_action(action, names, states)?;
                }
                check_nodes(&element.children, names, states)?;
            }
            Node::If(condition, pos, body) => {
                if type_of(condition, names)? != NUMBER {
                    return Err(Error::new(*pos, "`#if` needs a number: 0 hides, anything else shows"));
                }
                check_nodes(body, names, states)?;
            }
            Node::Each { list, list_pos, item, item_pos, body } => {
                let Type::List(kind) = lookup(list, *list_pos, names)? else {
                    return Err(Error::new(*list_pos, format!("`{list}` is not a list")));
                };
                if names.insert(item.clone(), Type::One(kind)).is_some() {
                    return Err(Error::new(*item_pos, format!("`{item}` is already used; pick another name")));
                }
                check_nodes(body, names, states)?;
                names.remove(item);
            }
        }
    }
    Ok(())
}

fn check_action(action: &Action, names: &Names, states: &HashSet<String>) -> Result<(), Error> {
    let target = lookup(&action.target, action.pos, names)?;
    if !states.contains(&action.target) {
        return Err(Error::new(action.pos, format!("`{}` is a list item and cannot be changed", action.target)));
    }
    let value = type_of(&action.value, names)?;
    let message = match (action.op, target, value) {
        (Assign::Set, a, b) if a == b => return Ok(()),
        (Assign::Set, Type::List(_), Type::Empty) => return Ok(()),
        (Assign::Set, _, _) => "cannot change a state between number, text and list",
        (Assign::Add | Assign::Sub, Type::List(a), Type::One(b)) if a == b => return Ok(()),
        (Assign::Add | Assign::Sub, Type::List(_), _) => "this list holds a different kind of item",
        (Assign::Add, Type::One(Scalar::Number), Type::One(Scalar::Number)) => return Ok(()),
        (Assign::Add, Type::One(Scalar::Text), Type::One(_)) => return Ok(()),
        (Assign::Add, _, _) => "these cannot be added",
        (Assign::Sub, a, b) if a == NUMBER && b == NUMBER => return Ok(()),
        (Assign::Sub, _, _) => "`-=` works only on numbers and lists",
    };
    Err(Error::new(action.pos, message))
}

fn lookup(name: &str, pos: Pos, names: &Names) -> Result<Type, Error> {
    names
        .get(name)
        .copied()
        .ok_or_else(|| Error::new(pos, format!("unknown name `{name}` (declare it with `state {name} = ...`)")))
}

fn type_of(expr: &Expr, names: &Names) -> Result<Type, Error> {
    match expr {
        Expr::Number(_) => Ok(NUMBER),
        Expr::Str(_) => Ok(TEXT),
        Expr::Name(name, pos) => lookup(name, *pos, names),
        Expr::Negate(inner, pos) => match type_of(inner, names)? {
            t if t == NUMBER => Ok(NUMBER),
            _ => Err(Error::new(*pos, "`-` works only on numbers")),
        },
        Expr::Binary(left, op, right, pos) => match (type_of(left, names)?, type_of(right, names)?, op) {
            (Type::One(Scalar::Number), Type::One(Scalar::Number), _) => Ok(NUMBER),
            (Type::One(_), Type::One(_), Op::Add) => Ok(TEXT),
            _ => Err(Error::new(*pos, "these cannot be combined")),
        },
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
