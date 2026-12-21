# World · Entities, relationships and durable facts

[Architecture](../README.en.md) · [中文](world.zh-CN.md) · [Decision D08](../decisions/architecture-decisions.en.md)

World owns proposals, acceptance decisions and fact revisions. It answers both “What did the system know then?” and “What do we now believe applied then?” [Log](log.en.md) records that a statement occurred. [Work](conscious-work.en.md) owns commitments and [Execution](execution.en.md) owns outcomes. Restating any of these cannot establish an accepted fact.

## Entities and relationships

World assigns a stable identity to each entity. Names, aliases, contact addresses, affiliations and declared capabilities are assertions with sources and validity. Relationships reference both identities. A traversal can span multiple queries on one snapshot with visibility checked at each hop.

| Records | Questions answered | Checks still required before action |
|---|---|---|
| People, organizations, places and projects | Whom a title identifies, their affiliation, project and workplace | Namesakes, transfers, moves and whether they are still the intended contact |
| Available assets, registered devices and installed agent instances | Owner, user, host, registered purpose and capabilities | Current holds, device identity, reachability and [live capabilities](executor.en.md) |
| Accounts, keys and verification methods held directly or for Master | Distinguish owner, custodian, authorized operator, login device and verification requirements | Permission to use, current signed-in identity, credential validity and any required human verification |

Register keys by restricted reference. Authorized queries can establish existence, purpose, custody and invalidation. A trusted credential facility or device holds secret values, verification codes and session tokens. Never forward them through World tools, model context, working memory, task materials, logs or diagnostics. When human verification is required, [Execution](execution.en.md) waits while Master completes it on the trusted device. The executor checks only the outcome. Missing, invalid or unverifiable references after restore suspend dependent operations until rebinding and verification.

**Headless startup.** Select the credential backend and unattended capabilities at deployment. On noninteractive cold start and after restore, verify that each required reference resolves and the facility is available and unlocked. On failure pause only dependent calls and outbound actions. Keep authorized local history and diagnostics readable. Report only disclosable reasons and recovery paths. On recovery recheck the reference, current grants, signed-in identity and target before continuing. Reconcile uncertain effects via the original [Action](action.en.md). Unlocking cannot trigger resends. No global unlock state is needed.

## How World changes a registration

```mermaid
stateDiagram-v2
    [*] --> Pending: review required
    [*] --> Applied: automatic admission
    Pending --> Rejected: denied
    Pending --> Applied: verified decision
    Rejected --> [*]
    Applied --> [*]
```

The states belong to one proposal. World applies registration, edits and retirement through the admission rules below. An entity and its assertions can be created in one batch. Renaming preserves identity. Rebinding an account requires the prior link and new evidence. Master confirms retirement. Current lookups then exclude that entity and dependent routes while authorized historical review remains available. Reinstatement requires a new decision and relationship checks. Never merge on name alone, reuse retired IDs for another subject or reassign old tasks to a new identity.

## Identity and time

```rust
struct FactVersion {
    id: FactId, rev: Revision, key: ScopedKey, value: Assertion,
    valid: Interval, recorded: EventSeq, basis: Vec<SourceRef>, decision: DecisionId,
}
enum Decision {
    Accept(FactVersion),
    Correct { prior: FactRef, replacement: FactVersion },
    Retract { prior: FactRef, reason: Reason },
}
enum Admission { Master(DecisionRef), Policy(PolicyRev, EvidenceSet) }
```

`ScopedKey` binds subject, predicate, scope and exclusivity. Validity intervals include the start and exclude the end, which may be unbounded. Transaction events order recordings. First resolve decisions known through a committed `as_of` bound, then select intervals covering `valid_at`. Defaults are the current committed snapshot and query time, pinned across pages. Neither axis overrides current access or withdrawals.

Suppose Master confirms address A from January at event 40 and corrects it at event 90 to B from January. For February return A as of event 60 and B as of event 90. For an actual move in March instead, end A's validity at March and accept B in one batch. February still returns A.

## Proposals and admission

