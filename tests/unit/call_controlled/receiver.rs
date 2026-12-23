//! Independent controlled receiver (cases.zh-CN.md §0 lane `c`, §4.1).
//!
//! A plain TCP listener on 127.0.0.1 only. It shares no code with the
//! production encoder, transport or SSE parser. Every request whose head
//! arrives is counted before any reply is written, so the count is fixed by
//! the time the sender returns. The body stays in memory for digest and
//! decode checks and never reaches evidence. The bearer value is only compared
//! against the controlled test credential and is never stored.
use super::{CRED, MODEL};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

const MAX_HEAD: usize = 64 * 1024;
const MAX_BODY: usize = 8 * 1024 * 1024;
/// Visible output carried by `sse()`, split over two deltas.
pub(super) const OUTPUT: &str = "MK-OUT-1 controlled answer";
pub(super) const REMOTE_ID: &str = "chatcmpl-controlled-1";

#[derive(Clone, Copy)]
pub(super) enum Reply {
    /// A terminal Chat Completions stream (`sse()`).
    Complete,
    /// Read the whole request, then close without any response byte.
    Drop,
}

#[derive(Clone)]
pub(super) struct Arrival {
    pub method: String,
    pub path: String,
    pub bearer: bool,
    pub body: Vec<u8>,
}

pub(super) struct Receiver {
    port: u16,
    arrivals: Arc<Mutex<Vec<Arrival>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Receiver {
    pub(super) fn start(reply: Reply) -> Receiver {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind controlled receiver");
        let port = listener.local_addr().expect("receiver address").port();
        let arrivals = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, halt) = (Arc::clone(&arrivals), Arc::clone(&stop));
        let thread = std::thread::Builder::new()
            .name("controlled-receiver".into())
            .spawn(move || {
                for conn in listener.incoming() {
                    if halt.load(SeqCst) {
                        break;
                    }
                    let Ok(mut stream) = conn else { continue };
                    if let Some(arrival) = read_request(&mut stream) {
                        seen.lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .push(arrival);
                        if let Reply::Complete = reply {
                            let _ = stream.write_all(&response());
                            let _ = stream.flush();
                        }
                    }
                    let _ = stream.shutdown(Shutdown::Both);
                }
            })
            .expect("spawn controlled receiver");
        Receiver {
            port,
            arrivals,
            stop,
            thread: Some(thread),
        }
    }

    pub(super) fn port(&self) -> u16 {
        self.port
    }

    pub(super) fn count(&self) -> usize {
        self.arrivals
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    pub(super) fn arrivals(&self) -> Vec<Arrival> {
        self.arrivals
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        // Wakes the blocking accept. It sends no request, so it is not counted.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The exact SSE body the receiver sends: role delta, two content deltas, a
/// separate `finish_reason` frame, a separate empty-`choices` usage frame and
/// the terminal `[DONE]`.
pub(super) fn sse() -> Vec<u8> {
    let chunk = |delta: Value, finish: Value| {
        json!({
            "id": REMOTE_ID,
            "object": "chat.completion.chunk",
            "created": 1_900_000_000u64,
            "model": MODEL,
            "choices": [{ "index": 0, "delta": delta, "finish_reason": finish }],
        })
    };
    let usage = json!({
        "id": REMOTE_ID,
        "object": "chat.completion.chunk",
        "created": 1_900_000_000u64,
        "model": MODEL,
        "choices": [],
        "usage": {
            "prompt_tokens": 10,
            "completion_tokens": 3,
            "total_tokens": 13,
            "prompt_cache_hit_tokens": 0,
            "prompt_cache_miss_tokens": 10,
            "prompt_tokens_details": { "cached_tokens": 0 },
        },
    });
    let frames = [
        chunk(json!({ "role": "assistant", "content": "" }), Value::Null),
        chunk(json!({ "content": "MK-OUT-1 " }), Value::Null),
        chunk(json!({ "content": "controlled answer" }), Value::Null),
        chunk(json!({}), json!("stop")),
        usage,
    ];
    let mut out = Vec::new();
    for frame in frames {
        out.extend_from_slice(b"data: ");
        out.extend_from_slice(&serde_json::to_vec(&frame).expect("frame"));
        out.extend_from_slice(b"\n\n");
    }
    out.extend_from_slice(b"data: [DONE]\n\n");
    out
}

fn response() -> Vec<u8> {
    let body = sse();
    let mut out = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(&body);
    out
}

fn read_request(stream: &mut TcpStream) -> Option<Arrival> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .ok()?;
    let mut r = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    if r.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let path = parts.next()?.to_owned();
    let (mut length, mut chunked, mut bearer, mut expect) = (0usize, false, false, false);
    let mut head = line.len();
    loop {
        let mut h = String::new();
        let n = r.read_line(&mut h).ok()?;
        head += n;
        if n == 0 || head > MAX_HEAD {
            return None;
        }
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        let (k, v) = h.split_once(':')?;
        let v = v.trim();
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => length = v.parse().ok()?,
            "transfer-encoding" => chunked = v.eq_ignore_ascii_case("chunked"),
            "authorization" => bearer = v == format!("Bearer {CRED}"),
            "expect" => expect = v.eq_ignore_ascii_case("100-continue"),
            _ => {}
        }
    }
    if expect {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").ok()?;
    }
    let body = if chunked {
        read_chunked(&mut r)
    } else {
        let mut b = Vec::new();
        let _ = (&mut r)
            .take(length.min(MAX_BODY) as u64)
            .read_to_end(&mut b);
        b
    };
    Some(Arrival {
        method,
        path,
        bearer,
        body,
    })
}

fn read_chunked(r: &mut impl BufRead) -> Vec<u8> {
    let mut body = Vec::new();
    loop {
        let mut size = String::new();
        if r.read_line(&mut size).unwrap_or(0) == 0 {
            return body;
        }
        let hex = size.trim().split(';').next().unwrap_or("");
        let Ok(n) = usize::from_str_radix(hex, 16) else {
            return body;
        };
        if n == 0 || body.len() + n > MAX_BODY {
            return body;
        }
        let start = body.len();
        body.resize(start + n, 0);
        if r.read_exact(&mut body[start..]).is_err() {
            body.truncate(start);
            return body;
        }
        let mut crlf = [0u8; 2];
        if r.read_exact(&mut crlf).is_err() {
            return body;
        }
    }
}
