# #5 · WP04 publication text

[中文](publication.zh-CN.md) · [Record](record.en.md) · [Historical plan with superseded cross-repository steps](../2026-12-21-issue5-wp03/issues.en.md)

**Unpublished.** Check final acceptance, merge and publication authority separately. Verify the merged SHA on main, reread and save #2, #5 and the corresponding live Core issues, check duplicates and concurrent edits. M denotes the full merged SHA for this batch and I the actual new Issue link. Expand relative links into GitHub permalinks with repository, merged SHA and path before publication. Hold until bound. Combine corresponding Chinese and English sections.

## New Issue · WP04 recover the original and receipt after an interrupted commit

Parent [#2][p] · Schedule [#5][i] · [v7][v7] · M · [Inventory](../../architecture/acceptance/decisions/WP04.en.md) · [Roles](../../architecture/acceptance/index.en.md) · [Ownership and follow-up](../../architecture/acceptance/routes.md)

Depends on the 04 portion of #5. Product NOT_TESTED. Create an independent Rust project and lockfile, pin the toolchain and add minimal CI with at least a clean build and correctness tests. Implement v7 domain decisions, application composition and storage ports. Keep prior implementation and data as historical references only. Leave old directories untouched. Exclude models, client and task scheduling.

- [ ] Coordinator records the feature owner and independent test executor. Prefer parallel assignments for settled designs. The implementer supplies real entries and minimal fault hooks. The test author first freezes expectations and counterexamples from the inventory, then writes runnable cases. Document actual assignments and any independence gap if a split is unavailable. Neither serves as independent reviewer for this round.
- [ ] Demonstrate a22, a20, a14 and b01 first with real files, SQLite/WAL, CAS and a single writer. Interrupt after commit before receipt delivery, reopen cold and fetch originals. Show the same receipt by key, refusal after revocation and subsequent progress. Record process kill and power cut separately.
- [ ] Complete A and D. Check preparation, commit failure, rollback, pointer and object corruption, command recovery, backup, locks, queues and shutdown. Bind stable input, session, call, Task, Execution, source, event and correlation identities, implementing only needed types and legal references. Preserve originals and links for call recovery. WP05 owns actual sending and reconciliation.
- [ ] Complete B. Separate MainLog, TaskLog and System with correlation queries. Page directly by ID, sequence, time and source without an index. Check withdrawal, versions, sync watermark, slow reads, gaps and explicit errors. Read-only diagnosis exposes health, first error, correlation and recovery without business mutations.
- [ ] In parallel C verifies separate normal and isolated fixture permissions, write failure, rotation and evidence visibility. Serialize same-disk pressure and lock loss last. The shared Helper supplies legal records, commands, clock, cuts and controlled protocol frames only. No direct business writes, substitute transitions or temporary executors.
- [ ] Map [condition pairs](../../architecture/acceptance/decisions/WP04-conditions.en.md) to actual atomic conditions and decisions, recording true, false, short circuits, independent flips, gaps and constraints. Follow [system paths](../../architecture/acceptance/system-tests.en.md) starting with reopen and then the other eight fault combinations. Report overall results, forbidden effects, unrelated progress and recovery separately. Neither layer can offset gaps in the other.
- [ ] Include field mutations and FX-07–09 throughout. Reconcile statements, decisions, state edges and inputs in both directions. List unreachable evidence and gaps. Deliver versions, build, test and fault restart commands, CI, redacted index and first error. Preserve the damaged isolated copy, stop the affected writer and query the original key. Retest a new candidate after repair. Never resend while uncertain. WP05 may start after A/B interfaces, reopening, originals and pagination pass. Require C before WP05 acceptance. Full client and restoration belong to WP07 and T01-11 to the first real upgrade.

## Proposed #2 edits

Read I back. The seven WP04 bullets map in order to the introduction, demo and A, A identity, B streams, B direct reads, A/B recovery and diagnosis, and C Helper. Match append, reopening and correlation to demo and B, atomicity and CAS to A, pagination to B, faults to A/B/C and domain separation to introduction and C. Only after all transfer remove WP04 from the pending checklist, dependency table and details. Add this formal entry, check #4 against live state and retain actual #3 and #5 status.

- [ ] I — WP04 · Originals, transactions, direct reads and diagnosis. [Schedule and follow-up](../../architecture/acceptance/routes.md)

Update the opening provisional scope to “WP05–WP15 await staged finalization. See [roles and schedule](../../architecture/acceptance/index.en.md). Prefer independent test executors for settled designs.” Preserve historical context. Apply the following titles, dependencies and results to the index and table and state these boundaries at the start of each corresponding detail section. Keep unsplit clauses until actual children assume them.

- WP05 real calls and recovery. Integrate after WP04 A/B, require C at acceptance.
- WP06 standalone Runtime and Main text trials. Depends on WP04 and 05. Test correction, overflow and reminders early.
- WP07 local client, full restoration and M1. Depends on WP04 and 06. Integrate B01 and retest Main and recall.
- WP11 facts and base index. Depends on WP04 and 07. Add WP09 for devices. Deliver after WP10.
- WP12a working view and segmented maintenance. Depends on WP07, 08 and 11, plus WP10 for timers. WP12b alignment and soft reset. Depends on WP12a and 10. Add WP09 and extended B01 for M4 acceptance. Keep WP12 details as a shared pending checklist. Append to the Log baseline and full-memory comparison clause that quantitative memory evaluation requires full new B01 acceptance, semantic evidence capability, a frozen candidate and current authorization. Until then check functionality only. WP13 depends on WP09, 10 and 12b.

## Proposed prefix for #5

WP04 design at M is assigned to I. [Implementation and roles](../../architecture/acceptance/index.en.md) · [Family schedule](../../architecture/acceptance/routes.md) · [Decisions](../../architecture/acceptance/decisions/WP04.en.md). Product NOT_TESTED. Later phases and cross-repository changes await staged finalization. Replace the cross-project clause of the ten acceptance items below, retain the others and keep this Issue open.

## Later publication

Reuse the first assignment item and the final mapping and evidence requirements in each Issue. Supply its dependencies, version, entries, demo, counterexamples, recovery, follow-ups and links. For the Core part of WP05–07 start from the [reviewed drafts](../2026-12-21-issue5-wp03/issues.en.md). Discard the old publication steps for editing the prior benchmark project. Read back child, #2 and #5 serially and record versions and links. On failure check existing Issues first. Undo only reversible changes from this batch without overwriting concurrent edits.

## Replacement cross-project text

Publish only authorized Core changes in this batch. Leave old benchmark #10 and #11 unchanged. Replace the WP07 integration item, WP14 dependency row and old-repository execution item in the WP14 details of #2 with the following.

- WP07 provides a local protocol candidate. Independent B01 integrates a live process, reconstructing state and published answers only by submitting questions and reading authorized fixture logs. A separate host handles lifecycle and archival. Minimal connectivity supports M1 integration.
- WP14 depends on WP13 freeze and full B01 acceptance in the new repository. B02 there owns formal comparison. Core analyzes cleared differences and usage risks.

In #5 replace the minimal interface assignment, the two-draft synchronization clause in acceptance item 6 and both instructions to revise the old repository with the following. Keep other responsibilities in that item. Apply the quantitative prerequisites to M4 and WP14 as well.

> Core owns interfaces and system acceptance. The new benchmark repository independently opens, reviews, publishes and closes B01 infrastructure and B02 evaluation issues. #2 may track cleared status and dependencies. Base cross-project acceptance on verified issues in the new repository and interface deliveries in both repositories. No quantitative memory evaluation until full acceptance of the new infrastructure. Same-revision memory ablation and formal comparison also require relevant evidence capability and authorization.

[Black-box integration](../../architecture/acceptance/black-box.en.md) defines dependency order. The new repository uses proposals/issues.en.md and the Chinese draft in its own publication process. Do not treat proposal keys as GitHub numbers. Add only cleared references after publication and readback. With drafts only, leave that item in #5 unchecked. Use only stable, versioned, cutoff-bound existing LongMemEval evidence by reliability, quality, capacity or measurement scope. Refer changed assumptions to WP02 and leave outstanding requests untouched.

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/2
[v7]: https://github.com/ExplodeCode6324/secretary-rust-core/tree/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture
