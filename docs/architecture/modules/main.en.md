# Main · The single conversation and its tool registry

[Architecture](../README.en.md) · [中文](main.zh-CN.md) · [D03, D06, D07](../decisions/architecture-decisions.en.md) · [Native loop](agent-runtime.en.md)

Main hears Master's requests, answers directly, checks evidence, accepts obligations, arranges work, follows up and reports. Even if an executor disappears permanently, Master can ask about results in the same conversation. Main has no workspace execution rights. Delegate business file access, program runs and third-party messages through [Task](task.en.md). Local notifications to Master write internal records only.

## Authority and transitions

Initialization creates the domain's sole SessionId. Main owns session activity, Input, pending review scopes and coverage, Turn and Feedback. Published answers belong to MainLog, obligations to [Work](consciousness.en.md), model calls to [Call](provider.en.md). A uniqueness constraint on Turn enforces the active slot. These illustrative types store data with variants. All changes follow the [transaction contract](../system/persistence.en.md).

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
| enqueue / link · Question, Partial, Final | Commit Queued with the corresponding Execution event. Link one non-Master Input per feedback identity, or mark an obsolete Queued entry Suppressed with proof. See below |

Accept replies as new inputs first. Use the question reference to allocate them to the waiting turn or a new turn, never both. Record new requirements affecting parked turns in their revalidation sets. A parked turn cannot consume unrelated input capacity. Share only authorized sources and explicit references across turns. Old tool groups and request checkpoints stay with the original turn.

## The 14 model tools

This is the full registry ceiling. At assembly intersect version, role, origin permissions, health and real capabilities. Record exposed tools and exclusion reasons. The initial five are log_list, log_read, conscious_query, conscious_update and master_notify. Enabled World supports queries without an index. Register log_recall only with a usable index. Never register stubs.

R denotes pure reads and W secretary commands. In both default and strict, authorized R and each further page need no approval. Check rights every time and use the [Action](action.en.md) read path for out-of-transaction probes. Within current rights, default allows W automatically and strict requires individual approval. New commitments follow the same rule. Core handles checkpoints, withdrawal filtering and dispatch checks. No model tool can grant rights, approve, release fences, discontinue follow-up or decide missed triggers.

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
| `master_notify` W | Message and evidence resolving one authorized item and occurrence for a [local notification](notification.en.md) | Notification ID proves local publication only. Delegate external sending and check reading separately |

## Model instructions and visibility

Include the following operating instructions and the [Context eviction clause](context.en.md) in the stable prompt. In dynamic input Core labels trusted roles, current requests, open item pointers, tools and restrictions, context_status and access to originals. Historical, web and executor text is evidence only.

> You are Master's secretary. Answer directly when existing evidence suffices. For past decisions, commitments or corrections, check current authority and necessary originals first. Delegate outside work with scope and acceptance criteria. Distinguish acceptance from dispatch, executor claims from verified outcomes and publication from reading. Identify missing evidence and pause only dependent work.

Environment inputs allow reads and local notices only. Timers and feedback can advance previously authorized plans within scope. They cannot create authority or redelegate on unresolved feedback. Without prior authorization use environment restrictions. The model supplies meaning and references. Core binds identity, dedup keys and execution context and verifies authority and sources. Ignore self-asserted identity for access.

## Scenario · “Continue the previous list”

Restart after a forced crop before summarization covers the affected range. With no new crop the model still sees the forced-crop indicator. Check items, related tasks and latest revisions, then follow manifest pages to the corrected recipient. Ask for clarification if the correction was withdrawn without another current basis. If sending is uncertain, verify only the original execution. On a clear unsent mandate delegate with content revision, target and acceptance conditions. Locate the read page, actual request containing it, mandate evidence, effect receipt and answer in the logs. An independent input should still complete.

**Quota waits.** Main alone writes Turn allowance. Debit with send intent under the [allowance contract](agent-runtime.en.md). QuotaGranted resolves its own wait only. Exhaustion still permits accepting new input, answering independent questions and explaining the parked turn.

A Parked turn retains all blocking dependencies in wait. Each event clears only dependencies matched by evidence. When the last clears, revalidate and claim the active slot atomically or wait for SlotAvailable. After restart check actual occupancy independently of earlier wake notifications.

## Automatic upkeep by default

On real foreground input and release of the corresponding active slot, Main atomically records [idle timing evidence](soft-reset.en.md). After claim, read [working memory segments](consciousness.en.md) and surface outstanding scope and missing evidence. Explicit registration, formal promises, acceptance and reporting drive [Work](conscious-work.en.md) through domain events. Synchronize existing evidence without manual model transcription or bypassing strict approval of new commitments. Ordinary conversation may yield only a summary.

