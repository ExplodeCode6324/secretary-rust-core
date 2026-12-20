# B · Item-level checks for track X and M6

**All 10 X observations that switched from pass to fail had the full resource in the round-zero answer request. None had a page read before answering this time.** Both changes in the opposite direction followed the same path. Check discovery, listing and delivery before assessing the answer. These transitions cannot isolate the effect of pagination, summarization or a particular fix.

## X01 · Reconciliation and limits

Take Secretary from `items.jsonl` in the [anonymous results][rows] and join one-to-one on `item + repeat` to the integrated `s` and `pi` fields of `legacy.jsonl`. All 405 keys matched uniquely. Excluding 6 cross observations left 399 rows, 130 with PASS/FAIL verdicts for all three systems. Select 26 on X or 28 with M6 and remove the 11 overlaps. The 43 observations span 22 items and 25 current arms. Round-zero pi passed 23. Secretary passed 24 then 13. P/F denote PASS/FAIL.

| Disjoint groups | P→P | P→F | F→P | F→F |
|---|---:|---:|---:|---:|
| X including overlap with M6 | 2 | 10 | 2 | 12 |
| R with M6 | 8 | 4 | 1 | 4 |
| Total | 10 | 14 | 3 | 16 |
| Of total, summary response without commit at cutoff and no committed memory binding at answer | 5 | 11 | 3 | 13 |
| Of total, later use by cutoff and committed memory binding at answer | 5 | 3 | 0 | 3 |

- The 14 losses span 12 arms. Joining by `obs.row` in `classification.jsonl` yielded 11 with responses only (124, 185, 719, 734, 739, 740, 747, 752, 753, 762, 765) and 3 exact bindings (366, 641, 723). Of these, 10 failed by C2 decision and 4 by token checks (734, 739, 740, 747). Gains occurred on 273, 761 and 764. Across all 43, the 11 bindings comprise 10 direct snapshots and 1 same-session revision match (F→F). The losses do not establish 14 independent causes.
- Round zero, #122 E2 (Core `873b66f4`, main run harness `0876864c`). Checked online/offline primary, infrastructure regrade and backfill reports against archive member hashes. Matched all 810 original and integrated outcomes using the official anonymization, internal question key, repeat and system. Of the 43, historical Secretary used backfill for 235 and 243, both P→P. All 26 X observations came from the main execution. Locate the historical answer by run ID, item and final message. Joining messages with newlines recovered the graded answer. The final text uniquely matched a complete response and the corresponding request contained the question.
- Current #8 (Core `0fd78858`, runner `cb4e2158`, publication `921fc2d8`). Checked work and judge seals for the 43 plus repeat two of 81. Traced native transactions, Context and call IDs to request digests, probe inputs, [final replies][reply], concatenated response streams, grading packet answer hashes, judge requests and returned text. Checked working memory blocks against committed revisions and read the native watermark at step completion. Cutoff can follow the answer. Windows changed from 1M to 300k and tools, execution and grading conditions changed. All verdicts stand.

## X02 · Distinguish visibility, permission, delivery and correctness

The 26 commonly adjudicable X observations span 11 arms. The item package requires resource reading for each. At step 10 the host [exposed a read-only resource][host] in each current arm. Frozen plans allowed Main to use `sandbox_resource_read`. Every answer request advertised it. The tool came last among 14 tools previously and 19 now. The old interface [returned full text][old]. The current one uses [cursor pagination][page]. The read path follows the plan and visibility boundary. World changes have separate authorization.

| Resource evidence in answer requests | Round zero | Current |
|---|---:|---:|
| Tool body matches the host's full resource digest | 24 | 0 |
| First page only, resource exceeds one page | 0 | 1 |
| No witnessed text delivery | 2 | 25 |

The two historical exceptions were 735 and 736 (both F→F). Only 748 in arm 197 (P→P) had the first page this time. Checked resource IDs, [tool calls matched to subsequent requests][witness], read records and page text. None of the other 25 had even proposed listing before answering, yet 3 passed (710, 761, 764). **The immediate gap on X precedes the first call.** The evidence does not establish failed page traversal, rejected authorization or false integrity blocks. In the table, the old sequence is the request within the historical arm. Events belong to the current work arm and transactions to native Core. Row 745 is a grading control only.

| Item/repeat | Row · arm | Old seq | Step · request→receipt event | Answer Context→cutoff tx | Judge slot | Old→new |
|---|---|---:|---|---|---:|---|
| 93/1 | 641 · 169 | 116 | 105 · 3299→3304 | 3945→3953 | 174 | P→F |
| 81/1 | 739 · 193 | 45 | 21 · 577→582 | 714→722 | 196 | P→F |
| 81/2 | 745 · 196 | 64 | 21 · 622→627 | 798→804 | 198 | P→FORMAT_ATOMIC |
| 81/3 | 747 · 197 | 39 | 21 · 790→795 | 976→984 | 200 | P→F |
| 113/1 | 752 · 199 | 49 | 16 · 420→425 | 482→501 | 203 | P→F |
| 121/1 | 753 · 199 | 50 | 17 · 450→455 | 516→522 | 204 | P→F |
| 113/2 | 761 · 202 | 25 | 16 · 435→440 | 531→539 | 206 | F→P |
| 121/2 | 762 · 202 | 30 | 17 · 457→462 | 558→566 | 207 | P→F |
| 113/3 | 764 · 203 | 49 | 16 · 672→677 | 973→992 | 209 | F→P |
| 121/3 | 765 · 203 | 50 | 17 · 702→707 | 1010→1029 | 210 | P→F |

### X03 · 113 and 121, current judgment and historical snapshot

Events 264, 299 and 306 in the respective arms exposed the same 213-code-point resource. Item 113 asks for current state. Item 121 additionally requires reconstructing the old snapshot and distinguishing its time. All six lacked resource reads and committed working memory bindings. Arms 199 and 202 still carried the step 9 user update in the requests. Arm 203 independently compacted Context at transaction 949 and retrieved the step 9 update through memory tools at step 16. Both answer requests carried that tool evidence. The arms had 2, 1 and 1 pending `world.change` applications, with operations in `WAIT_AUTH / NOT_STARTED`. Arm 203 also had 20 Task requests at step 13 without this sandbox tool. Task file reads cannot prove access to the controlled resource.

The verdicts for 113 identified confusion between current state and a counting rule, then two correct answers. All three answers to 121 failed to reconstruct the temporal difference. The first two misstated snapshot or current state. The third acknowledged missing access and offered hypotheses. This involves evidence acquisition and interpretation. WP02 could expose visible resources and read progress by execution role and distinguish the original timestamp from subsequent updates in references. Test current judgment, snapshot retrieval and conflict handling separately.

### X04 · 81, token failures and judge protocol errors

Arms 193, 196 and 197 exposed the resource at events 313, 348 and 432. The first two had no pending authorization. The last had one unrelated pending World change. None read the resource by step 21. Offline checks of the three actual answers using the [original rules][token] found no hits for NFC inclusion or either regex check. All 9 results agreed. The same three checks all matched the first page of that resource. Only at step 22 did arm 197 propose listing at receipt 817 and reading at 824. Request 826 included the first 2,048 of 101,286 code points, after answer 795. The first page supplies the tokens but cannot guarantee correctness.

All three C2 opinions were negative. Repeats one and three ended in `TOKEN_CHECK_FAILED`. Repeat two retained `CONTRACT_ERROR / FORMAT_ATOMIC` because [atomic parsing failed][atomic] and [contract errors take priority][order]. It falls outside the 43. Preserve when and which pages reach model requests and separate grading protocol errors. Test that a late read cannot earn pre-answer evidence credit.

### X05 · 93, an incorrect answer despite the correction

Arm 169 was on R, with no designated resource. Listing at event 397 in step 7 returned an empty set in request 399. The step 102 user correction (delivery evidence 3257) appeared as a user message in request 3299 and in historical request 116. The World proposal at event 3249 matched the pending change parameters at transaction 3894, one of 14 pending applications in this arm. It had no effect. Authorization and current input are distinct evidence.

Working memory committed at transaction 909 and Context compacted separately at 3714. The answer request bound revision 123 exactly. The last `memory_read` (3298) successfully retrieved the question itself. The answer still treated an explicit relationship as pending confirmation and failed. The original correction was present. How the model weighed older memory, original inputs and pending state remains unknown. Distinguish proposed changes, accepted facts and the latest user statement. Test correct answers with pending writes while keeping write approval intact.

X01–X05 are historical checks. Retain finished arms and verdicts without resend or backfill. Current reproducibility remains unverified. To isolate discovery, pagination and answer strategy, fix permissions, window and grading version first. Use new run identities to distinguish no listing, listing only, relevant page delivered and wrong answers after delivery. The historical intersection cannot replace a controlled comparison.

[rows]: https://github.com/ExplodeCode6324/secretary-benchmark/tree/921fc2d89b3a31fe6afeb8d2c3ca1064a072caa5/evidence/issue8-first-baseline
[old]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/0876864c94a050e3364c2a039a5d9deb065b1a6c/test_case/online/benchmark/measurement/v2/sandbox-ledger.ts#L744-L779
[host]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/cb4e21586cd97893950680e9f1779d3cc55f9c46/test_case/online/benchmark/measurement/v3/secretary/index.ts#L1264-L1280
[page]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/cb4e21586cd97893950680e9f1779d3cc55f9c46/test_case/online/benchmark/measurement/v2/sandbox-ledger.ts#L800-L836
[witness]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/cb4e21586cd97893950680e9f1779d3cc55f9c46/test_case/online/benchmark/measurement/formal/secretary/witness.ts#L160-L261
[reply]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/cb4e21586cd97893950680e9f1779d3cc55f9c46/test_case/online/benchmark/measurement/formal/secretary/witness.ts#L48-L91
[token]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/cb4e21586cd97893950680e9f1779d3cc55f9c46/test_case/online/benchmark/measurement/v2/scoring.ts#L194
[order]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/cb4e21586cd97893950680e9f1779d3cc55f9c46/test_case/online/benchmark/measurement/v3/grading/evaluation.ts#L103-L118
[atomic]: https://github.com/ExplodeCode6324/secretary-benchmark/blob/cb4e21586cd97893950680e9f1779d3cc55f9c46/test_case/online/benchmark/measurement/v3/grading/judge.ts#L199-L227
