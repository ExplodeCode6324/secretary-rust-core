# WP04 · Showing that one condition changes the outcome

[中文](WP04-conditions.zh-CN.md) · [Pairs](WP04-conditions.csv) · [A Storage](WP04-A.en.md) · [B Log](WP04-B.en.md) · [C Observation](WP04-C.en.md) · [D Application](WP04.en.md) · [Fields](WP04-fields.en.md) · [System paths](../system-tests.en.md)

**Scope.** WP04 and later packages referencing this page use [Risk-based testing](../../../../workflows/testing.md) for execution and acceptance. The original template index and targeted evidence methods follow. Apply the detailed procedure to decisions selected for independent influence checks.

Use WP02 v7 `c6eac53` and this batch's contracts. **All cases were NOT_TESTED at the time of the original design.** Design reproducible pairs first and check actual evaluation on the Rust candidate. Input counts cannot tell which conditions have been tested.

## Retrieve both inputs by ID

The [CSV](WP04-conditions.csv) gives both sides of 482 local comparison targets across 105 groups. Each `pair_id` contains the original group ID and a local ordinal. It reuses existing test names without adding runs to the input inventories. Consult the original group and field contracts for prestate, entry, actions, originals, recovery and forbidden effects.

| Register | Local targets | Pair rows | Repetitions |
|---|---:|---:|---|
| [A](WP04-A.csv) | 109 | 109 | One row per target |
| [B](WP04-B.csv) | 253 | 259 | Repeat b17 at each of three cuts |
| [C](WP04-C.csv) | 102 | 181 | Check each profile, write site, delivery surface or preview and rollback |
| [D](WP04-D.csv) | 18 | 18 | Includes static edges |
| Total | 482 | 567 | Repetitions leave target counts unchanged |

- `control_test` and `changed_test` are full test names formed from the first nine original CSV columns. Use exact matches. Restore independent copies of the same baseline, freezing inputs, time, schedule, permissions and durable state except the stated change. Where a template needs multiple concrete prestates, add reproducible variant suffixes and retain the mapping.
- `control_predicate` expresses the fact to inspect as true on the control and false on the change. Compare the respective **local** effects with `if_true` and `if_false`. Find detailed assertions in the source group. Some observations distinguish states, evidence or permissions only. Do not add API error codes, require a Boolean return from the whole call or assume one expression per group. Record the actual direction if the code tests the inverse.
- `design` identifies the first pairing concern. Assign each target one category and verify actual reachability for every pair. Keep missing consumers, incomparable inputs and conditions that cannot be isolated as gaps. A successful return cannot fill them.

| design | Targets | Test author action |
|---|---:|---|
| target | 208 | Hold other applicable prerequisites fixed, change only the named fact and inspect the same decision |
| isolate | 185 | Original inputs may affect several decisions. Produce a comparable pair at the real local check and retain the end-to-end refusal case separately |
| evidence | 43 | Locate the check in the product or evidence consumer. Evidence failure cannot change business outcomes. A test oracle decision earns no product condition credit |
| state | 33 | Use legal prestates and check both transitions. Count a condition only after identifying a shared decision and proving an independent change |
| optional | 7 | a31 requires production chunking. Leave untested while disabled |
| static | 6 | For d04 retain module dependencies, compiler or edge review evidence. Exclude from runtime counts |

Run the other 14 groups too. a17, a18, a21–23, a32 and a38 cover races, cuts and repeated checks. c07, c18–20, c26, c28 and c33 cover permissions, paired runs on the same revision, interruptions, retention and boundaries. Add pairs for new decisions found during implementation even if no pair was planned here.

## Specify truth, actual evaluation and state change

These examples model the [health](../../contracts/diagnostics.en.md) and [persistence](../../system/persistence.en.md) contracts. 1 means true, 0 false and `–` skipped. Examples assume left-to-right short circuiting. Capture the real order if production differs. A skipped condition provides no truth evidence even with known inputs. Distinguish unknown, denied, inapplicable, evaluation error and lost evidence.

### b32 · When to degrade

Start with an enabled, healthy component. Pin retry limits and deadline, excluding other faults. H is a hard failure, E exhausted retries, T elapsed time beyond the deadline and S lack of progress. Check `H ∨ E ∨ (T ∧ S)`. Use the smallest representable clock step and record start, current time and actual progress. Run each row separately.

