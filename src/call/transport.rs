//! One fresh client per consumed permit, no pooled retry, redirect, cookies,
//! proxy discovery, decompression or model SDK. Only the body is evidence.
use super::provider::CatalogError;
use super::{Dispatch, Endpoint, Outcome, SendPermit, Transmission, now_ms, provider};
use crate::types::digest;
use std::io::{self, BufRead, BufReader, Read};
use std::time::Duration;
use ureq::http::HeaderValue;

const MAX_BODY: usize = 8 * 1024 * 1024;
const MAX_EVENT: usize = 512 * 1024;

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
    let agent = ureq::Agent::config_builder()
        .https_only(endpoint == Endpoint::OpenCode)
        .max_redirects(0)
        .http_status_as_error(false)
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(90)))
        .timeout_connect(Some(Duration::from_secs(15)))
        .build()
        .new_agent();
    Some((agent, auth))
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
        .map_err(|_| CatalogError::Transport)?;
    if response.status().as_u16() != 200 {
        return Err(CatalogError::Http(response.status().as_u16()));
    }
    let mut raw = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_BODY as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|_| CatalogError::Transport)?;
    let observed_ms = now_ms().map_err(|_| CatalogError::Invalid)?;
    if raw.len() > MAX_BODY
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
            crate::observe!("call_outbound");
        }
        self.bytes.read(buf)
    }
}

impl SendPermit {
    pub fn send(self) -> Transmission {
        let mut raw = Vec::new();
        let mut outcome = self.transfer(&mut raw).unwrap_or(Outcome::Uncertain);
        // Unexpected upstream echoes must never reach storage, even as
        // restricted frames. Also check the assembled, JSON-decoded content.
        let contains_key = |bytes: &[u8]| {
            !self.credential.is_empty()
                && bytes
                    .windows(self.credential.len())
                    .any(|w| w == self.credential.as_bytes())
        };
        if contains_key(&raw)
            || matches!(&outcome, Outcome::Complete {output, model, remote_id, native_stop, ..}
                if contains_key(output) || [model,remote_id,native_stop].into_iter()
                    .flatten().any(|s| contains_key(s.as_bytes())))
        {
            raw.clear();
            outcome = Outcome::Uncertain;
        }
        Transmission {
            slot: self.dispatch.slot,
            attempt_id: self.dispatch.attempt_id,
            raw,
            outcome,
        }
    }

    fn transfer(&self, raw: &mut Vec<u8>) -> Option<Outcome> {
        let d = &self.dispatch;
        let mut body = Body {
            dispatch: d,
            active: &self.active,
            bytes: &d.wire,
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
        let mut response = agent
            .post(format!("{base}/chat/completions"))
            .header("Authorization", auth)
            .header("Content-Type", "application/json")
            .header("Accept", "text/event-stream")
            .header("Accept-Encoding", "identity")
            .header("Content-Length", d.wire.len().to_string())
            .send(ureq::SendBody::from_reader(&mut body))
            .ok()?;
        let status = response.status().as_u16();
        if status != 200 {
            response
                .body_mut()
                .as_reader()
                .take(MAX_BODY as u64)
                .read_to_end(raw)
                .ok()?;
            // A transport error, gateway failure or bare status cannot establish
            // pre-acceptance. Keep the original attempt for verification.
            let error = serde_json::from_slice::<serde_json::Value>(raw).ok()?;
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
            || !body.bytes.is_empty()
        {
            return None;
        }
        let mut reader = response.body_mut().as_reader();
        let mut first = [0u8];
        reader.read_exact(&mut first).ok()?;
        crate::observe!("call_first_byte");
        let mut stream = provider::Stream::default();
        events(first.as_slice().chain(reader), raw, |data| {
            stream.event(data).ok()
        })?;
        Some(stream.finish())
    }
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
