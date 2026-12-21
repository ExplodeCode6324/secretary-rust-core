# AgentRuntime · Resumable native model loop

[Architecture](../README.en.md) · [中文](agent-runtime.zh-CN.md) · [D03, D06, D13](../decisions/architecture-decisions.en.md)

One loop serves [Main](main.en.md) and [native tasks](executor.en.md). The role injects instructions, tools, scope, log stream, outcome validator and permitted commands. External executors supply their own observations. Maintenance can use [Call](provider.en.md) directly without the interactive tool loop.

## Checkpoints and control flow

```rust
enum Owner { Main(TurnId), Task(ExecutionId) }
struct StepRef { owner: Owner, ordinal: u64, generation: u32 }
enum Yield { Next(StepRef), Wait(Dependency), Output(ResponseId), Stop(Reason) }
trait AgentRuntime {
    fn advance(&mut self, step: StepRef, role: &RoleContract) -> Result<Yield, Fault>;
}
```

The graph selects work on advance. Only Turn or Execution owns the durable position. Derive nodes from that position and committed Call and [Action](action.en.md) records. Never resume an in-memory node after restart.

```mermaid
flowchart TD
  R[Resolve step] -->|No slot| B[Build Context]
  R -->|Prepared| S[Check and send]
  S -->|Expired with no send| E[Close and wait for Master]
  R -->|ExpiredUnsent| E
  E -->|call.renew validated and successor prepared| R
  R -->|Sending after crash or Uncertain| V[Verify attempt]
  R -->|Saved| P[Interpret saved response]
  B -->|Prepared| S
  S -->|Saved| P
  P -->|Complete calls| T[Resolve each tool receipt]
  T -->|All results settled| G[Commit closure delta and step]
  G -->|Committed| N[Next step]
  G -->|Revision conflict| D[Reload residency and reuse receipts]
  D -->|Revalidated| G
  D -->|Missing proof or retry limit| W
  N --> R
  P -->|Final| F[Validate and publish via owner]
  V -->|Response recovered| P
  B -->|Capacity| W[Wait on dependency]
  V -->|Unknown| W
  T -->|Approval or missing proof| W
  W -->|Changed dependency| R
```

| Observed entry | Next action and invariant |
|---|---|
| No slot | Check owner allowance, guidance revision and cancellation before building role input. [Context](context.en.md) produces actual request with context_status. Commit checkpoint with Prepared |
| Prepared or sent | Follow [Provider](provider.en.md). A generation cannot hide unresolved or saved earlier calls. Closed slots permit stopping or a linked successor only under disposition evidence |
| Saved text | Check stop reason and role result contract. Refusal or truncation cannot run tools. Main validates answers and promises. Execution checks task outcomes. Publish by owner and response ID and fill only missing publications |
| Saved tool group | Validate completeness, unique IDs, frozen schema and arguments before processing in order. Unknown tools, permission changes and malformed arguments produce typed rejections without guessed commands. Accompanying prose is draft only |
| Interrupted group | Resolve each original receipt, recheck visibility and complete protocol. Reauthorize unsent work and reconcile uncertainty. Never send a partial group or skip a wait to execute later calls |
| Group complete | Commit a [closure delta](context.en.md) by GroupId against current residency revision together with ordered results, step advancement and owner revision. On conflict recompute against latest revision without changing Call, Saved or tool receipts. If guidance or withdrawal invalidates saved calls, preserve originals, reject outstanding items explicitly and replan |

## Dispatch and feedback

1. Key invocations by `(response_id, ordinal, tool_call_id)`. Core binds actor, origin, canonical argument digest, target revision and required evidence. Derive command ID from that key. Changed arguments conflict. Reject ambiguous groups without inventing IDs or replies.
2. Intersect role tools and live grants. In both modes check access per page and skip individual approval for pure reads. Queries never advance business progress. The host records pages and evidence separately and rechecks rights before return or reuse. Register and settle reads outside transactions via [Action](action.en.md). Main can use authorized read-only device probes only via task_query. Require individual approval for other tools under strict and explain rejection or invalidation.
3. Commit local mutations with their receipts through domain owners. Only a permitted native task can initiate business effects from this loop. Never expose an unknown effect as failure inviting retries. Park the dependency via its owner and keep separate status and cancellation controls.
4. Return field location, reason, allowed range and remedy on correctable errors. Each correction consumes a bounded step. Detect stalls by error fingerprint, object revision and argument digest. Yield on repeated errors with no new basis. A fresh tool_call_id cannot reset progress. Distinguish error, timeout, capacity and user wait.

## Model visibility and acceptance

