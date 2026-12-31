// A small HTTP/1.1 server side for the iPhone web app: one request per connection, a body of
// known length, plain or chunked (streamed) answers and the WebSocket handshake. No new crate:
// the WebSocket framing after the handshake is tokio-tungstenite, already in the tree.

use std::collections::HashMap;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const MAX_HEAD: usize = 16 * 1024;

#[derive(Debug, Default, Clone)]
pub struct Request {
    pub method: String,
    /// The path without the query.
    pub path: String,
    pub query: HashMap<String, String>,
    /// Lowercase names.
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(|s| s.as_str())
    }
}

#[derive(Debug, PartialEq)]
pub enum ReadError {
    Closed,
    Bad,
    TooBig,
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                match std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()).ok_or(()) {
                    Ok(v) => {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses the head (everything before the blank line).
pub fn parse_head(head: &str) -> Result<Request, ReadError> {
    let mut lines = head.split("\r\n");
    let first = lines.next().ok_or(ReadError::Bad)?;
    let mut parts = first.split(' ');
    let (Some(method), Some(target), Some(version)) = (parts.next(), parts.next(), parts.next()) else { return Err(ReadError::Bad) };
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') || method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(ReadError::Bad);
    }
    let (path, q) = target.split_once('?').unwrap_or((target, ""));
    if path.contains("..") || path.contains('\\') {
        return Err(ReadError::Bad);
    }
    let query = q.split('&').filter(|p| !p.is_empty()).map(|p| {
        let (k, v) = p.split_once('=').unwrap_or((p, ""));
        (decode(k), decode(v))
    });
    let mut headers = HashMap::new();
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { return Err(ReadError::Bad) };
        headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
    }
    Ok(Request { method: method.into(), path: path.into(), query: query.collect(), headers, body: Vec::new() })
}

/// Reads one request; the body may be at most `max_body(path)` bytes.
pub async fn read_request<R: AsyncRead + Unpin>(r: &mut R, max_body: impl Fn(&str) -> usize) -> Result<Request, ReadError> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p;
        }
        if buf.len() > MAX_HEAD {
            return Err(ReadError::TooBig);
        }
        let n = r.read(&mut chunk).await.map_err(|_| ReadError::Closed)?;
        if n == 0 {
            return Err(ReadError::Closed);
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = std::str::from_utf8(&buf[..end]).map_err(|_| ReadError::Bad)?;
    let mut req = parse_head(head)?;
    if req.headers.contains_key("transfer-encoding") {
        return Err(ReadError::Bad);
    }
    let len: usize = match req.header("content-length") {
        Some(v) => v.parse().map_err(|_| ReadError::Bad)?,
        None => 0,
    };
    if len > max_body(&req.path) {
        return Err(ReadError::TooBig);
    }
    let mut body = buf[end + 4..].to_vec();
    while body.len() < len {
        let n = r.read(&mut chunk).await.map_err(|_| ReadError::Closed)?;
        if n == 0 {
            return Err(ReadError::Closed);
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(len);
    req.body = body;
    Ok(req)
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        101 => "Switching Protocols",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        410 => "Gone",
        413 => "Payload Too Large",
        421 => "Misdirected Request",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Error",
    }
}

/// Headers on every answer: no framing, no sniffing, no referrer, a strict CSP, no CORS.
pub const SAFE_HEADERS: &str = "X-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Opener-Policy: same-origin\r\nCross-Origin-Resource-Policy: same-origin\r\nContent-Security-Policy: default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' blob: data:; media-src 'self' blob:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\nPermissions-Policy: camera=(), geolocation=()\r\n";

pub fn head_bytes(status: u16, content_type: &str, len: Option<usize>, cache: &str) -> Vec<u8> {
    let mut h = format!("HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nCache-Control: {cache}\r\n{SAFE_HEADERS}Connection: close\r\n", reason(status));
    match len {
        Some(n) => h.push_str(&format!("Content-Length: {n}\r\n")),
        None => h.push_str("Transfer-Encoding: chunked\r\n"),
    }
    h.push_str("\r\n");
    h.into_bytes()
}

pub async fn respond<W: AsyncWrite + Unpin>(w: &mut W, status: u16, content_type: &str, body: &[u8], cache: &str) -> std::io::Result<()> {
    w.write_all(&head_bytes(status, content_type, Some(body.len()), cache)).await?;
    w.write_all(body).await?;
    w.flush().await
}

pub async fn json<W: AsyncWrite + Unpin>(w: &mut W, status: u16, v: &serde_json::Value) -> std::io::Result<()> {
    respond(w, status, "application/json", v.to_string().as_bytes(), "no-store").await
}

/// One chunk of a chunked answer (an NDJSON line, say).
pub async fn chunk<W: AsyncWrite + Unpin>(w: &mut W, data: &[u8]) -> std::io::Result<()> {
    if data.is_empty() {
        return Ok(());
    }
    w.write_all(format!("{:x}\r\n", data.len()).as_bytes()).await?;
    w.write_all(data).await?;
    w.write_all(b"\r\n").await?;
    w.flush().await
}

pub async fn end_chunks<W: AsyncWrite + Unpin>(w: &mut W) -> std::io::Result<()> {
    w.write_all(b"0\r\n\r\n").await?;
    w.flush().await
}

/// Sec-WebSocket-Accept for a client's key (RFC 6455).
pub fn ws_accept(key: &str) -> String {
    use base64::Engine;
    let d = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes());
    base64::engine::general_purpose::STANDARD.encode(d.as_ref())
}

pub fn is_ws_upgrade(req: &Request) -> bool {
    req.method == "GET"
        && req.header("upgrade").is_some_and(|u| u.eq_ignore_ascii_case("websocket"))
        && req.header("sec-websocket-key").is_some_and(|k| k.len() == 24)
        && req.header("sec-websocket-version") == Some("13")
}

pub fn ws_response(key: &str) -> Vec<u8> {
    format!("HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n", ws_accept(key)).into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_request() {
        let r = parse_head("GET /api/ws?d=ab%20c&t=12 HTTP/1.1\r\nHost: x:1\r\nUpgrade: websocket").unwrap();
        assert_eq!(r.path, "/api/ws");
        assert_eq!(r.query["d"], "ab c");
        assert_eq!(r.header("host"), Some("x:1"));
        assert!(parse_head("GET ../etc HTTP/1.1").is_err());
        assert!(parse_head("GET /a/../b HTTP/1.1").is_err());
        assert!(parse_head("get / HTTP/1.1").is_err());
        assert!(parse_head("GET / HTTP/2").is_err());
    }

    #[test]
    fn websocket_accept_matches_the_rfc() {
        assert_eq!(ws_accept("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }

    #[tokio::test]
    async fn reads_a_body_and_refuses_a_big_one() {
        let raw = b"POST /api/chat HTTP/1.1\r\nContent-Length: 5\r\n\r\nhello".to_vec();
        let r = read_request(&mut &raw[..], |_| 10).await.unwrap();
        assert_eq!(r.body, b"hello");
        assert_eq!(read_request(&mut &raw[..], |_| 4).await.unwrap_err(), ReadError::TooBig);
        let chunked = b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
        assert_eq!(read_request(&mut &chunked[..], |_| 10).await.unwrap_err(), ReadError::Bad);
    }
}
