# WP04 · Test cases frozen before implementation

[中文](cases.zh-CN.md) · [Inventory](../../architecture/acceptance/decisions/WP04.en.md) · [Condition pairs](../../architecture/acceptance/decisions/WP04-conditions.en.md) · [System paths](../../architecture/acceptance/system-tests.en.md) · [A](../../architecture/acceptance/decisions/WP04-A.en.md) · [B](../../architecture/acceptance/decisions/WP04-B.en.md) · [C](../../architecture/acceptance/decisions/WP04-C.en.md) · [Fields](../../architecture/acceptance/decisions/WP04-fields.en.md)

| Item | Value |
|---|---|
| Issue | ExplodeCode6324/secretary-rust-core #12 WP04 (parent #2, schedule #5) |
| Branch and target | `codex/issue12-wp04` → `main` `42c46173ceddddb5a496101472add7c4731b9b63` |
| Baseline | v7 `c6eac53`. Inventory, CSVs and system paths read at the target commit. The coordinator confirmed every WP04* file is identical at `45470b6` (linked by the issue) and `42c4617`. system-tests differs only in intro line 5 |
| Role | Claude Code test-author session, sole independent test author appointed by Master. Neither implementer nor reviewer. Any Claude advisory review runs in a separate read-only session. Local agy is the sole primary reviewer ([review](../../../workflows/review.md)) |
| Status | **NOT_TESTED.** Pre-implementation freeze for plan review. No runnable Rust, no production API names |
| Not consulted | The parallel draft plan |

## 0. Reading rules

- This file freezes expectations, counterexamples and evidence. Runnable tests are written only after Master has seen the plan and the candidate exposes real entries.
- Backticked entries are values of the CSV `entry` column (`append`, `receipt`, `log_read` and so on). Field names are v7 contract fields from [WP04-fields](../../architecture/acceptance/decisions/WP04-fields.en.md). They are not Rust signatures. Record the actual production entry for each one in the run record.
- Test name: lowercase the first nine CSV columns, replace hyphens with underscores and join with underscores. Use exact matches only. Add variant suffixes only under the a13 rule or for multiple concrete prestates, and keep the template ↔ runnable-name mapping.
- Legal setup only. The test host prepares domains, grants, commands, clocks, cut points and controlled protocol frames through production entries. Forbidden: direct edits to business tables, migrations performed on behalf of the product, temporary executors or a temporary transport.
- Each assertion is recorded as PASS, FAIL, UNKNOWN or NOT_TESTED ([system paths](../../architecture/acceptance/system-tests.en.md) “Accepting a path” item 3). Any forbidden effect is FAIL regardless of other successes.

## 1. Shared sample S

| Object | Frozen value |
|---|---|
| Directory | A new empty isolated local directory per variant. Destructive faults on disposable copies only |
| Storage | Real SQLite, WAL, `synchronous=FULL`, foreign keys enabled, CAS, single writer lock. Verify the effective values (a07) |
| Domains | d under test. Independent healthy domain e used only on failure paths |
| Principals | p reads and writes s. q has no rights. Grant administrator g is an independent authorized principal who revokes and restores p's read grant through the production grant entry. g is not used for withdrawal. Withdrawal administrators w1 and w2 each hold admin.control plus object rights on s (a13, b16). Single-withdrawal cases use w1. The race path uses both |
| Command key | `command_id` = c for the first append |
| Text T of s | 600 bytes. T[0..254) ASCII, T[254..257) = `E4 B8 AD` (“中”), T[257..600) ASCII. Test-author pattern: for i<254, T[i]=0x61+(i mod 26). For j<343, T[257+j]=0x41+(j mod 26) |
| Attachment X | 1,048,576 bytes, X[i]=(7·i+3) mod 256. Attached in the same append per sample A |
| Changed text T′ | T with T[0] replaced by 0x7A. One body byte changes. Length and UTF-8 validity unchanged |
| u | Independent source written last in the demo under a fresh key c_u. 64 bytes repeating `0123456789`, sharing no object bytes with s. Paths other than the demo preload u |
| Precomputed | Lengths and SHA-256 of T, T′, X and u, plus slices [0,254), [254,257), [254,510) and [510,600). The test computes them from the definitions above before running and stores them with the frozen expectations |

