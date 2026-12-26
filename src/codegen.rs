//! Writes plain JavaScript. Each `{value}`, `#if` and `#each` watches only the
//! state it reads, so a click redoes just those. No virtual DOM.

use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::checker::Kinds;

/// Shared by every generated app.
const RUNTIME: &str = r#"const watchers = new Map();
const pending = [];
const motion = !matchMedia("(prefers-reduced-motion: reduce)").matches;
// `owner` collects what to undo when its part of the page is removed.
function watch(owner, names, update) {
  for (const name of names) {
    if (!watchers.has(name)) watchers.set(name, new Set());
    watchers.get(name).add(update);
    owner.push(() => watchers.get(name).delete(update));
  }
  update();
}
function changed(name) {
  const all = watchers.get(name);
  // An earlier update may remove a later one, so check before calling.
  for (const update of [...(all ?? [])]) if (all.has(update)) update();
}
// Fetches a list, and leaves it empty if the answer is not one.
async function fill(url, fits, set) {
  try {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`the server answered ${response.status}`);
    const items = await response.json();
    if (!Array.isArray(items) || !items.every(fits)) {
      throw new Error("the list does not hold what `load` expects");
    }
    reflow(() => set(items));
    flush();
  } catch (error) {
    console.error(`could not load ${url}:`, error);
  }
}
// `saved` values live in this browser's storage. Storage can be blocked or
// full, and what is in it can be from an older version of the app.
const storageKey = (name) => `ezy:${location.pathname}:${name}`;
function restore(name, fits, start) {
  try {
    const value = JSON.parse(localStorage.getItem(storageKey(name)));
    if (value !== null && fits(value)) return value;
  } catch (error) {
    console.error(`could not read ${name}:`, error);
  }
  return start;
}
// Saves after each change, never before one, so a new starting value still shows.
function keep(name, get) {
  if (!watchers.has(name)) watchers.set(name, new Set());
  watchers.get(name).add(() => {
    try {
      localStorage.setItem(storageKey(name), JSON.stringify(get()));
    } catch (error) {
      console.error(`could not save ${name}:`, error);
    }
  });
}
// Rounded to 15 digits, so that 0.1 and 0.2 add up to 0.3.
const total = (list) => Number(list.reduce((sum, x) => sum + x, 0).toPrecision(15));
// The side under the pointer sinks, as if pressed.
function tilt(el, degrees) {
  if (!motion) return;
  el.style.transition = "transform 0.15s ease-out";
  el.addEventListener("pointermove", (e) => {
    const box = el.getBoundingClientRect();
    const x = (2 * (e.clientX - box.x)) / box.width - 1;
    const y = (2 * (e.clientY - box.y)) / box.height - 1;
    el.style.transform = `perspective(600px) rotateX(${-y * degrees}deg) rotateY(${x * degrees}deg)`;
  });
  el.addEventListener("pointerleave", () => (el.style.transform = ""));
}
// Text that is empty or only spaces.
const blank = (value) => typeof value === "string" && value.trim() === "";
// What `#if` counts as true.
const truthy = (value) => value !== 0 && !blank(value) && !(Array.isArray(value) && value.length === 0);
// Hands an element to your own function, once it is on the page. The function
// may return a clean-up function, or `{ update(value), destroy() }`.
function use(owner, el, name, run, names, value) {
  let handle;
  let gone = false;
  const safely = (step) => {
    try {
      step();
    } catch (error) {
      console.error(`use:${name} failed:`, error);
    }
  };
  owner.push(() => {
    gone = true;
    safely(() => (typeof handle === "function" ? handle() : handle?.destroy?.()));
  });
  pending.push(() => {
    if (gone) return;
    if (typeof run !== "function") return console.error(`use:${name}: no \`js\` file exports a function called ${name}`);
    safely(() => (handle = run(el, value?.())));
    let first = true;
    if (names.length) watch(owner, names, () => (first ? (first = false) : safely(() => handle?.update?.(value()))));
  });
}
// Animations start once their elements are on the page.
function flush() {
  for (const start of pending.splice(0)) start();
}
// A removable piece of the page, between two invisible markers.
function block(make) {
  const content = document.createDocumentFragment();
  const start = document.createComment("");
  const end = document.createComment("");
  const owner = [];
  content.append(start);
  make(content, owner);
  content.append(end);
  return { content, start, end, owner };
}
function nodes({ start, end }) {
  const all = [start];
  while (all.at(-1) !== end) all.push(all.at(-1).nextSibling);
  return all;
}
function undo(part) {
  for (const step of part.owner) step();
}
// Runs a change, then slides every `animate:move` element from where it was.
function reflow(change) {
  const movers = motion ? [...document.querySelectorAll("[data-ezy-move]")] : [];
  const before = movers.map((el) => [el, el.getBoundingClientRect()]);
  change();
  for (const [el, old] of before) {
    if (!el.isConnected) continue;
    el.ezyMoving?.cancel();
    const now = el.getBoundingClientRect();
    const x = old.x - now.x;
    const y = old.y - now.y;
    if (x || y) el.ezyMoving = el.animate({ transform: [`translate(${x}px, ${y}px)`, "none"] }, el.ezyMove);
  }
}
// Removes a part, after its `leave:` animations if it has any.
function drop(part) {
  undo(part);
  const all = nodes(part);
  const elements = all.filter((n) => n.nodeType === 1).flatMap((n) => [n, ...n.querySelectorAll("*")]);
  const leaving = motion ? elements.filter((el) => el.ezyLeave).map((el) => el.ezyLeave().finished) : [];
  const remove = () => all.forEach((n) => n.remove());
  if (!leaving.length) return remove();
  // While leaving it cannot be clicked, and lists leave it where it is.
  for (const node of all) {
    node.ezyGone = true;
    node.inert = true;
  }
  Promise.allSettled(leaving).then(() => reflow(remove));
}
function when(owner, names, anchor, test, make) {
  let part = null;
  owner.push(() => part && undo(part));
  watch(owner, names, () => {
    if (test() && !part) {
      part = block(make);
      anchor.before(part.content);
    } else if (!test() && part) {
      drop(part);
      part = null;
    }
  });
}
// Records are told apart by identity, so each needs a key of its own.
const recordKeys = new WeakMap();
function keyOf(item, count) {
  if (typeof item !== "object") return JSON.stringify([item, count]);
  if (!recordKeys.has(item)) recordKeys.set(item, []);
  return (recordKeys.get(item)[count] ??= {});
}
// Items that are still in the list keep their elements.
function each(owner, names, anchor, list, make) {
  let rows = new Map();
  owner.push(() => rows.forEach(undo));
  watch(owner, names, () => {
    const next = new Map();
    const seen = new Map();
    let fresh = 0;
    for (const item of list()) {
      const count = seen.get(item) ?? 0;
      seen.set(item, count + 1);
      const key = keyOf(item, count);
      let row = rows.get(key);
      if (!row) {
        const place = fresh++;
        row = block((content, inner) => make(content, inner, item, place));
      }
      rows.delete(key);
      next.set(key, row);
    }
    rows.forEach(drop);
    rows = next;
    let after = anchor;
    for (const row of [...next.values()].reverse()) {
      if (row.content.hasChildNodes()) after.before(row.content);
      else {
        let next = row.end.nextSibling;
        while (next?.ezyGone) next = next.nextSibling;
        if (next !== after) after.before(...nodes(row));
      }
      after = row.start;
    }
  });
}
"#;

