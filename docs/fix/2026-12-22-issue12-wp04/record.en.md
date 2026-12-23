# WP04 · Plan review and implementation record

[中文](record.zh-CN.md) · [#12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12) · [Plan](plan.en.md) · [First cases](cases.en.md)

ExplodeCode6324/secretary-rust-core, [PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28), `codex/issue12-wp04-demo` → `main`, base `42c46173ceddddb5a496101472add7c4731b9b63`.

<a name="tier-10"></a>

## 2026-12-23 · Risk-based testing enters the workflow

[Assertion mapping and evidence limits](testing-map.md)

**Master’s decision.** [Risk-based testing](../../../workflows/testing.md) applies to this and future work packages without individual issue adoption. This ends the #12-only scope of the [earlier trial](#decisions-07). Test authors first classify consequences as R0 inviolable requirements, R1 business correctness or R2 supporting behavior, then choose evidence. Internal invalid states that safe Rust cannot represent share a type argument with construction routes and invalidation conditions. Existing tables index risks and controls. Per-row naming, fixed counts and blanket statement or condition thresholds retire. Explicit contracts, forbidden effects, fault timing and mandatory actual runs remain binding.

[Host field assignment](../../architecture/contracts/fields-store.en.md#host-field-assignment) continues. Code supplies derivable values and minimizes field names required from the model. WP04 checks host assignments and forged text. It has no live model entry point. When one exists, assess actual encoded requests, controlled response replays and autonomous model behavior separately.

**[Delta plan](plan-testing.en.md) and roles.** Codex assigns packages to subagents and checks delivery. Master designated Claude Code as the separate test author for this round, with the Gemini app CLI on quota exhaustion and the app UI if the CLI is incompatible. An independent implementer supplies minimal `cfg(test)` hooks. One integrator applies the changes serially. Under the [review workflow](../../../workflows/review.md), Claude Code advises in a separate read-only session with its authorship disclosed to local agy and no independent approval authority. agy saves its own preliminary verdict before checking each advisory point.

**Baseline.** [`77a763c8de8e3656dfb144f9adea941e53539c6d`](https://github.com/ExplodeCode6324/secretary-rust-core/commit/77a763c8de8e3656dfb144f9adea941e53539c6d) passed independent review. Local and [both CI platforms](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51282251455) each passed 1,709 cases (1,701 library and eight integration). LF counts in Rust files were 11,123 production lines and 61,534 test lines, including 13,178 lines and 340 registered names across four field suites. The two focus lists cover 113 distinct library tests, with integration counted separately. Earlier condition IDs belong to `0db6039` only. New checks do not backfill those measurements.

**Plan review.** Local agy statically inspected the bilingual plan, workflows, acceptance entries, CI and affected code. The digests below identify the material manifests by SHA-256. No tests or CI ran at the planning stage.

- v1 `1378b8bc6ad6b76af67bfc2e525706fb092def8da0060cc4781de99e9be01640`, `CHANGES_REQUIRED`. Four revisions covered CI registration and reopen filters, policy scope and field ownership, prerequisite hooks for two timing windows, and d04 architecture checks and mutation detection.
- v2 `92a687149c35702ae31992e0e6ba0185e8e1332e708f2c1549ed0c6ae1a3f655`, `PASS_PENDING_CI`. The plan addresses all four. Map each merged critical assertion and verify each merged risk class and both outcomes of each of three predicates with single mutations in disposable copies. Check initial and continued reads separately for 6741 and 6742. For 7720 check both rotation and shutdown. Ordinary event gap recovery cannot stand in for finalization. Missing evidence for critical invariants or business correctness blocks approval. If an attempted observation window demonstrably lacks a dependency, keep that gap `UNKNOWN`, record risk, ownership and retest conditions for independent review and Master’s decision. Responsibility stays with #12 pending separate transfer instructions at merge.

**First integrated roster.** Execution file manifest SHA-256 `8f72b4c145a1fe7e64a77a9884eed745307db10461bacd4c9f9048af8e6b79eb`. Of 1,709 prior names, 1,662 remain, 46 merge and one bookkeeping case retires. Two host-assignment and six timing registrations bring the total to 1,670. Reopen 36, regular 1,464, integration eight, same-disk pressure 157, lock loss five. All 113 focus and eight integration names remain. No retained case changed groups. The four field suites fell to 10,123 lines (−3,055). Timing cases and wiring added 602 + 5 lines for 59,086 test lines overall (−2,448). The 41 additional lines in `src/` are test-only, bringing the total to 11,164. Registration establishes discovery only.

**Implementation and first failure.** Claude Code froze expectations in three isolated copies before writing the A/B, C/D and trace timing tests. No fallback was used. The first strict A/B Clippy check (`ab-pre01`) reported two `type_complexity` errors. Retaining the first failure, the author introduced `IdRow` and `Tampered`. Strict checks and 19/19 targeted cases passed in `ab-pre02`. Comparison added the f031 source-ID-only swap on identical bytes, f074 cursor issuance after granting and before withdrawal, and f144 checks before the first write and upon withdrawal outside the filter. The host-assignment check requires actual transaction rows in the authorized view to prevent a vacuous pass.

**Local integration snapshot.** `full-pre01` passed formatting, ordinary build, test compilation, strict all-target Clippy, [registration and grouping](../../../tests/README.md) on macOS arm64 with Rust 1.97.1. All 1,670 cases above passed, zero ignored, zero doc tests. Disposable domains only. Interruption used SIGKILL. Physical power loss and live models were untested. Evidence and initial failures were retained. The dedicated build directory was removed after checking the output manifest, SHA-256 `ed9fa6ec6699171d18d17c64dde9bbbd492429218091c8ba23c280fa78c574b8`. These results bind to the execution file manifest. The candidate commit requires separate validation.

**All three timing predicates have direct witnesses.** The [dedicated tests](../../../tests/unit/rotation_windows.rs) controlled real volumes and queues with test-only synchronization. For 6741 and 6742, eleven variants each on initial and continued reads checked retry counts, targets and integrity. Failed initial proof returned no rows and reported loss. Failed continuation required resync. Subsequent observation and business writes succeeded. For 7720 both rotation and shutdown exercised successful and failed final gap writes. Only success acknowledged and sealed. Failure recorded loss and impairment without a clean seal. Recovery enabled another rotation. Reopening after shutdown verified the unconfirmed flag and a subsequent append. No transfer is needed for these three.

**Structurally constrained, independent effects `UNKNOWN`.** These three remain with #12 WP04-C. Further checks could use read-only test probes without changing decisions or external results.

- Truncation changes both frame count and digest. Observe the count mismatch short circuit. Rejection alone cannot separate their effects.
- Clearing attempts on failed initial reads immediately precedes clearing events. Observe the empty attempts collection between those steps.
- Abandonment after a failed shutdown gap write and writer teardown both release the active volume. Observe the abandonment call and active volume state before teardown.

**Other limits.** a06 verified missing-table refusal. In-place repair of an existing store remains unproven. b25 lacks a real CAS reclamation or protection-loss trigger. WAL reclamation and cursor invalidation are adjacent controls only. b16.1 single-variable isolation remains `UNKNOWN` because withdrawal capability is checked first. These historical gaps have not transferred.

**First candidate and required revisions.** [`5a482e9fe2347c64dab18f91569bec18e6782bc0`](https://github.com/ExplodeCode6324/secretary-rust-core/commit/5a482e9fe2347c64dab18f91569bec18e6782bc0) passed formatting, build, compilation, strict Clippy, registration and all tests in local `final01`. [Ubuntu and macOS CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51302871211) and local each passed 1,670/1,670 with zero ignored. The execution evidence in the independent review packet covered only the precommit snapshot and initial 48 mutation groups. agy recorded `PASS_PENDING_CI` independently, then verified the Claude Code advice and revised its verdict to `CHANGES_REQUIRED`.

1. CI checked only the parent module, so removing the nested module could silently skip all six timing tests. The [new registration check](../../../.github/workflows/rust.yml) requires a nonempty `tests_rotation::rotation_windows::` listing. Align workflow and acceptance guidance. Case labels and comments distinguish entry points from predicates. Both entries exercise 6741 (`NotFound`) and 6742 (open-volume suffix).
2. The seven original C groups missed merged risk classes. Nine more groups on isolated first-candidate copies all detected their faults. One f099 check covered an incompatible version. Three f105 checks covered a wrong-kind ID and uppercase digest on keyed frames and attempt mismatch on unkeyed frames. Two f113 checks covered another principal and a changed connection for the same principal. Three f121 checks via f112 and f118 covered reused or forged view IDs and spliced pages.

**Isolated mutation checks.** The initial 48 groups (`mutab01`, `mutcd01`, `muttrace01`, `mutextra01`) and nine additional groups (`mutcdepth01`) match the `final01` execution file manifest. Each group ran one exact test name three times. The original passed, a single fault triggered a panic at the intended assertion, and the restored version passed. All 171 runs matched expectations. Groups count test–mutation pairs. One source change can exercise several entry points. Results apply only to these selected risks.

| Scope | Detected / planned groups | Distinct source changes | Distinct full test names |
| --- | ---: | ---: | ---: |
| Fields A | 8/8 | 8 | 6 |
| Fields B | 6/6 | 6 | 4 |
| Fields C | 16/16 | 16 | 14 |
| Fields D | 11/11 | 11 | 10 |
| Trace timing | 16/16 | 10 | 6 |
| Total | 57/57 | 51 | 40 |

- Removing the inventory check let a swapped source with identical bytes through, caught by f031. Omitting visibility checks made f074 return `ResyncRequired` where `Denied` was required and let f144 reuse a watermark after withdrawal outside the filter. The host assignment check caught a call attributed to Master where Environment was required.
- At both initial and continued reads, 6741 and 6742 caught suppressed legal retries and forbidden retries. At both rotation and shutdown, 7720 caught incorrect handling of successful and failed gap writes. Further checks detected omissions of the previous-volume link, prefix digest, success acknowledgment and missing-sequence update.

Aggregate SHA-256 digests are `0fd323adaedc6fbfc9a718352644571704a965c9c9b54b4ef6b96600dd688359` for `mutations.tsv` and `86cfb65fe16b887651b2c21efd2e057c456b82878ecb62e06d86c7fe275082f4` for `runs.sha256`. All mutations were confined to disposable copies.

**Progress.** The revised commit requires local full retesting, independent delta review and both CI platforms before Master’s final review. No issues were transferred. See [PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28) for subsequent results.

---

The historical entries below preserve the trial scope and untested conditions at each revision.

<a name="layout-09"></a>

## 2026-12-23 · Centralizing Rust tests

**Previous review.** Local agy recorded an independent assessment of `cand08` (`0db60396d5186ac5e630389ebb9367b64003bede`) before checking all 10 Claude Code advisory points. The verdict was `PASS_PENDING_CI`. [Both CI platforms](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51253691718) and the local run each passed 1,701/1,701. The review for that commit in [PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28) gives scope, dispositions and limits. This revision addresses items 2 and 7 by registering capacity eviction and additional blank correlation cases. The earlier eight public API checks ran separately.

**[Master’s decisions](#decisions-07).** Trusted code assigns fields and minimizes field names required from models. Risk tiers apply on trial to #12 only. For the 1,116 sites related to critical paths, `cand08` used legal controls, failures and invalid inputs to assess outcomes, prohibited effects, independent progress and applicable recovery. All 11 secondary telemetry sites showed both values. Seven concern diagnostic aggregation or display, three track WAL readers and one controls alert intervals. The 46/46 figure covers 44 selected critical directions and two WAL telemetry directions at 43 sites. Of all critical-related sites, 806/1,116 showed both values.

**Three unobserved conditions remain with [WP04-C](../../architecture/acceptance/decisions/WP04-C.en.md) in #12.** Review item 3 retained `UNKNOWN`. The following source checks concern evidence availability and continuity. They do not decide business commits or authorization. The reviewer accepted that residual risk. At the time of checking, [#17](https://github.com/ExplodeCode6324/secretary-rust-core/issues/17) and [#24](https://github.com/ExplodeCode6324/secretary-rust-core/issues/24) covered related system checks but had no recorded handoff of these three sites.

- [6741 and 6742](https://github.com/ExplodeCode6324/secretary-rust-core/blob/0db60396d5186ac5e630389ebb9367b64003bede/src/trace/volume.rs#L398) concern a volume sealed and renamed between listing and opening. Only a `NotFound` error on a name ending in `.open.trace` permits retrying the sealed volume for the same boot and sequence. Chain and prefix checks still apply. Failed proof clears initial results and marks discontinuity, or requires resynchronization on continuation.
- [7720](https://github.com/ExplodeCode6324/secretary-rust-core/blob/0db60396d5186ac5e630389ebb9367b64003bede/src/trace.rs#L838) concerns pending loss when the writer is still unimpaired and the next task is shutdown or rotation. Success acknowledges the gap frame. Failure abandons the volume, records missing evidence and marks impairment, preventing a clean seal. Neither outcome was directly observed in that window.

**Plan and execution.** Master requested one test directory. The executor moved 19 library test modules and two helpers to `tests/unit/`, keeping `cfg(test)` and full module names in `src/lib.rs`. Three Claude Code public API suites now live at the top level of [tests](../../../tests/README.md) for Cargo discovery. Claude Code handled test-side path and check changes. [CI](../../../.github/workflows/rust.yml) checks registration and groups. Historical records retain paths from their original commits.

**Targeted verification.** In `pre01` the three integration files needed formatting, and strict Clippy flagged a constant pagination assertion. After formatting, `usize::BITS >= 64` became a compile-time check. The private runner `python3 -B "$R/layout09/run.py" pre02` passed formatting, compilation, strict all-target Clippy, the CI registration script and doc tests. The 1,701 library names and groups (36/1,503/157/5) were unchanged. Eight integration tests registered separately (correlation 1, pagination 1, reader health 6), for 1,709 total. The 52/52 targeted passes comprised 36 reopen, 7 static architecture checks, 1 field source check and 8 integrations, with 0 ignored. Next, run all groups in isolated domains and compare each platform. PR #28 will hold the exact candidate, full results and incremental verdict. Condition figures above apply only to `cand08`.

<a name="marker-08"></a>

## 2026-12-23 · A missed object fault during acceptance of candidate seven

**The coordinator blocked this candidate before independent approval.** All registered tests passed on `cand07` (`cc4876c748e028f8fc0200b7b5723a714e5e6a75` → `main`). Following the [trial for this issue](#decisions-07), checks of unobserved failure paths showed how a local change to a genuine damage record could hide that object's fault from administrators.

### Runs and coverage limits

- A clean local build and [Ubuntu](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51248912856/job/158303205572) / [macOS](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51248912856/job/158303205145) each passed 1,693/1,693 (36 reopen, 1,495 regular, 157 same-disk, 5 lock-loss). The suite retained 1,672 tests and added 21. Local formatting and strict all-target Clippy passed. SIGKILL records covered 86 distinct PIDs. Physical power loss was untested. All five revised first-use cases ran. The revised inventory showed no product differences. There were still 276 constraint claims and 39 unavailable claims. The b16.1 isolation check remained UNKNOWN.
- LLVM and the syntax probe each passed 1,693/1,693. Results covered 7,836/8,074 production lines, 3,185/3,313 statement entries and 2,917/3,992 edges in the syntax subset. At matching sites, 41 new truth outcomes brought the total to 1,933/2,258 with none lost. Both outcomes appeared at 34 additional sites, reaching 809/1,129. All 11/11 secondary telemetry sites reached both. Of 1,118 sites potentially affecting commits, authorization, reads, recovery or evidence integrity, 798 reached both, 77 true only, 238 false only and 5 neither. Sites do not count failure scenarios. Individual indexes were missing for 1,605 probe tests.
- **Two reconciliation errors.** Two modules shared short names for b13.7 and b13.8. Full names kept `tests_log` as the original contract cases. Separate `tests_damage` cases checked hidden dependents and links during upstream damage and reads after repair. There were no reruns or duplicate credits. Pairs with both ends run rose from 555 to 557/567 and targets from 470 to 472/482 after correction. CI roster digests differed because a07 full-flush support varies by platform. Both platforms shared 1,692 tests and all additions.

### From missing evidence to reproduction

The probe observed 36 of 46 priority outcomes. The 10 missing outcomes covered paging (6) and health markers (4). Claude Code wrote external tests. Executors used the uninstrumented production library in isolated domains. These results are separate from probe counts, CI and the registered suite.

1. **Paging.** Recalculating digests alone could leave a range mismatch that rejected the page first. After rebuilding coverage and gaps too, 20 invalid variants in each of 5 new domains returned `ResyncRequired`. Valid controls and fresh retrieval passed. Checks covered length, spans, projections, duplicate sources and store-issued ID format.
2. **f054 fixture.** Single entries, mixed batches and retries with 8 blank correlation forms were rejected with no new receipt or change to status or pages. Both fixtures passed business assertions 5/5. Removing the directory first led to 5 degraded observation reports. Changing only drop order to close Store first gave 5 normal shutdowns. The exact failing system call remains unknown.
3. **Production defect in health records.** The first `health07-try1` run passed 5/6 and exited 101. In `marker_uppercase_same_key_must_not_conceal`, a real missing-object read produced `reader.health`. Only one unresolved key was changed to uppercase. After cold reopen both Store and Queue returned `Ok(None)` from `object_health`, while diagnostics showed `damaged_objects=1` and `damage_gap=false`. All 5 suite runs and 3 isolated runs reproduced the missed per-object fault. No evidence showed the normal writer generating uppercase keys, loss of business data, unauthorized access or an explicit healthy verdict. Other cases covered 256 entries, overflow at 257, short and nonhex keys, and reuse after repair at capacity.

### Repair and regression

The executor reused `valid_digest` from `src/types.rs` in `Faults::read` in `src/diagnostics.rs`. The previous loader accepted uppercase but looked up exact lowercase keys. Internal digests must now be exactly 64 lowercase hexadecimal characters. This avoids merging conflicting entries by folding case. Host labels are unchanged. A bad key invalidates the entire marker. The file is preserved, untracked lookups return `Err(Unknown)` and the queue reports a gap and withholds the count. Other historical details in that file are temporarily unavailable too. Format checks cannot detect substitution with another valid digest.

Claude Code added a regression in `tests_diag.rs`, strengthened range reconstruction in `tests_pages.rs` and checked blank correlations, batch rejection and actual pages in `tests_field_b.rs`. Of 396 parent files, `cand08red01` replaced only `src/tests_diag.rs`. An exact run of `t13_05_wal_progress_b34_diagnose_gap_unknown_marker_key_canonical_sub02_wp04` on the old implementation failed at the direct lookup in `upper`. It saw `got.err() = None` where `Some(Unknown)` was expected, exit 101.

**Targeted verification after repair.** `cand08pre01` passed 36/36 reopen and 310/310 regular tests across diagnostics, field B and paging. Clippy reported `type_complexity` and `cloned_ref_to_slice_refs`, giving the run exit 101. After Claude Code corrected the tests, `cand08red02` reproduced the fault on the old implementation. On the repaired version `cand08pre02` passed 36/36 reopen and 310/310 regular tests, compilation, registration, formatting and strict all-target Clippy. Both used the same diagnostic test file (SHA-256 `e7befa3f9cc87e13b99342edb804df3dd7b429da5a8e81c4187a3116e8c9c571`). The registry added 1 health marker and 7 paging tests for a total of 1,701 (36, 1,503, 157, 5). Full runs, CI and independent review are tracked separately by commit in [PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28).

The executor ran `python3 -B cand08pre.py cand08red02 --old`, `python3 -B cand08pre.py cand08pre02` and `python3 -B cand08pre-verify.py 02` in the private run directory. The repaired version passed 346/346 with 0 ignored, including all 8 additions and the f054 loop. Verification checked 396 source files and 3 runner files for each snapshot, plus 215 evidence files from the repaired run.

<a name="decisions-07"></a>

## 2026-12-23 · Master's decisions and acceptance supplement

The [decisions on #12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12#issuecomment-7979429935) apply to the revision after the sixth candidate below. Preserve the earlier plans, measurements and failures. **Field ownership carries forward. The testing approach is a trial for #12 only.**

### A · Code owns field assignment

Under the [host assignment rules](../../architecture/contracts/fields-store.en.md#host-field-assignment), code derives authorship, routing, identity, permissions and available values from authenticated connections, durable state and the operation. Minimize field names the model must produce. Request only essential content, semantic judgments or authorized choices, then validate and map them in code. For example, `Entry::main` defaults to Master. The host must set the correct author when handling model text. Forged fields in the text cannot override ownership.

The [field inventory](../../architecture/acceptance/decisions/WP04-fields.en.md) keeps all 1,228 variants and test names. Only five first-use expectations change. Valid host labels with bytes identical to a source ID may serve as a new command key f019, correlation ID f054 or grant session f090 (`valid`). Issuing a grant for a different principal f088 or scope f092 cannot confer additional access (`no_elevation`). Text equality establishes no reference or permission. Separately check changed bindings, conflicting intent, foreign domains, tampering, revocation and grant use. Existing rejection rules still apply. WP04 has no model entry. WP05, WP06 and WP07 respectively check encoded requests, tool argument mapping and client decoding.

Decision A was recorded and read back on all 12 issues below. Their titles, bodies, states and testing requirements remain unchanged.

[WP05 #14](https://github.com/ExplodeCode6324/secretary-rust-core/issues/14#issuecomment-7979433521) · [WP06 #16](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16#issuecomment-7979434532) · [WP07 #17](https://github.com/ExplodeCode6324/secretary-rust-core/issues/17#issuecomment-7979435497) · [WP08 #18](https://github.com/ExplodeCode6324/secretary-rust-core/issues/18#issuecomment-7979436517) · [WP09 #19](https://github.com/ExplodeCode6324/secretary-rust-core/issues/19#issuecomment-7979437546) · [WP10 #20](https://github.com/ExplodeCode6324/secretary-rust-core/issues/20#issuecomment-7979438707) · [WP11 #21](https://github.com/ExplodeCode6324/secretary-rust-core/issues/21#issuecomment-7979439737) · [WP12a #22](https://github.com/ExplodeCode6324/secretary-rust-core/issues/22#issuecomment-7979440593) · [WP12b #23](https://github.com/ExplodeCode6324/secretary-rust-core/issues/23#issuecomment-7979441536) · [WP13 #24](https://github.com/ExplodeCode6324/secretary-rust-core/issues/24#issuecomment-7979442748) · [WP14 #25](https://github.com/ExplodeCode6324/secretary-rust-core/issues/25#issuecomment-7979443867) · [WP15 #26](https://github.com/ExplodeCode6324/secretary-rust-core/issues/26#issuecomment-7979444845).

### #12 only · Test correctness according to risk

- Select controls by the consequences of a failure. Check originals, receipts, original-key reentry and duplicate prevention at commit and reopen. For permissions, references, paging and observation, check failure and invalid input handling, denial, disclosure prevention and permitted state changes. For queues, lock loss, same-disk faults and diagnosis, check the first error, writer stop, unrelated progress and recovery. Use valid controls to isolate the target condition and check subsequent work where applicable. Retain the nine system paths. Use SIGKILL for interruption. Physical power loss remains untested.
- Noncritical paths may use true and false condition coverage. No statement coverage threshold or universal independent-flip requirement applies. Report true, false, short circuits, unknowns and established independent effects separately. Give constraints, nearest legal controls or reasons for missing observations. Keep critical gaps open for additional checks. Aggregate coverage and green CI cannot settle them.
- Master will decide on wider use after reviewing this implementation and evidence. Later issues retain their original acceptance criteria.

### Sixth candidate, primary review and disposition

`cand06` (`27341cf2f5df88a0e71e11af823c9c2fa725467b` → `main`) passed 1,672/1,672 locally and on each of [Ubuntu](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51207285442/job/158164858820) / [macOS](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51207285442/job/158164858317), with 36 reopen, 1,475 ordinary, 156 same-disk and 5 lock-loss tests. Local SIGKILL records covered 86 distinct PIDs. Two field failures under the previous contract and unresolved scope for items 6–7 led to **CHANGES_REQUIRED**. The decisions above address both blockers. The new candidate needs verification and review.

Claude Code advised first in a read-only session. Local agy saved an independent verdict before checking each point. Both used the same 496 artifacts. agy read the entire increment, change statistics since the demo, contracts, both CI jobs, 317 pending field rows and condition, state and system evidence. It examined selected authorization, storage, queue, recovery and test code. It did not review the entire historical diff line by line, rerun tests, recalculate digests or inspect raw event and lint logs outside the packet.

1. **Identifiers, partial.** The f019 and f054 assertions checked acceptance, which failed the previous contract. Review distinguished issuance and use for f088, f090 and f092. Of 172 variants across both type categories, 37 ran directly and 73 through loop reports. The remaining 62 include 55 constraint claims, 5 unavailable and 2 failures. Representation checks are separate from label ownership.
2. **Overlapping reads, partial.** In all nine cases the earlier read returned 64 bytes after both writes entered and before either committed. FIFO prevents later reads bypassing earlier writes. The exclusive domain lock prevents opening another direct reader. Slow writes can still block later reads.
3. **Lint, accepted.** CI checked the build, registration and four test groups. The coordinator verified local `cargo fmt --all -- --check` and `cargo clippy --locked --offline --all-targets -- -D warnings`. Both exited 0. The PR includes complete redacted Clippy stderr.
4. **Equivalence, accepted.** Git confirms nine test files and two language records changed since `cand05`. Test names and groups stayed intact. Production code was unchanged.
5. **Conditions, accepted.** Both values were seen for 775 of 1,129 atoms. Local influence, justified constraints and missing independent evidence counted 43, 2 and 1,084 respectively, previously 31, 1 and 1,097. A separate index was missing for 1,584 probe cases.
6. **Index, accepted.** Independent automatic reconstruction after manual checks recovered four `sys_pages_` links, bringing the count from 542 to 546. Runs and verdicts were unchanged.
7. **Independence, accepted.** Claude Code also authored the overlap and lint edits. Its advisory session could not approve the candidate. Local agy led the independent review.

**Additional correction.** The 10 missing pair rows (a31.1–7, b05.8/.10, b11.8) differ from 10 unlisted A–D rows (7 A, 3 B). Another 15 optional chunking rows were disabled. Field claims included 276 constraints and 39 unavailable cases. b16.1 isolation remains UNKNOWN. In-place repair of a populated database in a06, inherited locks and unlock failures remain unverified. The global legal transition count is unknown. On restart the host must resolve unknown commands by original identity, intent and key. Read errors and denial cannot establish absence.

### Execution

The coordinator assigned work and checked deliveries. Subagents checked host calls and risk, revised both contract languages and the inventory, recorded handoffs, ran integration checks and compiled evidence. Claude Code wrote the tests separately. Targeted static inspection of 20 production Rust files and `schema.sql` found no storage change needed for the field decision.

**Targeted verification.** Both isolated snapshots ran `cargo test --locked` by registered name and group. The first error was retained.

- `cand07pre01` (`9ba9562874aa`) passed 36/36 reopen and 812/812 regular tests. These covered all 813 tests in the eight affected modules, including 20 additions. All-target Clippy exited 101, first reporting `type_complexity` at `tests_diag.rs:3513` and then `needless_borrows_for_generic_args` at `tests_log.rs:4409`.
- Claude Code fixed both and added a WAL reader registration isolation control. `cand07pre02` (`4f9f09082e04`) retained 1,672 tests and added 21. The registry listed 1,693 tests (36, 1,495, 157, 5). Compilation, registration, formatting and strict all-target Clippy passed. The targeted run passed 849/849, covering all additions across 36 reopen, 812 regular and one exact single-threaded test, `tests_pressure::wal_reader_age_domain_isolation_wp04`.

In the private run directory the executor ran `python3 -B cand07prewal.py cand07pre02 --timeout 1200` and verified the results with `python3 -B cand07pre-verify.py cand07pre02`. There were 0 failures and 0 ignored. Verification checked individual hashes for 396 source files, 3 runner files and 381 evidence files. Equal-text variants for f019 and f054 entered `executed`. The corresponding tests for f088, f090 and f092 each ran once.

**What the trial showed.** The 12 new paging cases rejected malformed members despite recomputed page and set digests. Fresh retrieval succeeded after cold reopen. The 3 damage and reference tests checked hidden links after upstream loss or corruption, retrieval after repair and no commit on zero references. The 4 diagnostic tests checked invalid limits, a cursor from a prior boot, clock regression and damaged health records. In 1 task listing test, the program skipped 130 hidden records after revocation and returned only the two authorized records. The final test covered just 1 WAL property, isolation of reader registrations across domains. Existing cases also checked the five first-use rules and three overflowing input receipt counters. They contributed no additional test names.

These results cover the targeted run only. Full execution, serialized same-disk and lock-loss checks, condition and system reconciliation, CI and independent review belong to the new commit in [PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28).

## 2026-12-23 · Fifth candidate, independent review and follow-up

`cand05` (`8243e6e1ffe7a7448a66f2a6a6f4fa8597ea482f` → `main`) passed 1,672/1,672 locally and on both [Ubuntu and macOS CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51199842840). CI checked the build, registration and four groups of tests (36 reopen, 1,475 ordinary, 156 same-disk, 5 lock-loss). Local evidence separately confirmed signal 9 for 86 distinct PIDs. Of 39 legal edges across seven local state projections, 33 had before and after witnesses in one trace and 6 also relied on deterministic setup or a code invariant. The product-wide total is unknown.

Claude Code provided a read-only advisory first. Local agy saved its independent findings before checking each recommendation. Its final verdict was **`CHANGES_REQUIRED`**. Review covered the 49-file change summary since the demo, all 20 production Rust files, schema, probes, selections from 10 test files, contracts, execution and CI evidence. The reviewer did not rerun tests or exhaustively inspect the diff, tests, coverage tool implementation or atom records. The following dispositions and follow-up work use the original advisory numbers.

1. **Fields, accepted.** A–D matched 1,210/1,235 directly. Of 1,228 field variants, 302 ran directly, 609 were reported by loops and 276 claimed constraints. The original 41 unavailable entries split into 39 unavailability claims and 2 `PRODUCT_DIFF` entries. Both differences are `FAIL` under the [frozen contract](../../architecture/acceptance/decisions/WP04-fields.en.md). First use in f019 accepted a source or domain ID as a command key. In f054 a source ID used for correlation passed append and altered-page verification. Internal types cannot reject the same bytes after host type erasure. The contract is unchanged. Master must decide whether to treat these values as opaque host labels or retain rejection and change the public inputs.
2. **Local checks, partly accepted.** Review reclassified CI enforcement as optional. In `lint05`, formatting and library checks passed. The strict all-target check exited 101 with 36 test diagnostics (2 compiler, 34 Clippy). After Claude Code’s cleanup the first targeted check found 1 remaining `filter_next` diagnostic. The `clean06r` revision used `rfind`, and formatting and strict all-target checks passed with no warnings.
3. **Separate record commit, declined.** Under the [review workflow](../../../workflows/review.md), this history accompanies the corrections. The exact commit, full results and review for `cand06` belong in the PR.
4. **Nine system paths, partly accepted.** Evidence assembled across tests is now distinguished from a single trace. The exclusive lock prevented opening the domain during rollback. Checks covered a snapshot, independent-domain writes and reads, and a read after cold reopen. Paging, pressure and reopen all had execution records. The original `race` read `u` only after cold reopen, leaving progress during contention `UNKNOWN`. Claude Code’s additional checks in `race06a-pre` ran with 31/31 reopen and 57/57 ordinary tests passing. Across three payload or key combinations and left-first, right-first and concurrent admission, 9/9 windows queued the unrelated read first, held it before dispatch and released it once both writes were admitted. The 64 bytes matched `u` while both writes were still queued and no commit boundary had been reached. A later read overtaking writes was untested.
5. **Locks, partly accepted.** Only one outcome was observed at each of 4 new guard conditions. Cross-process inheritance, PID mismatch and unlock failure remain untested. The historical `Busy` contenders remain unknown. These are residual risks. No direct `fork` in a multithreaded test was required.

**Uncertain outcomes and host responsibilities.** On reinspection agy reclassified a persistent admission guard for multi-event commands from a suspected defect to optional hardening. An `Unknown` outcome retires the writing connection and puts the queue into a failed state for queued commands. `Queue::drop` does not wait for the writer. The host should explicitly call `queue.stop(timeout)` and check its result before reopening in the same process. A successful reopen or `Ready` cannot resolve the original transaction. After reopening the same domain, first check the relevant receipt with the original principal, key and intent, using `withdraw_receipt` for withdrawals. Denial, withdrawal and lookup failure cannot establish absence. Reenter with the same key only after confirming absence and ruling out pending external effects. `Handle::recover` covers ordinary append only. A blanket guard alone could block recovery for other commands. Remaining limits include the 10-second trace barrier reporting timeout and write impairment alike, default diagnostic limits, potential reuse of the guard for backup locks, test-only injection and a coverage script outside CI.

**Item 6 of #12 remains open.** Both endpoints ran successfully for 557/567 pairs covering 472/482 targets. Independent flips of contract pairs remain unproven. The raw b16.1 assertion `b16_1_isolated` remains `UNKNOWN`. The withdrawal capability check at `src/log_sql.rs:486` precedes the object grant, so the isolated flip is separately recorded as structurally constrained. Of 1,129 atoms, the initial check established local independent influence for 31 and a constraint for 1, leaving 1,097 open. Separate indexes were missing for 1,584 probe tests. Follow-up checks examine independent effects or constraints for process ownership, cold-open identity and missing tables, original keys and revocation, write retirement and lock loss, trace preflight and diagnostics. The separate field index lists 317 entries for review, including the 2 product differences. Nearby legal controls do not establish the individual variants. The reclassification and targeted evidence must be rechecked against the next candidate. Master’s decision on the remaining gaps is pending.

## 2026-12-23 · Fourth candidate and follow-up tests

`cand04` (`2f46c8c08174146bed92e40f0d4e784ef6aab412`) passed 1,581/1,581 locally on macOS and on each [Ubuntu and macOS CI job](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51191478200), in groups of 34, 1,386, 156 and 5. The local run recorded 86 distinct test–PID pairs for `SIGKILL`. Physical power loss was untested. In a06, only `stream_grants` was missing. Cold open and overwrite creation were refused. In-place repair remains unverified. The b27 torn-frame trace showed an unrelated read before resync, both events in order after recovery and a fresh write and read. In fixture and normal order, continuous same-disk `detail_seq` ranges were 6–29 and 6–10 for business first, 1–77 and 1–21 for logs first. Each included e5 in a sealed segment of the new boot and crossed no gap or unconfirmed tail. All 5/5 lock-loss cases had witnesses. Both endpoints ran successfully for 557/567 pairs. `b16_1_isolated` remains `UNKNOWN`, with f019 and f054 flagged `PRODUCT_DIFF`.

With LLVM instrumentation across dependencies on `cand03`, all 16 cases still reported `flush during fill` at optimization level 2. Syntax probes passed 16/16 under the same build settings. On `cand04`, `--crate-opt2` limited LLVM instrumentation to the workspace crate’s library test build, retaining debug assertions, overflow checks and the original timeouts. The diagnostic passed 16/16. In a separate full run, `candidate-2f46c8c-01`, LLVM and syntax probes each passed 1,581/1,581. Checks matched 204 inputs and all 20 production files in the LLVM export. LLVM observed 734/757 functions, 7,718/8,058 lines and 12,609/13,926 regions. Killed children may miss profile flushes. The diagnostic did not isolate a single cause.

The syntax subset reached 3,104/3,307 statement entries, 2,774/3,984 branch edges and 1,684/2,250 atomic truth targets. Skipped and unknown outcomes did not count as false. Of 1,125 atoms, 577 showed both values. Evidence established local independent influence for 16 and a constraint for 1, leaving 1,108 open. Separate indexes were absent for 1,493 probe tests. Seven local state projections had 39 legal edges. Of these, 17 had before and after witnesses in one trace, 13 also relied on setup or code constraints and 9 remain open. The product-wide transition count is unknown.

Gemini independently added branch controls and state-transition tests. The diagnostics, log and queue modules passed 319/319 in `edgeProof04`. In `edgeProof04b-pre1` (30/30, 271/272), the new `trace_06` injected at `Append` and missed the probe. Gemini switched to `Open` and checked that the count rose on the first probe and stayed fixed during backoff. In `edgeProof04b-pre2` (34/34, 275/276), existing A19 reported `cold open: Busy` once at `src/tests_store.rs:192`. Single-threaded reruns of that case with the same binary in three fresh domains passed 3/3. Both cause and resolution remain unverified.

The six-module check `edgeProof04b` passed 34/34 reopen and 794/797 ordinary tests. The revised `trace_06`, A19 and 4 diagnostic state cases passed. The three failures were new rotation cases. The first, `fx_26`, reported `base copy mismatch`. Two `fx_30` cases concerned the catalog control and a gap in an empty sealed segment. The first two compared snapshots across shutdown. The third copied only segment 2, omitting its predecessor. Gemini revised all three. Three separate `tests_store` runs with the original `edgeProof04b` binary and default concurrency each passed 87/87 without reproducing the A19 failure.

The log and queue check `edgeProof04c` stopped after 30/31 reopen tests passed. The 206 ordinary tests did not run. In existing A22 `fresh_equivalent_after_receipt`, the parent reported `cut_hit: child exited before cut-hit` at `src/tests/support.rs:422`. The child’s `child-2.stderr` showed `Store::open` returning `Busy` at `src/tests.rs:170:39`. It exited with code 101 before the cut. A separate run of only the ordinary group with the same binary in a fresh domain passed 206/206 (164 log, 42 queue). It did not rerun A22. A separate `edgeProof04d` run passed 7/7 targeted rotation cases after revision. The log records the results, and the independent evidence manifest is empty.

Once available again, Claude Code independently added a descriptor alias regression in `src/tests_store.rs`. The negative control `aliasBefore04` added only a test hook to the old implementation and kept duplicates alive via `try_clone`. The directory remained locked after the owner dropped, preventing the subsequent `writer.lock` assertion. The production change here touched only `src/files.rs` and kept acquisition nonblocking. After the Trace thread joins and SQLite closes, only the acquiring process explicitly releases `writer.lock` and then the directory lock. File close remains the fallback. `require_owned` now also checks process ownership. The targeted `aliasAfter04` case passed 1/1. It verified exclusion during ownership, reacquisition of both locks while duplicates survived the owner, cold reopen, a fresh write and read, and both receipts. Three rounds at the original concurrency each passed 34/34 reopen and 84/84 ordinary tests. Each round verified the A22 child kill after receipt, the matching receipt on cold reopen, replay without duplication and progress on a fresh key. A19 verified rollback, absence and reentry after log append failure. A separate single-threaded lock-loss run passed 5/5. All writers stopped, with four original keys reentered and one reused. The specific contending process and lock remain unknown for each historical `Busy`. Actual `fork`, PID mismatch and unlock failure remain untested. Targeted runs stay separate from candidate totals. The PR will record the results and independent review for `cand05`.

## 2026-12-23 · First macOS CI failure on the third candidate

`cand03` (`9172ce9bca433d2775a7a77db1dad575419c092d`) passed 1,581/1,581 both on local macOS and in [Ubuntu CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51186368519). macOS CI passed 34/34 reopen and 1,385/1,386 regular tests. Pressure and lock loss did not run. In a06, `read_strict_tables` failed to open SQLite read-only before it could compare the table sets. `macA03` used the same candidate binary and the same temporary directory inode. The system alias prefix reproduced the failure. The physical path passed 1/1. The test revision resolves only the verified workspace prefix, rechecks device and inode, rejects symlinks for the domain directory and database file, and retains read-only access and `SQLITE_OPEN_NOFOLLOW`.

System evidence had two additional gaps. The b27 torn-frame case adds an unrelated read after rejection and before resynchronization, then a write and readback under a new key after recovery. Each of the four same-disk combinations adds a check of its own continuous log range after recovery, retaining the historical gap. These revisions await revalidation on a new candidate.

**Separate instrumented run.** On the same commit, both LLVM and per-test probes passed 34/34 reopen tests in `candidate-9172ce9-01`. The unoptimized LLVM regular group had 1,368 passes and 16 failures. Two c24 large-frame cases were stopped at the 06:49 Hong Kong time cutoff. The first reported failure was `fx_24_segment_edges_c21_append_compressible_none_c_fixture_wp04`. All 16 first-error records, including this one, reported `flush during fill` (10 in c21, 4 in c22 and 2 in c31). The cause remains unresolved. No retry, later groups or coverage audit ran in this attempt. Instrumented and ordinary build results are reported separately. The PR will record subsequent results and final review.

## 2026-12-23 · Second candidate passed locally and failed CI pressure testing

`cand02` (`a4b8e141b3adc3afe120e837a00739da1eb45ded`) passed 1,577/1,577 locally. Checks verified 881 evidence files and confirmed that 86 distinct processes exited on signal 9. [Ubuntu CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51181153978) passed 34/34 reopen, 1,382/1,382 regular and 155/156 pressure tests. Lock loss did not run. The macOS job was cancelled.

The previously failing fixture case passed. In normal mode, `business_first_below_h` reused a recovery threshold set from an earlier sample. Free space at the recovery probe exceeded that threshold by 151,552 bytes. The `F < H` precondition no longer held and the probe succeeded. The revised test will set the threshold and verify the decision against the same frame’s actual sample. Revalidation is pending.

## 2026-12-23 · Pressure failure on the first candidate

Local `cand01` (`15e953bd99d35d99e043de11138333e3cc3a3a69`) passed 34/34 reopen, 1,382/1,382 regular and 155/156 same-disk pressure tests. The failure stopped the run before lock loss. The business-first fixture case `evidence_business_first_c_fixture_wp04` failed the `filtered rows` assertion on an authorized read of append records. [CI on the same commit](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51179344971) reproduced the failure on Ubuntu. The matrix cancelled the macOS job.

A low-space preflight refusal left an earlier volume unsealed. The reader rejected it before checking the successor, hiding valid later records. The fix changes only [volume reading](../../../src/trace/volume.rs). An intermediate unsealed volume must validate frame by frame to the end of the file, with matching successor sequence and predecessor digest. Under f117 only a partial frame after the final verified pinned prefix can be ignored. The historical gap remains. Recheck the failing case and the partial-frame and corrupted-footer controls on the revised candidate. The PR will record the final verdict.

## 2026-12-23 · First full run and targeted verification

**`full01` failed at 1,550/1,551. The revised lock-loss suite passed 5/5.** These runs used different development snapshots. Run IDs and digest prefixes of private `source.sha256` manifests identify the evidence below. Raw logs, paths and identities stay private. [PR #28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28) will record the exact candidate SHA, coverage reconciliation, independent review and CI results on both platforms.

### First failure and recovery evidence

- `full01` (`3c0960ec5cd1`) ran the four groups below in order from a fresh build directory on macOS arm64 with Rust 1.97.1. Reopen passed 34/34, regular tests 1,357/1,357, same-disk pressure 156/156 and lock loss 3/4. Checks covered 396 source files, 869 evidence files and every executed name, with no omissions, duplicates or ignored tests. Deduplicating by case and process yielded 79 signal-9 kills from 77 parsed records and two separately checked queue witnesses. Only four system cases sampled actual free space on the same disk, covering both recovery orders in normal and fixture modes. All six boundary observations met `F − W = L` without exhausting the disk.
- d03 lost ownership after transaction installation and before commit. The ownership check returned `Stopped`. The old assertion accepted only `Domain` or `Unknown`. The run exited with code 101 before this case checked cold reopen. In isolation, `lockfix01` (`ecea7e91d9bd`) ran `cargo test --locked --lib -- tests_lockloss:: --test-threads=1 --show-output`. Five witnesses covered lock loss and reopen. The revision added loss before installation and retained rollback after installation before commit. Both stopped writes and allowed reentry after confirming the original key absent. Loss after commit before receipt delivery returned `Unknown` and recovered the original receipt on reopen.
- In that full run 1,191 inventory rows mapped to successful executions, one failed and 43 lacked a named case or had scope restrictions. Both endpoints passed on 538 of 567 pairing rows. All endpoints passed for 454 of 482 targets. b16.1 remained `UNKNOWN`. Endpoint results alone cannot establish independent flips, legal transition coverage or success on all nine system paths.

### Subsequent package evidence and field differences

- **Observation.** `gemC106` (`8e6524277a4c`) passed 194/194 observation tests and captured seven kill witnesses. c12 checked rejection of stale dependencies. Content revision stays at 1, so no historical revision change occurred. c14 checked the domain triple and loss of a single view’s identity map. f117 failed first in `gemF14` and passed on the same version on rerun. No partial frame was captured then. A later case paused a real append midway through a frame. The frozen prefix remained readable, later content appeared only in a fresh view and a damaged footer still caused rejection.
- **Storage and logs.** `remA101` (`8b19b649de71`) passed 108/108. Sealing, cold reopen and queue stop progressed with a full stderr pipe and an open reader. a06 identified the missing-table rejection point. Literal counts in that run established neither the exact set difference nor recovery of the original domain. `remB2301` (`fd37f2589656`) passed 347/347, adding subject and generation binding checks for list, body and sync cursors. Single-field checks at the internal validation port did not perform a live restore, takeover or content revision change. No separate pass was assigned to the b05 filter and last key or b11 event number reuse.
- **Fields.** `gemF16`, `gemF17`, `gemF18` and the earlier `gemF07` provide cross-run inventory only. Of 1,228 distinct variants, 911 matched executions, 276 were classified as constraints and 41 remained open, including 39 unverified items and two `PRODUCT_DIFF` findings. f105 checked rejection of identifiers of the wrong kind in both keyed and unkeyed frames.
- **Compatibility pending review.** Hosts can still supply strings. [Internal ports](../../../src/application.rs) distinguish command keys, correlations and sources through [`CommandId`, `CorrelationId` and `SourceId`](../../../src/types.rs). If a host strips the type tag and redeclares the same bytes as a new command key or correlation, the entry point does not dynamically reject the text based on its former kind. Database and host formats remain unchanged. Rejecting UUID shapes would exclude legitimate values. Probing for object existence could disclose hidden state. The `wrong_id_type` variants of f019 and f054 require rejection. Both retain `PRODUCT_DIFF` pending review. Checks on existing receipt or call bindings cannot resolve these first-input differences. `idscope-compile01` only compiled and listed tests.

## 2026-12-23 · Integration of the remaining packages

**Master accepted D0–D5 and approved continuing #12.** The published demonstration commit was `23a2a33a14795d38a3c304de6971fc7afd258de4`. This section records subsequent package-level troubleshooting. Full validation, independent review and CI on both platforms remain open for a single candidate. Each finding below applies only to its own version.

Codex coordinates and checks the work without writing cases. Claude Code independently authored the first tests. When its quota ran out, Master assigned revisions and additional tests to Gemini. The coordinator used `gemini-app-cli` with an isolated copy. When folder selection could not be confirmed, the coordinator checked existing sessions before dispatching through the app interface. Integration subagents checked file digests, imported the tests unchanged and built and ran each package. The first failure went back to the relevant author. Implementation subagents fixed product defects. The [independent review sequence](../../../workflows/review.md) remains unchanged.

### First failures, corrections and limits of the results

These IDs identify private development snapshots. Parentheses contain SHA-256 prefixes of each `source.sha256` manifest. Package runs repeat the demonstration. The table reports only the stated scopes. Do not sum passes across snapshots.

| Evidence ID | Outcome and disposition |
|---|---|
| `gemB23run01` → `gemABrun01` (`2c4f073117f0`) | b08 exited with code 86 after reaching the cut. Waiting in the parent closed standard input early and raced the kill. The first error was preserved despite a passing rerun on the same version. Log and paging tests now keep the pipe open through reaping. The demonstration, storage, withdrawal, log and paging runs passed 466/466, including signal 9 for b08. a17 requires both tickets before the first commit and checks the winner against commit witnesses. |
| `regAB01` (`f63eb0e33539`) | Demonstration, storage and paging passed 261/261. Additional cut records for eight storage and five paging kills confirmed 13 separate children, signal 9 and reaping. Including 16 demonstration kills, deduplication by case and PID gave 29. |
| `gemA205` (`49c84017092e`) | Backup passed 62/62 and damage 7/7. Checks covered interruption before publication, integrity of concurrent appends, cold lookup and idempotent replay. An earlier case expected an alert to disappear after a direct read found a missing object. After correction, `Handle` and `Queue` share alerts by source and role across reopen in both directions. Outstanding faults retain the cause with `Unknown` health. Lawful repair enters `Recovering`. Only an authorized read of a nonempty page of the same object clears the alert. |
| `gemA206` (`e14ffb82eb4c`) | The preceding CAS run passed 55/60. a25 injected on the first callback and affected text. All five corrected cases confirmed published text and injection on the second call for the attachment. CAS passed 60/60, with cold reopen verified for nine a23 kills. The a24 cross-device fault remains `NOT_TESTED`. The a25 short-write test injected an interruption and did not observe a kernel short write. |
| `gemD07` (`f7ba126e5a65`) | Queue passed 32/32 and diagnostics 77/77. Four lock-loss cases only compiled. A separate d04 check mistook a cursor key reset on the offline copy for a write to the active database. Verify the connections, destination path and purpose. |
| `gemC101` (`657931b9bf2c`) · `gemC201` (`d5cd3c2da646`) | Observation passed 181/187 and rotation 136/154. Findings concerned the first rejection after an uncertain commit, fragment digests, equal padding frames and queries after loss of writes. Test builds added `evidence_cutoff` and `witness_preflight` to check interleaving between fixing the upper bound and flushing, and to witness actual free space and write size for the same batch. |

A full terminal pipe could stall shutdown. Observation, WAL and connection retirement now use bounded `diagnostics::alert` to attempt delivery of redacted messages. Terminal messages may be lost and cannot establish commit or recovery. In `stderr01` (`a7c260251487`), the reopen group passed 32/32 and the regular group passed 519/525. Failures were in c09, c11, c18 and c19. That snapshot did not check progress with a full pipe and an open reader.

### Coverage reconciliation and reproduction

The 466 test entries in `gemABrun01` mapped to 460 inventory rows. Both endpoint tests passed for 240 of 567 pairing rows. The independent flip for b16.1 remains `UNKNOWN`. The 378 before-and-after pairs describe observation intervals only. Check legal transitions and independent effects separately. For each of the nine system paths verify the business outcome, forbidden effects, unrelated progress and recovery. Reconcile fields by actual variant ID. All eight tests in `gemF08` passed. Of 426 field rows, 367 ran, 51 had constraints and eight lacked coverage. Cases that failed while constructing out-of-range numbers in other suites did not reach production code.

The [coverage tool](../../../tools/wp04_coverage.py) now matches exact source paths. An earlier rehearsal matched dependencies by the `src/lib.rs` suffix. The two exports agreed after excluding 3,305 extra lines. Missing LLVM branch records are reported as unavailable. Combine execution, LLVM and per-test probe evidence only when the commit, sources and full test inventory agree.

The [crate root](../../../src/lib.rs) registers the original suite and 18 new suites. To reproduce the complete candidate run, use a clean checkout in a writable isolated development directory. Run no other fault experiments concurrently. The commands follow the [CI](../../../.github/workflows/rust.yml) grouping and add `--show-output` to retain row-level evidence from passing cases. Require at least one execution per group and check the four groups against the listing for missing, duplicate and ignored tests. Keep the run directory and logs private. Preserve each failed run and use a fresh run after fixes.

```sh
set -eu
umask 077
export WP04_CANDIDATE="$(git rev-parse HEAD)"
export WP04_RUN="wp04-$(date -u +%Y%m%dT%H%M%SZ)-$$"
work="$(mktemp -d "$PWD/../$WP04_RUN.XXXXXXXX")"
export TMPDIR="$work/tmp" WP04_TEST_ROOT="$work/domains"
export WP04_EVIDENCE_DIR="$work/evidence" CARGO_TARGET_DIR="$work/target"
mkdir "$TMPDIR" "$WP04_TEST_ROOT" "$WP04_EVIDENCE_DIR"
cargo build --locked
cargo test --locked --no-run --message-format=short
cargo test --locked --lib -- --list > "$work/list"
test -s src/tests_pressure.rs
test -s src/tests_lockloss.rs
for file in src/tests.rs src/tests_*.rs; do
  grep -q "^$(basename "$file" .rs)::.*: test$" "$work/list"
done
cargo test --locked -- tests:: _a22_ _a20_ _a14_ _b01_ \
  --skip tests_pressure:: --skip tests_lockloss:: --show-output > "$work/reopen.log" 2>&1
cargo test --locked -- --skip tests:: --skip _a22_ --skip _a20_ --skip _a14_ --skip _b01_ \
  --skip tests_pressure:: --skip tests_lockloss:: --show-output > "$work/other.log" 2>&1
cargo test --locked -- tests_pressure:: --skip tests_lockloss:: \
  --show-output --test-threads=1 > "$work/pressure.log" 2>&1
cargo test --locked -- tests_lockloss:: \
  --show-output --test-threads=1 > "$work/lockloss.log" 2>&1
```

## 2026-12-23 · Initial integration snapshots

The following records predate the change of independent test author. The first failures are preserved here. Later results appear above.

### Production paths and corrections

- **A · Storage and recovery.** The [file layer](../../../src/files.rs) uses `File::try_lock`. Startup checks the [active pointer](../../../src/marker.rs), WAL and domain identity. Publish and verify whole CAS objects outside the installation transaction, then recheck the original key, access and references inside it. An uncertainty marker only guards against unsafe writes. Recheck the key on reopen. Verify the entire [backup](../../../src/backup.rs) offline without activating the copy as a writable domain.
- **B · Logs and fields.** The [log](../../../src/log.rs) authorizes Main, Task and System separately and links earlier events within the domain. Initial runs exposed access to derived content despite missing upstream originals, gaps in revocation checks and acceptance of incomplete pages with recomputed digests. Changes check dependency bytes, current rights and page member structure. [Inputs and calls](../../../src/log/original.rs) bind distinct types to committed sources, preserve originals and verify session, event and correlation on installation and cold open. WP05 owns sending and reconciliation.
- **C · Observation.** The [trace entry](../../../src/trace.rs) distinguishes normal and isolated fixture modes and checks recording and observation permissions separately. An unsealed active volume initially counted as lost. All 156 pressure cases stopped at the initial control. The revision distinguishes a verifiable active prefix from an unwitnessed tail. Unproven ranges remain `UNKNOWN`. Sealing renames a volume, so its identity and contents need verification when the old path disappears.
- **D · Queue and diagnostics.** Corrections and withdrawals share a [single-writer queue](../../../src/queue.rs). [Diagnostics](../../../src/diagnostics.rs) track damage by source and object role. Clearing an alert after repair requires an authorized, nonempty read of the same object. The existing serial cases establish neither overlap nor alert clearance.

### Isolated reruns and open findings

Initial integration temporarily registered test modules in separate work-in-progress snapshots on macOS arm64 with Rust 1.97.1. The first build failed with `E0583` because `queue` was registered before its file landed. Later field integration errors `E0046` and `E0061` cleared once the interfaces were connected. SHA-256 prefixes identify the private source manifests. Denominators use the outermost test process summary for each suite. Suites overlap and cannot be summed.

| Run and manifest digest | Passed / run | Evidence and follow-up |
|---|---:|---|
| A-return-02 · `5e8c2d33461e` | 30/30 | Registered suite, 198 evidence files, 569 assertions. Of 16 kills, 6 preceded commit, 6 followed commit before receipt delivery and 4 followed receipt delivery. Separate extensions had a shadowed function (`E0618`) and an attempt to copy an offline database into the active domain (`Domain`). |
| B-return-01 · `97196d61dc25` | 307/314 | Withdrawal 38/38, log 130/133, paging 139/143. Sharing Store across threads prevented a17 from compiling (`E0277`), excluding nine cases. Seven failures including terminal withdrawal, cross-stream references and paging went back for investigation. |
| C-02 · `49f50e8e45b4` | 384/489 | Authorization 180/187, rotation 77/146, pressure 127/156. The initial debug rotation run timed out at 150 seconds and was rerun with optimizations. Name collisions, frame lengths and recovery ordering need investigation. All four evidence system variants failed. |
| D-return-01 · `38e900dfddb2` | 160/163 | Only the registered suite and log tests reran, reproducing the three B log failures. The new queue paths still need independent cases. |

A and B used `cargo test --locked --lib -- --test-threads=1`. D added `--offline`. C ran `cargo test --locked --release --lib <filter> -- --test-threads=1 --nocapture` with `tests_trace::`, `tests_rotation::` and `tests_pressure::` in order. D passed `cargo build --offline --locked --lib --release` and `cargo clippy --offline --locked --lib -- -D warnings`.

The initial audit found no complete test-name match for 332 of 1,235 inventory rows. Another 1,228 field variants need verification. Even matched cases included expected values copied from actual results and fixtures without isolated authorization. Track executed checks, static constraints, disabled chunking and gaps separately. Independent condition flips and the [nine system paths](../../architecture/acceptance/system-tests.en.md) require their own evidence.

[CI](../../../.github/workflows/rust.yml) runs reopen first and other regular cases second, then same-disk pressure and lock loss separately on a single thread. The first YAML parse failed. Commands containing colons moved to block scalars. In an isolated rehearsal the registration check correctly blocked the missing lock-loss module. Separate commands ran 30/30 reopen cases and zero regular cases. The full candidate still needs proof that the four groups cover every test once with none ignored, and results on both platforms for the same commit.

## 2026-12-23 · Master approved implementation

Master approved both proposals in reviewed version `9b09443` and specified that killing the process suffices for fault-cut acceptance. The plan and cases retain their reviewed wording. The following decisions govern this round.

- The demonstration revokes and restores read access through a minimal in-process management entry. Under N1 and N2, persist grants in the same domain SQLite database, include them in its backup and advance grant revisions independently. Establish grants on each copy through production entries.
- The host witnesses each cut, kills the process, then checks the original key after a cold open. The later a22 matrix uses four probes at each of three cuts. This supersedes the physical power-loss requirements in F1, D6 and N6. Evaluate the second checkbox in #12 using process-kill evidence. Actual power loss remains untested and no power recovery claim follows.
- WP05 still requires A/B interfaces, full process-level `reopen`, originals and paging to pass before starting. C must pass before WP05 acceptance.

Codex coordinates and accepts the work. Separate subagents handle project setup, toolchain and minimal CI, and the Rust demonstration path. Claude Code wrote the demonstration tests independently. An integration subagent built and tested a clean archive and verified the raw evidence. D0–D5 passed locally and Master was notified.

## Demonstration results · 2026-12-23

**16/16 passed. All eight kills confirmed signal 9.** Three occurred before commit and five after commit before receipt delivery. Independent primary review returned `PASS_PENDING_CI`. Remote CI was pending at demonstration review. Work continues on #12.

The approved plan `9b094435ce51e61fa421d7e928bf12ccfc7a02fd` and the tested and reviewed commit `c18fb935b8d3b0359f924bf5b943c0bf902e2020` remain local. The publication branch `codex/issue12-wp04-demo` starts at the above `main` base. Its commit `542c5962cb0e827c855f9bcd06c183fe6e74bb7c` shares Git tree `c60da7de8a2a4f0aef197de8cef1335bcd193da5` with the tested commit. The subsequent record update changes only the two records and their index.

The [production entries](../../../src/lib.rs) use `Store::create` for initialization and `Store::open` for cold open. The [application layer](../../../src/application.rs) binds identity with `Store::authenticate`. D0 control and D1–D3 interruptions use isolated directories and exercise `Handle::append`, `receipt` and `recover`. D1 and D4 use `set_read` to verify current access and persistent revocation. D1 and D5 check UTF-8 paging via `read`. D1 also checks the binary via `attachment`. The [cases](https://github.com/ExplodeCode6324/secretary-rust-core/blob/542c5962cb0e827c855f9bcd06c183fe6e74bb7c/src/tests.rs) synchronize on [test-only probes](https://github.com/ExplodeCode6324/secretary-rust-core/blob/542c5962cb0e827c855f9bcd06c183fe6e74bb7c/src/probe.rs). The [host](https://github.com/ExplodeCode6324/secretary-rust-core/blob/542c5962cb0e827c855f9bcd06c183fe6e74bb7c/src/tests/support.rs) confirms the kill before reopening.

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

agy raised three additional points. A/D will examine precommit `visible` observations from redundant lookup during installation and explicitly attempt new writes and key changes during uncertainty to verify rejection. B will extend the single-grant-per-source `read_grants` model and distinguish temporary loss of access from status disclosure after withdrawal.

Only `a14.1`, `a20.1`, `b01.1`, `b01.2` and `b01.4` exercised both templates. Independent flips of source conditions remain unverified. Full process-level `reopen`, the other eight system paths and remaining A/B/C/D cases are outstanding. Linux-specific paths were neither compiled nor exercised locally. [CI](../../../.github/workflows/rust.yml) configures builds and tests on two platforms. Formatting and Clippy ran locally only.

## Assignments and delivery at the planning stage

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
