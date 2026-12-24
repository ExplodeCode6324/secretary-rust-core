//! One fresh client per consumed permit, no pooled retry, redirect, cookies,
//! proxy discovery, decompression or model SDK. Only the body is evidence.
use super::provider::{CatalogError, TransportFailure};
use super::{
    Dispatch, Endpoint, Outcome, SendPermit, TransferFacts, Transmission, now_ms, provider,
};
#[cfg(test)]
use super::{Metric, TransferTiming};
use crate::types::digest;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Read};
use std::time::Duration;
#[cfg(test)]
use std::time::Instant;
use ureq::http::HeaderValue;
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

const MAX_BODY: usize = 8 * 1024 * 1024;
const MAX_EVENT: usize = 512 * 1024;

// The platform resolver can surface a generic I/O error. Retain its stage
// without examining (or ever logging) platform messages, hosts or addresses.
#[derive(Debug)]
struct ResolverStage;

impl Resolver for ResolverStage {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let addresses = DefaultResolver::default()
            .resolve(uri, config, timeout)
            .map_err(|err| match err {
                ureq::Error::Io(e) if e.kind() != io::ErrorKind::TimedOut => {
                    ureq::Error::HostNotFound
                }
                other => other,
            })?;
        // The standard connector would otherwise advance to another address
        // after a connection failure. Keep the resolver's original first choice.
        let mut only = self.empty();
        only.push(*addresses.first().ok_or(ureq::Error::HostNotFound)?);
        Ok(only)
    }
}

fn failure(error: &ureq::Error, reading: bool) -> TransportFailure {
    use ureq::Error::*;
    match error {
        HostNotFound => TransportFailure::Dns,
        ConnectionFailed | ConnectProxyFailed(_) => TransportFailure::Connect,
        Tls(_) | TlsRequired | Rustls(_) | Pem(_) => TransportFailure::Tls,
        Protocol(_) if reading => TransportFailure::Read,
        Http(_)
        | StatusCode(_)
        | Protocol(_)
        | TooManyRedirects
        | LargeResponseHeader(..)
        | RedirectFailed => TransportFailure::Http,
        Timeout(_) => TransportFailure::Timeout,
        BodyStalled => TransportFailure::Read,
        Io(e) => io_failure(e, reading),
        _ => TransportFailure::Other,
    }
}

fn io_failure(error: &io::Error, reading: bool) -> TransportFailure {
    use io::ErrorKind::*;
    // TLS handshakes on first write may arrive as InvalidData wrapping the
    // concrete TLS error. Infer its type from this client's variant without
    // relying on platform-specific messages or a second TLS dependency.
    fn wraps<T: std::error::Error + 'static>(e: &io::Error, _: fn(T) -> ureq::Error) -> bool {
        e.get_ref().is_some_and(|inner| inner.is::<T>())
    }
    if wraps(error, ureq::Error::Rustls) {
        return TransportFailure::Tls;
    }
    if let Some(inner) = error
        .get_ref()
        .and_then(|e| e.downcast_ref::<ureq::Error>())
    {
        return failure(inner, reading);
    }
    match error.kind() {
        TimedOut | WouldBlock => TransportFailure::Timeout,
        _ if reading => TransportFailure::Read,
        ConnectionRefused | NotConnected | AddrNotAvailable | HostUnreachable
        | NetworkUnreachable | ConnectionAborted | ConnectionReset | BrokenPipe => {
            TransportFailure::Connect
        }
        UnexpectedEof => TransportFailure::Read,
        _ => TransportFailure::Io,
    }
}

fn client(endpoint: Endpoint, credential: &str) -> Option<(ureq::Agent, HeaderValue)> {
    if credential.is_empty() || !credential.bytes().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    #[cfg(test)]
    if let Endpoint::Loopback(port) = endpoint
        && (port == 0 || credential != "controlled-key")
    {
        return None;
    }
    let mut auth = HeaderValue::from_str(&format!("Bearer {credential}")).ok()?;
    auth.set_sensitive(true);
    let config = ureq::Agent::config_builder()
        .https_only(endpoint == Endpoint::OpenCode)
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(90)))
        .timeout_connect(Some(Duration::from_secs(15)))
        .build();
    let agent = ureq::Agent::with_parts(config, DefaultConnector::default(), ResolverStage);
    Some((agent, auth))
}

