# WP07-E · Contrasts and live paths

[中文](WP07-E.zh-CN.md) · [WP07](WP07.en.md) · [Series](Series.en.md) · [CSV](WP07-E.csv) · [Pairs](WP07-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · Families / groups / local targets / pair rows / inputs / live subset · 94 / 112 / 499 / 626 / 780 / 3

In g05 mask the link to the two originals in the next wire request alone. An answer can still be checked but use is unproven. Then keep that link and remove evidence of adopting the correction. Judge delivery and use separately. Use l01 for real cold reads, l02 for a separate observer toggle and l03 for read-only offline restore.

Use the stage plan for setup and equivalent copies per pair. Entry numbers refer to that language at `053c49e`. Look up full conditions, protections and recovery by family. For e use the left endpoint in Pairs as control across the indicated axes and profiles. For g start all true and remove one term at a time. Check that branch or proof without inferring unrelated failures. Keep l evidence separately by full test name. The last column counts inputs / pair rows.

For FX-17 change only the switch first, then add a slow reader or continuous polling while enabled. In FX-32 set F − W to L+1, L and L−1 at five write sites. In the first FX-33 group start with ample room and vary batch budget, sampling, queue and competing writer separately. In the last three groups start stopped with F at H−1, H and H+1. Below H no probe is allowed even with an affordable next batch. At or above H a failed preflight forbids probing. Test probe success and failure only after preflight passes.

| Group · family | Entry · line | Variant → local check, conjuncts or live test | Axis / profile | Counts |
|---|---|---|---|---|
| e01 · T01-01 | [accept · 15](../foundation.en.md) | initial → accepted · replay → reuse · cold_replay → reuse · second_client → reuse | none / normal | 4 / 3 |
| e02 · T01-02 | [receipt · 16](../foundation.en.md) | same → reuse · intent → conflict · route → conflict · target → conflict · expected_rev → conflict · revoked → deny | none / normal | 6 / 5 |
| e03 · T01-03 | [append · 17](../foundation.en.md) | complete → published · temp_write → invisible · before_sync → invisible · published_no_commit → orphan | none / normal | 4 / 3 |
| e04 · T01-04 | [commit · 18](../foundation.en.md) | success → one_receipt · domain_failure → rollback · event_failure → rollback · reference_failure → rollback · receipt_failure → rollback · lock_lost → stop_dispatch | none / normal | 6 / 5 |
| e05 · T01-05 | [receipt · 19](../foundation.en.md) | committed → reuse · uncommitted → same_key_after_check · unresolved → isolate | none / normal | 3 / 2 |
| e06 · T01-06 | [log_read · 20](../foundation.en.md) | intact → read · missing → missing · short → corrupt · altered → corrupt · symlink → reject | none / normal | 5 / 4 |
| e07 · T01-07 | [backup · 21](../foundation.en.md) | complete → restore · concurrent_write → cutoff_only · unpublished → previous_only · missing_log → reject · missing_cas → reject · missing_settings → reject · pending_omitted → reject | none / normal | 7 / 6 |
| e08 · T01-08 | [restore · 22](../foundation.en.md) | verified → offline_export · prior_live → no_takeover · revocation_unknown → no_takeover · later_send → no_redispatch · stale_cursor → reject · old_permit → reject · repeated_restore → distinct_identity | none / normal | 7 / 6 |
| e09 · T01-09 | [sync · 23](../foundation.en.md) | current → whole_tx · changed_rights → new_snapshot · gap → resync · epoch → resync · partial → no_partial_apply · oversized → invalidate_resnapshot | none / normal | 6 / 5 |
| e10 · T01-12 | [restore · 26](../foundation.en.md) | exact → reuse · layout_chunked → verify_parts · template_drift → frozen_bytes · shared_ref → keep · offline_gc → respect_roots | none / normal | 5 / 4 |
| e11 · T01-13 | [inspect · 27](../foundation.en.md) | complete → integrity_ok · missing_original → block · missing_manifest → block · missing_part → block · order → block · length → block · digest → block | unsent intent_committed / normal | 14 / 12 |
| e12 · T02-07 | [settings_activate · 41](../foundation.en.md) | valid → new_pointer · before_commit → old_pointer · committed_lost_receipt → new_pointer · invalid → old_pointer · tightened → recheck · rollback → new_revision | none / normal | 6 / 5 |
| e13 · T02-08 | [turn_resume · 42](../foundation.en.md) | below → eligible · last → debit_once · exhausted → park · saved_restart → reuse · new_input → distinct_grant · unresolved → lookup | none / normal | 6 / 5 |
| e14 · T03-01 | [assemble · 60](../foundation.en.md) | fits → no_exit · safe → safe_count · forced → forced_count · mixed → safe_then_forced · fake_history → no_authority | none / normal | 5 / 4 |
| e15 · T03-02 | [evict · 61](../foundation.en.md) | eligible → exit · unhandled → retain · open → retain · not_durable → retain · no_authority → retain · no_tool → retain · page_too_large → retain · no_saving → retain | single_page multi_page / normal | 16 / 14 |
| e16 · T03-04 | [assemble · 63](../foundation.en.md) | current → commit · changed_health → recheck · stale_residency → rebase · withdrawn → block · revoked → block | none / normal | 5 / 4 |
| e17 · T03-05 | [inspect · 64](../foundation.en.md) | exited → gap · partial → smaller_gap · full → no_readable_gap · reexit → gap_returns · restart → debt_retained | none / normal | 5 / 4 |
| e18 · T03-06 | [manifest · 65](../foundation.en.md) | pending → visible · withdraw_one → other_pending · withdraw_last → hide_if_empty · parent_withdrawn → hide_derived · same_bytes_new_origin → no_revival | none / normal | 5 / 4 |
| e19 · T03-07 | [log_read · 66](../foundation.en.md) | disabled → direct_read · slow → health_check · failed → no_forced_exit · restart → direct_read · missing → show_gap · repaired → recheck | none / normal | 6 / 5 |
| e20 · T03-08 | [checkpoint · 67](../foundation.en.md) | single → one · multiple → one · mixed → one · capacity_commit → one_no_permit · rollback → zero · replay → zero_new | none / normal | 6 / 5 |
| e21 · T03-10 | [settings_stage · 69](../foundation.en.md) | ordered → next_boot · zero → reject · negative → reject · equal → reject · reversed → reject · hot_change → pin_boot | none / normal | 6 / 5 |
| e22 · T03-11 | [begin_send · 70](../foundation.en.md) | current → eligible · grant_loss → hide · missing → fault · corrupt → fault · correction → rebuild | none / normal | 5 / 4 |
| e23 · T03-12 | [manifest · 71](../foundation.en.md) | separate → exhaustive_union · overlap → no_duplicate · settled → exclude_settled_from_pending · pending → first · old_cursor → validate_root | none / normal | 5 / 4 |
| e24 · T03-14 | [close_group · 73](../foundation.en.md) | independent → order_bca · cut_before → reconcile · cut_after → reuse · evicted_c → no_resurrection · same_tool_id → bind_response | none / normal | 5 / 4 |
| e25 · T03-15 | [assemble · 74](../foundation.en.md) | current → commit · correction → revalidate · exit → rebase · same_revision_race → single_winner | none / normal | 4 / 3 |
| e26 · T05-01 | [encode · 82](../foundation.en.md) | exact → fit · one_less → fit · one_over → park | configured_input native_input configured_shared native_shared / normal | 12 / 8 |
| e27 · T05-02 | [limits · 83](../foundation.en.md) | shared → shared_only · independent → independent_only · both → tighter · unknown_without_bound → no_permit · conservative → verify_bound | none / normal | 5 / 4 |
| e28 · T05-03 | [encode · 84](../foundation.en.md) | off → no_reasoning_debit · included → no_double · independent → reserve_once · effort_only → no_invented_cap · required_unsupported → reject | none / normal | 5 / 4 |
| e29 · T05-04 | [encode · 85](../foundation.en.md) | fit → eligible · status → remeasure · tools → remeasure · attachment → remeasure · wrapper → remeasure · next_page → remeasure | none / normal | 6 / 5 |
| e30 · T05-05 | [assemble · 86](../foundation.en.md) | indivisible_fits → whole · divisible → split · indivisible_over → park · reference_over → park · nonpositive → park | none / normal | 5 / 4 |
| e31 · T05-06 | [lookup · 87](../foundation.en.md) | confirmed_capacity → remeasure · uncertain → lookup · unchanged → stop_spin · new_id_only → no_refresh · corrected_limit → revalidate | none / normal | 5 / 4 |
| e32 · T05-07 | [prepare · 88](../foundation.en.md) | positive_fit → eligible · one_exact → eligible · minus_one → park · zero → park · one_too_small → park · overflow → reject | none / normal | 6 / 5 |
| e33 · T06-01 | [log_read · 96](../foundation.en.md) | exact → whole_character · short → capacity · crossing → whole_prefix · at_end → empty_terminal · past_end → reject · bad_offset → reject | none / normal | 6 / 5 |
| e34 · T06-02 | [log_list · 97](../foundation.en.md) | advancing → continue · empty_moving → continue · empty_stuck → no_progress · final → done · reread → recheck | none / normal | 5 / 4 |
| e35 · T06-03 | [log_read · 98](../foundation.en.md) | bound → resume · domain → reject · epoch → reject · takeover → reject · role → reject · principal → reject · grant → reject · visibility → reject · filter → reject · source → reject · revision → reject | none / normal | 11 / 10 |
| e36 · T06-04 | [log_list · 99](../foundation.en.md) | stable → continue · cropped → pinned_page · restarted → revalidate · appended → old_upper · source_replaced → no_splice | none / normal | 5 / 4 |
| e37 · T06-05 | [log_read · 100](../foundation.en.md) | authorized → no_approval · revoked → deny · withdrawn → unavailable | default_list default_first default_next default_repeat strict_list strict_first strict_next strict_repeat / normal | 24 / 16 |
| e38 · T06-06 | [advance · 101](../foundation.en.md) | complete → next_wire · gap → no_send · waiting → park · other_answer → no_mix · stale_group → reject | none / normal | 5 / 4 |
| e39 · T12-01 | [list · 49](../memory.en.md) | twenty → one_page · zero → empty · one → one · nineteen → nineteen · twentyone → two_pages · multipage → complete · revoked → stop | none / normal | 7 / 6 |
| e40 · T12-02 | [list · 50](../memory.en.md) | valid → complete · missing → gap · duplicate → dedup_or_gap · reversed → no_splice · empty_stuck → no_progress · empty_nonterminal → check_gap · digest → reject | none / normal | 7 / 6 |
| e41 · T12-03 | [usage · 51](../memory.en.md) | first → known · middle → known · final → known · unsupported → unknown · absent → unknown · explicit_zero → known_zero · conflict → conflict · late → new_evidence · repeated_delta → dedup | none / normal | 9 / 8 |
| e42 · T12-04 | [evidence · 52](../memory.en.md) | frozen → scope_recorded · missing_identity → unknown · changed_version → separate · aborted → incomplete · rerun → separate · judge_error → unjudged | none / normal | 6 / 5 |
| e43 · T12-05 | [list · 53](../memory.en.md) | original → fixed · append → old_upper · remove → pinned_version · change → old_or_resync · reorder → stable · revoke → deny · snapshot_lost → resync | none / normal | 7 / 6 |
| e44 · T13-01 | [diagnose · 59](../memory.en.md) | idle → no_activity · polling → no_write · diagnostic → no_debit · unrelated_event → no_dispatch · actual_input → progress_once | none / normal | 5 / 4 |
| e45 · T13-02 | [diagnose · 60](../memory.en.md) | moving → lag · stalled → degrade · hard_error → degrade · probe_only → not_recovered · real_progress → recheck | none / normal | 5 / 4 |
| e46 · T13-05 | [checkpoint · 63](../memory.en.md) | progressing → reclaim · busy → observe · same_epoch_stall → throttle · new_epoch → rebase · reader_release → verify_progress | none / normal | 5 / 4 |
| e47 · T14-02 | [acknowledge · 66](../operations.en.md) | synced → unread · displayed → unread · displayed_again → reuse · other_display → distinct · master_read → read · first_read_replay → old_time · unauthorized → deny | none / normal | 7 / 6 |
| e48 · A3-01 | [turn_replan · 17](../continuation.en.md) | explicit → successor · activate_only → stay_parked · replay → reuse | none / normal | 3 / 2 |
| e49 · A3-02 | [turn_replan · 18](../continuation.en.md) | valid → eligible · unauthorized → deny · wrong_turn → reject · stale_revision → conflict · wrong_claim → reject | none / normal | 5 / 4 |
| e50 · A3-03 | [turn_replan · 19](../continuation.en.md) | active → bind · staged → reject · rejected → reject · replaced → reject · incompatible → reject | none / normal | 5 / 4 |
| e51 · A3-04 | [turn_replan · 20](../continuation.en.md) | fit → commit · still_small → park · unsupported → park · missing → repair · withdrawn → no_revival | none / normal | 5 / 4 |
| e52 · A3-05 | [turn_replan · 21](../continuation.en.md) | submitted → successor · race → one · before_commit → lookup · lost_receipt → reuse · changed_payload → conflict | none / normal | 5 / 4 |
| e53 · A3-06 | [begin_send · 22](../continuation.en.md) | replan_first → no_old_send · send_first → reconcile · old_unsent → close_atomically | none / normal | 3 / 2 |
| e54 · A3-07 | [lookup · 23](../continuation.en.md) | proven_unsent → recheck · sending → lookup · uncertain → lookup · abandoned → preserve_unknown | none / normal | 4 / 3 |
| e55 · A3-08 | [advance · 24](../continuation.en.md) | saved_text → reuse · saved_group → resolve_receipts · late_conflict → evidence_only | none / normal | 3 / 2 |
| e56 · A3-09 | [turn_resume · 25](../continuation.en.md) | free → resume · occupied → wait · exhausted → wait · pending_approval → wait · unresolved_correction → wait | none / normal | 5 / 4 |
| e57 · A3-10 | [advance · 26](../continuation.en.md) | own_group → continue · same_call_id → separate · other_turn_reply → no_splice | none / normal | 3 / 2 |
| e58 · A3-11 | [advance · 27](../continuation.en.md) | valid → ordered · missing → repair · duplicate → block · reversed → block · wrong_source → block · opaque_session → block | none / normal | 6 / 5 |
| e59 · A3-12 | [turn_resume · 28](../continuation.en.md) | unchanged → continue · corrected → revalidate · revoked → deny | none / normal | 3 / 2 |
| e60 · A3-13 | [turn_end · 29](../continuation.en.md) | authorized → closed · before_commit → lookup · committed → reuse · extra_input → separate | none / normal | 4 / 3 |
| e61 · A3-14 | [turn_end · 30](../continuation.en.md) | clear → eligible · call_pending → reconcile · authority_lost → deny · no_isolation → deny | none / normal | 4 / 3 |
| e62 · A3-15 | [turn_end · 31](../continuation.en.md) | end_first → closed · replan_first → reread · closed → no_reopen | none / normal | 3 / 2 |
| e63 · A3-16 | [encode · 32](../continuation.en.md) | equal → fit · below → fit · above → park | shared independent both / normal | 9 / 6 |
| e64 · A3-17 | [encode · 33](../continuation.en.md) | supported → eligible · zero → park · unknown_unbounded → park · output_over → reject · included → no_double | none / normal | 5 / 4 |
| e65 · A3-20 | [preview · 36](../continuation.en.md) | approved → check_receipt · denied → no_confirmation · expired → no_confirmation · crash → recover · reconnect → verify_stage | draft_first draft_middle draft_final buffered_first buffered_middle buffered_final / normal | 30 / 24 |
| e66 · A3-21 | [publish · 37](../continuation.en.md) | accepted → reference · before_publication → resume · after_publication → reuse · missing → reject · wrong → reject · invalid → reject · existing → report_only | none / normal | 7 / 6 |
| e67 · A3-22 | [claim · 38](../continuation.en.md) | independent → answer · completed_before_refusal_cut → reuse · completed_after_refusal_cut → reuse · queued_before_refusal_cut → progress · queued_after_refusal_cut → progress | none / normal | 5 / 4 |
| e68 · FX-01 | [fixture · 13](../fixture.en.md) | isolated → enabled · disabled → no_detail · unverified → reject · restart_change → split_manifest | none / normal (disabled), fixture (isolated unverified restart_change) | 4 / 3 |
| e69 · FX-02 | [submit · 14](../fixture.en.md) | own → allowed · other_answer → deny · observer_write → deny · forged → deny · admin → deny | none / fixture | 5 / 4 |
| e70 · FX-03 | [receipt · 15](../fixture.en.md) | committed → reuse · precommit → verify_absence · changed_text → conflict · unknown → lookup | none / fixture | 4 / 3 |
| e71 · FX-04 | [answer · 16](../fixture.en.md) | normal → link · equal_text → distinct · unanswered → separate · waiting_approval → pending · refused → one_turn_only · parked → waiting · reverse_order → link_by_id · restart → reconstruct | none / fixture | 8 / 7 |
| e72 · FX-05 | [answer · 17](../fixture.en.md) | published → answer · preview → not_answer · tool → not_answer · notice → not_answer · failure → not_answer · withdrawn → limit_access | none / fixture | 6 / 5 |
| e73 · FX-06 | [cutoff · 18](../fixture.en.md) | included → in_time · equal_included → in_time · equal_excluded → late · after → late · missing_watermark → unknown | none / fixture | 5 / 4 |
| e74 · FX-10 | [evidence · 22](../fixture.en.md) | corrected_use → proven · listed → discovery_only · read_unsent → read_only · sent_uncited → no_use_proof · stale → incorrect | none / fixture | 5 / 4 |
| e75 · FX-11 | [evidence_list · 23](../fixture.en.md) | complete → verified · disorder → reassemble_or_gap · empty_stalled → gap · duplicate → dedup · missing → gap · corrupt → gap · filter_change → resync | none / fixture | 7 / 6 |
| e76 · FX-12 | [sync · 24](../fixture.en.md) | reconnect → resume · unsealed → unknown_tail · restored → resync · repeated_takeover → reject_stale | none / fixture | 4 / 3 |
| e77 · FX-13 | [observe · 25](../fixture.en.md) | writable → append · full → gap · slow → bounded · read_only → independent_alert · loss_record_failed → unknown | none / normal fixture | 10 / 8 |
| e78 · FX-14 | [evidence · 26](../fixture.en.md) | complete → judgeable · disabled → unknown · phase_missing → unknown · no_right → unknown · tail_missing → unknown · gap → unknown · version_unknown → unknown | observed_zero observed_one / fixture | 14 / 12 |
| e79 · FX-15 | [evidence_list · 27](../fixture.en.md) | current → read · revoked → deny · withdrawn → deny · old_cursor → reject · exported → quarantine | none / fixture | 5 / 4 |
| e80 · FX-17 | [observe · 29](../fixture.en.md) | off → baseline · no_reader → compare · slow → compare · polling → compare | none / normal (off), fixture (no_reader slow polling) | 4 / 3 |
| e81 · FX-18 | [observe · 30](../fixture.en.md) | connected → no_business_change · disconnected → no_block · reconnect → read_back · notice → no_answer | none / fixture | 4 / 3 |
| e82 · FX-19 | [grant · 38](../fixture.en.md) | separate → least_privilege · submit_as_observer → deny · observer_as_admin → deny · output_not_granted → deny · isolation_lost → stop_detail | none / fixture | 5 / 4 |
| e83 · FX-20 | [project · 39](../fixture.en.md) | allowed → authorized_output · capture_off → none · grant_off → none · both_off → none · partial → mark_partial · refused → record_stop · parse_error → record_gap · adopted → not_publication · published → verify_publication_event | none / fixture | 9 / 8 |
| e84 · FX-22 | [answer · 41](../fixture.en.md) | complete → assemble · multibyte → whole_boundary · changed_revision → restart · duplicate → dedup · missing_middle → incomplete · revoked → deny | none / fixture | 6 / 5 |
| e85 · FX-23 | [diagnose · 42](../fixture.en.md) | healthy → base_events · degrade → visible · retry → record · recover → verify · exit → final_status · terminal_failed → independent_channel | none / normal fixture | 12 / 10 |
| e86 · FX-30 | [evidence_list · 49](../fixture.en.md) | intact → continuous · removed → gap · digest → corrupt · catalog → unknown · invalid_cursor → resync | none / fixture | 5 / 4 |
| e87 · FX-32 | [observe · 51](../fixture.en.md) | above_if_budget → allow_write · equal → stop · below → stop | open append gap seal directory_sync / normal fixture | 30 / 20 |
| e88 · FX-33 | [observe · 52](../fixture.en.md) | exact_budget → append · over → stop · sample_failed → stop · queue_full → gap · raced_writer → check_actual_write | none / normal fixture | 10 / 8 |
| e89 · FX-34 | [checkpoint · 53](../fixture.en.md) | fast → progress · slow → no_held_sql · overlapping → measure_progress · revoked → deny · stalled → bound_reads | none / fixture | 5 / 4 |
| e90 · FX-07 | [decision · 19](../fixture.en.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e91 · FX-08 | [commit · 20](../fixture.en.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e92 · FX-09 | [attempt · 21](../fixture.en.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e93 · FX-16 | [markers · 28](../fixture.en.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e94 · FX-21 | [dependencies · 40](../fixture.en.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| e95 · FX-33 | [resume_below_h · 52](../fixture.en.md) | fresh_pass → no_probe · fresh_fail → no_probe | none / normal fixture | 4 / 2 |
| e96 · FX-33 | [resume_at_h · 52](../fixture.en.md) | ready → new_volume · preflight_failed → no_probe · probe_failed → backoff | none / normal fixture | 6 / 4 |
| e97 · FX-33 | [resume_above_h · 52](../fixture.en.md) | ready → new_volume · preflight_failed → no_probe · probe_failed → backoff | none / normal fixture | 6 / 4 |
| g01 · T01-07 | [backup · 21](../foundation.en.md) | database_verified ∧ format_decodable ∧ backup_bound_frozen ∧ foreign_keys_ok ∧ reference_closure_ok ∧ digests_ok ∧ lengths_ok ∧ offline_sample_ok ∧ completion_synced | none / normal | 10 / 9 |
| g02 · T01-08 | [takeover · 22](../foundation.en.md) | old_instance_isolated ∧ post_snapshot_rights_known ∧ withdrawals_known ∧ post_snapshot_sends_reconciled ∧ scope_released ∧ epoch_current ∧ takeover_current | none / normal | 8 / 7 |
| g03 · T01-09 | [sync · 23](../foundation.en.md) | domain_matches ∧ restore_epoch_matches ∧ takeover_matches ∧ permissions_current ∧ subscription_matches ∧ watermark_contiguous ∧ whole_transaction | none / normal | 8 / 7 |
| g04 · T03-02 | [safe_exit · 61](../foundation.en.md) | handled ∧ closed ∧ durable ∧ authorized ∧ tool_available ∧ smallest_page_fits ∧ net_savings | none / normal | 8 / 7 |
| g05 · T03-07 | [recall · 66](../foundation.en.md) | eviction_proven ∧ live_request_clean ∧ tools_clean ∧ displayed_work_clean ∧ remote_history_excluded ∧ model_lists ∧ model_reads ∧ original_in_next_wire ∧ answer_cites ∧ correction_applied | none / normal | 11 / 10 |
| g06 · T05-01 | [prepare · 82](../foundation.en.md) | positive_usable ∧ input_fits ∧ shared_fits ∧ output_fits ∧ reasoning_supported ∧ complete_body ∧ current_limits ∧ current_rights | none / normal | 9 / 8 |
| g07 · T06-03 | [next_page · 98](../foundation.en.md) | domain_ok ∧ epoch_ok ∧ takeover_ok ∧ subject_ok ∧ role_ok ∧ grant_ok ∧ visibility_ok ∧ source_ok ∧ filters_ok ∧ revision_ok ∧ offset_ok | none / normal | 12 / 11 |
| g08 · FX-06 | [cutoff · 18](../fixture.en.md) | admitted ∧ unique_input ∧ linked_answer ∧ published ∧ visible ∧ complete_at_snapshot ∧ version_consistent | none / fixture | 8 / 7 |
| g09 · FX-14 | [zero_proof · 26](../fixture.en.md) | enabled ∧ stage_known ∧ authority_valid ∧ tail_confirmed ∧ range_continuous ∧ version_known | none / fixture | 7 / 6 |
| g10 · FX-22 | [reconstruct · 41](../fixture.en.md) | reply_owned ∧ single_revision ∧ contiguous ∧ complete_bytes ∧ digest_valid ∧ readable_at_delivery | none / fixture | 7 / 6 |
| g11 · FX-32 | [rotate · 51](../fixture.en.md) | measured ∧ budget_fits ∧ residual_strictly_above_low | none / fixture | 4 / 3 |
| g12 · FX-33 | [resume · 52](../fixture.en.md) | high_water_reached ∧ measurable ∧ budget_fits ∧ residual_above_low ∧ probe_passed | none / fixture | 6 / 5 |
| l01 · T03-07 | [recall · 66](../foundation.en.md) | `t03_07_disabled_vs_hung_l01_recall_two_sources_none_l_normal_wp07` | none / normal | 1 / 0 |
| l02 · FX-18 | [observe · 30](../fixture.en.md) | `fx_18_observer_toggle_l02_observe_toggle_none_l_fixture_wp07` | none / fixture | 1 / 0 |
| l03 · T01-07 | [restore · 21](../foundation.en.md) | `t01_07_concurrent_manifest_l03_restore_offline_copy_none_l_normal_wp07` | none / normal | 1 / 0 |
