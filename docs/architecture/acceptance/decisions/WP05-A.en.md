# WP05-A · Call dispatch, recovery and usage

[WP05](WP05.en.md) · [中文](WP05-A.zh-CN.md) · [Runs](WP05-A.csv) · [Pairs](WP05-A-pairs.csv) · [WP04](WP04-conditions.en.md) · [WP03](../../../fix/2026-12-21-issue5-wp03/trials.en.md) · [T01–T05](../foundation.en.md) · [T12](../memory.en.md)

**NOT_TESTED** · 39 / 171 / 319 / 567 · groups / local pair targets / pair rows / runs · evidence 2, isolate 99, optional 7, state 53, static 1, target 9

Source lines in Core 45470b6 · [P](../../modules/provider.en.md) · [F](../../contracts/fields-runtime.en.md) · [D](../../system/persistence.en.md) · [R](../../system/recovery.en.md) · [C](../../modules/context.en.md) · [S](../../modules/settings.en.md) · [A](../../modules/agent-runtime.en.md) · [K](../../contracts/client-api.en.md) · [M](../../contracts/measurement.en.md)

First check b07, b26, b31, b34 and a12–a13 with a controlled receiver. The independent test executor then demonstrates authorized live a01 before a17–a18, a25 and a31–a32. Per WP03 lines 7–8 and 17–20, lane l in a01 means live service. Other rows use c for controlled peers. Both use production Call, adapter, real Store and cold restart. Test protocol and system behavior only. Defer quantitative memory evaluation. The host prepares legal inputs, clocks, faults, isolated copies and receiver witnesses. Fixture requires authorization, isolation and separate principals. The benchmark executor only submits questions and reads state and published replies from authorized logs.

- Each group lists local targets, pair rows and runs. Cross variant prefixes, cut and profile, defaulting to no prefix, none and normal. Frame cuts denote positions. ↔ changes one factor at a time and + adds boundaries or repeats. Construct names from the first nine columns under WP04 rules. Match the same group and axes with different variants. Count distinct pair_id values using WP04 classes. State, evidence and static comparisons do not directly count as runtime conditions. Chunked a06 and a08 apply only with production support.
- Freeze rights, window, tools and measurement in independent copies. Use checkpoints for interaction and frozen segments for maintenance. Default retry_limit=1 gives two attempts. Prepare at UTC t with deadline t+1000 ms and later capability expiry. Move the deadline farther out when testing capability freshness. Use one representable tick at boundaries. Compare receiver bodies, order and counts with local sends. Report unavailable service observations as UNKNOWN. Permit counts cannot prove receipt. Keep first failure, slot, originals, revisions, attempts, debits, remaining credit, usage and stop private. Exclude content and authentication from normal logs.
- Compare before, after commit and at cold restart. Sending and Uncertain require a current attempt. Only Saved references success and only Closed carries disposition. During local failure retain manual lookup and actually complete independent work. On domain write loss halt dispatch and check another healthy domain. Isolate ambiguous commits and look up the key or slot and attempt first. Reenter only with proven absence and no pending effect. After repair follow a valid recovery to observable results. For terminal states only reuse, append evidence or start separately authorized work. Power loss requires isolated device, sync and restart evidence beyond process exit.
- Parallel checklists detail layout, budget and inspect for P21–32 and observations for P34. Leave disconnected production edges NOT_TESTED. WP06 adds real turns, tools and publication. WP07 adds offline recovery and application entry. Repeat as native task and maintenance owners connect. Never infer external Agent internals under P5 or bypass production constraints to create inputs.

## Check actual evaluation on both sides

In a14 use `proven ∧ transient ∧ attempts_left ∧ before_deadline ∧ backoff_elapsed` with other guards passing. Control transient gives 11111. Expect 0––––, 10–––, 110––, 1110– and 11110 for no_proof, auth, spent, late and too_early respectively. Hold the other time bound valid in a04 and a05. Record actual short circuit separately when both expire. In a26 evaluate `attempt_history_complete ∧ debit_history_complete ∧ no_intent ∧ zero_debit` per generation. Missing proof for the first two cannot establish the last two. Start a28 with all blockers off and enable each separately to prevent advancement.

