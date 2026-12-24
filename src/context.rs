//! Shared residency Context assembly for WP06 Main.
//! Deterministically builds closed session history, dynamic `context_status`,
//! optional view trimming, safe/forced history eviction, and capacity checks
//! using the same conservative rev-2 budget estimator as `call::provider`.
//! No wall clock, no randomness, no SQL, no side channels.
use crate::call::RequestPlan;
use crate::call::provider::{self, MAX_WIRE, Reasoning, StepEstimate};
use crate::log::Span;
use crate::main::{SessionView, TextSource};
use crate::runtime::{NativeGroup, NativeResult, Settings};
use crate::types::{Result, digest};
use crate::{Error, SourceId};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Eviction classification for the current assembly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CropStrategy {
    #[default]
    None,
    Safe,
    Forced,
    Mixed,
}

impl CropStrategy {
    fn from_counts(safe: u64, forced: u64) -> Self {
        match (safe > 0, forced > 0) {
            (false, false) => Self::None,
            (true, false) => Self::Safe,
            (false, true) => Self::Forced,
            (true, true) => Self::Mixed,
        }
    }
}

/// Capability health state consumed by the forced-eviction gate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityHealth {
    #[default]
    Disabled,
    Unknown,
    Healthy,
    Degraded,
    Recovering,
}

/// Snapshot of direct-readback and optional capability health.
/// Forced eviction is allowed only when direct readback is `Healthy` and every
/// optional capability is either `Disabled` or `Healthy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HealthGate {
    pub direct_read: CapabilityHealth,
    pub world: CapabilityHealth,
    pub view: CapabilityHealth,
    pub maintenance: CapabilityHealth,
    pub index: CapabilityHealth,
}

impl Default for HealthGate {
    fn default() -> Self {
        Self {
            direct_read: CapabilityHealth::Unknown,
            world: CapabilityHealth::Disabled,
            view: CapabilityHealth::Disabled,
            maintenance: CapabilityHealth::Disabled,
            index: CapabilityHealth::Disabled,
        }
    }
}

impl HealthGate {
    pub fn allows_forced_eviction(&self) -> bool {
        let optional_ok = |h: CapabilityHealth| {
            matches!(h, CapabilityHealth::Disabled | CapabilityHealth::Healthy)
        };
        self.direct_read == CapabilityHealth::Healthy
            && optional_ok(self.world)
            && optional_ok(self.view)
            && optional_ok(self.maintenance)
            && optional_ok(self.index)
    }

    fn from_trusted(trusted: &Map<String, Value>) -> Self {
        if trusted.get("forced_eviction_allowed") == Some(&Value::Bool(false)) {
            return Self {
                direct_read: CapabilityHealth::Degraded,
                ..Self::default()
            };
        }
        let Some(value) = trusted.get("health") else {
            return Self::default();
        };
        serde_json::from_value::<Self>(value.clone()).unwrap_or_default()
    }
}

/// Trusted `context_status` block placed in the trailing dynamic system block.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContextStatus {
    pub schema_version: u64,
    pub revision: u64,
    pub context_generation: u64,
    pub reset_reason: Option<String>,
    pub crop_strategy: CropStrategy,
    pub safe_evicted_groups: u64,
    pub forced_evicted_groups: u64,
    pub has_unrestored_forced_history: bool,
    pub history_manifest: Option<String>,
    pub available_recovery_tools: Vec<String>,
}

/// Half-open UTF-8 byte interval `[start, end)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ByteRange {
    pub start: usize,
    pub end: usize,
}

/// Normalized, non-overlapping sorted byte intervals for one opaque source key.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpanEntry {
    pub source_key: String,
    pub rev: u64,
    pub ranges: Vec<ByteRange>,
}

/// Versioned set of half-open byte intervals supporting union and subtraction.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpanSet {
    pub entries: Vec<SpanEntry>,
}

