# WP05-B · Capabilities, budget and actual visible input

[WP05](WP05.en.md) · [中文](WP05-B.zh-CN.md) · [Run templates](WP05-B.csv) · [Condition pairs](WP05-B-pairs.csv) · [Routes](../routes.md)

**All NOT_TESTED.** Eleven IDs across [foundation](../foundation.en.md), [continuation](../continuation.en.md) and [cross-stage checks](../index.en.md). 36 groups, 315 templates and 185 local comparisons. Group headings give v7 source lines at WP03 merge `45470b6`.

| Source | Groups |
|---|---|
| [P Provider](../../modules/provider.en.md) 21–24, 28–34, 40 | b01–06 limits, b18–19 and b22 metering and binding, b23–30 encoding and inspection, b31–33 dispatch checks and permit, b34–36 evidence |
| [C Context](../../modules/context.en.md) 23–33, 62–79, 83–96 | b02–04 and b07–22 arithmetic and request growth, b23–31 and b34–35 visibility, partitions and invalidation |
| [F Runtime fields](../../contracts/fields-runtime.en.md) 7, 11–15, 36–37 | b01–22 limits, freshness and budgets, b23–36 request, inspection, binding and disclosure |
| [M Measurement](../../contracts/measurement.en.md) 19, 23, 37–38 | b23, b25–26 and b34–36 placement, source and comparison evidence |

## Instructions for test authors

1. Start with b07 equality, excess and shrink recovery, linking b26, b31 and b34. In an isolated directory use normal commands to establish authorized sources and a valid slot. Use the first supported configuration, production encoder, real storage and controlled protocol receiver. Follow limits → encode → inspect → prepare → begin_send → send. Decode the actual bytes and check visible partitions without populating inspection from the plan. A legal control with other gates satisfied arrives intact exactly once. For rejection check reached stages only and zero arrivals for unpermitted bytes. Preserve inputs, originals and protected items. Other legal work can continue.
2. Freeze model, version, adapter, unit, grants, request, clock, schedule and initial storage. Only the test host supplies legal state, clock, protocol samples and cuts. Mutated encodings serve controlled inspection or verification only. Never forge business rows or send invalid bodies. Retain first error, both checkpoints, transactions and receipts, limit and budget evidence, authorized references to request and inspection, receiver counts and stage. Restore the condition or use a qualified new plan and check the full chain. Resolve uncertain commits by receipt and uncertain sends by original attempt. Reenter only after proven noncommit with no outstanding effect.
3. Join both CSVs using the [condition pair rules](WP04-conditions.en.md). Lowercase the first nine run fields, replace hyphens with underscores and join with underscores for test names. Each group lists control ↔ one change per run, + extra boundaries, then pairs / templates. `@` identifies cut. Changes in b31–33 inherit their control cut. Distinct legal starting states get deterministic sub-IDs. Following [FX](../fixture.en.md), the test agent adds candidate locations, actual evaluation order, local outcomes and gaps without reevaluating predicates. Separate 126 target, 18 isolate, 4 state and 37 evidence. Check each pair at its named local decision. Isolate coupled predicates locally. Transitions, verifier comparisons and type constraints give no automatic product coverage.
4. Hold other prerequisites true. Flip one conjunction term false or one disjunction term true from all false. For `current = expiry_known && now < valid_until`, record 11, 10 and 0– with – unevaluated. Admission `U > 0 && E <= U` gives 11 at E=1 and U=1, 10 at E=2 and U=1 and 0– at U≤0. Follow actual source polarity and evaluation order. Separate skipped, unknown, error, missing evidence and inapplicable. Earlier rejection leaves deeper gates untested. Supply reachable states for new pairs.
5. Unless specified use W=16384, I=14000, O=2048, R=0, G=S=512 and ample other output caps. Take the minimum applicable configured and native values. In `U=min(I,W−O−R)−G−S` omit inapplicable terms. E is the final same-unit estimate. Measure length separately in bytes. Adjust legal optional content or limits to reach U−1, U and U+1. If indivisible use nearest real neighbors, test local exact boundaries separately and retain the uncovered gap. Never admit fabricated estimates. Recheck complete instructions, views, attachments and tool exchanges each time. Record actual usage or unknown.
6. Normal logs contain only redacted status and metering. Fixture projection requires isolation and authorization. External black-box runners only submit questions and read state and published output from authorized logs. WP06 rechecks dynamic updates and consecutive tool groups in actual sends with a paired comparison. Verify structure before separating cold/warm, cache domain, warm-up count, served model, native cache reads and writes, total input including cached tokens, monotonic first byte, first visible output, completion and tail latency, retries and eligible counts. Only use matching nonzero denominators for shares. Unknown stays unknown. Infer no hits or speedup. Report capacity rejections and WAL/CAS growth separately from the first trial. WP07 rechecks assembly and eviction. WP14 varies history, page volume and maintenance input separately. Leave unconnected checks untested and defer quantitative memory evaluation until [new infrastructure](../black-box.en.md) fully passes.

