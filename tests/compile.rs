use ezy::compile;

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
    assert!(error("state a = \"x\" view { {#if a} {/if} }").contains("needs a number"));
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
    assert!(js.contains("ezyLeave = ") && js.contains("direction: \"reverse\""), "{js}");
    assert!(js.contains("ezyMove = { duration: 300,"), "{js}");
    assert!(error("view { <p leave:fade></p> }").contains("only works inside"));
    assert!(error("view { {#if 1} <p leave:fade={hover}></p> {/if} }").contains("no `then` or trigger"));
    assert!(error("view { {#if 1} <p leave:nope></p> {/if} }").contains("unknown animation"));
}

#[test]
fn dev_server_pages() {
    let file = std::env::temp_dir().join(format!("ezy-dev-{}.ezy", std::process::id()));
    let get = |path| ezy::dev::respond(path, &file);
    std::fs::write(&file, "view { <p>one</p> }").unwrap();
    let first = get("/version").body;
    assert!(get("/").body.contains("app.js") && get("/app.js").body.contains("one"));
    std::fs::write(&file, "view { <p> }").unwrap();
    assert_ne!(get("/version").body, first);
    let page = get("/").body;
    assert!(page.contains("never closed") && page.contains("&lt;p>") && !page.contains("app.js"), "{page}");
    assert_eq!(get("/../Cargo.toml").status, "404 Not Found");
    std::fs::remove_file(&file).unwrap();
}
