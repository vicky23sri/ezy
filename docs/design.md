# Ezy: a small frontend language, compiler written in Rust

**Goal:** write a `.ezy` file and get a working page, with no hooks or `setState`.
**First version:** a counter that runs in your browser. Routing and server rendering come later.
**Location:** `/home/muni/vignesh/ezy` ("Ezy" is a temporary name).

## System design
`app.ezy` → lexer → parser → syntax tree → checker → code generator → `app.js` + `index.html`

- **Lexer:** splits the text into tokens.
- **Parser:** reads `state`, `view`, tags, `{values}` and `on:click` into a tree.
- **Checker:** reports unknown names and unclosed tags, with line and column.
- **Code generator:** writes plain JavaScript that updates only the text that uses a changed value. No virtual DOM.
- **CLI:** `ezy build app.ezy` writes the output to `dist/`.

Folders: `src/` (one file per part), `examples/counter.ezy`, `tests/`, `docs/design.md`.

## Steps
1. Check that Rust is installed. If it is missing, ask you before installing it.
2. Create the folders and a Cargo project, and save this design in `docs/design.md`.
3. Compile plain HTML tags into a page. Check: the heading shows in the browser.
4. Add `state` and `{count}`. Check: the starting value shows.
5. Add `on:click` with simple updates such as `count += 1`. Check: the number goes up.
6. Add clear error messages and tests for each part.
7. Write a short README on how to run it.

## Animation (a main feature)
Write it on the tag, for example `<h1 animate:fade>` or `<div animate:slide={0.3s}>`.
The compiler turns it into CSS and the browser's Web Animations API, with no extra library.

- **A1, right after step 5:** `fade`, `slide`, `scale`, `rotate`, with duration, delay and easing.
- **A2:** triggers: on load, hover, click and scroll into view.
- **A3:** your own keyframes, sequences and staggering.
- **A4, after `if` and lists:** enter, leave and reorder animations.
- **A5:** springs, drag gestures, SVG and page transitions.

Honest scope: "all animation" is too big for one release. A1–A5 cover common UI effects; 3D and canvas are left out.

## Later, each planned separately
`if` and lists, then components, then a dev server with auto reload, then routing.

## Limits of the first version
One component, numbers and text only, and no speed claim until we measure it.