// Also reject JSON-escaped echoes, including members outside the recognized
// schema. Raw byte checks cover non-JSON and incomplete bodies separately.
fn json_echo(value: &Value, credential: &str) -> bool {
    match value {
        Value::String(s) => s.contains(credential),
        Value::Array(a) => a.iter().any(|v| json_echo(v, credential)),
        Value::Object(o) => o
            .iter()
            .any(|(k, v)| k.contains(credential) || json_echo(v, credential)),
        _ => false,
    }
}

fn escaped_echo(bytes: &[u8], credential: &str) -> bool {
    bytes.contains(&b'\\') && provider::json::decode(bytes).is_ok_and(|v| json_echo(&v, credential))
}

// Inspect the bytes we would retain, even after a read error or an invalid
// finish. Fragment eligibility and HTTP status cannot establish secrecy.
fn safe_response(raw: &[u8], event_stream: bool, credential: &str) -> bool {
    if raw.len() > MAX_BODY
        || credential.is_empty()
        || raw
            .windows(credential.len())
            .any(|w| w == credential.as_bytes())
    {
        return false;
    }
    // An HTTP error may still carry SSE. Do not confer stream provenance
    // on it, but apply the same credential screen.
    if !event_stream
        && !raw
            .split(|&b| b == b'\n')
            .any(|line| line.starts_with(b"data:"))
    {
        return !raw.contains(&b'\\')
            || provider::json::decode(raw).is_ok_and(|v| !json_echo(&v, credential));
    }

    // Keep independent channels so interleaved reasoning and indexed tool
    // calls cannot interrupt a match. Their combined size is bounded by raw.
    let mut channels = BTreeMap::<&str, String>::new();
    let mut arguments = BTreeMap::<u64, String>::new();
    let screened = events(raw, &mut Vec::new(), |data| {
        if data == b"[DONE]" {
            return Some(());
        }
        let frame = provider::json::decode(data).ok()?;
        if json_echo(&frame, credential) {
            return None;
        }
        for choice in frame["choices"].as_array().into_iter().flatten() {
            let delta = &choice["delta"];
            for key in ["content", "reasoning_content", "reasoning", "refusal"] {
                if let Some(text) = delta[key].as_str() {
                    channels.entry(key).or_default().push_str(text);
                }
            }
            if let Some(args) = delta["function_call"]["arguments"].as_str() {
                channels.entry("function_call").or_default().push_str(args);
            }
            for call in delta["tool_calls"].as_array().into_iter().flatten() {
                if let Some(args) = call["function"]["arguments"].as_str() {
                    arguments
                        .entry(call["index"].as_u64().unwrap_or_default())
                        .or_default()
                        .push_str(args);
                }
            }
        }
        Some(())
    });
    screened.is_some()
        && channels
            .values()
            .chain(arguments.values())
            .all(|s| !s.contains(credential) && !escaped_echo(s.as_bytes(), credential))
}

pub(super) fn catalog(
    endpoint: Endpoint,
    credential: &str,
) -> Result<(Vec<u8>, u64), CatalogError> {
    let (agent, auth) = client(endpoint, credential).ok_or(CatalogError::Invalid)?;
    let url = match endpoint {
        Endpoint::OpenCode => "https://opencode.ai/inference/v1/models".to_owned(),
        #[cfg(test)]
        Endpoint::Loopback(port) => format!("http://127.0.0.1:{port}/inference/v1/models"),
    };
    crate::observe!("call_capability_get");
    let mut response = agent
        .get(url)
        .header("Authorization", auth)
        .header("Accept", "application/json")
        .header("Accept-Encoding", "identity")
        .call()
        .map_err(|err| CatalogError::Network(failure(&err, false)))?;
    if response.status().as_u16() != 200 {
        return Err(CatalogError::Http(response.status().as_u16()));
    }
    let mut raw = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_BODY as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|err| CatalogError::Network(io_failure(&err, true)))?;
    let observed_ms = now_ms().map_err(|_| CatalogError::Invalid)?;
    if raw.len() > MAX_BODY
        || escaped_echo(&raw, credential)
        || raw
            .windows(credential.len())
            .any(|part| part == credential.as_bytes())
    {
        return Err(CatalogError::Invalid);
    }
    Ok((raw, observed_ms))
}

