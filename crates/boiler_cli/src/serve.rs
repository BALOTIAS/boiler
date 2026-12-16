//! `boiler serve`: static files for a local preview. Listens on 127.0.0.1 only.

use anyhow::{anyhow, bail, Context, Result};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

const DEFAULT_PORT: u16 = 8000;

pub fn cmd_serve(args: &[String]) -> Result<()> {
    let mut dir: Option<&str> = None;
    let mut port: Option<u16> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--port" => {
                let raw = it
                    .next()
                    .ok_or_else(|| anyhow!("missing number after --port"))?;
                port = Some(raw.parse().context("invalid --port number")?);
            }
            other if other.starts_with('-') => bail!("Unknown flag for `boiler serve`: {other}"),
            other if dir.is_none() => dir = Some(other),
            other => bail!("Unexpected argument for `boiler serve`: {other}"),
        }
    }
    let dir = dir.unwrap_or(".");
    let root = fs::canonicalize(dir).with_context(|| format!("cannot open folder {dir}"))?;
    if !root.is_dir() {
        bail!("{dir} is not a folder");
    }
    let listener = match port {
        Some(p) => {
            TcpListener::bind(("127.0.0.1", p)).with_context(|| format!("cannot use port {p}"))?
        }
        None => TcpListener::bind(("127.0.0.1", DEFAULT_PORT))
            .or_else(|_| TcpListener::bind(("127.0.0.1", 0)))?,
    };
    println!(
        "Serving {dir} at http://{}/ (Ctrl-C stops it)",
        listener.local_addr()?
    );
    std::io::stdout().flush()?;
    for stream in listener.incoming().flatten() {
        let root = root.clone();
        std::thread::spawn(move || {
            let _ = handle(stream, &root);
        });
    }
    Ok(())
}

fn handle(mut stream: TcpStream, root: &Path) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut head = BufReader::new(stream.try_clone()?.take(16 * 1024));
    let mut request = String::new();
    head.read_line(&mut request)?;
    let mut host = String::new();
    loop {
        let mut line = String::new();
        if head.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("host") {
                host = value.trim().to_string();
            }
        }
    }
    let mut parts = request.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else {
        return Ok(());
    };
    let reply = if !is_local(&host) {
        // A web page can point its own domain at 127.0.0.1 and then read these files.
        Reply::text(
            "403 Forbidden",
            "open this server as 127.0.0.1 or localhost",
        )
    } else if !matches!(method, "GET" | "HEAD") {
        Reply::text("405 Method Not Allowed", "only GET and HEAD")
    } else {
        find(root, target).unwrap_or_else(|| Reply::text("404 Not Found", "not found"))
    };
    eprintln!("{method} {target} {}", &reply.status[..3]);
    let (length, mut body): (u64, Box<dyn Read>) = match reply.body {
        Body::Text(s) => (s.len() as u64, Box::new(std::io::Cursor::new(s))),
        Body::File(f) => (f.metadata()?.len(), Box::new(f)),
    };
    // ponytail: no range requests, so Safari does not play video from here. Add `Range` for that.
    write!(
        stream,
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {length}\r\nCache-Control: no-store\r\n{}Connection: close\r\n\r\n",
        reply.status, reply.mime, reply.header
    )?;
    if method != "HEAD" {
        std::io::copy(&mut body, &mut stream)?;
    }
    stream.flush()
}

enum Body {
    Text(String),
    File(fs::File),
}

struct Reply {
    status: &'static str,
    mime: &'static str,
    /// One more header line with its line break, or nothing.
    header: String,
    body: Body,
}

impl Reply {
    fn text(status: &'static str, text: &str) -> Self {
        Reply {
            status,
            mime: "text/plain; charset=utf-8",
            header: String::new(),
            body: Body::Text(format!("{text}\n")),
        }
    }
}

fn is_local(host: &str) -> bool {
    let name = host
        .rsplit_once(':')
        .filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit()))
        .map_or(host, |(name, _)| name);
    name == "127.0.0.1" || name.eq_ignore_ascii_case("localhost")
}

/// The file, folder page or redirect for a request target; `None` is a 404.
fn find(root: &Path, target: &str) -> Option<Reply> {
    let raw = target.split(['?', '#']).next()?.trim_start_matches('/');
    let wanted = percent_decode(raw)?;
    // Resolved first, so neither `..` nor a symlink leads out of the folder.
    let mut path = fs::canonicalize(root.join(wanted.trim_start_matches(['/', '\\']))).ok()?;
    if !path.starts_with(root) {
        return None;
    }
    if path.is_dir() {
        if !raw.is_empty() && !raw.ends_with('/') {
            let mut reply = Reply::text("301 Moved Permanently", "moved");
            reply.header = format!("Location: /{raw}/\r\n");
            return Some(reply);
        }
        let index = path.join("index.html");
        if !index.is_file() {
            return Some(Reply {
                status: "200 OK",
                mime: "text/html; charset=utf-8",
                header: String::new(),
                body: Body::Text(listing(&path)?),
            });
        }
        path = fs::canonicalize(index).ok()?;
        if !path.starts_with(root) {
            return None;
        }
    }
    Some(Reply {
        status: "200 OK",
        mime: mime(&path),
        header: String::new(),
        body: Body::File(fs::File::open(&path).ok()?),
    })
}

fn listing(dir: &Path) -> Option<String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    let mut out = String::from("<!doctype html><meta charset=\"utf-8\"><title>Files</title>\n<ul>\n<li><a href=\"../\">../</a></li>\n");
    for p in entries {
        let name = p.file_name()?.to_string_lossy().into_owned();
        let slash = if p.is_dir() { "/" } else { "" };
        let text = name
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        out.push_str(&format!(
            "<li><a href=\"{}{slash}\">{text}{slash}</a></li>\n",
            percent_encode(&name)
        ));
    }
    out.push_str("</ul>\n");
    Some(out)
}

fn percent_decode(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?
        } else {
            b
        });
    }
    String::from_utf8(out).ok().filter(|s| !s.contains('\0'))
}

fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn mime(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match ext.to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "txt" | "md" | "log" | "csv" => "text/plain; charset=utf-8",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "pdf" => "application/pdf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}
