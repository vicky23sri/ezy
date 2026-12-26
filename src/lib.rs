pub mod ast;
pub mod checker;
pub mod codegen;
pub mod dev;
pub mod error;
pub mod expand;
pub mod lexer;
pub mod load;
pub mod parser;

pub const INDEX_HTML: &str = "<!DOCTYPE html>
<html lang=\"en\">
<head>
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">
<title>Ezy app</title>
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

/// Turns `.ezy` source into JavaScript. For files that `use` others, see `load`.
pub fn compile(source: &str) -> Result<String, error::Error> {
    let app = parser::parse(lexer::lex(source)?)?;
    let pos = error::Pos { line: 1, col: 1, file: 0 };
    if let Some((_, pos)) = app.uses.first() {
        return Err(error::Error::new(*pos, "`use` works only when compiling a file"));
    }
    if !app.has_view {
        return Err(error::Error::new(pos, "the file has no `view { ... }`"));
    }
    compile_app(app)
}

fn compile_app(app: ast::App) -> Result<String, error::Error> {
    if let Some((_, pos)) = app.actions_without_js() {
        return Err(error::Error::new(pos, "`use:` calls your JavaScript, so add a line like `js \"effects.js\"`"));
    }
    let app = expand::expand(app)?;
    let kinds = checker::check(&app).map_err(|mut e| {
        e.message = without_suffixes(&e.message);
        e
    })?;
    Ok(codegen::javascript(&app, kinds))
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
