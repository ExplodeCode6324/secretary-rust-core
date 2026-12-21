# Task · Define what must be delivered

[Architecture](../README.en.md) · [中文](task.zh-CN.md) · [D10, D11](../decisions/architecture-decisions.en.md)

Task owns a versioned delegation. It defines who requested what, within which boundaries and under which criteria. [Execution](execution.en.md) owns progress and results per run. [conscious::work](conscious-work.en.md) keeps commitments to Master. Link these records by IDs and evidence references.

## Objects and entry points

```rust
struct TaskSpec {
    goal: TextRef, sources: NonEmpty<SourceSpan>, scope: ScopeRef,
    constraints: Vec<Constraint>, checks: NonEmpty<Criterion>,
    route: RoutePreference, effects: Vec<TargetSpec>,
}
enum DeliveryMode { OneShot, EditableArtifact }
enum Criterion { Answer(Rubric), Artifact(FileCheck), Change(TargetCheck), Delivery(ReceiptCheck) }
enum TaskState { Open, Closed(Conclusion, EvidenceSet) }
enum Trigger { Immediate(CommandId), Occurrence(OccurrenceId) }
```

Core assigns task_id, revisions and criterion IDs. Each source binds stable identity, revision and original range. A target names the resource key, preimage or creation condition, required effect and admissible proof. Keep explicit prohibitions separately. Text-only work may have no effects. Writes and sends require corresponding targets and checks.

Pin DeliveryMode in each TargetSpec from current authorization and criteria. OneShot covers sending, payment, publication and changes delivered by a single write. Use EditableArtifact only for a file whose authorized outcome allows intermediate writes and revisions with enforceable workspace, target and action limits. Clarify ambiguous grants first. Models, executors and new tasks cannot reclassify items. Publication after editing requires a separately authorized OneShot item.

| [Main tool](main.en.md) | Input and atomic result |
|---|---|
| `task_create` | Immediate TaskSpec. Check current source access, [Scope](scope.en.md), constraints and targets. Commit Open, a MainLog delegation reference, TaskLog origin and one Ready run. Return task_id, execution_id and revisions. No executor start yet |
| `task_query` | Without a task, enumerate authorized catalog, available scopes and executor capabilities. With IDs, page goals, runs, evidence per check, open questions and available controls by revision. Return current version and observation time |
| `task_control` | Route by execution_id, expected_rev and command to Execution. Whole-task cancel uses task_id and task revision to stop triggers and register cancellation requests for outstanding runs. Return acceptance and runs still needing verification |

Scheduled delegation uses schedule_create from [Scheduler](scheduler.en.md) to compose Task creation with plan registration without an immediate run. Both use the [same transaction rules](../system/persistence.en.md). Repeat commands return their receipts. Changed payloads conflict. A new command ID cannot bypass target fences.

## Who can change the goal

| Task edge | Guards, associated event and next step |
|---|---|
| ∅ → Open | Authorized creation passes and emits TaskCreated. Distinguish creation from later authorization waits. In strict mode approve the creation tool first |
| Open → Open | Link a fresh trigger or register closure via RunLinked or CloseRequested. A committed closure request rejects all fresh triggers. Duplicate triggers read the original result |
| Open → Closed | Triggers stopped and all linked runs terminal. Record TaskClosed and the supported conclusion. For never-started work a terminated plan with no run permits cancellation |
| Closed | Read only. A successor references the predecessor and valid requirements after prior-effect checks. Late evidence goes to the original Action |

Application services request closure at immediate-run settlement. A single recurring success leaves the task open until the final occurrence is settled. Report runs and misses individually. Any Discontinued outcome requires visible uncertainty. Closure alone cannot establish success. Steering may clarify compatible details. On changed criteria, target or authority freeze further dispatch, reconfirm and create a linked task while continuing original verification.

## Trace requirements back to evidence

[Main](main.en.md) proposes judgments against original requirements. Execution checks subject, source, time, target, evidence type and validity per criterion. Text quality can use an attributed semantic judgment. Missing original instructions, latest corrections or withdrawn evidence lead to MissingEvidence with unresolved references and prevent unsupported dispatch. Code checks declared source-to-criterion links. It cannot guarantee complete interpretation of natural language.

**Counterexample for acceptance.** In “prepare and send”, the list delivered in an external summary can satisfy Answer. “Sent” without agreed channel proof leaves Delivery unresolved. Reopen the same execution_id from Core's catalog and settle only after obtaining valid proof from that session or destination. After uninstall, both criteria remain inspectable via MainLog and [TaskLog](log.en.md). Main separately records report publication.

## Attributing a task and its results to the right entities

When [World](world.en.md) resolves a target, Task pins the selected identity and relationship revisions, sources, channel identity and acceptance criteria. Distinguish requester, operating account, recipient, device and executor. Deliver only necessary authorized target material. Executors need no access to the full relationship graph. Recheck current mappings at scheduled trigger and before dispatch. Record the verification basis for a rename with unchanged bindings. Freeze affected dispatch on rebinding, ambiguity or lost access and apply the target change rules.

Execution matches each receipt to the original task, attempt, target and criterion. Judge multiple targets separately. For a wrong or ambiguous destination retain the observation and pass known deviations and unresolved effects to [Action](action.en.md). Another contact's receipt cannot satisfy the criterion. Main explains history against original bindings and reports current changes separately. New relationships take effect only after World admission.