Record actual file, function, statement, branch, evaluation order, skipped terms, state edge and test name. Skipped – gives no false witness. Separate error, unknown and disconnected paths. For coupled inputs seek legal independent flips at production guards or retain constraint evidence or gaps. Add pairs for unlisted source decisions. Input counts cannot establish coverage. Independently rejoin stems from routes, rebuild unique names, check both endpoints and group counts then cross-check receiver, private originals and reopened receipts.

## First show Master a real save and reuse

### a01 · T02-02 · `save` · P21–24,42–43,54 R23 F14–18 M5

`live` × cut (`after_save`) · 0 / 0 / 1

Once authorized, send one short question without tools through the real encoder and streaming service. Verify one outbound body, complete frames, native stop, visible output and per-field usage. Kill after Saved commits but before delivery. Cold-open by slot and retrieve that response without another send or debit. On failure use a14 and a17–a20. Never resend to obtain a result.

## Slots, time bounds and originals

### a02 · T02-01 · `prepare` · P5,21–24,40 F13–16,36

`same` ↔ `wire`, `endpoint`, `settings`, `instructions`, `tools`, `context`, `budget`, `inspection` · + `new_role`, `new_owner`, `new_ordinal`, `new_generation`, `first` · 8 / 8 / 14

Freeze a slot and vary one valid binding at a time, including equal-length different bytes. Only an exact replay reuses the request, with zero new debits. First prepare commits checkpoint or segment, policy, measurement and request together. Exercise distinct legal slots by role, owner, ordinal and generation, checking predecessors and preventing ID bypass.

### a03 · T02-11 · `prepare` · P56 S33 F15

`valid` ↔ `missing`, `zero`, `negative`, `unrepresentable`, `overflow` · + `exact_fit` × variant (`main`, `task`, `maintenance`) · 5 / 15 / 21

Use 1000 ms. Omit it or supply 0, −1 or one beyond the target type. Also leave only 999 ms until the UTC maximum. Check an exact fit, preparation time, cap and initial zero count.

### a04 · T02-11 · `begin_send` · P41–42,56,62 S33 F15

`before` ↔ `equal` · + `after`, `unresolved_timeout` × variant (`main`, `task`, `maintenance`) · 1 / 3 / 12

With no intents use deadline offsets −1, 0 and +1 ms. At and after expiry close and record waiting while preserving ownership. Separately time out an unresolved committed attempt and reconcile.

### a05 · T02-01 · `limits` · P21,28 F36

`before` ↔ `equal`, `unknown`, `unsupported` · + `after`, `missing_required`, `optional_unknown`, `refreshed_ok`, `refreshed_layout`, `refreshed_budget`, `refreshed_wire` × variant (`assembly`, `commit`) · 3 / 6 / 22

Probe valid_until at −1, 0 and +1 ms and absent, during assembly and at send commit. Advance the clock after a valid fit for the latter. Stop for missing required support, skip unknown optional features. Refresh and repeat layout, budget and wire checks. Replan invalidated requests under slot rules with unchanged attempt history and deadline bound.

### a06 · T01-12 · `read` · P23–24 D44–46,58–61 F14

`pinned` ↔ `changed_template`, `shared` · + `offline_copy`, `offline_gc` × variant (`whole`, `chunks`) · 2 / 4 / 10

Change the default template after freezing while retaining the binding. Reopen and compare every byte, length, digest, measurement, span and actual permit. Count shared references, distinct added bytes and read time. Offline collection preserves live parts. Backup copies stay read-only with no sends.

### a07 · T01-13 · `read` · P23–24 D44–46 R11 F14

`intact` ↔ `missing_object`, `length`, `digest` · + `repair_revoked`, `repair_authorized` × variant (`whole_unsent`, `whole_committed`) · 3 / 6 / 12

Damage only an isolated copy. Mutate declared lengths and use equal-size substitutions for digest failures. Locate reverse edges, deny complete backup and emit no prefix. Repair by original identity and reverify. Recheck current rights before unsent work and reconcile committed attempts first. Repair restores no rights.