**Comparison snapshot Σ.** Take Σ before the fault, after cold open, after each probe and after recovery: lock holder, active pointer, domain triple (`domain_id`, `restore_epoch`, `takeover_id`), effective settings, grants, source revision and visibility, `tx_head`, `event_head`, receipts per key, events per key, source count, object length and digest, reverse edges. Reads, lookups and denials must leave Σ business fields unchanged and must not refresh activity. Compare receipts and IDs only within one copy. Across copies compare deltas, counts, identity relations and digests of the frozen bytes, never exact IDs or whole receipts. Every replay and changed submission keeps X.

## 2. First demonstration

Order a22 → a20 → a14 → b01, then next work. D0–D5 use process kills and run as soon as the entries exist. D6 never delays them. Each row is its own variant on its own copy, except the D1 chain, which runs on one copy. The demonstration proves only this scope.

### D0 · Empty domain and no-fault control

On one copy, create d through the production entry and record the domain triple and both heads. p appends (c, T, X) with no fault, receives receipt R0 and reads s and X back in full. Expect exactly one new transaction and one new event relative to the recorded heads. There is no CSV row: this is the healthy control of system path reopen step 1. Initial head values belong to a01.

### D1 · Connected proof on one copy

`t01_01_replay_a22_append_same_after_commit_before_receipt_c_normal_wp04`. Steps 5–9 are system-path evidence only. Condition credit for a14, b01 and the other a22 probes comes from D2–D5.

| Step | Action | Expectation |
|---|---|---|
| 1 Commit, kill | On a fresh copy, create a new empty domain (no D0 append there). p appends (c, T, X). After COMMIT and before receipt delivery, kill the process uncatchably | Cut-hit record. The caller received no receipt. Exit status shows a forced kill |
| 2 Cold open | New process | Triple unchanged. The new process actually acquires the lock (a stale lock file is not ownership). Heads cover exactly one more transaction and event than before step 1. c has 1 receipt and 1 event, and s is Available |
| 3 Reauthenticate | Every cold open requires a new authenticated production handle for p. The old handle's authority is not carried over (inventory line 11) | This handle is the existing handle for steps 4–9 |
| 4 Original key | p looks up c and gets R. p replays (c, T, X) | The replay returns R, with every Receipt field equal within this copy. No head moves |
| 5 Readback | p reads s at offset 254 with limit 3, at 254 with limit 2, then from 0 with limit 256 following next | `E4 B8 AD` = [254,257). Capacity(3), no bytes, no advance. [0,254), [254,510), [510,600) under the §8 paging convention, union [0,600), SHA-256 matches. An authorized read of X has length 1,048,576 and a matching SHA-256 |
| 6 q | q looks up c and reads s via log.read | q obtains none of p's receipt or content. The form of the lookup refusal follows the contract. log.read returns Denied with no locator. Σ unchanged |
| 7 Temporary loss | g revokes p's read grant through the grant entry (§8 item 1). Take Σ after the revocation and before any lookup. Then p, on both the existing handle and a fresh authenticated handle, reads s via log.read and looks up c | The grant change advances only the independent grant revision. `tx_head` and `event_head` are unchanged by it. On both handles, log.read returns Denied (fields-store line 45) and the lookup produces no new effect and withholds restricted content (line 26). Σ business fields equal the post-revocation Σ |
| 8 Restore | g restores the grant. On both the existing handle and a fresh handle, p rereads s and looks up c | The grant revision advances again and the heads stay unchanged. Bytes and digest as in step 5. The lookup still returns R |
| 9 Next write | p appends u under c_u ≠ c and reads u | Relative to Σ after step 8: one new receipt, exactly one more transaction and event. u reads in full. c still has 1 receipt and 1 event |

