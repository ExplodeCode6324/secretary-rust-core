//! OpenCode Chat Completions, revisions 1 and 2. The adapter never authorizes a
//! request. The owner resolves references and persists the exact inspected bytes.
use super::*;
use crate::types::digest;
use hmac::{Hmac, Mac};
use serde_json::{Value, json, value::RawValue};
use sha2::Sha256;
use std::sync::LazyLock;

pub(crate) mod json;
mod step;
mod tools;
pub use step::{StepEstimate, step_estimate};
pub(crate) use step::{estimate_plan, validate_group, validate_step_tools, verify_step_model};
pub(crate) use tools::native_calls;
pub use tools::{ToolIntent, ToolResult, encode_tool_group, inspect_tool_group, tool_intents};

const MODEL: &str = "deepseek-v4.1-flash";
pub(super) const BASE: &str = "https://opencode.ai/inference/openai/v1";
const REV: u64 = 1;
const CAPABILITY_TTL_MS: u64 = 600_000;
pub(crate) const MAX_WIRE: usize = 8 * 1024 * 1024;

fn number(n: u64) -> Result<i64> {
    i64::try_from(n).map_err(|_| Error::Range)
}

fn finite(cap: Limit) -> Result<Option<i64>> {
    match cap {
        Limit::Unbounded => Ok(None),
        Limit::Unknown | Limit::Known(0) => Err(Error::Unsupported),
        Limit::Known(n) => Ok(Some(number(n)?)),
    }
}

fn tighter(a: Limit, b: Limit) -> Result<Option<i64>> {
    Ok(finite(a)?.into_iter().chain(finite(b)?).min())
}

/// How the protocol charges reasoning. Intensity controls cannot bound a
/// separately billed reasoning reserve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reasoning {
    Disabled,
    Included,
    Separate {
        hard_cap: Limit,
        shares_window: bool,
    },
    IntensityOnly,
}

pub fn usable_with_reasoning(limits: &Limits, budget: &Budget, mode: Reasoning) -> Result<i64> {
    let reserve = match mode {
        Reasoning::Disabled | Reasoning::Included if budget.reasoning == 0 => 0,
        Reasoning::Separate {
            hard_cap,
            shares_window,
        } => {
            let hard = finite(hard_cap)?.ok_or(Error::Unsupported)?;
            if budget.reasoning == 0 || number(budget.reasoning)? > hard {
                return Err(Error::Unsupported);
            }
            if shares_window { budget.reasoning } else { 0 }
        }
        _ => return Err(Error::Unsupported),
    };
    window_remaining(limits, budget, reserve)
}

/// For a planning calculation only. A prior observation can supply a lower
/// bound for an unknown input limit within its own scope and validity window.
/// This does not authorize a new destination, catalog entry or send.
pub fn input_floor(
    target: &ModelLimits,
    budget: &Budget,
    proof: &ModelLimits,
    floor: u64,
    unit: &str,
    now_ms: u64,
) -> Result<i64> {
    if target.native.input != Limit::Unknown
        || !fresh_at(proof, now_ms)
        || now_ms == 0
        || now_ms >= target.valid_until_ms
        || target.model != proof.model
        || target.version != proof.version
        || target.endpoint != proof.endpoint
        || target.adapter_rev != proof.adapter_rev
        || target.native.window != proof.native.window
        || target.native.output != proof.native.output
        || target.layout != proof.layout
        || target.no_truncation != proof.no_truncation
        || target.tools != proof.tools
        || unit != "tokens"
        || floor == 0
        || !matches!(proof.native.input, Limit::Known(n) if floor <= n)
    {
        return Err(Error::Unsupported);
    }
    let mut native = target.native.clone();
    native.input = Limit::Known(floor);
    usable(&native, budget)
}

pub fn fits(usable: i64, estimate: u64) -> Result<bool> {
    Ok(usable > 0 && number(estimate)? <= usable)
}

/// All quantities are tokens. `reasoning` is only a separate hard reserve
/// sharing the window. A negative result is meaningful for diagnostics, never
/// permission to send. Arithmetic is checked even for non-binding constraints.
pub fn usable(limits: &Limits, budget: &Budget) -> Result<i64> {
    window_remaining(limits, budget, budget.reasoning)
}

fn window_remaining(limits: &Limits, budget: &Budget, shared_reasoning: u64) -> Result<i64> {
    let cfg = &budget.configured;
    let input = tighter(limits.input, cfg.input)?;
    let window = tighter(limits.window, cfg.window)?;
    let output = tighter(limits.output, cfg.output)?;
    let o = number(budget.output)?;
    if o == 0 || output.is_some_and(|cap| o > cap) {
        return Err(Error::Unsupported);
    }
    let reserve = o
        .checked_add(number(shared_reasoning)?)
        .ok_or(Error::Range)?;
    let margin = number(budget.growth)?
        .checked_add(number(budget.safety)?)
        .ok_or(Error::Range)?;
    let shared = window
        .map(|n| n.checked_sub(reserve).ok_or(Error::Range))
        .transpose()?;
    input
        .into_iter()
        .chain(shared)
        .min()
        .ok_or(Error::Unsupported)?
        .checked_sub(margin)
        .ok_or(Error::Range)
}

