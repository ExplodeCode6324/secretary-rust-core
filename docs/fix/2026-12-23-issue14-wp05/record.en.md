# WP05 · Plan review and execution record

[中文](record.zh-CN.md) · [#14](https://github.com/ExplodeCode6324/secretary-rust-core/issues/14) · [Frozen plan](plan.en.md) · [Test expectations](cases.en.md) · [Route](route.en.md) · [Interfaces](interfaces.en.md) · [Coverage and handoff](coverage.en.md)

**2026-12-24. Master approved implementation.** Trial commit `8a358cc9` passed K0 and live K1 steps 1–8. A 4C development build passed steps 9–13 by reusing the saved trial result in network-disabled copies. The [branch PR](https://github.com/ExplodeCode6324/secretary-rust-core/pulls?q=is%3Apr+head%3Acodex%2Fissue14-wp05-provider+base%3Amain) tracks final candidate checks and review separately. The frozen documents retain their review-time status. The route update governs protocol and metering. The latest decision below governs live authorization.

## Scope and evidence

- Claimed #14 in `ExplodeCode6324/secretary-rust-core`. The first `git ls-remote` returned `SSL_ERROR_SYSCALL`. A check with `gh api repos/ExplodeCode6324/secretary-rust-core/branches/main` confirmed the remote matched local HEAD and origin/main at `be9e3276d954d23bc32a1ebc5d7506cc7112022c`. Created `codex/issue14-wp05-provider` there, targeting `main`.
- Master assigned coordination and acceptance to Codex. Subagents checked interfaces, drafted the plan, verified the documents and froze the revisions. A separate Claude Code session froze expectations before writing the cases. In each [review](../../../workflows/review.md), a fresh read-only Claude Code session provided advice first. The independent local agy reviewer knew who wrote the cases. Its independent assessment was saved before it received the advice, checked each item and issued the integrated verdict.
- Checks covered the [revision cited by #14](https://github.com/ExplodeCode6324/secretary-rust-core/tree/053c49e1215ea3330c5773de68d70796cb2ba7db/docs/architecture/acceptance), both handoff comments, current [ownership](../../architecture/acceptance/routes.md), [risk tiers](../../../workflows/testing.md), WP04 storage, logs, queue, permissions and related regressions. The scope included 24 first-acceptance families, three carryovers and five cross-module reruns. Checks of both plan and case translations, the index, relative links, tables, IDs, inline identifiers and `git diff --check` found no broken links or inconsistent bilingual criteria. Template and pairing counts only locate risks.

## Review rounds

1. `a9051ee33852c0f9ca29c6a918d0ee727e9fe088`, `CHANGES_REQUIRED`. Of eight advisories, items 2, 4, 5 and 7 were accepted. A local unknown commit stops writes across its domain, while remote uncertainty isolates the attempt. The revision fixed v2 writes and version boundary regressions, assigned backup ownership and blocked repeat dispatch before intent commit. Items 1, 3, 6 and 8 were partly accepted. Existing events supply history originals. The original-record API stays, with reuse only through the Call slot. The revision clarified independent grants on one connection and shared equivalent cuts. Endpoint capability verification still awaited approval at that point.
2. `76b9bc4288d8c0ff465e2e6d57f8b397685aea97`, `PASS_PENDING_CI`. Review of the four revised documents and affected source closed all first-round blockers. Source revocation uses existing read permissions. Package 3 delivers K1 steps 1–8 first. Package 4C uses the saved result for steps 9–13 with no extra intent, attempt, debit or outbound request. Revisions also covered a38, c29, first-step renewal and cumulative usage per metric. The two incremental advisories informed the trial boundary and backup transition below.

The GitHub privacy address replaced the original email before publication. The two reviewed commits correspond to `4aac2a262c9c9509baa078e0ed66a176941581ef` and `60b6e07798cd8f3d9977a17df97bd12d2be74122`, respectively. Each pair has an identical Git tree, with prefixes `5237bbbd` and `19ef9cf3`.

## Conditions after approval

- Package 0 records the backup transition before 1A. Prefer upgrading the v2 manifest, validation and version regressions together, keeping non-Call backup regressions green. Block backup and collection in domains with Call records or references until 4S verifies reference closure, permissions, collection and repair. Never mix versions. If all backups are temporarily disabled, list each expected failing test, how to record it and its 4S recovery check.
- Package 0 records files and functions from a01 dispatch through both cold opens, including `backup::validate`, encoding, decoding, wire inspection, stream persistence and metering. Aim to complete these paths in 1A–1C. Packages 4C/4T test irreversible withdrawal only in another controlled domain or independent copy. Record the choice and leave the original domain intact with zero outbound requests.

## 2026-12-24 · Master’s decisions and delivery scope

1. Use DeepSeek Flash via the OpenCode API by default. After the first P1 failure, Master lifted budget and run-count limits on necessary diagnostics and retesting, including fresh lookups and live verification of the package 5 candidate. Notify Master if OpenCode runs out of quota. Per-run safeguards remain in force. Verify K0 first, run one P1 and at most one generation per live trial domain and stop if evidence is missing. Check revised paths, authentication and format first. Preserve the first error and avoid legacy routes. Reconcile only the original attempt when delivery is uncertain.
2. Verify process interruption using host-witnessed cuts, SIGKILL and two cold opens. Physical power loss remains `NOT_TESTED`. Notify Master for hands-on acceptance when the live trial makes this possible. The frozen plan tracks live unsaved fragment capture, turn and tool integration and a18 asynchronous consumer ownership.

## OpenCode incremental review

In both rounds, a separate read-only Claude Code session advised first. Local agy saved its own assessment before considering the advice. SHA-256 prefixes below identify the English and Chinese route files, then the English and Chinese interface files. Review checked bilingual documents, links and criteria against `76b9bc4`, the architecture contracts and package 0 conditions. It excluded the implementation in progress and live gateway behavior.

- `3cf4906a` / `4dfd5a76` / `50ebbc26` / `588ff0b3`, `CHANGES_REQUIRED`. The revision identified the direct Messages criteria replaced by section, avoiding unstable line references. It specified P1 capability precedence, streaming usage controls and expiry sources, limited P2 acceptance to five plain-text messages and defined conflicting or missing final metrics. It also clarified both fixed targets, the source for disabling thinking and returned model aliases.
- `d26b6958` / `602b9765` / `cecb609c` / `bd8b8fee`, `PASS_PENDING_CI`. All three blockers closed. Generic metering retains increments and sparse snapshots. Chat streams merge equal leaf values without addition, with `cache_write=Unsupported`. Identity changes within one stream conflict. Entirely absent identities stay `UNKNOWN`. K0 checks fixed targets, test-only loopback, trusted placement, freshness, SSE comments and rejection of empty content. The public catalogue cannot prove live structure or receiver counts.

## Implementation and verification before the trial

Separate subagents handled 1A (storage, originals and replanning within a slot), 1B (OpenCode codec and transport) and 1C (host, single-writer queue and observation). Independent Claude Code sessions started 1T. After reaching the quota, Gemini App wrote stream tests and revised trial and catalogue cases in isolated copies, then took over 4T. Other subagents integrated and ran the checks. The [interfaces](interfaces.en.md) retain backup regressions for domains without Calls. [WP04 a04](../../architecture/acceptance/decisions/WP04-A.en.md) allows a lower writer floor when the other versions are compatible. Under this round’s single approved writable combination `2/2/1/2/2`, changing only `writer_floor=1` in a v2 marker creates an incompatible mix and blocks writing.

These interim worktree checks share the `76b9bc4` baseline. Inputs differed by batch, so the results cannot be pooled into a candidate score. SHA-256 prefixes identify private manifests. Runs used macOS arm64 and Rust 1.97.1. Commands included `cargo clippy --locked --offline --lib -- -D warnings` and `cargo test --offline --locked --lib -- <filter> --test-threads=1`.

| Manifest | Entry points and outcomes |
|---|---|
| `d3e5aca0` | First run 293/296. Capability expiry beyond the signed range was accepted, d04 expected obsolete TLS dependencies, and the missing-table case checked WAL after read-only inspection. Fixes addressed expiry validation, dependency checks and evidence order. Backup, field A and diagnostic groups passed. |
| `d2f96e97` | d04 7/7, missing table 1/1. `tests_call::` 30/32. b07 expected an oversized body to encode, and b31 expected a read after revocation. C2 receiver counts at the four forced exits were 0/0/1/1. The index incorrectly said WP04 and used old expectations. Preserve originals, rerun after correction and exclude this batch from WP05 release evidence. |
| `bd13c410` | `tests_call_catalog::` and `tests_call_wire::` each 11/11, d04 7/7. `tests_call::` 32/36. After extending replanning, b31 failed on input withdrawal, layout drift, revocation and source withdrawal. Returned for checks of unrelated progress, replacement body, replay and read permissions. |
| `44bce319` | E15 used two real builds, `be9e3276` and 30 new inputs. Each created a domain, wrote data, backed up, reopened and checked its receipt. Both rejected the other format for writing at inspection. All 12 cross-version open, create, activation and collection attempts returned `Err(Domain)`. File inventories and digests remained unchanged at each step. |
| `94e81fa9` | In an isolated copy, 15 controls passed and 18/18 single mutations hit their expected assertions. Five covered d04 and 13 covered versions, backups and missing tables. Sixteen built separately. Two used a prebuilt scanner on the modified dependency manifest and lockfile. All 57 input digests matched after restoration. An incomplete script and a build failure during parallel edits were excluded. |

## 2026-12-24 · K0 and live K1

**K0 passed.** An independent executor verified each file in an isolated archive of `8a358cc9508dbc77d9ecad59756a5a6929ca70b7` and used only synthetic credentials and loopback. The 76 Call, 7 d04 and 278 v2 tests yielded 361 passes and zero failures. One manual live case remained ignored. The audit checked all 36 WP05 indices and 1,169 assertions. Manifest digest prefix `63d0c88aaf469a0f`.

- b07 checked `U=12976` directly. With `E=530` fixed end to end, budgets 531/530/529 gave pass, pass and refusal, then success after shrinking. This proves relative boundaries only. The test did not send literal 12975/12976/12977 inputs.
- C2 witnessed SIGKILL before intent, after intent before transfer, after receipt before saving and after saving before acknowledgement. Controlled arrivals were 0/0/1/1, cold states `Prepared/Uncertain/Uncertain/Saved`, debits 0/1/1/1. Reconcile the original attempt on uncertainty and reuse saved results. Physical power loss remains `NOT_TESTED`.
- Master was notified that the controlled case can be run manually. The rehearsal passed 30 checks, with two cold opens independently verified. The command below runs on loopback only.

```sh
cargo test --offline --locked --lib -- tests_call_live::t02_02_send_save_cut_a01_save_rehearsal_after_save_c_normal_wp05 --exact
```

**First K1 failure.** The same build targeted OpenCode `deepseek-v4.1-flash` at 06:07:18–24 HKT. One local pre-call event for P1 `GET /inference/v1/models` preceded `Transport`. No usable catalogue arrived. The revised path, Bearer and Accept were checked. That run ended without rerouting or retry. The isolated domain and first failure receipt were retained, digest prefix `07038b23838ab5e1`.

Generation POSTs, intents, attempts, debits and saves were all zero. Read-only offline inspection confirmed SQLite integrity, an unchanged database digest and empty Call receipts, references and sources. A pre-call event cannot prove delivery. Upstream receipt count, HTTP status, served model, usage and cost remain `UNKNOWN`. Finer transport diagnostics added later cannot establish the cause retrospectively.

**K1 steps 1–8 passed.** Separate diagnostics verified TLS and retrieved 117 catalogue entries from the same endpoint. At 07:04:30–33 HKT the same build ran the [manual a01 test](../../../tests/unit/tests_call_live.rs) `tests_call_live::t02_02_send_save_cut_a01_save_live_after_save_l_normal_wp05` in a fresh isolated domain. P1 confirmed a unique target match. P2 sent one `POST /inference/openai/v1/chat/completions` with the five frozen plain-text messages. One attempt consumed one debit. The host witnessed SIGKILL after save commit and before acknowledgement. Both cold opens reused the original slot with zero new intents, attempts, debits or outbound requests. Unrelated work U used loopback only.

The response ended with `End`. Reported token counts were 69 input, 12 output, 0 cache reads and 0 reasoning. The gateway quoted a cost. Final settlement and gateway receipt count remain `UNKNOWN`. The run recorded 27 passes, 4 notes and those 2 unknowns. Sealed receipt digest prefix `a2adedb16677442a`. Master was notified to inspect the trial. The interactive client belongs to [WP07 #17](https://github.com/ExplodeCode6324/secretary-rust-core/issues/17).

## Package 4 · Assignments and preliminary checks

- [4A](../../../src/sqlite/call/recovery.rs) added expiry, renewal, suspension, cancellation, late results and original-attempt reconciliation. Only confirmed non-acceptance permits retry. OpenCode declares neither lookup nor cancellation, so no such requests go to it. [4B](../../../src/call/provider.rs) checks budgets, tool pairing and transport, logging only sanitized error categories.
- [4S](../../../src/backup.rs) restored whole-object backups with Calls, reverse reference checks, retention during collection and restricted repair. [4C](../../../src/trace/output.rs) added separate observation and output grants, per-page source checks and saved result reuse. Unsaved fragments used synthetic input only.
- [Tracing](../../../src/trace.rs) added transfer stages, first failure class, retry parent and producer ordinal. Incomplete source evidence restricts disclosure. Before retaining a response, the [transport](../../../src/call/transport.rs) screens for credential echoes across content, reasoning and tool arguments reassembled by channel. It also checks escaped and nested JSON and HTTP error streams.
- Gemini App CLI independently wrote and revised 4T. The integration agent handled wiring, compilation fixes and CI registration. Separate executors ran the tests. The single-thread command used filters `tests_call::recovery::`, `tests_call_backup::`, `tests_call_budget::` and `tests_static::`. Output ran under `tests_call_output:: --skip tests_lockloss::` and separately `tests_call_output::tests_lockloss::`. The following snapshots cover different working trees. They cannot be added or treated as final candidate results.

| Snapshot | First failures and actions |
|---|---|
| Prior regressions `7b8cb166` | An isolated copy excluded 115 Call tests. All 1,682 library and 8 integration tests passed, including 157 pressure and 5 lock-loss library tests. |
| `first-pass` to `fix2` | Nine recovery names needed the `_wp05` suffix. Fixes covered the assumption that read-only status triggers expiry, negative remainder versus overflow, static checks matching network identifiers and backup history order. Separate reruns passed recovery 9/9, backup 10/10, budget 10/10 and static 7/7. |
| `output-first` to `gemcuts` | Output first passed 7/9. Correcting terminal withdrawal, independent grants, history pairs and ordinal tamper expectations yielded 12/12 ordinary and 1/1 isolated lock-loss passes. Expanded recovery passed 17/20. One case required send to win even when replanning won. Post-commit kills for control and renewal incorrectly assumed the released write hold persisted. |
| `system-first` · `1954c1f3` | `tests_call::system::` 12/13. The slow observer again returned `Unknown` after 10.12 seconds in isolation. A volume creation hook installed after startup could miss its event. The timeouts matched and the test never verified the hit. The four B03 arms verified `8448/0/0/512` cache reads respectively after cold open. |
| `gemc5` · `b53b7b5d` | 528/529. System 14/14 after draining startup events, checking the `half_frame` hook outside the queue deadline and bounding saturation. Trace recovery left authoritative writes stopped with no dispatch. d07 built history from both paged lists. d06 used synthetic checks only. Static checks omitted private field `Transmission.facts`. |
| `gemrace2` · `9e4840b3` | Recovery 20/21. All three d01 cuts and forced exits before and after renewal and control commits passed. The a37 expectations for both release orders missed the `finish_drop` evidence. |
| `gemhard5` · `d9efa3ad` | 51/55. Recovery 21/21 and static 7/7 after correcting the evidence baseline, checking actual d03 requests and attempt IDs and adding positive and negative field checks. Echo cases blocked saving. Budget 10/12 and output 13/15. All four failures reproduced. They involved mismatched history prefixes, different test and writer clocks, treating 429 as confirmed non-acceptance and treating revoked access as unsupported. |
| `gemhard6` · `db8278a3` | 27/28. Aligned history and clocks, required confirmed non-acceptance for retry and separated revocation from missing steps. Output 16/16, budget 11/12. At line 2150 of this [long-history test](../../../tests/unit/tests_call_budget.rs) snapshot, a request assumed to be the same size was five bytes shorter, allowing replanning. A wrong WAL filename invalidated this run’s space measurements. |
| `gemhard7` · `eb1468cc` | `tests_call_budget::` with `--nocapture` passed 12/12. After `400 context_length_exceeded`, the test checked that the wire had not shrunk and the output limit was unchanged. Replanning returned `Conflict`. Shortening history led to `Saved`. The test now reads `core.sqlite3-wal`. |

### Long-history loopback measurements

One controlled sample from `plan_adapter2_long_history_prefix_comparison_c_normal_wp05` matched all four received bodies to their frozen bytes. The left and right requests shared six history pairs. The stable portion ended at byte 3865. The first difference at offset 3917 fell within the dynamic trusted block. Synthetic responses reported unknown cache reads on the left and 900 on the right, with 1200 input and 16 output tokens on the right.

| Request | Received B | Send start to completion μs | Send return to completion μs | WAL change B | CAS change B |
|---|---:|---:|---:|---:|---:|
| Left | 4106 | 31228 | 26761 | 214272 | 12014 |
| Right | 4101 | 29709 | 25276 | 210120 | 11742 |
| Capacity refusal | 4110 | 25668 | 21235 | 210120 | 10927 |
| Shortened | 3048 | 24983 | 19254 | 226600 | 8498 |

Completion means return from `finish_call`. Space changes use logical file sizes and include preparation or replanning. Only presence flags record the first byte and first visible output. Their timings, the exact last-frame time and subsequent tail latency remain `UNKNOWN`. This sample did not measure live performance or real cache hits.

## K1 steps 9–13 · Offline reuse of the live result

Snapshot `a8a86fb4` first checked read compatibility. All 28 original file digests were unchanged. The manual 4C entry `tests_call_live::t02_02_send_save_cut_a01_steps_9_to_13_offline_k1_copy_fixture_wp05` first expected empty results for readers q/g. Access was denied. After correcting the grant revision, the second run failed at step 11 on an invalidated view. Revoking output also invalidates undelivered views. The revised test checks that denial before requesting a new view.

At 07:41 HKT, `gemoffline6` (source manifest `70c35646`) passed the ordinary and terminal withdrawal cases on separate network-disabled copies. Private evidence manifest `a9038776` verified 129/129 entries. With live credentials removed, checks covered the pre-intent guard, default-off behavior, dual grants, five-page reuse, per-page sources and the set digest. Output, observation and source permissions were revoked and restored separately. Only the second copy underwent terminal withdrawal, after which reads stayed denied. The three Call tables, Call events and nine objects were unchanged, with zero new intents, attempts, debits or outbound requests. Inspected outputs showed no leaks. Live unsaved fragments, adoption and publication remain untested.

## Remaining verification and handoff

- Separate observation loss from authoritative storage write failure. On the latter, stop dispatch, preserve the failed copy, repair and cold-open, then verify the original key and effect before trying fresh work. See [coverage and handoff](coverage.en.md). The WP04-A a18 asynchronous consumer moves to [WP06 #16](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16). WP05-A a18 original-attempt verification stays here.
- Metering, layout, transport and cold-open paths have changed. Package 5 reruns K0 on a new commit, then verifies live behavior in a fresh isolated domain and slot after P1/P2 checks. It repeats f111 on network-disabled copies of that run’s saved result.
- Master requested a PR targeting `main` and completion of [CI](../../../.github/workflows/rust.yml). Record the final commit, independent review, CI and Master’s final decision on the PR. Merge is not authorized.
