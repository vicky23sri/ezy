use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: ezy build <file.ezy>\n       ezy dev <file.ezy> [port]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["build", file] => build(file).map(|()| println!("built dist/index.html and dist/app.js")),
        ["dev", file] => dev(file, "3000"),
        ["dev", file, port] => dev(file, port),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}

fn dev(file: &str, port: &str) -> Result<(), String> {
    let port: u16 = port.parse().map_err(|_| format!("`{port}` is not a port number"))?;
    if !Path::new(file).is_file() {
        return Err(format!("no such file: {file}"));
    }
    ezy::dev::serve(file.into(), port).map_err(|e| format!("cannot serve on port {port}: {e}"))
}

fn build(file: &str) -> Result<(), String> {
    let source = std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?;
    let js = ezy::compile(&source).map_err(|e| format!("{file}: {e}"))?;
    let dist = Path::new("dist");
    let write = |name: &str, text: &str| {
        std::fs::write(dist.join(name), text).map_err(|e| format!("cannot write dist/{name}: {e}"))
    };
    std::fs::create_dir_all(dist).map_err(|e| format!("cannot create dist/: {e}"))?;
    write("app.js", &js)?;
    write("index.html", ezy::INDEX_HTML)
}
