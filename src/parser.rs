//! Turns tokens into a syntax tree.

use crate::ast::*;
use crate::error::{Error, Pos};
use crate::expand::is_component;
use crate::lexer::{Token, VOID_TAGS};

struct Parser {
    tokens: Vec<(Token, Pos)>,
    at: usize,
    depth: usize,
}

pub fn parse(tokens: Vec<(Token, Pos)>) -> Result<App, Error> {
    Parser { tokens, at: 0, depth: 0 }.app()
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.at].0
    }

    fn pos(&self) -> Pos {
        self.tokens[self.at].1
    }

    /// Returns the current token and moves on, but never past `Eof`.
    fn next(&mut self) -> Token {
        let token = self.peek().clone();
        if self.at + 1 < self.tokens.len() {
            self.at += 1;
        }
        token
    }

    fn expect(&mut self, want: Token, what: &str) -> Result<(), Error> {
        let pos = self.pos();
        if self.next() == want {
            Ok(())
        } else {
            Err(Error::new(pos, format!("expected {what}")))
        }
    }

    fn ident(&mut self, what: &str) -> Result<String, Error> {
        let pos = self.pos();
        match self.next() {
            Token::Ident(name) => Ok(name),
            _ => Err(Error::new(pos, format!("expected {what}"))),
        }
    }

    fn app(&mut self) -> Result<App, Error> {
        let mut states = Vec::new();
        let mut view = None;
        let mut keyframes = Vec::new();
        let mut styles = String::new();
        let mut components = Vec::new();
        let mut uses = Vec::new();
        let mut posts = Vec::new();
        let mut timers = Vec::new();
        let mut title = None;
        let mut scripts: Vec<(String, Pos)> = Vec::new();
        let mut pages: Vec<(String, Pos, Vec<Node>)> = Vec::new();
        while *self.peek() != Token::Eof {
            let pos = self.pos();
            match self.ident("`state` or `view`")?.as_str() {
                "state" => states.push(self.state()?),
                "saved" => states.push(State { saved: true, ..self.state()? }),
                "computed" => states.push(self.computed()?),
                "post" => {
                    let post = self.post()?;
                    unused(&states, &post.name, post.pos)?;
                    for status in ["loading", "failed"] {
                        let name = status_name(&post.name, status);
                        let value = Expr::Number("0".into());
                        states.push(State { computed: false, saved: false, load: None, of: None, name, value, pos: post.pos });
                    }
                    posts.push(post);
                }
                word @ ("every" | "after") => timers.push(self.timer(word == "every")?),
                "load" => {
                    let list = self.load()?;
                    unused(&states, &list.name, list.pos)?;
                    // Whether it is still on its way, and whether it did not arrive.
                    for (status, start) in [("loading", "1"), ("failed", "0")] {
                        states.push(State {
                            computed: false,
                            saved: false,
                            load: None,
                            of: None,
                            name: status_name(&list.name, status),
                            value: Expr::Number(start.into()),
                            pos: list.pos,
                        });
                    }
                    states.push(list);
                }
                "component" => components.push(self.component()?),
                "use" => {
                    let pos = self.pos();
                    let Token::Str(path) = self.next() else {
                        return Err(Error::new(pos, "write it as `use \"file.framly\"`"));
                    };
                    uses.push((path, pos));
                }
                "js" => {
                    let at = self.pos();
                    let Token::Str(path) = self.next() else {
                        return Err(Error::new(at, "write it as `js \"effects.js\"`"));
                    };
                    let plain = |c: char| c.is_ascii_alphanumeric() || "-_./".contains(c);
                    let inside = !path.starts_with('/') && !path.split('/').any(|part| part.is_empty() || part.starts_with('.'));
                    if !path.ends_with(".js") || path == "app.js" || !inside || !path.chars().all(plain) {
                        return Err(Error::new(at, "`js` takes the name of a `.js` file in the `public` folder, other than `app.js`"));
                    }
                    if !scripts.iter().any(|(other, _)| *other == path) {
                        scripts.push((path, at));
                    }
                }
                "view" => {
                    if view.is_some() {
                        return Err(Error::new(pos, "there can be only one `view`"));
                    }
                    self.expect(Token::LBrace, "`{` after `view`")?;
                    view = Some(self.nodes()?);
                    self.expect(Token::RBrace, "`}` to close `view`")?;
                }
                "page" => {
                    let at = self.pos();
                    let Token::Str(path) = self.next() else {
                        return Err(Error::new(at, "write it as `page \"/about\" { ... }`"));
                    };
                    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c);
                    let part = |p: &str| match p.strip_prefix(':') {
                        // It becomes a name in your code.
                        Some(name) => name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(|c| plain(c) && c != '-'),
                        None => p.chars().all(plain),
                    };
                    if !path.starts_with('/') || path.starts_with("//") || !path.split('/').all(part) {
                        return Err(Error::new(at, "an address starts with `/` and uses a-z, 0-9, `-` and `_`, as in `/users/:id`"));
                    }
                    let mut names: Vec<&str> = params(&path).collect();
                    names.sort();
                    if names.windows(2).any(|pair| pair[0] == pair[1]) {
                        return Err(Error::new(at, "each `:name` in an address must be different"));
                    }
                    // `/users/:id` and `/users/:name` are the same address.
                    let shape = |p: &str| p.split('/').map(|s| if s.starts_with(':') { ":" } else { s }).collect::<Vec<_>>().join("/");
                    if pages.iter().any(|(other, ..)| shape(other) == shape(&path)) {
                        return Err(Error::new(at, format!("there are two pages at `{path}`")));
                    }
                    self.expect(Token::LBrace, "`{` after the address")?;
                    let nodes = self.nodes()?;
                    self.expect(Token::RBrace, "`}` to close `page`")?;
                    pages.push((path, pos, nodes));
                }
                "title" => {
                    let at = self.pos();
                    let Token::Str(text) = self.next() else {
                        return Err(Error::new(at, "write it as `title \"My app\"`"));
                    };
                    if title.replace(text).is_some() {
                        return Err(Error::new(pos, "there can be only one `title`"));
                    }
                }
                "animation" => keyframes.push(self.keyframes()?),
                "style" => {
                    let pos = self.pos();
                    let Token::Raw(css) = self.next() else {
                        return Err(Error::new(pos, "expected `{` after `style`"));
                    };
                    styles += &css;
                }
                other => {
                    return Err(Error::new(pos, format!("expected `use`, `load`, `post`, `every`, `after`, `computed`, `state`, `saved`, `style`, `animation`, `component`, `page`, `js` or `view`, found `{other}`")));
                }
            }
        }
        let has_view = view.is_some() || !pages.is_empty();
        let paths = add_pages(&mut view, pages, &mut states)?;
        let view = view.unwrap_or_default();
        Ok(App { scripts, title, pages: paths, uses, has_view, components, styles, keyframes, states, view, posts, timers })
    }

    /// What follows the word `state`.
    fn state(&mut self) -> Result<State, Error> {
        let pos = self.pos();
        let name = self.ident("a name after `state`")?;
        self.expect(Token::Assign, "`=` and a starting value")?;
        let value = self.expr()?;
        let of = self.item_type()?;
        if of.is_some() && !matches!(&value, Expr::List(items, _) if items.is_empty()) {
            return Err(Error::new(pos, "`as` describes an empty list, as in `state users = [] as {name}`"));
        }
        Ok(State { computed: false, saved: false, load: None, of, name, value, pos })
    }

    /// An optional `as numbers` or `as {name, age: number}`.
    fn item_type(&mut self) -> Result<Option<Item>, Error> {
        if !matches!(self.peek(), Token::Ident(word) if word == "as") {
            return Ok(None);
        }
        self.next();
        let pos = self.pos();
        match self.next() {
            Token::Ident(word) if word == "numbers" => Ok(Some(Item::Number)),
            Token::LBrace => {
                let mut fields: Vec<Field> = Vec::new();
                while *self.peek() != Token::RBrace {
                    let pos = self.pos();
                    let name = self.ident("a field name")?;
                    let mut number = false;
                    if *self.peek() == Token::Colon {
                        self.next();
                        number = match self.ident("`text` or `number`")?.as_str() {
                            "text" => false,
                            "number" => true,
                            _ => return Err(Error::new(pos, "a field is `text` or `number`")),
                        };
                    }
                    if fields.iter().any(|f| f.name == name) {
                        return Err(Error::new(pos, format!("`{name}` is listed twice")));
                    }
                    fields.push(Field { name, number });
                    if *self.peek() != Token::RBrace {
                        self.expect(Token::Comma, "`,` or `}`")?;
                    }
                }
                self.next();
                if fields.is_empty() {
                    return Err(Error::new(pos, "a record needs at least one field"));
                }
                Ok(Some(Item::Record(fields)))
            }
            _ => Err(Error::new(pos, "write `as numbers` or `as {name, age: number}`")),
        }
    }

    /// What follows the word `post`: `save = "api/tasks" then draft = ""`.
    fn post(&mut self) -> Result<Post, Error> {
        let pos = self.pos();
        let name = self.ident("a name after `post`")?;
        self.expect(Token::Assign, "`=` and an address in quotes")?;
        let at = self.pos();
        let Token::Str(url) = self.next() else {
            return Err(Error::new(at, "expected an address in quotes, like \"api/tasks\""));
        };
        let then = match self.peek() {
            Token::Ident(word) if word == "then" => {
                self.next();
                self.actions(0)?
            }
            _ => Vec::new(),
        };
        Ok(Post { name, url, then, pos })
    }

    /// What follows `every` or `after`: `1s: seconds += 1`.
    fn timer(&mut self, repeats: bool) -> Result<Timer, Error> {
        let at = self.pos();
        let wrong = || Error::new(at, "write a time such as `1s` or `500ms`, from 10ms to 600s");
        let Token::Number(number) = self.next() else { return Err(wrong()) };
        let unit = self.ident("`s` or `ms` after the number")?;
        let ms = time_ms(&format!("{number}{unit}")).filter(|ms| *ms >= 10).ok_or_else(wrong)?;
        self.expect(Token::Colon, "`:` after the time, as in `every 1s: seconds += 1`")?;
        Ok(Timer { repeats, ms, actions: self.actions(0)? })
    }

    /// What follows the word `computed`: `total = price * count`.
    fn computed(&mut self) -> Result<State, Error> {
        let pos = self.pos();
        let name = self.ident("a name after `computed`")?;
        self.expect(Token::Assign, "`=` and how to work it out")?;
        let value = self.expr()?;
        Ok(State { computed: true, saved: false, load: None, of: None, name, value, pos })
    }

    /// What follows the word `load`: a list that starts empty and is fetched.
    fn load(&mut self) -> Result<State, Error> {
        let pos = self.pos();
        let name = self.ident("a name after `load`")?;
        self.expect(Token::Assign, "`=` and an address in quotes")?;
        let at = self.pos();
        let Token::Str(url) = self.next() else {
            return Err(Error::new(at, "expected an address in quotes, like \"users.json\""));
        };
        let of = self.item_type()?;
        Ok(State { computed: false, saved: false, load: Some(url), of, name, value: Expr::List(Vec::new(), pos), pos })
    }

    /// What follows the word `component`.
    fn component(&mut self) -> Result<Component, Error> {
        let pos = self.pos();
        let name = self.ident("a name after `component`")?;
        if !is_component(&name) {
            return Err(Error::new(pos, format!("a component name starts with a capital letter, unlike `{name}`")));
        }
        let mut props = Vec::new();
        if *self.peek() == Token::LParen {
            self.next();
            while *self.peek() != Token::RParen {
                let pos = self.pos();
                let prop = self.ident("an input name or `)`")?;
                if props.contains(&prop) {
                    return Err(Error::new(pos, format!("`{prop}` is listed twice")));
                }
                props.push(prop);
                if *self.peek() != Token::RParen {
                    self.expect(Token::Comma, "`,` or `)`")?;
                }
            }
            self.next();
        }
        self.expect(Token::LBrace, "`{` after the component name")?;
        let mut states = Vec::new();
        let mut view = None;
        while *self.peek() != Token::RBrace {
            let pos = self.pos();
            match self.ident("`state`, `view` or `}`")?.as_str() {
                "state" => states.push(self.state()?),
                "saved" => return Err(Error::new(pos, "`saved` works only at the top of the app, not inside a component")),
                "view" if view.is_none() => {
                    self.expect(Token::LBrace, "`{` after `view`")?;
                    view = Some(self.nodes()?);
                    self.expect(Token::RBrace, "`}` to close `view`")?;
                }
                _ => return Err(Error::new(pos, "a component holds `state` lines and one `view`")),
            }
        }
        self.next();
        let view = view.ok_or_else(|| Error::new(pos, format!("`{name}` has no `view {{ ... }}`")))?;
        Ok(Component { name, props, states, view, pos })
    }

    fn nodes(&mut self) -> Result<Vec<Node>, Error> {
        let mut nodes = Vec::new();
        loop {
            match self.peek() {
                Token::Lt => nodes.push(Node::Element(self.element()?)),
                Token::LBrace => {
                    self.next();
                    let value = self.expr()?;
                    self.expect(Token::RBrace, "`}` after the value")?;
                    nodes.push(Node::Value(value));
                }
                Token::Text(text) => {
                    let text = clean_text(text);
                    self.next();
                    if !text.is_empty() {
                        nodes.push(Node::Text(text));
                    }
                }
                Token::BlockOpen => nodes.push(self.block()?),
                _ => return Ok(nodes),
            }
        }
    }

    fn block(&mut self) -> Result<Node, Error> {
        let start = self.pos();
        self.next();
        let kind = self.ident("`if` or `each` after `{#`")?;
        self.depth += 1;
        if self.depth > 100 {
            return Err(Error::new(start, "blocks are nested too deeply"));
        }
        let node = match kind.as_str() {
            "if" => {
                let condition = self.expr()?;
                self.expect(Token::RBrace, "`}` after the condition")?;
                self.branches(condition)?
            }
            "each" => {
                let list_pos = self.pos();
                let list = self.ident("a list name after `#each`")?;
                if self.ident("`as` after the list name")? != "as" {
                    return Err(Error::new(list_pos, "write it as `{#each list as item}`"));
                }
                let item_pos = self.pos();
                let item = self.ident("a name for each item")?;
                self.expect(Token::RBrace, "`}` after the item name")?;
                Node::Each { list, list_pos, item, item_pos, body: self.nodes()? }
            }
            other => return Err(Error::new(start, format!("unknown block `#{other}` (use `#if` or `#each`)"))),
        };
        if *self.peek() == Token::BlockElse {
            return Err(Error::new(self.pos(), "a block can have one `{:else}`, and only `#if` has it"));
        }
        if *self.peek() != Token::BlockClose {
            return Err(Error::new(start, format!("`{{#{kind}}}` is never closed")));
        }
        self.next();
        let pos = self.pos();
        if self.ident("a block name after `{/`")? != kind {
            return Err(Error::new(pos, format!("expected `{{/{kind}}}`")));
        }
        self.expect(Token::RBrace, "`}`")?;
        self.depth -= 1;
        Ok(node)
    }

    /// The rest of an `#if`, after its condition. `{:else if x}` is an `#if` inside the `else`.
    fn branches(&mut self, condition: Expr) -> Result<Node, Error> {
        let shown = self.nodes()?;
        let mut hidden = Vec::new();
        if *self.peek() == Token::BlockElse {
            self.next();
            let pos = self.pos();
            if self.ident("`else` after `{:`")? != "else" {
                return Err(Error::new(pos, "expected `{:else}` or `{:else if ...}`"));
            }
            if matches!(self.peek(), Token::Ident(word) if word == "if") {
                self.next();
                let next = self.expr()?;
                self.expect(Token::RBrace, "`}` after the condition")?;
                self.depth += 1;
                if self.depth > 100 {
                    return Err(Error::new(pos, "too many `else if` in a row"));
                }
                hidden = vec![self.branches(next)?];
                self.depth -= 1;
            } else {
                self.expect(Token::RBrace, "`}` after `else`")?;
                hidden = self.nodes()?;
            }
        }
        Ok(Node::If(condition, shown, hidden))
    }

    fn element(&mut self) -> Result<Element, Error> {
        let start = self.pos();
        self.expect(Token::Lt, "`<`")?;
        let tag = self.ident("a tag name after `<`")?;
        self.depth += 1;
        if self.depth > 100 {
            return Err(Error::new(start, "tags are nested too deeply"));
        }
        let mut element = Element {
            tag,
            attrs: Vec::new(),
            events: Vec::new(),
            actions: Vec::new(),
            live: Vec::new(),
            bind: None,
            classes: Vec::new(),
            args: Vec::new(),
            pos: start,
            animations: Vec::new(),
            leave: None,
            glide: None,
            tilt: None,
            drag: None,
            stagger_ms: 0,
            children: Vec::new(),
        };

        loop {
            let pos = self.pos();
            match self.next() {
                Token::Gt => break,
                Token::SlashGt => {
                    self.depth -= 1;
                    return Ok(element);
                }
                Token::Ident(name) if *self.peek() == Token::Colon => {
                    self.next();
                    let what = self.ident("a name after `:`")?;
                    match name.as_str() {
                        "on" => {
                            self.expect(Token::Assign, "`={...}` after the event")?;
                            self.expect(Token::LBrace, "`{` to start the action")?;
                            let actions = self.actions(0)?;
                            self.expect(Token::RBrace, "`,` or `}` after the action")?;
                            element.events.push((what, actions));
                        }
                        "animate" if what == "stagger" => {
                            self.expect(Token::Assign, "`={0.1s}` after `animate:stagger`")?;
                            let pos = self.pos();
                            let time = match self.next() {
                                Token::Raw(text) => time_ms(text.trim()),
                                _ => None,
                            };
                            element.stagger_ms =
                                time.ok_or_else(|| Error::new(pos, "`animate:stagger` needs a time, like {0.1s}"))?;
                        }
                        "animate" if what == "drag" => {
                            let mut back = false;
                            if *self.peek() == Token::Assign {
                                self.next();
                                match self.next() {
                                    Token::Raw(text) if text.trim() == "back" => back = true,
                                    _ => return Err(Error::new(pos, "write `animate:drag`, or `animate:drag={back}` to return it")),
                                }
                            }
                            if element.drag.replace(back).is_some() {
                                return Err(Error::new(pos, "this tag already has `animate:drag`"));
                            }
                        }
                        "animate" if what == "tilt" => {
                            let mut degrees = Some(10);
                            if *self.peek() == Token::Assign {
                                self.next();
                                degrees = match self.next() {
                                    Token::Raw(text) => text.trim().strip_suffix("deg").and_then(|n| n.parse().ok()),
                                    _ => None,
                                };
                            }
                            let Some(degrees) = degrees.filter(|d| (1..=45).contains(d)) else {
                                return Err(Error::new(pos, "`animate:tilt` takes an angle from {1deg} to {45deg}"));
                            };
                            if element.tilt.replace(degrees).is_some() {
                                return Err(Error::new(pos, "this tag already has `animate:tilt`"));
                            }
                        }
                        "animate" if what == "move" => {
                            if element.glide.is_some() {
                                return Err(Error::new(pos, "this tag already has `animate:move`"));
                            }
                            element.glide = Some(self.single(&what, pos)?);
                        }
                        "leave" => {
                            if element.leave.is_some() {
                                return Err(Error::new(pos, "this tag already has a `leave:` animation"));
                            }
                            element.leave = Some(self.single(&what, pos)?);
                        }
                        "animate" => {
                            let animation = self.animation(&what, pos)?;
                            if element.animations.iter().any(|a| a.trigger == animation.trigger) {
                                return Err(Error::new(pos, "this tag already has an animation with the same trigger"));
                            }
                            element.animations.push(animation);
                        }
                        "use" => {
                            if !what.chars().all(|c| c.is_alphanumeric() || c == '_') {
                                return Err(Error::new(pos, format!("`{what}` cannot name a JavaScript function")));
                            }
                            let mut value = None;
                            if *self.peek() == Token::Assign {
                                self.next();
                                self.expect(Token::LBrace, "`{` after `=`")?;
                                value = Some(self.expr()?);
                                self.expect(Token::RBrace, "`}` after the value")?;
                            }
                            element.actions.push((what, value, pos));
                        }
                        "class" => {
                            self.expect(Token::Assign, "`={value}` after the class name")?;
                            self.expect(Token::LBrace, "`{` after `=`")?;
                            let value = self.expr()?;
                            self.expect(Token::RBrace, "`}` after the value")?;
                            element.classes.push((what, value));
                        }
                        other => return Err(Error::new(pos, format!("unknown directive `{other}:`"))),
                    }
                }
                Token::Ident(name) if name == "bind" => {
                    self.expect(Token::Assign, "`={name}` after `bind`")?;
                    self.expect(Token::LBrace, "`{` after `bind=`")?;
                    let target_pos = self.pos();
                    let target = self.ident("a state name")?;
                    let target = self.field_of(target)?;
                    self.expect(Token::RBrace, "`}` after the state name")?;
                    if element.bind.replace((target, target_pos)).is_some() {
                        return Err(Error::new(pos, "this tag already has `bind`"));
                    }
                }
                Token::Ident(name) if is_component(&element.tag) => {
                    self.expect(Token::Assign, "`={value}` after an input name")?;
                    let pos = self.pos();
                    let value = match self.next() {
                        Token::Str(text) => Expr::Str(text),
                        Token::LBrace => {
                            let value = self.expr()?;
                            self.expect(Token::RBrace, "`}` after the value")?;
                            value
                        }
                        _ => return Err(Error::new(pos, "expected text in quotes or a value in braces")),
                    };
                    element.args.push((name, value));
                }
                Token::Ident(name) => {
                    let mut value = String::new();
                    if *self.peek() == Token::Assign {
                        self.next();
                        let pos = self.pos();
                        match self.next() {
                            Token::Str(text) => value = text,
                            Token::LBrace => {
                                let value = self.expr()?;
                                self.expect(Token::RBrace, "`}` after the value")?;
                                // These would run the value as code.
                                let lower = name.to_ascii_lowercase();
                                // SVG's `<set>` and `<animate>` can write an address, and `<meta>` can redirect.
                                let tag = element.tag.to_ascii_lowercase();
                                let writes = (tag == "set" || tag == "animate") && ["to", "from", "by", "values", "attributename"].contains(&lower.as_str());
                                if lower.starts_with("on") || lower == "srcdoc" || tag == "script" || tag == "meta" || writes {
                                    return Err(Error::new(pos, format!("`{name}` on `<{}>` cannot follow a value; events are written `on:click={{...}}`", element.tag)));
                                }
                                element.live.push((name, value));
                                continue;
                            }
                            _ => return Err(Error::new(pos, "an attribute value is text in quotes or a value in braces")),
                        }
                    }
                    element.attrs.push((name, value));
                }
                _ => return Err(Error::new(start, format!("the tag `<{}` is missing its `>`", element.tag))),
            }
        }

        if is_component(&element.tag)
            && (element.bind.is_some()
                || !element.classes.is_empty()
                || !element.actions.is_empty()
                || element.glide.is_some()
                || element.tilt.is_some()
                || element.drag.is_some()
                || element.leave.is_some()
                || element.stagger_ms > 0
                || !element.animations.is_empty())
        {
            return Err(Error::new(start, "put `bind`, `class:`, `use:` and animations on the tags inside the component"));
        }
        for (i, (name, _)) in element.live.iter().enumerate() {
            let twice = element.attrs.iter().any(|(other, _)| other == name) || element.live[..i].iter().any(|(other, _)| other == name);
            if twice {
                return Err(Error::new(start, format!("`{name}` is given twice on this tag")));
            }
            if (name == "class" && !element.classes.is_empty()) || (name == "value" && element.bind.is_some()) {
                return Err(Error::new(start, format!("`{name}={{...}}` cannot be used together with `class:` or `bind`")));
            }
        }
        if VOID_TAGS.contains(&element.tag.as_str()) {
            self.depth -= 1;
            return Ok(element);
        }
        element.children = self.nodes()?;
        if *self.peek() != Token::LtSlash {
            return Err(Error::new(start, format!("`<{}>` is never closed", element.tag)));
        }
        self.next();
        let pos = self.pos();
        let closing = self.ident("a tag name after `</`")?;
        if closing != element.tag {
            return Err(Error::new(pos, format!("expected `</{}>`, found `</{closing}>`", element.tag)));
        }
        self.expect(Token::Gt, "`>`")?;
        self.depth -= 1;
        Ok(element)
    }

    fn keyframes(&mut self) -> Result<Keyframes, Error> {
        let pos = self.pos();
        let name = self.ident("a name after `animation`")?;
        if RESERVED.contains(&name.as_str()) {
            return Err(Error::new(pos, format!("`{name}` is already used by framly; pick another name")));
        }
        self.expect(Token::LBrace, "`{` after the animation name")?;
        let mut frames: Vec<Frame> = Vec::new();
        while *self.peek() != Token::RBrace {
            let at = self.pos();
            let percent = match self.next() {
                Token::Ident(word) if word == "from" => 0,
                Token::Ident(word) if word == "to" => 100,
                Token::Number(n) if *self.peek() == Token::Percent => {
                    self.next();
                    n.parse()
                        .ok()
                        .filter(|p| *p <= 100)
                        .ok_or_else(|| Error::new(at, "use a whole percent from 0% to 100%"))?
                }
                _ => return Err(Error::new(at, "expected `from`, `to`, a percent like 50%, or `}`")),
            };
            if frames.last().is_some_and(|last| last.percent >= percent) {
                return Err(Error::new(at, "the steps must go from `from` up to `to`"));
            }
            let at = self.pos();
            let Token::Str(css) = self.next() else {
                return Err(Error::new(at, "expected styles in quotes, like \"opacity: 0\""));
            };
            frames.push(Frame { percent, styles: styles(&css, at)? });
        }
        self.next();
        if frames.first().map(|f| f.percent) != Some(0) || frames.last().map(|f| f.percent) != Some(100) {
            return Err(Error::new(pos, format!("`{name}` needs both a `from` and a `to`")));
        }
        Ok(Keyframes { name, frames, pos })
    }

    /// For `leave:` and `animate:move`: no sequence and no trigger.
    fn single(&mut self, name: &str, pos: Pos) -> Result<Step, Error> {
        let mut animation = self.animation(name, pos)?;
        match animation.steps.pop() {
            Some(step) if animation.steps.is_empty() && animation.trigger == Trigger::Load => Ok(step),
            _ => Err(Error::new(pos, "`leave:` and `animate:move` take no `then` or trigger")),
        }
    }

    /// `name` is the first step; `then name` in the braces adds more.
    fn animation(&mut self, name: &str, pos: Pos) -> Result<Animation, Error> {
        let mut steps = vec![step(name, pos)];
        let mut trigger = None;
        if *self.peek() == Token::Assign {
            self.next();
            let pos = self.pos();
            let Token::Raw(options) = self.next() else {
                return Err(Error::new(pos, "write animation options in braces, like {0.3s}"));
            };
            let mut words = options.split_whitespace();
            while let Some(word) = words.next() {
                let last = steps.len() - 1;
                let current = &mut steps[last];
                if word == "then" {
                    let next = words.next().ok_or_else(|| Error::new(pos, "`then` needs an animation name"))?;
                    if steps.len() == 20 {
                        return Err(Error::new(pos, "a sequence can have at most 20 steps"));
                    }
                    steps.push(step(next, pos));
                } else if word == "delay" {
                    current.delay_ms = words
                        .next()
                        .and_then(time_ms)
                        .ok_or_else(|| Error::new(pos, "`delay` needs a time, like 0.2s"))?;
                } else if let Some(ms) = time_ms(word) {
                    current.duration_ms = ms;
                } else if word == "spring" {
                    current.easing = SPRING.into();
                } else if EASINGS.contains(&word) {
                    current.easing = word.into();
                } else {
                    let found = match word {
                        "load" => Trigger::Load,
                        "hover" => Trigger::Hover,
                        "click" => Trigger::Click,
                        "scroll" => Trigger::Scroll,
                        _ => return Err(Error::new(pos, format!("unknown animation option `{word}`"))),
                    };
                    if trigger.replace(found).is_some() {
                        return Err(Error::new(pos, "an animation can have only one trigger"));
                    }
                }
            }
        }
        Ok(Animation { trigger: trigger.unwrap_or(Trigger::Load), steps })
    }

    /// Turns `name` into `name.field` if a field follows.
    fn field_of(&mut self, name: String) -> Result<String, Error> {
        if *self.peek() != Token::Dot {
            return Ok(name);
        }
        self.next();
        let field = self.ident("a field name after `.`")?;
        Ok(format!("{name}.{field}"))
    }

    /// Changes separated by `,`.
    fn actions(&mut self, depth: usize) -> Result<Vec<Action>, Error> {
        let mut actions = vec![self.action(depth)?];
        while *self.peek() == Token::Comma {
            self.next();
            actions.push(self.action(depth)?);
        }
        Ok(actions)
    }

    fn action(&mut self, depth: usize) -> Result<Action, Error> {
        let pos = self.pos();
        let target = self.ident("a state name")?;
        // A state may be called `if`, and then an operator follows it.
        if target == "if" && !matches!(self.peek(), Token::Assign | Token::PlusAssign | Token::MinusAssign | Token::Dot) {
            if depth >= 20 {
                return Err(Error::new(pos, "too many `if`s inside each other"));
            }
            let value = self.expr()?;
            self.expect(Token::Colon, "`:` after the condition, as in `{if ready: count += 1}`")?;
            let body = self.actions(depth + 1)?;
            return Ok(Action { target: String::new(), op: Assign::If, value, body, pos });
        }
        if target == "emit" && matches!(self.peek(), Token::Ident(_)) {
            let target = self.ident("a name after `emit`")?;
            return Ok(Action { target, op: Assign::Emit, value: Expr::Number("0".into()), body: Vec::new(), pos });
        }
        // A state may be called `send`, and then an operator follows it.
        if target == "send" && matches!(self.peek(), Token::Ident(_)) {
            let target = self.ident("the name of a `post`")?;
            let value = self.expr()?;
            return Ok(Action { target, op: Assign::Send, value, body: Vec::new(), pos });
        }
        let target = self.field_of(target)?;
        let op_pos = self.pos();
        let op = match self.next() {
            Token::Assign => Assign::Set,
            Token::PlusAssign => Assign::Add,
            Token::MinusAssign => Assign::Sub,
            _ => return Err(Error::new(op_pos, "expected `=`, `+=` or `-=`")),
        };
        let value = self.expr()?;
        Ok(Action { target, op, value, body: Vec::new(), pos })
    }

    /// Comparisons joined by `and` and `or`; `and` binds tighter.
    fn expr(&mut self) -> Result<Expr, Error> {
        // A state may be called `if`, and then no value follows it.
        let chooses = matches!(self.peek(), Token::Ident(w) if w == "if")
            && match self.tokens.get(self.at + 1) {
                Some((Token::Ident(w), _)) => w != "and" && w != "or" && w != "else",
                Some((Token::Number(_) | Token::Str(_) | Token::LParen, _)) => true,
                _ => false,
            };
        if !chooses {
            return self.joined("or", Op::Or, |p| p.joined("and", Op::And, Self::negation));
        }
        let pos = self.pos();
        self.next();
        let condition = self.nested(Self::expr)?;
        self.expect(Token::Colon, "`:` after the condition, as in `{if paid: \"Paid\" else \"Unpaid\"}`")?;
        let yes = self.nested(Self::expr)?;
        let at = self.pos();
        if self.ident("`else` and the other value")? != "else" {
            return Err(Error::new(at, "expected `else` and the other value"));
        }
        let no = self.nested(Self::expr)?;
        Ok(Expr::Choose(Box::new(condition), Box::new(yes), Box::new(no), pos))
    }

    fn joined(&mut self, word: &str, op: Op, part: fn(&mut Self) -> Result<Expr, Error>) -> Result<Expr, Error> {
        let mut left = part(self)?;
        let mut count = 0;
        while matches!(self.peek(), Token::Ident(w) if w == word) {
            let pos = self.pos();
            self.next();
            count += 1;
            if count > 100 {
                return Err(Error::new(pos, "this expression is too long"));
            }
            left = Expr::Binary(Box::new(left), op, Box::new(part(self)?), pos);
        }
        Ok(left)
    }

    /// `not` covers one comparison: `not a == b` is `not (a == b)`.
    fn negation(&mut self) -> Result<Expr, Error> {
        // A state may be called `not`, and then no value follows it.
        let applies = matches!(self.peek(), Token::Ident(w) if w == "not")
            && match self.tokens.get(self.at + 1) {
                Some((Token::Ident(w), _)) => w != "and" && w != "or",
                Some((Token::Number(_) | Token::Str(_) | Token::LParen, _)) => true,
                _ => false,
            };
        if !applies {
            return self.comparison();
        }
        self.next();
        let inner = self.nested(Self::negation)?;
        Ok(Expr::Not(Box::new(inner)))
    }

    /// Stops `((((...` and `not not not...` from overflowing the stack.
    fn nested(&mut self, part: fn(&mut Self) -> Result<Expr, Error>) -> Result<Expr, Error> {
        self.depth += 1;
        if self.depth > 100 {
            return Err(Error::new(self.pos(), "this expression is nested too deeply"));
        }
        let inner = part(self);
        self.depth -= 1;
        inner
    }

    /// A value, or one comparison between two.
    fn comparison(&mut self) -> Result<Expr, Error> {
        let left = self.sum()?;
        let Some(op) = comparison(self.peek()) else { return Ok(left) };
        let pos = self.pos();
        self.next();
        let right = self.sum()?;
        if comparison(self.peek()).is_some() {
            return Err(Error::new(self.pos(), "compare two values at a time"));
        }
        Ok(Expr::Binary(Box::new(left), op, Box::new(right), pos))
    }

    fn sum(&mut self) -> Result<Expr, Error> {
        let mut left = self.product()?;
        let mut count = 0;
        loop {
            let op = match self.peek() {
                Token::Plus => Op::Add,
                Token::Minus => Op::Sub,
                _ => return Ok(left),
            };
            let pos = self.pos();
            self.next();
            count += 1;
            if count > 100 {
                return Err(Error::new(pos, "this expression is too long"));
            }
            let right = self.product()?;
            left = Expr::Binary(Box::new(left), op, Box::new(right), pos);
        }
    }

    /// `*`, `/` and `%` go before `+` and `-`.
    fn product(&mut self) -> Result<Expr, Error> {
        let mut left = self.term()?;
        let mut count = 0;
        loop {
            let op = match self.peek() {
                Token::Star => Op::Mul,
                Token::Slash => Op::Div,
                Token::Percent => Op::Rem,
                _ => return Ok(left),
            };
            let pos = self.pos();
            self.next();
            count += 1;
            if count > 100 {
                return Err(Error::new(pos, "this expression is too long"));
            }
            let right = self.term()?;
            left = Expr::Binary(Box::new(left), op, Box::new(right), pos);
        }
    }

    fn term(&mut self) -> Result<Expr, Error> {
        let pos = self.pos();
        match self.next() {
            Token::Number(n) => Ok(Expr::Number(n)),
            Token::Str(s) => Ok(Expr::Str(s)),
            Token::LParen => {
                let inner = self.nested(Self::expr)?;
                self.expect(Token::RParen, "`)` to close `(`")?;
                Ok(inner)
            }
            Token::Ident(name) if name == "sum" && *self.peek() == Token::LParen => {
                self.next();
                let inner = self.expr()?;
                self.expect(Token::RParen, "`)` to close `sum(`")?;
                Ok(match inner {
                    Expr::Field(list, field, _) => Expr::Sum(list, Some(field), pos),
                    list => Expr::Sum(Box::new(list), None, pos),
                })
            }
            Token::Ident(name) if name == "count" && *self.peek() == Token::LParen => {
                self.next();
                let inner = self.nested(Self::expr)?;
                self.expect(Token::RParen, "`)` to close `count(`")?;
                Ok(Expr::Count(Box::new(inner), pos))
            }
            Token::Ident(name) if (name == "loading" || name == "failed") && *self.peek() == Token::LParen => {
                self.next();
                let list = self.ident("a name from `load`")?;
                self.expect(Token::RParen, "`)` after the name")?;
                Ok(Expr::Name(status_name(&list, &name), pos))
            }
            Token::Ident(name) => {
                let value = Expr::Name(name, pos);
                if *self.peek() != Token::Dot {
                    return Ok(value);
                }
                self.next();
                let at = self.pos();
                let field = self.ident("a field name after `.`")?;
                Ok(Expr::Field(Box::new(value), field, at))
            }
            Token::LBrace => {
                let mut fields: Vec<(String, Expr)> = Vec::new();
                while *self.peek() != Token::RBrace {
                    let at = self.pos();
                    let name = self.ident("a field name")?;
                    self.expect(Token::Colon, "`:` after the field name")?;
                    // Checked before recursing, so `{a:{a:{...` cannot overflow the stack.
                    if matches!(self.peek(), Token::LBrace | Token::LBracket) {
                        return Err(Error::new(self.pos(), "a field holds a number or text"));
                    }
                    if fields.iter().any(|(n, _)| *n == name) {
                        return Err(Error::new(at, format!("`{name}` is listed twice")));
                    }
                    fields.push((name, self.expr()?));
                    if *self.peek() != Token::RBrace {
                        self.expect(Token::Comma, "`,` or `}`")?;
                    }
                }
                self.next();
                if fields.is_empty() {
                    return Err(Error::new(pos, "a record needs at least one field"));
                }
                Ok(Expr::Record(fields, pos))
            }
            Token::LBracket => {
                let mut items = Vec::new();
                while *self.peek() != Token::RBracket {
                    // Checked before recursing, so `[[[[...` cannot overflow the stack.
                    if *self.peek() == Token::LBracket {
                        return Err(Error::new(self.pos(), "a list cannot hold another list"));
                    }
                    items.push(self.expr()?);
                    if *self.peek() != Token::RBracket {
                        self.expect(Token::Comma, "`,` or `]` in the list")?;
                    }
                }
                self.next();
                Ok(Expr::List(items, pos))
            }
            Token::Minus => match self.next() {
                Token::Number(n) => Ok(Expr::Negate(Box::new(Expr::Number(n)), pos)),
                Token::Ident(name) => Ok(Expr::Negate(Box::new(Expr::Name(name, pos)), pos)),
                _ => Err(Error::new(pos, "expected a number or name after `-`")),
            },
            _ => Err(Error::new(pos, "expected a number, text or name")),
        }
    }
}