### a08 · T01-13 · `read` · P23–24 D44–46 R11 F14

`intact` ↔ `missing_part`, `missing_manifest`, `order`, `part_length`, `part_digest`, `total_length`, `total_digest` · + `repair_revoked`, `repair_authorized` × variant (`chunks_unsent`, `chunks_committed`) · 7 / 14 / 20

Damage only an isolated copy. Mutate declared lengths and use equal-size substitutions for digest failures. Locate reverse edges, deny complete backup and emit no prefix. Repair by original identity and reverify. Recheck current rights before unsent work and reconcile committed attempts first. Repair restores no rights.

## Dispatch and commit

### a09 · T02-01 · `begin_send` · P21–24,56,58 F37

`eligible` ↔ `stale_rev`, `unauthorized`, `withdrawn`, `changed_version`, `changed_budget`, `missing_tool`, `checkpoint`, `settings`, `parked`, `earlier_pending`, `earlier_saved` · + `resume_match`, `closed_allows`, `closed_forbids` · 11 / 11 / 15

Mutate between fit and commit. Check zero sends and debits for the old body. Parked slots get no permit until valid resumption. Interpret saved responses under the original version. Recheck every predecessor and disposition on change.

### a10 · T02-03 · `begin_send` · P41,56 F15,37

`room` ↔ `no_owner_credit`, `no_attempts` · + `both_empty`, `saved_no_credit`, `replenish` × variant (`main`, `task`, `maintenance`) · 2 / 6 / 18

Exhaust Call and owner separately. Closing the spent Call here requires proof of nonacceptance. Owner exhaustion preserves valid Prepared and Saved without self-grant. Check grant, balance and debits. Legal replenishment clears only the quota dependency.

### a11 · T02-02 · `send` · P5,23–24,42 F16,37

`bound` ↔ `other_attempt`, `other_target`, `other_body`, `reused`, `restarted` · + `redirect`, `sdk_drop`, `before_commit` · 5 / 5 / 9

Move a permit once after commit. Check attempt, destination and bytes. Verify rejected second consumption through production types at compile time or runtime guards. Inject redirect and SDK disconnect. Check no second destination or replay and no dynamic authentication in logs.

### a12 · T02-02 · `commit` · P40–46,54 D40 R9,22–23 F36–38

`confirmed` ↔ `ambiguous` × variant (`prepare`, `begin_send`, `save`) × cut (`before_commit`, `after_commit`) · 1 / 6 / 12

Compare known and ambiguous commit outcomes at each cut, before commit or after it before receipt. Reopen by slot, attempt or response. Check prepare references, send debit and unique sequence, or response and stop atomically. Never reconstruct a committed unused permit. Reconcile delivered requests with no saved response.

### a13 · T02-02 · `recover` · P42–46,54 R23 F16–17

`saved` ↔ `sent`, `intent_only` · + `before_intent`, `received_unsaved` · 2 / 2 / 5

Power loss before intent yields zero outbound traffic. Cut after intent before transport, after transmission, after full receive before saving and after save before tools. Distinguish zero, reconciliation and reuse. Check attempt ID, optional remote ID, debit and original tool intent.

## Failure evidence, races and recovery

### a14 · T02-03 · `begin_send` · P41–46,56 F15–16,37–38 R12

`transient` ↔ `no_proof`, `auth`, `refusal`, `capacity`, `too_early`, `late`, `spent`, `revoked`, `no_credit` · + `past_backoff`, `past_deadline`, `retry_zero`, `second_failure` × variant (`direct`, `reconciled`) · 9 / 18 / 28

With proven transient nonacceptance send the identical body a second time when backoff elapses. Also try just after backoff. Both equality with the deadline and later forbid sending. Check a fresh attempt ID, preserved first error, cap and balance. Credential repair never revives a terminal Call.

### a15 · T05-06 · `lookup` · P44–46 C124 R12

`capacity` ↔ `ambiguous` · + `reserve_repaired`, `segment_repaired` · 1 / 1 / 4

