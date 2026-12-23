# Ezy

A small frontend language with a compiler written in Rust. "Ezy" is a temporary name.

## Run the example

    cargo run -- dev examples/counter.ezy

Open http://127.0.0.1:3000. Saving the file reloads the page, and mistakes are shown on it.
Add a port number at the end if 3000 is busy. To write the files to `dist/` instead:

    cargo run -- build examples/counter.ezy

## The language

    state count = 0

    view {
      <h1 animate:fade>Clicked {count} times</h1>
      <button on:click={count += 1}>Add</button>
    }

- `state name = value` holds a number or text.
- `{value}` shows it; `+` and `-` work.
- `on:click={name += 1}` changes it. `=` and `-=` work too.
- `animate:fade`, `slide`, `scale` or `rotate` adds an animation.
  Options: `{0.3s delay 0.1s ease-out hover}`. Skipped if the system asks for reduced motion.
- The trigger is `load` (default), `hover`, `click`, or `scroll` (plays once, when first seen).
  A tag can have one animation per trigger.
- `slide`, `scale` and `rotate` do nothing on inline tags such as `<span>`.

### `if` and lists

    state open = 0
    state items = ["One", "Two"]

    view {
      <button on:click={open = 1 - open}>Toggle</button>
      {#if open} <p>Hello</p> {/if}
      {#each items as item}
        <li on:click={items -= item}>{item}</li>
      {/each}
      <button on:click={items += "Three"}>Add</button>
    }

- `#if` takes a number: `0` hides, anything else shows.
- A click does one change for now.
- A list holds only numbers or only text. `[]` starts as a list of text.
- `+=` adds to the end. `-=` removes every matching item. `=` replaces the list.
- On a tag with `animate:stagger`, list items that appear together are staggered too.

### Leaving and moving

    <li animate:slide leave:fade={0.3s} animate:move={0.3s}>{item}</li>

- `leave:` works inside `#if` and `#each`. It plays the animation backwards, then removes the element.
  It takes a time, `delay` and easing, but no `then` or trigger.
- `animate:move` glides the element to its new place after a click changes the page.
- If something is shown again while it is still leaving, both are visible for a moment.

### Your own animations

    animation pop {
      from "scale: 0.5; opacity: 0"
      70%  "scale: 1.1"
      to   "scale: 1; opacity: 1"
    }

- Use it like a built-in one: `animate:pop={0.5s}`.
- Sequence: `animate:fade={0.3s then pop 0.5s delay 0.1s}`. Each step starts after the one before.
  Between and after steps the element shows its normal style, so end a step where the next begins.
- Stagger: `<ul animate:stagger={0.1s}>` starts each child tag's `load` or `scroll` animation
  0.1s after the one before.

## Not supported yet

`else`, components, changing attributes, other events, HTML entities such as `&amp;`,
and SVG.

## Test

    cargo test

The plan is in [docs/design.md](docs/design.md).
