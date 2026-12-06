//! HTTP as `wget` needs it: split a URL, write an HTTP/1.0 request, read the response's head.
use alloc::format;
use alloc::string::String;

#[derive(Debug, PartialEq, Eq)]
pub struct Url { pub host: String, pub port: u16, pub path: String, pub https: bool }

/// `[http://|https://]host[:port][/path]`; None for another scheme or a bad port.
pub fn url(s: &str) -> Option<Url> {
    let (https, rest) = match s.split_once("://") { Some(("http", r)) => (false, r), Some(("https", r)) => (true, r), Some(_) => return None, None => (false, s) };
    let (authority, path) = match rest.find('/') { Some(i) => (&rest[..i], &rest[i..]), None => (rest, "/") };
    let (host, port) = match authority.split_once(':') { Some((h, p)) => (h, p.parse().ok()?), None => (authority, if https { 443 } else { 80 }) };
    if host.is_empty() || s.bytes().any(|b| b <= b' ') { return None; }
    Some(Url { host: String::from(host), port, path: String::from(path), https })
}

impl Url {
    /// HTTP/1.0: the server sends the body as it is and closes, so no chunked coding to undo.
    pub fn request(&self) -> String {
        let host = if self.port == if self.https { 443 } else { 80 } { self.host.clone() } else { format!("{}:{}", self.host, self.port) };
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

// ---------------------------------------------------------------- the server side (`httpd`)

/// The request line of `b` once all of its head has arrived: (method, path). None while it has not, or when it is no HTTP.
pub fn request_line(b: &[u8]) -> Option<(String, String)> {
    let end = b.windows(4).position(|w| w == b"\r\n\r\n").or_else(|| b.windows(2).position(|w| w == b"\n\n"))?;
    let text = core::str::from_utf8(&b[..end]).ok()?;
    let mut f = text.lines().next()?.split(' ');
    let (m, p, v) = (f.next()?, f.next()?, f.next()?);
    if !v.starts_with("HTTP/") || !p.starts_with('/') { return None; }
    Some((String::from(m), String::from(p)))
}

/// A request path as a path below the served directory: the query is dropped, %XX undone, and anything that could
/// leave the directory (`..`, a backslash, a NUL) refused. Returns the parts, empty for the directory itself.
pub fn safe_path(path: &str) -> Option<alloc::vec::Vec<String>> {
    let path = path.split(['?', '#']).next().unwrap_or("");
    let mut raw = alloc::vec::Vec::new();
    let b = path.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let h = core::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            raw.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else { raw.push(b[i]); i += 1; }
    }
    let s = String::from_utf8(raw).ok()?;
    if s.contains(['\\', '\0']) { return None; }
    let mut parts = alloc::vec::Vec::new();
    for p in s.split('/') {
        match p { "" | "." => {} ".." => return None, p => parts.push(String::from(p)) }
    }
    Some(parts)
}

/// The Content-Type for a file name.
pub fn mime(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "html" | "htm" => "text/html", "txt" | "md" | "rs" | "c" | "h" | "log" | "sh" | "toml" | "ini" => "text/plain", "css" => "text/css",
        "js" => "text/javascript", "json" => "application/json", "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "gif" => "image/gif",
        "svg" => "image/svg+xml", "pdf" => "application/pdf", _ => "application/octet-stream",
    }
}

/// The head of an HTTP/1.0 response.
pub fn response_head(status: u16, mime: &str, length: usize) -> String {
    let reason = match status { 200 => "OK", 400 => "Bad Request", 403 => "Forbidden", 404 => "Not Found", 405 => "Method Not Allowed", _ => "Error" };
    format!("HTTP/1.0 {} {}\r\nServer: nova-httpd\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", status, reason, mime, length)
}

/// Escape text for HTML.
pub fn escape(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() { match c { '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"), '&' => o.push_str("&amp;"), '"' => o.push_str("&quot;"), c => o.push(c) } }
    o
}