Keep rejection evidence and sent digest. Relieve the bottleneck by changing reserve or segmentation separately. Recheck measurement and authority before allowing a valid new slot. Resolve unknown acceptance by original attempt first. A new body cannot bypass this.

### a16 · T05-06 · `prepare` · C124 P56

`improved` ↔ `unchanged`, `id_only`, `reboot`, `no_fit`, `exhausted`, `corrections_spent`, `wait_expired` · + `input`, `protections`, `capability`, `health`, `budget`, `segment`, `page` · 7 / 7 / 15

Freeze versioned assembly, correction and wait bounds. Reboot and unrelated IDs reset none. Retry fitting with real changes to input revision, protections, capability, health, budget, segmentation or page position separately. Continued overflow forbids dispatch.

### a17 · T02-04 · `save` · P45–48,56 F16–17,38 R12

`complete` ↔ `broken`, `missing_end`, `cancel_unconfirmed`, `timeout`, `restarted` · + `before_frame`, `mid_text`, `mid_args`, `confirmed_cancel` · 5 / 5 / 10

After transmission interrupt before the first frame, mid-text, mid-argument and before the terminal frame. No fragment execution or automatic resend. Confirmed cancellation may end waiting while cost remains unknown without proof. Reconcile Sending on reopen.

### a18 · T02-04 · `lookup` · P21,45–46,56 F16–17,38

`matched` ↔ `wrong_attempt`, `incomplete`, `ambiguous`, `unavailable`, `query_failed` · + `missing_remote`, `after_deadline`, `no_credit`, `proven_unaccepted`, `duplicate`, `conflict` · 5 / 5 / 12

Look up the same Uncertain attempt. Show manual handling without query support. Absence of a remote ID does not establish nonacceptance. Accept matching proof after expiry or exhausted credit. Only proven nonacceptance enters a14. Reuse duplicate success and retain conflicts as evidence only.

### a19 · T02-04 · `abandon` · P46 R12,16

`explicit` ↔ `implicit`, `other` · + `late_response`, `independent_grant`, `save_first` · 2 / 2 / 6

Only an explicit Master decision can abandon an unknown attempt. Retain unknown cost, outcome and linked Action dependency. Late responses only add evidence. Separate new authorization clears no prior dependency. Also let save win the race and preserve Saved.

### a20 · T02-04 · `preview` · P34,48 F17,37

`visible` ↔ `hide_all`, `hidden`, `ambiguous`, `revoked` · + `partial`, `original_reader`, `protocol_reader` × profile (`normal`, `fixture`) · 4 / 8 / 16

Start with a neutral frame then interleave private reasoning and visible frames. Check labels and rights per preview. Original-read rights do not include raw frames. No leaks via preview, Log tool, export, reply or runtime logs. In fixture also check scoped projection, gaps and tool intent distinct from publication.

### a21 · T02-01 · `replan` · P56,58 F13–15 S33

`replace` ↔ `send_wins`, `uncertain`, `saved`, `closed_blocked` · + `before_commit`, `after_commit`, `same_window`, `changed_window`, `parked_reboot`, `prior_rejection` · 4 / 4 / 11

Race send and replan on one Prepared. One wins. Closing the old slot and binding its successor commit together. A precommit cut leaves neither change and a postcommit restart sees one successor. Retry, window change, parking, restart and replan never extend time or erase attempts.

## Complete transport and protocol matching

### a22 · T02-02 · `save` · P43,46,48 F17,38

`normal` ↔ `tool`, `length`, `refusal`, `cancelled`, `error`, `unknown` · + `native_absent`, `complete_bad_format` · 6 / 6 / 9

Supply each native stop class under a supporting protocol and separately omit the native value. Check normalized class and raw value. Persist complete success before interpretation. Never execute a length-truncated call. Explicit request rejection follows a14. A terminal frame alone proves no success.

### a23 · T02-05 · `save` · P43,48 F17 A51,57,60

`two_calls` ↔ `duplicate`, `missing_id`, `partial`, `bad_schema`, `unknown_tool` · + `same_bad_new_id`, `corrected_new_response` · 5 / 5 / 8

Complete Saved has prose and two tool intents A and B. Prose remains draft. Verify response, ordinal, call ID and frozen schema. Reject an ambiguous group, never execute truncation, and refer complete malformed output only for bounded repair. Reopen unchanged Saved.

### a24 · T02-05 · `inspect` · P22,30 A57,88–90

`paired` ↔ `missing`, `extra`, `duplicate`, `swapped`, `wrong_id`, `wrong_response`, `wrong_ordinal`, `other_turn` · + `corrected` · 8 / 8 / 10

Encode [A,B] with two legitimate recorded results under the real protocol. Break one relationship per probe. No fabrication or next request. Supply authentic missing receipts and verify an ordered group and one next request. WP06 checks live tools, permissions, repair bounds and steps.

## Renewal only after expiry without an intent

### a25 · T02-16 · `renew` · P56,62–65 F15,39 R13 K46,56

`master_renew` ↔ `resume`, `quota`, `replan`, `retry`, `window` · + `renew_then_revoked`, `renew_other_wait`, `renew_smaller_cap`, `renew_larger_policy` × variant (`on_reopen`, `on_send`) · 5 / 10 / 20

Start WP05 with a legal first Prepared step without tools expiring offline. Check ExpiredUnsent independently on reopen and attempted send. Only with valid owner evidence check the Call side for one predecessor, decision receipt, new Prepared and deadline committed together. Keep the step and cumulative debit. Advance only generation. The new deadline uses the new preparation time plus the valid duration without increasing the attempt cap. Send the successor once through ordinary guards. Mark missing owners untested. Never fabricate receipts. WP06 must repeat on the next step after a genuine successful tool receipt. Check Input, Turn, claims, receipts, debit and zero tool reruns. Repeat for jobs as owners connect.

### a26 · T02-17 · `renew` · P62–65 F15–16,39 R13

`zero` ↔ `intent`, `nonaccepted`, `uncertain`, `saved`, `abandoned`, `no_attempt_evidence`, `no_debit_evidence`, `debit` · + `late_success` × variant (`first`, `middle`, `latest`) · 8 / 24 / 30

Inspect generations one through three. If a pending or terminal earlier state forbids a successor, test denial at that generation and stop. Never invent a legal chain. Separately follow a proven unaccepted predecessor permitting replan with an unsent last generation. Test missing records as isolated copy faults. Reconcile after repair. Late success creates no successor.

### a27 · T02-18 · `renew` · P63–64 K17,46 F39

`authorized` ↔ `not_master`, `no_admin`, `no_object`, `no_decision`, `no_command`, `no_slot`, `wrong_slot`, `no_basis`, `no_revision` · + `speaker`, `observer`, `proposed_tool`, `text_claim` · 9 / 9 / 14

Use direct administration as control. Session speakers, observers, model suggestions and impersonating text cannot administer. Denial reveals no old receipt. After repair look up the original key first and determine from admission state whether a fresh decision is needed.

### a28 · T02-18 · `renew` · P62–64 F39 K46

`eligible` ↔ `stale_rev`, `invalid_basis`, `intent_changed`, `ambiguous_chain`, `successor`, `revoked`, `exhausted`, `ended`, `not_closed`, `other_disposition`, `no_fit`, `invalid_config`, `changed_body`, `overflow` × variant (`preflight`, `commit`) · 14 / 28 / 30

Vary mutable guards separately before preflight and before commit. For facts immutable under legal concurrency verify constraints at the real check. Refit the current legal window or frozen maintenance segment. Denial cannot swap grants, extend time or release other dependencies. Restore each fact. Continue only for surviving authorized intent.

### a29 · T02-18 · `renew` · P64 F15,39 D39–40 R22

`same` ↔ `different_text`, `different_key` · + `replay_revoked` × variant (`first_wins`, `second_wins`) · 2 / 4 / 8

Synchronize on one predecessor and alternate release order. Replay same key and canonical intent. Changed text on that key conflicts. Another key cannot create a second successor. Verify predecessor uniqueness and one transaction for Prepared, checkpoint or maintenance basis and Master receipt. Recheck rights on lookup after revocation.

### a30 · T02-18 · `renew` · P64 D40 R9,13,22

`committed` ↔ `absent`, `unresolved` · + `expired_again`, `fresh_decision` · 2 / 2 / 5

Cut power after commit before receipt or before commit. Separately lose lookup temporarily. Isolate and look up the original command. Reenter with its key only after proven absence. Reopen and check generation and both deadlines. On another expiry replay returns the old receipt. A new decision must recheck the chain.

## Usage by attempt, metric, unit and revision

### a31 · T12-03 · `save` · P52 F18 M5

`zero` ↔ `missing`, `unsupported`, `pending` · + `positive` × variant (`input`, `output`, `cache_read`, `cache_write`, `reasoning`, `cost`) × cut (`first`, `middle`, `last`) · 3 / 54 / 90

Provide the metric only at first, middle or last frame. Distinguish known zero, absent, unsupported and pending. Omission elsewhere cannot erase earlier values. Also test positive values per field. Never infer cache breakdown from totals.

### a32 · T12-03 · `save` · P52 F18 M5

`distinct` ↔ `repeat`, `identity_unknown`, `merge_unknown`, `other_unit`, `other_attempt`, `other_metric` · + `equal_values`, `out_of_order` · 6 / 6 / 9

Replay declared deltas k1=2 and k2=3. Repeating k1 adds nothing. Equal values from distinct frames still add. Preserve conflicting evidence when frame identity or merge rule lacks proof. Never combine across units, attempts or metrics.

### a33 · T12-03 · `save` · P52 F18 M5

`newer` ↔ `older`, `duplicate`, `unknown_rule` · + `gap` · 3 / 3 / 5

Cumulative v1=8 and v2=11 yield 11 in either arrival order. Repeating v2 adds nothing. Interleaved omissions preserve the value.

### a34 · T12-03 · `save` · P52 F18 M5

`agree` ↔ `disagree`, `no_rule` · + `missing_zero`, `corrected_final`, `reversed_conflict` · 2 / 2 / 6

Replay compatible zeros, exclusive 0 versus 512, missing followed by 0 and partial values corrected at the final frame. Apply declared precedence and retain mutually exclusive finals as conflict. Reverse arrival loses no evidence.

### a35 · T12-03 · `save` · P46,52 F17–18 M5

`late_matching` ↔ `wrong_attempt`, `duplicate`, `conflicting` · + `restart` × variant (`saved`, `abandoned`) · 3 / 6 / 10

Late statistics revise evidence only. Recompute independently from authorized frames and compare every revision. Reopen and verify unchanged response, disposition, tool intent, receiver count and Call balance.

## Shared invariants

### a36 · T02-02 · `begin_send` · P21,24,42 F15–16,37

`first` ↔ `stale`, `stale_grant` · + `left_first`, `right_first`, `no_response` · 2 / 2 / 6

Release two senders against one slot at a barrier then swap the winner. Expect one intent, one debit and at most one transmission.

### a37 · T02-02 · `save` · P43,46 F15–17,38

`same_saved` ↔ `other_attempt`, `different_success` · + `late_after_reopen` × variant (`left_first`, `right_first`) · 2 / 4 / 8

Race two responses against one slot in both orders. The terminal state holds only one success reference.

### a38 · T02-04 · `lookup` · P21,45,48 F11,38

`supported` ↔ `absent`, `unknown` · + `transport_failure` × variant (`query`, `cancel`) · 2 / 4 / 8

Look up and cancel according to separate declarations. Never invoke an undeclared feature. Operate on the original attempt. Expose manual handling without lookup. Lack of cancellation does not block lookup.

### a39 · T02-11 · `prepare` · P56,58 S33 F15

`same` ↔ `longer`, `shorter` · + `restart`, `window_change`, `parked_resume` × variant (`main`, `task`, `maintenance`) · 2 / 6 / 18

Explicitly replan after one proven nonacceptance. Original cap is two with one remaining. Restart or window change does not refresh settings. Tighten only under effective authority. Verify predecessor and attempts left.
