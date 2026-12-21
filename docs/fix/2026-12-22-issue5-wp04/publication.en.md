# #5 · WP04 publication text

[中文](publication.zh-CN.md) · [Record](record.en.md) · [Publication order and later drafts](../2026-12-21-issue5-wp03/issues.en.md)

**Unpublished.** Check final acceptance, merge and publication authority separately. Verify the merged SHA on main, reread and save the four live pages, check duplicates and concurrent edits. M denotes the full merged SHA for this batch and I the actual new Issue link. Expand relative links into GitHub permalinks with repository, merged SHA and path before publication. Hold until bound. Combine corresponding Chinese and English sections.

## New Issue · WP04 recover the original and receipt after an interrupted commit

Parent [#2][p] · Schedule [#5][i] · [v7][v7] · M · [Inventory](../../architecture/acceptance/decisions/WP04.en.md) · [Roles](../../architecture/acceptance/index.en.md) · [Ownership and follow-up](../../architecture/acceptance/routes.md)

Depends on the 04 portion of #5. Product NOT_TESTED. Create an independent Rust project and lockfile, pin the toolchain and add minimal CI with at least a clean build and correctness tests. Implement v7 domain decisions, application composition and storage ports. Keep prior implementation and data as historical references only. Leave old directories untouched. Exclude models, client and task scheduling.

- [ ] Coordinator records the feature owner and independent test executor. Prefer parallel assignments for settled designs. The implementer supplies real entries and minimal fault hooks. The test author first freezes expectations and counterexamples from the inventory, then writes runnable cases. Document actual assignments and any independence gap if a split is unavailable. Neither serves as independent reviewer for this round.
- [ ] Demonstrate a22, a20, a14 and b01 first with real files, SQLite/WAL, CAS and a single writer. Interrupt after commit before receipt delivery, reopen cold and fetch originals. Show the same receipt by key, refusal after revocation and subsequent progress. Record process kill and power cut separately.
- [ ] Complete A and D. Check preparation, commit failure, rollback, pointer and object corruption, command recovery, backup, locks, queues and shutdown. Bind stable input, session, call, Task, Execution, source, event and correlation identities, implementing only needed types and legal references. Preserve originals and links for call recovery. WP05 owns actual sending and reconciliation.
- [ ] Complete B. Separate MainLog, TaskLog and System with correlation queries. Page directly by ID, sequence, time and source without an index. Check withdrawal, versions, sync watermark, slow reads, gaps and explicit errors. Read-only diagnosis exposes health, first error, correlation and recovery without business mutations.
- [ ] In parallel C verifies separate normal and isolated fixture permissions, write failure, rotation and evidence visibility. Serialize same-disk pressure and lock loss last. The shared Helper supplies legal records, commands, clock, cuts and controlled protocol frames only. No direct business writes, substitute transitions or temporary executors.
- [ ] Include field mutations and FX-07–09 throughout. Reconcile statements, decisions, state edges and inputs in both directions. List unreachable evidence and gaps. Deliver versions, build, test and fault restart commands, CI, redacted index and first error. Preserve the damaged isolated copy, stop the affected writer and query the original key. Retest a new candidate after repair. Never resend while uncertain. WP05 may start after A/B interfaces, reopening, originals and pagination pass. Require C before WP05 acceptance. Full client and restoration belong to WP07 and T01-11 to the first real upgrade.

## Proposed #2 edits

Read I back. The seven WP04 bullets map in order to the introduction, demo and A, A identity, B streams, B direct reads, A/B recovery and diagnosis, and C Helper. Match append, reopening and correlation to demo and B, atomicity and CAS to A, pagination to B, faults to A/B/C and domain separation to introduction and C. Only after all transfer remove WP04 from the pending checklist, dependency table and details. Add this formal entry, check #4 against live state and retain actual #3 and #5 status.

- [ ] I — WP04 · Originals, transactions, direct reads and diagnosis. [Schedule and follow-up](../../architecture/acceptance/routes.md)

Update the opening provisional scope to “WP05–WP15 await staged finalization. See [roles and schedule](../../architecture/acceptance/index.en.md). Prefer independent test executors for settled designs.” Preserve historical context. Apply the following titles, dependencies and results to the index and table and state these boundaries at the start of each corresponding detail section. Keep unsplit clauses until actual children assume them.

- WP05 real calls and recovery. Integrate after WP04 A/B, require C at acceptance.
- WP06 standalone Runtime and Main text trials. Depends on WP04 and 05. Test correction, overflow and reminders early.
- WP07 local client, full restoration and M1. Depends on WP04 and 06. Integrate B01 and retest Main and recall.
- WP11 facts and base index. Depends on WP04 and 07. Add WP09 for devices. Deliver after WP10.
- WP12a working view and segmented maintenance. Depends on WP07, 08 and 11, plus WP10 for timers. WP12b alignment and soft reset. Depends on WP12a and 10. Add WP09 and extended B01 for M4 acceptance. Keep WP12 details as a shared pending checklist. WP13 depends on WP09, 10 and 12b.

## Proposed prefix for #5

WP04 design at M is assigned to I. [Implementation and roles](../../architecture/acceptance/index.en.md) · [Family schedule](../../architecture/acceptance/routes.md) · [Decisions](../../architecture/acceptance/decisions/WP04.en.md). Product NOT_TESTED. Later phases and cross-repository changes await staged finalization. Retain all ten original acceptance items and keep this Issue open.

## Later publication

Reuse the first assignment item and the final mapping and evidence requirements in each Issue. Supply its dependencies, version, entries, demo, counterexamples, recovery, follow-ups and links. Start WP05–07 from the [reviewed drafts](../2026-12-21-issue5-wp03/issues.en.md). Read back child, #2 and #5 serially and record versions and links. On failure check existing Issues first. Undo only reversible changes from this batch without overwriting concurrent edits.

Hold both texts below for WP07. Attach its merged version, Core #5, actual WP07 link, [interfaces](../../architecture/contracts/client-api.en.md), [observation](../../architecture/contracts/fixture.en.md) and shared measurement paragraph to each. Read back both pages then and preserve historical evidence links.

### B01 · M1 Rust

**[benchmark #10 · B01][b1]** becomes the minimal M1 Rust process bridge. Use this repository's WP02 v7 and WP07 interfaces. Remove old R02, Node-first and legacy milestone prerequisites. The benchmark owner maintains independent launch adapters, isolation, workload and archival while preserving historical readers. The host verifies empty domains, ports, credentials and subprocesses, managing startup, readiness, faults, stop, restart and archival. Authorized operators handle approval, diagnostics and configuration. The runner only submits through normal inputs, receives published replies and follows logs with separate read-only rights. Grade independently. Check disconnect, missing pages, revocation, timeout watermark, denied privilege escalation, unchanged activity and isolation of answers and future events. Avoid private TS objects and direct writes. Extend evidence for tasks at M2, occurrences at M3 and semantics at M4.

### B02 · WP13–15

**[benchmark #11 · B02][b2]** moves to WP13 freeze, WP14 comparison and WP15 use decisions. Replace R11a/R11b and preserve tracks, repetitions, variability, tolerance, critical failures and counterexamples. At M4 toggle only semantic memory on the same Rust revision. Hold Work, Task, commitments, permissions, tools, direct reads, model, budgets, window and input order fixed. Test soft reset and segment strategy separately as single factors. At WP14 separate any frozen Node comparison by common capability, report differing tools as end-to-end comparisons, and distinguish live web and fixed materials. Verify actual eviction and recall of two source groups in the base track. Long semantic tracks also require at least two real maintenance, eviction and subsequent use cycles. Keep candidate scores separate.

### Shared measurement

Freeze source and build, requested service and model settings, workload tracks, window, reasoning/output budgets, rights, order, warmup, repeats, retries, tolerances, critical failures, observation profile, execution and grading identities and cutoff, recording served identity and version at runtime or UNKNOWN when missing. From M1 use [measurement](../../architecture/contracts/measurement.en.md) per input across ingestion, foreground, task, maintenance, executor and judge. Record calls, tool rounds, prefix, native cache, retries, first byte, first visible output, tail latency, local and service waits, CPU, RSS, WAL/CAS growth and backlog. Set no targets without a baseline. Report separate denominators for planned, executed, observable, valid evidence, judgeable and passed items plus common judgeable differences. Separate product, adapter, infrastructure, evidence and grading failures. Missing fields remain unknown. Display and metering gaps cannot change business outcomes. Archive reruns and regrades separately. Accept only stable versioned LongMemEval evidence with cutoff, routing reliability, quality, capacity and measurement problems individually. Refer changed assumptions to WP02. Do not wait for the batch or touch in-flight requests.

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/2
[b1]: https://github.com/ExplodeCode6324/secretary-benchmark/issues/10
[b2]: https://github.com/ExplodeCode6324/secretary-benchmark/issues/11
[v7]: https://github.com/ExplodeCode6324/secretary-rust-core/tree/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture
