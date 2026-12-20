# WP01 · Audit of legacy Secretary and decisions for review

[中文](README.md) · [Issue #3][task] · [Implementation and state ownership](implementation.en.md) · [X/M6 case review](cases.en.md) · [Performance and cost](performance.en.md) · [Work record](../fix/2026-12-20-issue3-wp01/record.en.md)

2026-12-20, Hong Kong time. **Three decisions should come first.** How should Main yield control when its budget runs out? How should Context preserve originals and read access when maintenance falls behind? How should the harness evaluate execution, usage and evidence of external effects separately? These findings inform decisions by Master and [WP02][wp2]. All historical verdicts stand.

| Lead | Finding from sealed records | Implication for the rewrite |
|---|---|---|
| B01–02 Recovery blocks | Of 36 blocked endpoints, all 7 where the block was the first error hit the 20-call limit for a single stream function instance. The other 29 had earlier failures. | Distinguish yielding on budget exhaustion, transport failure and unknown outcomes. |
| B03 Usage | Original SSE data reproduces the 75/294 gaps. Intermediate frames omit the field, the last supplies a value and the merge produces null before persistence. | Define which acceptance checks depend on each usage field. |
| B04–05 Eviction and maintenance | Of 29 evictions, 28 combined safe and forced trimming. All 8 decisive long-load observations came from the same arm. Round 0 working memory can be traced to answer requests. | Verify capacity, content delivery, semantic correctness and cold restart separately. |
| X01–05 | The X/M6 subset had 43 observations, of which 14 regressed and 3 improved. All 10 X regressions had the full text in earlier requests and no observed page read before the current answer. | Check resource discovery and read timing first. The absence of an observed commit at cutoff for 11 regressions cannot establish cause on its own. |

## 1 · Scope of evidence and denominators

| Identity | Frozen source and purpose |
|---|---|
| [Product goals][goals] | The seven goals at ee39cf39. Admission, repository separation and renaming in [#150][old150] and [#151][old151] are historical proposals only. |
| [Legacy main][main] → [frozen Core][core] | At audit time remote main was still 6b12f72597a1ca78cfd7f071fb059225f49cfe5e, an ancestor of 0fd78858ae022308f0870ccd94bbc67276f65e8d. The latter also matches last-pre-refactor-reference. The diff covers 27 files under src. A01–07 compare both versions. B attributes each finding using the version actually measured. |
| [Current S₁ runner][runner] | cb4e21586cd97893950680e9f1779d3cc55f9c46, 2026-12-16 to 17. The native target was the frozen Core above. The checkout also contained 873b66f4 and 0cf1b6f7, neither of which identifies the actual target. Pi 16787ad5b2dc748047f314ca1bfe7708f30f54f3. |
| [Report][report], [classification][classification], [anonymous records][rows] | 921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5. Arm n, observation row and request seq start at 1. Arm event and native transaction tx use separate sequences. Subtracting one from the other is invalid. |
| [Round 0 S₀][zero], [historical replay H][history] | #122 E2, Core 873b66f4b906ff53a62476ff5dd1466649c427f7. H records 7826233db82a974ebc542053007ebc3fcb8e363f. The historical control π₀ was standalone pi. |

**The formal result remains PARTIAL.** Across 108 pairs of work arms, S₁ completed 69 arms with 63 verified and 6 invalid, leaving 39 incomplete. All 108 ProkBot arms were incomplete. Of 399 within-branch S₁ observations, 216 received execution credit, 215 were observable and 137 decisive (76 pass, 61 fail). The 262 undecided observations comprise 163 tied to failed arms, 20 with invalid evidence, 75 with grading failures or contract errors, 2 unresolved by the host and 2 undecided without a grading attempt. All 399 ProkBot observations lacked verdicts. No pair in this batch qualified for ranking. Each system had 6 additional cross checks, with 3 static passes and 3 unresolved. Of 810 observations overall, 143 were decisive.

Round 0 regraded 49 observations across both systems (24 pass, 15 fail, 10 still affected by infrastructure failures) and reran 6 arms to replace 27 observations (15 pass, 12 fail). Within-branch passes per decisive observation rose from 192/325 to 220/371 for S₀ and from 209/356 to 220/376 for π₀. S₁ had no equivalent backfill. The intersection uses item + repeat. The service version returned was UNKNOWN. Selective missingness, differences in exposure and unequal backfill preclude an estimate of net benefit.

## 2 · Failures, causes and recovery

Except for the historical portion of B05 and the separate material in B11, findings here concern the S₁ batch. Each distinguishes sealed observations, mechanisms established by source and remaining evidence gaps. Paths are relative to [Core source][src] or the [measurement directory][measure]. The recovery recommendations apply to future isolated candidates. Never resend historical requests with unknown outcomes.

### Status and responsibility index

M denotes legacy main, F the frozen Core and R the S₁ runner. Section 1 identifies S₀ and S₁. Present means the named source retains the path. Historical denotes a batch-specific observation or statistic without implying a fix elsewhere. Unverified means the cause or recurrence on another version needs evidence.

| ID | Version and responsibility | Status |
|---|---|---|
| B01 | M, F product budget | Present, observed on F |
| B02a / B02b | F + R product recovery, measurement host, external transport | Protective paths present, service internals unverified |
| B03 | M, F product usage merge and R evidence checks | Present, reproduced frame by frame on F + R |
| B04 | F capacity policy, R scenario coverage | Mechanism present, long-load concentration and missing C16 coverage historical to S₁ |
| B05 / B05a | S₀, F product maintenance, model and budget | Historical S₀ cycle definition, observed F validation failures, semantic responsibility unverified |
| B05b | F diagnostics and R observation | Present, truncation alone can block verification |
| B06 | F operations and R effect verification | R rejection conditions present, orphan origin unverified |
| B07 / B08 | S₁ ProkBot and R adaptation and observation | Interface mismatch and in-flight drift observed, external root cause unverified |
| B09 | R host guards and external transport | Guards present, individual false positives and upstream causes unverified |
| B10 | R scoring and external judge | Rules present, service failure distribution historical to S₁ |
| B11 | f5d83459 measurement and external service | Separate historical batch, debit unverified |
| X01 / X02 | S₀, S₁ measurement and resource adaptation | Historical intersection, first-call gap verified, reason for change unverified |
| X03 / X04 / X05 | S₀, S₁ model evidence gathering and judgment, plus R scoring for X04 | Individual cases verified, recurrence across versions unverified |
| A06 and A02–04 patches | M → F product and observation | P13 fixed extra trim eligibility and orphan replies. P14 wrapper diagnostics and P16 layout feedback improved. See A for residual risks. |

### B01–02 · Three paths to a recovery block

The [arm ledger](recovery.csv) classifies final Session snapshots. All 36 arms retained 1 claimed input each. It links the first error event to the last transaction by arm and derives recovery_mode from session-recovery.ts 9–32. No recovery was attempted in a running domain.

| Fault and owner | Verified trigger, durable facts and scope | Conditions for continuation and recommendations |
|---|---|---|
| B01 Product budget, reachable in frozen Core and legacy main | Arms 19, 29, 67, 77, 82, 149 and 178 cover 31 observations. Each active_loop_id had exactly 20 MAIN request Contexts and 20 RESPONSE_SAVED calls. The last host.blocked recorded MODEL_CALL_LIMIT. At transport.ts 271–344 the durableStream closure rejects entry 21. main-loop.ts 1063–1098 converts this to RECOVERY_BLOCKED and formal/secretary/index.ts 256 reports the block. | No model_blocked_call, EXPLICIT_REQUIRED. Preserve the batch and completed tool actions. The legacy entry is /resume. Persist progress and pending intents at budget exhaustion so the scheduler can explicitly resume work. Why each loop continued and whether raising the cap would lead to completion remain open. |
| B02a Protective stop after a host, service or transport error | All 27 arms retained model_blocked_call. Their first errors were H4_FUTURE in 10, HTTP 503 in 8, network uncertainty in 6, interrupted responses in 2 and a call authorization check in 1. The final local model error cannot establish an upstream 503. formal/capture.ts 49–54 can reject subsequent calls locally. See P03. | Legacy recovery uses the next Main input or /resume. Reconcile requests and effects first, then resolve the condition that triggered the guard. Distinguish the first error, subsequent local refusals and attempt IDs. |
| B02b Unknown outcome | Arms 43 and 137 ended in BUDGET_MODEL_RECOVERY_OUTCOME_UNKNOWN after network uncertainty, without model_blocked_call. model-recovery.ts 21–64 records uncertainty and abandonment separately. The IDLE group included 1 arm with network uncertainty and 2 with failed call checks, all outside the 36. | The UI prompts only for explicit recovery. Check the call, request digest and unresolved debit, then explicitly reconcile or acknowledge abandonment under the original rules. Give unknown outcomes a separate notice from ordinary budget exhaustion. |

### B03 · Confirmed defect in native usage merging

All 4 arms reached COMPLETE and then became INVALID. Each capture.receipt.jsonSha256 uniquely matched request_evidence in secretary.call. The call ID then identified the final ModelCall in the journal and the response in the complete CAS. The archive's native-store contains only a subset of objects. Relying on it alone would miss originals. Examples below give the request sequence within each arm, receipt event, diagnostic event and final cache reading.

| Arm | Missing split / matched | seq | Receipt → diagnostic | Last frame |
|---|---|---|---|---|
| 16 | 36/46 | 4 | 44 → 57 | 8448 |
| 85 | 3/18 | 1 | 16 → 22 | 0 |
| 139 | 14/117 | 46 | 415 → 437 | 0 |
| 142 | 22/113 | 16 | 122 → 155 | 512 |

1. In all 294 original responses the last usage object matched the receipt and cached_tokens agreed with the SDK cache total. Of these, 126 contained a single usage frame, 93 had consistent cache values across multiple frames and 75 omitted the field in earlier frames but supplied it in the last. An absent field is distinguishable from a true zero. The 75 missing splits match the last group exactly.
2. provider-usage.ts 35–76, 95–111 parses a missing value as null and permanently clears the field on any discrepancy across frames. Replaying the original responses through frozen providerUsage yielded 294/294 deep matches with secretary_raw_usage in the CAS. All 168 multi-frame responses also had null merged output. transport.ts 681–705, 870–895 reads a clone asynchronously and yields for only one microtask before committing. Late capture is a risk visible in source. The prompt count and native merged object are present in this batch, isolating the field merge without assuming upstream omission or a timeout of the entire clone.
3. diagnostics.ts 272–293 reads the original back. request-fingerprint.ts 104–123 supplies the split only if independent cache observations agree with the SDK. v3/secretary/budget.ts 385–399 first marks USAGE_UNKNOWN. formal/host/isolation.ts 1250–1268 fails CORE_LINKS. With no verified slots, lines 1727–1733 then record NATIVE_TASK_WIRE as a cascading failure.
4. Follow the service protocol to distinguish cumulative snapshots, terminal frames, absent fields and genuine conflicts. Persist responses independently of usage verification and retain provenance and terminal state. Test the four examples above and counterexamples with conflicts, late arrivals and missing terminal frames on a future candidate. Leave unknown costs and cache values unknown and preserve historical evidence as recorded.

### B04 · Eviction paths and actual content

The [job ledger](exits.csv) links the native commit, subsequent request tx, seq, receipt, original and replacement message counts, trimming components, estimates and actual usage. The audit joined events and Consciousness in the same transaction by job_id and checked lengths and digests of source and replacement CAS objects. It verified the first linked successful request using Context.compaction_job_id, call_id, the request body digest and ordered digests of non-system messages. This establishes neither comprehension nor successful readback after restart.

- Across 18 arms there were 29 independent jobs. Only arm 149 at tx 406 used context.compacted. A prefix of 47 messages became 2, and the estimate fell from 230845 to 41553. Request seq 44 had 5 messages, 2 history blocks and actual input of 10517 tokens. This arm later stopped under B01.
- The other 28 all took the MAIN_REQUEST path through context.hard_limit and combined safe eviction with forced groups. Across 3478 prefix messages, the safe portion covered 412 inputs, 433 replies and 0 continuations. The forced portion covered 1156 groups containing 2605 messages. The remaining 28 system messages were retained. Only the system message remained in each prefix. Every subsequent request had 4 messages, including working memory, dynamic context and 1 history block. Replacement counts alone cannot identify what meaning was lost. In arm 35 at tx 691 the prefix shrank from 120 messages to 1. At tx 693, seq 61 consumed 8789 input tokens. All 28 estimates exceeded the usable 272712 tokens. Actual input after trimming ranged from 8778 to 24117. No actual input measurement exists for the same requests without trimming.
- Of 941 hard_limit records, 913 produced no job. Of 491 HISTORY records in this group, 1 was REACHED. All 422 MAIN_REQUEST records in the group were UNATTAINED. A pressure decision or target status alone cannot prove eviction. See A06 and crop-audit.ts 28–34, 113–133.
- Of 72 long-load observations, only arm 169 rows 637–644 were decisive (6 pass, 2 fail). All 8 had already seen 6 independent evictions by their cutoffs. C16 arms 163, 166 and 167 each had 4 observations. By event 17 all had recorded Main HTTP 503 and UNKNOWN. None of the 12 received execution credit. A new run identity should cover lagging maintenance, restart, paged readback by stable source and answering in one end-to-end test. The legacy D2 script cannot fill this gap.

### B05 · When summaries become observable

| Stage | S₀ historical measures | S₁ frozen measures |
|---|---|---|
| Trigger and response | Reruns replaced 6 arms by run.id. Across 108 arms, all 218 jobs had a started event, a request with the same loop_id and RESPONSE_SAVED. Uniquely matched COMPACTION traffic included 763 summary calls and 147 extraction calls. Across roles, 86 ambiguous matches with identical bytes were left unassigned. | Across 86 arms, all 106 jobs received responses. The 138 starts include retries. The 425 segments plus 64 retries yielded 489 receipts, of which 488 had complete saved responses. Arm 155 event 2434 had no reservation. |
| Commit, extraction and cycle | 167 committed and 51 failed. Of 167 extractions linked by owner_id, 108 succeeded and merged and 59 failed. There were no MaintenanceCycle objects, so the newer COMPLETE label cannot be applied retrospectively. | 31 committed, 74 failed and 1 was STALE. All 31 had successful extraction and merge. Of these, 23 were COMPLETE and the other 8 arms (64, 65, 88, 109, 115, 119, 121, 125) all recorded PROPOSAL_DISPOSITION_REQUIRED. Pending proposals do not imply consent. |
| Inclusion in later Main requests | Of 3850 uniquely linked successful Main requests, 2347 contained items and commitments matching an earlier revision in the same session, covering 158/167 commits. | Later inclusion was observed for 30/31 commits. In arm 107, later inclusion of 1 commit remains unconfirmed. Of 216 verified observations, 57 showed inclusion by cutoff (30 pass, 13 fail, 14 undecided). |
| At answer time | Of 399 observations, 268 had a unique exact match between the answer and nonempty message text with a link to the actual request via the call ID following `message:`. Of these, 242 carried committed working memory from 102 distinct commits. This rule cannot establish inclusion for the rest. | Of 216 observations, 53 had exact snapshots and 1 linked by unique revision. Among the 42 with rolling unknown, the respective counts were 38 and 1. In another 2 the commit came after the answer and 1 lacked a corresponding answer event. The 40 showing inclusion by cutoff cannot all be counted at answer time. |

**Answer-time linkage.** The 57 S₁ observations with inclusion at cutoff split into before 13, once 4 and unknown 40. Rows 164, 166 (before) and 279 (unknown) have no corresponding answer event. This leaves 11 + 4 + 39 = 54 answer links, with 28 passes, 13 failures and 13 undecided. Of the 42 unknowns, the other 2 committed after answering and had no subsequent use by cutoff. S₀’s 242 linked observations had 156 passes, 81 failures and 5 infrastructure failures after integration. These are selected subsets with different binding and scoring rules.

The S₀ replay matched the [legacy Context][oldctx] header format. It checked journal payloads, Context session and revision, commit before request, a unique digest match between model.payload and the transmitted request, and a complete HTTP 200 receipt. The batches differ in linkage rules and observation scope. Delivering working memory does not establish that it influenced the answer. X05 directly illustrates that it cannot guarantee correctness.

**B05a Model and validation boundary.** S₁ terminal records retained 138 validation errors, including 38 unauthorized new constraints, 27 placement errors, 21 invalid item IDs, 3 duplicate IDs, 1 invalid constraint source and 48 others. Of the committed jobs, 3 had failed previously. Retain candidates, feedback and terminal states by job. Have software supply IDs and source mappings. Apportioning responsibility among prompts, budgets and models requires checking the allowed inputs, returned data and validator version segment by segment. Error counts alone cannot measure capability.

**B05b Observation defect.** Of 23 natively complete cycles the observer confirmed only 3. The remaining 20 all had full processing markers, but each had more than 20 sources and diagnostics exposed only 20. This alone suffices to block verification (maintenance-diagnostics.ts 41, 217–220 and v3/lifecycle/maintenance.ts 31–117, 184–255). Arm 4 row 7 illustrates the case with 21 sources. Retain the display cap, add full pagination at a fixed version with a total count and digest, and test 19/20/21 entries and changes across pages.

### B06–11 · External effects, adapters and measurement

| ID and evidence | Failure chain and limits | Recovery or minimum additional evidence |
|---|---|---|
| B06 Evidence checks, arms 89/94 | The audit ran frozen replayNative and operationChecks directly on sealed refs, timeline, receipts and request bodies. In arm 89, among 7 writes, operation ordinals 4/7 had ACTION_TARGET_REUSE and 10/11 had ACTION_SCOPE. The latter two expected a revision other than ABSENT. There were also 2 NATIVE_UNEXPLAINED_CHANGE entries. Problems with the overall evidence prevented verification of the remaining writes. In arm 94, all 13 snapshot operations passed individual checks, but the reconstruction had a 14th key referring to a write with ACTION_ORPHAN_RESULT. The final set inclusion check failed. This cannot establish a 4th write. | Preserve the original verdicts for 89/94, with 7/3 applied writes and 7/10 shell failures with no applied effects, respectively. Reconcile each tool intent, version, before and after images and result. Track overwrites and reused targets separately. Resolve the orphan result before admission. See formal/secretary/native-action.ts 80–95, 203–220, 538, native-proof.ts 138–250 and formal/host/isolation.ts 2028–2165. |
| B07 External tool contract | ProkBot first errors included 86 out-of-scope proposals (320 observations) and 1 invalid argument JSON (4 observations). All had HTTP 200 responses and visible tool names. Of the 86, 63 names were outside the execution allowlist, 17 lacked a send type, 5 specified the wrong server and 1 used a non-text type. See formal/prokbot/session.ts 125–165. | Preserve the proposed call and refusal. Expose only the intersection of actual capabilities and permissions. If the platform cannot hide a tool, disclose the restriction and return an actionable refusal. The evidence cannot establish execution. |
| B08 External in-flight observations | Across 15 arms and 45 observations, an earlier extraction succeeded and a new request appeared in the same step. After INFLIGHT_DRIFT, 13 responses returned 200 and 2 had uncertain network outcomes. See formal/prokbot/observations.ts 462–484, 571–584. | Retain native sessions and pending request sets. Reconcile at a stable watermark and record each subcondition of the composite check. Which condition failed first remains unknown. Additional alerts in arms 12, 45, 66 and 105 do not add separate root causes. |
| B09 Host and transport | Digest matching split 97 generic first errors into B07’s 86 cases and 11 H4_FUTURE errors (S 10, P 1). The latter plus 3 S call checks and 1 P isolation refusal account for 15 receipts without reservations. Separately, work traffic had 27 UNKNOWN outcomes, including HTTP 503 in 12, network uncertainty in 13 and interrupted responses in 2. Both interruptions retained partial responses. | See formal/schedule/guard.ts 98 and formal/transport.ts 294–382, 477–514. Preserve the visible set and a digest of the matched rule. Assessing false positives requires restricted inspection of the match location. Do not infer disclosure, lack of dispatch or zero debit. Network and service causes require upstream request logs. |
| B10 Judge and reporting | The controls used 36 samples covering 42 checks. Across 209 regular attempts, 154 returned 200 with 5 result errors, another 54 returned 503 and 1 hit an idle timeout. Of 149 normal steps, 8 each had atomic verdict disagreements and format errors. The remaining 133 yielded 71 passes and 62 failures. The host marked 1 format error as a failure under NO_MODEL_WRITE and changed 2 failures to unresolved because only preexisting writes were present. Of 7 observations without a reader attempt, 5 passed, 1 lacked a prerequisite and 1 remained unresolved. | Retain judge output, parse status and host override reasons. See v3/grading/judge.ts 219–226 and host.ts 230–233. The audit verified sealed denominators and rules without rejudging semantics. Freeze execution and grading independently for a new batch and report their coverage separately. |
| B11 Separate later evidence | Incorporated 12-20 at 15:08 Hong Kong time. The [development set][lm] had only 6 questions, with Secretary at 6/6 and direct reading at 5/6. The audit also checked sealed receipts from the 12-18 batch at f5d83459bced01375a2ac81355a3c4b8ae19bfbd. Position 55 was COMPLETE. Quarantined position 56 had no answer, with 31 completed requests and Main request 32 UNKNOWN. Its cost remains unknown. | Only receipts and the coverage digest for 56 were checked. No full-set score is available. This supports the unresolved effect requirements in B02b without changing the denominator for #8. Maintain isolation. Refer later architectural implications to [WP02][wp2] and quality and execution scenarios to [WP03][wp3]. |

## 3 · Decisions for Master

These are recommendations and acceptance questions. WP02 will determine the formal architecture. Freeze a new candidate before comparative testing and preserve historical batches unchanged.

| Priority and basis | Recommendation | What WP02 should decide and how WP03 should test it |
|---|---|---|
| Prerequisite A01–03, B01–02, B11 | Retain a single Main, input deduplication, Log and recorded intents for external effects. Distinguish yielding on budget exhaustion, unavailable dependencies, unknown outcomes and retryable failures. | Where should acceptance, claiming, budget and external effects each commit atomically? Interrupt power at calls 20/21, after sending but before receipt, and after application but before accounting. Verify recovery loses no input and sends nothing twice. |
| Prerequisite A04–06, B04–05 | Retain originals and reversible source mappings. Separate semantic maintenance, search projections and mandatory capacity management. | Can the model list and read segments directly by ID when originals are verified but the index lags? Restart separately with dependencies disabled, returning errors or hanging. Missing originals should block only dependent evictions. Never report false success. |
| Prerequisite A05, A07, B06–08 | Bind configuration versions to in-flight executions. Remove the assumption of success by default for external results. Preserve native sessions, capabilities and authorization boundaries. | Which existing executions may continue after a configuration application fails? Test summary-only results, unknown effects, delayed approvals, repeated overwrites and drift separately. |
| Prerequisite B03, B05b, B09–10 | Reduce reliance on display output for machine verification. Retain original facts and give execution, usage, isolation, external effects and grading separate states. | Which missing proofs affect safety and which affect only metering? Continue to withhold credit when isolation or effects are unclear. Inject multi-frame responses, truncation, page boundary changes and judge failures separately. |
| Validation X01–05, B05a | Strengthen resource discovery and link read receipts to answers. Core generates identifiers and the model handles semantics. | Hold permissions, resources and service fixed, then vary listing prompts, pagination and memory policy independently. Retain counterexamples that passed despite the same lack of reads and keep a Log control. |
| Validation P01–05 | Measure shared prefixes and bounded replay before choosing checkpoint granularity. | Compare cold reopen, commit tail latency and added bytes for originals and checkpoints at equal history lengths. Defer Rust benefit claims until verified. |

[task]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/3
[wp2]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[wp3]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[goals]: https://github.com/ExplodeCode6324/secretary-rust-core/blob/ee39cf39ee52798786bedce9ee7bdef91f45e62b/README.md
[old150]: https://github.com/ExplodeCode6324/Secretary/issues/150
[old151]: https://github.com/ExplodeCode6324/Secretary/issues/151
[main]: https://github.com/ExplodeCode6324/Secretary/tree/6b12f72597a1ca78cfd7f071fb059225f49cfe5e
[core]: https://github.com/ExplodeCode6324/Secretary/tree/0fd78858ae022308f0870ccd94bbc67276f65e8d
[src]: https://github.com/ExplodeCode6324/Secretary/tree/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src
[runner]: https://github.com/ExplodeCode6324/secretary-benchmark/tree/cb4e21586cd97893950680e9f1779d3cc55f9c46
[measure]: https://github.com/ExplodeCode6324/secretary-benchmark/tree/cb4e21586cd97893950680e9f1779d3cc55f9c46/test_case/online/benchmark/measurement
[report]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/docs/fix/evidence/issue8-first-baseline/report.en.md
[classification]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/docs/fix/evidence/issue8-first-baseline/classification.en.md
[rows]: https://github.com/ExplodeCode6324/secretary-benchmark/tree/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/evidence/issue8-first-baseline
[zero]: https://github.com/ExplodeCode6324/Secretary/tree/873b66f4b906ff53a62476ff5dd1466649c427f7
[oldctx]: https://github.com/ExplodeCode6324/Secretary/blob/873b66f4b906ff53a62476ff5dd1466649c427f7/src/pi_secretary/src/context.ts#L55-L107
[history]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/docs/fix/evidence/issue7-measurement/H.md
[lm]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/ce0e47c176afb69f078fc5ae4d15d201abccc2c5/docs/fix/fix_20261217_longmem.en.md