impl SpanSet {
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn insert(&mut self, source_key: String, rev: u64, start: usize, end: usize) {
        if start >= end || rev == 0 || source_key.is_empty() {
            return;
        }
        let pos = self
            .entries
            .binary_search_by(|e| (&e.source_key, e.rev).cmp(&(&source_key, rev)));
        let entry = match pos {
            Ok(i) => &mut self.entries[i],
            Err(i) => {
                self.entries.insert(
                    i,
                    SpanEntry {
                        source_key,
                        rev,
                        ranges: Vec::new(),
                    },
                );
                &mut self.entries[i]
            }
        };
        entry.ranges.push(ByteRange { start, end });
        entry.ranges.sort_unstable();
        let mut merged: Vec<ByteRange> = Vec::with_capacity(entry.ranges.len());
        for range in entry.ranges.drain(..) {
            if let Some(last) = merged.last_mut()
                && range.start <= last.end
            {
                last.end = last.end.max(range.end);
            } else {
                merged.push(range);
            }
        }
        entry.ranges = merged;
    }

    pub fn subtract(&mut self, source_key: &str, rev: u64, start: usize, end: usize) {
        if start >= end {
            return;
        }
        let Ok(i) = self
            .entries
            .binary_search_by(|e| (e.source_key.as_str(), e.rev).cmp(&(source_key, rev)))
        else {
            return;
        };
        let mut remaining = Vec::new();
        for r in &self.entries[i].ranges {
            if end <= r.start || start >= r.end {
                remaining.push(*r);
            } else {
                if r.start < start {
                    remaining.push(ByteRange {
                        start: r.start,
                        end: start,
                    });
                }
                if end < r.end {
                    remaining.push(ByteRange {
                        start: end,
                        end: r.end,
                    });
                }
            }
        }
        if remaining.is_empty() {
            self.entries.remove(i);
        } else {
            self.entries[i].ranges = remaining;
        }
    }
}

/// Returned assembly metadata for Main coordination: actual newly retired safe
/// and forced history inputs, normalized span manifests, status, and budget.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assembly {
    pub status: ContextStatus,
    pub safe_exits: Vec<SourceId>,
    pub forced_exits: Vec<SourceId>,
    pub missing: SpanSet,
    pub forced_pending: SpanSet,
    pub estimate: u64,
    pub usable: i64,
    pub wire_bytes: u64,
    pub work_omitted: bool,
    pub notices_omitted: bool,
}

/// Exact Main context assembly entry point.
///
/// Mutates `plan` deterministically in place following `context.zh-CN.md` §3:
/// 1. Full candidate: stops immediately if it fits within budget.
/// 2. Optional views: trims redacted `work` / `notices` views in `plan.trusted`
///    and marks omission before any new history eviction.
/// 3. Safe eviction: retires oldest closed history pairs beyond
///    `cfg.retained_groups` when direct readback and minimum page fit.
/// 4. Forced eviction: relaxes recent-turn protection only when `HealthGate`
///    permits and each whole-pair eviction strictly reduces the estimate.
/// 5. Current input, instructions, and active `plan.step.groups` are never
///    evicted; remaining overflow returns `Err(Error::Capacity(required))`.
pub fn assemble(
    plan: &mut RequestPlan,
    session: &SessionView,
    sources: &[TextSource],
    cfg: &Settings,
) -> Result<()> {
    assemble_with(plan, session, sources, cfg, None).map(|_| ())
}

/// Same assembly returning `Assembly` metadata (actual new safe/forced exits
/// and span manifests) with an optional explicit `HealthGate`.
pub fn assemble_with(
    plan: &mut RequestPlan,
    session: &SessionView,
    sources: &[TextSource],
    cfg: &Settings,
    health_override: Option<&HealthGate>,
) -> Result<Assembly> {
    crate::settings::validate(cfg)?;

    let active_groups = {
        let step = plan.step.as_ref().ok_or(Error::Denied)?;
        if step.groups.len() as u64 > step.ordinal {
            return Err(Error::Invalid);
        }
        for group in &step.groups {
            provider::validate_group(group)?;
        }
        step.groups.clone()
    };

    if plan.input.receipt.source_id.0.is_empty() || plan.input.length == 0 {
        return Err(Error::Invalid);
    }
    if plan.credit != 1
        || plan.retry_limit != 0
        || plan.budget.output != 2048
        || plan.budget.reasoning != 0
        || plan.budget.safety == 0
    {
        return Err(Error::Unsupported);
    }

    if plan.instructions.is_empty() {
        plan.instructions.clone_from(&cfg.instructions);
    }
    if plan.instructions.trim().is_empty() {
        return Err(Error::Invalid);
    }
    if plan.settings_rev == 0 {
        plan.settings_rev = session.settings_rev.max(1);
    }
    if plan.context_rev == 0 {
        plan.context_rev = session.revision.max(1);
    }
    if plan.timeout_ms == 0 {
        plan.timeout_ms = cfg.timeout_ms;
    }

    let sorted_tools: Vec<Value> = provider::validate_step_tools(&plan.tools)?
        .into_iter()
        .cloned()
        .collect();
    plan.tools = sorted_tools;

    let usable =
        provider::usable_with_reasoning(&plan.limits.native, &plan.budget, Reasoning::Disabled)
            .map_err(|_| Error::Unsupported)?;

    // Never populate raw `session.work` or `session.notices`; M supplies the
    // redacted trusted projection in `plan.trusted`.
    let mut trusted_obj = parse_trusted(&plan.trusted)?;
    if !trusted_obj.contains_key("mode") {
        trusted_obj.insert(
            "mode".into(),
            serde_json::to_value(&cfg.mode).map_err(|_| Error::Invalid)?,
        );
    }
    if !trusted_obj.contains_key("settings_revision") {
        trusted_obj.insert("settings_revision".into(), json!(plan.settings_rev));
    }

    let (prior_unrestored_forced, context_generation, reset_reason) =
        prior_status_carry(&trusted_obj);
    let health = health_override
        .copied()
        .unwrap_or_else(|| HealthGate::from_trusted(&trusted_obj));

    let has_log_list = has_tool(&plan.tools, "log_list");
    let has_log_read = has_tool(&plan.tools, "log_read");
    let mut recovery_tools = Vec::new();
    if has_log_list {
        recovery_tools.push("log_list".to_owned());
    }
    if has_log_read {
        recovery_tools.push("log_read".to_owned());
    }
    let history_eviction_readable = has_log_list && has_log_read && cfg.page_bytes >= 4;

    let source_map: BTreeMap<&str, &TextSource> =
        sources.iter().map(|s| (s.id.0.as_str(), s)).collect();

    let mut retained_history =
        filter_session_history(&session.history, &source_map, &plan.input.receipt.source_id);
    let mut evicted_safe: Vec<(Span, Span)> = Vec::new();
    let mut evicted_forced: Vec<(Span, Span)> = Vec::new();

    let min_page_viable = |base_trusted: &Map<String, Value>| -> bool {
        if cfg.page_bytes < 4 {
            return false;
        }
        let mut probe = (*plan).clone();
        probe.history.clear();
        let probe_ref = digest(b"min-page-ref");
        let probe_group = NativeGroup {
            calls: vec![json!({
                "id": "call_min_page",
                "type": "function",
                "function": {
                    "name": "log_read",
                    "arguments": json!({"ref": probe_ref, "offset": 0}).to_string()
                }
            })],
            results: vec![NativeResult {
                call_id: "call_min_page".into(),
                content: "🙂".into(),
                source: None,
            }],
        };
        // Keep current active protected groups and append the controlled
        // 4-byte UTF-8 recovery page to check actual rev-2 limits.
        let Some(step) = probe.step.as_mut() else {
            return false;
        };
        step.groups.push(probe_group);
        step.ordinal = step.ordinal.saturating_add(1);
        let probe_status = ContextStatus {
            schema_version: 1,
            revision: plan.context_rev,
            context_generation,
            reset_reason: reset_reason.clone(),
            crop_strategy: CropStrategy::Safe,
            safe_evicted_groups: 1,
            forced_evicted_groups: 0,
            has_unrestored_forced_history: prior_unrestored_forced,
            history_manifest: Some(digest(b"min-page-probe")),
            available_recovery_tools: recovery_tools.clone(),
        };
        let mut obj = base_trusted.clone();
        let Ok(status_val) = serde_json::to_value(&probe_status) else {
            return false;
        };
        obj.insert("context_status".into(), status_val);
        let Ok(trusted_str) = serde_json::to_string(&Value::Object(obj)) else {
            return false;
        };
        probe.trusted = trusted_str;
        let Ok(est) = provider::estimate_plan(&probe, &[], plan.input.length) else {
            return false;
        };
        est.bytes <= MAX_WIRE as u64 && provider::fits(usable, est.estimate) == Ok(true)
    };

    let evaluate = |base_trusted: &Map<String, Value>,
                    ret_h: &[(Span, Span)],
                    safe_h: &[(Span, Span)],
                    forced_h: &[(Span, Span)]|
     -> Result<(String, ContextStatus, SpanSet, SpanSet, StepEstimate)> {
        let (status, missing, forced_pending) = build_context_status(
            plan.context_rev,
            context_generation,
            reset_reason.clone(),
            prior_unrestored_forced,
            &recovery_tools,
            &source_map,
            &session.evicted,
            &session.forced_evicted,
            ret_h,
            safe_h,
            forced_h,
            &active_groups,
        )?;
        let mut obj = base_trusted.clone();
        obj.insert(
            "context_status".into(),
            serde_json::to_value(&status).map_err(|_| Error::Invalid)?,
        );
        let trusted_str = serde_json::to_string(&Value::Object(obj)).map_err(|_| Error::Invalid)?;
        let mut probe = (*plan).clone();
        probe.trusted.clone_from(&trusted_str);
        let history_lens = pair_lengths(ret_h);
        let est = provider::estimate_plan(&probe, &history_lens, plan.input.length)?;
        Ok((trusted_str, status, missing, forced_pending, est))
    };

    let fits_budget = |est: &StepEstimate| -> bool {
        est.bytes <= MAX_WIRE as u64 && provider::fits(usable, est.estimate) == Ok(true)
    };

    // 1. Full candidate: stop immediately if it fits.
    let (mut trusted_str, mut status, mut missing, mut forced_pending, mut est) = evaluate(
        &trusted_obj,
        &retained_history,
        &evicted_safe,
        &evicted_forced,
    )?;

    let mut work_omitted = false;
    let mut notices_omitted = false;

    // 2. Over window: trim optional derived views first and mark omission
    // before any new history eviction.
    if !fits_budget(&est) {
        for (field, flag) in [
            ("work", &mut work_omitted),
            ("notices", &mut notices_omitted),
        ] {
            if fits_budget(&est) {
                break;
            }
            let omit_candidate = trusted_obj
                .get(field)
                .is_some_and(|v| !v.is_null() && v.get("omitted") != Some(&Value::Bool(true)));
            if !omit_candidate {
                continue;
            }
            let mut trial_obj = trusted_obj.clone();
            trial_obj.insert(field.into(), json!({"omitted": true, "reason": "capacity"}));
            let (t_str, t_status, t_missing, t_forced, t_est) = evaluate(
                &trial_obj,
                &retained_history,
                &evicted_safe,
                &evicted_forced,
            )?;
            if t_est.estimate < est.estimate || t_est.bytes < est.bytes {
                trusted_obj = trial_obj;
                trusted_str = t_str;
                status = t_status;
                missing = t_missing;
                forced_pending = t_forced;
                est = t_est;
                *flag = true;
            }
        }
    }

    // 3. Safe eviction: oldest closed history pairs beyond `retained_groups`,
    // requiring direct readback, minimum page fit, and strict estimate drop.
    if !fits_budget(&est) && history_eviction_readable && min_page_viable(&trusted_obj) {
        while !fits_budget(&est) && retained_history.len() > cfg.retained_groups {
            let candidate = retained_history.remove(0);
            evicted_safe.push(candidate);
            let (t_str, t_status, t_missing, t_forced, t_est) = evaluate(
                &trusted_obj,
                &retained_history,
                &evicted_safe,
                &evicted_forced,
            )?;
            if t_est.estimate < est.estimate {
                trusted_str = t_str;
                status = t_status;
                missing = t_missing;
                forced_pending = t_forced;
                est = t_est;
            } else {
                if let Some(reverted) = evicted_safe.pop() {
                    retained_history.insert(0, reverted);
                }
                break;
            }
        }
    }

    // 4. Forced eviction: relax recent-turn protection only when health allows,
    // retiring oldest whole closed pairs until budget fits. Current active
    // `plan.step.groups` remain protected.
    if !fits_budget(&est)
        && health.allows_forced_eviction()
        && history_eviction_readable
        && min_page_viable(&trusted_obj)
    {
        while !fits_budget(&est) && !retained_history.is_empty() {
            let candidate = retained_history.remove(0);
            evicted_forced.push(candidate);
            let (t_str, t_status, t_missing, t_forced, t_est) = evaluate(
                &trusted_obj,
                &retained_history,
                &evicted_safe,
                &evicted_forced,
            )?;
            if t_est.estimate < est.estimate {
                trusted_str = t_str;
                status = t_status;
                missing = t_missing;
                forced_pending = t_forced;
                est = t_est;
            } else {
                if let Some(reverted) = evicted_forced.pop() {
                    retained_history.insert(0, reverted);
                }
                break;
            }
        }
    }

    plan.history = flatten_pairs(&retained_history);
    plan.trusted = trusted_str;

    if !fits_budget(&est) {
        let required = usize::try_from(est.estimate).unwrap_or(usize::MAX);
        return Err(Error::Capacity(required));
    }

    Ok(Assembly {
        status,
        safe_exits: evicted_safe.into_iter().map(|(q, _)| q.source).collect(),
        forced_exits: evicted_forced.into_iter().map(|(q, _)| q.source).collect(),
        missing,
        forced_pending,
        estimate: est.estimate,
        usable,
        wire_bytes: est.bytes,
        work_omitted,
        notices_omitted,
    })
}

