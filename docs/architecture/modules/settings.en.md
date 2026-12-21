# Settings · Configuration, instructions and grant versions

[Architecture](../README.en.md) · [中文](settings.zh-CN.md) · [D14](../decisions/architecture-decisions.en.md)

Settings takes immutable candidates from Master (configuration, instructions, tool schemas, authorization policy and compatibility versions, with secret references only). Staged allows validation or withdrawal. Record rejection as Rejected and keep the old version. After validation compare the prior active revision, check local support and required settings, switch the pointer and emit the version event in one transaction. Preserve read-only history. Rebase conflicting submissions. Recover by pointer and receipt, leaving pending candidates inactive. Roll back by validating a new revision of known-good content. Never silently weaken or revert authorization.

A new turn pins the active version when claimed. Executions and maintenance segments retain their own bindings. Tuning never waits for synchronous rebuilding. Old turns resolve saved responses and results under their original protocol. Each new dispatch rechecks current grants, scope, sources and capabilities at the durable dispatch-intent commit. This orders policy switches. Later revocation blocks future dispatch and requires separate cancellation and verification for released attempts. Isolate incompatible unreleased work and show the missing version. Supply a compatible reader or explicitly end and replan under the new version. Keep attempts and reconcile outstanding effects.

## Three distinct versions

```rust
struct Binding { settings: Revision, instructions: Revision, schema: Digest }
struct Gate { grant_rev: Revision, scope_rev: Revision, visibility: Epoch }
enum Application { Staged(Candidate), Rejected(Reason), Withdrawn, Activated(Binding) }
```

Binding fixes interpretation for this turn. Gate tests present authority. The third version is the encoded request body held by [Call](provider.en.md). Matching the first two does not imply identical bodies. Emit SettingsActivated and change categories on activation. The TUI uses active, history and application to inspect actual versions, instruction digests and exclusions without returning secrets.

| Switch point | Owner action and recovery evidence |
|---|---|
| stage / validate | Master submits expected_rev, nonsecret settings and instructions. Staged can become Withdrawn. Outside the write transaction validate references, decodability, limits and required capabilities. Record Rejected without switching on failure |
| activate | Recheck digest, predecessor and rights and commit Activated, event and single active pointer together. Reject stale submissions with Conflict and no implicit merge. Terminal records stay immutable |
| Unsent / sent | Ordinary tuning stays pinned on existing turns. Tightened grants or lost required capabilities invalidate unsent permissions. Reject or replan. Verify issued calls by original version and retain saved responses and tool intent |
| Approved / awaiting dispatch | [Approval](action.en.md) checks display digest, policy, target and current grants. On enabling strict require individual approval for uncovered native writes, controls, delegations, notices and first commitments. Authorized pure reads are exempt in both modes. Returning to default never reuses invalidated approval or bypasses containment or withdrawal |
| Lost maintenance or adapter capability | New [Context](context.en.md) never waits on old maintenance. For undecodable segments or sessions permit verification and export of readable portions only. Check fingerprint after restoring support. Failed enabled features cannot claim Disabled |

**Acceptance.** Version A has a saved model reply and pending tool. Crash while activating B with revocation. Restart from the single active pointer. If B committed, reuse A's reply but deny the tool and use B next turn. Submit an invalid candidate. Verify B remains active and independent input and prior verification both progress.

## Logical call and send allowance deadlines

[Policy](../contracts/fields-main.en.md) configures relative durations in milliseconds. Reject zero, negative, missing required or unrepresentable durations. Use checked addition against Core UTC at instance creation and reject overflow. Restart reads stored absolute times. Parking counts toward elapsed time.

- For Main, native tasks and maintenance, [Call](provider.en.md) sets deadline at first Prepared to creation time plus `call_timeout_ms`. Retry, window changes or replanning can only preserve or tighten deadline and attempt caps while retaining consumption. After expiry with no send only Master's explicit call.renew can create a new logical call on this step with a fresh deadline. The old slot and cumulative usage stay unchanged.
- Main and native executions can preauthorize send allowances. With automatic renewal enabled, compute expires_at by adding `auto_renew.renewal_window_ms` to initial Allowance issuance. This bounds the initial and every automatic successor grant without rolling forward per batch. No such expiry applies with automatic renewal disabled. Master can explicitly grant further allowance without resetting Call deadline or usage or reopening the automatic window.
- Require the current time strictly before all applicable deadlines for each new send. Automatic renewal must also occur within its window. Expiry neither invalidates issued requests nor resolves unknown effects.

Master may configure `send_allowance` separately for Main or native execution with an initial limit and optional `auto_renew`. Renewal defaults off and requires positive values for batch increment, maximum renewal count and total duration. The initial grant has no predecessor. The application service submits a [continuation command](agent-runtime.en.md) keyed by owner and predecessor without creating a Scheduler plan. Owners verify progress, batches used and the intersection of original and current grants. Revocation blocks new renewals immediately. Relaxed settings cannot expand old grants. Maintenance is excluded.

## Applying memory policy

Version segment capacity, decay thresholds, alignment period, restoration lead time, idle threshold and enablement. [Soft reset](soft-reset.en.md) requires its maintenance and verification capabilities. Preserve original activity time and same-generation success on changes. Invalidate incompatible unpublished candidates. Shortening thresholds cannot remove protected work, replay past business operations or renew actual use. Work and Log remain directly readable with cleanup disabled. [Forced cut warnings](context.en.md) default to a reminder at 10 and a recommendation to stop for maintenance at 20. Require 0 < reminder threshold < maintenance threshold. Core pins thresholds on startup. Changes apply at next startup. Neither warning stops Core automatically.

**Explicit window change within a turn.** Only [Main turn.replan](main.en.md) can bind a new plan generation to a turn parked on capacity or protocol. The new generation interprets future steps only. Existing calls, tool results and approvals keep their identities. Reread after a pointer race. Switching cannot expand grants, reset usage or recreate input. Intersect original bindings, successor bindings and current grants for approval. Retain strict whenever any requires it, including a strict → default replan. An independent new turn with default throughout follows its own grants.
