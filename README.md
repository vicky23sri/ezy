# Framly

A small frontend language with a compiler written in Rust.

## Run the example

    cargo run -- dev examples/counter.framly

Open http://127.0.0.1:3000. Saving the file reloads the page, and mistakes are shown on it.
Add a port number at the end if 3000 is busy. To write the files to `dist/` instead:

    cargo run -- build examples/counter.framly

## The language

    state count = 0

    view {
      <h1 animate:fade>Clicked {count} times</h1>
      <button on:click={count += 1}>Add</button>
    }

- `state name = value` holds a number or text.
- `{value}` shows it; `+` and `-` work.
- `on:click={name += 1}` changes it. `=` and `-=` work too.
- `animate:fade`, `slide`, `scale`, `rotate` or `flip` (a turn in 3D) adds an animation.
  Options: `{0.3s delay 0.1s ease-out hover}`. Skipped if the system asks for reduced motion.
- The trigger is `load` (default), `hover`, `click`, or `scroll` (plays once, when first seen).
  A tag can have one animation per trigger.
- `slide`, `scale`, `rotate` and `flip` do nothing on inline tags such as `<span>`.
- `animate:tilt` leans a box in 3D under the pointer; `animate:tilt={25deg}` leans further (1 to 45,
  normally 10). It sets the tag's `transform` and `transition`, replacing your own on that tag.
  See `examples/3d.framly`.