## A2 · Authorized delivery count

Even after [Scope](scope.en.md) release, Task retains cross-task delivery identities and decisions within the domain. The business key is `(authorization_id, delivery_id, occurrence_id)`. Core resolves the original confirmed authorization, an indivisible item from its normalized delivery list and the authorized ordinal or [schedule](scheduler.en.md) occurrence. A one-off immediate action uses a fixed first occurrence. A new command, model-generated ordinal, text digest, executor or task ID cannot substitute.

[Main](main.en.md) first resolves the source to a unique AuthorizationManifest item. Task matches by effect kind and canonical target. Use the [Scope](scope.en.md) ResourceKey for files and the channel, operating account and actual recipient identity for sends. Distinguish independent deliveries on the same target by their authorized conditions. Target preimage, wording, route and call parameters support revision and approval checks only. Answer-only work with no external effect creates no write opportunity.

Verify a one-to-one match between all targets and items. Commit initial delegation with Main's Applied, list and ownership. Revisions or rebinding retain the item's occurrence and target history. Only explicit additions or valid new periods add occurrences. Resolve recurrence by the authorized rule and unique due instant, reusing the period on rescans or catch-up. Block enqueue on missing, mismatched or ambiguous sources. Recheck after Master's decision.

- Resolve the original item by source and authorization chain, then check current `requirement_rev` and target binding. Splitting, rewording, replanning, task replacement and switching immediate or scheduled entry preserve the opportunity. Corrections invalidate old plans without adding counts. If a distinct item or explicit additional mandate cannot be proven, pause for Master. “Send once more” preserves predecessor and new evidence and adds exactly one occurrence, even on replay of that authorization.
- At admission atomically bind a valid key to the current delegation. Refer to existing work or proven results without creating another Ready execution. Recurring plans bind authorization and items first and claim each occurrence at enqueue. For replacement, freeze old dispatch, verify authority and residual scope, and transfer unused links atomically. Never transfer spent, unresolved or withdrawn scope. Model instructions cannot expand items or counts.

```mermaid
stateDiagram-v2
    [*] --> Available: authorized
    Available --> Reserved: first dispatch
    Reserved --> Reserved: verified next edit
    Reserved --> Spent: one-shot effect or closed edits with changes
    Reserved --> Available: no effect in chain and no late delivery
    Spent --> [*]
```

| Opportunity owned by Task | Atomic evidence and permitted actions |
|---|---|
| Available | Recheck grant, requirement revision, binding and [A1](action.en.md). On first dispatch compare and reserve each item for execution_id and Action. External start reserves all possible effects together. Native start checks only. Reserve upon actual effectful tool dispatch. Roll back the whole group on failure |
| Reserved | Continue an existing attempt only if still live and safe from retriggering. Only EditableArtifact permits another edit in the same run under the conditions below. On uncertainty only verify or mitigate. Return atomically only on proven non-application for the entire chain and exclusion of late effects. Timeout, discontinuation, cancellation acceptance and restore give no refund |
| Spent | Consume OneShot atomically with Action effect proof. Never resend while delivery remains unconfirmed after sending. Consume EditableArtifact on closure evidence below. Reuse matching proof read-only in both cases. Spending does not prove acceptance. Failed acceptance, absent report, archival and release never refund counts |

### Edits for one deliverable

1. **First write.** For a report in an authorized directory, Task binds the opportunity to the original execution and unique target. Action settles the draft v1 write by preimage and postimage. Task keeps Reserved and permits authorized readback. Record edits, readback and acceptance separately.
2. **Next write.** Each native edit uses a fresh Action linked to the same opportunity and immediate predecessor. Apply [Action](action.en.md) guards. Require a verified v1 as the base for v2. Replayed tools retrieve only the original receipt. Edits create no items, tasks or opportunities. For external delegation the [executor](executor.en.md) provides agreed target and revision evidence under the same reservation.
3. **Closure.** [Execution](execution.en.md) submits finalization evidence per item. Check final version, criteria, whole-chain effects and absence of late writes. Task commits Spent atomically. On failure or cancellation with proven changes and no further writes possible, record Spent with termination and report nondelivery. Keep uncertainty Reserved after discontinuation. Consume atomically on late proof of changes with writing stopped, or return only with no effects and none possible later. Neither reopens the run. Independent sending still requires its own opportunity and the current final revision.

Task alone writes the opportunity. Commit the Reserved owner and Action references with release to prevent concurrent takeover or a different execution after restart. Action alone records preimages, postimages, predecessors and effects. Rebuild edit progress by business key and commit order without another delivery counter or edit state machine.

Each independently possible effect requires separate Action evidence. Keep inseparable mixed effects reserved until resolved. Schedule only the proven unapplied and still authorized remainder. Keep Task conclusions as of settlement. Reconcile late proof through the original Action and linked opportunity without reopening terminal tasks. Never claim exactly-once delivery unsupported by the channel. See [delivery cases](../acceptance/dispatch.en.md).

**Concurrency and restart.** Serialize grant changes, reservation and effect decisions in [single-writer transactions](../system/persistence.en.md). Core binds the unique source position and authorized item at grant. Enforce a unique claim per business key. Never infer allowed counts from the number of created tasks. After restart reconcile each reservation against its Action. Isolate missing links, restored copies spanning snapshot gaps or conflicting states until evidence supports a return to Available.