/// Where the code being written puts its nodes.
#[derive(Clone)]
struct Place {
    parent: String,
    owner: String,
    /// Stagger delay: a fixed part, and a JavaScript part for list rows.
    wait_ms: u32,
    wait_js: Option<String>,
    /// Stagger step that list rows directly here should use.
    stagger_ms: u32,
}

struct Output {
    js: String,
    states: HashSet<String>,
    lists: HashSet<String>,
    numbers: HashSet<String>,
    keyframes: HashMap<String, String>,
    pages: Vec<String>,
    next_id: usize,
}

pub fn javascript(app: &App, kinds: Kinds) -> String {
    let mut out = Output {
        js: String::from("// Generated by ezy. Do not edit.\n\"use strict\";\n(() => {\n"),
        states: app.states.iter().map(|s| s.name.clone()).collect(),
        lists: kinds.lists.clone(),
        numbers: kinds.numbers.clone(),
        keyframes: app.keyframes.iter().map(|k| (k.name.clone(), frames(k))).collect(),
        pages: app.pages.clone(),
        next_id: 0,
    };
    out.js += RUNTIME;
    if let Some(title) = &app.title {
        out.js += &format!("document.title = {};\n", string(title));
    }
    for state in &app.states {
        let (name, start) = (&state.name, expr(&state.value));
        if name == ROUTE {
            let pages: Vec<String> = app.pages.iter().map(|p| string(p)).collect();
            out.js += &format!(
                "const pages = [{}];\n// `#/about` is the page at `/about`. Other `#` links jump within a page.\nconst address = (now) => {{\n  const path = location.hash.slice(1);\n  if (path && !path.startsWith(\"/\")) return now;\n  return pages.includes(path) ? path : \"/\";\n}};\nlet s_{name} = address(\"/\");\n",
                pages.join(", ")
            );
            continue;
        }
        let Some((list, item)) = kinds.saved.get(name) else {
            out.js += &format!("let s_{name} = {start};\n");
            continue;
        };
        let test = fits(Some(item));
        let test = if *list { format!("Array.isArray(x) && x.every((x) => {test})") } else { test };
        let key = string(name);
        out.js += &format!("let s_{name} = restore({key}, (x) => {test}, {start});\nkeep({key}, () => s_{name});\n");
    }
    if !app.styles.trim().is_empty() {
        out.js += &format!(
            "const style = document.createElement(\"style\");\nstyle.textContent = {};\ndocument.head.append(style);\n",
            string(&app.styles)
        );
    }
    // Several files make one set of functions; a later line wins.
    let files: Vec<String> = (0..app.scripts.len()).map(|i| format!("...js${i}")).collect();
    if !files.is_empty() {
        out.js += &format!("const scripts = {{ {} }};\n", files.join(", "));
    }
    out.js += "const root = [];\nconst page = document.createDocumentFragment();\n";
    let place = Place { parent: "page".into(), owner: "root".into(), wait_ms: 0, wait_js: None, stagger_ms: 0 };
    for node in &app.view {
        out.node(node, &place);
    }
    out.js += "document.body.append(page);\nflush();\n";
    if !app.pages.is_empty() {
        out.js += &format!(
            "addEventListener(\"hashchange\", () => {{\n  const next = address(s_{ROUTE});\n  if (next === s_{ROUTE}) return;\n  s_{ROUTE} = next;\n  reflow(() => changed({}));\n  flush();\n  scrollTo(0, 0);\n}});\n",
            string(ROUTE)
        );
    }
    for state in &app.states {
        if let Some(load) = &state.load {
            out.js += &format!(
                "fill({}, (x) => {}, (items) => {{ s_{name} = items; changed({}); }});\n",
                string(load),
                fits(state.of.as_ref()),
                string(&state.name),
                name = state.name
            );
        }
    }
    out.js += "})();\n";
    let imports: String = app
        .scripts
        .iter()
        .enumerate()
        .map(|(i, (path, _))| format!("import * as js${i} from {};\n", string(&format!("./{path}"))))
        .collect();
    imports + &out.js
}