| Template | Prepared HETS | Evaluated | Expectation |
|---|---|---|---|
| normal | 0001 | 000– | No degradation |
| hard | 1001 | 1––– | Degraded |
| retry_left | 0001 | 000– | One retry left |
| retry_exhausted | 0101 | 01–– | Degraded |
| deadline | 0001 | 000– | Deadline reached but not exceeded |
| over_deadline | 0011 | 0011 | Degraded |
| progressing_lag | 0010 | 0010 | Show lag with ongoing progress |

For b32.1–4 pair rows one and two, three and four, five and six, then six and seven. Each pair changes one bit and reverses the decision. Combine a hard failure with exhaustion separately to check first cause and skipped checks. For b32.5 hold the failure fixed and change persistence availability only. Verify cause persistence or explicit process-only reporting without changing the underlying failure. Check unrelated healthy reads and run b33 after repair.

### b33 · What remains after a passing probe

In Degraded, separately pass and fail a probe. Passing reaches Recovering only. Exclude relapse. R denotes successful actual read of the affected function, Z no backlog and A at least one batch advanced. Recovery requires `R ∧ (Z ∨ A)`.

| Template | Prepared RZA | Evaluated | State |
|---|---|---|---|
| backlog_one_advanced | 101 | 101 | Healthy |
| actual_failed | 001 | 0–– | Cannot return to healthy |
| backlog_one_stalled | 100 | 100 | Cannot return to healthy |
| backlog_zero | 110 | 11– | Healthy |

For b33.2 use rows one and two to vary read success after one batch advances. If the same legal setup cannot reach 001, vary only R at zero backlog with 110 and 010, add the corresponding actual_failed subcase and retain the constraint on the original pair. For b33.3 vary only A in rows one and three. For b33.4 vary only Z in rows three and four. Never invent advancement with no backlog. Test relapse back to Degraded separately. Save health epoch, probe and read receipts, actual before and after watermarks and the recovery event.

### c05 · Preflight and short circuiting

Use the isolated same-disk setup from [C](WP04-C.en.md). K means reliable measurement is possible, B sufficient in-flight budget, L low watermark, F free bytes and W batch size rounded up to allocation granularity. Require `K ∧ B ∧ (F−W>L)`. Budget and device space are independent.

| Variant | Input | Evaluated | Expectation |
|---|---|---|---|
| above_l | Exact budget, remainder L+1 | 111 | Allow this write |
| equal_l | Exact budget, remainder L | 110 | Stop writing this volume |
| budget_short | Budget short by 1, remainder L+1 | 10– | Stop writing this volume |
| sample_failed | Same provisioned space, sampling fails | 0–– | Stop writing this volume |

Use row one for c05.1, .2 and .3. For .3 the remainder is untrusted after failure. Never fill in 011. If measurement success is a separate early return, prove both arms there. For a coupled expression retain the nearest legal pair and unproven part. Include L−1 at all five sites under both profiles. Verify no attempt to finish the old volume after failure, independent alerts and a minimal business write receipt. Follow c06 below, at and above the high watermark to check suppressed probes, preflight and actual recovery. Resource loss after the check exercises a different failure site and provides no preflight refusal evidence.

## Keep early refusal separate from deeper coverage

- For a13 look up the original key, then compare canonical intent on the corresponding constructible commands. If target and body changes only cause the same digest comparison to fail, retain both counterexamples and count the condition once. In a24, a27, b13 and c25 distinguish a wrong declared length, equal-size substitution and actual truncation. A truncation that also breaks the digest cannot prove the digest flip alone. Link and regular-file checks may be coupled. Record the actual refusal site.
- For b04, b05, b27 and c14 build two individually valid views in one domain. Check token integrity first, then vary one binding at the actual comparison. Test raw token tampering separately. Authentication failure cannot prove later comparisons ran. In b10.8–9 pause the continuation control before release too, then release without any change. Pause the mutation identically and withdraw only the source or its upstream there. Check refusal, no released bytes and unrelated reads. For T06-05 resupply confirm the original terminal state under b16 before testing a new source via append.
- In b21, b23 and c13 keep authorization and upper bound fixed. Preserve an independently verifiable complete set first, then substitute only the page under test. If page loss also breaks intervals and total, the original example proves only overall refusal. Supply valid prefixes and single mismatches at the actual interval and total checks. Redelivery of the same page can pass after deduplication. A forged duplicate member cannot be certified. Report insufficient evidence as UNKNOWN without changing a successful receipt.
- The c34 pairs use different records. Keep source facts fixed for each. Supply an authorized dependency closure only where dependencies exist and an independence proof only where there are none. The two tests check their respective paths. Do not infer independent coverage of a single disjunction across records. Keep d04 static evidence out of runtime traces.

