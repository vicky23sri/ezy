//! `ezy dev`: serves the app on this computer only and reloads the page when
//! the source file is saved. The page asks `/version` twice a second.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct Response {
    pub status: &'static str,
    pub kind: &'static str,
    pub body: String,
}

pub fn serve(file: PathBuf, port: u16) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    println!("serving {} at http://{}  (Ctrl+C to stop)", file.display(), listener.local_addr()?);
    for stream in listener.incoming().flatten() {
        let file = file.clone();
        // A browser may open a connection and send nothing, so never wait on one in turn.
        std::thread::spawn(move || {
            let _ = handle(stream, &file);
        });
    }
    Ok(())
}

fn handle(mut stream: TcpStream, file: &Path) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new((&stream).take(16 * 1024));
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let mut line = String::new();
    while reader.read_line(&mut line)? > 2 {
        line.clear();
    }
    let path = request.split_whitespace().nth(1).unwrap_or("/");
    let Response { status, kind, body } = respond(path, file);
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Only these three paths exist, so no request can reach another file.
pub fn respond(path: &str, file: &Path) -> Response {
    let source = std::fs::read_to_string(file).map_err(|e| format!("cannot read {}: {e}", file.display()));
    let compiled = source.as_ref().map_err(String::clone).and_then(|source| {
        crate::compile(source).map_err(|e| format!("{}: {e}", file.display()))
    });
    let mut hasher = DefaultHasher::new();
    source.hash(&mut hasher);
    let version = hasher.finish().to_string();

    let ok = |kind, body| Response { status: "200 OK", kind, body };
    match path.split('?').next().unwrap_or("/") {
        "/" | "/index.html" => ok("text/html", page(compiled.err().as_deref(), &version)),
        "/app.js" => ok("text/javascript", compiled.unwrap_or_default()),
        "/version" => ok("text/plain", version),
        _ => Response { status: "404 Not Found", kind: "text/plain", body: "not found".into() },
    }
}

fn page(error: Option<&str>, version: &str) -> String {
    let reload = format!(
        "<script>setInterval(async () => {{ try {{ if (await (await fetch(\"/version\")).text() !== \"{version}\") location.reload(); }} catch {{}} }}, 500);</script>\n</head>"
    );
    let html = crate::INDEX_HTML.replace("</head>", &reload);
    match error {
        None => html,
        Some(message) => {
            let message = message.replace('&', "&amp;").replace('<', "&lt;");
            html.replace("<script src=\"app.js\" defer></script>\n", "")
                .replace("<body></body>", &format!("<body><pre style=\"color: #b00; font-size: 1.2rem; white-space: pre-wrap\">{message}</pre></body>"))
        }
    }
}
