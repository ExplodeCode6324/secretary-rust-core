# WP04 · Plan review and implementation record

[中文](record.zh-CN.md) · [#12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12) · [Plan](plan.en.md) · [First cases](cases.en.md)

ExplodeCode6324/secretary-rust-core, `codex/issue12-wp04` → `main`, base `42c46173ceddddb5a496101472add7c4731b9b63`.

## 2026-12-23 · Master approved implementation

Master approved both proposals in reviewed version `9b09443` and specified that killing the process suffices for fault-cut acceptance. The plan and cases retain their reviewed wording. The following decisions govern this round.

- The demonstration revokes and restores read access through a minimal in-process management entry. Under N1 and N2, persist grants in the same domain SQLite database, include them in its backup and advance grant revisions independently. Establish grants on each copy through production entries.
- The host witnesses each cut, kills the process, then checks the original key after a cold open. The later a22 matrix uses four probes at each of three cuts. This supersedes the physical power-loss requirements in F1, D6 and N6. Evaluate the second checkbox in #12 using process-kill evidence. Actual power loss remains untested and no power recovery claim follows.
- WP05 still requires A/B interfaces, full process-level `reopen`, originals and paging to pass before starting. C must pass before WP05 acceptance.

Codex coordinates and accepts the work. Separate subagents handle project setup, toolchain and minimal CI, and the Rust demonstration path. Claude Code writes the tests independently. An integration subagent built and tested a clean archive and verified the raw evidence. D0–D5 passed locally and Master was notified.

## Demonstration results · 2026-12-23

**16/16 passed. All eight kills confirmed signal 9.** Three occurred before commit and five after commit before receipt delivery. Independent primary review returned `PASS_PENDING_CI`. Remote CI is pending. Work continues on #12.

The approved plan `9b094435ce51e61fa421d7e928bf12ccfc7a02fd` and the tested and reviewed commit `c18fb935b8d3b0359f924bf5b943c0bf902e2020` remain local. The publication branch `codex/issue12-wp04-demo` starts at the above `main` base. Its commit `542c5962cb0e827c855f9bcd06c183fe6e74bb7c` shares Git tree `c60da7de8a2a4f0aef197de8cef1335bcd193da5` with the tested commit. The subsequent record update changes only the two records and their index.

The [production entries](../../../src/application.rs) use `Store::create` for initialization, `Store::open` for cold open and `Store::authenticate` for identity binding. D0 control and D1–D3 interruptions use isolated directories and exercise `Handle::append`, `receipt` and `recover`. D1 and D4 use `set_read` to verify current access and persistent revocation. D1 and D5 check UTF-8 paging via `read`. D1 also checks the binary via `attachment`. The [cases](../../../src/tests.rs) synchronize on [test-only probes](../../../src/probe.rs). The [host](../../../src/tests/support.rs) confirms the kill before reopening.

### D1 · Nine steps on one domain, 44 assertions passed

| Step | Observed result | Transaction / event heads | Receipts / sources / references | Grant revision |
|---|---|---:|---:|---:|
| 1 | Empty baseline before appending with key `c`. Killed at `after_commit_before_receipt` | 0 / 0 | 0 / 0 / 0 | 1 |
| 2 | Cold open acquired the writer lock. Identity triple unchanged. WAL, FULL and foreign keys active | 1 / 1 | 1 / 1 / 2 | 1 |
| 3–4 | Reauthenticated. Original-key lookup and identical replay returned field-identical receipts | 1 / 1 | 1 / 1 / 2 | 1 |
| 5 | At offset 254, a three-byte limit returned “中” and two gave `Capacity(3)`. Pages of 254 + 256 + 90 bytes restored the text. The 1 MiB attachment matched byte for byte | 1 / 1 | 1 / 1 / 2 | 1 |
| 6–7 | Denied q. After revoking p, fresh and existing handles could obtain no text, attachment or receipt | 1 / 1 | 1 / 1 / 2 | 2 |
| 8 | Both handles read originals and the same receipt after reinstatement | 1 / 1 | 1 / 1 / 2 | 3 |
| 9 | New key `c_u` appended a separate source. All 64 bytes read back. Original receipt unchanged | 2 / 2 | 2 / 2 / 3 | 3 |

### Evidence and reproduction

Local macOS arm64, Rust 1.97.1. The first four commands passed in a clean `git archive` of the tested commit. The last line is for an isolated D1 rerun with fresh identities.

```sh
cargo build --locked
cargo test --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --lib tests::t01_01_replay_a22_append_same_after_commit_before_receipt_c_normal_wp04 -- --exact
```

Private evidence is indexed under the tested commit at `clean01/<test_name>/001/`. Verified 104/104 files against `evidence.sha256`, checked 213 assertions and 12 receipt records, and recomputed canonical intent and sample digests. Text and attachment SHA-256 prefixes were `4425d41fceb3` and `172c15dc2e12`. D2 covered same-key conflicts, revoked replay and precommit kill. D3 dropped the first lookup response for both committed and rolled-back commands. Both remained unknown with no automatic resend. D4 verified revocation after cold open. D5 covered an empty terminal page at 600 and out-of-range at 601.

First errors and reruns are preserved. `E0583` occurred before modules landed. The next build hit `E0277` and passed after enabling rusqlite’s `fallible_uint`. The initial `integration01` run passed 15/16. D2’s `fx_revoked` included an authorized lookup before revocation. Claude Code split the observation windows, retained the prohibition on `visible` after revocation and fixed four Clippy findings. Both `integration02` and clean archive `clean01` passed. Raw logs remain private. First-error excerpts follow.

```text
error[E0583]: file not found for module `files`
error[E0277]: the trait bound `u64: ToSql` is not satisfied
fx_revoked: ["visible", "committed", "replay", "reused", "denied", "denied", "denied", "denied"]: missing [], forbidden ["visible"]
error: this `if` statement can be collapsed
```

### Independent demonstration review · PASS_PENDING_CI

A separate read-only Claude Code session supplied advice. Local agy examined the project and lockfile, CI, all Rust and SQL, plans, cases, records, review procedure, v7 contracts and WP04-A/B. It saved its own judgment before assessing each suggestion. The conclusion covers D0–D5 on the tested commit only. `UnitOfWork` installs domain decisions. Handles expose no write connection. SQLite commits under the writer lock, CAS forbids overwrite and access is rechecked before delivery. No product defect blocked the demonstration.

| Item | Disposition and follow-up |
|---|---|
| R1 Partially accepted | Record runs and review here. Preserve the original frozen plan and cases. |
| R2 Accepted | Probes report only the stage. Token, test name, cut and process ID bind the single-key child. Tests supply the key. A/D will pass the actual key and retain the delivered receipt for `after_receipt`. |
| R3 Accepted | D3 suppresses a lookup response at the application layer. a20 `lookup_unavailable` still needs a real storage failure. |
| R4 Accepted | Domain-wide `pending` also blocks grant administration. A/D will assess emergency revocation during uncertainty. |
| R5 Accepted | Consider replacing `fs2` with `File::try_lock` and recheck exclusion. |
| R6 Accepted | Interruption after domain creation commits but before writing `active` may leave an unusable directory. A a01/a03 will cover temporary file sync, atomic publication and missing-marker diagnostics. |

agy raised three additional points. A/D will examine precommit `visible` observations from redundant lookup during installation and explicitly attempt new writes and key changes during uncertainty to verify rejection. B will extend the single-grant-per-source `read_grants` model and distinguish revoked access from status disclosure after withdrawal.

Only `a14.1`, `a20.1`, `b01.1`, `b01.2` and `b01.4` exercised both templates. Independent flips of source conditions remain unverified. Full process-level `reopen`, the other eight system paths and remaining A/B/C/D cases are outstanding. Linux-specific paths were neither compiled nor exercised locally. [CI](../../../.github/workflows/rust.yml) configures builds and tests on two platforms. Formatting and Clippy ran locally only.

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