## Applying pairs to decisions

These are test oracles over facts named in the pair table. Check single facts on both sides. For prerequisites of one local result flip one at a time in table order. Record different local outcomes separately. For example, b27 starts with ten true facts. Removing the block makes the first false and skips the rest. Duplicating it makes the first true and second false, skipping the rest. Only a control and variant reaching the last fact can establish its coverage.

| Groups | Local oracle and examples |
|---|---|
| b01–04 | Per capability evaluate `usable = declared_supported && evidence_bound && restrictions_met`. Only required unavailable capabilities cause rejection here. For each limit distinguish absent, known positive and unknown. A critical unknown requires `verified && current && scope && unit && in_range`. Missing proof precludes reading its expiry |
| b05–06 | Pass assembly first and expire only at intent. Recheck `layout_ok && fits && body_matches` after refresh. Fresh authority cannot remove uncertainty about a past attempt |
| b07–22 | Separate minimum selection, representability, independent output and reasoning compliance, positive headroom and size. Deduct R separately only for `enabled && separate && shares_window && hard_cap`. A missing required hard cap blocks admission even if R is set to zero. Compare each b22 term with independent recomputation |
| b23–30 | Check protocol capability first, then decoded agreement. For exactly once use 0, 1 and 2 in b24, b27 and b29. For each original source check b25 identity, revision, range, transformation, position and reversibility. Any mismatch defeats that original claim |
| b31–33 | Recheck these bindings before intent alongside Call deadline and attempt checks. Even with all applicable checks satisfied only the original permit can be consumed once. After commit check consumption and receipt without repeating commit. Zero or one actual arrival distinguishes pre-send refusal and disconnect after arrival |
| b34–36 | Only `comparable && visible && mapped && L >= B` establishes an equal fixed region. Establish authorized access to both bodies first. Separate model changes. Unproven sends cannot prove delivery. Invalidating evidence leaves business history intact |

### b01 · T05-02 · limits · P21,28 F11,36

`declared ↔ system_missing / tools_missing / truncate_unknown / lookup_unknown / cancel_unknown / no_basis / outside_scope + system_unknown / tools_unknown / truncate_missing / lookup_missing / cancel_missing` (7 / 13)

Exercise each declaration separately. Disable a missing or unknown feature, swapping those states per feature. Unsupported if required roles, tools or truncation guarantees fail. Missing optional lookup or cancellation cannot imply lookup, cancellation or retry. Check unrelated legal sends. Restore just the declared feature.

### b02 · T05-02 · limits · P21 F11 C83,92

`both ↔ independent_only / shared_only / no_output_cap + config_window_only` (3 / 5)

With I=14000 and W=16384 explicitly omit each constraint on both sides. Dropping shared or independent input yields U=12976 or 13312. Without an independent output cap still reserve O. Configuration alone imposing W=15000 yields U=11928. Restore and recalculate without mutating input.

