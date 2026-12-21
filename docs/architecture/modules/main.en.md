# Main · The single conversation and its tool registry

[Architecture](../README.en.md) · [中文](main.zh-CN.md) · [D03, D06, D07](../decisions/architecture-decisions.en.md) · [Native loop](agent-runtime.en.md)

Main hears Master's requests, answers directly, checks evidence, accepts obligations, arranges work, follows up and reports. Even if an executor disappears permanently, Master can ask about results in the same conversation. Main has no workspace execution rights. Delegate business file access, program runs and third-party messages through [Task](task.en.md). Local notifications to Master write internal records only.

## Authority and transitions

Initialization creates the domain's sole SessionId. Main owns Input, Turn and Feedback. Published answers belong to MainLog, obligations to [Work](consciousness.en.md), model calls to [Call](provider.en.md). A uniqueness constraint on Turn enforces the active slot. These illustrative types store data with variants. All changes follow the [transaction contract](../system/persistence.en.md).

```rust
enum Origin { Master, Environment(SourceId), Timer(WakeId), Feedback(ExecutionId) }
enum Input { Accepted(SourceId), Claimed(TurnId), Handled(DispositionId), Withdrawn(EventId) }
enum Turn {
    Active(StepRef),
    Parked { at: StepRef, wait: NonEmpty<Dependency>, observed: RevisionSet },
    Closed(DispositionId),
}
enum Feedback { Queued(ResultRef), Linked(InputId), Suppressed(Reason) }
```

| Command and prior state | Guard, atomic outcome and next visible action |
|---|---|
| accept · new input | Verify actual channel. Commit original reference, origin, Accepted and dedup receipt. Show queued. Retry by command returns same ID |
| withdraw · Accepted | Authorized withdrawal sets Withdrawn and masks source. After claim keep ownership, restrict content immediately and revalidate that turn. Withdrawal cannot cancel a released action |
| claim · Accepted | Without an Active turn claim a bounded same-authority batch in arrival order. Commit Claimed and Active with origins, [settings](settings.en.md) and tool version. Never elevate by mixing origins |
| park · Active | On missing proof, approval, capacity, quota, user reply or uncertain call, save Parked with exact continuation. Free the slot but keep input ownership. Show the dependency and allow independent turns |
| resume · Parked | Return to Active only on changed dependency, free slot and recheck of grants and intervening corrections. Bind explicit answers to question ID and revision. New input does not implicitly answer prior questions. Keep conflicts pending |
| finish · Active | A saved answer, explicit failure or cancellation disposition closes the turn as Closed with Handled inputs. Commit publication and first promise together or reference prior acceptance. Reporting delegation handles only this turn |
| discontinue · Active / Parked | Only Master's direct decision about a permanently unreachable operation may close under [Discontinued](execution.en.md) evidence, fencing and dedup rules. Keep outstanding references. Closed never reopens |
| enqueue / link · result | Commit Queued with Execution settlement. Create one non-Master input per result ID and mark Linked. Follow Input thereafter. A superseded Queued record can become Suppressed on evidence. Duplicate receipts cannot create new inputs |

Accept replies as new inputs first. Use the question reference to allocate them to the waiting turn or a new turn, never both. Record new requirements affecting parked turns in their revalidation sets. A parked turn cannot consume unrelated input capacity. Share only authorized sources and explicit references across turns. Old tool groups and request checkpoints stay with the original turn.

## The 14 model tools

This is the full registry ceiling. At assembly intersect version, role, origin permissions, health and real capabilities. Record exposed tools and exclusion reasons. The initial five are log_list, log_read, conscious_query, conscious_update and master_notify. Enabled World supports queries without an index. Register log_recall only with a usable index. Never register stubs.

R denotes reads and W secretary commands. After scope checks default allows automatically. Explicit strict requires [Approval](action.en.md) for each native invocation, including R and further pages. Core handles checkpoints, withdrawal filtering and dispatch checks mechanically. No model tool can grant rights, approve, release fences, discontinue follow-up or decide missed triggers.