impl Output {
    fn id(&mut self) -> String {
        self.next_id += 1;
        format!("n{}", self.next_id)
    }

    /// The state names an expression reads, as a JavaScript list.
    fn reads(&self, value: &Expr) -> String {
        let mut names = Vec::new();
        names_in(value, &mut names);
        names.retain(|n| self.states.contains(n));
        names.dedup();
        let quoted: Vec<String> = names.iter().map(|n| string(n)).collect();
        format!("[{}]", quoted.join(", "))
    }

    /// An empty marker that a block inserts its content before.
    fn anchor(&mut self, place: &Place) -> String {
        let id = self.id();
        self.js += &format!("const {id} = document.createComment(\"\");\n{}.append({id});\n", place.parent);
        id
    }

    fn node(&mut self, node: &Node, place: &Place) {
        let Place { parent, owner, .. } = place;
        match node {
            Node::Text(text) => {
                self.js += &format!("{parent}.append({});\n", string(text));
            }
            Node::Value(value) => {
                let id = self.id();
                let reads = self.reads(value);
                self.js += &format!(
                    "const {id} = document.createTextNode(\"\");\n{parent}.append({id});\nwatch({owner}, {reads}, () => {{ {id}.data = String({}); }});\n",
                    expr(value)
                );
            }
            Node::Element(element) => self.element(element, place),
            // Declared here, so each list row and each `#if` gets its own.
            Node::Component(states, body) => {
                for state in states {
                    self.js += &format!("let s_{} = {};\n", state.name, expr(&state.value));
                    self.states.insert(state.name.clone());
                }
                for node in body {
                    self.node(node, place);
                }
            }
            Node::If(condition, shown, hidden) => {
                for (body, not) in [(shown, ""), (hidden, "!")] {
                    if body.is_empty() {
                        continue;
                    }
                    let anchor = self.anchor(place);
                    let (content, inner) = (self.id(), self.id());
                    let reads = self.reads(condition);
                    self.js += &format!(
                        "when({owner}, {reads}, {anchor}, () => {not}truthy({}), ({content}, {inner}) => {{\n",
                        expr(condition)
                    );
                    let place = Place { parent: content, owner: inner, ..place.clone() };
                    for node in body {
                        self.node(node, &place);
                    }
                    self.js += "});\n";
                }
            }
            Node::Each { list, item, body, .. } => {
                let anchor = self.anchor(place);
                let (content, inner, index) = (self.id(), self.id(), self.id());
                self.js += &format!(
                    "each({owner}, [{}], {anchor}, () => s_{list}, ({content}, {inner}, s_{item}, {index}) => {{\n",
                    string(list)
                );
                let wait_js = match place.stagger_ms {
                    0 => place.wait_js.clone(),
                    step => Some(format!("{index} * {step}")),
                };
                let place = Place { parent: content, owner: inner, wait_js, ..place.clone() };
                for node in body {
                    self.node(node, &place);
                }
                self.js += "});\n";
            }
        }
    }

