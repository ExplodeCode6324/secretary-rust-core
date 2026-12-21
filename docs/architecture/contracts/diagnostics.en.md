# Supervisor · Health and diagnostics

[Architecture](../README.en.md) · [中文](diagnostics.zh-CN.md) · [D15](../decisions/architecture-decisions.en.md)

Supervisor consumes time-bounded probes, progress and real failures on a separate control path. It publishes `(state, epoch, observed_at, valid_until, reason, affected, next_probe)` per component and scope. Serialize transitions and Context eviction commits by epoch in the same process. Restart changes the process generation. Health determines usable capabilities and cannot alter outcomes, quotas or capacity.

- Only explicit configuration produces Disabled. Enabling, startup or snapshot expiry gives Unknown. A passing initial probe with no unresolved fault permits Healthy. Hard errors, exhausted retries or no progress within the configured deadline give Degraded. Show isolated correctable errors and advancing lag separately.
- Persist fault markers with causes when possible. After restart repeat recovery checks if clearance is unproven. Passing a post-repair probe enters Recovering. Return to Healthy after checking the damaged function and advancing at least one batch if backlogged. Relapse yields Degraded. Forced eviction requires the [memory chapter](../modules/context.en.md) health conditions.
- Group diagnostics by component, subject, error class and epoch. Keep first failure, latest time, count and later causes. Show impact, fallback, next action and recovery. Emit sanitized storage errors to stderr and independent process status with timeouts even if both database and semantic services hang. Label process-only evidence when persistence fails.
- Working view includes rebuildable projections of Summary, Excerpt and Metadata and excludes authoritative Work. Follow [runtime logging](fixture.en.md) in normal and fixture profiles even without readers. Report observation write failures independently. Authorized UI separates per-boot crop alerts from pending spans across restarts.

## Finding the next action

`diagnose(subject, cursor?)` returns scoped state and observation time without a global success flag. Each group can be unavailable independently with a reason and responsible entry point.

| Fields | Purpose |
|---|---|
| component, epoch, reason, first_event, affected, next_probe | Locate component failure and degradation. Show fallback, probe and catch-up |
| turn_id, step, wait, dependency, next_action | Explain user, authorization, capability, quota, capacity and reconciliation waits with available direct controls |
| request_id, attempt_id, checkpoint, context_status, manifest, budget | Distinguish simulation, committed eviction, sent request and reads. Expand authorized gaps and pages |
| task_id, execution_id, action_id, effect, process, holds, proofs | Separate outcome, holds, effect and process. Show verification routes or explicit unknowns |
| input_seq, potential_scope, pending_ranges, verified_through | Show blocking basis and input.review to authorized readers only. Separate pending assessment, missing evidence and authorization waits |
| free_bytes, low, high, batch_bytes, observation_gap | Distinguish [low-space](../system/persistence.en.md) observation stops, recovery probes and authoritative write loss. Keep failed sampling or gap recording unknown |
| reader_age, wal_pages, checkpointed_pages, busy | Measure progress within one WAL generation. Rebaseline on rollover or truncation. Limit reads and investigate sustained stalls. Verify continuing writes separately |

Hang Working view and index while Main reaches capacity. Diagnostics must show three separate issues, preserving input, original reads and remediation controls. Eligible history with working readback can still leave safely. Verify health epoch change, resumed request and grouped errors after repair. Then lose writes and confirm independent diagnostics report nonacceptance with no new dispatch.

## Identifying failed segments

- For forgotten work show authorized Work obligations, protection, attention signal, alignment coverage and unread ranges, corrective decisions, inclusion or omission and actual send evidence per segment. A healthy summary cannot mask a Work write failure.
- For missing idle cleanup show foreground activity, threshold, candidate and active generation, deferral cause, next condition and receipt. Observe summaries, original reads, alignment and window switch separately.
- When a contact resolves but sending fails, show authorized broken links, registered versus observed capabilities, ambiguity, approval and effect reconciliation phases. Suppress secret material, verification content and restricted account relationships.
