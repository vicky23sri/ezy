pub mod ast;
pub mod checker;
pub mod codegen;
pub mod dev;
pub mod error;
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
    let app = parser::parse(lexer::lex(source)?)?;
    checker::check(&app)?;
    Ok(codegen::javascript(&app))
}
