//! A page on this computer for one set of choices, such as the
//! `ath mcp install` menu when an agent runs the command (spec section 14.2).
//!
//! The page listens on `127.0.0.1` only, at an address with a random path, and
//! accepts one submission. A request must name that host and port, so a web page
//! elsewhere cannot reach it through a renamed address. A submission must come
//! from the page itself: its `Origin` must be the page's, and it must carry a
//! random value written into the form. Nothing is cached, and the page cannot be
//! framed by another site.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

/// How long a page waits for its submission.
pub const WAIT: Duration = Duration::from_secs(600);

/// The most a submission may hold.
const LIMIT: usize = 256 * 1024;

/// How long one request may take to arrive, from its first byte to its last. The
/// page answers one request at a time, so a slow one must not hold the others.
const REQUEST_TIME: Duration = Duration::from_secs(10);

/// A submitted form: every name and value, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Form(pub Vec<(String, String)>);

impl Form {
    /// The first value for `name`.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }

    /// Every value for `name`.
    pub fn all(&self, name: &str) -> Vec<String> {
        self.0.iter().filter(|(key, _)| key == name).map(|(_, value)| value.clone()).collect()
    }

    /// Read an `application/x-www-form-urlencoded` body.
    pub fn parse(body: &str) -> Form {
        Form(
            body.split('&')
                .filter(|pair| !pair.is_empty())
                .map(|pair| {
                    let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                    (decode(name), decode(value))
                })
                .collect(),
        )
    }
}

/// One page, listening.
pub struct Page {
    listener: TcpListener,
    port: u16,
    path: String,
    nonce: String,
}

fn random() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}

impl Page {
    /// Listen on a free port on `127.0.0.1`.
    pub fn open() -> Result<Page, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|error| format!("cannot open a page on this computer: {error}"))?;
        let port = listener.local_addr().map_err(|error| error.to_string())?.port();
        listener.set_nonblocking(true).map_err(|error| error.to_string())?;
        Ok(Page { listener, port, path: format!("/{}", random()), nonce: random() })
    }

    /// The page's address.
    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}{}", self.port, self.path)
    }

    /// The hidden form field every submission must carry.
    pub fn nonce_field(&self) -> String {
        format!("<input type=\"hidden\" name=\"nonce\" value=\"{}\">", self.nonce)
    }

    /// Serve the page until a submission is accepted, or until `wait` passes.
    /// `show` writes the page's body, with an error from the last submission.
    /// `accept` reads a submission and returns its value and the body to show
    /// once it is done, or an error to show on the page.
    pub fn serve<T>(
        &self,
        wait: Duration,
        show: impl FnMut(Option<&str>) -> String,
        accept: impl FnMut(&Form) -> Result<(T, String), String>,
    ) -> Result<T, String> {
        self.serve_while(wait, || true, show, accept)
    }

    /// [`Page::serve`], which also stops as soon as `open` turns false, for
    /// example when the athlete declined to open the page.
    pub fn serve_while<T>(
        &self,
        wait: Duration,
        open: impl Fn() -> bool,
        mut show: impl FnMut(Option<&str>) -> String,
        mut accept: impl FnMut(&Form) -> Result<(T, String), String>,
    ) -> Result<T, String> {
        let deadline = Instant::now() + wait;
        let late =
            || format!("the page was not sent within {} minutes, so nothing was changed", wait.as_secs().div_ceil(60));
        loop {
            if !open() {
                return Err("the page was closed, so nothing was changed".to_string());
            }
            if Instant::now() > deadline {
                return Err(late());
            }
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if let Some(value) = self.answer(stream, deadline, &mut show, &mut accept) {
                        return Ok(value);
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(error) => return Err(error.to_string()),
            }
        }
    }

    fn answer<T>(
        &self,
        stream: TcpStream,
        deadline: Instant,
        show: &mut impl FnMut(Option<&str>) -> String,
        accept: &mut impl FnMut(&Form) -> Result<(T, String), String>,
    ) -> Option<T> {
        let _ = stream.set_nonblocking(false);
        let Ok(request) = Request::read(&stream, Instant::now() + REQUEST_TIME) else {
            reply(&stream, "400 Bad Request", &message_page("This request could not be read."));
            return None;
        };
        let host = format!("127.0.0.1:{}", self.port);
        if request.header("host") != Some(host.as_str()) {
            reply(&stream, "421 Misdirected Request", &message_page("This page answers only at its own address."));
            return None;
        }
        if request.target != self.path {
            reply(&stream, "404 Not Found", &message_page("Not found."));
            return None;
        }
        match request.method.as_str() {
            "GET" => {
                reply(&stream, "200 OK", &show(None));
                None
            }
            "POST" => {
                // A browser may send `Origin: null` for a form on this page; the
                // random form value and `Sec-Fetch-Site` still guard the form,
                // and a form from another site names that site.
                let origin = format!("http://{host}");
                let same_origin = request.header("origin").is_none_or(|value| value == origin || value == "null")
                    && request.header("sec-fetch-site").is_none_or(|value| value == "same-origin");
                let form = Form::parse(&String::from_utf8_lossy(&request.body));
                if !same_origin || form.get("nonce") != Some(self.nonce.as_str()) {
                    reply(&stream, "403 Forbidden", &message_page("This form did not come from this page."));
                    return None;
                }
                if Instant::now() > deadline {
                    reply(&stream, "410 Gone", &message_page("This page has closed. Run the command again."));
                    return None;
                }
                match accept(&form) {
                    Ok((value, done)) => {
                        reply(&stream, "200 OK", &done);
                        Some(value)
                    }
                    Err(error) => {
                        reply(&stream, "200 OK", &show(Some(&error)));
                        None
                    }
                }
            }
            _ => {
                reply(&stream, "405 Method Not Allowed", &message_page("Not allowed."));
                None
            }
        }
    }
}

