# WP04 · Plan review and implementation record

[中文](record.zh-CN.md) · [#12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12) · [Plan](plan.en.md) · [First cases](cases.en.md)

ExplodeCode6324/secretary-rust-core, `codex/issue12-wp04` → `main`, base `42c46173ceddddb5a496101472add7c4731b9b63`.

## 2026-12-23 · Master approved implementation

Master approved both proposals in reviewed version `9b09443` and specified that killing the process suffices for fault-cut acceptance. The plan and cases retain their reviewed wording. The following decisions govern this round.

- The demonstration revokes and restores read access through a minimal in-process management entry. Under N1 and N2, persist grants in the same domain SQLite database, include them in its backup and advance grant revisions independently. Establish grants on each copy through production entries.
- The host witnesses each cut, kills the process, then checks the original key after a cold open. The later a22 matrix uses four probes at each of three cuts. This supersedes the physical power-loss requirements in F1, D6 and N6. Evaluate the second checkbox in #12 using process-kill evidence. Actual power loss remains untested and no power recovery claim follows.
- WP05 still requires A/B interfaces, full process-level `reopen`, originals and paging to pass before starting. C must pass before WP05 acceptance.

Codex coordinates and accepts the work. Separate subagents handle project setup, toolchain and minimal CI, and the Rust demonstration path. Claude Code writes the tests independently. Notify Master for review as soon as D0–D5 pass minimum acceptance. The demonstration is in progress and awaits acceptance.

## Assignments and delivery

Codex claimed #12 and coordinates and accepts packages. The temporary handoff was read and cleared as instructed. The planning subagent added cut witnesses and current access checks. Claude Code wrote the cases independently. After feedback it moved the process demonstration forward, distinguishing actual power loss, witnesses at three cuts, authorization assertions and WP05 prerequisites. The first demonstration traces one copy from forced exit through readback of the next write.

## Checks before review

- Used `git rev-parse HEAD main origin/main 45470b6 c6eac53 cb6b88d` to check the base, [inventory](../../architecture/acceptance/decisions/WP04.en.md), v7 and schedule. The command `git diff --name-only 45470b6 HEAD -- 'docs/architecture/acceptance/decisions/WP04*'` returned no changes. Ran `git diff 45470b6 HEAD -U0 -- docs/architecture/acceptance/system-tests.*` and confirmed only line 5 about later stages changed in both languages.
- Read six CSV files with `python3`. A–D cover 119 groups and 1,235 rows. Fields cover 144 positions and 1,228 rows. The first nine columns produced 2,463 distinct names. Both ends of all 567 rows for 482 pairing targets resolve. Section 6 of both case documents covers all groups and all 16 explicit test names match. Each of three a22 cuts has four probes.
- Compared all seven requirements and the test handoff in #12 against the documents, including reopen and eight other [system paths](../../architecture/acceptance/system-tests.en.md). Checked assignments, cuts, permissions and delivery gates across languages. Local links, heading levels and code identifiers passed checks with `python3`. Staged documents passed `git diff --cached --check`.

No Rust, CI, fault trials or model runs took place during plan submission. Availability of power-cut equipment was unverified at the time. No PR or merge authorization yet.

## Initial plan review · CHANGES_REQUIRED

Local agy reviewed the bilingual plans, cases, records and index at `97d6a893704cdfbb9eeb4ec89021140075d38956` against #12, architecture contracts, inventories and CSV samples. It relied on the submission checks for Git versions and full-table deduplication. The first headless invocation lacked command permission and returned no report. The first error was retained. A fresh independent read-only session saved its preliminary judgment before assessing the previously isolated Claude Code advice item by item.

Both preliminary and combined judgments required changes. End the demonstration at D0–D5, using development observations for FX-07–09 and leaving formal logs to C. Verify full process-level `reopen` separately. Source withdrawal depends on B. Implement original-key precedence from the start and prove revision ordering on withdrawal with a revision. Hit `before_commit` after transaction writes and before issuing `COMMIT` to exercise rollback.

| Advice | agy disposition and assigned revisions |
|---|---|
| F1 Partly accepted | Line 172 specifies three power cuts in [Chinese](../../architecture/acceptance/decisions/WP04-A.zh-CN.md) and “three crash points” in [English](../../architecture/acceptance/decisions/WP04-A.en.md). Keep all 3 × 4 power cases, starting after commit before receipt. If equipment is unavailable, the proposal for Master's confirmation leaves power untested separately and permits WP05 to start once A/B interfaces, full process reopen, originals and paging pass. |
| F2 Accepted | The [field contract](../../architecture/contracts/fields-store.en.md) omits a grant change entry at lines 42–46 and defines Grant fields at line 54. The demonstration proposes a minimal in-process management entry on an independent grant source. Only authorized principals may revoke and restore access. Only grant revisions advance, leaving business heads unchanged. Recheck existing and fresh handles on every call and authenticate anew on cold open. Awaiting Master's confirmation. |
| F3 Accepted | Initial case lines 59–61 risk counting changes to grants in Σ comparisons. D1 step 7 compares against the state after revocation before lookup, step 9 against the state after restoration in step 8. |
| F4 Partly accepted | Keep the product receipt requirement and specify measured command receipts and evidence at plan line 5. |
| F5 Accepted | The test author and read-only adviser both use Claude Code in separate sessions. Advice has no approval or veto power. Local agy alone provides the independent primary review. |

## Incremental plan review · PASS_PENDING_CI

Local agy reviewed the six bilingual document changes at `9b094435ce51e61fa421d7e928bf12ccfc7a02fd` since initial review and the affected conclusions against the index, review workflow, WP04 inventories and contracts. Claude Code first advised in a separate read-only session. After saving its independent judgment, agy evaluated each point and confirmed closure of all blockers and F1–F5. The revisions distinguish inapplicable items from deferred checks with owners. Submission checks covered 90 references, 16 explicit test names, 567 pairing rows, 9 system paths, bilingual consistency and whitespace. The English opening uses “command receipts” without the Chinese qualifier “measured”. Acceptance is unchanged.

| Advice | agy disposition and implementation boundaries |
|---|---|
| N1 Accepted | Matches the independent finding. Proposal one isolates grants by `domain_id` in a dedicated table in the same domain SQLite database, included in online backups. Keep grants outside observation log directories and leave business heads unchanged. Ordinary cold opens retain revocations, restore epoch and takeover identity. `Grant.revision` must never regress. Before a restored copy takes over, isolate the old instance and reconcile access changes since the snapshot. On takeover retain the domain, increment `restore_epoch`, allocate a new `takeover_id` and invalidate old cursors and run permits. |
| N2 Partly accepted | D0 cannot establish grants on separate copies. For each D1, D2, D4 and b10 copy, establish and witness initial p and g grants through production domain opening or authorization. Missing entries block the case. No Helper table edits. |
| N3 Partly accepted | D1 step 5 reached the final page. Step 8 rereads s at offset 0 without a cursor. Leave grant revision and cursor mismatches to b08–b10. |
| N4 Rejected | Continuation and delivery require current access. Keep per-call checks on existing and fresh handles to prevent stale grant reuse. |
| N5 Rejected | L57, L67, D19–22 and D26 follow their owning modules as specified in WP04-B. |
| N6 Accepted | Record the power gap at D0–D5 delivery. Keep the second checkbox in #12 open until D6 actual power evidence is complete. |

Master was notified after the review passed. At submission there was no PR or CI run. Product **NOT_TESTED**. See the opening section for subsequent decisions.
