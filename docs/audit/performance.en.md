# WP01 C · Budgets, calls and local costs

The [formal batch][rep] ran on 2026-12-16 to 17 in Hong Kong with Core [0fd78858][c] and runner [cb4e2158][m]. Source paths below are relative to these two directories. Pi 0.87.0, Node 22.22.0, PG 18.6. **Recalculated** results cover 216 work arms, 210 grader journals and 108 Secretary (S) native stores in the verified archive, including failed and invalid arms. **Measured** refers to the separate local synthetic probe. **Static** findings describe code paths. Remaining gaps are unknown. Percentiles use nearest rank. For verification use slots, events and storepack in sealed G/lib.py to resolve plan arms and check chains and objects. Group grader journals by frozen.json. Count disk bytes separately using original lengths of each store’s home/core/journal.jsonl and objects/ in manifest.json.

## P01 · Requests and service wait (recalculated)

Group capture.receipt by role and separate grader journals by frozen purpose. Each denominator includes all receipts for that role. Tokens, cost and timings use only HTTP 200 rows. Input includes cache reads and output includes reasoning. Times are p50/p95 milliseconds from start to first byte and finish, including local observation, checks, network and service wait. All rows reconcile with the [usage table][u].

| Role | 200 / receipts | Input | Cache read | Output | Reasoning | List USD | First byte | Elapsed |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| S Main | 5074/5092 | 183093084 | 163611136 | 851131 | 0 | 4.06467020 | 4128/8683 | 5415/11259 |
| S Task | 56/56 | 305090 | 272384 | 6438 | 0 | 0.00958588 | 3403/5646 | 4220/10351 |
| S summary | 488/489 | 4151383 | 239232 | 290287 | 0 | 0.81607995 | 4503/12667 | 9248/20669 |
| S extraction | 31/31 | 30988 | 0 | 885 | 0 | 0.00599895 | 3592/9880 | 4154/9939 |
| S alignment | 212/215 | 1179749 | 31872 | 59957 | 0 | 0.21630460 | 3998/7914 | 6941/13421 |
| ProkBot Main | 256/261 | 12742596 | 7339520 | 23119 | 0 | 0.98272050 | 6630/19209 | 7372/20022 |
| ProkBot extraction | 58/62 | 26357 | 1664 | 2514 | 0 | 0.00606378 | 4294/7725 | 5001/8483 |
| Hermes controls | 36/36 | 59880 | 0 | 34351 | 28412 | 0.05918520 | 2871/9747 | 9903/48276 |
| Hermes grade | 154/209 | 373345 | 16640 | 4559718 | 4337068 | 3.17562434 | 3303/6220 | 348643/561857 |

An additional 10 S and 1 ProkBot guard receipts lack a role. Usage is present for 6,365 of 6,462 receipts and unknown for 97. Among known records cache reads accounted for 86.96% and 57.49% of S and ProkBot input respectively and still occupied the window. Both cache-write fields report zero. Standard reasoning details are absent for 40 (35 S, 5 ProkBot). Go details report zero there. Known list cost is USD 9.33623340 and usage.cost sums to 0. Actual bills, charges for unknown requests and subscription allocation are unknown. The returned name was deepseek-v4.1-flash. Served revision is unknown.

As shares of S known totals, the three maintenance roles account for 731/5861 known requests, 2.84% of input, 29.05% of output and 20.31% of list cost (USD 1.03838350). Cumulative receipt time was 7004.041/39529.901 seconds. Summary and alignment retry tiers contributed 63 and 4 known calls respectively, with USD 0.09978569 already counted in the totals. Separate the 54 grade 503s, 1 idle timeout and 5 post-200 result validation failures from Core. Work and watch overlapped for part of their [recorded durations][st] of 55846.975 and 63162.605 seconds. Neither their sum nor the difference measures Core CPU. Pure service compute, first-token time and internal breakdown are unknown (runner formal/transport.ts 176–192, 295–367, 531).

## P02 · Window pressure (recalculated and static)

All 216 work plans use off-v1. Join S native request diagnostics by arm and seq, verify request digest, call ID and Context, then use the final model.payload estimate. All 5,880 matched records have catalog window 1,000,000, catalog output limit 384,000, effective window 300,000 and reasoning off with no separate reasoning reservation. Below are the 5,861 HTTP 200 records, all with safety margin 15,000. Slashes separate initial and retry tiers for budgets, median and maximum for estimates.

| S | Output reserve | Tools | Usable input | Final estimate | Peak actual input |
|---|---:|---:|---:|---:|---:|
| Main | 8192 | 4096 | 272712 | 49975/247648 | 127873 |
| Task | 4096 | 4096 | 276808 | 6114/15652 | 12857 |
| summary | 8192/16384 | 0 | 276808/268616 | 32327/47492 | 16258 |
| extraction | 4096 | 0 | 280904 | 3907/10486 | 3161 |
| alignment | 4096/8192 | 0 | 280904/276808 | 15133/108498 | 31515 |

