use framly::compile;

fn error(source: &str) -> String {
    compile(source).unwrap_err().to_string()
}

#[test]
fn plain_tags() {
    let js = compile("view { <h1 class=\"title\">Hello <b>you</b></h1> }").unwrap();
    assert!(js.contains("createElement(\"h1\")"));
    assert!(js.contains("setAttribute(\"class\", \"title\")"));
    assert!(js.contains("append(\"Hello \")"), "{js}");
}

#[test]
fn click_updates_only_what_reads_the_state() {
    let js = compile("state a = 0 state b = 0 view { <p>{a}</p><p>{b}</p><button on:click={a += 1}>+</button> }").unwrap();
    assert!(js.contains("s_a += 1; changed(\"a\");"), "{js}");
    assert!(js.contains("watch(root, [\"b\"]"), "{js}");
}

#[test]
fn animation_options() {
    let js = compile("view { <p animate:fade={300ms delay 0.2s linear}>x</p> }").unwrap();
    assert!(js.contains("duration: 300, delay: 200, easing: \"linear\""), "{js}");
}

#[test]
fn errors_say_where_and_why() {
    assert_eq!(error("view {\n  <h1>Hi\n}"), "line 2, column 3: `<h1>` is never closed");
    assert!(error("view { <p></div> }").contains("expected `</p>`"));
    assert!(error("view { {nope} }").contains("unknown name `nope`"));
    assert!(error("state a = 0 view { <p on:click={a = \"x\"}></p> }").contains("between number, text and list"));
    assert!(error("view { <p animate:spin></p> }").contains("unknown animation `spin`"));
    assert!(error("state a = 0").contains("no `view"));
}

#[test]
fn broken_input_is_an_error_not_a_crash() {
    let source = "state a = 0 view { <p animate:fade={1s} on:click={a += 1}>{a}</p> }";
    for end in 0..source.len() {
        let _ = compile(&source[..end]);
    }
}

#[test]
fn animation_triggers() {
    let js = compile("view { <p animate:fade={scroll} animate:scale={hover} animate:rotate={click}>x</p> }").unwrap();
    assert!(js.contains("IntersectionObserver"), "{js}");
    assert!(js.contains("\"pointerenter\""), "{js}");
    assert!(js.contains("addEventListener(\"click\""), "{js}");
    assert!(error("view { <p animate:fade animate:scale={load}></p> }").contains("same trigger"));
    assert!(error("view { <p animate:fade={hover click}></p> }").contains("only one trigger"));
}

#[test]
fn own_keyframes_and_sequences() {
    let js = compile("view { <p animate:pop={0.2s then fade 0.3s delay 0.1s}>x</p> } animation pop { from \"background-color: red\" 50% \"scale: 2\" to \"scale: 1\" }").unwrap();
    assert!(js.contains("\"backgroundColor\": \"red\", offset: 0 }"), "{js}");
    assert!(js.contains("offset: 0.5 }"), "{js}");
    assert!(js.contains("duration: 300, delay: 300,"), "{js}");
}

#[test]
fn stagger_delays_each_child() {
    let js = compile("view { <ul animate:stagger={0.1s}> <li animate:fade>a</li> <li animate:fade>b</li> <li animate:fade>c</li> </ul> }").unwrap();
    for delay in ["delay: 0,", "delay: 100,", "delay: 200,"] {
        assert!(js.contains(delay), "{js}");
    }
}

#[test]
fn bad_keyframes() {
    assert!(error("animation a { from \"opacity: 0\" } view { }").contains("`from` and a `to`"));
    assert!(error("animation fade { } view { }").contains("already used"));
    assert!(error("animation a { from \"oops\" } view { }").contains("not a style"));
    let source = "animation a { from \"x: 1\" 5% \"x: 2\" to \"x: 3\" } view { <p animate:a={1s then a}></p> }";
    for end in 0..source.len() {
        let _ = compile(&source[..end]);
    }
}

#[test]
fn if_and_each() {
    let js = compile("state on = 1 state items = [\"a\"] view { {#if on} {#each items as item} <button on:click={items -= item}>{item}</button> {/each} {/if} }").unwrap();
    assert!(js.contains("when(root, [\"on\"]"), "{js}");
    assert!(js.contains("s_items = s_items.filter((x) => x !== s_item);"), "{js}");
}

#[test]
fn block_and_list_errors() {
    assert!(error("view { {#if 1} <p></p> }").contains("never closed"));
    assert!(error("view { {#if 1} {/each} }").contains("expected `{/if}`"));
    assert!(error("state a = 1 view { {#each a as b} {/each} }").contains("not a list"));
    assert!(error("state a = [1] view { {a} }").contains("shown directly"));
    assert!(error("state a = [1, \"x\"] view { }").contains("cannot mix"));
    assert!(error("state a = [1] view { {#each a as b} <p on:click={b = 2}></p> {/each} }").contains("cannot be changed"));
    let source = "state a = [1, 2] view { {#each a as b} {#if b} <p on:click={a += b}>{b}</p> {/if} {/each} }";
    for end in 0..source.len() {
        let _ = compile(&source[..end]);
    }
}

#[test]
fn leave_and_move() {
    let js = compile("state a = [1] view { {#each a as b} <p leave:fade={0.2s} animate:move={300ms ease-out}>{b}</p> {/each} }").unwrap();
    assert!(js.contains("framlyLeave = ") && js.contains("direction: \"reverse\""), "{js}");
    assert!(js.contains("framlyMove = { duration: 300,"), "{js}");
    assert!(error("view { <p leave:fade></p> }").contains("only works inside"));
    assert!(error("view { {#if 1} <p leave:fade={hover}></p> {/if} }").contains("no `then` or trigger"));
    assert!(error("view { {#if 1} <p leave:nope></p> {/if} }").contains("unknown animation"));
}

#[test]
fn dev_server_pages() {
    let file = std::env::temp_dir().join(format!("framly-dev-{}.framly", std::process::id()));
    let get = |path| {
        let response = framly::dev::respond(path, &file);
        (response.status, String::from_utf8(response.body).unwrap())
    };
    std::fs::write(&file, "view { <p>one</p> }").unwrap();
    let first = get("/version").1;
    assert!(get("/").1.contains("app.js") && get("/app.js").1.contains("one"));
    std::fs::write(&file, "view { <p> }").unwrap();
    assert_ne!(get("/version").1, first);
    let page = get("/").1;
    assert!(page.contains("never closed") && page.contains("&lt;p>") && !page.contains("app.js"), "{page}");
    assert_eq!(get("/../Cargo.toml").0, "404 Not Found");
    std::fs::remove_file(&file).unwrap();
}

#[test]
fn several_changes_and_inputs() {
    let js = compile("state draft = \"\" state n = 1 state items = [] view { <input bind={draft}> <input bind={n}> <button on:click={items += draft, draft = \"\"}>Add</button> }").unwrap();
    assert!(js.contains("if (!blank(s_draft)) s_items = [...s_items, s_draft]; s_draft = \"\"; changed(\"items\"); changed(\"draft\");"), "{js}");
    assert!(js.contains(".type = \"number\"") && js.contains("valueAsNumber"), "{js}");
    assert!(error("state a = [] view { <input bind={a}> }").contains("is a list"));
    assert!(error("state a = \"\" view { <p bind={a}></p> }").contains("works on `<input>`"));
    assert!(error("state a = 1 view { <input type=\"text\" bind={a}> }").contains("number or range"));
    assert!(error("view { <input bind={nope}> }").contains("unknown name"));
}

#[test]
fn tags_without_a_closing_tag() {
    let js = compile("view { <p>a<br>b<input type=\"text\">c</p> <hr> <img src=\"x.png\" /> <b>end</b> }").unwrap();
    assert!(js.contains("append(\"c\")") && js.contains("createElement(\"b\")"), "{js}");
}

#[test]
fn else_enter_and_style() {
    let js = compile("state a = \"\" style { p::after { content: \"}\" } /* } */ b { color: red } } view { {#if a} <p>yes</p> {:else} <p>no</p> {/if} <input bind={a} on:enter={a = \"\"}> }").unwrap();
    assert!(js.contains("() => truthy(s_a)") && js.contains("() => !truthy(s_a)"), "{js}");
    assert!(js.contains("e.key !== \"Enter\""), "{js}");
    assert!(js.contains("b { color: red }"), "{js}");
    assert!(error("style { p { } view { }").contains("never closed"));
    assert!(error("view { <p on:enter={x = 1}></p> }").contains("<input>"));
    assert!(error("state a = [] view { {#each a as b} {:else} {/each} }").contains("only `#if`"));
    let source = "style { a { x: \"y\" } /*/ */ } view { {#if 1} {:else} {/if} }";
    for end in 0..source.len() {
        let _ = compile(&source[..end]);
    }
}

#[test]
fn components() {
    let js = compile("component Item(name) { state n = 0 view { <li on:click={n += 1, emit remove}>{name} {n}</li> } } state items = [\"a\"] view { {#each items as item} <Item name={item} on:remove={items -= item} /> {/each} }").unwrap();
    assert!(js.contains("let s_n$1 = 0;"), "{js}");
    assert!(js.contains("s_n$1 += 1; s_items = s_items.filter((x) => x !== s_item);"), "{js}");
}