struct Request {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

/// A stream whose every read must finish before one moment.
struct Timed<'a> {
    stream: &'a TcpStream,
    until: Instant,
}

impl Read for Timed<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        let mut stream = self.stream;
        stream.read(buffer)
    }
}

impl Request {
    fn read(stream: &TcpStream, until: Instant) -> Result<Request, ()> {
        let mut reader = BufReader::new(Timed { stream, until }).take(LIMIT as u64 + 16 * 1024);
        let mut line = String::new();
        reader.read_line(&mut line).map_err(|_| ())?;
        let mut words = line.split_whitespace();
        let method = words.next().ok_or(())?.to_string();
        let target = words.next().ok_or(())?.to_string();
        let mut headers = Vec::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).map_err(|_| ())?;
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            if headers.len() > 100 {
                return Err(());
            }
            if let Some((name, value)) = line.split_once(':') {
                headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
            }
        }
        let length: usize = headers
            .iter()
            .find(|(name, _)| name == "content-length")
            .and_then(|(_, value)| value.parse().ok())
            .unwrap_or(0);
        if length > LIMIT {
            return Err(());
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).map_err(|_| ())?;
        Ok(Request { method, target, headers, body })
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
}

fn reply(mut stream: &TcpStream, status: &str, body: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: same-origin\r\nX-Frame-Options: DENY\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.flush();
}

/// HTML-escape `text`.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

/// A whole page around `body`, which is already HTML.
pub fn document(title: &str, body: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <title>{}</title><style>{STYLE}</style></head><body><main>{body}</main></body></html>\n",
        escape(title)
    )
}

fn message_page(text: &str) -> String {
    document("Athletic Standard", &format!("<p>{}</p>", escape(text)))
}

const STYLE: &str = "body{font:16px/1.5 system-ui,sans-serif;margin:0;color:#1b1b1b;background:#fafafa}\
main{max-width:40rem;margin:0 auto;padding:1.5rem}\
fieldset{border:1px solid #ccc;border-radius:8px;margin:0 0 1.25rem;padding:.75rem 1rem}\
legend{font-weight:600;padding:0 .25rem}\
label{display:block;margin:.35rem 0}\
.note{color:#555;font-size:.9rem}\
.error{background:#fde8e8;border:1px solid #e0a0a0;border-radius:8px;padding:.75rem 1rem}\
input[type=text]{width:100%;box-sizing:border-box;padding:.4rem;font:inherit}\
button{font:inherit;padding:.5rem 1.25rem;border-radius:8px;border:1px solid #333;background:#1b1b1b;color:#fff}\
@media (prefers-color-scheme:dark){body{background:#151515;color:#eee}.note{color:#aaa}fieldset{border-color:#444}\
.error{background:#3a1d1d;border-color:#844}button{background:#eee;color:#111}}";