[Main](main.en.md) offers `world_propose` with `accept / correct / retract / compensate`, source spans, candidate content and valid time. Existing targets also require a target or batch reference and `expected_rev`. Referencing a pending `proposal_id` only adds evidence or requests review. It cannot approve itself. [Maintenance](maintenance.en.md) submits candidates through the same domain validator. Core distinguishes Master, environment or timer input, model inference, tool observation and executor report in [Log](log.en.md). Keep original and quoting authors separately. The model never sets source roles.

| World command | Preconditions, successor and refusal |
|---|---|
| Submit candidate | After validating structure, references and access, return Applied when admitted or Pending with the missing decision. Invalid citations yield MissingEvidence without fact mutation. Verify originals within [runtime](agent-runtime.en.md) limits. Never invent proof |
| Review Pending | Master accepts or rejects exact content and revision via [administration](../contracts/client-api.en.md). Recheck version, rights, sources and policy. Conflict requires renewed review. Applied and Rejected are read-only. Amendments need a linked proposal |
| Accept | Allocate ID on first admission. After changes no exclusive key may have overlapping current values. Reinstatement after retraction needs a new decision |
| Correct / Retract | Append a successor or retraction against a current version. Preserve originals and old validity intervals. A stale revision returns Conflict. Retraction leaves no current assertion |
| Compensate | Check the whole batch, successors and dependent versions. Master may compensate any conflict-free batch. Main needs fresh Master text from the same session and may compensate only that session's automatic admissions. Append inverse decisions and preserve history. Escalate conflicts to Master |

A strict tool approval permits submission only. World decides admission independently. Automatic admission requires an ordinary conflict-free fact allowed by [versioned policy](settings.en.md) with verbatim Master support. Inferences, ambiguities, observations or executor reports alone remain pending. Register or change an external executor for an exact task class only on an explicit Master decision naming both. Revalidate registration on each [routing decision](executor.en.md). Historical snapshots grant no dispatch rights. Registration cannot switch approval mode.

Each batch atomically commits complete decision content, sources, decider, proposal disposition, current rows, `world.changed` and receipt in one [UnitOfWork](../system/persistence.en.md). Pending submissions and rejections also emit proposal events and receipts. Resolve lost acknowledgements by original command key. Rebuild current rows offline from ordered committed decisions without asking a model to decide again.

## Queries and invalidation

`world_search` reads by ID or query with the two time axes and a cursor. Return assertion, ID, revision, validity, decision, source references, continuation and coverage gaps. Proposals appear only in explicitly labeled proposal queries. [Index](index.en.md) failure preserves direct ID or structured key lookups. Unsupported-at-runtime semantic requests return Unavailable. An empty list cannot stand in for failure.

Check current source visibility on reads, tool result replay, suggestion adoption and actual dispatch. Withdrawal immediately masks related text and derivatives and suspends dependent use including routing. Enforce this even with World offline. Keep restricted identity and issue a new decision after receiving legitimate support. During faults use verifiable versions only, otherwise omit and show a gap. Verify the decision chain and current projection on recovery.

**Acceptance.** Restart after committing a correction while the index and working memory still hold the previous value. Direct lookup returns the correction. An old page cannot supply current truth. Withdrawing the new support cannot revive the old value. Supply evidence, rebuild and verify historical and current results independently against time and access.

## From an alias to an executor · WeChat message to “Academician Chen”

This design walkthrough assumes Master supplied the message body.

1. Main calls `world_search` for “Academician Chen” and follows the alias to a person and a unique valid WeChat destination. For multiple matches, incomplete pagination or insufficient identity evidence, complete the lookup or ask Master. Search ranking and the visible window title cannot establish identity.
2. Independently resolve the permitted sending account, a registered device that can operate it, the Secretary device agent and other registered instances there. Use `task_query` to [verify live inventory and capabilities](executor.en.md) on that device. If the device agent can report status but lacks Computer Use, list probe results and gaps for other instances on the same device.
3. If another instance has Computer Use, can identify the conversation under the right account and can obtain the required receipt, check its eligibility under the routing order. Wait for Master when a new routing decision is necessary. Explain any missing route. Schedule execution only after [Task](task.en.md) accepts an explicit delegation. Main never operates WeChat itself.
4. Validate destination and credentials under [Scope](scope.en.md) and [Action](action.en.md). Distinguish delegated, sent, delivered and read in the report. Send evidence alone supports only sent status. Submit newly observed aliases for review without editing the contact directly.
