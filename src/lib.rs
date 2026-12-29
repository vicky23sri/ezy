pub mod ast;
pub mod checker;
pub mod codegen;
pub mod dev;
pub mod error;
pub mod expand;
pub mod lexer;
pub mod load;
pub mod parser;
pub mod prerender;

pub const INDEX_HTML: &str = "<!DOCTYPE html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<title>Framly app</title>
<script src=\"app.js\" defer></script>
</head>
<body></body>
</html>
";

/// The page that loads `js`. JavaScript of your own is brought in with `import`,
/// which only a module can do.
pub fn index_html(js: &str) -> String {
    match js.starts_with("import ") {
        true => INDEX_HTML.replace("<script src=\"app.js\" defer></script>", "<script type=\"module\" src=\"app.js\"></script>"),
        false => INDEX_HTML.to_string(),
    }
}

/// The same page with the first screen already written in it, for `framly build`.
pub fn prerendered_html(js: &str, page: &prerender::Prerendered) -> String {
    let mut title = String::new();
    prerender::escape(page.title.as_deref().unwrap_or("Framly app"), &mut title);
    // Without scripting nothing is hidden. `</` would end the tag early.
    // And if the script never runs, what waits for it shows after a moment.
    let waiting = "@media (scripting: enabled) { [data-framly-wait] { opacity: 0; animation: framly-show 0s 3s forwards } [data-framly-away] body { visibility: hidden; animation: framly-show 0s 3s forwards } } @keyframes framly-show { to { opacity: 1; visibility: visible } }";
    // What is written is the start page, so another page's address does not show it first.
    let away = match page.pages {
        true => "<script>if (location.hash.startsWith('#/') && location.hash !== '#/') document.documentElement.setAttribute('data-framly-away', '')</script>\n",
        false => "",
    };
    let styles = format!("{away}<style>{waiting}{}</style>\n</head>", page.styles.replace("</", "<\\/"));
    index_html(js)
        .replacen("<title>Framly app</title>", &format!("<title>{title}</title>"), 1)
        .replacen("</head>", &styles, 1)
        .replacen("<body></body>", &format!("<body>{}</body>", page.body), 1)
}

/// Turns `.framly` source into JavaScript. For files that `use` others, see `load`.
pub fn compile(source: &str) -> Result<String, error::Error> {
    let app = parser::parse(lexer::lex(source)?)?;
    let pos = error::Pos { line: 1, col: 1, file: 0 };
    if let Some((_, pos)) = app.uses.first() {
        return Err(error::Error::new(*pos, "`use` works only when compiling a file"));
    }
    if !app.has_view {
        return Err(error::Error::new(pos, "the file has no `view { ... }`"));
    }
    compile_app(app).map(|(js, _)| js)
}

fn compile_app(app: ast::App) -> Result<(String, prerender::Prerendered), error::Error> {
    if let Some((_, pos)) = app.actions_without_js() {
        return Err(error::Error::new(pos, "`use:` calls your JavaScript, so add a line like `js \"effects.js\"`"));
    }
    let app = expand::expand(app)?;
    let kinds = checker::check(&app).map_err(|mut e| {
        e.message = without_suffixes(&e.message);
        e
    })?;
    let page = prerender::render(&app);
    Ok((codegen::javascript(&app, kinds), page))
}

/// Turns the internal name `count$2` back into `count` for error messages.
fn without_suffixes(message: &str) -> String {
    let mut parts = message.split('$');
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        out += part.trim_start_matches(|c: char| c.is_ascii_digit());
    }
    out
}