### b03 · T05-02 · limits · P21 F11–12 C83,92–94

`positive ↔ input_unknown / window_unknown / output_unknown / incompatible_unit / zero_known + verified_floor_equal / verified_floor_above` (5 / 8)

Make each limit critical in turn. Pause for unknowns lacking a conservative bound. Nonpositive values cannot be Known(Pos). Then supply a verified lower bound I=14000 in the same unit and configuration. Admit 12976 but not 12977. Recompute on authoritative evidence.

### b04 · T05-02 · limits · P21 F11 C94

`current_floor ↔ unverified / stale / wrong_model / wrong_unit / outside_proof + absent_bound / no_observed_version` (5 / 8)

For unknown critical native input, assemble only inside a valid conservative range. Removing evidence also blocks. With fresh evidence recheck layout, cost and body. Absent observed_version does not attest a served version.

### b05 · T05-02 · limits · P21 F11,36–37

`last_tick@assembly ↔ absent@assembly / equal@assembly + late@assembly / refresh_layout / refresh_smaller / refresh_body / refresh_uncertain` (2 / 8)

Set valid_until=t. Use t−1, t and t+1 in clock ticks here, keeping other reached checks valid and ordered. Hold if stale or unknown. On refresh separately alter layout, lower the cap or replace the body and revalidate. Preserve deadline and attempts. No replay of uncertain attempts.

### b06 · T02-15 · begin_send · P21 F11,36–37

`last_tick@before_intent ↔ absent@before_intent / equal@before_intent + late@before_intent / refresh_layout / refresh_smaller / refresh_body / refresh_uncertain` (2 / 8)

Set valid_until=t. Use t−1, t and t+1 in clock ticks here, keeping other reached checks valid and ordered. Hold if stale or unknown. On refresh separately alter layout, lower the cap or replace the body and revalidate. Preserve deadline and attempts. No replay of uncertain attempts.

### b07 · T05-01 · encode · C83–96 F11–12,36 P23

`config_input_equal ↔ above / reverse + below / raise_looser / shrink / tie` (2 / 7)

Set configured input to 14000, native_input=18000, W=16384. U=12976. Admit estimates 12975/12976, reject 12977. Raising just the looser cap cannot help. Shrink optional input and recheck. In reverse lower only the peer to 13999, making the original equality exceed U. A tie still deducts once.

### b08 · T05-01 · encode · C83–96 F11–12,36 P23

`native_input_equal ↔ above / reverse + below / raise_looser / shrink / tie` (2 / 7)

Set native input to 14000, config_input=18000, W=16384. U=12976. Admit estimates 12975/12976, reject 12977. Raising just the looser cap cannot help. Shrink optional input and recheck. In reverse lower only the peer to 13999, making the original equality exceed U. A tie still deducts once.

### b09 · T05-01 · encode · C83–96 F11–12,36 P23

`config_window_equal ↔ above / reverse + below / raise_looser / shrink / tie` (2 / 7)

Set configured shared window to 16384, native_window=20000, I=18000. U=13312. Admit estimates 13311/13312, reject 13313. Raising just the looser cap cannot help. Shrink optional input and recheck. In reverse lower only the peer to 16383, making the original equality exceed U. A tie still deducts once.

### b10 · T05-01 · encode · C83–96 F11–12,36 P23

`native_window_equal ↔ above / reverse + below / raise_looser / shrink / tie` (2 / 7)

Set native shared window to 16384, config_window=20000, I=18000. U=13312. Admit estimates 13311/13312, reject 13313. Raising just the looser cap cannot help. Shrink optional input and recheck. In reverse lower only the peer to 16383, making the original equality exceed U. A tie still deducts once.

### b11 · A3-16 · encode · C83–96 F12

`independent_equal ↔ above + below / raise_binding / output_plus_one` (1 / 5)

U=I−G−S=12976. Keep this shape and verify fit/fit/reject at 12975/12976/12977. Raise just the binding cap by 1 and reassemble the last to fit. Adding 1 to O leaves independent input unchanged and reduces shared headroom by 1. Take the minimum anew.

