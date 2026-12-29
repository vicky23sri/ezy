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
  } catch (error) {
    console.error(`could not load ${url}:`, error);
    reflow(() => set(null));
  }
  flush();
}
// Sends a value as JSON, and says whether the server accepted it.
async function post(url, value, done) {
  let ok = false;
  try {
    const body = JSON.stringify(value);
    const response = await fetch(url, { method: "POST", headers: { "content-type": "application/json" }, body });
    if (!response.ok) throw new Error(`the server answered ${response.status}`);
    ok = true;
  } catch (error) {
    console.error(`could not send to ${url}:`, error);
  }
  done(ok);
}
// `saved` values live in this browser's storage. Storage can be blocked or
// full, and what is in it can be from an older version of the app.
const storageKey = (name) => `framly:${location.pathname}:${name}`;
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
  // Only a value that really changed is written, so the others keep following the code.
  let last = JSON.stringify(get());
  const save = () => {
    try {
      const text = JSON.stringify(get());
      if (text === last) return;
      localStorage.setItem(storageKey(name), text);
      last = text;
    } catch (error) {
      console.error(`could not save ${name}:`, error);
    }
  };
  // `.` means that a field of some record changed.
  for (const channel of [name, "."]) {
    if (!watchers.has(channel)) watchers.set(channel, new Set());
    watchers.get(channel).add(save);
  }
}
// `bind={item.field}`: an input box and one field of a record show the same thing.
function bindField(owner, el, names, record, field) {
  const number = typeof record()[field] === "number";
  if (number && !el.getAttribute("type")) el.type = "number";
  watch(owner, names, () => {
    const value = record()[field];
    if ((number ? el.valueAsNumber : el.value) !== value) el.value = value;
  });
  el.addEventListener("input", () => {
    // A half-typed number reads as NaN, so the last good value stays.
    if (number && Number.isNaN(el.valueAsNumber)) return;
    record()[field] = number ? el.valueAsNumber : el.value;
    reflow(() => {
      changed(`.${field}`);
      changed(".");
    });
    flush();
  });
}
// Rounded to 15 digits, so that 0.1 and 0.2 add up to 0.3.
const total = (list) => Number(list.reduce((sum, x) => sum + x, 0).toPrecision(15));
// Where the pointer is on the element: in pixels, or in a drawing's own units.
function pointerOn(e) {
  const el = e.currentTarget;
  const matrix = el instanceof SVGGraphicsElement && el.getScreenCTM();
  const at = matrix
    ? new DOMPoint(e.clientX, e.clientY).matrixTransform(matrix.inverse())
    : { x: e.clientX - el.getBoundingClientRect().x, y: e.clientY - el.getBoundingClientRect().y };
  return { x: Math.round(at.x * 100) / 100, y: Math.round(at.y * 100) / 100 };
}
// Follows the pointer while it is held down, then stays or returns.
function drag(el, back) {
  let x = 0;
  let y = 0;
  let from = null;
  el.style.touchAction = "none";
  el.style.cursor = "grab";
  el.addEventListener("dragstart", (e) => e.preventDefault());
  el.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || e.target.closest("button, input, textarea, select, a")) return;
    for (const running of el.getAnimations()) running.finish();
    el.setPointerCapture(e.pointerId);
    el.style.transition = "none";
    el.style.cursor = "grabbing";
    from = [e.clientX - x, e.clientY - y];
  });
  let moved = false;
  let start = null;
  el.addEventListener("pointerdown", (e) => {
    moved = false;
    start = [e.clientX, e.clientY];
  });
  // Letting go after a drag is not a click.
  el.addEventListener("click", (e) => moved && e.stopImmediatePropagation(), true);
  el.addEventListener("pointermove", (e) => {
    if (!from) return;
    moved ||= Math.hypot(e.clientX - start[0], e.clientY - start[1]) > 4;
    x = e.clientX - from[0];
    y = e.clientY - from[1];
    el.style.translate = `${x}px ${y}px`;
  });
  const release = () => {
    if (!from) return;
    from = null;
    el.style.cursor = "grab";
    if (!back) return;
    x = y = 0;
    // A small overshoot, like a spring.
    el.style.transition = motion ? "translate 0.5s cubic-bezier(0.3, 1.6, 0.5, 1)" : "none";
    el.style.translate = "";
  };
  el.addEventListener("pointerup", release);
  el.addEventListener("pointercancel", release);
}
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
// `%20` and the like, as written by the browser into an address.
function readable(part) {
  try {
    return decodeURIComponent(part);
  } catch {
    return part;
  }
}
// `name={value}` on a tag. The value may come from a server, so an address
// that would run code is left out.
const switches = new Set(["autofocus", "autoplay", "checked", "controls", "disabled", "hidden", "loop", "multiple", "muted", "open", "playsinline", "readonly", "required", "selected", "allowfullscreen", "formnovalidate", "inert", "novalidate", "reversed"]);
const addresses = new Set(["action", "data", "formaction", "href", "poster", "src", "xlink:href"]);
function attribute(el, given, value, pages) {
  const name = given.toLowerCase();
  if (switches.has(name)) {
    const on = truthy(value);
    el.toggleAttribute(name, on);
    if (name === "checked" || name === "selected" || name === "muted") el[name] = on;
    return;
  }
  let text = String(value);
  // Browsers ignore spaces and control characters inside a scheme.
  const bare = text.replace(/[\u0000-\u0020]/g, "").toLowerCase();
  const picture = name === "src" && el.tagName === "IMG" && bare.startsWith("data:image/");
  if (addresses.has(name) && /^(javascript|vbscript|data):/.test(bare) && !picture) {
    console.error(`${name} was left out, because it would run code: ${text}`);
    return el.removeAttribute(name);
  }
  const parts = text.split("/");
  const toPage = text.startsWith("/") && !text.startsWith("//") && pages.some((page) => {
    // A value that is empty or holds a `/` still stays inside the app.
    const fixed = page.slice(0, page.indexOf(":"));
    if (page.includes(":") && fixed.length > 1 && text.startsWith(fixed)) return true;
    const wanted = page.split("/");
    return wanted.length === parts.length && wanted.every((w, i) => (w.startsWith(":") ? parts[i] !== "" : w === parts[i]));
  });
  if (toPage) {
    text = `#${encodeURI(text)}`;
    if ((location.hash || '#/') === text) el.setAttribute("aria-current", "page");
    else el.removeAttribute("aria-current");
  }
  el.setAttribute(given, text);
  if (name !== "value") return;
  if (el.value !== text) el.value = text;
  // The options of a `<select>` may arrive after its value.
  if (el.tagName === "SELECT") {
    el.framlyWanted = text;
    el.framlyOptions ??= new MutationObserver(() => (el.value = el.framlyWanted));
    el.framlyOptions.observe(el, { childList: true, subtree: true });
  }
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
  const movers = motion ? [...document.querySelectorAll("[data-framly-move]")] : [];
  const before = movers.map((el) => [el, el.getBoundingClientRect()]);
  change();
  for (const [el, old] of before) {
    if (!el.isConnected) continue;
    el.framlyMoving?.cancel();
    const now = el.getBoundingClientRect();
    const x = old.x - now.x;
    const y = old.y - now.y;
    if (x || y) el.framlyMoving = el.animate({ transform: [`translate(${x}px, ${y}px)`, "none"] }, el.framlyMove);
  }
}
// Removes a part, after its `leave:` animations if it has any.
function drop(part) {
  undo(part);
  const all = nodes(part);
  const elements = all.filter((n) => n.nodeType === 1).flatMap((n) => [n, ...n.querySelectorAll("*")]);
  const leaving = motion ? elements.filter((el) => el.framlyLeave).map((el) => el.framlyLeave().finished) : [];
  const remove = () => all.forEach((n) => n.remove());
  if (!leaving.length) return remove();
  // While leaving it cannot be clicked, and lists leave it where it is.
  for (const node of all) {
    node.framlyGone = true;
    node.inert = true;
  }
  Promise.allSettled(leaving).then(() => reflow(remove));
}
function when(owner, names, anchor, test, make) {
  let part = null;
  let shown;
  owner.push(() => part && undo(part));
  watch(owner, names, () => {
    const now = test();
    // A different truthy answer, such as another `:id`, starts the part afresh.
    if (part && now !== shown) {
      drop(part);
      part = null;
    }
    if (now && !part) {
      shown = now;
      part = block(make);
      anchor.before(part.content);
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
        while (next?.framlyGone) next = next.nextSibling;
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
    /// Inside `<svg>`.
    in_svg: bool,
}

pub fn javascript(app: &App, kinds: Kinds) -> String {
    let mut out = Output {
        js: String::from("// Generated by framly. Do not edit.\n\"use strict\";\n(() => {\n"),
        states: app.states.iter().map(|s| s.name.clone()).collect(),
        lists: kinds.lists.clone(),
        numbers: kinds.numbers.clone(),
        keyframes: app.keyframes.iter().map(|k| (k.name.clone(), frames(k))).collect(),
        pages: app.pages.clone(),
        next_id: 0,
        in_svg: false,
    };
    out.js += RUNTIME;
    if let Some(title) = &app.title {
        out.js += &format!("document.title = {};\n", string(title));
    }
    for state in &app.states {
        let (name, start) = (&state.name, expr(&state.value));
        if name == ROUTE {
            // Fixed addresses are tried before ones with a `:name`.
            let mut sorted: Vec<&String> = app.pages.iter().collect();
            sorted.sort_by_key(|page| params(page).count());
            let pages: Vec<String> = sorted.iter().map(|p| string(p)).collect();
            out.js += &format!(
                "const pages = [{}];\n// `#/about` is the page at `/about`. Other `#` links jump within a page.\n// Gives the page and what each `:name` in its address stands for.\nconst address = (now) => {{\n  const path = location.hash.slice(1);\n  if (path && !path.startsWith(\"/\")) return [now, {{}}];\n  const given = (path || \"/\").split(\"/\");\n  for (const page of pages) {{\n    const wanted = page.split(\"/\");\n    if (wanted.length !== given.length || !wanted.every((w, i) => (w.startsWith(\":\") ? given[i] !== \"\" : w === given[i]))) continue;\n    const values = {{}};\n    wanted.forEach((w, i) => w.startsWith(\":\") && (values[w.slice(1)] = readable(given[i])));\n    return [page, values];\n  }}\n  return [\"/\", {{}}];\n}};\nlet s_{name} = \"/\";\n{{\n  const [page, values] = address(s_{name});\n  s_{name} = page;\n{}}}\n",
                pages.join(", "),
                route_params(app).iter().map(|p| format!("  if ({} in values) s_{p} = values[{}];\n", string(p), string(p))).collect::<String>()
            );
            continue;
        }
        // Worked out below, once there is something to watch with.
        if state.computed {
            out.js += &format!("let s_{name};\n");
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
    // Before the page, which may `send` while it is first drawn.
    let mut bound = Vec::new();
    bound_names(&app.view, &mut bound);
    for post in &app.posts {
        let name = &post.name;
        // What an input shows can be retyped while the reply is on its way.
        let mut kept = Vec::new();
        let then = out.apply(&freeze(&post.then, &bound, &mut kept));
        let keep: String = kept.iter().map(|n| format!("const s_{n}$was = s_{n};\n  ")).collect();
        let (loading, failed) = (format!("{name}$loading"), format!("{name}$failed"));
        let status = redraw(&[loading.clone(), failed.clone()]);
        // How many are still on their way, so `loading` stays on until the last answers.
        out.js += &format!(
            "let waiting${name} = 0;\nfunction send${name}(body) {{\n  {keep}waiting${name} += 1; s_{loading} = 1; s_{failed} = 0; {status}\n  post({}, body, (ok) => {{\n    waiting${name} -= 1; s_{loading} = Number(waiting${name} > 0); if (!ok) s_{failed} = 1;\n    reflow(() => {{ if (ok) {{ {then}}} {status}}});\n    flush();\n  }});\n}}\n",
            string(&post.url),
        );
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
    // Before the page, so that each is up to date when something shows it.
    for state in app.states.iter().filter(|s| s.computed) {
        out.js += &format!(
            "watch(root, {}, () => {{ s_{} = {}; changed({}); }});\n",
            out.reads(&state.value),
            state.name,
            expr(&state.value),
            string(&state.name)
        );
    }
    let place = Place { parent: "page".into(), owner: "root".into(), wait_ms: 0, wait_js: None, stagger_ms: 0 };
    for node in &app.view {
        out.node(node, &place);
    }
    out.js += "document.body.replaceChildren(page);\nflush();\n";
    if !app.pages.is_empty() {
        out.js += "document.documentElement.removeAttribute(\"data-framly-away\");\n";
    }
    if !app.pages.is_empty() {
        let update: String = route_params(app)
            .iter()
            .map(|p| {
                let key = string(p);
                format!("  if ({key} in values && values[{key}] !== s_{p}) {{ s_{p} = values[{key}]; redo.push({key}); }}\n")
            })
            .collect();
        out.js += &format!(
            "addEventListener(\"hashchange\", () => {{\n  const [page, values] = address(s_{ROUTE});\n  const redo = [];\n{update}  if (page !== s_{ROUTE}) {{ s_{ROUTE} = page; redo.unshift({}); }}\n  if (!redo.length) return;\n  reflow(() => redo.forEach(changed));\n  flush();\n  scrollTo(0, 0);\n}});\n",
            string(ROUTE)
        );
    }
    for timer in &app.timers {
        let code = out.apply(&timer.actions);
        let start = if timer.repeats { "setInterval" } else { "setTimeout" };
        out.js += &format!("{start}(() => {{ reflow(() => {{ {code}}}); flush(); }}, {});\n", timer.ms);
    }
    for state in &app.states {
        if let Some(load) = &state.load {
            out.js += &format!(
                "fill({}, (x) => {}, (items) => {{ if (items) s_{name} = items; s_{name}$loading = 0; s_{name}$failed = Number(!items); for (const n of [{}, {}, {}]) changed(n); }});\n",
                string(load),
                fits(state.of.as_ref()),
                string(&state.name),
                string(&format!("{}$loading", state.name)),
                string(&format!("{}$failed", state.name)),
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
        // A record's field can change by itself, so reading one watches it too.
        fields_in(value, &mut names);
        names.dedup();
        let quoted: Vec<String> = names.iter().map(|n| string(n)).collect();
        format!("[{}]", quoted.join(", "))
    }

    /// The `:name`s of the page that this condition shows.
    fn page_keys<'a>(&self, condition: &'a Expr) -> Vec<&'a str> {
        match condition {
            Expr::Binary(left, Op::Eq, right, _) => match (&**left, &**right) {
                (Expr::Name(name, _), Expr::Str(path)) if name == ROUTE => params(path).collect(),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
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
                    let mut reads = self.reads(condition);
                    let mut test = format!("{not}truthy({})", expr(condition));
                    // A page at `/users/:id` is built again for each `id`.
                    let keys = self.page_keys(condition);
                    if !keys.is_empty() {
                        let values: Vec<String> = keys.iter().map(|k| format!("s_{k}")).collect();
                        test = format!("{test} && JSON.stringify([{}])", values.join(", "));
                        let names: Vec<String> = std::iter::once(ROUTE).chain(keys).map(string).collect();
                        reads = format!("[{}]", names.join(", "));
                    }
                    self.js += &format!("when({owner}, {reads}, {anchor}, () => {test}, ({content}, {inner}) => {{\n");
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
        if let Some((name, field)) = target.split_once('.') {
            // The box follows both the field and which record `name` is.
            let mut reads = vec![name.to_string()];
            reads.retain(|n| self.states.contains(n));
            reads.push(format!(".{field}"));
            let reads: Vec<String> = reads.iter().map(|n| string(n)).collect();
            self.js += &format!("bindField({}, {id}, [{}], () => s_{name}, {});\n", place.owner, reads.join(", "), string(field));
            return;
        }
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
    /// The changes, followed by redrawing what they changed.
    fn apply(&self, actions: &[Action]) -> String {
        let mut targets = Vec::new();
        match actions {
            // Nothing to redraw or save unless the condition holds.
            [only] if only.op == Assign::If => {
                let body = self.changes(&only.body, &mut targets);
                format!("if (truthy({})) {{ {body}{}}} ", expr(&only.value), redraw(&targets))
            }
            _ => {
                let body = self.changes(actions, &mut targets);
                format!("{body}{}", redraw(&targets))
            }
        }
    }

    fn changes(&self, actions: &[Action], targets: &mut Vec<String>) -> String {
        let mut code = String::new();
        for action in actions {
            let (target, value) = (&action.target, expr(&action.value));
            if action.op == Assign::If {
                let body = self.changes(&action.body, targets);
                code += &format!("if (truthy({value})) {{ {body}}} ");
                continue;
            }
            if action.op == Assign::Send {
                code += &format!("send${target}({value}); ");
                continue;
            }
            // A record is edited in place, so it stays the same one in every list.
            if let Some((name, field)) = target.split_once('.') {
                let sign = match action.op {
                    Assign::Add => "+=",
                    Assign::Sub => "-=",
                    _ => "=",
                };
                code += &format!("s_{name}[{}] {sign} {value}; ", string(field));
                // `.` is for `saved`, which has to store the record again.
                for channel in [format!(".{field}"), ".".to_string()] {
                    if !targets.contains(&channel) {
                        targets.push(channel);
                    }
                }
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
                Assign::If | Assign::Send => unreachable!("handled above"),
            };
            code.push(' ');
            if !targets.contains(target) {
                targets.push(target.clone());
            }
        }
        code
    }

    fn element(&mut self, element: &Element, place: &Place) {
        let id = self.id();
        // Drawings need their own kind of element.
        let outer = self.in_svg;
        self.in_svg |= element.tag == "svg";
        let create = match self.in_svg {
            true => "createElementNS(\"http://www.w3.org/2000/svg\", ",
            false => "createElement(",
        };
        self.js += &format!("const {id} = document.{create}{});\n", string(&element.tag));
        if element.tag == "foreignObject" {
            self.in_svg = false;
        }
        for (name, value) in &element.attrs {
            let to_page = element.tag == "a" && name == "href" && self.pages.iter().any(|page| path_matches(page, value));
            if !to_page {
                self.js += &format!("{id}.setAttribute({}, {});\n", string(name), string(value));
                // On an element made by script the attribute alone does not mute, and only muted video may start by itself.
                if name == "muted" {
                    self.js += &format!("{id}.muted = true;\n");
                }
                continue;
            }
            // The link to the page being shown is marked, so it can be styled.
            let mut reads = vec![string(ROUTE)];
            let test = match self.pages.contains(value) {
                true => format!("s_{ROUTE} === {}", string(value)),
                // One of many addresses of a page such as `/users/:id`.
                false => {
                    let pattern = self.pages.iter().find(|page| path_matches(page, value)).expect("it matched above");
                    reads.extend(params(pattern).map(string));
                    format!("location.hash === encodeURI({})", string(&format!("#{value}")))
                }
            };
            self.js += &format!(
                "{id}.setAttribute(\"href\", {});\nwatch({}, [{}], () => {{ if ({test}) {id}.setAttribute(\"aria-current\", \"page\"); else {id}.removeAttribute(\"aria-current\"); }});\n",
                string(&format!("#{value}")),
                place.owner,
                reads.join(", ")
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

        // After the children, so that `value` on a `<select>` finds its option.
        for (name, value) in &element.live {
            let mut reads = Vec::new();
            names_in(value, &mut reads);
            reads.retain(|n| self.states.contains(n));
            fields_in(value, &mut reads);
            // A link to a page also shows whether that page is the current one.
            let link = name == "href" && !self.pages.is_empty();
            if link {
                reads.push(ROUTE.to_string());
                reads.extend(self.pages.iter().flat_map(|page| params(page)).map(str::to_string));
            }
            reads.sort();
            reads.dedup();
            let reads: Vec<String> = reads.iter().map(|n| string(n)).collect();
            let apply = format!("attribute({id}, {}, {}, {})", string(name), expr(value), if link { "pages" } else { "[]" });
            self.js += &format!("watch({}, [{}], () => {{ {apply}; }});\n", place.owner, reads.join(", "));
            // A click ticks a box by itself; put it back to what the value says.
            if name.eq_ignore_ascii_case("checked") {
                self.js += &format!("{id}.addEventListener(\"change\", () => {apply});\n");
            }
        }

        if let Some((target, _)) = &element.bind {
            self.bind(&id, element, target, place);
        }

        for (event, actions) in &element.events {
            let code = self.apply(actions);
            // Enter that only confirms an input method's suggestion is not a press.
            let (name, args, guard) = match event.as_str() {
                "enter" => ("keydown", "e", "if (e.key !== \"Enter\" || e.isComposing) return; "),
                "hover" => ("pointerenter", "", ""),
                "leave" => ("pointerleave", "", ""),
                "move" => ("pointermove", "e", "const s_pointer = pointerOn(e); "),
                // Sending a form would otherwise load the page again.
                "submit" => ("submit", "e", "e.preventDefault(); "),
                other => (other, "", ""),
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
                "{id}.framlyLeave = () => {id}.animate({}, {{ duration: {}, delay: {}, easing: {}, direction: \"reverse\", fill: \"both\" }});\n",
                keyframes_of(&step.kind, &self.keyframes),
                step.duration_ms,
                step.delay_ms,
                string(&step.easing)
            );
        }
        if let Some(back) = element.drag {
            self.js += &format!("drag({id}, {back});\n");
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
                "{id}.dataset.framlyMove = \"\";\n{id}.framlyMove = {{ duration: {}, delay: {}, easing: {}, fill: \"backwards\" }};\n",
                step.duration_ms,
                step.delay_ms,
                string(&step.easing)
            );
        }
        self.in_svg = outer;
    }
}

/// The states that an input box shows.
fn bound_names(nodes: &[Node], names: &mut Vec<String>) {
    for node in nodes {
        match node {
            Node::Element(element) => {
                names.extend(element.bind.iter().map(|(name, _)| name.clone()).filter(|name| !name.contains('.')));
                bound_names(&element.children, names);
            }
            Node::If(_, shown, hidden) => {
                bound_names(shown, names);
                bound_names(hidden, names);
            }
            Node::Each { body, .. } | Node::Component(_, body) => bound_names(body, names),
            Node::Text(_) | Node::Value(_) => {}
        }
    }
}

/// `then` for a reply: it reads each input as it was when sent, and leaves
/// alone one that has been typed in since. `kept` gets the names to remember.
fn freeze(actions: &[Action], bound: &[String], kept: &mut Vec<String>) -> Vec<Action> {
    let mut out = Vec::new();
    for action in actions {
        let mut next = action.clone();
        next.value = was(&action.value, bound, kept);
        next.body = freeze(&action.body, bound, kept);
        if bound.contains(&action.target) {
            let pos = action.pos;
            let now = Expr::Name(action.target.clone(), pos);
            let before = was(&now, bound, kept);
            let unchanged = Expr::Binary(Box::new(now), Op::Eq, Box::new(before), pos);
            next = Action { target: String::new(), op: Assign::If, value: unchanged, body: vec![next], pos };
        }
        out.push(next);
    }
    out
}

/// The expression with each input's state replaced by what it held when sent.
fn was(value: &Expr, bound: &[String], kept: &mut Vec<String>) -> Expr {
    let mut go = |part: &Expr| Box::new(was(part, bound, kept));
    match value {
        Expr::Number(_) | Expr::Str(_) => value.clone(),
        Expr::Name(name, pos) if bound.contains(name) => {
            if !kept.contains(name) {
                kept.push(name.clone());
            }
            Expr::Name(format!("{name}$was"), *pos)
        }
        Expr::Name(..) => value.clone(),
        Expr::Binary(left, op, right, pos) => Expr::Binary(go(left), *op, go(right), *pos),
        Expr::Negate(inner, pos) => Expr::Negate(go(inner), *pos),
        Expr::Not(inner) => Expr::Not(go(inner)),
        Expr::List(items, pos) => Expr::List(items.iter().map(|i| *go(i)).collect(), *pos),
        Expr::Record(fields, pos) => Expr::Record(fields.iter().map(|(n, v)| (n.clone(), *go(v))).collect(), *pos),
        Expr::Field(record, name, pos) => Expr::Field(go(record), name.clone(), *pos),
        Expr::Sum(list, field, pos) => Expr::Sum(go(list), field.clone(), *pos),
        Expr::Count(list, pos) => Expr::Count(go(list), *pos),
        Expr::Choose(condition, yes, no, pos) => Expr::Choose(go(condition), go(yes), go(no), *pos),
    }
}

/// Redraw only after every change is made.
fn redraw(targets: &[String]) -> String {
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

/// Each `:name` used in some address, once.
fn route_params(app: &App) -> Vec<&str> {
    let mut names: Vec<&str> = app.pages.iter().flat_map(|page| params(page)).collect();
    names.sort();
    names.dedup();
    names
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
        Expr::Negate(inner, _) | Expr::Not(inner) => names_in(inner, names),
        Expr::Binary(left, _, right, _) => {
            names_in(left, names);
            names_in(right, names);
        }
        Expr::List(items, _) => items.iter().for_each(|item| names_in(item, names)),
        Expr::Record(fields, _) => fields.iter().for_each(|(_, value)| names_in(value, names)),
        Expr::Field(record, _, _) => names_in(record, names),
        Expr::Sum(list, _, _) | Expr::Count(list, _) => names_in(list, names),
        Expr::Choose(condition, yes, no, _) => [condition, yes, no].iter().for_each(|part| names_in(part, names)),
        Expr::Number(_) | Expr::Str(_) => {}
    }
}

/// The channel, such as `.done`, of each record field an expression reads.
fn fields_in(value: &Expr, channels: &mut Vec<String>) {
    match value {
        Expr::Field(record, field, _) => {
            channels.push(format!(".{field}"));
            fields_in(record, channels);
        }
        Expr::Sum(list, field, _) => {
            channels.extend(field.iter().map(|field| format!(".{field}")));
            fields_in(list, channels);
        }
        Expr::Negate(inner, _) | Expr::Not(inner) | Expr::Count(inner, _) => fields_in(inner, channels),
        Expr::Choose(condition, yes, no, _) => [condition, yes, no].iter().for_each(|part| fields_in(part, channels)),
        Expr::Binary(left, _, right, _) => {
            fields_in(left, channels);
            fields_in(right, channels);
        }
        Expr::List(items, _) => items.iter().for_each(|item| fields_in(item, channels)),
        Expr::Record(fields, _) => fields.iter().for_each(|(_, value)| fields_in(value, channels)),
        Expr::Number(_) | Expr::Str(_) | Expr::Name(..) => {}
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
        Expr::Not(inner) => format!("Number(!truthy({}))", expr(inner)),
        Expr::Binary(left, op, right, _) => {
            let (left, right) = (expr(left), expr(right));
            let compare = match op {
                Op::And => return format!("Number(truthy({left}) && truthy({right}))"),
                Op::Or => return format!("Number(truthy({left}) || truthy({right}))"),
                Op::Add => return format!("({left} + {right})"),
                Op::Sub => return format!("({left} - {right})"),
                Op::Mul => return format!("({left} * {right})"),
                Op::Div => return format!("({left} / {right})"),
                Op::Rem => return format!("({left} % {right})"),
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
        Expr::Count(list, _) => format!("{}.length", expr(list)),
        Expr::Choose(condition, yes, no, _) => format!("(truthy({}) ? {} : {})", expr(condition), expr(yes), expr(no)),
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
