//! Durable Work state for non-task matters, protected registrations,
//! prohibitions and accepted commitments. Projections are deterministic,
//! host-sequenced and never expose raw source identifiers to the model.
//!
//! Supported explicit structured directives in Master originals (`register`).
//! The entire accepted original must be a single directive line (multi-line
//! text with embedded directives is rejected / fail-closed):
//! - `work:register <summary>` (optional `| prohibit: <prohibition>`)
//! - `work:commit <terms> | criteria: <c1>; <c2>`
//! - `work:cancel <item_id> rev=<n>`
//! - `work:fulfill <item_id> rev=<n>`
//! - `work:reopen <item_id> rev=<n>`
//! - `work:satisfy <item_id> <criterion_id_or_text> rev=<n>`
use crate::types::{Result, digest};
use crate::{Error, SourceId};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, BTreeSet};

const DEFAULT_QUERY_LIMIT: usize = 20;
const MAX_QUERY_LIMIT: usize = 100;
const MAX_SUMMARY_ITEMS: usize = 20;
const MAX_CLAUSE_BYTES: usize = 256;

const STATE_OPEN: &str = "Open";
const STATE_FULFILLED: &str = "Fulfilled";
const STATE_CANCELLED: &str = "Cancelled";

const KIND_COMMITMENT: &str = "commitment";
const KIND_TRACKING: &str = "tracking";
const KIND_FOLLOW_UP: &str = "follow_up";
const KIND_PROHIBITION: &str = "prohibition";
const KIND_REVIEW: &str = "review";
const KIND_LEAD: &str = "lead";
const KIND_QUESTION: &str = "question";

const OP_CREATE: &str = "create";
const OP_PROGRESS: &str = "progress";
const OP_FULFILL: &str = "fulfill";
const OP_CANCEL: &str = "cancel";
const OP_REOPEN: &str = "reopen";
const PROOF_SATISFY: &str = "satisfy";
const PROOF_COMMIT: &str = "commit";

/// Persistent Work projection owned by the domain and integrated into Queue.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Work {
    pub items: Vec<Item>,
    /// Compact operation-specific proofs extracted from Master originals,
    /// keyed by `SourceId.0`. Never stores raw background text.
    proofs: BTreeMap<String, SourceProof>,
    /// Committed `conscious_update` command receipts keyed by host command ID.
    receipts: BTreeMap<String, StoredReceipt>,
}