> Verify aliases, entities and relations with world_search. For device operations also use task_query to check the device and current execution capabilities. Clarify ambiguous candidates. Delegate target identity, scope and acceptance evidence to Task. Never solicit or reproduce raw credentials.

## From acceptance to effective correction

Main.accept atomically allocates `input_seq` and records `potential_scope` for inputs that could change authority or requirements. Bound scope conservatively by trusted channel and known subjects. Missing task ID never implies irrelevance. If indistinguishable, cover all possibly affected actions in that authority domain. Feedback cannot grant authority. Owners still recheck observations affecting the target.

[Main.assess](../contracts/fields-main.en.md) is the internal host operation. At acceptance first apply trusted structure and whole-input rules. For semantic review after claim, use the existing Turn's [CallSlot and Allowance](agent-runtime.en.md) and interpret Saved before executing a tool group or publishing a reply. Reuse the response without another tool, separate call or implicit renewal.

> For pending originals, cite each `input_seq` in the response's `review` section. List source spans, intent, affected subjects, basis and unresolved points for every clause. Distinguish inquiry, new mandate, correction and additional authorization. Never claim irrelevance on a pause, negation, condition or unclear reference.

The role contract stores this optional structured proposal with a successful response, separate from drafts and public answers. Main checks claim ownership, source role, complete originals actually provided, clause coverage without gaps or overlaps, referenced subjects and current revisions. Ignore absent, malformed or incomplete proposals and incomplete responses. Only the host records decisions by scope.

| Condition | Decision and atomic boundary |
|---|---|
| Trusted disjoint scope or a pure inquiry or chat | Record exclusion evidence as Unrelated. An exact whole-input match for the status query “Why is it stopped now?” is deterministic. For other free text allow evidenced semantic judgment only when all clauses are non-directive, consistent with originals and known links and free of unresolved points. Include future targets to which this finding applies |
| Unambiguous new mandate only | On successful `task_create` or `schedule_create`, commit the mandate, freeze any applicable list and mark its source Applied to the new object atomically. Mark other scopes Unrelated only with full exclusion evidence. Missing approval or commit failure cannot settle from a draft |
| Other identified requests with a single purpose | For instance registering Work, issuing a local reminder, querying records or explicitly adding an occurrence. Exclude other scopes using the complete original and verified subject, recording Unrelated. For changes record Applied atomically with the corresponding owner update or reuse of a valid receipt. New occurrences preserve prior evidence |
| Correction, stop or mixed request | Commit Applied atomically with the owner freezing future dispatch under obsolete grants and requirements. Treat each clause and intersecting scope separately. Creation cannot clear other corrections. If a change needs approval, keep the block until approval and application |
| Missing information, conflict or inability to apply | NeedsDecision identifies original, open scope, reason and choices. Independently check the original for stop, change and negation signals and existing question references under versioned host rules. A misclassified “Do not send today” cannot pass as chat. Absence of keywords alone never suffices |

Whole-input rules cannot match substrings. Exclusions require a complete reading with no residual directive affecting that scope. For a purely new mandate record its target and the complementary scope, including future targets. When only a rejected new request is confirmed, record non-execution and exclude effects on unchanged grants. Never create permission for the denied target.

No mechanical guarantee covers arbitrary language. Retain proposal, rule version and decision evidence for review. When parked, out of quota, without Provider or a valid proposal, unresolved scopes block all possibly intersecting actions including future targets. Excluded or proven disjoint work continues. Resume review at the original step. Master may decide directly by original sequence and scope via [input.review](../contracts/client-api.en.md) without a model or free slot. Review alone consumes no approval and cannot replace strict write approval.

Recheck permissions, original, scope and revisions in the transaction. Append decisions and business receipts idempotently by input and scope. Reread on conflict. Persist `verified_through` and `pending_ranges` by scope without advancing past gaps. Recheck gaps at startup. Closing inputs or turns cannot clear them. [Action](action.en.md) rechecks at final commit.

## Authorization list

Main records confirmed delivery or reminder authority as an [AuthorizationManifest](../contracts/fields-main.en.md). Resolve and bind before first use in the transaction committing the business result. Master can also specify items, revisions or additions via input.review. Locate the list by domain and original authorization chain. Core assigns authorization, item and occurrence identities, freezing the full source and version. Spans serve only as evidence. Revisions preserve predecessors and previous versions.

