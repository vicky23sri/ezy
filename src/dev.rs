//! `framly dev`: serves the app on this computer only and reloads the page when
//! a source file is saved. The page asks `/version` twice a second.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use crate::load::{compile_file, Compiled};

pub struct Response {
    pub status: &'static str,
    pub kind: &'static str,
    pub body: Vec<u8>,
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
    let mut length = 0;
    while reader.read_line(&mut line)? > 2 {
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse::<u64>().unwrap_or(0);
            }
        }
        line.clear();
    }
    let mut words = request.split_whitespace();
    let method = words.next().unwrap_or("GET");
    let path = words.next().unwrap_or("/");
    let Response { status, kind, body } = if matches!(method, "GET" | "HEAD") {
        respond(path, file)
    } else {
        // Read what was sent, or closing early hides the answer. Nothing is stored,
        // so a `send` must not be told that it was.
        let length = length.min(10 * 1024 * 1024);
        reader.get_mut().set_limit(length);
        std::io::copy(&mut (&mut reader).take(length), &mut std::io::sink())?;
        let body = b"framly dev only serves files".to_vec();
        Response { status: "405 Method Not Allowed", kind: "text/plain; charset=utf-8", body }
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)
}

/// Besides the app itself, only files in the `public` folder beside it can be read.
pub fn respond(path: &str, file: &Path) -> Response {
    let Compiled { result: compiled, version, .. } = compile_file(file);
    let version = version.to_string();

    let ok = |kind, body: String| Response { status: "200 OK", kind, body: body.into_bytes() };
    match path.split('?').next().unwrap_or("/") {
        "/" | "/index.html" => {
            let html = crate::index_html(compiled.as_deref().unwrap_or_default());
            ok("text/html; charset=utf-8", page(html, compiled.err().as_deref(), &version))
        },
        "/app.js" => ok("text/javascript; charset=utf-8", compiled.unwrap_or_default()),
        "/version" => ok("text/plain; charset=utf-8", version),
        other => public_file(other, file).unwrap_or_else(|| Response {
            status: "404 Not Found",
            kind: "text/plain; charset=utf-8",
            body: b"not found".to_vec(),
        }),
    }
}

fn public_file(path: &str, file: &Path) -> Option<Response> {
    let name = Path::new(path.strip_prefix('/')?);
    // Only plain names: no `..` and nothing absolute.
    if !name.components().all(|part| matches!(part, Component::Normal(_))) {
        return None;
    }
    let public = file.parent()?.join("public").canonicalize().ok()?;
    let target = public.join(name).canonicalize().ok()?;
    // A link may not lead outside the folder either.
    if !target.starts_with(&public) {
        return None;
    }
    let kind = match target.extension().and_then(|e| e.to_str()) {
        Some("json") => "application/json",
        Some("txt") => "text/plain; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        _ => "application/octet-stream",
    };
    Some(Response { status: "200 OK", kind, body: std::fs::read(target).ok()? })
}

fn page(html: String, error: Option<&str>, version: &str) -> String {
    let reload = format!(
        "<script>setInterval(async () => {{ try {{ if (await (await fetch(\"/version\")).text() !== \"{version}\") location.reload(); }} catch {{}} }}, 500);</script>\n</head>"
    );
    let html = html.replace("</head>", &reload);
    match error {
        None => html,
        Some(message) => {
            let message = message.replace('&', "&amp;").replace('<', "&lt;");
            html.replace("<script src=\"app.js\" defer></script>\n", "")
                .replace("<body></body>", &format!("<body><pre style=\"color: #b00; font-size: 1.2rem; white-space: pre-wrap\">{message}</pre></body>"))
        }
    }
}