#[test]
fn copies_have_their_own_state() {
    let js = compile("component C { state n = 0 view { <b on:click={n += 1}>{n}</b> } } view { <C /> <C></C> }").unwrap();
    assert!(js.contains("let s_n$1 = 0;") && js.contains("let s_n$2 = 0;"), "{js}");
}

#[test]
fn list_copied_from_another_state_stays_a_list() {
    let js = compile("state a = [1] state b = a view { <p on:click={b += 2}></p> }").unwrap();
    assert!(js.contains("s_b = [...s_b, 2]"), "{js}");
}

#[test]
fn component_errors() {
    let card = "component Card(title) { view { <p>{title}</p> } } ";
    assert!(error(&format!("{card}view {{ <Card /> }}")).contains("missing `title`"));
    assert!(error(&format!("{card}view {{ <Card title=\"a\" size=\"b\" /> }}")).contains("no input called `size`"));
    assert!(error("view { <Nope /> }").contains("no `component Nope`"));
    assert!(error("component A { view { <A /> } } view { <A /> }").contains("contain itself"));
    assert!(error("component A { view { {x} } } state x = 1 view { <A /> }").contains("sees only its inputs"));
    assert!(error("component A(x) { view { <p on:click={x = 2}></p> } } view { <A x={1} /> }").contains("use `emit`"));
    assert!(error("component A { state n = 0 view { <p on:click={n = \"x\"}></p> } } view { <A /> }").contains("between number"));
    assert!(error("view { <p on:click={emit go}></p> }").contains("inside a component"));
    let source = "component A(x, y) { state n = x view { <p on:click={emit go}>{n}{y}</p> } } view { <A x={1} y=\"2\" on:go={z = 1} /> }";
    for end in 0..source.len() {
        let _ = compile(&source[..end]);
    }
}