struct Body<'a> {
    dispatch: &'a Dispatch,
    active: &'a dyn Fn() -> bool,
    bytes: &'a [u8],
    outbound: &'a mut bool,
    #[cfg(test)]
    outbound_at: &'a mut Option<Instant>,
}

impl Body<'_> {
    fn ready(&self) -> bool {
        (self.active)() && now_ms().is_ok_and(|now| now < self.dispatch.deadline_ms)
    }
}

impl Read for Body<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.bytes.is_empty() || buf.is_empty() {
            return Ok(0);
        }
        // Check after DNS/TLS as well. A lost writer lease invalidates the
        // transfer; even a partially written request is never restarted.
        if !self.ready() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if self.bytes.len() == self.dispatch.wire.len() {
            *self.outbound = true;
            #[cfg(test)]
            {
                *self.outbound_at = Some(Instant::now());
            }
            crate::observe!("call_outbound");
        }
        self.bytes.read(buf)
    }
}

#[cfg(test)]
fn elapsed_metric(start: Option<Instant>, at: Option<Instant>) -> Metric {
    match (start, at) {
        (Some(s), Some(t)) => Metric::Known(
            t.saturating_duration_since(s)
                .as_micros()
                .try_into()
                .unwrap_or(u64::MAX),
        ),
        _ => Metric::Unknown,
    }
}

impl SendPermit {
    pub fn send(self) -> Transmission {
        let mut raw = Vec::new();
        let mut event_stream = false;
        let mut facts = TransferFacts::default();
        #[cfg(test)]
        let mut timing = TransferTiming::default();
        let mut outcome = self
            .transfer(
                &mut raw,
                &mut event_stream,
                &mut facts,
                #[cfg(test)]
                &mut timing,
            )
            .unwrap_or(Outcome::Uncertain);
        if !safe_response(&raw, event_stream, &self.credential) {
            raw = Vec::new();
            outcome = Outcome::Uncertain;
        }
        Transmission {
            slot: self.dispatch.slot,
            attempt_id: self.dispatch.attempt_id,
            raw: super::RawResponse {
                bytes: raw,
                event_stream,
            },
            outcome,
            facts: Some(facts),
            #[cfg(test)]
            timing,
        }
    }