fn parse_trusted(raw: &str) -> Result<Map<String, Value>> {
    if raw.trim().is_empty() {
        return Ok(Map::new());
    }
    let decoded = provider::json::decode(raw.as_bytes()).map_err(|_| Error::Invalid)?;
    match decoded {
        Value::Object(map) => Ok(map),
        _ => Err(Error::Invalid),
    }
}

fn prior_status_carry(trusted: &Map<String, Value>) -> (bool, u64, Option<String>) {
    let Some(existing) = trusted.get("context_status").and_then(Value::as_object) else {
        return (false, 1, None);
    };
    let unrestored = existing
        .get("has_unrestored_forced_history")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let generation = existing
        .get("context_generation")
        .and_then(Value::as_u64)
        .filter(|g| *g >= 1)
        .unwrap_or(1);
    let reset = existing
        .get("reset_reason")
        .and_then(Value::as_str)
        .map(str::to_owned);
    (unrestored, generation, reset)
}

fn has_tool(tools: &[Value], name: &str) -> bool {
    tools
        .iter()
        .any(|t| t["function"]["name"].as_str() == Some(name))
}

fn valid_span(span: &Span) -> bool {
    span.rev == 1
        && !span.source.0.is_empty()
        && span.start < span.end
        && span.end <= i64::MAX as usize
}