/// Goes past the end, comes back and settles.
const SPRING: &str = "linear(0, 0.39, 0.89, 1.17, 1.18, 1.07, 0.96, 0.94, 0.97, 1.01, 1.02, 1.01, 1, 1)";

const EASINGS: &[&str] = &["linear", "ease", "ease-in", "ease-out", "ease-in-out"];

const RESERVED: &[&str] = &[
    "fade", "slide", "scale", "rotate", "flip", "tilt", "drag", "spring", "stagger", "move", "then", "delay", "load", "hover", "click", "scroll", "linear",
    "ease", "from", "to",
];

fn step(name: &str, pos: Pos) -> Step {
    let kind = match name {
        "fade" => Kind::Fade,
        "slide" => Kind::Slide,
        "scale" => Kind::Scale,
        "rotate" => Kind::Rotate,
        "flip" => Kind::Flip,
        other => Kind::Custom(other.into()),
    };
    Step { kind, duration_ms: 400, delay_ms: 0, easing: "ease".into(), pos }
}

/// Splits `"scale: 0.5; background-color: red"` into JavaScript names and values.
fn styles(css: &str, pos: Pos) -> Result<Vec<(String, String)>, Error> {
    let mut out = Vec::new();
    for part in css.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        let bad = || Error::new(pos, format!("`{part}` is not a style like `opacity: 0`"));
        let (name, value) = part.split_once(':').ok_or_else(bad)?;
        let (name, value) = (name.trim(), value.trim());
        let valid = !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '-');
        if !valid || value.is_empty() || ["offset", "easing", "composite"].contains(&name) {
            return Err(bad());
        }
        let mut js = String::new();
        let mut upper = false;
        for c in name.chars() {
            if c == '-' {
                upper = true;
            } else {
                js.push(if upper { c.to_ascii_uppercase() } else { c });
                upper = false;
            }
        }
        out.push((js, value.to_string()));
    }
    if out.is_empty() {
        return Err(Error::new(pos, "this step has no styles"));
    }
    Ok(out)
}