/// Compare original byte sequences, never normalized or sorted copies.
pub fn prefix(left: &[u8], right: &[u8], boundary: usize) -> Result<usize> {
    let common = left.iter().zip(right).take_while(|(a, b)| a == b).count();
    if boundary == 0 || common < boundary {
        return Err(Error::Invalid);
    }
    Ok(common)
}

// Keep only this route's entry, not the caller's complete workspace catalog.
// The trusted host supplies the authenticated response, its digest links back
// to the private original. Re-derive every capability at each admission gate.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    catalog_digest: String,
    observed_ms: u64,
    valid_until_ms: u64,
    entry: Value,
}

/// Detached first failure for a bounded, credential-screened HTTP 200 body.
/// Only local labels and numeric positions are emitted. Neither remote JSON
/// keys nor serde error messages are safe diagnostics.
#[derive(Debug, Serialize)]
pub struct CatalogDiagnostic {
    pub catalog_sha256: String,
    pub bytes: usize,
    pub observed_ms: u64,
    pub time_source: &'static str,
    pub field: &'static str,
    pub reason: &'static str,
    pub line: Option<usize>,
    pub column: Option<usize>,
}

struct CatalogFault {
    kind: Error,
    field: &'static str,
    reason: &'static str,
    position: Option<(usize, usize)>,
}

type Checked<T> = std::result::Result<T, CatalogFault>;

fn fault(field: &'static str, reason: &'static str) -> CatalogFault {
    CatalogFault {
        kind: Error::Unsupported,
        field,
        reason,
        position: None,
    }
}

fn checked_number(field: &'static str, n: u64) -> Checked<u64> {
    number(n).map_err(|kind| CatalogFault {
        kind,
        ..fault(field, "out_of_range")
    })?;
    Ok(n)
}

fn required<'a>(value: &'a Value, path: &'static str) -> Checked<&'a Value> {
    value.pointer(path).ok_or_else(|| fault(path, "missing"))
}

fn positive(entry: &Value, path: &'static str) -> Checked<Limit> {
    let n = required(entry, path)?
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or_else(|| fault(path, "expected_positive_integer"))?;
    checked_number(path, n).map(Limit::Known)
}

impl Evidence {
    fn limits(&self, revision: u64) -> Checked<ModelLimits> {
        let m = &self.entry;
        if required(m, "/type")? != "chat" {
            return Err(fault("/type", "expected_chat"));
        }
        for path in ["/modalities/input", "/modalities/output"] {
            let values = required(m, path)?
                .as_array()
                .ok_or_else(|| fault(path, "expected_array"))?;
            if !values.iter().any(|v| v == "text") {
                return Err(fault(path, "missing_text"));
            }
        }
        let base = "/api/chat-completions/base_url";
        if required(m, base)? != BASE {
            return Err(fault(base, "endpoint_mismatch"));
        }
        let api = &m["api"]["chat-completions"];
        // An explicit null/wrong type is not a missing override.
        for source in ["/api/chat-completions/capabilities", "/capabilities"] {
            if let Some(c) = m.pointer(source) {
                if !c.is_object() {
                    return Err(fault(source, "expected_object"));
                }
                if c.get("reasoning").is_some_and(|v| !v.is_object()) {
                    return Err(fault(source, "expected_reasoning_object"));
                }
            }
        }
        let cap = |path: &str| {
            api["capabilities"]
                .pointer(path)
                .or_else(|| m["capabilities"].pointer(path))
        };
        for (path, mandatory) in [
            ("/system_updates", true),
            ("/reasoning/toggle", true),
            ("/reasoning/supported", false),
            ("/stream_usage", false),
        ] {
            for (source, reason) in [(api, "expected_api_boolean"), (m, "expected_model_boolean")] {
                if source["capabilities"]
                    .pointer(path)
                    .is_some_and(|v| !v.is_boolean())
                {
                    return Err(fault(path, reason));
                }
            }
            match cap(path) {
                None if mandatory => return Err(fault(path, "missing")),
                Some(v) if v != true => return Err(fault(path, "disabled")),
                _ => {}
            }
        }
        if api.get("compatibility").is_some_and(|v| !v.is_object()) {
            return Err(fault(
                "/api/chat-completions/compatibility",
                "expected_object",
            ));
        }
        if api["compatibility"]
            .get("stream_usage")
            .is_some_and(|v| v != true)
        {
            return Err(fault(
                "/api/chat-completions/compatibility/stream_usage",
                "expected_true",
            ));
        }
        let native = Limits {
            window: positive(m, "/limit/context")?,
            input: if m.pointer("/limit/input").is_some() {
                positive(m, "/limit/input")?
            } else {
                Limit::Unbounded
            },
            output: positive(m, "/limit/output")?,
        };
        let version = if revision == step::REV {
            step::validate_catalog(m, api)?;
            Some(step::VERSION.to_owned())
        } else {
            None
        };
        Ok(ModelLimits {
            endpoint: Endpoint::OpenCode,
            model: MODEL.into(),
            adapter_rev: revision,
            valid_until_ms: self.valid_until_ms,
            evidence: serde_json::to_string(self).map_err(|_| CatalogFault {
                kind: Error::Invalid,
                ..fault("evidence", "serialization")
            })?,
            layout: Layout::AfterHistory,
            // For revision two, only the pinned template is supported.
            // inspect must still prove each individual request fits.
            no_truncation: revision == REV || version.as_deref() == Some(step::VERSION),
            version,
            tools: cap("/tools/supported").and_then(Value::as_bool) == Some(true),
            native,
        })
    }
}

fn expiry(observed_ms: u64) -> Result<u64> {
    let deadline = observed_ms
        .checked_add(CAPABILITY_TTL_MS)
        .ok_or(Error::Range)?;
    number(deadline)?;
    Ok(deadline)
}

/// Offline parser only. Calling this never arms a live request.
pub fn capabilities(models: &[u8], valid_until_ms: u64) -> Result<ModelLimits> {
    parse_catalog(models, now_ms()?, valid_until_ms, REV).map_err(|err| err.kind)
}

/// Offline validation only. This does not bind an identity or permit a send.
pub fn step_capabilities(models: &[u8], valid_until_ms: u64) -> Result<ModelLimits> {
    parse_catalog(models, now_ms()?, valid_until_ms, step::REV).map_err(|err| match err.kind {
        Error::Range => Error::Unsupported,
        other => other,
    })
}

fn parse_catalog(
    models: &[u8],
    observed_ms: u64,
    mut valid_until_ms: u64,
    revision: u64,
) -> Checked<ModelLimits> {
    checked_number("valid_until_ms", valid_until_ms)?;
    if models.len() > MAX_WIRE {
        return Err(fault("body", "too_large"));
    }
    let deadline = expiry(observed_ms).map_err(|kind| CatalogFault {
        kind,
        ..fault("observed_ms", "out_of_range")
    })?;
    if observed_ms == 0 || observed_ms >= valid_until_ms || valid_until_ms > deadline {
        return Err(fault("valid_until_ms", "outside_host_window"));
    }
    let catalog = json::decode(models).map_err(|err| CatalogFault {
        position: Some((err.line(), err.column())),
        ..fault(
            "body",
            if err.is_eof() {
                "unexpected_eof"
            } else {
                "invalid_json"
            },
        )
    })?;
    let data = required(&catalog, "/data")?
        .as_array()
        .ok_or_else(|| fault("/data", "expected_array"))?;
    let mut matches = data.iter().filter(|m| m["id"] == MODEL);
    let entry = matches
        .next()
        .ok_or_else(|| fault("/data/*/id", "model_missing"))?;
    if matches.next().is_some() {
        return Err(fault("/data/*/id", "model_duplicate"));
    }
    for (source, fields) in [
        (
            &catalog,
            ["catalog.valid_until_ms", "catalog.expires_at_ms"],
        ),
        (entry, ["model.valid_until_ms", "model.expires_at_ms"]),
        (
            &entry["api"]["chat-completions"],
            ["api.valid_until_ms", "api.expires_at_ms"],
        ),
    ] {
        for (key, field) in ["valid_until_ms", "expires_at_ms"].into_iter().zip(fields) {
            if let Some(value) = source.get(key) {
                let earlier = value
                    .as_u64()
                    .ok_or_else(|| fault(field, "expected_integer"))?;
                if checked_number(field, earlier)? <= observed_ms {
                    return Err(fault(field, "expired"));
                }
                valid_until_ms = valid_until_ms.min(earlier);
            }
        }
    }
    Evidence {
        catalog_digest: digest(models),
        observed_ms,
        valid_until_ms,
        entry: entry.clone(),
    }
    .limits(revision)
}

/// Private host evidence. Never include the catalog in logs.
pub struct CatalogSnapshot {
    pub raw: Vec<u8>,
    pub observed_ms: u64,
    pub limits: ModelLimits,
}

impl std::fmt::Debug for CatalogSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CatalogSnapshot")
            .field("observed_ms", &self.observed_ms)
            .field("size", &self.raw.len())
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportFailure {
    Dns,
    Connect,
    Tls,
    Http,
    Timeout,
    Read,
    Io,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogError {
    Transport,
    Network(TransportFailure),
    Http(u16),
    Invalid,
    Unsupported,
}

// Only an in-process authenticated fetch can arm this trial. A public
// deserializer, copied booleans or a previous process's receipt cannot.
// Historical reads do not need this ephemeral key. Keep the credential out
// of the durable plan, including when the proof is round-tripped through JSON.
fn proof(limits: &ModelLimits, purpose: &str) -> Result<Hmac<Sha256>> {
    static SECRET: LazyLock<uuid::Uuid> = LazyLock::new(uuid::Uuid::new_v4);
    let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).map_err(|_| Error::Invalid)?;
    mac.update(&serde_json::to_vec(&(purpose, limits)).map_err(|_| Error::Invalid)?);
    Ok(mac)
}

/// One authenticated P1 query. The owner controls when to consume its query
/// authorization. Neither failure nor rejection initiates a second request.
pub fn fetch_capabilities(
    endpoint: Endpoint,
    credential: &str,
) -> std::result::Result<CatalogSnapshot, CatalogError> {
    fetch_capabilities_diagnosed(endpoint, credential, |_| {}).map_err(|error| match error {
        CatalogError::Network(_) => CatalogError::Transport,
        other => other,
    })
}

/// Same single P1 operation. Notify once on rejection after safe body capture,
/// never on transport failure, credential echo, oversized bodies or success.
pub fn fetch_capabilities_diagnosed(
    endpoint: Endpoint,
    credential: &str,
    observe: impl FnOnce(&CatalogDiagnostic),
) -> std::result::Result<CatalogSnapshot, CatalogError> {
    fetch_revision(endpoint, credential, REV, observe)
}

/// Obtain revision-two evidence directly. Never promote a revision-one
/// ModelLimits or a saved response into a new permission.
pub fn fetch_step_capabilities(
    endpoint: Endpoint,
    credential: &str,
) -> std::result::Result<CatalogSnapshot, CatalogError> {
    fetch_revision(endpoint, credential, step::REV, |_| {})
}

fn fetch_revision(
    endpoint: Endpoint,
    credential: &str,
    revision: u64,
    observe: impl FnOnce(&CatalogDiagnostic),
) -> std::result::Result<CatalogSnapshot, CatalogError> {
    let (raw, observed_ms) = transport::catalog(endpoint, credential)?;
    let limits = bind_catalog(&raw, observed_ms, endpoint, credential, revision).map_err(
        |(err, cause)| {
            observe(&CatalogDiagnostic {
                catalog_sha256: digest(&raw),
                bytes: raw.len(),
                observed_ms,
                time_source: "host_utc_after_body",
                field: cause.field,
                reason: cause.reason,
                line: cause.position.map(|p| p.0),
                column: cause.position.map(|p| p.1),
            });
            err
        },
    )?;
    Ok(CatalogSnapshot {
        raw,
        observed_ms,
        limits,
    })
}

fn bind_catalog(
    raw: &[u8],
    observed_ms: u64,
    endpoint: Endpoint,
    credential: &str,
    revision: u64,
) -> std::result::Result<ModelLimits, (CatalogError, CatalogFault)> {
    let invalid = |field, reason| (CatalogError::Invalid, fault(field, reason));
    let deadline = expiry(observed_ms).map_err(|_| invalid("observed_ms", "out_of_range"))?;
    let mut limits = parse_catalog(raw, observed_ms, deadline, revision)
        .map_err(|cause| (CatalogError::Unsupported, cause))?;
    limits.endpoint = endpoint;
    let mut login = proof(&limits, "catalog-key").map_err(|_| invalid("evidence", "binding"))?;
    login.update(credential.as_bytes());
    let binding = hex::encode(login.finalize().into_bytes());
    let mut stamp = proof(&limits, "catalog").map_err(|_| invalid("evidence", "signature"))?;
    stamp.update(binding.as_bytes());
    limits.evidence = format!(
        "{}:{binding}:{}",
        hex::encode(stamp.finalize().into_bytes()),
        limits.evidence
    );
    let now = now_ms().map_err(|_| invalid("host_utc", "unavailable"))?;
    if !fresh_at(&limits, now) {
        let cause = if now < observed_ms {
            fault("host_utc", "clock_regressed")
        } else if now >= limits.valid_until_ms {
            fault("valid_until_ms", "expired")
        } else {
            fault("evidence", "verification")
        };
        return Err((CatalogError::Unsupported, cause));
    }
    Ok(limits)
}

fn authenticated(limits: &ModelLimits, credential: Option<&str>, now: u64) -> Result<Evidence> {
    let (stamp, rest) = limits.evidence.split_once(':').ok_or(Error::Unsupported)?;
    let (binding, body) = rest.split_once(':').ok_or(Error::Unsupported)?;
    if !crate::types::valid_digest(stamp) || !crate::types::valid_digest(binding) {
        return Err(Error::Unsupported);
    }
    let mut unsigned = limits.clone();
    unsigned.evidence = body.to_owned();
    let mut capture = proof(&unsigned, "catalog")?;
    capture.update(binding.as_bytes());
    capture
        .verify_slice(&hex::decode(stamp).map_err(|_| Error::Unsupported)?)
        .map_err(|_| Error::Unsupported)?;
    if let Some(credential) = credential {
        let mut login = proof(&unsigned, "catalog-key")?;
        login.update(credential.as_bytes());
        login
            .verify_slice(&hex::decode(binding).map_err(|_| Error::Denied)?)
            .map_err(|_| Error::Denied)?;
    }
    let evidence: Evidence = serde_json::from_str(body).map_err(|_| Error::Unsupported)?;
    if evidence.observed_ms > now || now >= limits.valid_until_ms {
        return Err(Error::Unsupported);
    }
    if limits.adapter_rev == step::REV {
        let mut expected = evidence.limits(step::REV).map_err(|_| Error::Unsupported)?;
        expected.endpoint = limits.endpoint;
        if expected != unsigned {
            return Err(Error::Unsupported);
        }
    }
    Ok(evidence)
}

#[cfg(test)]
fn scripted(limits: &ModelLimits) -> bool {
    matches!(limits.endpoint, Endpoint::Loopback(port) if port > 0)
        && matches!(
            (limits.adapter_rev, limits.evidence.as_str()),
            (REV, "controlled-v1") | (step::REV, "controlled-v2")
        )
}

/// Recheck the same authenticated capture at the intent commit boundary.
pub(crate) fn fresh_at(limits: &ModelLimits, now: u64) -> bool {
    #[cfg(test)]
    if scripted(limits) {
        return now > 0 && now < limits.valid_until_ms;
    }
    authenticated(limits, None, now).is_ok()
}