- Main estimates already include unused World allowance (2995–5793). The median estimate/actual ratio is 1.24 for 3639 prefix usage estimates and 3.31 for 1435 conservative fallbacks. All 61 final estimates reaching 80% of usable input were fallbacks. The actual count was 0. Pre-send Context snapshots give 150 such cases. Arm 145 request 88 had snapshot 272708, final 226044, independent host estimate 76114 and actual 74038. Peak actual input came from arm 203 request 78, at 42.62% of the configured window. These cross sections do not establish eviction causes or cover oversized candidates never sent.
- Usable input deducts output, tools and safety from the window subject to the input cap. Target, normal and forced ratios are 30%, 60% and 80%. Triggers also depend on the projection and recovery state at decision time. See Core budget.ts 407–531, 751–800, main-loop.ts 981–1018 and runner v3/pair.ts 50–105, formal/wire.ts 116–149.
- ProkBot W16 reserved 4096 with 295904 usable, native approval cap 16000 and summary threshold 204000. Native input estimates are unknown. The host approximation fell below actual usage on all 256 successful Main calls (formal/prokbot/evidence.ts 30–50). All 245 Hermes grader requests enabled thinking at max effort. Neither max_tokens nor max_completion_tokens appeared. Native budget is unknown.
- [Round zero H][h] is a separate historical recalculation. S usage covered 4825/4851 calls with 4765 native matches (Main 3850, compaction 910, Task 5), peak estimate 369902, peak actual 110319 and configured window 1,000,000. For pi, usage covered 4560/4662, peak 100171, native budgets unknown. Different backfills and samples preclude estimating repair benefit from peak ratios.

## P03 · Retries after failure (historical observation, contract risk)

- **Recalculated.** S had 5950 ModelCalls by final state per ID. Among 5880 matched to diagnostics, 5861 were saved, 17 failed and 2 were interrupted. All 70 remaining calls failed, with 13 local 409s (10 FORMAL_RUNTIME_ERROR, 3 FORMAL_SECRETARY_CALL) and 57 empty-body 503s. All 57 began after the arm's error and last capture.receipt in 27 arms. Grouping by arm and logical_key gives 27 keys with 409→503→503 and one further key in arm 155 with 503→503→503. There were 28 second and 28 third attempts. Time from error to completion of the last 503 ranged from 12.154 to 24.747 seconds per arm, median 12.211 seconds. This interval can include other work. See arm 5 events 236–237, arm 76 events 511–512, arm 155 events 2433–2434 and subsequent native calls.
- **Source and attribution.** Runner formal/capture.ts 49–54, 106–116 converts failures to 409 and disables forwarding. Later requests can receive 503 before a record exists. Core model-retry.ts 73–111 classifies both codes as transient. transport.ts 522–548, 927–1018 allows up to three attempts. Ordering and code support local refusal. The exact gateway condition per attempt was unrecorded. These 57 had no new upstream reservations and do not count as provider 503s or confirmed resends. S work recorded only 8 upstream HTTP 503s.
- **Recovery and recommendation.** Native failures and first errors remain. Runner formal/transport.ts 150–167, 356–404 automatically retries a narrow set of proven pre-connection failures. No UNSENT appeared across 426 journals. S, ProkBot and grading had 19, 8 and 55 wire UNKNOWN results. Maintain quarantine pending reconciliation of service receipts and effects. WP02 should distinguish host termination, transient transport failure, unknown effects and semantic retries. WP03 should inject these three example sequences and verify termination suppresses automatic dispatch while preserving the first error and each attempt.

## P04 · Startup, persistence and backlog

**Recalculated across 108 arms.** From start to first secretary.boot took 6738/7259 ms (p50/p95), including 1228/1336 ms from native-initial to boot. That latter interval on second boot was 1410, 1418, 1166 and 4417 ms respectively for arms 97, 100, 101 and 169. Runner v3/secretary/index.ts 342–409 includes launching the child, confirming the service and checking anonymous access denial. Pure replay time and general restart success rates cannot be inferred.

| Recalculation | Denominator and result | Limits |
|---|---|---|
| Journal and CAS | 66803 transactions, 122228165 B. Native stores held 163206 objects, 2349897205 B. Per-arm CAS p50/p95 was 17376998/56387144 B | Deduplicate object names per store and count logical sealed file lengths. Diagnostic native-store only covered 113660 objects, 670415415 B. Excludes PG, filesystem overhead and workspaces |
| Dispatch evidence | 5892 unique ModelCall.request objects at 641852890 B and 5891 model.payload payload_ref objects at 576274819 B, together 51.84% of CAS | Follow mutation snapshots and events across all transactions. These preserve request context and final payload respectively (transport.ts 577–598, 805–853). Distinct semantics preclude dropping either on size alone |
| Context | 16456 CHECKPOINT snapshots at 362917201 B plus exclusive message reference lists at 137687242 B, together 21.30% of CAS. Separately 5950 MODEL_REQUEST snapshots | Excludes 56 shared lists. Distinct message objects referenced by all Contexts total 51754388 B. List length differs from original content length |
| Last states | 23 COMPLETE and 83 PENDING among 106 maintenance cycles (75 summary pending, 8 committed). All 31 extraction jobs succeeded. Separately 71 alignment sweeps IN_PROGRESS and 36 inputs CLAIMED | Last state per type and ID. Records can overlap and pending includes links to failures. Sums, eligibility, waiting time and sustained backlog rates cannot be inferred |