### Fields and new statements

Pair [field inputs](WP04-fields.csv) separately by field and context. For a required field compare valid and missing, then separately supply null, the wrong type and out-of-range values. Optional absence and valid presence can both pass. Check both default and decode paths. Exercise producer errors at the first real validation, publication or recovery point, using type proof when unconstructible. Never add an injection interface for coverage.

For each of f008, f021–022, f064, f078–080, f084 and f090 use `required ⇒ present` with on_valid, on_missing and off_missing, then check off_present. When mode or operation changes multiple prerequisites, evaluate independence only at a shared check. For an update remove only target, only expected_rev and then both. Verify refusal and short circuiting. Restore both fields for a first withdrawal only after proven rejection while the source remains Available. Never update a withdrawn source. Only the production withdrawal commit generates f064. For f084 take done and presence of next through 00, 01, 10 and 11. Only 01 and 10 satisfy exactly one. For 01 also check forward, stationary and backward cursors. For f131 and f132 only 11 conflicts. 00 selects the default authorized stream. Keep these field assertions separate from the 482 comparison targets.

## Conditions in the first demonstration

Reopen cold for a22 same × after_commit_before_receipt. Establish the original commit state, decide whether reentry is possible, then read the receipt and source under current permissions. Record the three decision sites and use controls from a20, a14 and b01.

| Decision | Change only | Required observations |
|---|---|---|
| a20 original-key state | Fix the request. Compare a proven precommit rollback with a lost acknowledgment after commit | Only the former can commit once under the same key after excluding pending effects. Reuse in the latter. Block lookup on each copy separately to force uncertainty without key replacement |
| a14 current access | Keep the committed receipt, principal and source. Revoke read access only | Read the original transaction and authorized content when allowed. Withhold restricted fields on revocation. Neither side may produce another command effect. Restore permission and query the old receipt |
| b01 first character capacity | At byte 254 of the 600-byte sample compare limits 3 and 2 | Return [254,257) for the former and Capacity(3) without advancement for the latter. Restore 3 and actually read from the same position. Separately compare end 600 with out-of-bounds 601 at limit 3 |

Vary lookup availability and commit status separately. Failure to query gives no trustworthy observation of absence. Leave the value unknown. The two commit schedules provide system controls. Condition evidence also needs the actual code handling reconciliation results. Preserve the original, digest and successful receipt for an unrelated command.

## Demonstrating coverage in a coding Issue

1. The test executor freezes contracts, inputs, truth vectors, before and after states and recovery assertions first. On the candidate map every executable statement, branch edge, atomic Boolean occurrence and state edge to tests in both directions. Include each match arm, guard, short circuit, propagated error, early return, timeout, cancellation and reopen. Count a condition once even when reached by multiple templates. Check expressions with the same name at separate sites individually.
2. Keep at least `candidate, source_path, function, statement, decision, condition, pair_id, test_name, attempt, setup, changed_input, evaluated, truth, branch, before, after, unrelated_progress, recovery, evidence, result` per observation. Distinguish occurrences by source location. Capture original evaluation without introducing side effects. For new decisions without controls add both inputs and link the original group. Preserve the first error and raw evidence on any failure, then freeze a new candidate to retest.
3. Report executed statements / executable statements, taken edges / branch edges and observed transitions / legal transitions separately. For N actual Boolean occurrences list 2N true and false targets and count conditions with both observed. Separately report independently proven flips, justified constraints and missing evidence, totaling N. Unreached, skipped, unknown and unevidenced conditions earn no truth credit. Failed runs can establish reachability without proving acceptance. For constraints supply code, type or state evidence and the nearest legal pair. If verification is unavailable, name the owner Issue, condition, cause and missing entry. Do not claim complete coverage.
4. Observe both true and false for each reachable condition. Check independent influence separately. When the outcome changes but other conditions also change, report observed truth values only. Keep missed reachable conditions as acceptance gaps in the denominator.
5. Verify [system paths](../system-tests.en.md) for visible outcomes and fault recovery independently. Internal instrumentation is for development tests. Black-box executors cannot inject probes or force evaluation. This work yields no quantitative memory-effectiveness result.
