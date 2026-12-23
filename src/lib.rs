pub mod ast;
pub mod checker;
pub mod codegen;
pub mod dev;
pub mod error;
pub mod expand;
pub mod lexer;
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

/// Turns `.ezy` source into JavaScript.
pub fn compile(source: &str) -> Result<String, error::Error> {
    let app = expand::expand(parser::parse(lexer::lex(source)?)?)?;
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
