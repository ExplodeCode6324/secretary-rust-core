//! Versioned Settings validation and policy rules for WP06 Main.
//! Pure deterministic logic: no wall clock, no randomness, no SQL, no side
//! channels. Persistence and active-pointer commits belong to Main (`Queue`).
use crate::Error;
use crate::call::{
    Layout,
    provider::{self, Reasoning},
};
use crate::log::MAX_PAGE;
use crate::runtime::{Mode, Settings};
use crate::types::{Result, digest};

const MODEL: &str = "deepseek-v4.1-flash";
const VERSION: &str = "DeepSeek V4.1 Flash 1214";
const ADAPTER_REV: u64 = 2;
const OUTPUT_RESERVE: u64 = 2048;

/// Validate a candidate `Settings` deterministically before staging,
/// activation, claim, or replan.
///
/// Wall-clock freshness and in-process HMAC catalog proof are checked at
/// send/assembly time by Call, so committed settings remain deterministically
/// valid across cold restarts and event-projection replays.
pub fn validate(cfg: &Settings) -> Result<()> {
    if cfg.allowance == 0
        || i64::try_from(cfg.allowance).is_err()
        || cfg.fair_batch == 0
        || i64::try_from(cfg.fair_batch).is_err()
        || cfg.timeout_ms == 0
        || i64::try_from(cfg.timeout_ms).is_err()
        || cfg.page_bytes == 0
        || cfg.page_bytes > MAX_PAGE
        || cfg.retained_groups == 0
        || u64::try_from(cfg.retained_groups)
            .ok()
            .and_then(|n| i64::try_from(n).ok())
            .is_none()
        || cfg.instructions.trim().is_empty()
    {
        return Err(Error::Invalid);
    }

    if let Some(a) = &cfg.auto_renew
        && (a.batch_size == 0
            || a.max_batches == 0
            || a.renewal_window_ms == 0
            || i64::try_from(a.renewal_window_ms).is_err()
            || a.batch_size
                .checked_mul(a.max_batches)
                .and_then(|v| v.checked_add(cfg.allowance))
                .is_none_or(|v| v > i64::MAX as u64))
    {
        return Err(Error::Invalid);
    }

    if cfg.instructions.contains("<｜deepseek_image｜>") {
        return Err(Error::Unsupported);
    }

    let l = &cfg.limits;
    #[cfg(test)]
    if matches!(l.endpoint, crate::call::Endpoint::Loopback(0)) {
        return Err(Error::Unsupported);
    }
    if l.model != MODEL
        || l.adapter_rev != ADAPTER_REV
        || l.version.as_deref().is_some_and(|v| v != VERSION)
        || l.layout != Layout::AfterHistory
        || !l.no_truncation
        || !l.tools
        || l.evidence.trim().is_empty()
        || l.evidence == "controlled-v1"
        || l.valid_until_ms == 0
        || i64::try_from(l.valid_until_ms).is_err()
    {
        return Err(Error::Unsupported);
    }

    let b = &cfg.budget;
    if b.output != OUTPUT_RESERVE || b.reasoning != 0 || b.safety == 0 {
        return Err(Error::Unsupported);
    }
    let usable = provider::usable_with_reasoning(&l.native, b, Reasoning::Disabled)
        .map_err(|_| Error::Unsupported)?;
    if usable <= 0 {
        return Err(Error::Invalid);
    }
    Ok(())
}

/// Canonical SHA-256 digest of a `Settings` candidate for binding and dedup.
pub fn digest_settings(cfg: &Settings) -> Result<String> {
    let raw = serde_json::to_vec(cfg).map_err(|_| Error::Invalid)?;
    Ok(digest(&raw))
}

/// Strictness intersection across original binding, replan successor, and
/// current gate: if any applicable mode is `Strict`, `Strict` is preserved.
pub fn effective_mode(modes: &[Mode]) -> Mode {
    if modes.contains(&Mode::Strict) {
        Mode::Strict
    } else {
        Mode::Default
    }
}

fn same_target(previous: &Settings, next: &Settings) -> bool {
    if previous.limits.endpoint == next.limits.endpoint {
        return true;
    }
    #[cfg(test)]
    if let (crate::call::Endpoint::Loopback(a), crate::call::Endpoint::Loopback(b)) =
        (previous.limits.endpoint, next.limits.endpoint)
        && a > 0
        && b > 0
        && previous.limits.evidence == "controlled-v2"
        && next.limits.evidence == "controlled-v2"
    {
        return true;
    }
    #[cfg(test)]
    if let (crate::call::Endpoint::Loopback(a), crate::call::Endpoint::OpenCode) =
        (previous.limits.endpoint, next.limits.endpoint)
        && a > 0
        && previous.limits.evidence == "controlled-v2"
        && crate::call::provider::is_authenticated_live(&next.limits)
    {
        return true;
    }
    false
}

/// Validate a candidate replacement `Settings` for an explicit `turn.replan`
/// and return the effective mode intersection (never silently loosening
/// `Strict` to `Default`).
pub fn validate_replan(previous: &Settings, next: &Settings) -> Result<Mode> {
    validate(next)?;
    if !same_target(previous, next)
        || previous.limits.model != next.limits.model
        || previous.limits.adapter_rev != next.limits.adapter_rev
    {
        return Err(Error::Unsupported);
    }
    Ok(effective_mode(&[previous.mode.clone(), next.mode.clone()]))
}