pub(crate) fn verify_credential(limits: &ModelLimits, credential: &str) -> Result<()> {
    #[cfg(test)]
    if scripted(limits) && credential == "controlled-key" {
        return Ok(());
    }
    authenticated(limits, Some(credential), now_ms()?).map(|_| ())
}

fn admit(plan: &RequestPlan, size: usize) -> Result<()> {
    let limits = &plan.limits;
    let now = now_ms()?;
    if plan.step.is_some() {
        return step::admit(plan, size, now);
    }
    if limits.layout != Layout::AfterHistory
        || !limits.no_truncation
        || limits.adapter_rev != REV
        || limits.model != MODEL
        || now == 0
        || now >= limits.valid_until_ms
        || limits.evidence.is_empty()
        || (!plan.tools.is_empty() && !limits.tools)
        || plan.budget.reasoning != 0
    {
        return Err(Error::Unsupported);
    }
    #[cfg(test)]
    if scripted(limits) {
        return Ok(());
    }
    let evidence = authenticated(limits, None, now)?;
    if !plan.tools.is_empty()
        || plan.history.len() != 2
        || plan.budget.safety == 0
        || plan.budget.output != 128
        || plan.retry_limit != 0
        || plan.credit != 1
        || evidence.entry["limit"]
            .get("request_bytes")
            .is_some_and(|v| v.as_u64().is_none_or(|limit| size as u64 > limit))
    {
        return Err(Error::Unsupported);
    }
    Ok(())
}

fn definitions(plan: &RequestPlan) -> Result<Vec<&Value>> {
    sorted_definitions(&plan.tools)
}

fn sorted_definitions(tools: &[Value]) -> Result<Vec<&Value>> {
    let mut defs: Vec<_> = tools.iter().collect();
    for item in &defs {
        let f = &item["function"];
        let name = f["name"].as_str().ok_or(Error::Invalid)?;
        if item["type"] != "function"
            || item.as_object().is_none_or(|obj| obj.len() != 2)
            || f.as_object().is_none_or(|obj| {
                obj.keys().any(|key| {
                    !matches!(
                        key.as_str(),
                        "name" | "parameters" | "description" | "strict"
                    )
                })
            })
            || f.get("description").is_some_and(|v| !v.is_string())
            || f.get("strict").is_some_and(|v| !v.is_boolean())
            || !tools::valid_name(name)
            || f["parameters"]["type"] != "object"
            || !tools::schema_supported(&f["parameters"])
        {
            return Err(Error::Invalid);
        }
    }
    defs.sort_unstable_by_key(|v| v["function"]["name"].as_str());
    if defs
        .windows(2)
        .any(|w| w[0]["function"]["name"] == w[1]["function"]["name"])
    {
        return Err(Error::Invalid);
    }
    Ok(defs)
}

#[derive(Serialize)]
struct Request<'a> {
    model: &'a str,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tools: Vec<&'a Value>,
    messages: Vec<WireMessage<'a>>,
    max_tokens: u64,
    stream: bool,
    stream_options: Value,
    thinking: Value,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Message<'a> {
    role: &'a str,
    content: std::borrow::Cow<'a, str>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum WireMessage<'a> {
    Plain(Message<'a>),
    Native(Value),
}

pub(crate) fn encode(resolved: &Resolved) -> Result<Frozen> {
    let p = &resolved.plan;
    let mut messages = vec![Message {
        role: "system",
        content: p.instructions.as_str().into(),
    }];
    for (i, text) in resolved.history.iter().enumerate() {
        messages.push(Message {
            role: if i % 2 == 0 { "user" } else { "assistant" },
            content: text.as_str().into(),
        });
    }
    messages.push(Message {
        role: "system",
        content: p.trusted.as_str().into(),
    });
    messages.push(Message {
        role: "user",
        content: resolved.current.as_str().into(),
    });
    let wire = serde_json::to_vec(&Request {
        model: &p.limits.model,
        tools: definitions(p)?,
        messages: messages
            .into_iter()
            .map(WireMessage::Plain)
            .chain(step::messages(p)?.into_iter().map(WireMessage::Native))
            .collect(),
        max_tokens: p.budget.output,
        stream: true,
        stream_options: json!({"include_usage":true}),
        thinking: json!({"type":"disabled"}),
    })
    .map_err(|_| Error::Invalid)?;
    let inspection = inspect(resolved, &wire)?;
    Ok(Frozen { wire, inspection })
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Decoded<'a> {
    model: &'a str,
    #[serde(
        default,
        borrow,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    tools: Option<&'a RawValue>,
    #[serde(borrow)]
    messages: Vec<&'a RawValue>,
    max_tokens: u64,
    stream: bool,
    #[serde(borrow)]
    stream_options: &'a RawValue,
    #[serde(borrow)]
    thinking: &'a RawValue,
}

// Absence is permitted, an explicit null is not an omitted tool list.
fn present<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<&'de RawValue>, D::Error> {
    <&RawValue>::deserialize(d).map(Some)
}