    /// Keeps an input box and a state showing the same thing.
    fn bind(&mut self, id: &str, element: &Element, target: &str, place: &Place) {
        let number = self.numbers.contains(target);
        if number && !element.attrs.iter().any(|(name, _)| name == "type") {
            self.js += &format!("{id}.type = \"number\";\n");
        }
        let name = string(target);
        let (shown, read) = if number {
            // A half-typed number reads as NaN, so the last good value stays.
            (format!("{id}.valueAsNumber"), format!("if (Number.isNaN({id}.valueAsNumber)) return; s_{target} = {id}.valueAsNumber;"))
        } else {
            (format!("{id}.value"), format!("s_{target} = {id}.value;"))
        };
        self.js += &format!(
            "watch({}, [{name}], () => {{ if ({shown} !== s_{target}) {id}.value = s_{target}; }});\n{id}.addEventListener(\"input\", () => {{ {read} reflow(() => changed({name})); flush(); }});\n",
            place.owner
        );
    }

    /// The statements for some changes, noting which states they write to.
    fn changes<'a>(&self, actions: &'a [Action], targets: &mut Vec<&'a str>) -> String {
        let mut code = String::new();
        for action in actions {
            let (target, value) = (&action.target, expr(&action.value));
            if action.op == Assign::If {
                let body = self.changes(&action.body, targets);
                code += &format!("if (truthy({value})) {{ {body}}} ");
                continue;
            }
            // A list is replaced, never edited in place.
            let list = self.lists.contains(target);
            code += &match action.op {
                Assign::Set => format!("s_{target} = {value};"),
                // Blank text is not worth a place in a list.
                Assign::Add if list => format!("if (!blank({value})) s_{target} = [...s_{target}, {value}];"),
                Assign::Add => format!("s_{target} += {value};"),
                Assign::Sub if list => format!("s_{target} = s_{target}.filter((x) => x !== {value});"),
                Assign::Sub => format!("s_{target} -= {value};"),
                Assign::Emit => unreachable!("replaced when components are expanded"),
                Assign::If => unreachable!("handled above"),
            };
            code.push(' ');
            if !targets.contains(&target.as_str()) {
                targets.push(target);
            }
        }
        code
    }

    fn element(&mut self, element: &Element, place: &Place) {
        let id = self.id();
        self.js += &format!("const {id} = document.createElement({});\n", string(&element.tag));
        for (name, value) in &element.attrs {
            let to_page = element.tag == "a" && name == "href" && self.pages.contains(value);
            if !to_page {
                self.js += &format!("{id}.setAttribute({}, {});\n", string(name), string(value));
                // On an element made by script the attribute alone does not mute, and only muted video may start by itself.
                if name == "muted" {
                    self.js += &format!("{id}.muted = true;\n");
                }
                continue;
            }
            // The link to the page being shown is marked, so it can be styled.
            self.js += &format!(
                "{id}.setAttribute(\"href\", {});\nwatch({}, [{}], () => {{ if (s_{ROUTE} === {}) {id}.setAttribute(\"aria-current\", \"page\"); else {id}.removeAttribute(\"aria-current\"); }});\n",
                string(&format!("#{value}")),
                place.owner,
                string(ROUTE),
                string(value)
            );
        }

        let mut wait_ms = 0u32;
        for child in &element.children {
            let child_place = Place {
                parent: id.clone(),
                owner: place.owner.clone(),
                wait_ms,
                wait_js: None,
                stagger_ms: element.stagger_ms,
            };
            self.node(child, &child_place);
            if matches!(child, Node::Element(_) | Node::Component(..)) {
                wait_ms = wait_ms.saturating_add(element.stagger_ms);
            }
        }

        for (name, value) in &element.classes {
            let reads = self.reads(value);
            self.js += &format!(
                "watch({}, {reads}, () => {{ {id}.classList.toggle({}, truthy({})); }});\n",
                place.owner,
                string(name),
                expr(value)
            );
        }

        if let Some((target, _)) = &element.bind {
            self.bind(&id, element, target, place);
        }

        for (event, actions) in &element.events {
            let code = match actions.as_slice() {
                // Nothing to redraw or save unless the condition holds.
                [only] if only.op == Assign::If => {
                    let mut targets = Vec::new();
                    let body = self.changes(&only.body, &mut targets);
                    format!("if (truthy({})) {{ {body}{}}} ", expr(&only.value), redraw(&targets))
                }
                _ => {
                    let mut targets = Vec::new();
                    let body = self.changes(actions, &mut targets);
                    format!("{body}{}", redraw(&targets))
                }
            };
            // Enter that only confirms an input method's suggestion is not a press.
            let (name, args, guard) = match event.as_str() {
                "enter" => ("keydown", "e", "if (e.key !== \"Enter\" || e.isComposing) return; "),
                _ => (event.as_str(), "", ""),
            };
            self.js += &format!(
                "{id}.addEventListener({}, ({args}) => {{ {guard}reflow(() => {{ {code}}}); flush(); }});\n",
                string(name)
            );
        }
        self.js += &format!("{}.append({id});\n", place.parent);
        for animation in &element.animations {
            self.js += &animate(&id, animation, &self.keyframes, place);
        }
        if let Some(step) = &element.leave {
            self.js += &format!(
                "{id}.ezyLeave = () => {id}.animate({}, {{ duration: {}, delay: {}, easing: {}, direction: \"reverse\", fill: \"both\" }});\n",
                keyframes_of(&step.kind, &self.keyframes),
                step.duration_ms,
                step.delay_ms,
                string(&step.easing)
            );
        }
        if let Some(degrees) = element.tilt {
            self.js += &format!("tilt({id}, {degrees});\n");
        }
        for (name, value, _) in &element.actions {
            let (reads, value) = match value {
                Some(value) => (self.reads(value), format!(", () => {}", expr(value))),
                None => ("[]".to_string(), String::new()),
            };
            self.js += &format!("use({}, {id}, {}, scripts[{}], {reads}{value});\n", place.owner, string(name), string(name));
        }
        if let Some(step) = &element.glide {
            self.js += &format!(
                "{id}.dataset.ezyMove = \"\";\n{id}.ezyMove = {{ duration: {}, delay: {}, easing: {}, fill: \"backwards\" }};\n",
                step.duration_ms,
                step.delay_ms,
                string(&step.easing)
            );
        }
    }
}

