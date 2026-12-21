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
  R -->|Sending after crash or Uncertain| V[Verify attempt]
  R -->|Saved| P[Interpret saved response]
  B -->|Prepared| S
  S -->|Saved| P
  P -->|Complete calls| T[Resolve each tool receipt]
  T -->|Group complete| N[Commit next step]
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
| Closed group | Commit ordered result links, position advance and owner revision together. Reevaluate window, tools and evidence next step. When guidance or withdrawal affects saved calls preserve originals, explicitly reject pending work and replan |

## Dispatch and feedback

1. Key invocations by `(response_id, ordinal, tool_call_id)`. Core binds actor, origin, canonical argument digest, target revision and required evidence. Derive command ID from that key. Changed arguments conflict. Reject ambiguous groups without inventing IDs or replies.
2. Intersect role tools and live grants. In strict mode bind approval before each model tool invocation. Explain denial or invalidation. Read queries never write business progress. Bind grant consumption and read snapshot, recheck before return. Host records page and result digest separately as protocol evidence.
3. Commit local mutations with their receipts through domain owners. Only a permitted native task can initiate business effects from this loop. Never expose an unknown effect as failure inviting retries. Park the dependency via its owner and keep separate status and cancellation controls.
4. Return field location, reason, allowed range and remedy on correctable errors. Each correction consumes a bounded step. Detect stalls by error fingerprint, object revision and argument digest. Yield on repeated errors with no new basis. A fresh tool_call_id cannot reset progress. Distinguish error, timeout, capacity and user wait.

## Model visibility and acceptance

Stable rules come from the role chapter and Context. Dynamic inputs include trusted origin, active scope, current instructions, required evidence, tool results and unread ranges. Models may plan and request tools without changing grants, rewriting Core IDs or converting uncertainty to success. Declared promises in final output need structured acceptance or prior receipt. In strict mode new acceptance follows the same approval as conscious_update, even in final text.

**Crash exercise.** One response creates a task then issues a local notice. Crash after task commit before its protocol result. Find the original task by key on restart. Never create a second one. If the notice now requires approval, wait at the second call. After a matching decision complete or return denial and supply both results in order before another request. Inspect business counts, approval, protocol messages and actual request independently.