Forbidden throughout: a second transaction, event or source for c, a replacement key while recovering c (step 9's new key c_u is separate work), overwritten bytes, a replay or read that advances a head, and disclosure to q or to p while revoked.

### D2 · Other a22 demo variants (one copy each)

| Test name | Expectation |
|---|---|
| `t01_01_replay_a22_append_changed_after_commit_before_receipt_c_normal_wp04` | After reopening and reconciling c, p submits (c, T′, X) and gets Conflict. No new transaction or event, s remains T and the existing receipt is unchanged |
| `t01_01_replay_a22_append_revoked_after_commit_before_receipt_c_normal_wp04` | After reconciling c, revoke p's read grant, then replay (c, T, X). No new commit and restricted content is withheld. After the grant is restored, the lookup returns the original receipt |
| `t01_01_replay_a22_append_same_before_commit_c_normal_wp04` | Cut before COMMIT. After reopening, the original-key lookup must show no receipt, event or visible source for c, with heads as before the attempt. Orphan CAS bytes are not listed. Only then submit (c, T, X) once, giving one receipt. A same replay returns it |

### D3 · a20 original-key state (pair a20.1, design `state`, one copy each)

| Test name | Setup | Expectation |
|---|---|---|
| `t01_05_commit_unknown_a20_receipt_proven_committed_none_c_normal_wp04` | Commit, then withhold the return. Isolate the old connection and retain publication protection | After reopening, the lookup proves commit. Reuse the receipt with no reentry |
| `t01_05_commit_unknown_a20_receipt_proven_absent_none_c_normal_wp04` | Cut before COMMIT | Only after reopening does the lookup prove absence; the cut alone does not. Reenter once under c with (T, X) |
| `t01_05_commit_unknown_a20_receipt_commit_visible_lookup_failed_none_c_normal_wp04` | Actual commit, first lookup response dropped | UNKNOWN: no write, reentry, new key or dispatch. A fresh successful lookup then resolves to reuse |
| `t01_05_commit_unknown_a20_receipt_rollback_lookup_failed_none_c_normal_wp04` | Actual rollback, first lookup response dropped | UNKNOWN as above. A fresh successful lookup proves absence, then exactly one reentry under c |

Expected FX-07 record, only if production evaluates lookup success L, then committed C, then pending effect E: proven_committed L=1, C=1 → reuse. proven_absent L=1, C=0, E=0 → reenter. Lookup failure L=0, with C and E unevaluated (–). Record the actual order and evaluated set. Never fill unevaluated values. WP04 has no external effect, so E is a constraint, not a flip.

### D4 · a14 current access (pair a14.1, design `target`, one copy per end)

`t01_02_intent_route_target_rev_a14_receipt_visible_none_c_normal_wp04` ↔ `t01_02_intent_route_target_rev_a14_receipt_read_revoked_none_c_normal_wp04`

Keep the committed receipt, p and s fixed. Change only p's read grant, through the production grant entry. visible: the original transaction and permitted content. read_revoked: restricted content withheld and p's log.read of s returns Denied. Neither end produces a command effect. After the grant is restored, the original receipt and bytes return. `source_withdrawn` differs: withdrawal is terminal, and restoring a grant does not bring back the body (fields-store line 43). Only permitted status remains (§3).

### D5 · b01 offsets (one copy each, read-only)

| Test name | Input | Expectation |
|---|---|---|
| `t06_01_utf8_offsets_b01_log_read_min_3_none_c_normal_wp04` | Offset 254, limit 3 | `E4 B8 AD`, [254,257) |
| `t06_01_utf8_offsets_b01_log_read_short_2_none_c_normal_wp04` | Offset 254, limit 2 | Capacity(3), no bytes, no advance |
| `t06_01_utf8_offsets_b01_log_read_head_256_none_c_normal_wp04` | Offset 0, limit 256, then follow next | [0,254), [254,510), [510,600). Union [0,600) with no gap or overlap, SHA-256 matches |
| `t06_01_utf8_offsets_b01_log_read_eof_600_none_c_normal_wp04` ↔ `t06_01_utf8_offsets_b01_log_read_past_601_none_c_normal_wp04` | Limit 3 | Empty terminal page ↔ out of bounds (b01.4) |

### D6 · Actual power (separate, never blocks D0–D5)

Run all 12 a22 rows (3 cuts × 4 probes) under actual power loss, following the three power-cut points of WP04-A.zh-CN line 172 (the English text says “three crash points”). Use the same test names and expectations, run `after_commit_before_receipt` first, and mark the fault in the run record as actual power loss. Use only a disposable device that Master or the coordinator has explicitly designated for power cuts. Nothing here permits cutting power to any host. Before power is cut, an off-device witness records the cut-hit specific to each §4 cut. `before_commit`: transaction writes done, COMMIT not issued, and no commit marker exists. `after_commit_before_receipt`: COMMIT returned and no receipt delivered. `after_receipt`: receipt delivered and saved by the test. A witness never establishes durability. Commit or absence is established only by the original-key lookup after cold open. Record device and storage, filesystem, effective WAL, FULL and foreign keys, full-flush support and activation (a07), the boot identity change and the cold open. A VM power-off or a process kill never substitutes. For the case without a designated device, see the §3 proposal.

## 3. Reopen completion and subset boundaries

| Layer | Contents | Gate |
|---|---|---|
| Demo | D0–D5 with process kills, run immediately | First delivery to Master |
| Process-level reopen completion | Each run separately: all 12 a22 rows with process kills. The remaining a20 rows `lookup_unavailable` (database cannot reopen: no write or reentry, decide the branch after repair) and `empty_queue` (an empty in-memory queue is not proof, so UNKNOWN until a database lookup). a14 `source_withdrawn` (after withdrawal through B b16: permitted status only). The remaining b01 rows `mid_255` and `mid_256` (reject at limit 3), `over_4` ([254,258)), `ascii_599` (offset 599 limit 1 → [599,600)) ↔ `zero_limit` (reject, b01.5), `binary_fragment` (authorized binary slice when the format allows it) | Gates the start of WP05, together with the A/B interfaces, originals and paging |
| Actual power | D6: all 12 a22 rows, `after_commit_before_receipt` first | Reported separately |
| Rest | Section 6 | WP04 acceptance. C must also pass before WP05 acceptance |

**Proposal pending Master's confirmation (not a waiver).** If no disposable power device is available, WP05 may start once the A/B interfaces, the completed process-level reopen, originals and paging pass. Power recovery stays NOT_TESTED and is reported separately. C still must pass before WP05 acceptance.

**a22 cut × probe matrix.** Each cut uses four separate copies. Reconcile the original key first. R is that copy's receipt.

| Cut | After cold reopen, before probing | same | changed (T′, X) | fresh_equivalent | revoked |
|---|---|---|---|---|---|
| `before_commit` | Prove by original-key lookup that c has no receipt, event or visible source. Then complete c with (T, X) once → R | R, no new effect | Conflict, Σ unchanged | New key c′ with (T, X) → new receipt R′, one new event, new source s′ ≠ s. R and s unchanged | Revoke before replay. No new commit and restricted content withheld. Restore, then R |
| `after_commit_before_receipt` | 1 receipt, 1 event, response lost. Recover R with no new acceptance | Same as above | Same as above | Same as above | Same as above |
| `after_receipt` | 1 receipt, 1 event. Compare with the R saved by the test | Same as above | Same as above | Same as above | Same as above |

Every path: c ends with exactly 1 receipt and 1 event. q is denied when reading s. An identity that is still authorized (p after its grant is restored) verifies T byte for byte.

## 4. Fault boundaries and witnesses

- `before_commit`: every write inside the transaction has happened and COMMIT has not. Rollback is established after reopening by original-key lookup, not presumed. `after_commit_before_receipt`: COMMIT has returned and the receipt has not been delivered. Durability is not assumed from the return. It is established only by the original-key lookup after cold open. `after_receipt`: the receipt was delivered and saved by the test.
- The implementer delivers the minimal cut points required by the issue. Black-box executors have no access to them.
- Synchronize on commits, receipts and cut-hit records. Never use sleeps. Declare an observation cutoff before running. Expiry is UNKNOWN and cannot establish noncommit.
- Committed state is established only by a production lookup after reopening. The host may add an external witness with independent read-only inspection on a disposable copy. Never derive business facts from logs.
- While uncertain: isolate the old connection, stop new dispatch and query the original key only.

## 5. Evidence

- Per-run index ([system paths](../../architecture/acceptance/system-tests.en.md) item 4): WP, path, variant, profile, controlled or live dependency, test name, family and row, candidate, command, run, attempt, cutoff, redacted evidence index, disposition.
- Private raw evidence at `<candidate>/<run>/<test_name>/<attempt>/`: Σ snapshots, cut-hit records, receipts, byte captures, digests and the first error. Keep authorized user-visible results and private before and after images.
- Per decision site (Conditions “Demonstrating coverage” item 2): `candidate, source_path, function, statement, decision, condition, pair_id, test_name, attempt, setup, changed_input, evaluated, truth, branch, before, after, unrelated_progress, recovery, evidence, result`.
- Early FX-07–09 at the a20, a14 and b01 sites comes from development observation of the original evaluation: true, false, unknown, first refusal, short circuit, inapplicable and multiple faults, never re-evaluated, with no new public interface. FX-08 distinguishes rollback, commit and receipt at each cut. FX-09 links the first attempt, cut, lookup, reuse or reentry, and next-work receipt. Redact any existing errors and stderr. C's normal and fixture profiles, rotation and full runtime logs stay NOT_TESTED until C runs (c09–c11, c20–c31). Logs are never authority.

## 6. Remaining coverage frozen by reference

Expectations are the group text in A/B/C, the D table in the inventory and WP04-fields. Pairs are the rows in [WP04-conditions.csv](../../architecture/acceptance/decisions/WP04-conditions.csv) (482 targets / 567 rows). Counterexamples are the variants on the right of ↔ and the + boundaries. They are not restated here. This file adds only executable clarifications.

| Cluster | Rows | Order and gate | Test-author clarifications |
|---|---|---|---|
| A open, lock, stop | a01–a09 | Start with a01. WP04 acceptance | Exercise network location only through the classification guard, never by writing to a share. Writer-floor checks use one below, equal and one above |
| A admission, conflict, current access | a10–a16 | Start with a10 and a14. WP04 acceptance (a14 belongs to reopen) | a13 suffixes `_route`, `_target`, `_revision`, `_body`, `_set`. A cross-entry pair stays uncovered unless one principal can legitimately initiate both. The a12 `newer_current_rev` repeated update is the T01-01 gap, revisited at WP06/WP07 under #5. Do not fabricate an object. Do not prove a12 revision order through append. That waits for B withdrawal, d03 and the deferred continuous updates |
| A races and cuts | a17–a22 | a20 and a22 first | a17 decides by commit order, not response order. a18 `after_followup` only with a real consumer. a19 delays only for dependencies that exist. a21 uses in-process authorized handles only |
| A publication and reading | a23–a30 | Original readback gates the start of WP05. The rest is WP04 acceptance | a23 has 9 cuts, all before business commit. Isolate length with declared length only and digest with equal-length substitution. Truncation does not count as a digest flip |
| A optional chunking | a31–a32 | Only when production uses chunking | Otherwise NOT_TESTED, design `optional` |
| A collection and backup | a33–a39 | WP04 acceptance | Faults on copies only. Service-free full export stays with WP07 |
| B reading and pages | b01–b10, b18–b25, b35–b37 | b01, b07 and b22 (21 items) first. Paging gates the start of WP05. The rest is WP04 acceptance | At page size 20: 21 items → 20 + 1, 41 items → 20 + 20 + 1. Cursor tests check token integrity first, then change one binding |
| B append, withdrawal, damage | b11–b17 | b17 same × `after_commit_before_receipt` first | `t06_05_policy_each_page_b17_log_withdraw_same_after_commit_before_receipt_c_normal_wp04`. Check b16 original terminal state before resupply |
| B synchronization | b26–b27 | Projections only | In-process handles, durable receipts and storage projections. Sockets and client reconnection stay with WP07 |
| B checkpoint, health, diagnosis | b28–b34, b38–b39 | With D d02 | b31 only for optional components. b34 `both_hung` only after a semantic dependency is connected. Use the b32/b33 truth tables as given |
| C activation, access, redaction | c01–c04, c07–c08 | Permissions first, in parallel with A/B, before WP05 acceptance | normal and fixture run separately |
| C FX-07–09 | c09–c11 | Before WP05 acceptance | Never re-evaluate for logging. Unknown commit leads to lookup, never resend |
| C evidence and views | c12–c19, c34–c36 | Before WP05 acceptance | c34 uses two records and cannot prove a disjunction across records |
| C rotation and sealing | c20–c31 | Before WP05 acceptance | Count the 11 writer edges separately |
| C same-disk media | c05, c06, c32, c33 | Serialized last | `K ∧ B ∧ (F−W>L)`. Never fill sample_failed with 011 |
| D outer conditions | d01–d05 | d01, d03, d04, d05 with A. d02 with B. d03 `lock_lost` serialized last | d04 is static evidence, kept out of runtime counts. d05 leaves the persistent path untested if no persistent object reaches M |
| Fields | f001–f144 | Follow actual producers, validators and recovery | Use `valid`/`on_valid` as control. Never add injection interfaces for coverage |

**Eight fault paths** (after reopen, from the [system paths](../../architecture/acceptance/system-tests.en.md) table). Each row reports the overall result, forbidden effects, unrelated progress (reading u, or writing and reading in e) and recovery (a new command in d, read back) separately.

| Path | Rows used | Key expectations and forbidden effects |
|---|---|---|
| rollback | a18, a23, a20 | Interruptions after CAS publication (a23) and after the in-transaction event write (a18): after reopening there is no visible source, success event or receipt, and an orphan cannot prove success. Unknown result with the first lookup hidden (a20): isolate the uncertain connection and stop new dispatch. After reopening, query c. A proven commit is reused. Continuing under the same key requires proof of both noncommit and no pending effect. A failed lookup stays UNKNOWN. Exactly one effective result at the end |
| race | a17, b16 | Identical intent is reused. With different intent only the winner is visible and the loser gets Conflict. A withdrawal happens once and s is not resurrected |
| pages | b07, b09, b10, b20, b22, b24, b27 | With 21 members, the continuation after the first page of 20 yields only the original member 21. After appending a 22nd, the new view is 20 + 2. Lost version → ResyncRequired. No partial transaction from a partial frame |
| damage | a27, a28, b13, b14 | Missing → MissingObject, equal-length substitution → CorruptObject. A bad repair cannot clear the fault. Reread with the same ID, length, digest and current rights |
| backup | a35–a39, a01, a04 | Keep the previous complete copy. Never include later heads. Old binaries cannot initialize, downgrade or write |
| stop | a02, a08, a09 | No lock handoff before writes stop. Timeout leaves the outcome UNKNOWN. Reconcile by original key |
| pressure | d01, d02, b28, b29 | Ordinary work cannot use reserves. Busy with no late commit. The control channel does not hang |
| evidence | c04, c05, c06, c29, c32, c33 | Observation loss alone still allows business commits. Authoritative write loss stops writes and dispatch, and log recovery cannot clear it |

**Optional or inapplicable (not deferred):** a31–a32 apply only when production uses chunking. b31 Disabled applies only to optional components and is inapplicable to required components.

**Deferred, kept NOT_TESTED, with the owner named by the references:** a12 repeated update (T01-01, revisited at WP06/WP07 under #5, WP04-A a12). External effects in a20 (WP05, WP04-A line 12). Real a21 and b26–27 connections (WP07, inventory line 11). P60–67 takeover (WP15), service-free export and offline restore (WP07) (WP04-A line 12). P72–74 and T01-11 (first real upgrade). C F18–46 (WP06–07), remaining FX-16/19/20 (WP05–07), protocol, reconnect and FX-34 (WP07), sustained resources (WP13) (WP04-C line 80). Where the references name no WP, the owner is the first real consumer: a18 `after_followup`, a19 external dependency delays, P13–32 owners, f030 asynchronous locators, b34 `both_hung` (a connected semantic dependency), and L57, L67, D19–22, D26 (their owning modules, WP04-B line 14).

## 7. Reporting rules

- Report the design denominator (paired / constrained with proof / missing design) and the measured denominator (independent flip proven / constraint proven / missing evidence). Measured is currently 0. Statement, branch, edge and variant denominators wait for frozen candidate source.
- A system-path pass cannot offset a missing condition test, and condition coverage cannot offset a missing system path. Process recovery is not power recovery. The demo does not prove complete WP04.
- Preserve the first error on failure. Freeze a new candidate after a fix and rerun the affected earlier paths. When uncertain, never resend.

## 8. Conventions and remaining gaps

Conventions, taken from the references:

1. Access change (proposal): g revokes and restores p's read grant through a minimal production in-process grant entry. It advances an independent grant revision and leaves Store business `tx_head` and `event_head` unchanged. After a grant change, every call on existing and fresh handles rechecks the current grant. No new public API. D1 steps 7–8, D2 `revoked`, D4 and b10 require it. If no such entry exists, those runs are blocked and reported as an implementation gap. No table edits and no substitutes.
2. Revoked replay: a matching replay returns the original receipt subject to current visibility (fields-store line 26), so there is no new commit and restricted content is withheld. p's log.read returns Denied (line 45). Restoring the grant restores reads, and p then rechecks the original text under its original identity (a14, system-tests reopen step 2). Withdrawn is terminal: no reinstatement (line 43), only permitted status, and resupply needs a new grant and source (b16).
3. Paging end: done=true excludes next. Otherwise next must advance (line 36), and the end offset yields an empty terminal page (line 45). Follow next until done=true. If [510,600) carries next, it must be 600 and the following read returns the empty terminal page.
4. Power runs keep the CSV test names. The fault kind and attempt go in the run record. Suffixes are only for multiple concrete values of one template (inventory naming rule).
5. X is attached in the same append per sample A and read back through s's authorized source (a27, system-tests reopen step 3).

Remaining gaps: digests of the frozen bytes are computed when runnable tests are written. Availability of a designated power-cut device (D6). The deferred items listed in §6.