fn filter_session_history(
    history: &[(Span, Span)],
    source_map: &BTreeMap<&str, &TextSource>,
    current_owner: &SourceId,
) -> Vec<(Span, Span)> {
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    seen.insert(current_owner.0.as_str());

    let mut out = Vec::with_capacity(history.len());
    for (q, a) in history {
        if q.source == *current_owner
            || a.source == *current_owner
            || q.source == a.source
            || !valid_span(q)
            || !valid_span(a)
        {
            continue;
        }
        // Every question must be present in `sources` with a valid length;
        // assistant output pairs from M are already host checked.
        let q_ok = source_map
            .get(q.source.0.as_str())
            .is_some_and(|s| q.end <= s.length);
        if !q_ok {
            continue;
        }
        if seen.contains(q.source.0.as_str()) || seen.contains(a.source.0.as_str()) {
            continue;
        }
        seen.insert(q.source.0.as_str());
        seen.insert(a.source.0.as_str());
        out.push((q.clone(), a.clone()));
    }
    out
}

fn pair_lengths(pairs: &[(Span, Span)]) -> Vec<usize> {
    let mut lens = Vec::with_capacity(pairs.len() * 2);
    for (q, a) in pairs {
        lens.push(q.end - q.start);
        lens.push(a.end - a.start);
    }
    lens
}

fn flatten_pairs(pairs: &[(Span, Span)]) -> Vec<Span> {
    let mut out = Vec::with_capacity(pairs.len() * 2);
    for (q, a) in pairs {
        out.push(q.clone());
        out.push(a.clone());
    }
    out
}

fn opaque_id_key(id: &SourceId, source_map: &BTreeMap<&str, &TextSource>) -> String {
    if let Some(src) = source_map.get(id.0.as_str())
        && !src.reference.is_empty()
    {
        return src.reference.clone();
    }
    digest(id.0.as_bytes())
}