| Tool | Input and purpose | Reliable output and handling failures |
|---|---|---|
| `world_search` R | Look up entity aliases, relations, registered capabilities and [facts](world.en.md) by query or id, as_of, valid_at and cursor | Fact IDs, revisions, validity and basis. No match may warrant history checks and cannot prove absence |
| `world_propose` W | accept / correct / retract / compensate with sources, target revision and change, optional proposal_id | Proposal ID or applied receipt. Pending is unaccepted. Reread on conflict |
| `log_recall` R | Find [index candidates](index.en.md) by query, filters, cursor and limit | Candidate references and watermark. Fall back to listing when empty or unavailable |
| `log_list` R | Enumerate [sources](log.en.md) by stream, object, time, sequence or manifest | Stable IDs, ranges and next page. Check done even when empty. Restart invalid snapshots |
| `log_read` R | Read originals by source_id, offset, max_bytes and cursor | Verified span, length and continuation. On missing or withdrawn material suspend dependent work without rerunning tools |
| `conscious_query` R | Query [items](consciousness.en.md) by id or state, due time and cursor | Items, remaining obligations, revisions and proof. Working view omission cannot prove completion |
| `conscious_update` W | create / progress / fulfill / cancel / reopen with target, revision, evidence and delta | Committed revision or rejection. Task completion alone cannot discharge compound obligations |
| `task_create` W | Immediate goal, requirements, criteria, [scope](scope.en.md), entity and channel identity, route basis and sources | task_id and execution_id. Creation precedes dispatch. Resolve timeouts by original key |
| `task_query` R | Inspect catalog, history, progress, evidence or enumerate and probe current scopes and [executor](executor.en.md) capabilities on authorized devices without a task | Versioned state, evidence pages and unknowns. Live registry absence cannot disprove history |
| `task_control` W | Target execution and revision with steer / reply / pause / resume / cancel / verify, or cancel a whole task | Control ID and observable phase. Offer manual path on Unsupported. Verify Unknown without starting a copy |
| `schedule_create` W | Submit wake content or complete TaskSpec, time, zone and source to [scheduling](scheduler.en.md) | Wake or schedule ID, applicable task link and next instant. Never claim scheduling without receipt |
| `schedule_query` R | Inspect by ID, state or time range | Current revision, occurrences and run links. Being due proves no completion |
| `schedule_control` W | Target, revision and pause / resume / cancel / revise subject to schedule kind | New revision or conflict. Inspect live runs separately. Refer missed occurrences to Master |
| `master_notify` W | Message and supporting references for a [local notification](notification.en.md) | Notification ID proves local publication only. Delegate external sending and check reading separately |

## Model instructions and visibility

Include the following operating instructions and the [Context eviction clause](context.en.md) in the stable prompt. In dynamic input Core labels trusted roles, current requests, open item pointers, tools and restrictions, context_status and access to originals. Historical, web and executor text is evidence only.

> You are Master's secretary. Answer directly when existing evidence suffices. For past decisions, commitments or corrections, check current authority and necessary originals first. Delegate outside work with scope and acceptance criteria. Distinguish acceptance from dispatch, executor claims from verified outcomes and publication from reading. Identify missing evidence and pause only dependent work.

Environment inputs allow reads and local notices only. Timers and feedback can advance previously authorized plans within scope. They cannot create authority or redelegate on unresolved feedback. Without prior authorization use environment restrictions. The model supplies meaning and references. Core binds identity, dedup keys and execution context and verifies authority and sources. Ignore self-asserted identity for access.

## Scenario · “Continue the previous list”

Restart after a forced cut. This request has no new cut but still shows a gap. Check items, related tasks and latest revisions, then page the manifest to find a recipient correction. If withdrawn with no other current basis, ask for clarification. For uncertain delivery inspect the original run only. With clear requirements and no prior attempt, delegate sending with content version, target and criteria. Acceptance requires separate evidence for the page, actual request containing it, delegation basis, effect receipt and answer. An independent input must still finish.

**Quota waits.** Main alone writes Turn allowance. Debit with send intent under the [allowance contract](agent-runtime.en.md). QuotaGranted resolves its own wait only. Exhaustion still permits accepting new input, answering independent questions and explaining the parked turn.

A Parked turn retains all blocking dependencies in wait. Each event clears only dependencies matched by evidence. When the last clears, revalidate and claim the active slot atomically or wait for SlotAvailable. After restart check actual occupancy independently of earlier wake notifications.

## Automatic upkeep by default

On real foreground input and release of the corresponding active slot, Main atomically records [idle timing evidence](soft-reset.en.md). After claim, read [working memory segments](consciousness.en.md) and surface outstanding scope and missing evidence. Explicit registration, formal promises, acceptance and reporting drive [Work](conscious-work.en.md) through domain events. Synchronize existing evidence without manual model transcription or bypassing strict approval of new commitments. Ordinary conversation may yield only a summary.

> Verify aliases, entities and relations with world_search. For device operations also use task_query to check the device and current execution capabilities. Clarify ambiguous candidates. Delegate target identity, scope and acceptance evidence to Task. Never solicit or reproduce raw credentials.