/// Each page becomes `{#if route == "/its-address"}`, put where the view says `<pages />`.
fn add_pages(view: &mut Option<Vec<Node>>, pages: Vec<(String, Pos, Vec<Node>)>, states: &mut Vec<State>) -> Result<Vec<String>, Error> {
    let Some(&(_, pos, _)) = pages.first() else { return Ok(Vec::new()) };
    if !pages.iter().any(|(path, ..)| path == "/") {
        return Err(Error::new(pos, "one page needs the address `/`, to start on"));
    }
    let paths: Vec<String> = pages.iter().map(|(path, ..)| path.clone()).collect();
    let mut names: Vec<String> = Vec::new();
    for name in paths.iter().flat_map(|path| params(path)) {
        if !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    let shown: Vec<Node> = pages
        .into_iter()
        .map(|(path, pos, nodes)| {
            let route = Expr::Name(ROUTE.into(), pos);
            let here = Expr::Binary(Box::new(route), Op::Eq, Box::new(Expr::Str(path)), pos);
            Node::If(here, nodes, Vec::new())
        })
        .collect();
    match view {
        None => *view = Some(shown),
        Some(nodes) => {
            if place_pages(nodes, &shown) != 1 {
                return Err(Error::new(pos, "with pages, the `view` needs one `<pages />` to say where they go"));
            }
        }
    }
    let value = Expr::Str("/".into());
    states.insert(0, State { computed: false, saved: false, load: None, of: None, name: ROUTE.into(), value, pos });
    // Declared before the address is first read, which fills them in.
    for name in names.into_iter().rev() {
        let value = Expr::Str(String::new());
        states.insert(0, State { computed: false, saved: false, load: None, of: None, name, value, pos });
    }
    Ok(paths)
}

/// Replaces `<pages />` with the pages, and counts how often it was there.
fn place_pages(nodes: &mut Vec<Node>, pages: &[Node]) -> usize {
    let mut found = 0;
    let mut i = 0;
    while i < nodes.len() {
        match &mut nodes[i] {
            Node::Element(element) if element.tag == "pages" => {
                nodes.splice(i..=i, pages.iter().cloned());
                found += 1;
                i += pages.len();
                continue;
            }
            Node::Element(element) => found += place_pages(&mut element.children, pages),
            Node::If(_, shown, hidden) => found += place_pages(shown, pages) + place_pages(hidden, pages),
            _ => {}
        }
        i += 1;
    }
    found
}

/// A `load` and a `post` share `loading(name)`, so each needs its own name.
fn unused(states: &[State], name: &str, pos: Pos) -> Result<(), Error> {
    let hidden = status_name(name, "loading");
    match states.iter().any(|state| state.name == hidden) {
        true => Err(Error::new(pos, format!("`{name}` is already the name of a `load` or `post`"))),
        false => Ok(()),
    }
}

/// The hidden state behind `loading(users)` and `failed(users)`.
fn status_name(list: &str, status: &str) -> String {
    format!("{list}${status}")
}

fn comparison(token: &Token) -> Option<Op> {
    Some(match token {
        Token::EqEq => Op::Eq,
        Token::NotEq => Op::Ne,
        Token::Lt => Op::Lt,
        Token::Gt => Op::Gt,
        Token::Le => Op::Le,
        Token::Ge => Op::Ge,
        _ => return None,
    })
}

/// `0.3s` or `300ms` in milliseconds.
fn time_ms(word: &str) -> Option<u32> {
    let (number, scale) = if let Some(n) = word.strip_suffix("ms") {
        (n, 1.0)
    } else {
        (word.strip_suffix('s')?, 1000.0)
    };
    let value: f64 = number.parse().ok()?;
    (0.0..=600.0).contains(&(value * scale / 1000.0)).then(|| (value * scale).round() as u32)
}

/// Collapses whitespace, and drops the indentation around line breaks.
fn clean_text(text: &str) -> String {
    let start = &text[..text.len() - text.trim_start().len()];
    let end = &text[text.trim_end().len()..];
    let body = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if body.is_empty() {
        return if text.contains('\n') { String::new() } else { " ".into() };
    }
    let mut out = String::new();
    if !start.is_empty() && !start.contains('\n') {
        out.push(' ');
    }
    out.push_str(&body);
    if !end.is_empty() && !end.contains('\n') {
        out.push(' ');
    }
    out
}
