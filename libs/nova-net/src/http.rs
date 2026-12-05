//! HTTP as `wget` needs it: split a URL, write an HTTP/1.0 request, read the response's head.
use alloc::format;
use alloc::string::String;

#[derive(Debug, PartialEq, Eq)]
pub struct Url { pub host: String, pub port: u16, pub path: String }

/// `[http://]host[:port][/path]`; None for another scheme or a bad port.
pub fn url(s: &str) -> Option<Url> {
    let rest = match s.split_once("://") { Some(("http", r)) => r, Some(_) => return None, None => s };
    let (authority, path) = match rest.find('/') { Some(i) => (&rest[..i], &rest[i..]), None => (rest, "/") };
    let (host, port) = match authority.split_once(':') { Some((h, p)) => (h, p.parse().ok()?), None => (authority, 80) };
    if host.is_empty() || s.bytes().any(|b| b <= b' ') { return None; }
    Some(Url { host: String::from(host), port, path: String::from(path) })
}

impl Url {
    /// HTTP/1.0: the server sends the body as it is and closes, so no chunked coding to undo.
    pub fn request(&self) -> String {
        let host = if self.port == 80 { self.host.clone() } else { format!("{}:{}", self.host, self.port) };
        format!("GET {} HTTP/1.0\r\nHost: {}\r\nUser-Agent: nova-wget\r\nAccept: */*\r\nConnection: close\r\n\r\n", self.path, host)
    }
    /// The file name a download gets without `-O`.
    pub fn file_name(&self) -> &str {
        let p = self.path.split(['?', '#']).next().unwrap_or("");
        match p.rsplit('/').next() { Some(n) if !n.is_empty() && n != "." && n != ".." => n, _ => "index.html" }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Head { pub status: u16, pub length: Option<u64>, pub location: Option<String>, pub body_at: usize }

/// The head of a response once `b` holds all of it; None while it does not (or when this is not HTTP).
pub fn head(b: &[u8]) -> Option<Head> {
    let end = b.windows(4).position(|w| w == b"\r\n\r\n")?;
    let text = core::str::from_utf8(&b[..end]).ok()?;
    let mut lines = text.split("\r\n");
    let mut first = lines.next()?.split(' ');
    if !first.next()?.starts_with("HTTP/") { return None; }
    let mut h = Head { status: first.next()?.parse().ok()?, length: None, location: None, body_at: end + 4 };
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { continue };
        if k.eq_ignore_ascii_case("content-length") { h.length = v.trim().parse().ok(); }
        if k.eq_ignore_ascii_case("location") { h.location = Some(String::from(v.trim())); }
    }
    Some(h)
}
