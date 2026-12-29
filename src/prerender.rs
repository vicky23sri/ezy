//! Writes the first screen as HTML, from the starting values, so that it can be
//! read and seen before any JavaScript runs. The script then replaces it.

use std::collections::HashMap;

use crate::ast::*;

#[derive(Clone)]
enum Value {
    Number(f64),
    Text(String),
    List(Vec<Value>),
    Record(Vec<(String, Value)>),
}

/// What goes into `index.html`.
pub struct Prerendered {
    pub title: Option<String>,
    pub styles: String,
    pub body: String,
    pub pages: bool,
}

/// Longer pages are left for the script to draw.
const LIMIT: usize = 1_000_000;

pub fn render(app: &App) -> Prerendered {
    let mut values = HashMap::new();
    for state in &app.states {
        let value = eval(&state.value, &values);
        values.insert(state.name.clone(), value);
    }
    let mut body = String::new();
    nodes(&app.view, app, &mut values, &mut body);
    if body.len() > LIMIT {
        body.clear();
    }
    Prerendered { title: app.title.clone(), styles: app.styles.clone(), body, pages: !app.pages.is_empty() }
}

fn nodes(list: &[Node], app: &App, values: &mut HashMap<String, Value>, out: &mut String) {
    for node in list {
        if out.len() > LIMIT {
            return;
        }
        match node {
            Node::Text(text) => escape(text, out),
            Node::Value(value) => escape(&text(&eval(value, values)), out),
            Node::Component(states, body) => {
                for state in states {
                    let value = eval(&state.value, values);
                    values.insert(state.name.clone(), value);
                }
                nodes(body, app, values, out);
            }
            Node::If(condition, shown, hidden) => {
                let side = if truthy(&eval(condition, values)) { shown } else { hidden };
                nodes(side, app, values, out);
            }
            Node::Each { list, item, body, .. } => {
                let Some(Value::List(items)) = values.get(list).cloned() else { continue };
                for value in items {
                    values.insert(item.clone(), value);
                    nodes(body, app, values, out);
                }
            }
            Node::Element(element) => tag(element, app, values, out),
        }
    }
}

fn tag(element: &Element, app: &App, values: &mut HashMap<String, Value>, out: &mut String) {
    out.push('<');
    *out += &element.tag;
    let mut attrs: Vec<(String, String)> = element.attrs.clone();
    for (name, value) in &element.live {
        let value = eval(value, values);
        let lower = name.to_ascii_lowercase();
        if ["autofocus", "autoplay", "checked", "controls", "disabled", "hidden", "loop", "multiple", "muted", "open", "playsinline", "readonly", "required", "selected", "allowfullscreen", "formnovalidate", "inert", "novalidate", "reversed"].contains(&lower.as_str()) {
            if truthy(&value) {
                attrs.push((name.clone(), String::new()));
            }
            continue;
        }
        let value = text(&value);
        // The same rule as in the script: an address that would run code is left out.
        let bare: String = value.chars().filter(|c| *c > ' ').collect::<String>().to_ascii_lowercase();
        let address = ["action", "data", "formaction", "href", "poster", "src", "xlink:href"].contains(&lower.as_str());
        if !(address && ["javascript:", "vbscript:", "data:"].iter().any(|s| bare.starts_with(s))) {
            attrs.push((name.clone(), value));
        }
    }
    let classes: Vec<&str> = element.classes.iter().filter(|(_, v)| truthy(&eval(v, values))).map(|(n, _)| n.as_str()).collect();
    if !classes.is_empty() {
        match attrs.iter_mut().find(|(name, _)| name == "class") {
            Some((_, value)) => *value = format!("{value} {}", classes.join(" ")),
            None => attrs.push(("class".into(), classes.join(" "))),
        }
    }
    for (name, value) in &mut attrs {
        if element.tag == "a" && name == "href" && app.pages.iter().any(|page| path_matches(page, value)) {
            *value = format!("#{value}");
        }
    }
    if let Some((target, _)) = &element.bind {
        let value = match target.split_once('.') {
            Some((name, field)) => values.get(name).and_then(|record| field_of(record, field)),
            None => values.get(target).cloned(),
        };
        if element.tag == "input" {
            attrs.push(("value".into(), value.as_ref().map(text).unwrap_or_default()));
        }
    }
    // Hidden until the script animates it in, so it does not flash first.
    if element.animations.iter().any(|a| a.trigger == Trigger::Load) {
        attrs.push(("data-framly-wait".into(), String::new()));
    }
    for (name, value) in &attrs {
        out.push(' ');
        *out += name;
        *out += "=\"";
        escape(value, out);
        out.push('"');
    }
    out.push('>');
    if crate::lexer::VOID_TAGS.contains(&element.tag.as_str()) {
        return;
    }
    if element.tag == "textarea" {
        if let Some((target, _)) = &element.bind {
            let value = match target.split_once('.') {
                Some((name, field)) => values.get(name).and_then(|record| field_of(record, field)),
                None => values.get(target).cloned(),
            };
            escape(&value.as_ref().map(text).unwrap_or_default(), out);
        }
    }
    if element.tag != "script" {
        nodes(&element.children, app, values, out);
    }
    *out += "</";
    *out += &element.tag;
    out.push('>');
}