pub(crate) fn inspect(resolved: &Resolved, wire: &[u8]) -> Result<Inspection> {
    let p = &resolved.plan;
    admit(p, wire.len())?;
    if wire.len() > MAX_WIRE
        || resolved.history.len() != p.history.len()
        || !p.history.len().is_multiple_of(2)
        || p.instructions.is_empty()
        || p.trusted.is_empty()
        || resolved.current.is_empty()
    {
        return Err(Error::Invalid);
    }
    let decoded: Decoded<'_> = serde_json::from_slice(wire).map_err(|_| Error::Invalid)?;
    let defs = definitions(p)?;
    // The frozen revision fixes key order as well as message order. Reject
    // a moved tool block or rewrapped request, never use a repaired copy.
    if serde_json::to_vec(&decoded).map_err(|_| Error::Invalid)? != wire
        || decoded.model != MODEL
        || decoded.max_tokens != p.budget.output
        || !decoded.stream
        || decoded.stream_options.get() != r#"{"include_usage":true}"#
        || decoded.thinking.get() != r#"{"type":"disabled"}"#
        || decoded.messages.len() < resolved.history.len() + 3
        || match decoded.tools {
            None => !defs.is_empty(),
            Some(raw) => {
                defs.is_empty()
                    || raw.get().as_bytes()
                        != serde_json::to_vec(&defs).map_err(|_| Error::Invalid)?
            }
        }
    {
        return Err(Error::Invalid);
    }
    let mut spans = Vec::with_capacity(decoded.messages.len());
    let mut stable_end = 0;
    let last = resolved.history.len();
    let mut sources = std::collections::BTreeSet::new();
    let current = &p.input.receipt.source_id.0;
    if current.is_empty() {
        return Err(Error::Invalid);
    }
    sources.insert(current);
    let (plain, native) = decoded.messages.split_at(last + 3);
    for (i, raw) in plain.iter().enumerate() {
        // RawValue borrows the matching object directly from the input slice.
        let start = raw.get().as_ptr() as usize - wire.as_ptr() as usize;
        let end = start + raw.get().len();
        let message: Message<'_> = serde_json::from_str(raw.get()).map_err(|_| Error::Invalid)?;
        let (role, text, source) = if i == 0 {
            ("system", p.instructions.as_str(), None)
        } else if i <= last {
            let role = if i % 2 == 1 { "user" } else { "assistant" };
            let span = &p.history[i - 1];
            let original = &resolved.history[i - 1];
            if original.is_empty()
                || span.rev != 1
                || span.source.0.is_empty()
                || !sources.insert(&span.source.0)
                || span.end.checked_sub(span.start) != Some(original.len())
            {
                return Err(Error::Invalid);
            }
            (role, original.as_str(), Some(span.clone()))
        } else if i == last + 1 {
            ("system", p.trusted.as_str(), None)
        } else {
            (
                "user",
                resolved.current.as_str(),
                Some(Span {
                    source: p.input.receipt.source_id.clone(),
                    rev: 1,
                    start: 0,
                    end: resolved.current.len(),
                }),
            )
        };
        if message.role != role
            || message.content != text
            || serde_json::to_vec(&message).map_err(|_| Error::Invalid)? != raw.get().as_bytes()
        {
            return Err(Error::Invalid);
        }
        if i == last {
            stable_end = end;
        }
        spans.push(WireSpan {
            start,
            end,
            content_digest: digest(message.content.as_bytes()),
            transform: "json-string-utf8-v1".into(),
            role: message.role.to_owned(),
            source,
        });
    }
    if p.step.is_some() {
        step::inspect_groups(p, native, wire, &mut spans)?;
        return Ok(Inspection {
            spans,
            stable_end,
            budget: step::budget(p, wire)?,
        });
    }
    if !native.is_empty() {
        return Err(Error::Invalid);
    }
    let usable = usable_with_reasoning(&p.limits.native, &p.budget, Reasoning::Disabled)?;
    // One token per UTF-8 byte is conservative for byte-level BPE. Include
    // every JSON escape and, for the real five-message shape, an additional
    // 1 KiB for the 1214 role separators, BOS/EOS and assistant prefix.
    let (extra, method) = if p.limits.evidence != "controlled-v1" {
        (1024, "1214-wire-bytes-plus-template")
    } else {
        (0, "wire-bytes")
    };
    let estimate = wire.len() as u64 + extra;
    if !fits(usable, estimate)? {
        return Err(Error::Range);
    }
    Ok(Inspection {
        spans,
        stable_end,
        budget: BudgetEvidence {
            binding: digest(&serde_json::to_vec(p).map_err(|_| Error::Invalid)?),
            unit: "tokens".into(),
            estimate,
            usable,
            method: method.into(),
            method_rev: REV,
            length: wire.len(),
            digest: digest(wire),
        },
    })
}

pub(crate) fn verify_mapping(resolved: &Resolved, frozen: &Frozen) -> Result<()> {
    if inspect(resolved, &frozen.wire)? != frozen.inspection {
        return Err(Error::Invalid);
    }
    Ok(())
}

/// Detached comparison of two authorized inputs. The caller supplies source
/// slices independently, never by reconstructing them from the wire. A match
/// does not prove delivery, grant read authority or create a permit.
pub struct VisibleRequest {
    resolved: Resolved,
    frozen: Frozen,
}

impl VisibleRequest {
    pub fn new(
        plan: RequestPlan,
        history: Vec<String>,
        current: String,
        wire: Vec<u8>,
        inspection: Inspection,
    ) -> Self {
        Self {
            resolved: Resolved {
                plan,
                history,
                current,
            },
            frozen: Frozen { wire, inspection },
        }
    }