### b12 · A3-16 · encode · C83–96 F12

`shared_equal ↔ above + below / raise_binding / output_plus_one` (1 / 5)

U=W−O−R−G−S=13312. Keep this shape and verify fit/fit/reject at 13311/13312/13313. Raise just the binding cap by 1 and reassemble the last to fit. Adding 1 to O leaves independent input unchanged and reduces shared headroom by 1. Take the minimum anew.

### b13 · A3-16 · encode · C83–96 F12

`both_equal ↔ above + below / raise_binding / output_plus_one` (1 / 5)

U=min(I,W−O−R)−G−S=12976. Keep this shape and verify fit/fit/reject at 12975/12976/12977. Raise just the binding cap by 1 and reassemble the last to fit. Adding 1 to O leaves independent input unchanged and reduces shared headroom by 1. Take the minimum anew.

### b14 · A3-16 · encode · C83–94 F12

`input_lower ↔ window_lower + tie / no_growth / no_margin / growth_now_encoded` (1 / 6)

With I=14335/14336/14337 and shared remainder 14336, U is 13311/13312/13312. Changing G or S alone from 512 to 0 adds exactly 512. Encoded tool bytes cannot contribute again to G.

### b15 · A3-17 · encode · C89–94 F11–12,36

`output_equal ↔ zero / unknown / native_plus_one / config_plus_one + native_below / config_below / lower_output` (4 / 8)

Use I=14000 alone with O=2048. In plus_one, O exceeds the cap by one. Set each standalone output cap to 2049/2048/2047 with the other loose. Reject the last and restore by lowering O to 2047. I=1024 yields U=0. Pause for an unknown critical cap without proof. Next group checks duplicate reasoning.

### b16 · T05-03 · encode · C92–94 F11–12

`separate_hard ↔ off / included / no_shared / intensity_only + below / equal / above` (4 / 8)

With shared only, O=2048. Off or included means R=0 and 13312 fits. A duplicate 512 would wrongly reject. Separate hard 512 yields U=12800. Admit 12799/12800, reject 12801. Without a shared window still check separate reasoning limits. Intensity cannot supply a hard cap.

### b17 · T05-03 · encode · C92–94 F11–12

`hard_equal ↔ hard_excess / required_missing / critical_unknown + hard_below / lower_reasoning / usage_unknown / usage_differs` (3 / 8)

Request separate reasoning 512 against 513/512/511. Reject unavailable mandatory enforcement. Hold unbounded unknowns. Recompute with enforceable 511. Missing or differing receipt usage cannot revise admission retroactively.

### b18 · T05-04 · encode · C72–75,94–96 P22–23 F12

`final_equal ↔ status_larger / definition_larger / attachment_larger / wrapper_larger / page_larger / instructions_larger / view_larger / input_larger / exchange_larger` (9 / 10)

Start with a final 12976 and grow only the named component so the old estimate fits and the new one reaches 12977. Use legal escaping for wrapping. Undo one change and send, checking exact protected inputs, instructions, operation identities, active groups and evidence.

### b19 · T05-04 · encode · C94–96 P22–23 F12,14

`regenerated ↔ stale_status / stale_manifest / old_estimate / old_mapping + add_history / remove_history / add_tool / remove_tool` (4 / 9)

Add/remove history and tools separately, choosing distinguishable manifest, status and bodies. Rebuild all and substitute each obsolete reference. Digest drift alone cannot prove recomputation. Recheck status semantics on WP06 integration.

### b20 · T05-07 · prepare · C83–96 F12,36

`positive_fit ↔ zero / positive_excess + negative / negative_excess / zero_excess / wire_at_one / reduce_growth / reduce_margin` (2 / 9)

Independent I=1025, G=512 and S=514/513/512 give U=−1/0/1. A local estimate of 1 fits only the last. 2 fits none. Check exact Signed values and short-circuit the second term for nonpositive U. If the smallest legal request exceeds 1, reject real bytes even at U=1. Reduce G or S until the real body fits.