#[allow(clippy::too_many_arguments)]
fn build_context_status(
    context_rev: u64,
    context_generation: u64,
    reset_reason: Option<String>,
    prior_unrestored_forced: bool,
    recovery_tools: &[String],
    source_map: &BTreeMap<&str, &TextSource>,
    prior_evicted: &[SourceId],
    prior_forced: &[SourceId],
    retained_history: &[(Span, Span)],
    evicted_safe_history: &[(Span, Span)],
    evicted_forced_history: &[(Span, Span)],
    active_groups: &[NativeGroup],
) -> Result<(ContextStatus, SpanSet, SpanSet)> {
    // Only newly retired groups in this assembly count toward crop_strategy.
    let safe_evicted_groups = evicted_safe_history.len() as u64;
    let forced_evicted_groups = evicted_forced_history.len() as u64;
    let crop_strategy = CropStrategy::from_counts(safe_evicted_groups, forced_evicted_groups);

    let mut missing = SpanSet::default();
    let mut forced_pending = SpanSet::default();

    // Durable prior safely retired inputs: include only authorized ones from
    // `sources` as [0, length) rev=1 without inflating current eviction counts.
    for id in prior_evicted {
        if let Some(src) = source_map.get(id.0.as_str())
            && src.length > 0
        {
            missing.insert(opaque_id_key(id, source_map), 1, 0, src.length);
        }
    }

    // Durable prior force-retired inputs: include only authorized ones from
    // `sources` as [0, length) rev=1 in both `forced_pending` and `missing`
    // without inflating current eviction counts or disclosing hidden inputs.
    for id in prior_forced {
        if let Some(src) = source_map.get(id.0.as_str())
            && src.length > 0
        {
            let key = opaque_id_key(id, source_map);
            missing.insert(key.clone(), 1, 0, src.length);
            forced_pending.insert(key, 1, 0, src.length);
        }
    }

    for (q, a) in evicted_safe_history {
        missing.insert(opaque_id_key(&q.source, source_map), q.rev, q.start, q.end);
        missing.insert(opaque_id_key(&a.source, source_map), a.rev, a.start, a.end);
    }
    for (q, a) in evicted_forced_history {
        let qk = opaque_id_key(&q.source, source_map);
        let ak = opaque_id_key(&a.source, source_map);
        missing.insert(qk.clone(), q.rev, q.start, q.end);
        missing.insert(ak.clone(), a.rev, a.start, a.end);
        forced_pending.insert(qk, q.rev, q.start, q.end);
        forced_pending.insert(ak, a.rev, a.start, a.end);
    }

    // Subtract spans currently present verbatim in retained history or
    // authorized `log_read` results inside the protected active groups.
    // Only `missing` subtracts retained reads; `forced_pending` stays intact.
    for (q, a) in retained_history {
        missing.subtract(&opaque_id_key(&q.source, source_map), q.rev, q.start, q.end);
        missing.subtract(&opaque_id_key(&a.source, source_map), a.rev, a.start, a.end);
    }
    for g in active_groups {
        for r in &g.results {
            if let Some(span) = &r.source {
                missing.subtract(
                    &opaque_id_key(&span.source, source_map),
                    span.rev,
                    span.start,
                    span.end,
                );
            }
        }
    }

    let has_unrestored_forced_history = prior_unrestored_forced || !forced_pending.is_empty();

    let history_manifest =
        if missing.is_empty() && forced_pending.is_empty() && !has_unrestored_forced_history {
            None
        } else {
            let payload = serde_json::to_vec(&(
                "manifest.v1",
                context_rev,
                context_generation,
                &missing,
                &forced_pending,
                has_unrestored_forced_history,
            ))
            .map_err(|_| Error::Invalid)?;
            Some(digest(&payload))
        };

    let status = ContextStatus {
        schema_version: 1,
        revision: context_rev,
        context_generation,
        reset_reason,
        crop_strategy,
        safe_evicted_groups,
        forced_evicted_groups,
        has_unrestored_forced_history,
        history_manifest,
        available_recovery_tools: recovery_tools.to_vec(),
    };
    Ok((status, missing, forced_pending))
}
