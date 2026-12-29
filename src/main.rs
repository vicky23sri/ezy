use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: framly build <file.framly>\n       framly dev <file.framly> [port]";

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
    framly::dev::serve(file.into(), port).map_err(|e| format!("cannot serve on port {port}: {e}"))
}

fn build(file: &str) -> Result<(), String> {
    let compiled = framly::load::compile_file(Path::new(file));
    let js = compiled.result?;
    let dist = Path::new("dist");
    let write = |name: &str, text: &str| {
        std::fs::write(dist.join(name), text).map_err(|e| format!("cannot write dist/{name}: {e}"))
    };
    std::fs::create_dir_all(dist).map_err(|e| format!("cannot create dist/: {e}"))?;
    // Copied first, so the generated files win over any with the same name.
    let public = Path::new(file).parent().unwrap_or(Path::new("")).join("public");
    if public.is_dir() {
        copy(&public, dist).map_err(|e| format!("cannot copy {}: {e}", public.display()))?;
    }
    write("app.js", &js)?;
    let html = match &compiled.page {
        Some(page) => framly::prerendered_html(&js, page),
        None => framly::index_html(&js),
    };
    write("index.html", &html)
}

/// Copies a folder's files. Links are skipped, so nothing outside is picked up.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else if entry.file_type()?.is_file() {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}