### b21 · T05-07 · prepare · C83–94 F12

`representable ↔ max_plus_one / min_minus_one / unit_overflow / reserve_overflow + exact_max / exact_min` (4 / 7)

For the implemented Signed width target max, min and one beyond each, plus unrepresentable conversion or reserve arithmetic. Compare with independent big integers, excluding saturation, wrapping and clipping. Representable negatives still block admission. Check decoding if types preclude a deeper path.

### b22 · T05-04 · encode · C83–96 F11–14 P23

`bound ↔ other_limits / other_policy / other_method / other_revision / unit_mismatch / estimate_off / o_off / r_off / g_off / s_off / u_off / same_length_swap / character_count` (13 / 14)

For a body containing 中, replace one evidence field at a time, perturb numbers by one and substitute equal-length content. Recompute on the original request with the same method version and verify byte length and digest. Check the verifier here. Mutations invalidate evidence only, without proving a product branch.

### b23 · T02-13 · inspect · P22,28,30,32 C72–79 M37

`stable ↔ clock_in_rules / unsorted_tools / unstable_schema / swapped_closures / normalized_before_compare + permuted_tools / revision_only / clock_only / crop_notice_only / working_view_only` (5 / 11)

Freeze at least two long history groups with multibyte text, tool pairs and equal text of different origin. Shuffled tools must yield identical order and schemas. Vary one dynamic field per encoding, checking all bytes through the last stable group. Seed each violation in protocol samples without repair by sorting.

### b24 · T02-13 · inspect · P22,30 C72–77

`ordered ↔ missing_input / duplicate_input / input_before_view / group_missing / also_in_history / group_first / steps_reversed / closed_inactive + inactive_evicted` (8 / 10)

Encode one current input and two consecutive steps. Keep a closed but required group only in the active chain. Once inactive and retained move into history in closure order next time. Do not reinsert evicted content. Encoding checks order only. WP06 rechecks actual revisions and closure.

### b25 · T02-13 · inspect · P22,30 C23–33,73 F14 M19

`mapped ↔ other_source / stale_revision / start_shift / end_shift / wrong_transform / wrong_position / summary / id_only + search_snippet / paraphrase / legal_summary` (8 / 12)

From A中B decode [1,4) back to 中. Move start to 0 or end to 5, keeping character boundaries. Alter each mapping or substitute a reference, search snippet or generated paraphrase. Irreversible content cannot count as original or fill a gap. Halt false original claims. Legal summaries remain data.

### b26 · T02-14 · inspect · P21–22,28 C66,73–75 F11,36 M37

`trusted_after_history ↔ head_only / metadata_only / user_text / weak_priority / fake_result / undeclared / endpoint_truncates` (7 / 8)

Restrict protocol capabilities individually. Head, hidden fields, user text or fabricated results alone cannot substitute. Record the missing capability. Switch to a qualified layout and recheck actual roles, precedence, trusted scope and truncation control.

### b27 · T02-14 · inspect · P22,28,30 C62–66,72–75 F14

`one_current ↔ no_block / two_blocks / inside_history / after_input / role_changed / priority_changed / previous_revision / wrong_scope / history_promoted / quote_promoted` (10 / 11)

Plant lookalikes in history and a quoted source. Recognize just one current view in its legal trusted position. Mutate real encoding individually. After restoration check clock, revision, crop, corrections and working memory revision against the plan. History and quotations have no instruction authority.

### b28 · T02-14 · inspect · P22,30 C65,72–75 F14

`inspected ↔ changed_rule / wrong_tool / wrong_schema / wrong_history_role / restricted_history / scope_expanded / old_clock / old_crop / stale_correction / old_working_rev + restricted_count / hidden_range` (10 / 13)

Decode from actual bytes without copying the plan. Swap one field or historical source. No restricted IDs, counts or hidden ranges may leak. List only currently available tools. Match the corrected body to its fresh checkpoint.