    pub fn common_prefix(&self, other: &Self) -> Result<usize> {
        compare_prefix(&self.resolved, &self.frozen, &other.resolved, &other.frozen)
    }
}

pub(crate) fn compare_prefix(
    left: &Resolved,
    a: &Frozen,
    right: &Resolved,
    b: &Frozen,
) -> Result<usize> {
    verify_mapping(left, a)?;
    verify_mapping(right, b)?;
    let l = &left.plan;
    let r = &right.plan;
    if l.limits != r.limits
        || l.budget != r.budget
        || l.instructions != r.instructions
        || definitions(l)? != definitions(r)?
        || l.history != r.history
        || left.history != right.history
        || l.settings_rev != r.settings_rev
        || l.grant_rev != r.grant_rev
        || l.input.receipt.domain_id != r.input.receipt.domain_id
        || l.input.receipt.principal != r.input.receipt.principal
        || l.input.session != r.input.session
        || a.inspection.stable_end != b.inspection.stable_end
    {
        return Err(Error::Invalid);
    }
    prefix(&a.wire, &b.wire, a.inspection.stable_end)
}

// Usage in this protocol is a report of totals, not an increment. A second
// incompatible report is an evidence conflict, never a reason to re-send.
fn metric(dst: &mut Metric, value: Option<&Value>) {
    let Some(v) = value.filter(|v| !v.is_null()) else {
        return;
    };
    *dst = match (v.as_u64(), *dst) {
        (Some(n), Metric::Unknown) => Metric::Known(n),
        (Some(n), Metric::Known(old)) if n == old => *dst,
        _ => Metric::Conflict,
    };
}

fn merge_report(usage: &mut Usage, miss: &mut Metric, report: &Value) {
    metric(&mut usage.input, report.get("prompt_tokens"));
    metric(&mut usage.output, report.get("completion_tokens"));
    metric(&mut usage.cache_read, report.get("prompt_cache_hit_tokens"));
    metric(
        &mut usage.cache_read,
        report.pointer("/prompt_tokens_details/cached_tokens"),
    );
    metric(miss, report.get("prompt_cache_miss_tokens"));
    metric(
        &mut usage.reasoning,
        report.pointer("/completion_tokens_details/reasoning_tokens"),
    );
    if let (Metric::Known(input), Metric::Known(hit)) = (usage.input, usage.cache_read)
        && (hit > input
            || *miss == Metric::Conflict
            || matches!(*miss, Metric::Known(n) if n != input - hit))
    {
        usage.cache_read = Metric::Conflict;
    }
    if let (Metric::Known(output), Metric::Known(reasoning)) = (usage.output, usage.reasoning)
        && reasoning > output
    {
        usage.reasoning = Metric::Conflict;
    }
}

// No provider-supplied object or internal field is ever the visible output.
// In particular, don't stringify unknown delta types or reasoning_content.
#[derive(Deserialize)]
struct Delta {
    role: Option<String>,
    content: Option<String>,
    tool_calls: Option<Value>,
    function_call: Option<Value>,
    refusal: Option<String>,
}

#[derive(Deserialize)]
struct Choice {
    index: u64,
    delta: Delta,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct Chunk {
    id: Option<String>,
    model: Option<String>,
    choices: Vec<Choice>,
    error: Option<Value>,
    usage: Option<Value>,
}

#[derive(Default)]
pub(super) struct Stream {
    first: bool,
    terminal: bool,
    tools: bool,
    refused: bool,
    output: Vec<u8>,
    native: Option<String>,
    remote_id: Option<String>,
    model: Option<String>,
    usage: Usage,
    miss: Metric,
}

fn identity(known: &mut Option<String>, observed: Option<String>) -> Result<()> {
    if let Some(value) = observed {
        if value.is_empty()
            || value.len() > 256
            || !value.bytes().all(|b| b.is_ascii_graphic())
            || known.as_ref().is_some_and(|old| old != &value)
        {
            return Err(Error::Invalid);
        }
        *known = Some(value);
    }
    Ok(())
}

impl Stream {
    pub(super) fn report(&self, facts: &mut TransferFacts) {
        facts.first_frame = self.first;
        facts.first_visible = !self.output.is_empty();
        facts.terminal = self.terminal;
    }

    pub(super) fn event(&mut self, data: &[u8]) -> Result<()> {
        self.consume(data, true)
    }

    pub(super) fn replay(&mut self, data: &[u8]) -> Result<()> {
        self.consume(data, false)
    }

    fn consume(&mut self, data: &[u8], live: bool) -> Result<()> {
        if self.terminal {
            return Err(Error::Invalid);
        }
        if data == b"[DONE]" {
            self.terminal = true;
            if live {
                crate::observe!("call_stream_complete");
            }
            return Ok(());
        }
        let mut chunk: Chunk =
            serde_json::from_value(json::decode(data).map_err(|_| Error::Invalid)?)
                .map_err(|_| Error::Invalid)?;
        if chunk.error.is_some() {
            return Err(Error::Invalid);
        }
        identity(&mut self.remote_id, chunk.id)?;
        identity(&mut self.model, chunk.model)?;
        if !self.first {
            self.first = true;
            if live {
                crate::observe!("call_first_frame");
            }
        }
        if let Some(report) = &chunk.usage {
            merge_report(&mut self.usage, &mut self.miss, report);
        }
        let Some(choice) = chunk.choices.pop() else {
            return if chunk.usage.is_some() {
                Ok(())
            } else {
                Err(Error::Invalid)
            };
        };
        if choice.index != 0
            || !chunk.choices.is_empty()
            || self.native.is_some()
            || choice
                .delta
                .role
                .as_deref()
                .is_some_and(|role| role != "assistant")
        {
            return Err(Error::Invalid);
        }
        if let Some(stop) = choice.finish_reason {
            identity(&mut self.native, Some(stop))?;
        }
        self.refused |= choice.delta.refusal.is_some();
        self.tools |= choice.delta.tool_calls.is_some() || choice.delta.function_call.is_some();
        if let Some(text) = choice.delta.content {
            if live && !text.is_empty() && self.output.is_empty() {
                crate::observe!("call_first_visible");
            }
            self.output.extend_from_slice(text.as_bytes());
        }
        Ok(())
    }

