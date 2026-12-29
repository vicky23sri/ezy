//! Replaces each `<Component />` with a copy of its body, so the checker and
//! code generator only ever see plain tags. Names bound inside a component get
//! a `$number` suffix, which Framly source cannot write, so they never clash.

use std::collections::HashMap;
use std::rc::Rc;

use crate::ast::*;
use crate::error::{Error, Pos};

const MAX_COPIES: usize = 1000;
const MAX_DEPTH: usize = 50;

struct Expander<'a> {
    components: HashMap<&'a str, &'a Component>,
    copies: usize,
    /// Components being expanded, to catch one that contains itself.
    inside: Vec<&'a str>,
}

/// What names mean inside one copy of a component.
#[derive(Clone, Default)]
struct Scope {
    /// Props become what the parent passed; states and loop items are renamed.
    names: HashMap<String, Expr>,
    /// What the parent wants done for each `emit`.
    handlers: HashMap<String, Vec<Action>>,
    suffix: usize,
    /// What the parent put between the component's tags, for `<slot />`.
    content: Option<Rc<Content>>,
}

struct Content {
    nodes: Vec<Node>,
    /// The parent's names, which the content is written in.
    scope: Option<Scope>,
    /// How many components the parent was inside.
    depth: usize,
}

pub fn expand(app: App) -> Result<App, Error> {
    let mut components = HashMap::new();
    for component in &app.components {
        if components.insert(component.name.as_str(), component).is_some() {
            return Err(Error::new(component.pos, format!("component `{}` is declared twice", component.name)));
        }
    }
    let mut expander = Expander { components, copies: 0, inside: Vec::new() };
    let view = expander.nodes(&app.view, None)?;
    Ok(App { view, scripts: app.scripts, title: app.title, pages: app.pages, styles: app.styles, keyframes: app.keyframes, states: app.states, posts: app.posts, timers: app.timers, has_view: true, ..App::default() })
}

impl<'a> Expander<'a> {
    /// `scope` is `None` in the main `view`, where names stay as written.
    fn nodes(&mut self, nodes: &[Node], scope: Option<&Scope>) -> Result<Vec<Node>, Error> {
        let mut out = Vec::new();
        for node in nodes {
            match node {
                Node::Element(element) if element.tag == "slot" => out.extend(self.slot(element, scope)?),
                _ => out.push(self.node(node, scope)?),
            }
        }
        Ok(out)
    }

    /// Expanded afresh for each `<slot />`, so every copy gets its own state.
    fn slot(&mut self, element: &Element, scope: Option<&Scope>) -> Result<Vec<Node>, Error> {
        let Some(scope) = scope else {
            return Err(Error::new(element.pos, "`<slot />` works only inside a component"));
        };
        let plain = element.attrs.is_empty()
            && element.events.is_empty()
            && element.bind.is_none()
            && element.classes.is_empty()
            && element.actions.is_empty()
            && element.live.is_empty()
            && element.children.is_empty()
            && element.animations.is_empty()
            && element.leave.is_none()
            && element.glide.is_none()
            && element.tilt.is_none()
            && element.drag.is_none()
            && element.stagger_ms == 0;
        if !plain {
            return Err(Error::new(element.pos, "write it as just `<slot />`"));
        }
        let Some(content) = scope.content.clone() else { return Ok(Vec::new()) };
        // The content belongs to the parent, so `<Card><Card /></Card>` is not a loop.
        let own = self.inside.split_off(content.depth);
        let nodes = self.nodes(&content.nodes, content.scope.as_ref());
        self.inside.extend(own);
        nodes
    }