fn decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = |at: usize| {
            bytes
                .get(at..at + 2)
                .and_then(|pair| std::str::from_utf8(pair).ok())
                .and_then(|text| u8::from_str_radix(text, 16).ok())
        };
        match bytes[index] {
            b'+' => out.push(b' '),
            b'%' if hex(index + 1).is_some() => {
                out.push(hex(index + 1).expect("checked"));
                index += 2;
            }
            byte => out.push(byte),
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(address: &str, request: &str) -> String {
        let port_and_path = address.trim_start_matches("http://127.0.0.1:");
        let port = port_and_path.split('/').next().unwrap();
        let mut stream = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        text
    }

    #[test]
    fn the_page_answers_only_its_own_address_and_its_own_form() {
        let page = Page::open().unwrap();
        let address = page.address();
        let path = address.rsplit('/').next().unwrap().to_string();
        let port = address.trim_start_matches("http://127.0.0.1:").split('/').next().unwrap().to_string();
        let nonce = page.nonce.clone();
        let client = std::thread::spawn(move || {
            let host = format!("127.0.0.1:{port}");
            let renamed = send(&address, &format!("GET /{path} HTTP/1.1\r\nHost: evil.example:{port}\r\n\r\n"));
            assert!(renamed.starts_with("HTTP/1.1 421"), "{renamed}");
            let guessed = send(&address, &format!("GET /other HTTP/1.1\r\nHost: {host}\r\n\r\n"));
            assert!(guessed.starts_with("HTTP/1.1 404"), "{guessed}");
            let shown = send(&address, &format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\n\r\n"));
            assert!(shown.contains("Cache-Control: no-store") && shown.contains("the form"), "{shown}");
            let body = "nonce=wrong&answer=a";
            let forged = send(
                &address,
                &format!("POST /{path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n{body}", body.len()),
            );
            assert!(forged.starts_with("HTTP/1.1 403"), "{forged}");
            let body = format!("nonce={nonce}&answer=a+b%21");
            let elsewhere = send(
                &address,
                &format!(
                    "POST /{path} HTTP/1.1\r\nHost: {host}\r\nOrigin: https://evil.example\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                ),
            );
            assert!(elsewhere.starts_with("HTTP/1.1 403"), "{elsewhere}");
            let empty = format!("nonce={nonce}");
            let refused = send(
                &address,
                &format!("POST /{path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n{empty}", empty.len()),
            );
            assert!(refused.contains("needs an answer"), "{refused}");
            let done = send(
                &address,
                &format!(
                    "POST /{path} HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                ),
            );
            assert!(done.contains("Done"), "{done}");
        });
        let value = page
            .serve(
                Duration::from_secs(30),
                |error| document("Test", &format!("the form {}", error.map(escape).unwrap_or_default())),
                |form| match form.get("answer") {
                    Some(answer) => Ok((answer.to_string(), document("Test", "Done"))),
                    None => Err("this needs an answer".to_string()),
                },
            )
            .unwrap();
        client.join().unwrap();
        assert_eq!(value, "a b!");
    }

    #[test]
    fn a_page_nobody_sends_gives_up() {
        let page = Page::open().unwrap();
        let error = page.serve(Duration::from_millis(100), |_| String::new(), |_| Ok(((), String::new()))).unwrap_err();
        assert!(error.contains("nothing was changed"));
        assert_eq!(escape("<a href=\"x\">'&'</a>"), "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;");
    }
}

#[cfg(test)]
mod slow {
    use super::*;

    #[test]
    fn a_slow_request_does_not_hold_the_page() {
        let page = Page::open().unwrap();
        let address = page.address();
        let host = address.trim_start_matches("http://").split('/').next().unwrap().to_string();
        let path = address.rsplit('/').next().unwrap().to_string();
        let nonce = page.nonce.clone();
        let client = std::thread::spawn(move || {
            // One byte, and then nothing.
            let mut slow = TcpStream::connect(&host).unwrap();
            slow.write_all(b"G").unwrap();
            let started = Instant::now();
            let body = format!("nonce={nonce}&answer=yes");
            let mut stream = TcpStream::connect(&host).unwrap();
            write!(stream, "POST /{path} HTTP/1.1\r\nHost: {host}\r\nContent-Length: {}\r\n\r\n{body}", body.len())
                .unwrap();
            let mut reply = String::new();
            stream.read_to_string(&mut reply).unwrap();
            assert!(reply.contains("Done"), "{reply}");
            assert!(started.elapsed() < REQUEST_TIME + Duration::from_secs(5), "the slow request was cut off");
            drop(slow);
        });
        let value = page
            .serve(
                Duration::from_secs(60),
                |_| String::new(),
                |form| Ok((form.get("answer").unwrap().to_string(), "Done".to_string())),
            )
            .unwrap();
        client.join().unwrap();
        assert_eq!(value, "yes");
    }
}

#[cfg(test)]
mod browsers {
    use super::*;

    /// Send a form the way a browser does: with `Origin: null` or the page's own
    /// origin, and `Sec-Fetch-Site`.
    fn post(address: &str, origin: &str, site: &str, body: &str) -> String {
        let rest = address.trim_start_matches("http://");
        let (host, path) = rest.split_once('/').unwrap();
        let mut stream = TcpStream::connect(host).unwrap();
        let origin = origin.replace("<page>", &format!("http://{host}"));
        write!(
            stream,
            "POST /{path} HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\nSec-Fetch-Site: {site}\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    }

    #[test]
    fn a_form_a_browser_sends_is_taken_and_a_form_from_another_site_is_not() {
        let page = Page::open().unwrap();
        let address = page.address();
        let nonce = page.nonce.clone();
        let client = std::thread::spawn(move || {
            let body = format!("nonce={nonce}&answer=yes");
            let foreign = post(&address, "https://evil.example", "cross-site", &body);
            assert!(foreign.starts_with("HTTP/1.1 403"), "{foreign}");
            let framed = post(&address, "null", "cross-site", &body);
            assert!(framed.starts_with("HTTP/1.1 403"), "a null origin from another site is refused: {framed}");
            post(&address, "null", "same-origin", &body)
        });
        let value = page
            .serve(
                Duration::from_secs(60),
                |_| String::new(),
                |form| Ok((form.get("answer").unwrap().to_string(), "Done".to_string())),
            )
            .unwrap();
        let reply = client.join().unwrap();
        assert!(reply.contains("Done"), "{reply}");
        assert!(reply.contains("Referrer-Policy: same-origin"), "{reply}");
        assert_eq!(value, "yes");
    }
}