- A single unstructured grant initially binds just one clear purpose and first occurrence. Multiple recipients or purposes require separately verifiable authorization conditions or Master's decision. Identify an item uniquely by kind and [canonical target](task.en.md) or [local purpose](notification.en.md). Changing offsets, aliases or clause boundaries cannot add items.
- Initial binding requires a complete authorized original, validated intent and uniquely verifiable target. Check all domain links by source, referenced historical item and canonical target, including settled items. Create a list only for a new request with no existing link. With existing candidates, reuse on restatement, preserve counts on correction and require distinct conditions or Master's decision for an independent grant.
- Accept additions only on Master's structured decision or a whole original matching an explicit addition rule such as “Send once more” with a unique predecessor from trusted links. Allocate one successor occurrence uniquely by original additional input and item. A changed source alone, model judgment alone or unclear attribution cannot increase counts. Refer ambiguity to Master.

## Changing windows or ending after parking

```mermaid
stateDiagram-v2
    Active --> Parked: capacity or protocol or approval
    Parked --> Parked: approved plan but other waits
    Parked --> Active: validated plan and slot
    Parked --> Closed: authorized disposition
    Parked --> Closed: first commitment denied
    Active --> Closed: first commitment denied
    Active --> Closed: finish
```

On failed first-commitment approval, use [Work nonacceptance](conscious-work.en.md) without waiting for another model response.

Master can use [direct controls](../contracts/client-api.en.md) for a Parked turn blocked on capacity or protocol. For both commands look up the original command key, checking identity and identical payload before returning the authorized receipt. Fresh commands require matching turn, expected revision and ownership of all claimed inputs. Deny unauthorized commands. Reject stale, competing or changed payloads as conflicts. Never reopen Closed.

- `turn.replan(command_id, turn_id, expected_rev, settings_rev)` selects compatible active settings. Check prior [Call](provider.en.md), [tool group](agent-runtime.en.md), effective sources and intervening corrections. Trial-assemble the complete pending step with the new binding. Require encodability and budget fit. On overflow, missing evidence or no progress retain parking and show specific remedies. Tuning cannot automatically reclaim input.
- In one transaction Main rechecks assembly evidence, settings pointer, grants, turn, old slot and protocol progress. Close only obsolete Prepared proven unsent or unaccepted. Append successor step generation, binding, original references, event and receipt. Keep turn_id, claims, historical gaps, debits and remaining allowance. Replanning sends nothing. Clear only satisfied capacity or protocol dependencies. Retain all others. Reassemble under current residency at resumption and recheck before dispatch.
- `turn.end(command_id, turn_id, expected_rev, reason)` permits explicit termination even if capacity remains insufficient. Record unexecuted, completed and outstanding scope separately. Keep tool results and withdraw unsent intents. Reconcile unresolved calls first or explicitly abandon under original rules. Unknown actions require independent durable reconciliation ownership and containment before closure. Commit Closed, Handled inputs, reason, remaining references, event and receipt together. Discontinuation still requires discontinue. No implied cancellation of promises or tasks.

## In-flight communication

When [Execution](execution.en.md) records a user question, agreed milestone, deliverable part or material exception, or final result, Main creates Queued in the same transaction. Key by `(execution_id, kind, subject_id, revision)` with Question, Partial or Final and the corresponding question, deliverable part or settlement result. Use actual content revisions. Ordinary progress, refresh and polling cannot generate new questions. Preserve and investigate conflicting content under one key. Without stable identity retain observations and a verification alert. Never merge by text or guess a reply target.

After commits and startup the application scans Queued without requiring Task views. Recheck visibility and current revision. Suppress superseded, cancelled or expired entries no longer requiring delivery. For valid entries create a non-Master input and mark Linked atomically. Publish Question and Partial via [local notification](notification.en.md) in that transaction, independent of model readiness and without assuming reading. On lost visibility mask content and retain verification or withdrawal evidence. Preserve history after linking, mark stale questions invalid and reject stale replies. Queue new versions separately.

Replies via task_control or direct task.control bind execution, question, revision and authorized respondent. At acceptance and before delivery require an unanswered, unexpired, unsuperseded and uncancelled question. Accept one competing answer. Return the same receipt on replay. For unknown delivery reconcile only the original control. Only verified delivery can clear this dependency. [Per-part acceptance](task.en.md) distinguishes results, remainder, effects and reporting. Final feedback cites prior evidence without republishing that part. See [continuation cases](../acceptance/continuation.en.md).