    fn transfer(
        &self,
        raw: &mut Vec<u8>,
        event_stream: &mut bool,
        facts: &mut TransferFacts,
        #[cfg(test)] timing: &mut TransferTiming,
    ) -> Option<Outcome> {
        let d = &self.dispatch;
        #[cfg(test)]
        let mut outbound_at = None;
        let (mut response, body_done) = {
            let mut body = Body {
                dispatch: d,
                active: &self.active,
                bytes: &d.wire,
                outbound: &mut facts.outbound,
                #[cfg(test)]
                outbound_at: &mut outbound_at,
            };
            if d.wire.is_empty() || digest(&d.wire) != d.wire_digest || !body.ready() {
                return None;
            }
            let (agent, auth) = client(d.endpoint, &self.credential)?;
            let base = match d.endpoint {
                Endpoint::OpenCode => provider::BASE.to_owned(),
                #[cfg(test)]
                Endpoint::Loopback(port) => {
                    format!("http://127.0.0.1:{port}/inference/openai/v1")
                }
            };
            let response = agent
                .post(format!("{base}/chat/completions"))
                .header("Authorization", auth)
                .header("Content-Type", "application/json")
                .header("Accept", "text/event-stream")
                .header("Accept-Encoding", "identity")
                .header("Content-Length", d.wire.len().to_string())
                .send(ureq::SendBody::from_reader(&mut body))
                .ok()?;
            (response, body.bytes.is_empty())
        };
        let status = response.status().as_u16();
        if status != 200 {
            let read = response
                .body_mut()
                .as_reader()
                .take(MAX_BODY as u64 + 1)
                .read_to_end(raw);
            facts.first_byte = !raw.is_empty();
            #[cfg(test)]
            if facts.first_byte {
                timing.first_byte_us = elapsed_metric(outbound_at, Some(Instant::now()));
            }
            read.ok()?;
            if raw.len() > MAX_BODY {
                return None;
            }
            // A transport error, gateway failure or bare status cannot establish
            // pre-acceptance. Keep the original attempt for verification.
            let error = provider::json::decode(raw).ok()?;
            return (matches!(status, 400 | 401 | 403 | 404 | 405 | 413 | 422 | 429)
                && error
                    .get("error")
                    .is_some_and(|v| v.is_object() || v.is_string()))
            .then_some(Outcome::Rejected(status));
        }
        let mime = response.headers().get("content-type")?.to_str().ok()?;
        if !mime
            .split(';')
            .next()?
            .trim()
            .eq_ignore_ascii_case("text/event-stream")
            || !body_done
        {
            return None;
        }
        *event_stream = true;
        let mut reader = response.body_mut().as_reader();
        let mut first = [0u8];
        reader.read_exact(&mut first).ok()?;
        facts.first_byte = true;
        #[cfg(test)]
        {
            timing.first_byte_us = elapsed_metric(outbound_at, Some(Instant::now()));
        }
        crate::observe!("call_first_byte");
        let mut stream = provider::Stream::default();
        let result = events(first.as_slice().chain(reader), raw, |data| {
            stream.event(data).ok()
        });
        stream.report(facts);
        #[cfg(test)]
        {
            let (first_frame_at, first_visible_at, complete_at) = stream.timestamps();
            timing.first_frame_us = elapsed_metric(outbound_at, first_frame_at);
            timing.first_visible_us = elapsed_metric(outbound_at, first_visible_at);
            timing.complete_us = elapsed_metric(outbound_at, complete_at);
        }
        result?;
        Some(stream.finish())
    }
}

// A saved/probed stream uses the same parser without producing fresh timing
// observations or attempting outbound work.
fn replay(raw: &[u8]) -> Option<provider::Stream> {
    let mut stream = provider::Stream::default();
    events(raw, &mut Vec::new(), |data| stream.replay(data).ok())?;
    Some(stream)
}

pub(crate) fn probe_stream(raw: &[u8]) -> Outcome {
    replay(raw).map_or(Outcome::Uncertain, provider::Stream::finish)
}

pub(crate) fn probe_fragment(transmission: &Transmission) -> Option<Vec<u8>> {
    if !transmission.raw.event_stream {
        return None;
    }
    replay(transmission.raw())?.fragment()
}

// Retain the unmodified stream (including comments and CRLF). Limits apply
// before parsing so an unterminated line cannot cause unbounded buffering.
pub(super) fn events(
    reader: impl Read,
    raw: &mut Vec<u8>,
    mut visit: impl FnMut(&[u8]) -> Option<()>,
) -> Option<()> {
    let mut input = BufReader::new(reader);
    let mut data = Vec::new();
    let mut event_start = 0;
    loop {
        let start = raw.len();
        let left = (MAX_BODY - start).min(MAX_EVENT - (start - event_start));
        let n = input
            .by_ref()
            .take(left as u64 + 1)
            .read_until(b'\n', raw)
            .ok()?;
        if n == 0 {
            break;
        }
        if n > left {
            return None;
        }
        let line = raw[start..].strip_suffix(b"\n")?;
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() {
            if !data.is_empty() {
                visit(&data)?;
                data.clear();
            }
            event_start = raw.len();
        } else if let Some(value) = line.strip_prefix(b"data:") {
            if !data.is_empty() {
                data.push(b'\n');
            }
            data.extend_from_slice(value.strip_prefix(b" ").unwrap_or(value));
        } else if !(line.starts_with(b":") || line.starts_with(b"id:") || line == b"event: message")
        {
            return None;
        }
    }
    if !data.is_empty() {
        return None;
    }
    Some(())
}