pub fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => *out += "&amp;",
            '<' => *out += "&lt;",
            '>' => *out += "&gt;",
            '"' => *out += "&quot;",
            c => out.push(c),
        }
    }
}

fn field_of(record: &Value, field: &str) -> Option<Value> {
    let Value::Record(fields) = record else { return None };
    fields.iter().find(|(name, _)| name == field).map(|(_, value)| value.clone())
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Number(n) => *n != 0.0,
        Value::Text(t) => !t.trim().is_empty(),
        Value::List(items) => !items.is_empty(),
        Value::Record(_) => true,
    }
}

fn text(value: &Value) -> String {
    match value {
        // The script shows -0 as 0.
        Value::Number(n) if *n == 0.0 => "0".into(),
        // As the script names them.
        Value::Number(n) if n.is_infinite() => if *n > 0.0 { "Infinity" } else { "-Infinity" }.into(),
        Value::Number(n) => n.to_string(),
        Value::Text(t) => t.clone(),
        Value::List(_) | Value::Record(_) => String::new(),
    }
}

fn number(value: &Value) -> f64 {
    match value {
        Value::Number(n) => *n,
        _ => 0.0,
    }
}

fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a == b,
        (Value::Text(a), Value::Text(b)) => a == b,
        _ => false,
    }
}

fn eval(expr: &Expr, values: &HashMap<String, Value>) -> Value {
    let flag = |yes: bool| Value::Number(if yes { 1.0 } else { 0.0 });
    match expr {
        Expr::Number(n) => Value::Number(n.parse().unwrap_or_default()),
        Expr::Str(s) => Value::Text(s.clone()),
        Expr::Name(name, _) => values.get(name).cloned().unwrap_or(Value::Text(String::new())),
        Expr::Negate(inner, _) => Value::Number(-number(&eval(inner, values))),
        Expr::Not(inner) => flag(!truthy(&eval(inner, values))),
        Expr::Binary(left, op, right, _) => {
            let (a, b) = (eval(left, values), eval(right, values));
            match op {
                Op::And => flag(truthy(&a) && truthy(&b)),
                Op::Or => flag(truthy(&a) || truthy(&b)),
                Op::Add => match (&a, &b) {
                    (Value::Number(a), Value::Number(b)) => Value::Number(a + b),
                    _ => Value::Text(text(&a) + &text(&b)),
                },
                Op::Sub => Value::Number(number(&a) - number(&b)),
                Op::Mul => Value::Number(number(&a) * number(&b)),
                Op::Div => Value::Number(number(&a) / number(&b)),
                Op::Rem => Value::Number(number(&a) % number(&b)),
                Op::Eq => flag(same(&a, &b)),
                Op::Ne => flag(!same(&a, &b)),
                Op::Lt => flag(number(&a) < number(&b)),
                Op::Gt => flag(number(&a) > number(&b)),
                Op::Le => flag(number(&a) <= number(&b)),
                Op::Ge => flag(number(&a) >= number(&b)),
            }
        }
        Expr::List(items, _) => Value::List(items.iter().map(|i| eval(i, values)).collect()),
        Expr::Record(fields, _) => Value::Record(fields.iter().map(|(n, v)| (n.clone(), eval(v, values))).collect()),
        Expr::Field(record, field, _) => field_of(&eval(record, values), field).unwrap_or(Value::Text(String::new())),
        Expr::Count(list, _) => match eval(list, values) {
            Value::List(items) => Value::Number(items.len() as f64),
            _ => Value::Number(0.0),
        },
        Expr::Choose(condition, yes, no, _) => eval(if truthy(&eval(condition, values)) { yes } else { no }, values),
        Expr::Sum(list, field, _) => {
            let Value::List(items) = eval(list, values) else { return Value::Number(0.0) };
            let total: f64 = items
                .iter()
                .map(|item| match field {
                    Some(field) => field_of(item, field).map_or(0.0, |v| number(&v)),
                    None => number(item),
                })
                .sum();
            // Rounded as the script rounds, so that 0.1 and 0.2 add up to 0.3.
            Value::Number(format!("{total:.14e}").parse().unwrap_or(total))
        }
    }
}