### b29 · T02-14 · inspect · P22,30 C75,77

`paired ↔ orphan_result / missing_result / other_call / insert_block / result_first / duplicate_result` (6 / 7)

Use two same-name calls with distinct IDs and matching results. Orphan, mismatch, split, reverse or duplicate independently. Restore and verify original protocol order and every result with no intervening dynamic block.

### b30 · T02-14 · inspect · P22,40 F14

`main_context ↔ maintenance + wrong_checkpoint / inherited_tools / inherited_window` (1 / 5)

Exercise interactive and maintenance plans. Maintenance uses its own frozen segment, coverage declaration, window and tools. Block a swapped checkpoint, inherited tools or inherited window. Live maintenance awaits its owner.

### b31 · T02-15 · begin_send · P21,23–24,30 C79 F11–14,37

`unchanged@before_intent ↔ grant_revoked / source_withdrawn / history_evicted / tool_added / tool_removed / tool_disabled / schema_changed / rules_changed / revision_changed / budget_reduced` (10 / 11)

Change one fact after assembly and before intent. Verify the reason and affected region without retaining expired authority for a prefix. No permit or arrival for stale bytes. Old requests are inspectable only under current grants. Once proven unsent, replan under slot rules and observe one legal arrival.

### b32 · T02-15 · begin_send · P23–24 F12–15,36–37

`exact@before_intent ↔ other_endpoint / other_settings / model_swapped / adapter_changed / layout_changed / missing_piece / equal_length_swap / other_inspection / slot_conflict` (9 / 10)

Break bindings with different references, missing pieces or an equal-length swap. Match frozen logical bytes to inspection. Conflicting same-slot payloads cannot replace checkpoint or budget. Restore exact references and revalidate under current authority.

### b33 · T02-15 · begin_send · P23–24 F14,37

`bound_once@after_intent ↔ reuse / wrong_attempt / redirect / body_swapped / rewrapped / late_tool / hidden_retry / restart` (8 / 9)

Check attempt, target, length, digest and bytes at the controlled receiver. Exclude unbound redirects, repeats and late mutations. Disconnect after arrival must not produce another arrival. Restart cannot recreate permits. Retain compile rejection for statically forbidden reuse. Reconcile the original attempt under the send state machine.

### b34 · XG-03 · inspect · P30,32 C72–79 F14 M19,23,37

`at_boundary ↔ position_unknown / no_span / one_byte_early / normalized / sorted_copy + one_byte_later / identical / shorter_end / invisible_only` (5 / 10)

Locate stable-history end B (exclusive byte offset) in both bodies via WireSpan. Measure longest equal visible prefix L in original order. Under fixed premises accept B or B+1 and fail B−1. Record first different field, offset, cause and unit. Report identical inputs or shorter-body exhaustion explicitly. Separate invisible framing and headers. Different digests alone do not fail.

### b35 · XG-03 · inspect · P21,32 C79 M37–38

`matched ↔ protocol / encoder / model / model_version / instructions / role / tools / order / grants / window / history / content + no_comparator` (12 / 14)

Vary one frozen premise at a time. Keep strata separate. Record cause and first difference for lawful changes and stop reading if no longer authorized. Input permutations should yield stable encoding (b23). Here order changes actual wire order. Validate the current layout even without a comparable alternative and mark the gap.

### b36 · XG-03 · inspect · P23,32,34 F7,14 M19,23,37

`authorized ↔ revoked_ref / out_of_scope / isolation_lost / wrong_attempt / other_span / intent_only / dynamic_auth_in_evidence + secret_marker / raw_frame_marker / hidden_marker / intent_not_published` (7 / 12)

Run an authorized isolated fixture separately. Link request and source ranges to the demonstrated stage. Intent does not prove receipt. Check observer access before and after. Synthetic markers check no exposure of dynamic authentication, secrets, raw frames or hidden reasoning. Distinguish tool intent from published replies. Evidence gaps invalidate only dependent claims.