/// Redraw only after every change is made.
fn redraw(targets: &[&str]) -> String {
    targets.iter().map(|target| format!("changed({}); ", string(target))).collect()
}

/// A test that one loaded item is what `load ... as` promises.
fn fits(item: Option<&Item>) -> String {
    match item {
        None | Some(Item::Text) => "typeof x === \"string\"".into(),
        Some(Item::Number) => "typeof x === \"number\"".into(),
        Some(Item::Record(fields)) => fields.iter().fold("x !== null && typeof x === \"object\"".into(), |test: String, f| {
            let kind = if f.number { "number" } else { "string" };
            format!("{test} && typeof x[{}] === \"{kind}\"", string(&f.name))
        }),
    }
}

fn frames(keyframes: &Keyframes) -> String {
    let frames: Vec<String> = keyframes
        .frames
        .iter()
        .map(|frame| {
            let styles: String =
                frame.styles.iter().map(|(name, value)| format!("{}: {}, ", string(name), string(value))).collect();
            format!("{{ {styles}offset: {} }}", f64::from(frame.percent) / 100.0)
        })
        .collect();
    format!("[{}]", frames.join(", "))
}

fn keyframes_of(kind: &Kind, custom: &HashMap<String, String>) -> String {
    match kind {
        Kind::Fade => "[{ opacity: 0 }, { opacity: 1 }]".into(),
        Kind::Slide => "[{ opacity: 0, translate: \"0 24px\" }, { opacity: 1, translate: \"0 0\" }]".into(),
        Kind::Scale => "[{ opacity: 0, scale: \"0.8\" }, { opacity: 1, scale: \"1\" }]".into(),
        Kind::Rotate => "[{ rotate: \"-180deg\" }, { rotate: \"0deg\" }]".into(),
        Kind::Flip => "[{ transform: \"perspective(600px) rotateY(-180deg)\" }, { transform: \"perspective(600px) rotateY(0deg)\" }]".into(),
        Kind::Custom(name) => custom[name].clone(),
    }
}

