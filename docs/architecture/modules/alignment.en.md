# Alignment · Finding omissions and restoring long-term work

[Architecture](../README.en.md) · [中文](alignment.zh-CN.md) · [Segmented maintenance](maintenance.en.md) · [Work](conscious-work.en.md)

**A restoration can recover the initial request and still miss a later correction.** [Maintenance](maintenance.en.md) owns the review plan, progress and evidence without an additional resident agent. Retain bidirectional checks and rotating history scans from the [frozen version][freeze] and [old main][old]. Rust adds early restoration and scoped verification before resets.

## Three triggers, one review procedure

| Trigger | Scope and timing | Permitted result |
|---|---|---|
| Periodic | Record a due scan and coalesce missed periods offline. At idle freeze a generation over the full session through a fixed bound, including evicted originals, task records, existing work and relevant effective World facts | Submit correction proposals, record reviewed ranges and gaps. After reaching the end, restart from the beginning in a new generation and retain open gaps |
| Targeted | At the time set by [Work](conscious-work.en.md), [Scheduler](scheduler.en.md) signals for attention. Current input, related execution or a correction can also reactivate the item. Deduplicate by item, revision and trigger evidence | Recover current background for that item. Neither due time nor restoration authorizes execution. Rescan overdue unprocessed items on restart |
| Before reset | [Context](soft-reset.en.md) supplies the idle interval identity, residency revision, proposed exit ranges and event bound. Check all proposed material, linked open work and required evidence | Return verification for that scope only to Context. New input invalidates this reset. Retain independent segments already committed and still valid |

Claim only a bounded number of segments per slice. Foreground comes first, then imminent restoration ahead of general housekeeping. Account for waiting time and reserve a background share for periodic scans. Full history spans multiple idle intervals. Resets and targeted restoration need not wait for the generation to finish. Reuse only results matching sources, ranges, visibility, dependency revisions and verification policy.

## Closing the loop

```mermaid
flowchart TD
    S[Freeze scope] --> F[Check existing claims]
    S --> R[Enumerate originals independently]
    R --> D[Discover omissions]
    D --> V[Check later evidence]
    F --> V
    V --> G{Required gaps or conflicts?}
    G -->|Yes| H[Record gap and defer dependent decision]
    H -->|Evidence changes| S
    G -->|No| P[Submit differences to owners]
    P --> T{Scope still current?}
    T -->|No| S
    T -->|Yes| C[Publish scoped result]
```

1. **Forward.** Trace claims in work, commitments and summaries to original requests, acceptance, changes and release evidence in [Log](log.en.md). Check [Task](task.en.md) acceptance, actual effects, reporting and current [World](world.en.md) revisions. Distinguish original statements, observations and inference by source identity, text span and time.
2. **Reverse.** Page in order through independent MainLog, TaskLog and linked fact catalogs without depending on working memory references, search hits or recent change hints. Even with no items, look for missing non-task agreements and corrections without linked IDs. The model only proposes omissions.
3. **Subsequent evidence.** Check claims affecting current decisions from origin through the frozen bound, including unlinked later Master inputs. Carry sourced candidates and conflicts across segments. Never reactivate old requests before completing checks.
4. **Handoff.** Record claim checks, independent discovery, forward checks and domain dispositions separately. Rotate across paths, mark unreadable ranges and advance unrelated segments. A no-change review advances the cursor without refreshing activity. Submit minimal revisions to owners through [maintenance handoff](maintenance.en.md). Report discrepancies despite missing originals, revocation or conflicts, leaving dependent conclusions unresolved.

**Incremental checks and rescans.** Maintenance records direction, checked ranges, dependencies and gaps with segment receipts. Resume from valid receipts after restart. Targeted and reset checks reuse a valid contiguous boundary and read only new tail entries on the next pass. Revocation, invalid originals or corrections invalidate only affected coverage and dependent conclusions. Never cross a gap with a continuous boundary. Reuse other valid segments. Without evidence for a boundary, restart at the original source or session start if unknown.

Periodic independent discovery still rotates from the original catalog start each generation, deliberately revisiting old segments for omissions. Summaries, indexes and read progress cannot substitute for verification. For unregistered promises or counterevidence after fulfillment submit sourced proposals to [domain owners and Work](conscious-work.en.md). Never accept promises, rewrite terminal revisions or cause external effects directly.

Before publication, check read revisions and new business events in the same transaction. For a late relevant correction or input whose relevance cannot yet be ruled out, freeze the delta and recheck affected conclusions. Mask withdrawals immediately. Job progress events do not expand the scope. Offline restore permits reads and gap inspection only. After authority to run returns, reconcile jobs and handoff receipts before resuming.

**Reset handoff.** Return reviewed ranges, event bound, evidence revisions, directional coverage, gaps and relevant disposition receipts. Report scoped verification only when all required segments were reviewed, corrections necessary for continuity took effect or were rejected with evidence, and no outstanding conflict affects continuation. Coverage cannot guarantee model comprehension. [Context](context.en.md) decides ordinary exit, forced eviction and reset publication independently.

**Forced ranges.** Periodic checks follow even archived forced exits to currently authorized originals. Request [Summarize](maintenance.en.md) for omissions. Align review, checking later history, successful Restore and reset verification alone cannot clear the pending flag. After withdrawal stop pursuing the old identity and require new valid evidence for dependent judgments.

## Walkthrough · Follow up on a project after three months

- On 1/15 Master requests follow-up on 4/15. Work retains original references and open conditions. Even after multiple soft resets with only Minimal detail, the item remains addressable. 4/12 is the planned attention date in this example.
- At the attention signal, read the original agreement and independently enumerate subsequent history. Master moved the date to 4/20 in an unlinked exchange. An older Task success proves only preparation. A damaged correction page surfaces a gap and blocks acting on the old date. Unrelated answers remain available.
- After repair and restart, resume the missing page and check for further changes. Work confirms the revision on authorized evidence and reschedules attention. Separate execution plans require review by their owner. The old plan cannot continue dispatch on this basis. Restore hands background to [Summary](conscious-summary.en.md) for publication. Read [original excerpts](conscious-excerpt.en.md) as needed for Main. Duplicate signals cause no duplicate registration, sending or activity refresh.

[freeze]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/memory-and-prompts.md#L106-L136
[old]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/docs/memory-and-prompts.md#L94
