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
enum Criterion { Answer(Rubric), Artifact(FileCheck), Change(TargetCheck), Delivery(ReceiptCheck) }
enum TaskState { Open, Closed(Conclusion, EvidenceSet) }
enum Trigger { Immediate(CommandId), Occurrence(OccurrenceId) }
```

Core assigns task_id, revisions and criterion IDs. Each source binds stable identity, revision and original range. A target names the resource key, preimage or creation condition, required effect and admissible proof. Keep explicit prohibitions separately. Text-only work may have no effects. Writes and sends require corresponding targets and checks.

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