fn animate(id: &str, animation: &Animation, custom: &HashMap<String, String>, place: &Place) -> String {
    // Staggering delays what plays by itself, not what the visitor triggers.
    let automatic = matches!(animation.trigger, Trigger::Load | Trigger::Scroll);
    let mut start = if automatic { place.wait_ms } else { 0 };
    let extra = match &place.wait_js {
        Some(js) if automatic => format!(" + {js}"),
        _ => String::new(),
    };
    let mut plays = Vec::new();
    for (i, step) in animation.steps.iter().enumerate() {
        let frames = keyframes_of(&step.kind, custom);
        let delay = start.saturating_add(step.delay_ms);
        // Only the first step holds its starting frame, or later ones would cover it.
        let fill = if i == 0 { "backwards" } else { "none" };
        plays.push(format!(
            "{id}.animate({frames}, {{ duration: {}, delay: {delay}{extra}, easing: {}, fill: \"{fill}\" }})",
            step.duration_ms,
            string(&step.easing)
        ));
        start = delay.saturating_add(step.duration_ms);
    }
    let all = plays.join(", ");
    match animation.trigger {
        Trigger::Load => format!("if (motion) pending.push(() => {{ {}; }});\n", plays.join("; ")),
        // Ignored while already running, so it does not restart halfway.
        Trigger::Hover | Trigger::Click => {
            let event = if animation.trigger == Trigger::Hover { "pointerenter" } else { "click" };
            format!("if (motion) {{ let a = []; {id}.addEventListener(\"{event}\", () => {{ if (!a.some((x) => x.playState === \"running\")) a = [{all}]; }}); }}\n")
        }
        // Held at the first frame until the element is on screen, then played once.
        Trigger::Scroll => format!(
            "if (motion) pending.push(() => {{ const a = [{all}]; a.forEach((x) => x.pause()); new IntersectionObserver((seen, watcher) => {{ if (seen.some((e) => e.isIntersecting)) {{ a.forEach((x) => x.play()); watcher.disconnect(); }} }}).observe({id}); }});\n"
        ),
    }
}