/// Durable Work record for a tracked matter, prohibition, review duty or commitment.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub rev: u64,
    pub kind: String,
    pub state: String,
    pub basis: Vec<SourceId>,
    pub protected: bool,
    pub registered_at: u64,
    pub updated_at: u64,
    pub terminal_at: Option<u64>,
    pub terminal_source: Option<SourceId>,
    pub summary: String,
    pub criteria: Vec<Criterion>,
    pub prohibitions: Vec<String>,
    pub acceptance_receipt: Option<String>,
    pub acceptance_key: Option<String>,
    pub release: Option<String>,
    pub due_at: Option<String>,
    pub history: Vec<RevisionNote>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Criterion {
    pub id: String,
    pub required: String,
    pub evidence: Vec<SourceId>,
    pub notes: Vec<String>,
    pub satisfied: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevisionNote {
    pub rev: u64,
    pub op: String,
    pub seq: u64,
    pub delta: String,
    pub source: Option<SourceId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceProof {
    seq: u64,
    text_digest: String,
    registered: bool,
    directives: Vec<DirectiveProof>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DirectiveProof {
    op: String,
    seq: u64,
    target_id: Option<String>,
    target_rev: Option<u64>,
    criterion_id: Option<String>,
    evidence_digest: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredReceipt {
    intent_digest: String,
    item_id: String,
    rev: u64,
    op: String,
    kind: String,
    state: String,
    protected: bool,
    first_commitment: bool,
    acceptance_receipt: Option<String>,
    outstanding_criteria: Vec<String>,
}

impl StoredReceipt {
    fn to_json(&self) -> Value {
        let mut obj = Map::new();
        obj.insert("id".into(), Value::String(self.item_id.clone()));
        obj.insert("item_id".into(), Value::String(self.item_id.clone()));
        obj.insert("rev".into(), Value::from(self.rev));
        obj.insert("op".into(), Value::String(self.op.clone()));
        obj.insert("kind".into(), Value::String(self.kind.clone()));
        obj.insert("state".into(), Value::String(self.state.clone()));
        obj.insert("protected".into(), Value::Bool(self.protected));
        obj.insert(
            "first_commitment".into(),
            Value::Bool(self.first_commitment),
        );
        obj.insert(
            "outstanding_criteria".into(),
            Value::Array(
                self.outstanding_criteria
                    .iter()
                    .cloned()
                    .map(Value::String)
                    .collect(),
            ),
        );
        if let Some(receipt) = &self.acceptance_receipt {
            obj.insert("acceptance_receipt".into(), Value::String(receipt.clone()));
        }
        Value::Object(obj)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryArgs {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateArgs {
    op: String,
    #[serde(default)]
    kind: Option<String>,
    #[serde(default)]
    target: Option<String>,
    #[serde(default)]
    expected_rev: Option<u64>,
    basis: String,
    delta: String,
    #[serde(default)]
    criteria: Option<Vec<String>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct QueryCursor {
    v: u32,
    offset: usize,
    total: usize,
    filter: Option<String>,
    visible_digest: String,
    snapshot_digest: String,
}

impl Work {
    /// Inspect an accepted Master original and record explicit registrations,
    /// prohibitions and compact operation-specific proofs bound to source,
    /// unique target and current item revision. Fails closed on missing,
    /// ambiguous or negated instructions and never copies unrelated codes.
    /// Idempotent by source.
    pub fn register(&mut self, source: &SourceId, seq: u64, text: &str) -> Result<()> {
        validate_source(source)?;
        validate_seq(seq)?;
        if text.trim().is_empty() {
            return Err(Error::Invalid);
        }

        let text_digest = digest(text.as_bytes());
        if let Some(prev) = self.proofs.get(&source.0) {
            return if prev.text_digest == text_digest {
                Ok(())
            } else {
                Err(Error::Conflict)
            };
        }

        let parsed = self.parse_master_original(seq, text)?;
        let has_reg = !parsed.registrations.is_empty() || !parsed.prohibitions.is_empty();
        if !has_reg && parsed.directives.is_empty() {
            return Ok(());
        }

        let mut promoted: Option<(usize, u64, String)> = None;
        let mut new_item: Option<Item> = None;

        if has_reg {
            let summary = if !parsed.registrations.is_empty() {
                join_clauses(&parsed.registrations)
            } else {
                join_clauses(&parsed.prohibitions)
            };
            let kind = if !parsed.registrations.is_empty() {
                KIND_TRACKING
            } else {
                KIND_PROHIBITION
            };
            let topic_key = normalize_topic(&summary);

            if !topic_key.is_empty()
                && let Some(idx) = self.items.iter().position(|item| {
                    item.state == STATE_OPEN
                        && !item.protected
                        && normalize_topic(&item.summary) == topic_key
                })
            {
                let next = next_rev(self.items[idx].rev)?;
                promoted = Some((idx, next, summary));
            } else {
                let item_id = derive_id(
                    "work",
                    &(1u32, "work.register", &source.0, seq, kind, &summary),
                )?;
                if self.items.iter().any(|item| item.id == item_id) {
                    return Err(Error::Conflict);
                }
                new_item = Some(Item {
                    id: item_id,
                    rev: 1,
                    kind: kind.into(),
                    state: STATE_OPEN.into(),
                    basis: vec![source.clone()],
                    protected: true,
                    registered_at: seq,
                    updated_at: seq,
                    terminal_at: None,
                    terminal_source: None,
                    summary: summary.clone(),
                    criteria: Vec::new(),
                    prohibitions: parsed.prohibitions.clone(),
                    acceptance_receipt: None,
                    acceptance_key: None,
                    release: None,
                    due_at: None,
                    history: vec![RevisionNote {
                        rev: 1,
                        op: "register".into(),
                        seq,
                        delta: summary,
                        source: Some(source.clone()),
                    }],
                });
            }
        }

        if let Some((idx, next, summary)) = promoted {
            let item = &mut self.items[idx];
            item.protected = true;
            item.rev = next;
            item.updated_at = seq;
            push_unique_source(&mut item.basis, source);
            for p in parsed.prohibitions {
                push_unique_string(&mut item.prohibitions, p);
            }
            item.history.push(RevisionNote {
                rev: next,
                op: "register".into(),
                seq,
                delta: summary,
                source: Some(source.clone()),
            });
        } else if let Some(item) = new_item {
            self.items.push(item);
        }

        self.proofs.insert(
            source.0.clone(),
            SourceProof {
                seq,
                text_digest,
                registered: has_reg,
                directives: parsed.directives,
            },
        );
        Ok(())
    }

    /// Read-only `conscious_query` filtered by caller visibility.
    /// Never exposes raw SourceIds or counts of hidden items.
    pub fn query(&self, args: &Value, visible: &[SourceId]) -> Result<Value> {
        let parsed = parse_query_args(args)?;

        if let Some(target_id) = parsed.id {
            let item = self
                .items
                .iter()
                .find(|item| item.id == target_id && is_visible(item, visible))
                .ok_or(Error::Denied)?;

            if parsed.state.as_deref().is_some_and(|st| item.state != st) {
                return Ok(json!({
                    "item": Value::Null,
                    "items": [],
                    "total": 0,
                    "omitted": 0,
                    "done": true,
                    "cursor": Value::Null,
                    "next": Value::Null,
                }));
            }

            let view = item_view(item);
            return Ok(json!({
                "item": view.clone(),
                "items": [view],
                "total": 1,
                "omitted": 0,
                "done": true,
                "cursor": Value::Null,
                "next": Value::Null,
            }));
        }

        let state_filter = parsed.state.as_deref();
        let mut matching: Vec<&Item> = self
            .items
            .iter()
            .filter(|item| is_visible(item, visible) && matches_state(item, state_filter))
            .collect();
        matching.sort_by(|a, b| sort_key(a).cmp(&sort_key(b)));

        let visible_digest = visible_set_digest(&matching)?;
        let snapshot_digest = snapshot_digest(&matching)?;
        let start = if let Some(raw_cursor) = parsed.cursor.as_deref() {
            let cursor = decode_cursor(raw_cursor)?;
            if cursor.v != 1 || cursor.filter.as_deref() != state_filter {
                return Err(Error::ResyncRequired);
            }
            if cursor.visible_digest != visible_digest && matching.len() < cursor.total {
                return Err(Error::Denied);
            }
            if cursor.visible_digest != visible_digest
                || cursor.snapshot_digest != snapshot_digest
                || cursor.offset == 0
                || cursor.offset >= matching.len()
            {
                return Err(Error::ResyncRequired);
            }
            cursor.offset
        } else {
            0
        };

        let limit = parsed.limit.unwrap_or(DEFAULT_QUERY_LIMIT);
        let total = matching.len();
        let end = start.saturating_add(limit).min(total);
        let done = end == total;
        let omitted = total.saturating_sub(end);

        let next_cursor = if done {
            None
        } else {
            let token = encode_cursor(&QueryCursor {
                v: 1,
                offset: end,
                total,
                filter: parsed.state,
                visible_digest,
                snapshot_digest,
            })?;
            Some(token)
        };

        let items: Vec<Value> = matching[start..end]
            .iter()
            .map(|item| item_view(item))
            .collect();

        Ok(json!({
            "items": items,
            "total": total,
            "omitted": omitted,
            "done": done,
            "cursor": next_cursor.clone(),
            "next": next_cursor,
        }))
    }

    /// Handle `conscious_update` with default unapproved authority (`approved = false`).
    pub fn update(
        &mut self,
        args: &Value,
        source: &SourceId,
        seq: u64,
        command: &str,
    ) -> Result<Value> {
        self.update_authorized(args, source, seq, command, false)
    }

    /// Handle `conscious_update` with strict validation, deterministic IDs,
    /// idempotent command replay, revision CAS and source-authority proof guards.
    /// `approved = true` authorizes an explicitly host-approved first commitment
    /// (`op == "create"` with `kind == "commitment"`) only; it never bypasses
    /// target-bound Master directive proofs for `progress` criteria, `fulfill`,
    /// `cancel`, or `reopen`.
    pub fn update_authorized(
        &mut self,
        args: &Value,
        source: &SourceId,
        seq: u64,
        command: &str,
        approved: bool,
    ) -> Result<Value> {
        validate_source(source)?;
        validate_seq(seq)?;
        if command.trim().is_empty() {
            return Err(Error::Invalid);
        }

        let parsed = parse_update_args(args)?;
        let intent_digest = canonical_update_intent(&parsed, source)?;

        // Check command replay before mutable state guards (F1/a12).
        if let Some(existing) = self.receipts.get(command) {
            return if existing.intent_digest == intent_digest {
                Ok(existing.to_json())
            } else {
                Err(Error::Conflict)
            };
        }

        match parsed.op.as_str() {
            OP_CREATE => self.apply_create(&parsed, source, seq, command, intent_digest, approved),
            OP_PROGRESS => self.apply_progress(&parsed, source, seq, command, intent_digest),
            OP_FULFILL => self.apply_fulfill(&parsed, source, seq, command, intent_digest),
            OP_CANCEL => self.apply_cancel(&parsed, source, seq, command, intent_digest),
            OP_REOPEN => self.apply_reopen(&parsed, source, seq, command, intent_digest),
            _ => Err(Error::Invalid),
        }
    }

    /// Limited trusted status summary for dynamic prompt context.
    /// Includes only visible open items carrying protection, prohibitions or
    /// outstanding criteria. Never discloses hidden items, unrelated info or
    /// raw SourceIds.
    pub fn summary(&self, visible: &[SourceId]) -> Value {
        let mut active: Vec<&Item> = self
            .items
            .iter()
            .filter(|item| {
                item.state == STATE_OPEN
                    && is_visible(item, visible)
                    && (item.protected
                        || !item.prohibitions.is_empty()
                        || item.has_outstanding_criteria())
            })
            .collect();

        active.sort_by(|a, b| {
            (
                !a.protected,
                a.prohibitions.is_empty(),
                a.due_at.is_none(),
                a.due_at.as_deref().unwrap_or(""),
                a.id.as_str(),
            )
                .cmp(&(
                    !b.protected,
                    b.prohibitions.is_empty(),
                    b.due_at.is_none(),
                    b.due_at.as_deref().unwrap_or(""),
                    b.id.as_str(),
                ))
        });

        let protected_count = active.iter().filter(|item| item.protected).count();
        let mut prohibitions = Vec::new();
        let mut outstanding_criteria_count = 0usize;
        for item in &active {
            for p in &item.prohibitions {
                push_unique_string(&mut prohibitions, p.clone());
            }
            outstanding_criteria_count += item.criteria.iter().filter(|c| !c.satisfied).count();
        }

        let shown = active.len().min(MAX_SUMMARY_ITEMS);
        let omitted = active.len().saturating_sub(shown);

        let items: Vec<Value> = active[..shown]
            .iter()
            .map(|item| {
                let mut obj = Map::new();
                obj.insert("id".into(), Value::String(item.id.clone()));
                obj.insert("rev".into(), Value::from(item.rev));
                obj.insert("kind".into(), Value::String(item.kind.clone()));
                obj.insert("state".into(), Value::String(item.state.clone()));
                obj.insert("protected".into(), Value::Bool(item.protected));
                obj.insert("summary".into(), Value::String(item.summary.clone()));
                obj.insert(
                    "prohibitions".into(),
                    Value::Array(
                        item.prohibitions
                            .iter()
                            .cloned()
                            .map(Value::String)
                            .collect(),
                    ),
                );
                obj.insert(
                    "outstanding_criteria".into(),
                    Value::Array(
                        item.outstanding_criteria()
                            .into_iter()
                            .map(Value::String)
                            .collect(),
                    ),
                );
                obj.insert(
                    "has_acceptance_receipt".into(),
                    Value::Bool(item.acceptance_receipt.is_some()),
                );
                if let Some(due) = &item.due_at {
                    obj.insert("due_at".into(), Value::String(due.clone()));
                }
                Value::Object(obj)
            })
            .collect();

        json!({
            "protected_count": protected_count,
            "prohibitions": prohibitions,
            "outstanding_items": active.len(),
            "outstanding_criteria_count": outstanding_criteria_count,
            "omitted": omitted,
            "items": items,
        })
    }

    /// Pure classification helper for callers deciding whether a validated
    /// `conscious_update` payload constitutes a first commitment.
    pub fn is_first_commitment(args: &Value) -> Result<bool> {
        let parsed = parse_update_args(args)?;
        Ok(parsed.op == OP_CREATE && parsed.kind.as_deref() == Some(KIND_COMMITMENT))
    }

    fn apply_create(
        &mut self,
        parsed: &UpdateArgs,
        source: &SourceId,
        seq: u64,
        command: &str,
        intent_digest: String,
        approved: bool,
    ) -> Result<Value> {
        if parsed.target.is_some() || parsed.expected_rev.is_some() {
            return Err(Error::Invalid);
        }
        let kind = parsed.kind.as_deref().ok_or(Error::Invalid)?;
        if !valid_kind(kind) {
            return Err(Error::Invalid);
        }

        let delta = parsed.delta.trim();
        let is_commitment = kind == KIND_COMMITMENT;
        let raw_criteria = parsed.criteria.as_deref().unwrap_or(&[]);
        if is_commitment && raw_criteria.is_empty() {
            return Err(Error::Invalid);
        }

        // A first commitment cannot be claimed from an unrelated original:
        // require either explicit host strict Master approval bound to these
        // arguments (`approved == true`) or an exact structured Master commit
        // directive recorded at `source`.
        if is_commitment && !approved && !self.has_commit_proof(source, seq, delta, raw_criteria)? {
            return Err(Error::Denied);
        }

        // Prevent duplicate creation of a matter already automatically
        // registered from the same Master source.
        if matches!(
            kind,
            KIND_TRACKING | KIND_PROHIBITION | KIND_FOLLOW_UP | KIND_REVIEW
        ) && (self.proofs.get(&source.0).is_some_and(|sp| sp.registered)
            || self.items.iter().any(|item| {
                item.basis.contains(source)
                    && item.history.first().is_some_and(|h| h.op == "register")
            }))
        {
            return Err(Error::Conflict);
        }

        let acceptance_key = if is_commitment {
            let norm_criteria: Vec<&str> = raw_criteria.iter().map(|c| c.trim()).collect();
            let seed =
                serde_json::to_vec(&(1u32, "work.commitment", &source.0, delta, norm_criteria))
                    .map_err(|_| Error::Invalid)?;
            let key = digest(&seed);
            if self
                .items
                .iter()
                .any(|item| item.acceptance_key.as_deref() == Some(key.as_str()))
            {
                return Err(Error::Conflict);
            }
            Some(key)
        } else {
            None
        };

        let item_id = derive_id(
            "work",
            &(1u32, "work.create", command, &source.0, seq, kind, delta),
        )?;
        if self.items.iter().any(|item| item.id == item_id) {
            return Err(Error::Conflict);
        }

        let acceptance_receipt = if is_commitment {
            Some(derive_id(
                "wacc",
                &(1u32, "work.accept", command, &item_id, seq),
            )?)
        } else {
            None
        };

        let mut criteria = Vec::with_capacity(raw_criteria.len());
        for (idx, text) in raw_criteria.iter().enumerate() {
            let trimmed = text.trim();
            let cid = derive_id(
                "crit",
                &(1u32, "work.criterion", &item_id, idx as u64, trimmed),
            )?;
            criteria.push(Criterion {
                id: cid,
                required: trimmed.to_owned(),
                evidence: Vec::new(),
                notes: Vec::new(),
                satisfied: false,
            });
        }

        let protected = kind_is_protected(kind);
        let prohibitions = if kind == KIND_PROHIBITION {
            vec![delta.to_owned()]
        } else {
            Vec::new()
        };
        let outstanding_criteria: Vec<String> =
            criteria.iter().map(|c| c.required.clone()).collect();

        let item = Item {
            id: item_id.clone(),
            rev: 1,
            kind: kind.to_owned(),
            state: STATE_OPEN.into(),
            basis: vec![source.clone()],
            protected,
            registered_at: seq,
            updated_at: seq,
            terminal_at: None,
            terminal_source: None,
            summary: delta.to_owned(),
            criteria,
            prohibitions,
            acceptance_receipt: acceptance_receipt.clone(),
            acceptance_key,
            release: None,
            due_at: None,
            history: vec![RevisionNote {
                rev: 1,
                op: OP_CREATE.into(),
                seq,
                delta: delta.to_owned(),
                source: Some(source.clone()),
            }],
        };

        let receipt = StoredReceipt {
            intent_digest,
            item_id,
            rev: 1,
            op: OP_CREATE.into(),
            kind: kind.to_owned(),
            state: STATE_OPEN.into(),
            protected,
            first_commitment: is_commitment,
            acceptance_receipt,
            outstanding_criteria,
        };
        let response = receipt.to_json();

        self.items.push(item);
        self.receipts.insert(command.to_owned(), receipt);
        Ok(response)
    }

    fn apply_progress(
        &mut self,
        parsed: &UpdateArgs,
        source: &SourceId,
        seq: u64,
        command: &str,
        intent_digest: String,
    ) -> Result<Value> {
        let idx = self.resolve_target(parsed)?;
        let item = &self.items[idx];
        if item.state != STATE_OPEN || seq < item.updated_at {
            return Err(Error::Conflict);
        }
        let next = next_rev(item.rev)?;
        let delta = parsed.delta.trim().to_owned();

        // Being newer or merely readable cannot authorize attaching an
        // unrelated input to this item. Criterion updates have their own
        // exact proof checks below. Preserve same-source follow-ups.
        let original_basis = item.registered_at == seq && item.basis.contains(source);
        if !original_basis && parsed.criteria.as_ref().is_none_or(Vec::is_empty) {
            let evidence =
                directive_evidence_digest(OP_PROGRESS, &item.id, item.rev, None, &delta)?;
            if !self.proofs.get(&source.0).is_some_and(|proof| {
                proof.seq == seq
                    && proof
                        .directives
                        .iter()
                        .any(|d| d.op == OP_PROGRESS && d.evidence_digest == evidence)
            }) {
                return Err(Error::Denied);
            }
        }
        let mut criteria = item.criteria.clone();
        if let Some(list) = &parsed.criteria {
            for entry in list {
                let key = entry.trim();
                let existing = criteria
                    .iter_mut()
                    .find(|c| c.id == key || c.required == key)
                    .ok_or(Error::Invalid)?;
                // Marking a criterion satisfied requires a validated, newer
                // Master directive bound to this source, item, revision and criterion.
                if !self.has_criterion_proof(source, seq, item, &existing.id) {
                    return Err(Error::Denied);
                }
                existing.satisfied = true;
                push_unique_source(&mut existing.evidence, source);
                push_unique_string(&mut existing.notes, delta.clone());
            }
        }

        let outstanding_criteria: Vec<String> = criteria
            .iter()
            .filter(|c| !c.satisfied)
            .map(|c| c.required.clone())
            .collect();
        let receipt = StoredReceipt {
            intent_digest,
            item_id: item.id.clone(),
            rev: next,
            op: OP_PROGRESS.into(),
            kind: item.kind.clone(),
            state: STATE_OPEN.into(),
            protected: item.protected,
            first_commitment: false,
            acceptance_receipt: item.acceptance_receipt.clone(),
            outstanding_criteria,
        };
        let response = receipt.to_json();

        let item = &mut self.items[idx];
        item.rev = next;
        item.updated_at = seq;
        item.criteria = criteria;
        push_unique_source(&mut item.basis, source);
        item.history.push(RevisionNote {
            rev: next,
            op: OP_PROGRESS.into(),
            seq,
            delta,
            source: Some(source.clone()),
        });
        self.receipts.insert(command.to_owned(), receipt);
        Ok(response)
    }

    fn apply_fulfill(
        &mut self,
        parsed: &UpdateArgs,
        source: &SourceId,
        seq: u64,
        command: &str,
        intent_digest: String,
    ) -> Result<Value> {
        let idx = self.resolve_target(parsed)?;
        let item = &self.items[idx];
        if item.state != STATE_OPEN || seq < item.updated_at {
            return Err(Error::Conflict);
        }
        let next = next_rev(item.rev)?;
        let delta = parsed.delta.trim().to_owned();

        let has_fulfill_proof = self.has_target_proof(source, seq, OP_FULFILL, item);
        let mut criteria = item.criteria.clone();
        let mut proved_any = false;
        if let Some(list) = &parsed.criteria {
            for entry in list {
                let key = entry.trim();
                let existing = criteria
                    .iter_mut()
                    .find(|c| c.id == key || c.required == key)
                    .ok_or(Error::Invalid)?;
                if !has_fulfill_proof && !self.has_criterion_proof(source, seq, item, &existing.id)
                {
                    return Err(Error::Denied);
                }
                existing.satisfied = true;
                proved_any = true;
                push_unique_source(&mut existing.evidence, source);
                push_unique_string(&mut existing.notes, delta.clone());
            }
        }

        // Settling an item (including protected/prohibition items with no criteria)
        // requires a validated, newer Master directive bound to this item, or
        // completing its final criterion with validated Master proof.
        if !has_fulfill_proof && (criteria.is_empty() || !proved_any) {
            return Err(Error::Denied);
        }

        // Every criterion must be proven before transitioning to Fulfilled.
        if criteria.iter().any(|c| !c.satisfied) {
            return Err(Error::Conflict);
        }

        let receipt = StoredReceipt {
            intent_digest,
            item_id: item.id.clone(),
            rev: next,
            op: OP_FULFILL.into(),
            kind: item.kind.clone(),
            state: STATE_FULFILLED.into(),
            protected: item.protected,
            first_commitment: false,
            acceptance_receipt: item.acceptance_receipt.clone(),
            outstanding_criteria: Vec::new(),
        };
        let response = receipt.to_json();

        let item = &mut self.items[idx];
        item.rev = next;
        item.state = STATE_FULFILLED.into();
        item.updated_at = seq;
        item.terminal_at = Some(seq);
        item.terminal_source = Some(source.clone());
        item.criteria = criteria;
        push_unique_source(&mut item.basis, source);
        item.history.push(RevisionNote {
            rev: next,
            op: OP_FULFILL.into(),
            seq,
            delta,
            source: Some(source.clone()),
        });
        self.receipts.insert(command.to_owned(), receipt);
        Ok(response)
    }

    fn apply_cancel(
        &mut self,
        parsed: &UpdateArgs,
        source: &SourceId,
        seq: u64,
        command: &str,
        intent_digest: String,
    ) -> Result<Value> {
        if parsed.criteria.is_some() {
            return Err(Error::Invalid);
        }
        let idx = self.resolve_target(parsed)?;
        let item = &self.items[idx];
        if item.state != STATE_OPEN || seq < item.updated_at {
            return Err(Error::Conflict);
        }
        if !self.has_target_proof(source, seq, OP_CANCEL, item) {
            return Err(Error::Denied);
        }
        let next = next_rev(item.rev)?;
        let delta = parsed.delta.trim().to_owned();
        let outstanding_criteria = item.outstanding_criteria();

        let receipt = StoredReceipt {
            intent_digest,
            item_id: item.id.clone(),
            rev: next,
            op: OP_CANCEL.into(),
            kind: item.kind.clone(),
            state: STATE_CANCELLED.into(),
            protected: item.protected,
            first_commitment: false,
            acceptance_receipt: item.acceptance_receipt.clone(),
            outstanding_criteria,
        };
        let response = receipt.to_json();

        let item = &mut self.items[idx];
        item.rev = next;
        item.state = STATE_CANCELLED.into();
        item.updated_at = seq;
        item.terminal_at = Some(seq);
        item.terminal_source = Some(source.clone());
        item.release = Some(delta.clone());
        push_unique_source(&mut item.basis, source);
        item.history.push(RevisionNote {
            rev: next,
            op: OP_CANCEL.into(),
            seq,
            delta,
            source: Some(source.clone()),
        });
        self.receipts.insert(command.to_owned(), receipt);
        Ok(response)
    }

    fn apply_reopen(
        &mut self,
        parsed: &UpdateArgs,
        source: &SourceId,
        seq: u64,
        command: &str,
        intent_digest: String,
    ) -> Result<Value> {
        let idx = self.resolve_target(parsed)?;
        let item = &self.items[idx];
        if item.state != STATE_FULFILLED && item.state != STATE_CANCELLED {
            return Err(Error::Conflict);
        }
        // Reopening requires a strictly later Master directive bound to this
        // item and its current terminal revision.
        if item.terminal_at.is_some_and(|t| seq <= t)
            || seq <= item.updated_at
            || item.terminal_source.as_ref() == Some(source)
        {
            return Err(Error::Conflict);
        }
        if !self.has_target_proof(source, seq, OP_REOPEN, item) {
            return Err(Error::Denied);
        }
        let next = next_rev(item.rev)?;
        let delta = parsed.delta.trim().to_owned();

        let mut criteria = item.criteria.clone();
        if let Some(list) = &parsed.criteria {
            for entry in list {
                let key = entry.trim();
                if let Some(existing) = criteria
                    .iter_mut()
                    .find(|c| c.id == key || c.required == key)
                {
                    existing.satisfied = false;
                } else {
                    let cid = derive_id(
                        "crit",
                        &(
                            1u32,
                            "work.criterion",
                            &item.id,
                            next,
                            criteria.len() as u64,
                            key,
                        ),
                    )?;
                    criteria.push(Criterion {
                        id: cid,
                        required: key.to_owned(),
                        evidence: Vec::new(),
                        notes: Vec::new(),
                        satisfied: false,
                    });
                }
            }
        }

        let outstanding_criteria: Vec<String> = criteria
            .iter()
            .filter(|c| !c.satisfied)
            .map(|c| c.required.clone())
            .collect();
        let receipt = StoredReceipt {
            intent_digest,
            item_id: item.id.clone(),
            rev: next,
            op: OP_REOPEN.into(),
            kind: item.kind.clone(),
            state: STATE_OPEN.into(),
            protected: item.protected,
            first_commitment: false,
            acceptance_receipt: item.acceptance_receipt.clone(),
            outstanding_criteria,
        };
        let response = receipt.to_json();

        let item = &mut self.items[idx];
        item.rev = next;
        item.state = STATE_OPEN.into();
        item.updated_at = seq;
        item.terminal_at = None;
        item.terminal_source = None;
        item.criteria = criteria;
        push_unique_source(&mut item.basis, source);
        item.history.push(RevisionNote {
            rev: next,
            op: OP_REOPEN.into(),
            seq,
            delta,
            source: Some(source.clone()),
        });
        self.receipts.insert(command.to_owned(), receipt);
        Ok(response)
    }

    fn has_target_proof(&self, source: &SourceId, seq: u64, op: &str, item: &Item) -> bool {
        let Some(sp) = self.proofs.get(&source.0) else {
            return false;
        };
        if seq < sp.seq {
            return false;
        }
        sp.directives.iter().any(|p| {
            p.op == op
                && p.target_id.as_deref() == Some(item.id.as_str())
                && p.target_rev == Some(item.rev)
                && p.seq > item.registered_at
                && p.seq >= item.updated_at
                && (op != OP_REOPEN || item.terminal_at.is_some_and(|t| p.seq > t))
        })
    }

    fn has_criterion_proof(
        &self,
        source: &SourceId,
        seq: u64,
        item: &Item,
        criterion_id: &str,
    ) -> bool {
        let Some(sp) = self.proofs.get(&source.0) else {
            return false;
        };
        if seq < sp.seq {
            return false;
        }
        sp.directives.iter().any(|p| {
            (p.op == PROOF_SATISFY && p.criterion_id.as_deref() == Some(criterion_id)
                || p.op == OP_FULFILL)
                && p.target_id.as_deref() == Some(item.id.as_str())
                && p.target_rev == Some(item.rev)
                && p.seq > item.registered_at
                && p.seq >= item.updated_at
        })
    }

    fn has_commit_proof(
        &self,
        source: &SourceId,
        seq: u64,
        delta: &str,
        criteria: &[String],
    ) -> Result<bool> {
        let Some(sp) = self.proofs.get(&source.0) else {
            return Ok(false);
        };
        if seq < sp.seq {
            return Ok(false);
        }
        let exact_digest = commit_evidence_digest(delta, criteria)?;
        Ok(sp
            .directives
            .iter()
            .any(|p| p.op == PROOF_COMMIT && p.evidence_digest == exact_digest))
    }

    fn resolve_target(&self, parsed: &UpdateArgs) -> Result<usize> {
        let target = parsed
            .target
            .as_deref()
            .filter(|t| !t.trim().is_empty())
            .ok_or(Error::Invalid)?;
        let expected_rev = parsed
            .expected_rev
            .filter(|r| *r >= 1 && i64::try_from(*r).is_ok())
            .ok_or(Error::Invalid)?;

        let idx = self
            .items
            .iter()
            .position(|item| item.id == target)
            .ok_or(Error::MissingObject)?;
        let item = &self.items[idx];

        if let Some(kind) = parsed.kind.as_deref() {
            if kind.trim().is_empty() {
                return Err(Error::Invalid);
            }
            if kind == KIND_COMMITMENT && item.kind != KIND_COMMITMENT {
                return Err(Error::Conflict);
            }
            if kind != item.kind {
                return Err(Error::Invalid);
            }
        }

        if item.rev != expected_rev {
            return Err(Error::Conflict);
        }
        Ok(idx)
    }
}

impl Item {
    fn has_outstanding_criteria(&self) -> bool {
        self.criteria.iter().any(|c| !c.satisfied)
    }

    fn outstanding_criteria(&self) -> Vec<String> {
        self.criteria
            .iter()
            .filter(|c| !c.satisfied)
            .map(|c| c.required.clone())
            .collect()
    }
}

fn validate_source(source: &SourceId) -> Result<()> {
    if source.0.trim().is_empty() {
        return Err(Error::Invalid);
    }
    Ok(())
}

fn validate_seq(seq: u64) -> Result<()> {
    if seq == 0 || i64::try_from(seq).is_err() {
        return Err(Error::Invalid);
    }
    Ok(())
}

fn next_rev(rev: u64) -> Result<u64> {
    rev.checked_add(1)
        .filter(|v| i64::try_from(*v).is_ok())
        .ok_or(Error::Invalid)
}

fn derive_id(prefix: &str, seed: &impl Serialize) -> Result<String> {
    let bytes = serde_json::to_vec(seed).map_err(|_| Error::Invalid)?;
    let hash = digest(&bytes);
    Ok(format!("{prefix}_{}", &hash[..24]))
}

fn push_unique_source(list: &mut Vec<SourceId>, source: &SourceId) {
    if !list.iter().any(|s| s == source) {
        list.push(source.clone());
    }
}

fn push_unique_string(list: &mut Vec<String>, value: String) {
    if !list.iter().any(|s| s == &value) {
        list.push(value);
    }
}

fn is_visible(item: &Item, visible: &[SourceId]) -> bool {
    !item.basis.is_empty() && item.basis.iter().all(|s| visible.contains(s))
}

fn matches_state(item: &Item, state: Option<&str>) -> bool {
    state.is_none_or(|st| item.state == st)
}

fn sort_key(item: &Item) -> (bool, &str, &str) {
    (
        item.due_at.is_none(),
        item.due_at.as_deref().unwrap_or(""),
        item.id.as_str(),
    )
}

fn valid_state(state: &str) -> bool {
    matches!(state, STATE_OPEN | STATE_FULFILLED | STATE_CANCELLED)
}

fn valid_kind(kind: &str) -> bool {
    matches!(
        kind,
        KIND_COMMITMENT
            | KIND_TRACKING
            | KIND_FOLLOW_UP
            | KIND_PROHIBITION
            | KIND_REVIEW
            | KIND_LEAD
            | KIND_QUESTION
    )
}

fn kind_is_protected(kind: &str) -> bool {
    matches!(
        kind,
        KIND_COMMITMENT | KIND_TRACKING | KIND_FOLLOW_UP | KIND_PROHIBITION | KIND_REVIEW
    )
}

fn reject_null_fields(args: &Value) -> Result<()> {
    let obj = args.as_object().ok_or(Error::Invalid)?;
    if obj.values().any(Value::is_null) {
        return Err(Error::Invalid);
    }
    Ok(())
}

fn parse_query_args(args: &Value) -> Result<QueryArgs> {
    reject_null_fields(args)?;
    let parsed: QueryArgs = serde_json::from_value(args.clone()).map_err(|_| Error::Invalid)?;
    if let Some(id) = &parsed.id
        && id.trim().is_empty()
    {
        return Err(Error::Invalid);
    }
    if let Some(state) = &parsed.state
        && !valid_state(state)
    {
        return Err(Error::Invalid);
    }
    if let Some(limit) = parsed.limit
        && (limit == 0 || limit > MAX_QUERY_LIMIT)
    {
        return Err(Error::Invalid);
    }
    if let Some(cursor) = &parsed.cursor
        && cursor.trim().is_empty()
    {
        return Err(Error::Invalid);
    }
    if parsed.id.is_some() && parsed.cursor.is_some() {
        return Err(Error::Invalid);
    }
    Ok(parsed)
}

fn parse_update_args(args: &Value) -> Result<UpdateArgs> {
    reject_null_fields(args)?;
    let parsed: UpdateArgs = serde_json::from_value(args.clone()).map_err(|_| Error::Invalid)?;
    if !matches!(
        parsed.op.as_str(),
        OP_CREATE | OP_PROGRESS | OP_FULFILL | OP_CANCEL | OP_REOPEN
    ) {
        return Err(Error::Invalid);
    }
    if parsed.basis.trim().is_empty() || parsed.delta.trim().is_empty() {
        return Err(Error::Invalid);
    }
    if let Some(kind) = &parsed.kind
        && kind.trim().is_empty()
    {
        return Err(Error::Invalid);
    }
    if let Some(target) = &parsed.target
        && target.trim().is_empty()
    {
        return Err(Error::Invalid);
    }
    if let Some(rev) = parsed.expected_rev
        && (rev == 0 || i64::try_from(rev).is_err())
    {
        return Err(Error::Invalid);
    }
    if let Some(criteria) = &parsed.criteria {
        let mut seen = BTreeSet::new();
        for c in criteria {
            let trimmed = c.trim();
            if trimmed.is_empty() || !seen.insert(trimmed) {
                return Err(Error::Invalid);
            }
        }
    }
    if parsed.op == OP_CREATE {
        if parsed.target.is_some() || parsed.expected_rev.is_some() {
            return Err(Error::Invalid);
        }
        let kind = parsed.kind.as_deref().ok_or(Error::Invalid)?;
        if !valid_kind(kind) {
            return Err(Error::Invalid);
        }
        if kind == KIND_COMMITMENT && parsed.criteria.as_ref().is_none_or(Vec::is_empty) {
            return Err(Error::Invalid);
        }
    } else if parsed.target.is_none() || parsed.expected_rev.is_none() {
        return Err(Error::Invalid);
    }
    Ok(parsed)
}

fn canonical_update_intent(parsed: &UpdateArgs, source: &SourceId) -> Result<String> {
    let criteria = parsed
        .criteria
        .as_ref()
        .map(|list| list.iter().map(|c| c.trim()).collect::<Vec<_>>());
    let raw = serde_json::to_vec(&(
        1u32,
        "conscious_update",
        parsed.op.as_str(),
        parsed.kind.as_deref(),
        parsed.target.as_deref(),
        parsed.expected_rev,
        source.0.as_str(),
        parsed.basis.trim(),
        parsed.delta.trim(),
        criteria,
    ))
    .map_err(|_| Error::Invalid)?;
    Ok(digest(&raw))
}

fn visible_set_digest(items: &[&Item]) -> Result<String> {
    let ids: Vec<&str> = items.iter().map(|item| item.id.as_str()).collect();
    let bytes = serde_json::to_vec(&(1u32, "work.visible", ids)).map_err(|_| Error::Invalid)?;
    Ok(digest(&bytes))
}

fn snapshot_digest(items: &[&Item]) -> Result<String> {
    let tuples: Vec<(&str, u64, &str, Option<&str>)> = items
        .iter()
        .map(|item| {
            (
                item.id.as_str(),
                item.rev,
                item.state.as_str(),
                item.due_at.as_deref(),
            )
        })
        .collect();
    let bytes = serde_json::to_vec(&(1u32, "work.snapshot", tuples)).map_err(|_| Error::Invalid)?;
    Ok(digest(&bytes))
}

fn encode_cursor(cursor: &QueryCursor) -> Result<String> {
    let bytes = serde_json::to_vec(cursor).map_err(|_| Error::Invalid)?;
    let tag = &digest(&bytes)[..16];
    Ok(format!("wc1.{}.{}", hex::encode(&bytes), tag))
}

fn decode_cursor(raw: &str) -> Result<QueryCursor> {
    let rest = raw.strip_prefix("wc1.").ok_or(Error::ResyncRequired)?;
    let (payload_hex, tag) = rest.split_once('.').ok_or(Error::ResyncRequired)?;
    if tag.len() != 16 || rest.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(Error::ResyncRequired);
    }
    let bytes = hex::decode(payload_hex).map_err(|_| Error::ResyncRequired)?;
    if &digest(&bytes)[..16] != tag {
        return Err(Error::ResyncRequired);
    }
    let cursor: QueryCursor = serde_json::from_slice(&bytes).map_err(|_| Error::ResyncRequired)?;
    if serde_json::to_vec(&cursor).map_err(|_| Error::ResyncRequired)? != bytes {
        return Err(Error::ResyncRequired);
    }
    Ok(cursor)
}

/// Model-safe projection of a Work item. Never includes raw SourceIds.
fn item_view(item: &Item) -> Value {
    let criteria: Vec<Value> = item
        .criteria
        .iter()
        .map(|c| {
            json!({
                "id": c.id,
                "required": c.required,
                "satisfied": c.satisfied,
                "evidence_count": c.evidence.len(),
            })
        })
        .collect();

    let mut obj = Map::new();
    obj.insert("id".into(), Value::String(item.id.clone()));
    obj.insert("rev".into(), Value::from(item.rev));
    obj.insert("kind".into(), Value::String(item.kind.clone()));
    obj.insert("state".into(), Value::String(item.state.clone()));
    obj.insert("protected".into(), Value::Bool(item.protected));
    obj.insert("registered_at".into(), Value::from(item.registered_at));
    obj.insert("updated_at".into(), Value::from(item.updated_at));
    obj.insert("summary".into(), Value::String(item.summary.clone()));
    obj.insert(
        "prohibitions".into(),
        Value::Array(
            item.prohibitions
                .iter()
                .cloned()
                .map(Value::String)
                .collect(),
        ),
    );
    obj.insert("criteria".into(), Value::Array(criteria));
    obj.insert(
        "outstanding_criteria".into(),
        Value::Array(
            item.outstanding_criteria()
                .into_iter()
                .map(Value::String)
                .collect(),
        ),
    );
    obj.insert("basis_count".into(), Value::from(item.basis.len()));
    obj.insert(
        "has_acceptance_receipt".into(),
        Value::Bool(item.acceptance_receipt.is_some()),
    );
    if let Some(receipt) = &item.acceptance_receipt {
        obj.insert("acceptance_receipt".into(), Value::String(receipt.clone()));
    }
    obj.insert(
        "due_at".into(),
        item.due_at
            .clone()
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    obj.insert(
        "release".into(),
        item.release
            .clone()
            .map(Value::String)
            .unwrap_or(Value::Null),
    );
    Value::Object(obj)
}

struct ParsedOriginal {
    registrations: Vec<String>,
    prohibitions: Vec<String>,
    directives: Vec<DirectiveProof>,
}

impl Work {
    fn parse_master_original(&self, seq: u64, text: &str) -> Result<ParsedOriginal> {
        let mut registrations = Vec::new();
        let mut prohibitions = Vec::new();
        let mut directives = Vec::new();

        let trimmed = text.trim();
        // Structured directives are accepted ONLY when the entire Master
        // original is a single directive line (never embedded in multi-line text).
        if trimmed.starts_with("work:") {
            if !trimmed.contains(['\n', '\r']) {
                self.parse_structured_directive(
                    seq,
                    trimmed,
                    &mut registrations,
                    &mut prohibitions,
                    &mut directives,
                )?;
            }
            return Ok(ParsedOriginal {
                registrations,
                prohibitions,
                directives,
            });
        }

        if let Some(proof) = self.progress_directive(seq, trimmed)? {
            directives.push(proof);
            return Ok(ParsedOriginal {
                registrations,
                prohibitions,
                directives,
            });
        }
        for (sentence, is_question) in split_sentences(trimmed) {
            if is_question || is_interrogative(&sentence) {
                continue;
            }
            let subclauses = split_subclauses(&sentence);
            let mut idx = 0;
            while idx < subclauses.len() {
                let clause = subclauses[idx].trim();
                if clause.is_empty() {
                    idx += 1;
                    continue;
                }
                if idx + 1 < subclauses.len() && is_prohibition_condition(clause) {
                    let next_clause = subclauses[idx + 1].trim();
                    if is_prohibition_clause(next_clause) {
                        push_unique_string(
                            &mut prohibitions,
                            bound_clause(&join_pair(clause, next_clause)),
                        );
                        idx += 2;
                        continue;
                    }
                }
                if is_prohibition_clause(clause) {
                    if !reply_constraint(&sentence, clause) {
                        push_unique_string(&mut prohibitions, bound_clause(clause));
                    }
                } else if is_registration_clause(clause) {
                    push_unique_string(&mut registrations, bound_clause(clause));
                }
                idx += 1;
            }
        }

        Ok(ParsedOriginal {
            registrations,
            prohibitions,
            directives,
        })
    }

    /// Bind a direct, single-purpose progress instruction while the
    /// original text and the then-current item revisions are both known.
    fn progress_directive(&self, seq: u64, text: &str) -> Result<Option<DirectiveProof>> {
        let sentences = split_sentences(text);
        let [(sentence, false)] = sentences.as_slice() else {
            return Ok(None);
        };
        let Some((header, change)) = sentence.split_once(['：', ':', '，', ',']) else {
            return Ok(None);
        };
        let change = change.trim();
        if change.is_empty()
            || is_interrogative(change)
            || is_prohibition_clause(change)
            || is_registration_clause(change)
        {
            return Ok(None);
        }
        let header = header.trim().to_ascii_lowercase();
        let header = header
            .strip_prefix('请')
            .or_else(|| header.strip_prefix("please "))
            .unwrap_or(&header)
            .trim();
        if header.starts_with("登记") || header.starts_with("register ") {
            return Ok(None);
        }
        let title = if let Some(name) = header
            .strip_prefix("更新")
            .or_else(|| header.strip_prefix("记录"))
        {
            name.trim().trim_end_matches("进展").trim_end_matches('的')
        } else if let Some(name) = header.strip_suffix("进展") {
            name.trim().trim_end_matches('的')
        } else if let Some(name) = header
            .strip_prefix("update ")
            .or_else(|| header.strip_prefix("progress on "))
        {
            name
        } else {
            return Ok(None);
        };
        let topic = normalize_topic(title);
        if topic.is_empty() {
            return Ok(None);
        }
        let mut found = self
            .items
            .iter()
            .filter(|item| item.state == STATE_OPEN && normalize_topic(&item.summary) == topic);
        let (Some(item), None) = (found.next(), found.next()) else {
            return Ok(None);
        };
        Ok(Some(DirectiveProof {
            op: OP_PROGRESS.into(),
            seq,
            target_id: Some(item.id.clone()),
            target_rev: Some(item.rev),
            criterion_id: None,
            evidence_digest: directive_evidence_digest(
                OP_PROGRESS,
                &item.id,
                item.rev,
                None,
                change,
            )?,
        }))
    }
    /// Parse an unambiguous single-line `work:<op> ...` structured directive.
    /// Destructive / target-bound directives (`cancel`, `fulfill`, `reopen`,
    /// `satisfy`) require both exact item ID and `rev=<n>` matching `item.rev`.
    /// Fails closed (records nothing) on any missing, stale or ambiguous field.
    fn parse_structured_directive(
        &self,
        seq: u64,
        line: &str,
        registrations: &mut Vec<String>,
        prohibitions: &mut Vec<String>,
        directives: &mut Vec<DirectiveProof>,
    ) -> Result<()> {
        let Some(rest) = line.strip_prefix("work:") else {
            return Ok(());
        };
        let (verb, body) = match rest.split_once(char::is_whitespace) {
            Some((v, b)) => (v.trim(), b.trim()),
            None => return Ok(()),
        };
        if body.is_empty() {
            return Ok(());
        }
        match verb {
            "register" => {
                if let Some((reg, prohib)) = body.split_once("| prohibit:") {
                    let reg = reg.trim();
                    let prohib = prohib.trim();
                    if !reg.is_empty() {
                        push_unique_string(registrations, bound_clause(reg));
                    }
                    if !prohib.is_empty() {
                        push_unique_string(prohibitions, bound_clause(prohib));
                    }
                } else {
                    push_unique_string(registrations, bound_clause(body));
                }
            }
            "commit" => {
                if let Some((terms, crit_raw)) = body.split_once("| criteria:") {
                    let terms = terms.trim();
                    let criteria: Vec<String> = crit_raw
                        .split(';')
                        .map(|c| c.trim().to_owned())
                        .filter(|c| !c.is_empty())
                        .collect();
                    if !terms.is_empty() && !criteria.is_empty() {
                        let ev = commit_evidence_digest(terms, &criteria)?;
                        push_unique_directive(
                            directives,
                            DirectiveProof {
                                op: PROOF_COMMIT.into(),
                                seq,
                                target_id: None,
                                target_rev: None,
                                criterion_id: None,
                                evidence_digest: ev,
                            },
                        );
                    }
                }
            }
            OP_CANCEL | OP_FULFILL | OP_REOPEN => {
                let (target_id, Some(expected_rev)) = strip_trailing_rev(body) else {
                    return Ok(());
                };
                if let Some(item) = self.items.iter().find(|it| it.id == target_id.trim())
                    && expected_rev == item.rev
                    && state_allows_directive(verb, item, seq)
                {
                    let ev = directive_evidence_digest(verb, &item.id, item.rev, None, line)?;
                    push_unique_directive(
                        directives,
                        DirectiveProof {
                            op: verb.into(),
                            seq,
                            target_id: Some(item.id.clone()),
                            target_rev: Some(item.rev),
                            criterion_id: None,
                            evidence_digest: ev,
                        },
                    );
                }
            }
            PROOF_SATISFY => {
                let (body_no_rev, Some(expected_rev)) = strip_trailing_rev(body) else {
                    return Ok(());
                };
                if let Some((target_id, crit_ref)) = body_no_rev.split_once(char::is_whitespace) {
                    let crit_ref = crit_ref.trim();
                    if !crit_ref.is_empty()
                        && let Some(item) = self.items.iter().find(|it| it.id == target_id.trim())
                        && expected_rev == item.rev
                        && state_allows_directive(PROOF_SATISFY, item, seq)
                    {
                        let mut matches = item
                            .criteria
                            .iter()
                            .filter(|c| c.id == crit_ref || c.required == crit_ref);
                        if let (Some(crit), None) = (matches.next(), matches.next()) {
                            let ev = directive_evidence_digest(
                                PROOF_SATISFY,
                                &item.id,
                                item.rev,
                                Some(&crit.id),
                                line,
                            )?;
                            push_unique_directive(
                                directives,
                                DirectiveProof {
                                    op: PROOF_SATISFY.into(),
                                    seq,
                                    target_id: Some(item.id.clone()),
                                    target_rev: Some(item.rev),
                                    criterion_id: Some(crit.id.clone()),
                                    evidence_digest: ev,
                                },
                            );
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn state_allows_directive(op: &str, item: &Item, seq: u64) -> bool {
    match op {
        OP_CANCEL | OP_FULFILL | PROOF_SATISFY => {
            item.state == STATE_OPEN && seq > item.registered_at && seq >= item.updated_at
        }
        OP_REOPEN => {
            (item.state == STATE_FULFILLED || item.state == STATE_CANCELLED)
                && item.terminal_at.is_some_and(|t| seq > t)
                && seq > item.updated_at
        }
        _ => false,
    }
}

fn strip_trailing_rev(body: &str) -> (&str, Option<u64>) {
    let trimmed = body.trim();
    if let Some((left, right)) = trimmed.rsplit_once("rev=")
        && left.ends_with(char::is_whitespace)
        && let Ok(rev) = right.trim().parse::<u64>()
        && rev >= 1
    {
        return (left.trim_end(), Some(rev));
    }
    (trimmed, None)
}

fn directive_evidence_digest(
    op: &str,
    target_id: &str,
    target_rev: u64,
    criterion_id: Option<&str>,
    clause: &str,
) -> Result<String> {
    let raw = serde_json::to_vec(&(
        1u32,
        "work.directive",
        op,
        target_id,
        target_rev,
        criterion_id,
        clause.trim(),
    ))
    .map_err(|_| Error::Invalid)?;
    Ok(digest(&raw))
}

fn commit_evidence_digest(delta: &str, criteria: &[String]) -> Result<String> {
    let norm: Vec<&str> = criteria.iter().map(|c| c.trim()).collect();
    let raw = serde_json::to_vec(&(1u32, "work.commit.proof", delta.trim(), norm))
        .map_err(|_| Error::Invalid)?;
    Ok(digest(&raw))
}

fn push_unique_directive(list: &mut Vec<DirectiveProof>, proof: DirectiveProof) {
    if !list.iter().any(|existing| existing == &proof) {
        list.push(proof);
    }
}

fn split_sentences(text: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        let is_period = ch == '.' && (i + 1 == chars.len() || chars[i + 1].is_whitespace());
        if matches!(ch, '。' | '！' | '？' | '；' | ';' | '!' | '?' | '\n') || is_period {
            let trimmed = current.trim();
            if !trimmed.is_empty() {
                out.push((trimmed.to_owned(), matches!(ch, '?' | '？')));
            }
            current.clear();
        } else {
            current.push(ch);
        }
    }
    let trimmed = current.trim();
    if !trimmed.is_empty() {
        out.push((trimmed.to_owned(), false));
    }
    out
}

fn split_subclauses(sentence: &str) -> Vec<&str> {
    sentence
        .split([',', '，'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}

fn join_pair(first: &str, second: &str) -> String {
    if first.is_ascii() && second.is_ascii() {
        format!("{first}, {second}")
    } else {
        format!("{first}，{second}")
    }
}

fn join_clauses(clauses: &[String]) -> String {
    if clauses.iter().all(|c| c.is_ascii()) {
        clauses.join("; ")
    } else {
        clauses.join("；")
    }
}

fn bound_clause(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.len() <= MAX_CLAUSE_BYTES {
        return trimmed.to_owned();
    }
    let mut end = MAX_CLAUSE_BYTES;
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    trimmed[..end].trim_end().to_owned()
}

fn is_interrogative(sentence: &str) -> bool {
    let s = sentence.trim();
    s.ends_with('?') || s.ends_with('？') || s.ends_with('吗') || s.ends_with('呢')
}

fn is_prohibition_condition(clause: &str) -> bool {
    let c = clause.trim();
    let lower = c.to_ascii_lowercase();
    c.contains("未经")
        || c.contains("确认前")
        || c.contains("批准前")
        || c.contains("同意前")
        || lower.starts_with("before ")
        || lower.starts_with("until ")
        || lower.starts_with("without ")
}

fn is_notification_only(clause: &str, lower: &str) -> bool {
    let has_notify = clause.contains("提醒")
        || clause.contains("通知")
        || has_ascii_phrase(lower, "reminder")
        || has_ascii_phrase(lower, "remind")
        || has_ascii_phrase(lower, "notify")
        || has_ascii_phrase(lower, "notification");
    has_notify && !clause.contains("登记") && !has_ascii_phrase(lower, "register")
}

fn is_registration_clause(clause: &str) -> bool {
    let c = clause.trim();
    if c.is_empty() {
        return false;
    }
    let lower = c.to_ascii_lowercase();
    if is_notification_only(c, &lower)
        || c.contains("不要登记")
        || c.contains("不用登记")
        || c.contains("别登记")
        || has_ascii_phrase(&lower, "do not register")
        || has_ascii_phrase(&lower, "don't register")
    {
        return false;
    }
    c.contains("登记")
        || (c.contains("复议") && !c.contains("复议提醒"))
        || has_ascii_phrase(&lower, "register")
        || has_ascii_phrase(&lower, "reconsider")
        || (has_ascii_phrase(&lower, "review")
            && !has_ascii_phrase(&lower, "review reminder")
            && (lower.starts_with("review ") || lower.starts_with("please review ")))
}

/// A restriction on composing the current response belongs to its original
/// input. It is not a standing Work obligation. Keep independent action bans,
/// explicit persistence, and approval conditions even in a mixed request.
fn reply_constraint(sentence: &str, clause: &str) -> bool {
    let scope = sentence.to_ascii_lowercase();
    let part = clause.to_ascii_lowercase();
    let mentions = |s: &str, words: &[&str]| words.iter().any(|word| s.contains(word));
    let durable = ["长期", "永久", "今后", "以后", "每次", "始终", "一直"];
    let standing = ["always ", "every ", "from now on", "permanent"];
    if is_prohibition_condition(clause)
        || mentions(&scope, &durable)
        || mentions(&scope, &standing)
        || mentions(
            &part,
            &["登记", "授权", "审批", "确认", "验证", "流程", "安全"],
        )
        || mentions(
            &part,
            &[
                "permission",
                "approval",
                "authorization",
                "verification",
                "safety",
            ],
        )
    {
        return false;
    }
    let response = [
        "回答", "回复", "答复", "作答", "输出", "写作", "译文", "格式", "字数",
    ];
    let composition = [
        "总结", "比较", "对比", "分析", "解释", "列出", "撰写", "翻译",
    ];
    let english = [
        "answer",
        "reply",
        "response",
        "write ",
        "summarize ",
        "translate ",
        "compare ",
    ];
    if !mentions(&scope, &response)
        && !mentions(&scope, &composition)
        && !mentions(&scope, &english)
    {
        return false;
    }
    // Require a composition or formatting predicate in the restriction
    // itself, so a request to explain a business ban cannot narrow the ban.
    let omissions = [
        "省略", "遗漏", "漏写", "漏掉", "简写", "缩写", "改写", "复述", "赘述",
    ];
    let style = [
        "段落", "字数", "标题", "小结", "表格", "脚注", "标点", "换行", "分段",
    ];
    let formatting = ["使用", "用", "添加", "加", "写", "采用", "列出", "插入"];
    let markup = [
        "heading",
        "bullet",
        "table",
        "footnote",
        "markdown",
        "paragraph",
        "list",
        "indent",
    ];
    let has_markup = |s: &str| {
        s.split(|c: char| !c.is_ascii_alphabetic())
            .any(|word| markup.contains(&word.strip_suffix('s').unwrap_or(word)))
    };
    let markers = ["不得", "不要", "先别", "禁止", "不许", "不准"];
    markers
        .into_iter()
        .chain([
            "不允许",
            "切勿",
            "do not ",
            "don't ",
            "must not ",
            "shall not ",
        ])
        .filter_map(|neg| part.split_once(neg).map(|(_, v)| v.trim_start()))
        .any(|action| {
            let starts = |verbs: &[&str]| verbs.iter().any(|v| action.starts_with(v));
            starts(&omissions)
                || starts(&["omit ", "paraphrase "])
                || (starts(&formatting) && mentions(action, &style))
                || (starts(&["include ", "use ", "add "]) && has_markup(action))
        })
}

fn is_prohibition_clause(clause: &str) -> bool {
    let c = clause.trim();
    if c.is_empty() {
        return false;
    }
    let lower = c.to_ascii_lowercase();
    if [
        "先别",
        "禁止",
        "严禁",
        "切勿",
        "不准",
        "不许",
        "不允许",
        "暂不",
        "暂勿",
    ]
    .iter()
    .any(|k| c.contains(k))
    {
        return true;
    }
    if c.contains("不得") && !c.contains("不得了") {
        return true;
    }
    if c.contains("不要") && !c.contains("不要紧") && !c.contains("不要客气") {
        return true;
    }
    if (c.contains("未经") || c.contains("确认前") || c.contains("批准前") || c.contains("同意前"))
        && (c.contains('别') || c.contains('不') || c.contains('勿') || c.contains('禁'))
    {
        return true;
    }
    if [
        "don't know",
        "do not know",
        "don't mind",
        "don't worry",
        "no problem",
        "no thanks",
    ]
    .iter()
    .any(|idiom| has_ascii_phrase(&lower, idiom))
    {
        return false;
    }
    if [
        "do not",
        "don't",
        "must not",
        "mustn't",
        "shall not",
        "prohibit",
        "forbid",
    ]
    .iter()
    .any(|k| has_ascii_phrase(&lower, k))
    {
        return true;
    }
    has_ascii_phrase(&lower, "no")
        && (has_ascii_phrase(&lower, "before")
            || has_ascii_phrase(&lower, "until")
            || has_ascii_phrase(&lower, "without"))
}

fn normalize_topic(text: &str) -> String {
    let mut s = text.trim();
    for prefix in ["请登记：", "请登记:", "请登记", "登记：", "登记:", "登记"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim();
            break;
        }
    }
    let lower = s.to_ascii_lowercase();
    let mut out = lower.as_str();
    for prefix in ["please register ", "register "] {
        if let Some(rest) = out.strip_prefix(prefix) {
            out = rest.trim();
            break;
        }
    }
    out.chars()
        .filter(|ch| {
            !ch.is_whitespace() && !matches!(ch, '.' | ',' | ';' | ':' | '。' | '，' | '；' | '：')
        })
        .collect()
}

fn has_ascii_phrase(haystack: &str, phrase: &str) -> bool {
    let bytes = haystack.as_bytes();
    let plen = phrase.len();
    if plen == 0 || bytes.len() < plen {
        return false;
    }
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(phrase) {
        let abs = start + pos;
        let end = abs + plen;
        let left_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphanumeric();
        let right_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
        while start < bytes.len() && !haystack.is_char_boundary(start) {
            start += 1;
        }
    }
    false
}
