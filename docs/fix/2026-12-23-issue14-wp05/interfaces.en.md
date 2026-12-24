# WP05 · Package 0 interfaces and first live trial

[中文](interfaces.zh-CN.md) · [Plan](plan.en.md) · [Cases](cases.en.md) · [Review conditions](record.en.md) · [Route](route.en.md)

On 2026-12-24 Master approved implementation and both decisions, specifying the OpenCode API and DeepSeek Flash. The [route amendment](route.en.md) supersedes direct Messages protocol, capability, stream and metering criteria in the plan and cases §4.2, §4.3 a31–a35 and §7. The authorization covers one capability query and at most one generation for the first trial. Missing capability evidence blocks dispatch. No route switch or resend is permitted. Use witnessed SIGKILL. Physical power loss remains untested.

## Frozen interfaces

The [shared types](../../../src/call.rs) follow `76b9bc4` and the [Call contract](../../architecture/modules/provider.en.md). This is the implementation contract. Package 0 does not deliver runtime behavior.

- **1A** implements the storage port `CallPort`. Resolve current input and history from same-domain originals after checking roles, sources and transitive permissions. The host binds the first slot to the current input source, Main, ordinal 0 and generation 0. Preparation, intent and save each install their event, evidence and receipt atomically. Intent commits with attempt and debit. Only a fresh commit returns dispatch material. Looking up the same key cannot mint a permit. Restricted frames and visible output have separate storage. Normal logs, backups and original readers do not grant access to frames.
- **1B** owns protocol, budgeting and transport. `provider::encode` freezes the body and `provider::inspect` independently recovers roles, tools, half-open byte spans and the stable history boundary. Preserve the budget method, length and digest. Only `SendPermit::send` consumes the bound target, attempt and bytes. Production sends credentials only to `GET /inference/v1/models` and `POST /inference/openai/v1/chat/completions` at `https://opencode.ai`. Both require certificate and hostname verification, no redirects and no automatic retries. The separate P1 lookup consumes no `SendPermit` or generation allowance. Test builds cover both paths using synthetic credentials and a controlled loopback port. The transport thread has no writer connection and checks the queue and lock again before sending. Keep authentication out of evidence.
- **1C** connects the host, queue and normal observation. Record input and closed history with `Store`, release it, then use the `Calls` port on `Queue` for `prepare_call`, `begin_send`, off-queue dispatch and `finish_call`. Verify status through `call_snapshot` and authorized output through `saved_output`. Use UTC milliseconds for persistent time, check the clock at assembly and inside the intent transaction, and measure elapsed time separately on a monotonic clock. Remote uncertainty isolates the original attempt. Local commit uncertainty blocks domain writes. On cold open, `Handle::reconcile_call` checks the original principal, command key and slot. Ordinary append recovery must never reenter a Call.
- **1T** is written independently by Claude Code under `tests/` using the [frozen K0 and K1 inventory](cases.en.md) as overridden by the [route amendment](route.en.md). The same criteria apply to 4T, package 5 and review. Keep the [CI groups](../../../.github/workflows/rust.yml) and per-file registration checks. Ordinary cases join library tests, pressure and lock loss run separately in serial, and live trials require explicit manual activation after authorization. Test builds use synchronous observation before and after preparation, intent and save commits. C2 shares the four intent and save cuts, with receiver counts 0, 0, 1 and 1. Witnesses must never replace decisions.

## First trial through final acceptance

1A updates the active marker, database, manifest, offline instructions and validation together. The sole writable combination is `2/2/1/2/2` with `whole-v2` manifests. v1 allows marker inspection only. No migrations or mixed formats. Keep existing backups working for domains without Calls. Block backup and collection for domains with Call records or references until 4S proves closure, permissions, collection and repair.

Record these live paths and dependencies at the first trial commit for package 5 to compare.

| Boundary | Items to compare |
|---|---|
| Host and storage | Authorization, transactions and permit issue in `queue.rs` and `call/host.rs`, plus `resolve_call`, `prepare_call_tx`, `begin_send_tx`, `finish_call_tx` in `sqlite/call.rs` |
| Dispatch and metering | Capabilities, encoding, inspection, budgeting, SSE termination and per-metric usage in `call/provider.rs`, `SendPermit::send`, destination, authentication isolation and streaming in `call/transport.rs`, locked dependencies and effective configuration |
| Both cold opens | `Store::open`, `Queue::open`, `sqlite::open`, `backup::validate`, `marker.rs`, `schema.sql`, object reads, `call_snapshot` and `saved_output` in `src/call.rs` and `call/host.rs`. Step 8 verifies the `normal` allowlist and zero added effects across both cold opens |

Aim to complete these paths in 1A–1C. Later 4C disclosure uses the original saved result. Irreversible withdrawal runs only in a separate controlled domain, superseding the independent copy wording in case step 12. No new intent, attempt, debit or dispatch. If 4A, 4B or 4S changes a live path or equivalence cannot be proven, final acceptance will likely require separate authorization for one more generation.

Package 0 checked interface compilation only. The initial shell lacked the tool path. After adding the Cargo tool directory, `cargo check --locked --offline` passed with unused code warnings for disconnected interfaces. No product tests or live requests ran.

**Pending alignment at incremental review.** Before live dispatch, verify host authentication for P1, binding to the original digest and origin of expiry. Cover both transport paths, capability overrides and freshness boundaries under control. Check the small request budget and deviations from disabled thinking. Test cross-frame misses, consistency, omitted values, unsupported cache writes and refusal to pass the trial with empty content. Acceptance requires execution evidence on the frozen candidate. An interface or parser alone cannot establish it.