Partition fixed instructions and dynamic views per [Context](context.en.md). Models cannot change grants, allocate identities or declare unresolved results successful. For semantic review models select unit IDs supplied by Core. The host checks originals, segmentation revision and complete coverage. Repair malformed Saved output within the original bounded turn while preserving pending ranges and successful tools. Never resend the original call or start a separate classification loop.

[Main](main.en.md) first accepts commitments only through conscious_update → Work.accept, atomically consuming required approval under current policy and writing the acceptance receipt. Park pending approval. Close with a nonacceptance explanation on denial, revocation, expiry or mismatch. Draft streams cannot confirm commitments. Final replies may cite only committed receipts. Existing commitments need no repeat approval. Unregistered text grants nothing automatically. Separate turns for independent inputs prevent denial from clearing other responsibilities.

**Crash exercise.** One response creates a task then issues a local notice. Crash after task commit before its protocol result. Find the original task by key on restart. Never create a second one. If the notice now requires approval, wait at the second call. After a matching decision complete or return denial and supply both results in order before another request. Inspect business counts, approval, protocol messages and actual request independently.

## Yield and replenishment

The role owner controls how many model sends a scheduling grant permits. Count committed send attempts independently of Context size, retry caps on one logical call and external rate limits. The value 20 is an N12 fault injection setting only.

```rust
struct Allowance {
    grant_id: GrantId, predecessor: Option<GrantId>, policy_rev: Revision, limit: u64, used: u64,
    progress_at_grant: ProgressRef, issued_at: InstantUtc, expires_at: Option<InstantUtc>,
}
```

- [Main](main.en.md) persists the first Allowance on claim and [Execution](execution.en.md) on native start under active settings. Each successor grant links its predecessor, retaining cumulative counts, attempts and remaining work. The owner debits one per send using unique grant_id and attempt_id in the same commit as Call entering Sending, event and receipt. Saved response interpretation, verification and protocol completion cost no send. Resolve an ambiguous commit by key first. With automatic renewal enabled, fix absolute expires_at at initial grant under [Settings](settings.en.md). Automatic successors inherit the same upper bound.
- With no balance or an expired grant, create no send attempt. Save QuotaYielded, original step, tool progress and remaining intent. Main enters Parked or Execution enters Waiting on Quota(grant_id). Existing Prepared stays unsent. Neither restart nor new input resets counts. Never refund Sending attempts on crash. For expiring grants debit only when now < expires_at. Yield at equality.
- Two replenishment paths only. Master approves by [direct administration](../contracts/client-api.en.md) with expected revision, predecessor and increment. Alternatively at the next service opportunity the application service submits a bounded continuation preauthorized by Master in [Settings](settings.en.md). Require remaining batches, a valid overall deadline and verifiable progress since grant start such as a newly satisfied criterion or consumed required range. Fresh IDs, repeated text and tool retries give no progress. Without progress defer to Master and never auto-renew.
- The owner accepts one successor per predecessor, commits QuotaGranted and clears only the matching dependency. Duplicate commands return the original receipt. Resume from the original StepRef only once other dependencies clear, a slot is available and grants are current. Rebuild changed requests. Replenishment cannot reopen Closed, bypass NoProgress or clear Uncertain. [Maintenance](maintenance.en.md) uses job-specific authorization.

## Restoring tool groups across turns

When turn A parks, freeze its open group, original order, per-call outcomes and continuation point. Independent turn B assembles only its own groups and visible closed history, excluding A's dangling calls and orphan results. Even identical tool names and tool_call_id in B cannot provide matches for A. If shared remote conversation state prevents isolation, disable that continuation mechanism and re-encode each turn from saved material. If independent encoding fails, return Unsupported and show compatible settings and [replan or end](main.en.md).

On A's return interpret Saved first with A's original checkpoint and protocol. Reuse receipts, reconcile uncertainty and check unexecuted items individually. If continuation requires a larger window, local verification and pairing may finish under the old protocol without a model request or bypassing dependencies. Wait if closure is still impossible. Before sending check grants, originals and amendments under the current window generation. Encode the complete group contiguously. Relevant B conclusions may enter only by sourced reference outside the group and cannot replace A's checkpoint. Inspect the actual body for exact call, order and result matches. Missing, duplicate, mismatched or unsupported pairs prevent sends. Retain the checkpoint and offer evidence repair, switching or termination.

A's old retained list is evidence only. Recheck committed exits and soft reset against current Residency and deduplicate by GroupId. Recompute only the affected delta if A's commit conflicts. Unfinished groups remain with their owning steps under original identities and cannot enter outgoing requests until complete. Context preserves original input order and source times on closure. Closure order cannot establish instruction precedence.
