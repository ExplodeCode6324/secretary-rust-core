# Scheduler · Due work, wakeups and missed occurrences

[Architecture](../README.en.md) · [中文](scheduler.zh-CN.md) · [D10](../decisions/architecture-decisions.en.md)

Scheduler reads clocks and conditions and submits commands to owners. Schedule alone owns plans, occurrence records and Wake. It requests run creation from [Execution](execution.en.md) or input acceptance from [Main](main.en.md). Those owners decide what happens next.

```rust
enum ScheduleSpec { Wake { at: InstantUtc, note: SourceRef }, Work { rule: Rule, task: TaskSpec } }
enum Plan { Armed(Next), Paused(PauseReason), Ended(EndReason) }
enum PauseReason { Manual, Missed(OccurrenceId), InvalidRule }
enum Wake { Pending, Fired(InputId), Cancelled }
enum Condition { Met(Proof), NotMet(Reason), Unknown(Fingerprint) }
```

## Registration and queries

- `schedule_create` takes ScheduleSpec, sources, time zone and applicable deadlines. Persist a one-shot Wake. Create a one-shot or recurring Work rule with a new [Task](task.en.md) in one transaction without immediate dispatch. Return schedule_id, revision, next UTC instant and task_id where applicable.
- `schedule_query` lists rules, timezone data version, next instant, conditions and check time, misses, input and run links by access and version. Reads have no effects.
- `schedule_control` binds ID, expected_rev and command. Work supports pause, resume, cancel and revise. Wake allows only cancellation of Pending. Amend future rules only, retaining effective boundary and old triggers. Preserve frozen task requirements. Only Master's [administrative entry](../contracts/client-api.en.md) can decide misses.

## From clock to a single commit

1. Resolve calendar zone and explicit offset to UTC. Repeated local times are distinct by actual UTC. Record nonexistent local times as skipped. Distinguish rule revision from row revision. Use unique (schedule_id, rule_rev, due_utc). Deduplicate external events separately by source and event ID. Pause on timezone data mismatch. Never recompute historical occurrence identity.
2. Scan bounded due batches only. Evaluate conditions outside the transaction and record scope, version and expiry. NotMet awaits change. Unknown exposes a cause and uses bounded backoff. Neither grants authority. Stable observations leave business revisions, events, activity and notifications unchanged. Recheck conditions and observation versions before dispatch.
3. Recheck plan, conditions, task and unfinished predecessors before commit. Atomically insert the unique occurrence, advance the cursor, create a Ready run and write event and receipt. Unmet due triggers keep their position until deadline, then count as missed. A duplicate returns its existing result. A fired trigger proves enqueue only.

| Schedule transition | Evidence and effect |
|---|---|
| New → Armed, Armed → Armed or Ended | Armed requires a valid next instant. Advance with OccurrenceFired. Exhaustion yields Ended |
| Armed → Paused | Manual pause, invalid rule, expiry or overlap. The latter two record OccurrenceMissed with pending ID and choices |
| Paused → Armed or Ended | Explicitly resume manual pauses or supply a valid revision for invalid rules. Misses require Master to skip or catch up once by plan revision and missed ID. Record later expiries individually without automatic catch-up |
| Armed or Paused → Ended | Cancel future work and retain misses. In-flight cancellation is separate. Ended requires a new plan to reactivate |
| Pending → Fired or Cancelled | Due and cancel race by revision. WakeFired atomically creates a single TIMER input with origin. Mark overdue wakes as late. Neither terminal state reopens |

Catch-up records a unique disposition on the original occurrence. Create one run only after prior settlement, renewed target checks and [Scope](scope.en.md) clearance. Keep unresolved misses pending if guards fail, including on revision. TIMER reminds only within original scope and grants no new authority. External state inputs also retain their producer identity.

## Faults and acceptance

On restart resume from the due index and pending misses after checking original keys. On backup restore first rule out post-snapshot execution under [recovery rules](../system/recovery.en.md). Quiesce enqueue on shutdown. Rotate bounded backlog batches while reserving foreground and diagnostic service.

**Assertion.** Cut power after enqueue and before dispatch, redeliver and roll the clock back. Expect one linked run. Leave it unresolved and check that overlap pauses while unrelated plans run. After repair submit the same catch-up decision twice and expect one effective enqueue. Separately race Wake against cancellation and require either successful cancellation or one TIMER.

## Renewing attention independently of execution

[Work](conscious-work.en.md) supplies the next attention time and revision for open work. Scheduler uniquely delivers an internal due signal by item, revision and attention time to [targeted alignment](alignment.en.md) for material recovery only. Commit the signal and durable acceptance receipt together. Recheck the original key on lost contact. On startup rebuild the due index from current open work and coalesce missed signals for the same reminder. Revalidate stale signals for completed, rescheduled or withdrawn items. Do not await the latest full-history sweep.

Without a business Schedule, restoring material cannot create execution, send messages or promise a timed reminder. When a business plan also exists, honor its original occurrence identity. Missing required evidence blocks only the dependent execution at dispatch. Restoration never redispatches work.

## First occurrence and time boundaries

- Use verifiable UTC at commit as the activation boundary. The first recurring instant is the earliest valid instant at or after activation, including equality. Revision takes only instants strictly after the switch. Preserve old handling and missed evidence for instants due at or before the switch. Revision, timezone changes and catch-up cannot reset [Task counts](task.en.md). Different plans for the same authorized item and instant share one business opportunity.
- Work includes the due instant and excludes the deadline. Omitted deadline means no upper bound. Deadline must follow due time. Registering one-off Work after due but inside the interval enters normal scanning. At or past deadline record a miss immediately and pause for Master. Catch-up needs an explicit new validity interval without reusing expired permission. Wake follows separate late reminder rules.
- Clock rollback cannot rewind durable cursors. Evaluate each crossed interval on a forward jump. Suspend affected triggers at their original positions on unreliable time and resume bounded scanning after clock verification. Deduplicate repeated notifications and concurrent scans by schedule occurrence key. Recheck interval, condition, grant and corrections at [final release](action.en.md) after enqueue. Approval waits cannot extend deadlines. Close expired queued but undispatched executions on expiry and preserve the original enqueue event.

Authorized edits within one occurrence stay with the original execution and [artifact opportunity](task.en.md). Edits create no triggers. No fresh write is allowed at or beyond the deadline. Verify existing effects and undelivered scope under the execution rules.