### Inputs and several changes

    state draft = ""
    state items = []

    view {
      <input bind={draft}>
      <button on:click={items += draft, draft = ""}>Add</button>
      {#each items as item} <li>{item}</li> {/each}
    }

- `bind={name}` works on `<input>` and `<textarea>`. A number state gives a number box.
- Separate several changes with `,`. They run in order, then the page updates.

### Loading data

    load fruits = "fruits.json"
    load scores = "scores.json" as numbers

- The server must answer with a JSON list: of text, of numbers for `as numbers`, or of records for
  `as {name, age: number}`. Each record needs those fields, and may have others.
- The list is empty until it arrives. If loading fails it stays empty, and the browser console says why.
- Put your own files in a `public` folder beside the main `.framly` file. `framly dev` serves them and
  `framly build` copies them into `dist/`. Refresh the page after changing one.
- Loading needs a server, so it does not work when `dist/index.html` is opened as a file.
- Another website's address works only if that site allows it (CORS).

### Tab title

    title "My app"

### Pages

    view {
      <nav> <a href="/">Home</a> <a href="/about">About</a> </nav>
      <pages />
    }
    page "/" { <h1>Home</h1> }
    page "/about" { <h1>About</h1> }

- `<pages />` says where the current page goes. Without a `view`, the pages are the whole app.
- One page needs the address `/`. An unknown address shows it.
- Links between pages switch without reloading, and Back works. The address bar shows `#/about`,
  so it also works as plain files.
- The link to the current page gets `aria-current="page"`; style it with `a[aria-current]`.
- A link to a page that does not exist is an error.
- State at the top is kept when you switch. State inside a component on a page starts again.
- Pages have fixed addresses: there is no `/users/5` yet.

See `examples/pages.framly`.

An address can have a part that changes. It becomes a text value to use on that page:

```
page "/users/:id" {
  <h1>User {id}</h1>
}
```

`<a href="/users/5">` leads there. A fixed address such as `/users/new` wins over `/users/:id`.

`not` and brackets work in conditions: `{#if not (done or hidden)}`. `not` covers one comparison, so `not a == b` means `not (a == b)`.

An attribute can follow a value:

```
<button disabled={draft == ""}>Add</button>
<input type="checkbox" checked={task.done} on:click={task.done = not task.done}>
<img src={photo}>
<a href={"/users/" + user.id}>{user.name}</a>
```

`disabled`, `checked`, `hidden` and the like are on while the value counts as true. An address that would run code, such as `javascript:...`, is left out.

### Events, dragging and drawings

`on:click`, `on:dblclick`, `on:hover`, `on:leave`, `on:move`, `on:input`, `on:change`, `on:focus`, `on:blur`, `on:submit` and `on:enter` (the Enter key). Inside `on:move`, `pointer.x` and `pointer.y` say where the pointer is on that element, in pixels, or in the drawing's own units on SVG:

```
<div on:move={x = pointer.x, y = pointer.y}></div>
<div animate:drag>Drag me anywhere</div>
<div animate:drag={back}>I spring back</div>

<svg viewBox="0 0 100 100">
  <circle cx={x} cy={y} r="8" />
</svg>
```

### Springs and ready-made HTML

`animate:scale={0.6s spring}` goes a little past the end and settles.

`framly build` also writes the first screen into `index.html`, from the starting values, so it can be read before any JavaScript runs. It is not server rendering: saved and loaded data appear once the script runs.

### Loading, failing, counting and choosing

    {#if loading(users)} <p>Loading</p>
    {:else if failed(users)} <p>Could not load users.</p>
    {:else} <p>{count(users)} users</p>
    {/if}

- `loading(name)` is 1 until a `load` list arrives or fails; `failed(name)` is 1 if it did not arrive.
  Both work at the top of the app, not inside a component.
- `count(list)` is the number of items.
- `{if paid: "Paid" else "Unpaid"}` picks a value. Both must be numbers, or both text.

### Arithmetic and computed values

    state price = 4
    state quantity = 3
    computed total = price * quantity

- `*`, `/` and `%` (remainder) work on numbers and go before `+` and `-`. Brackets change the order.
  Dividing by zero shows `Infinity`, as JavaScript does.
- `computed name = ...` is worked out again when what it uses changes. It gives a number or text, uses
  only names declared above it, and cannot be changed or bound. It works at the top of the app only.

### Sending data and timers

    post save = "api/tasks" then draft = ""
    every 1s: seconds += 1
    after 3s: message = ""

    view {
      <form on:submit={if draft: send save {title: draft}}>
        <input bind={draft}>
        <button disabled={loading(save)}>Add</button>
      </form>
      {#if failed(save)} <p>Could not save.</p> {/if}
    }

- `send name value` posts the value as JSON to the address of that `post`. The reply's content is not read.
- What follows `then` runs only if the server accepted it, so a draft survives a failure. It reads
  each bound input as it was when sent, and does not change one that was typed in since.
- `loading(name)` is 1 while anything is on its way; `failed(name)` is 1 after a refusal, until the next `send`.
- `every` repeats and `after` runs once. Times are `ms` or `s`, from 10ms to 600s. They start with the page.
- `framly dev` answers every post with an error, so sending needs your own server.

### Totals

    <p>Total: {sum(expenses.price)}</p>

- `sum(list)` adds a list of numbers; `sum(list.field)` adds one number field of each record.
- It updates when the list changes. An empty list gives 0.

### Saving data

    saved expenses = [] as {name, price: number}

- `saved` works like `state`, and the browser remembers the value after a refresh.
- It is kept in this browser only (`localStorage`), not on a server.
- It works at the top of the app, not inside a component.
- If you change what the value holds, such as adding a record field, the old data no longer fits:
  the app starts from the new starting value, and the next change replaces the old data.
- Two open tabs do not update each other.
- Do not save passwords or other secrets this way.

### Records

    load users = "users.json" as {name, age: number}
    state team = [] as {name, age: number}

    view {
      {#each users as user}
        <p on:click={team += user}>{user.name}, {user.age}</p>
      {/each}
      <button on:click={team += {name: "Ann", age: 30}}>Add Ann</button>
    }

- A record holds text and numbers. Read a field with `.`, as in `user.name`.
- Remove one with its item name: `users -= user`.

A field can be changed, in a record state or in the item of a list:

```
{#each tasks as task}
  <li class:done={task.done} on:click={task.done = 1 - task.done}>{task.title}</li>
  <input bind={task.title}>
{/each}
```

`=`, `+=` and `-=` work, and `bind` follows the field both ways. The record stays the same one, so a record held by two lists changes in both. After a reload, `saved` lists hold separate copies.

### Components

    component Item(name) {
      state done = 0

      view {
        <li>
          <span on:click={done = 1 - done}>{name}</span>
          {#if done} (done) {/if}
          <button on:click={emit remove}>x</button>
        </li>
      }
    }

    view {
      {#each items as item}
        <Item name={item} on:remove={items -= item} />
      {/each}
    }

- A component name starts with a capital letter. Inputs go in `( )`.
- Each copy has its own `state`. It sees only its inputs and that state.
- Inputs update when the parent's values change, and cannot be changed from inside.
- `emit name` runs what the parent wrote in `on:name`.
- `<slot />` marks where the content between a component's tags goes. That content uses the parent's
  names. A `Card` with `<slot />` in its view is used as `<Card><p>Milk</p></Card>`.
- To keep one in its own file, write `use "parts/item.framly"` at the top. The path starts from the file
  that has the `use`. A used file may hold components, styles and animations, but no `state` or `view`.
  Its components, styles and animations are shared with the whole app.

### Enter key and styling

    style {
      .card { padding: 1rem; }
    }

    view {
      <div class="card"><input bind={draft} on:enter={items += draft, draft = ""}></div>
    }

- `on:enter` runs when Enter is pressed in an `<input>`.
- `style { ... }` takes ordinary CSS, which applies to the whole page.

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

- `#if` hides for `0`, blank text and an empty list. `{:else}` shows the other case.
- `and` and `or` join conditions, as in `{#if name and price > 0}`. `and` is done first; there are no
  brackets.
- An event can have a condition: `on:enter={if name and price > 0: total += price, name = ""}`.
  It is checked once, and covers every change after it.
- `{:else if x}` checks another value.
- `==` and `!=` compare two numbers or two texts; `<`, `>`, `<=`, `>=` compare numbers.
  A comparison is 1 when true and 0 when false.
- `class:done={x}` puts the class `done` on a tag while `x` counts as true.
- Adding blank text to a list does nothing.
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

### Your own JavaScript

```
js "effects.js"

view {
  <h1 use:glow>Hello</h1>
  <p use:countTo={total}></p>
}
```

The file goes in the `public` folder beside your app. It is a normal JavaScript module, so it can `import` libraries such as GSAP or Three.js. Framly calls the exported function of the same name with the element once it is on the page:

```js
export function glow(element, value) {
  // start something
  return () => { /* stop it: the element is being removed */ };
}
```

For a `use:name={value}` that should follow changes, return `{ update(value) {}, destroy() {} }` instead. Framly does not check your JavaScript: a mistake in the file, or a library that cannot be downloaded, stops the page from starting. See `examples/javascript.framly`.

## Not supported yet

Named slots, HTML entities such as `&amp;`,
and keyboard events other than Enter.

## Test

    cargo test

The plan is in [docs/design.md](docs/design.md).
