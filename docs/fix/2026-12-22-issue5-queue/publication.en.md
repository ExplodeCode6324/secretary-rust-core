# #5 · WP06–15 implementation issues and tracker drafts

[中文](publication.zh-CN.md) · [Record](record.en.md) · [PR #15](https://github.com/ExplodeCode6324/secretary-rust-core/pull/15)

**Unpublished.** After Master signs off and authorizes merge and publication, publish eleven Core issues in one sequence from top to bottom. Do not reserve numbers, assign, claim or start implementation. Keep [WP04 #12][12], [WP05 #14][14], [B01][b1] and [B02][b2]. This draft replaces the tracking steps in the [WP06 draft](../2026-12-22-issue5-wp06/publication.en.md) and keeps its new issue body.

## Titles, dependencies and sources

Use the Chinese table's first column as the actual title with literal brackets. English titles below identify the corresponding rows. Use both languages as separate sections. Start each with the second column, linking dependencies to actual issues. The third column links the exact body source in that language. For WP06 take only the old draft's “New issue” section including acceptance boxes, stopping before the tracker steps. For the other ten append the shared body below and the complete linked issue inventory verbatim, dropping its duplicate top heading. Keep links to annexes, raw evidence and command templates. Use the same M in both languages.

| Title | Required dependencies, priority and integration | Body source |
|---|---|---|
| [WP06] Independent Runtime and three Main text trials | [WP04 #12][12], [WP05 #14][14] | [New issue](../2026-12-22-issue5-wp06/publication.en.md) |
| [WP07] Local clients, full restore and M1 | WP04, WP06. Supply [B01][b1] with the interface first. M1 requires minimal connectivity | [WP07](../../architecture/acceptance/decisions/WP07.en.md) |
| [WP08] Scope, Task, Execution and immediate native tasks | WP06, WP07. Use the native Adapter without waiting for Scheduler | [WP08](../../architecture/acceptance/decisions/WP08.en.md) |
| [WP09] External Executor Adapter and live delegation (M2) | WP08. Integrate a real external Agent and extend [B01][b1] task observation | [WP09](../../architecture/acceptance/decisions/WP09.en.md) |
| [WP10] Scheduler, durable wakeups and scheduling across restart (M3) | WP08 task entry and WP06 Main. Deliver after WP09 without external protocol dependency. Extend [B01][b1] trigger observation | [WP10](../../architecture/acceptance/decisions/WP10.en.md) |
| [WP11] World facts, entities and basic indexing | WP04, WP07. Add WP09 for devices. Deliver after WP10 | [WP11](../../architecture/acceptance/decisions/WP11.en.md) |
| [WP12a] Working view, segmented maintenance and segment repair | WP07, WP08, WP11. Add WP10 for timers | [WP12a](../../architecture/acceptance/decisions/WP12a.en.md) |
| [WP12b] Bidirectional alignment, idle soft reset, catch-up and M4 | WP12a, WP10. M4 also needs WP09 and [B01][b1] task, trigger and semantic extensions. Same-revision ablation requires [B02][b2] prerequisites | [WP12b](../../architecture/acceptance/decisions/WP12b.en.md) |
| [WP13] System reliability, sustained operation and resources | WP09, WP10, WP12b. Deliver a reproducible frozen candidate | [WP13](../../architecture/acceptance/decisions/WP13.en.md) |
| [WP14] Independent benchmark comparison and difference analysis | WP13 freeze and full [B01][b1] acceptance. [B02][b2] runs authorized formal comparisons. Core analyzes results | [WP14](../../architecture/acceptance/decisions/WP14.en.md) |
| [WP15] New domain activation and use acceptance | WP13 and WP14 results and uses confirmed by Master. Deployment and takeover require separate authorization | [WP15](../../architecture/acceptance/decisions/WP15.en.md) |

## WP07–15 shared body

[Tracker #2][2] · [Architecture #4][4] · [Plan #5][5] · M · [Order and roles](../../architecture/acceptance/index.en.md) · [Family assignments](../../architecture/acceptance/routes.md) · [Rules and faults](../../architecture/acceptance/trace.en.md) · [Test authoring](../../architecture/acceptance/decisions/Series.en.md) · [System paths](../../architecture/acceptance/system-tests.en.md) · [Measurement](../../architecture/contracts/measurement.en.md)

**Product NOT_TESTED.** Deliver the smallest runnable slice first. Review each stage separately and sign off only connected scope.

- [ ] Record the implementer and test executor at kickoff. With the design settled, the coordinator should first assign a separate execution agent to write tests, freeze expectations and define counterexamples. Record any exception, actual assignments and gaps. Neither serves as independent reviewer.
- [ ] Check this inventory, applicable 04+ and [first real upgrade](../../architecture/acceptance/decisions/Upgrade.en.md). Use production entries and actual types with small legal fixtures where needed. Map each source statement to decisions, atomic true and false outcomes, short circuits, independent flips, boundaries and evidence for unreachable cases. Add tests for new branches.
- [ ] Separately run whole-system normal, injected fault, protection, unrelated work, restart and recovery paths on the same candidate. Verify forbidden effects, original-key results, visible output and actual progress after recovery. Isolate and check unknown effects before any further action. Never blindly resend. Preserve the first failure and rerun affected paths after repair.
- [ ] Submit candidate SHA, settings, commands, test names, separate condition and system results, gaps and evidence references. Attempted cases without evidence remain UNKNOWN. Follow the [review workflow](../../../workflows/review.md). Use the [black-box contract](../../architecture/acceptance/black-box.en.md) across repositories. The runner only submits questions and reads state and published output from authorized fixture logs. Quantify memory only after full infrastructure acceptance, target coverage, frozen conditions and authorization. Keep private originals private.

## Publication, tracker drafts and recovery

1. The independent reviewer verifies PR head, merge result, applicable CI and authorization under the workflow. M is the verified full merge SHA on main. Resolve all relative paths from the original source directory and prefix the repository path with `https://github.com/ExplodeCode6324/secretary-rust-core/blob/M/`, preserving fragments. Link M itself to the merge commit. Expand reference links. Keep pinned historical URLs and external repository URLs. Check languages, length, links and placeholders. Fix any excess or ambiguity first. Save [#2][2] and [#5][5] bodies, states, update times and checkboxes. Check all states for duplicates.
2. Read each creation back for repository, actual number, URL, both language sections, dependencies, scope, acceptance, recovery, no assignment and unchecked status. Then update #2. Use “- [ ] actual link — WP code · short title · issue inventory at M”. Append in order to the formal section and link the dependency row to the new issue. Remove only fully transferred backlog entries and details. Keep shared WP12a and WP12b details until both are verified, marking any transferred portion. Reflect actual progress and preserve unsplit work, external links and existing states.
3. Read #2 back before updating “Current delivery” in #5. Interim text reads “PR #15 merged at M. WP06 through the current issue published (actual links to each), remainder pending. This issue stays open. Product NOT_TESTED.” Keep #11 and #13 history and existing issue links. Read back before continuing. Check versions before every write. On concurrency, timeout or unknown status, read back and compare first. Preserve others’ edits. Resume at the first missing step without duplicating issues or reverting entire pages.
4. After all readbacks, leave #2 with actual links, summaries and individual completion boxes for all existing and new issues, including independent tracking of [B01][b1] and [B02][b2]. Link the schedule in the #5 summary. Preserve existing states individually. All new issues remain unfinished. Before removing transferred tables and splitting instructions, verify every requirement survives in its child issue, #5 or the pinned design.
5. Replace interim text in #5 with “PR #15 merged at M. All eleven WP06–15 issues published (actual links to each). [Schedule](../../architecture/acceptance/index.en.md), [families](../../architecture/acceptance/routes.md), [trace](../../architecture/acceptance/trace.en.md), [conditions](../../architecture/acceptance/decisions/WP04-conditions.en.md), [system paths](../../architecture/acceptance/system-tests.en.md), [integration](../../architecture/acceptance/black-box.en.md) and [measurement](../../architecture/contracts/measurement.en.md) pinned at M. Product NOT_TESTED. This issue stays open.” Replace transferred duplicate specifications with pinned references. Keep goals, sources, criteria, LongMemEval follow-up, delivery history and open items. Attach evidence to each of the ten [record](record.en.md) criteria. Update individual checks only upon authorized acceptance. Finally verify #2, #5, each child and B01/B02 dependencies. Keep readbacks and differences. Closing #5, claiming later work and changing independent repository states require separate authorization.

[2]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/2
[4]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[5]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[12]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/12
[14]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/14
[b1]: https://github.com/ExplodeCode6324/secretary-rust-benchmark/issues/1
[b2]: https://github.com/ExplodeCode6324/secretary-rust-benchmark/issues/2