#[test]
fn components_from_other_files() {
    let dir = std::env::temp_dir().join(format!("framly-use-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("parts")).unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    let build = || framly::load::compile_file(&dir.join("app.framly"));

    write("app.framly", "use \"parts/a.framly\" use \"parts/b.framly\" view { <A /> <B /> }");
    write("parts/a.framly", "use \"b.framly\" component A { view { <B /> } }");
    // The two use each other, and `b` is asked for twice.
    write("parts/b.framly", "use \"a.framly\" component B { view { <i>hi</i> } }");
    let first = build();
    assert!(first.result.unwrap().contains("createElement(\"i\")"));

    write("parts/b.framly", "component B { view { <i>{nope}</i> } }");
    let second = build();
    assert_ne!(first.version, second.version);
    let message = second.result.unwrap_err();
    assert!(message.contains("b.framly: line 1") && message.contains("nope"), "{message}");

    write("parts/b.framly", "view { }");
    assert!(build().result.unwrap_err().contains("used as a part"));
    write("app.framly", "use \"missing.framly\" view { }");
    assert!(build().result.unwrap_err().contains("there is no file"));
    write("app.framly", "use \"/etc/hostname\" view { }");
    assert!(build().result.unwrap_err().contains("takes a `.framly` file"));
    assert!(error("use \"a.framly\" view { }").contains("only when compiling a file"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn slots() {
    let card = "component Card { view { <div><slot /></div> } } component C { state n = 0 view { <b>{n}</b> } } ";
    // The content reads the parent's state, and a card may sit inside a card.
    let js = compile(&format!("{card}state x = 1 view {{ <Card><Card><p>{{x}}</p></Card></Card> }}")).unwrap();
    assert!(js.contains("watch(root, [\"x\"]"), "{js}");
    // Two slots give two copies, each with its own state.
    let js = compile(&format!("{card}component Two {{ view {{ <slot /> <slot /> }} }} view {{ <Two><C /></Two> }}")).unwrap();
    assert_eq!(js.matches("let s_n$").count(), 2, "{js}");
    let mut names: Vec<&str> = js.split("let s_n$").skip(1).map(|s| s.split(' ').next().unwrap()).collect();
    names.dedup();
    assert_eq!(names.len(), 2, "{js}");

    assert!(error("component A { view { <p></p> } } view { <A>hi</A> }").contains("no `<slot />`"));
    assert!(error("view { <slot /> }").contains("inside a component"));
    assert!(error("component A { view { <slot name=\"x\" /> } } view { <A /> }").contains("just `<slot />`"));
    assert!(error("component A { view { {x} <slot /> } } state x = 1 view { <A>{x}</A> }").contains("sees only its inputs"));
}

#[test]
fn else_if_and_classes() {
    let js = compile("state a = 0 state b = 1 view { <p class=\"row\" class:is-done={b}>x</p> {#if a} <i>1</i> {:else if b} <i>2</i> {:else} <i>3</i> {/if} }").unwrap();
    assert!(js.contains("classList.toggle(\"is-done\", truthy(s_b))"), "{js}");
    assert_eq!(js.matches("when(").count(), 5, "{js}"); // four blocks and the function itself
    assert!(error("view { <p class:x={nope}></p> }").contains("unknown name"));
    assert!(error("view { {#if 1} {:else if} {/if} }").contains("expected"));
    let source = "state a = 0 view { <p class:x={a}></p> {#if a} {:else if a} {:else} {/if} }";
    for end in 0..source.len() {
        let _ = compile(&source[..end]);
    }
}

#[test]
fn comparisons() {
    let js = compile("state n = 0 state s = \"a\" view { {#if n + 1 >= 5} x {:else if s == \"b\"} y {/if} <p class:low={n < 2} class:odd={n != 0}>{n <= 1}</p> }").unwrap();
    for part in ["Number((s_n + 1) >= 5)", "Number(s_s === \"b\")", "Number(s_n < 2)", "Number(s_n !== 0)", "Number(s_n <= 1)"] {
        assert!(js.contains(part), "{part}: {js}");
    }
    assert!(error("view { {#if 1 < 2 < 3} {/if} }").contains("two values at a time"));
    assert!(error("view { {#if 1 == \"1\"} {/if} }").contains("two numbers or two texts"));
    assert!(error("view { {#if \"a\" > \"b\"} {/if} }").contains("numbers only"));
}

#[test]
fn load_and_public_files() {
    let js = compile("load names = \"names.json\" load n = \"n.json\" as numbers view { {#each n as x} <p on:click={n += x}>{x}</p> {/each} }").unwrap();
    assert!(js.contains("fill(\"names.json\", (x) => typeof x === \"string\"") && js.contains("fill(\"n.json\", (x) => typeof x === \"number\""), "{js}");
    assert!(js.contains("s_n = [...s_n, s_x]"), "{js}");
    assert!(error("load a = 5 view { }").contains("address in quotes"));

    let dir = std::env::temp_dir().join(format!("framly-public-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("public")).unwrap();
    std::fs::write(dir.join("app.framly"), "view { }").unwrap();
    std::fs::write(dir.join("secret.txt"), "no").unwrap();
    std::fs::write(dir.join("public/a.json"), "[1]").unwrap();
    let get = |path: &str| framly::dev::respond(path, &dir.join("app.framly"));
    assert_eq!(get("/a.json").body, b"[1]");
    assert_eq!(get("/a.json").kind, "application/json");
    for path in ["/../secret.txt", "/secret.txt", "//etc/hostname", "/%2e%2e/secret.txt"] {
        assert_eq!(get(path).status, "404 Not Found", "{path}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.join("secret.txt"), dir.join("public/link.txt")).unwrap();
        assert_eq!(get("/link.txt").status, "404 Not Found");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn records() {
    let js = compile("component Row(user) { view { <li>{user.name}</li> } } load users = \"u.json\" as {name, age: number} state draft = \"\" view { {#each users as user} <Row user={user} /> <b on:click={users -= user}>{user.age + 1}</b> {/each} <p on:click={users += {age: 1, name: draft}}></p> }").unwrap();
    assert!(js.contains("s_user[\"name\"]") && js.contains("typeof x[\"age\"] === \"number\""), "{js}");
    assert!(js.contains("[\"name\"]: s_draft"), "{js}");
    let list = "state u = [{name: \"a\"}] ";
    assert!(error(&format!("{list}view {{ {{#each u as x}} {{x}} {{/each}} }}")).contains("pick a field"));
    assert!(error(&format!("{list}view {{ {{#each u as x}} {{x.age}} {{/each}} }}")).contains("no field `age`"));
    assert!(error(&format!("{list}view {{ <p on:click={{u += {{name: 1}}}}></p> }}")).contains("different kind of item"));
    assert!(error(&format!("{list}view {{ <p on:click={{u -= {{name: \"a\"}}}}></p> }}")).contains("by its item name"));
    assert!(error("state a = \"x\" view { {a.name} }").contains("not a record"));
    assert!(error("state a = 1 as {name} view { }").contains("empty list"));
    let source = "state u = [] as {name, n: number} view { <p on:click={u += {name: \"a\", n: 1}}>x</p> {#each u as x} {x.name} {/each} }";
    assert!(compile(source).is_ok());
    for end in 0..source.len() {
        let _ = compile(&source[..end]);
    }
}

#[test]
fn saved_values() {
    let js = compile("saved n = 1 saved name = \"\" saved list = [] as {name, price: number} state other = 2 view { {n} {name} {other} {#each list as x} {x.name} {/each} }").unwrap();
    assert!(js.contains("restore(\"n\", (x) => typeof x === \"number\", 1);\nkeep(\"n\""), "{js}");
    assert!(js.contains("restore(\"name\", (x) => typeof x === \"string\""), "{js}");
    assert!(js.contains("Array.isArray(x) && x.every((x) => x !== null") && js.contains("typeof x[\"price\"] === \"number\""), "{js}");
    assert!(js.contains("let s_other = 2;") && !js.contains("keep(\"other\""), "{js}");
    assert!(error("component A { saved n = 0 view { } } view { <A /> }").contains("only at the top"));
    assert!(error("saved n = 0 state n = 1 view { }").contains("declared twice"));
}

#[test]
fn sums() {
    let js = compile("state n = [] as numbers state e = [] as {name, price: number} view { {sum(n)} {sum(e.price) + 1} {#if sum(e.price) > 100} big {/if} }").unwrap();
    assert!(js.contains("total(s_n)") && js.contains("total(s_e.map((x) => x[\"price\"]))"), "{js}");
    assert!(js.contains("[\"e\", \".price\"]"), "{js}");
    assert!(compile("component T(v) { view { {v} } } state n = [1] view { <T v={sum(n)} /> }").is_ok());
    assert!(compile("state sum = 1 view { {sum} }").is_ok());
    for bad in ["state n = [\"a\"] view { {sum(n)} }", "state n = 1 view { {sum(n)} }", "state e = [{p: \"x\"}] view { {sum(e.p)} }", "state e = [{p: 1}] view { {sum(e)} }"] {
        assert!(error(bad).contains("adds numbers"), "{bad}");
    }
    assert!(error("state e = [{p: 1}] view { {sum(e.q)} }").contains("no field `q`"));
    assert!(error("state n = [1] view { {sum(n} }").contains("close `sum(`"));
}

#[test]
fn and_or_and_guarded_events() {
    let js = compile("state a = \"\" state n = 0 view { {#if a and n > 1 or n == 0} x {/if} <input bind={a} on:enter={if a and n > 0: a = \"\", n += 1}> }").unwrap();
    assert!(js.contains("Number(truthy(Number(truthy(s_a) && truthy(Number(s_n > 1)))) || truthy(Number(s_n === 0)))"), "{js}");
    assert!(js.contains("if (truthy(Number(truthy(s_a) && truthy(Number(s_n > 0))))) { s_a = \"\"; s_n += 1; changed(\"a\"); changed(\"n\"); }"), "{js}");
    assert!(compile("state if = 0 view { <p on:click={if += 1}></p> }").is_ok());
    assert!(compile("component B { state n = 0 view { <p on:click={if n < 3: n += 1, emit go}></p> } } state m = 0 view { <B on:go={if m < 5: m += 1} /> }").is_ok());
    assert!(error("state n = 0 view { <p on:click={if n > 0 n += 1}></p> }").contains("after the condition"));
    assert!(error("state n = 0 view { <p on:click={if nope: n += 1}></p> }").contains("unknown name `nope`"));
    assert!(error("state n = 0 view { <p on:click={if n: n += \"a\"}></p> }").contains("cannot be added"));
    let deep = format!("state n = 0 view {{ <p on:click={{{}n += 1}}></p> }}", "if n: ".repeat(5000));
    assert!(error(&deep).contains("too many"));
}

#[test]
fn pages() {
    let js = compile("view { <nav><a href=\"/about\">About</a> <a href=\"/f.pdf\">f</a></nav> <pages /> } page \"/\" { <p leave:fade={0.2s}>home</p> } page \"/about\" { about }").unwrap();
    assert!(js.contains("const pages = [\"/\", \"/about\"];") && js.contains("\"hashchange\""), "{js}");
    assert!(js.contains("setAttribute(\"href\", \"#/about\")") && js.contains("\"/f.pdf\""), "{js}");
    assert!(compile("page \"/\" { hi }").is_ok());
    assert!(!compile("view { hi }").unwrap().contains("hashchange"));
    assert!(error("page \"/a\" { }").contains("address `/`"));
    assert!(error("page \"/\" { } page \"/\" { }").contains("two pages"));
    assert!(error("page \"/A b\" { }").contains("starts with `/`"));
    assert!(error("view { } page \"/\" { }").contains("`<pages />`"));
    assert!(error("view { <pages /> }").contains("at least one `page`"));
    assert!(error("page \"/\" { <a href=\"/nope\">x</a> }").contains("no `page \"/nope\"`"));
}

#[test]
fn flip_and_tilt() {
    let js = compile("component C { view { <div animate:tilt={25deg}>a</div> } } view { <div animate:flip={0.6s hover} animate:tilt>x</div> <C /> }").unwrap();
    assert!(js.contains("rotateY(-180deg)") && js.contains(", 10);\n") && js.contains(", 25);\n"), "{js}");
    for bad in ["{0deg}", "{90deg}", "{1s}", "{x}"] {
        assert!(error(&format!("view {{ <div animate:tilt={bad}></div> }}")).contains("takes an angle"), "{bad}");
    }
    assert!(error("view { <div animate:tilt animate:tilt></div> }").contains("already has"));
    assert!(error("animation flip { from \"opacity: 0\" to \"opacity: 1\" } view { }").contains("already used"));
}

#[test]
fn titles() {
    assert!(compile("title \"My app\" view { }").unwrap().contains("document.title = \"My app\";"));
    assert!(error("title \"a\" title \"b\" view { }").contains("only one `title`"));
    assert!(error("title 5 view { }").contains("write it as"));
}

#[test]
fn your_own_javascript() {
    let js = compile("js \"effects.js\" state n = 1 view { <p use:glow use:count={n + 1}>x</p> }").unwrap();
    assert!(js.starts_with("import * as js$0 from \"./effects.js\";\n"), "{js}");
    assert!(js.contains("\"glow\", scripts[\"glow\"], []);"), "{js}");
    assert!(js.contains("scripts[\"count\"], [\"n\"], () => "), "{js}");
    assert!(framly::index_html(&js).contains("type=\"module\""));
    assert!(framly::index_html(&compile("view { <p>x</p> }").unwrap()).contains("defer"));
    assert!(error("view { <p use:glow>x</p> }").contains("js \"effects.js\""));
    for bad in ["../x.js", "/x.js", "app.js", "x.ts", "a//b.js"] {
        assert!(error(&format!("js \"{bad}\" view {{ <p>x</p> }}")).contains("public"), "{bad}");
    }
}

#[test]
fn record_fields_can_change() {
    let js = compile("state tasks = [{title: \"a\", done: 0}] view { {#each tasks as t}<p class:done={t.done} on:click={t.done = 1}>{t.title}</p><input bind={t.title}>{/each} <p>{sum(tasks.done)}</p> }").unwrap();
    assert!(js.contains("s_t[\"done\"] = 1; changed(\".done\"); changed(\".\");"), "{js}");
    assert!(js.contains("watch(root, [\"tasks\", \".done\"]"), "{js}");
    assert!(js.contains("bindField("), "{js}");
    let bad = |action: &str| error(&format!("state u = {{age: 1}} view {{ <p on:click={{{action}}}></p> }}"));
    assert!(bad("u.age = \"x\"").contains("number and text"));
    assert!(bad("u.nope = 1").contains("no field `nope`"));
    assert!(bad("nobody.age = 1").contains("unknown name"));
    let component = "component Row(task) { view { <p on:click={task.done = 1}></p> } } state t = {done: 0} view { <Row task={t} /> }";
    assert!(error(component).contains("input"));
}

#[test]
fn addresses_with_a_changing_part() {
    let js = compile("view { <a href=\"/users/5\">u</a> <pages /> } page \"/\" { <p>h</p> } page \"/users/:id\" { <p>{id}</p> } page \"/users/new\" { <p>n</p> }").unwrap();
    assert!(js.contains("const pages = [\"/\", \"/users/new\", \"/users/:id\"];"), "{js}");
    assert!(js.contains("\"#/users/5\"") && js.contains("location.hash === "), "{js}");
    let page = |path: &str| format!("page \"/\" {{ <p>h</p> }} page \"{path}\" {{ <p></p> }}");
    assert!(error(&page("/a/:")).contains("/users/:id"));
    assert!(error(&page("/a/:x/:x")).contains("different"));
    assert!(error(&format!("{} page \"/u/:b\" {{ }}", page("/u/:a"))).contains("two pages"));
    assert!(error(&format!("state id = 1 {}", page("/u/:id"))).contains("declared twice"));
    assert!(error("view { <a href=\"/users\">u</a> <pages /> } page \"/\" { } page \"/users/:id\" { }").contains("no `page"));
}

#[test]
fn not_and_brackets() {
    let js = compile("state a = 1 state b = 0 view { {#if not (a or b) and not a == 2} x {/if} {(a + 1) - (2 - b)} }").unwrap();
    assert!(js.contains("Number(!truthy(Number(truthy(s_a) || truthy(s_b))))"), "{js}");
    assert!(js.contains("Number(!truthy(Number(s_a === 2)))"), "{js}");
    assert!(compile("state not = 1 view { {not} {#if not and 1} x {/if} }").is_ok());
    assert!(error("view { {(1} }").contains("`)`"));
    let deep = format!("view {{ {{{}1}} }}", "(".repeat(100000));
    assert!(error(&deep).contains("too deeply"));
    let many = format!("view {{ {{{}1}} }}", "not ".repeat(100000));
    assert!(error(&many).contains("too deeply"));
}

#[test]
fn attributes_that_follow_a_value() {
    let js = compile("state t = {done: 0, id: 3} view { <input type=\"checkbox\" checked={t.done} on:click={t.done = not t.done}> <a href={\"/u/\" + t.id}>x</a> <pages /> } page \"/\" { } page \"/u/:n\" { }").unwrap();
    assert!(js.contains("watch(root, [\".done\", \"t\"]") || js.contains("watch(root, [\"t\", \".done\"]"), "{js}");
    assert!(js.contains("\"href\", (\"/u/\" + s_t[\"id\"]), pages)"), "{js}");
    for bad in ["<p onclick={a}></p>", "<iframe srcdoc={a}></iframe>", "<p title=\"x\" title={a}></p>", "<p class={a} class:on={a}></p>", "<p title={[1]}></p>"] {
        assert!(compile(&format!("state a = \"\" view {{ {bad} }}")).is_err(), "{bad}");
    }
}

#[test]
fn record_bind_follows_the_record() {
    let js = compile("state u = {name: \"a\"} view { <input bind={u.name}> }").unwrap();
    assert!(js.contains("[\"u\", \".name\"], () => s_u, \"name\");"), "{js}");
    assert!(error("state u = {a: 1} view { <input bind={u}> }").contains("is a record"));
    assert!(compile("state if = {a: 1} view { <p on:click={if.a = 2}></p> }").is_ok());
}

#[test]
fn events_drag_and_svg() {
    let js = compile("component P(w) { state x = 0 view { <p on:move={x = pointer.x + w}>{x}</p> } } state n = 0 view { <P w={n} /> <form on:submit={n += 1}></form> <div animate:drag={back} on:hover={n = 1}></div> <svg><circle r={n} /></svg> <p></p> }").unwrap();
    assert!(js.contains("\"pointermove\"") && js.contains("s_pointer[\"x\"]"), "{js}");
    assert!(js.contains("e.preventDefault()") && js.contains("\"pointerenter\"") && js.contains("drag(n"), "{js}");
    assert_eq!(js.matches("createElementNS").count(), 2, "{js}");
    assert!(error("view { <p on:swipe={a = 1}></p> }").contains("there is no `on:swipe`"));
    assert!(error("state pointer = 1 view { <p on:move={pointer = 1}></p> }").contains("another name"));
    assert!(error("view { <p on:move={pointer.x = 1}></p> }").contains("only be read"));
}

#[test]
fn first_screen_and_springs() {
    let source = "title \"A <b>\" style { p { color: red } } state n = 2 state tasks = [{t: \"<img>\", done: 1}] state bad = \"javascript:x\" view { <p animate:fade={spring}>{n + 1}</p> {#each tasks as task}<li class:done={task.done}>{task.t}</li>{/each} <a href={bad}>x</a> {#if not n} hidden {/if} }";
    let dir = std::env::temp_dir().join(format!("framly-prerender-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.framly"), source).unwrap();
    let compiled = framly::load::compile_file(&dir.join("a.framly"));
    std::fs::remove_dir_all(&dir).unwrap();
    let js = compiled.result.unwrap();
    let html = framly::prerendered_html(&js, &compiled.page.unwrap());
    assert!(html.contains("<title>A &lt;b&gt;</title>"), "{html}");
    assert!(html.contains("<p data-framly-wait=\"\">3</p>"), "{html}");
    assert!(html.contains("<li class=\"done\">&lt;img&gt;</li>"), "{html}");
    assert!(html.contains("<a>x</a>") && !html.contains("hidden</body>"), "{html}");
    assert!(js.contains("linear(0, 0.39"), "{js}");
}

#[test]
fn data_cannot_become_code() {
    for bad in ["<script>{a}</script>", "<script>{#if a} x {/if}</script>", "<svg><set attributeName=\"href\" to={a} /></svg>", "<meta content={a}>"] {
        assert!(compile(&format!("state a = \"\" view {{ {bad} }}")).is_err(), "{bad}");
    }
    let js = compile("view { <pages /> } page \"/\" { } page \"/u/:id\" { <p>{id}</p> }").unwrap();
    assert!(js.contains("[\"route$\", \"id\"]") && js.contains("JSON.stringify([s_id])"), "{js}");
}

#[test]
fn counting_and_choosing() {
    let js = compile("state a = [1, 2] state on = 0 view { <p>{count(a)} {if on: \"yes\" else \"no\"}</p> }").unwrap();
    assert!(js.contains("s_a.length") && js.contains("(truthy(s_on) ? \"yes\" : \"no\")"), "{js}");
    // Both names stay usable as states.
    compile("state count = 1 view { <p>{count + 1}</p> }").unwrap();
    assert!(error("state a = 1 view { {count(a)} }").contains("counts a list"));
    assert!(error("state a = 1 view { {if a: 1 else \"x\"} }").contains("both numbers") || error("state a = 1 view { {if a: 1 else \"x\"} }").contains("both text"));
    assert!(error("state a = 1 view { {if a: 1} }").contains("else"));
}

#[test]
fn loading_and_failure() {
    let js = compile("load users = \"u.json\" view { {#if loading(users)} <p>Wait</p> {/if} {#if failed(users)} <p>No</p> {/if} }").unwrap();
    assert!(js.contains("s_users$failed = Number(!items)") && js.contains("reflow(() => set(null))"), "{js}");
    assert!(error("state a = [] view { {#if failed(a)} x {/if} }").contains("`failed(a)` needs a `load` or `post` line"));
}

#[test]
fn arithmetic_and_computed_values() {
    let js = compile("state price = 4 state n = 3 computed total = price * n + 10 / 2 % 3 view { <p>{total}</p> <br/> }").unwrap();
    assert!(js.contains("((s_price * s_n) + ((10 / 2) % 3))"), "{js}");
    assert!(js.contains("watch(root, [\"price\", \"n\"], () => { s_total ="), "{js}");
    assert!(error("state a = 1 computed b = a view { <button on:click={b = 2}>x</button> }").contains("is computed"));
    assert!(error("state a = 1 computed b = a view { <input bind={b}> }").contains("is computed"));
    assert!(error("computed l = [1] view { }").contains("number or text"));
    assert!(error("state a = \"x\" view { {a * 2} }").contains("cannot be combined"));
}

#[test]
fn sending_and_timers() {
    let js = compile("state draft = \"\" state n = 0 post save = \"api/t\" then draft = \"\" every 1s: n += 1 after 500ms: if n: n = 0 view { <form on:submit={send save {title: draft}}><button disabled={loading(save)}>Add</button></form> {#if failed(save)} x {/if} }").unwrap();
    assert!(js.contains("send$save({ [\"title\"]: s_draft })"), "{js}");
    assert!(js.contains("post(\"api/t\", body,") && js.contains("s_draft = \"\";"), "{js}");
    assert!(js.contains("setInterval(") && js.contains("}, 1000);") && js.contains("}, 500);"), "{js}");
    // `send` stays usable as a state.
    compile("state send = 0 view { <button on:click={send += 1}>{send}</button> }").unwrap();
    assert!(error("view { <button on:click={send save 1}>x</button> }").contains("needs a line like `post save"));
    assert!(error("state n = 0 every 1ms: n += 1 view { }").contains("from 10ms to 600s"));
    assert!(error("every 1s: nope += 1 view { }").contains("unknown name `nope`"));
}

#[test]
fn a_reply_leaves_newer_typing_alone() {
    let js = compile("state draft = \"\" state last = \"\" post save = \"a\" then last = draft, draft = \"\" view { <input bind={draft} on:enter={send save draft}> <p>{last}</p> }").unwrap();
    assert!(js.contains("const s_draft$was = s_draft;") && js.contains("s_last = s_draft$was;"), "{js}");
    assert!(js.contains("if (truthy(Number(s_draft === s_draft$was)))"), "{js}");
    // A `send` while the page is first drawn needs these already declared.
    assert!(js.find("function send$save").unwrap() < js.find("const root = []").unwrap(), "{js}");
}

#[test]
fn sending_mistakes_are_named_plainly() {
    for source in ["load t = \"t\" post t = \"t\" view { }", "post t = \"a\" post t = \"b\" view { }"] {
        assert!(error(source).contains("`t` is already the name"), "{}", error(source));
    }
    // A timer whose condition is false redraws nothing.
    let js = compile("state on = 0 state n = 0 every 1s: if on: n += 1 view { <p>{n}</p> }").unwrap();
    assert!(js.contains("reflow(() => { if (truthy(s_on)) { s_n += 1; changed(\"n\"); } })"), "{js}");
}