**Static.** Store retains current records and event indexes. A first payload-key lookup scans unindexed events and reads CAS. Reopen involves Python recovery, whole-journal transfer, frame validation and installation. Content deduplication still requires checking references and rebuilding lists and snapshots. PG search projection filters past its watermark and processes at most 100 frames per batch before committing progress (store.ts 142–170, 229–259, 360–381, 428–501, 1036–1052, 1195–1222, lock.py 49–99, memory-search.ts 402–577). Formal indexing times, retrieval latency, RAM trends, CPU, commit percentiles and sustained growth rates are unknown.

## P05 · Isolated measurements and trade-offs

[Probe](probe/README.md) · [Per-turn values](probe/times.jsonl)

P04's list and snapshot footprint affects checkpoint granularity. On 2026-12-20 a private temporary directory on Mac14,2, 16 GiB, macOS 15.8.2, Node 22.22.0 and Python 3.9.6 used the frozen source and lock with `npm ci --offline --ignore-scripts --no-fund --no-audit` and `node --import tsx perf.mts`. The first attempt hit MISSING_SESSION. Following host.ts 100–123, seed empty working memory and an idle session before rerunning in new stores. Run 256 rounds per store, retaining the latest 16 messages in the first and all in the second. Add one unique 1024-byte ASCII user body per round in a single loop. Left-pad each round number with x, set timestamp to 1700000000000 plus the round number and profile to test. Call buildContext in context.ts (MAIN, CHECKPOINT, 300000), Store.commit([context],[event]), then Store.read(raw_context) and compare every message. Close and reopen five times at each length and verify counts.

Rows use p50/p95 milliseconds for the last 16 rounds at each length (p95 is the maximum), with median reopen time. Marginal bytes use that exact round. Each original is 1078 B including its envelope. Checkpoint bytes cover remaining new CAS including list and snapshot. Total counts logical journal and CAS bytes.

| Retained / rounds | Build | Commit | Read | Reopen | Checkpoint B | Journal added B | Total B |
|---|---:|---:|---:|---:|---:|---:|---:|
| 16 / 16 | 58.22/73.53 | 5.31/35.10 | 0.51/1.38 | 75.36 | 9623 | 1843 | 139067 |
| 16 / 64 | 17.92/20.50 | 2.06/2.83 | 0.37/0.51 | 116.98 | 9623 | 1843 | 741179 |
| 16 / 256 | 16.74/21.85 | 1.93/5.03 | 0.31/0.87 | 185.27 | 9623 | 1847 | 3150255 |
| 16 / 16 | 14.63/19.74 | 1.03/3.34 | 0.17/0.66 | 63.40 | 9623 | 1843 | 139067 |
| 64 / 64 | 17.52/19.70 | 1.38/3.87 | 0.95/1.42 | 96.16 | 35064 | 1847 | 1364623 |
| 256 / 256 | 23.04/25.61 | 2.96/4.83 | 4.30/5.52 | 325.46 | 136825 | 1847 | 18478515 |

The first and last three rows represent separate stores. Build includes CAS writes. Commit measures only that call. Reopen includes the lock process. The first group includes cold-start noise. Process caches, background load and GC were uncontrolled. No model, indexing or concurrent writes ran. Reads cover one checkpoint. A 16-message cap simulates bounded context without testing evicted history recovery. At round 256 the full-history checkpoint added about 127 times the original bytes, showing amplification from repeated metadata. Relative transaction speed remains undecided.

**For decision.** WP02 should preserve atomic state/event boundaries, originals and full request proof. Prioritize comparing chunk reuse for request evidence, shared immutable prefixes and periodic full snapshots with bounded replay. WP03 should compare crash recovery byte for byte under the same load and measure cold reopen, whole turns, log paging, index lag, CPU, peak memory, long-run disk growth and maintenance benefit. For P02, record pre-trigger estimates, post-eviction payloads, actual receipts and rejection causes separately before tuning thresholds.

[c]: https://github.com/ExplodeCode6324/Secretary/tree/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src
[m]: https://github.com/ExplodeCode6324/secretary-benchmark/tree/cb4e21586cd97893950680e9f1779d3cc55f9c46/test_case/online/benchmark/measurement
[u]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/evidence/issue8-first-baseline/usage.json
[st]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/evidence/issue8-first-baseline/stages.json
[h]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/docs/fix/evidence/issue7-measurement/H.md
[rep]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/docs/fix/evidence/issue8-first-baseline/report.en.md