fn names_in(value: &Expr, names: &mut Vec<String>) {
    match value {
        Expr::Name(name, _) => names.push(name.clone()),
        Expr::Negate(inner, _) => names_in(inner, names),
        Expr::Binary(left, _, right, _) => {
            names_in(left, names);
            names_in(right, names);
        }
        Expr::List(items, _) => items.iter().for_each(|item| names_in(item, names)),
        Expr::Record(fields, _) => fields.iter().for_each(|(_, value)| names_in(value, names)),
        Expr::Field(record, _, _) => names_in(record, names),
        Expr::Sum(list, _, _) => names_in(list, names),
        Expr::Number(_) | Expr::Str(_) => {}
    }
}

fn expr(value: &Expr) -> String {
    match value {
        // JavaScript rejects numbers with leading zeros, such as 007.
        Expr::Number(n) => {
            let trimmed = n.trim_start_matches('0');
            if trimmed.is_empty() || trimmed.starts_with('.') {
                format!("0{trimmed}")
            } else {
                trimmed.to_string()
            }
        }
        Expr::Str(s) => string(s),
        Expr::Name(name, _) => format!("s_{name}"),
        Expr::Negate(inner, _) => format!("(-{})", expr(inner)),
        Expr::Binary(left, op, right, _) => {
            let (left, right) = (expr(left), expr(right));
            let compare = match op {
                Op::And => return format!("Number(truthy({left}) && truthy({right}))"),
                Op::Or => return format!("Number(truthy({left}) || truthy({right}))"),
                Op::Add => return format!("({left} + {right})"),
                Op::Sub => return format!("({left} - {right})"),
                Op::Eq => "===",
                Op::Ne => "!==",
                Op::Lt => "<",
                Op::Gt => ">",
                Op::Le => "<=",
                Op::Ge => ">=",
            };
            // A number, like every other condition.
            format!("Number({left} {compare} {right})")
        }
        Expr::List(items, _) => format!("[{}]", items.iter().map(expr).collect::<Vec<_>>().join(", ")),
        // Computed keys, so a field called `__proto__` is just a field.
        Expr::Record(fields, _) => {
            let fields: Vec<String> = fields.iter().map(|(n, v)| format!("[{}]: {}", string(n), expr(v))).collect();
            format!("{{ {} }}", fields.join(", "))
        }
        Expr::Sum(list, field, _) => match field {
            Some(field) => format!("total({}.map((x) => x[{}]))", expr(list), string(field)),
            None => format!("total({})", expr(list)),
        },
        Expr::Field(record, name, _) => format!("{}[{}]", expr(record), string(name)),
    }
}

/// A quoted JavaScript string.
fn string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            c if c.is_control() => out += &format!("\\u{:04x}", c as u32),
            c => out.push(c),
        }
    }
    out + "\""
}