    fn node(&mut self, node: &Node, scope: Option<&Scope>) -> Result<Node, Error> {
        Ok(match node {
            Node::Text(text) => Node::Text(text.clone()),
            Node::Value(value) => Node::Value(expr(value, scope)?),
            Node::If(condition, shown, hidden) => {
                Node::If(expr(condition, scope)?, self.nodes(shown, scope)?, self.nodes(hidden, scope)?)
            }
            Node::Each { list, list_pos, item, item_pos, body } => {
                let (mut list, mut item, mut inner) = (list.clone(), item.clone(), scope.cloned());
                if let Some(scope) = &mut inner {
                    list = match scope.names.get(&list) {
                        Some(Expr::Name(name, _)) => name.clone(),
                        Some(_) => return Err(Error::new(*list_pos, format!("`#each` needs a list, so pass a list state as `{list}`"))),
                        None => return Err(unknown(&list, *list_pos)),
                    };
                    let renamed = format!("{item}${}", scope.suffix);
                    scope.names.insert(item, Expr::Name(renamed.clone(), *item_pos));
                    item = renamed;
                }
                let body = self.nodes(body, inner.as_ref())?;
                Node::Each { list, list_pos: *list_pos, item, item_pos: *item_pos, body }
            }
            Node::Element(element) if is_component(&element.tag) => self.component(element, scope)?,
            Node::Element(element) => {
                let mut events = Vec::new();
                for (event, list) in &element.events {
                    // `pointer` is given by `on:move`, inside a component too.
                    let mut inner = scope.cloned();
                    if let (Some(inner), "move") = (&mut inner, event.as_str()) {
                        inner.names.entry("pointer".into()).or_insert_with(|| Expr::Name("pointer".into(), element.pos));
                    }
                    events.push((event.clone(), actions(list, inner.as_ref())?));
                }
                let bind = match &element.bind {
                    Some((name, pos)) => Some((writable(name, *pos, scope)?, *pos)),
                    None => None,
                };
                let mut classes = Vec::new();
                for (name, value) in &element.classes {
                    classes.push((name.clone(), expr(value, scope)?));
                }
                let mut uses = Vec::new();
                for (name, value, pos) in &element.actions {
                    let value = match value {
                        Some(value) => Some(expr(value, scope)?),
                        None => None,
                    };
                    uses.push((name.clone(), value, *pos));
                }
                let mut live = Vec::new();
                for (name, value) in &element.live {
                    live.push((name.clone(), expr(value, scope)?));
                }
                Node::Element(Element {
                    live,
                    actions: uses,
                    classes,
                    tag: element.tag.clone(),
                    attrs: element.attrs.clone(),
                    args: Vec::new(),
                    events,
                    bind,
                    animations: element.animations.clone(),
                    leave: element.leave.clone(),
                    glide: element.glide.clone(),
                    tilt: element.tilt,
                    drag: element.drag,
                    stagger_ms: element.stagger_ms,
                    children: self.nodes(&element.children, scope)?,
                    pos: element.pos,
                })
            }
            // Only this pass makes these.
            Node::Component(..) => unreachable!("components are expanded once"),
        })
    }

    fn component(&mut self, element: &Element, parent: Option<&Scope>) -> Result<Node, Error> {
        let pos = element.pos;
        let tag = element.tag.as_str();
        let Some(component) = self.components.get(tag).copied() else {
            return Err(Error::new(pos, format!("there is no `component {tag}`")));
        };
        if self.inside.contains(&component.name.as_str()) {
            return Err(Error::new(pos, format!("`{tag}` cannot contain itself")));
        }
        self.copies += 1;
        if self.copies > MAX_COPIES || self.inside.len() >= MAX_DEPTH {
            return Err(Error::new(pos, "too many components"));
        }
        let mut scope = Scope { suffix: self.copies, ..Scope::default() };
        // Spaces alone between the tags are not content.
        if !element.children.iter().all(|n| matches!(n, Node::Text(text) if text.trim().is_empty())) {
            if !has_slot(&component.view) {
                return Err(Error::new(pos, format!("`{tag}` has no `<slot />`, so it cannot have content")));
            }
            scope.content = Some(Rc::new(Content {
                nodes: element.children.clone(),
                scope: parent.cloned(),
                depth: self.inside.len(),
            }));
        }
        for (name, value) in &element.args {
            if !component.props.contains(name) {
                return Err(Error::new(pos, format!("`{tag}` has no input called `{name}`")));
            }
            if scope.names.insert(name.clone(), expr(value, parent)?).is_some() {
                return Err(Error::new(pos, format!("`{name}` is passed twice")));
            }
        }
        if let Some(missing) = component.props.iter().find(|p| !scope.names.contains_key(*p)) {
            return Err(Error::new(pos, format!("`<{tag}>` is missing `{missing}`")));
        }
        for (event, list) in &element.events {
            scope.handlers.insert(event.clone(), actions(list, parent)?);
        }

        let mut states = Vec::new();
        for state in &component.states {
            let value = expr(&state.value, Some(&scope))?;
            let renamed = format!("{}${}", state.name, scope.suffix);
            if scope.names.insert(state.name.clone(), Expr::Name(renamed.clone(), state.pos)).is_some() {
                return Err(Error::new(state.pos, format!("`{}` is declared twice", state.name)));
            }
            states.push(State { computed: false, saved: false, load: None, of: state.of.clone(), name: renamed, value, pos: state.pos });
        }

        self.inside.push(component.name.as_str());
        let body = self.nodes(&component.view, Some(&scope));
        self.inside.pop();
        Ok(Node::Component(states, body?))
    }
}