    pub(super) fn fragment(self) -> Option<Vec<u8>> {
        if self.terminal
            || self.native.is_some()
            || self.tools
            || self.refused
            || std::str::from_utf8(&self.output).ok()?.trim().is_empty()
        {
            return None;
        }
        Some(self.output)
    }

    pub(super) fn finish(mut self) -> Outcome {
        if !self.terminal || !self.first || self.native.is_none() {
            return Outcome::Uncertain;
        }
        let stop = match self.native.as_deref() {
            Some("length") => Stop::Length,
            Some("content_filter" | "refusal") => Stop::Refusal,
            Some("tool_calls" | "function_call") => Stop::Tools,
            Some("cancelled" | "canceled") => Stop::Cancelled,
            Some("insufficient_system_resource" | "error") => Stop::Error,
            Some("stop")
                if !self.tools
                    && !self.refused
                    && std::str::from_utf8(&self.output).is_ok_and(|s| !s.trim().is_empty()) =>
            {
                Stop::End
            }
            Some("stop") if self.refused => Stop::Refusal,
            Some("stop") => return Outcome::Uncertain,
            _ => Stop::Unknown,
        };
        self.usage.cache_write = Metric::Unsupported;
        Outcome::Complete {
            stop,
            native_stop: self.native,
            output: self.output,
            remote_id: self.remote_id,
            model: self.model,
            usage: self.usage,
        }
    }
}

/// The gateway's in-stream USD observation. It cannot prove an upstream
/// execution count or a settled charge. Absent amounts are never imputed.
#[derive(Debug, Default, PartialEq, Eq, Serialize)]
pub struct BillingObservation {
    pub cost: Option<serde_json::Number>,
    pub list_cost: Option<serde_json::Number>,
    pub billing_source: Option<String>,
    pub estimated: Option<bool>,
    pub conflict: bool,
}

fn amount(value: &Value) -> Option<serde_json::Number> {
    value
        .as_number()
        .filter(|n| n.as_f64().is_some_and(|v| v >= 0.0))
        .cloned()
}

impl BillingObservation {
    fn merge(&mut self, report: &Value) {
        fn accept<T: Eq>(slot: &mut Option<T>, value: Option<T>) -> bool {
            match (&*slot, value) {
                (Some(a), Some(b)) => a != &b,
                (None, v) => {
                    *slot = v;
                    false
                }
                (_, None) => false,
            }
        }
        let opencode = &report["opencode"];
        let source = opencode["billing_source"]
            .as_str()
            .filter(|v| matches!(*v, "balance" | "byok" | "free" | "go" | "go-plus"));
        self.conflict |= accept(&mut self.cost, amount(&report["cost"]));
        self.conflict |= accept(&mut self.list_cost, amount(&opencode["list_cost"]));
        self.conflict |= accept(&mut self.billing_source, source.map(str::to_owned));
        self.conflict |= accept(&mut self.estimated, opencode["estimated"].as_bool());
    }
}

impl Transmission {
    /// A positive observation marks a deviation from the requested disabled
    /// reasoning mode. It never releases content or changes the send outcome.
    pub fn unexpected_reasoning(&self) -> bool {
        let mut seen = false;
        let _ = transport::events(self.raw(), &mut Vec::new(), |data| {
            if data == b"[DONE]" {
                return Some(());
            }
            let frame: Value = serde_json::from_slice(data).ok()?;
            let delta = &frame["choices"][0]["delta"];
            seen |= ["reasoning_content", "reasoning"]
                .into_iter()
                .any(|k| !delta[k].is_null() && delta[k] != "")
                || frame
                    .pointer("/usage/completion_tokens_details/reasoning_tokens")
                    .and_then(Value::as_u64)
                    .is_some_and(|n| n > 0);
            Some(())
        });
        seen
    }

    /// Re-read the restricted wire evidence in memory. This exposes no free
    /// text or hidden frames and never alters the business outcome.
    pub fn billing_observation(&self) -> BillingObservation {
        let mut observation = BillingObservation::default();
        if matches!(self.outcome(), Outcome::Complete { .. }) {
            let _ = transport::events(self.raw(), &mut Vec::new(), |data| {
                if data != b"[DONE]" {
                    let frame: Value = serde_json::from_slice(data).ok()?;
                    observation.merge(&frame["usage"]);
                }
                Some(())
            });
        }
        if observation.conflict {
            return BillingObservation {
                conflict: true,
                ..Default::default()
            };
        }
        observation
    }
}