fn has_slot(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Element(element) => element.tag == "slot" || has_slot(&element.children),
        Node::If(_, shown, hidden) => has_slot(shown) || has_slot(hidden),
        Node::Each { body, .. } => has_slot(body),
        Node::Component(..) | Node::Text(_) | Node::Value(_) => false,
    })
}

pub fn is_component(tag: &str) -> bool {
    tag.starts_with(|c: char| c.is_uppercase())
}

fn unknown(name: &str, pos: Pos) -> Error {
    Error::new(pos, format!("unknown name `{name}` (a component sees only its inputs and its own state)"))
}

fn expr(value: &Expr, scope: Option<&Scope>) -> Result<Expr, Error> {
    let Some(inside) = scope else { return Ok(value.clone()) };
    Ok(match value {
        Expr::Number(_) | Expr::Str(_) => value.clone(),
        Expr::Name(name, pos) => inside.names.get(name).cloned().ok_or_else(|| unknown(name, *pos))?,
        Expr::Negate(inner, pos) => Expr::Negate(Box::new(expr(inner, scope)?), *pos),
        Expr::Not(inner) => Expr::Not(Box::new(expr(inner, scope)?)),
        Expr::Binary(left, op, right, pos) => {
            Expr::Binary(Box::new(expr(left, scope)?), *op, Box::new(expr(right, scope)?), *pos)
        }
        Expr::List(items, pos) => Expr::List(items.iter().map(|i| expr(i, scope)).collect::<Result<_, _>>()?, *pos),
        Expr::Record(fields, pos) => {
            let fields = fields.iter().map(|(n, v)| Ok((n.clone(), expr(v, scope)?))).collect::<Result<_, Error>>()?;
            Expr::Record(fields, *pos)
        }
        Expr::Sum(list, field, pos) => Expr::Sum(Box::new(expr(list, scope)?), field.clone(), *pos),
        Expr::Count(list, pos) => Expr::Count(Box::new(expr(list, scope)?), *pos),
        Expr::Choose(condition, yes, no, pos) => Expr::Choose(
            Box::new(expr(condition, scope)?),
            Box::new(expr(yes, scope)?),
            Box::new(expr(no, scope)?),
            *pos,
        ),
        Expr::Field(record, name, pos) => Expr::Field(Box::new(expr(record, scope)?), name.clone(), *pos),
    })
}

/// The name of the state that a change or `bind` writes to.
fn writable(name: &str, pos: Pos, scope: Option<&Scope>) -> Result<String, Error> {
    let Some(scope) = scope else { return Ok(name.to_string()) };
    let (name, field) = name.split_at(name.find('.').unwrap_or(name.len()));
    match scope.names.get(name) {
        Some(Expr::Name(renamed, _)) if *renamed == format!("{name}${}", scope.suffix) => Ok(format!("{renamed}{field}")),
        Some(_) => Err(Error::new(pos, format!("`{name}` is an input, so it cannot be changed here; use `emit`"))),
        None => Err(unknown(name, pos)),
    }
}

fn actions(list: &[Action], scope: Option<&Scope>) -> Result<Vec<Action>, Error> {
    let mut out = Vec::new();
    for action in list {
        if action.op == Assign::Emit {
            let Some(scope) = scope else {
                return Err(Error::new(action.pos, "`emit` works only inside a component"));
            };
            // Already written in the parent's names. Nothing happens if it did not ask.
            out.extend(scope.handlers.get(&action.target).into_iter().flatten().cloned());
        } else {
            let target = match action.op {
                Assign::If => String::new(),
                // The name of a `post`, which every component can use.
                Assign::Send => action.target.clone(),
                _ => writable(&action.target, action.pos, scope)?,
            };
            out.push(Action {
                target,
                body: actions(&action.body, scope)?,
                op: action.op,
                value: expr(&action.value, scope)?,
                pos: action.pos,
            });
        }
    }
    Ok(out)
}
