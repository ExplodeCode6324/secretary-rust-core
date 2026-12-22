# WP07-E · 对照与实际路径

[English](WP07-E.en.md) · [WP07](WP07.zh-CN.md) · [Series](Series.zh-CN.md) · [CSV](WP07-E.csv) · [Pairs](WP07-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · 族 / 组 / 本地目标 / 配对行 / 输入 / 其中实试 · 94 / 112 / 499 / 626 / 780 / 3

用 g05 单独遮住下一次实发中两份原件的映射，其他证据保留。正确回答仍可核，但使用无证。反向保留映射、去掉更正采用证据，分别判送达和使用。l01 冷开实读，l02 独立开关观察，l03 只读离线还原。

按同单正文建初态，每对用等价副本。入口旁为固定版 `053c49e` 对应语言的行号。按族号取全行条件、保护及恢复。e 以配对表左端为对照，按列出的轴和模式展开。g 先全真，再逐项去掉，核相关分支或证明，不能推断其他项失败。l 按完整测试名独立留证。末列按输入 / 配对行计。

FX-17 先只改开关，再在开启状态分别加慢读和连续轮询。FX-32 在五个写点各令 F − W 为 L+1、L、L−1。FX-33 首组固定足余量，单验批预算、采样、队列和抢占。后三组从已停写开始，固定 F 为 H−1、H、H+1。低于 H 即使预设下一批足额也不探测。达到 H 后预检失败不探测，预检通过才另验探测成败。

| 组 · 族 | 入口 · 行 | 变体 → 局部判据、合取项或真实测试名 | 轴 / 模式 | 数量 |
|---|---|---|---|---|
| e01 · T01-01 | [accept · 15](../foundation.zh-CN.md) | initial → accepted · replay → reuse · cold_replay → reuse · second_client → reuse | none / normal | 4 / 3 |
| e02 · T01-02 | [receipt · 16](../foundation.zh-CN.md) | same → reuse · intent → conflict · route → conflict · target → conflict · expected_rev → conflict · revoked → deny | none / normal | 6 / 5 |
| e03 · T01-03 | [append · 17](../foundation.zh-CN.md) | complete → published · temp_write → invisible · before_sync → invisible · published_no_commit → orphan | none / normal | 4 / 3 |
| e04 · T01-04 | [commit · 18](../foundation.zh-CN.md) | success → one_receipt · domain_failure → rollback · event_failure → rollback · reference_failure → rollback · receipt_failure → rollback · lock_lost → stop_dispatch | none / normal | 6 / 5 |
| e05 · T01-05 | [receipt · 19](../foundation.zh-CN.md) | committed → reuse · uncommitted → same_key_after_check · unresolved → isolate | none / normal | 3 / 2 |
| e06 · T01-06 | [log_read · 20](../foundation.zh-CN.md) | intact → read · missing → missing · short → corrupt · altered → corrupt · symlink → reject | none / normal | 5 / 4 |
| e07 · T01-07 | [backup · 21](../foundation.zh-CN.md) | complete → restore · concurrent_write → cutoff_only · unpublished → previous_only · missing_log → reject · missing_cas → reject · missing_settings → reject · pending_omitted → reject | none / normal | 7 / 6 |
| e08 · T01-08 | [restore · 22](../foundation.zh-CN.md) | verified → offline_export · prior_live → no_takeover · revocation_unknown → no_takeover · later_send → no_redispatch · stale_cursor → reject · old_permit → reject · repeated_restore → distinct_identity | none / normal | 7 / 6 |
| e09 · T01-09 | [sync · 23](../foundation.zh-CN.md) | current → whole_tx · changed_rights → new_snapshot · gap → resync · epoch → resync · partial → no_partial_apply · oversized → invalidate_resnapshot | none / normal | 6 / 5 |
| e10 · T01-12 | [restore · 26](../foundation.zh-CN.md) | exact → reuse · layout_chunked → verify_parts · template_drift → frozen_bytes · shared_ref → keep · offline_gc → respect_roots | none / normal | 5 / 4 |
| e11 · T01-13 | [inspect · 27](../foundation.zh-CN.md) | complete → integrity_ok · missing_original → block · missing_manifest → block · missing_part → block · order → block · length → block · digest → block | unsent intent_committed / normal | 14 / 12 |
| e12 · T02-07 | [settings_activate · 41](../foundation.zh-CN.md) | valid → new_pointer · before_commit → old_pointer · committed_lost_receipt → new_pointer · invalid → old_pointer · tightened → recheck · rollback → new_revision | none / normal | 6 / 5 |
| e13 · T02-08 | [turn_resume · 42](../foundation.zh-CN.md) | below → eligible · last → debit_once · exhausted → park · saved_restart → reuse · new_input → distinct_grant · unresolved → lookup | none / normal | 6 / 5 |
| e14 · T03-01 | [assemble · 60](../foundation.zh-CN.md) | fits → no_exit · safe → safe_count · forced → forced_count · mixed → safe_then_forced · fake_history → no_authority | none / normal | 5 / 4 |
| e15 · T03-02 | [evict · 61](../foundation.zh-CN.md) | eligible → exit · unhandled → retain · open → retain · not_durable → retain · no_authority → retain · no_tool → retain · page_too_large → retain · no_saving → retain | single_page multi_page / normal | 16 / 14 |
| e16 · T03-04 | [assemble · 63](../foundation.zh-CN.md) | current → commit · changed_health → recheck · stale_residency → rebase · withdrawn → block · revoked → block | none / normal | 5 / 4 |
| e17 · T03-05 | [inspect · 64](../foundation.zh-CN.md) | exited → gap · partial → smaller_gap · full → no_readable_gap · reexit → gap_returns · restart → debt_retained | none / normal | 5 / 4 |
| e18 · T03-06 | [manifest · 65](../foundation.zh-CN.md) | pending → visible · withdraw_one → other_pending · withdraw_last → hide_if_empty · parent_withdrawn → hide_derived · same_bytes_new_origin → no_revival | none / normal | 5 / 4 |
| e19 · T03-07 | [log_read · 66](../foundation.zh-CN.md) | disabled → direct_read · slow → health_check · failed → no_forced_exit · restart → direct_read · missing → show_gap · repaired → recheck | none / normal | 6 / 5 |
| e20 · T03-08 | [checkpoint · 67](../foundation.zh-CN.md) | single → one · multiple → one · mixed → one · capacity_commit → one_no_permit · rollback → zero · replay → zero_new | none / normal | 6 / 5 |
| e21 · T03-10 | [settings_stage · 69](../foundation.zh-CN.md) | ordered → next_boot · zero → reject · negative → reject · equal → reject · reversed → reject · hot_change → pin_boot | none / normal | 6 / 5 |
| e22 · T03-11 | [begin_send · 70](../foundation.zh-CN.md) | current → eligible · grant_loss → hide · missing → fault · corrupt → fault · correction → rebuild | none / normal | 5 / 4 |
| e23 · T03-12 | [manifest · 71](../foundation.zh-CN.md) | separate → exhaustive_union · overlap → no_duplicate · settled → exclude_settled_from_pending · pending → first · old_cursor → validate_root | none / normal | 5 / 4 |
| e24 · T03-14 | [close_group · 73](../foundation.zh-CN.md) | independent → order_bca · cut_before → reconcile · cut_after → reuse · evicted_c → no_resurrection · same_tool_id → bind_response | none / normal | 5 / 4 |
| e25 · T03-15 | [assemble · 74](../foundation.zh-CN.md) | current → commit · correction → revalidate · exit → rebase · same_revision_race → single_winner | none / normal | 4 / 3 |
| e26 · T05-01 | [encode · 82](../foundation.zh-CN.md) | exact → fit · one_less → fit · one_over → park | configured_input native_input configured_shared native_shared / normal | 12 / 8 |
| e27 · T05-02 | [limits · 83](../foundation.zh-CN.md) | shared → shared_only · independent → independent_only · both → tighter · unknown_without_bound → no_permit · conservative → verify_bound | none / normal | 5 / 4 |
| e28 · T05-03 | [encode · 84](../foundation.zh-CN.md) | off → no_reasoning_debit · included → no_double · independent → reserve_once · effort_only → no_invented_cap · required_unsupported → reject | none / normal | 5 / 4 |
| e29 · T05-04 | [encode · 85](../foundation.zh-CN.md) | fit → eligible · status → remeasure · tools → remeasure · attachment → remeasure · wrapper → remeasure · next_page → remeasure | none / normal | 6 / 5 |
| e30 · T05-05 | [assemble · 86](../foundation.zh-CN.md) | indivisible_fits → whole · divisible → split · indivisible_over → park · reference_over → park · nonpositive → park | none / normal | 5 / 4 |
| e31 · T05-06 | [lookup · 87](../foundation.zh-CN.md) | confirmed_capacity → remeasure · uncertain → lookup · unchanged → stop_spin · new_id_only → no_refresh · corrected_limit → revalidate | none / normal | 5 / 4 |
| e32 · T05-07 | [prepare · 88](../foundation.zh-CN.md) | positive_fit → eligible · one_exact → eligible · minus_one → park · zero → park · one_too_small → park · overflow → reject | none / normal | 6 / 5 |
| e33 · T06-01 | [log_read · 96](../foundation.zh-CN.md) | exact → whole_character · short → capacity · crossing → whole_prefix · at_end → empty_terminal · past_end → reject · bad_offset → reject | none / normal | 6 / 5 |
| e34 · T06-02 | [log_list · 97](../foundation.zh-CN.md) | advancing → continue · empty_moving → continue · empty_stuck → no_progress · final → done · reread → recheck | none / normal | 5 / 4 |
| e35 · T06-03 | [log_read · 98](../foundation.zh-CN.md) | bound → resume · domain → reject · epoch → reject · takeover → reject · role → reject · principal → reject · grant → reject · visibility → reject · filter → reject · source → reject · revision → reject | none / normal | 11 / 10 |
| e36 · T06-04 | [log_list · 99](../foundation.zh-CN.md) | stable → continue · cropped → pinned_page · restarted → revalidate · appended → old_upper · source_replaced → no_splice | none / normal | 5 / 4 |
| e37 · T06-05 | [log_read · 100](../foundation.zh-CN.md) | authorized → no_approval · revoked → deny · withdrawn → unavailable | default_list default_first default_next default_repeat strict_list strict_first strict_next strict_repeat / normal | 24 / 16 |
| e38 · T06-06 | [advance · 101](../foundation.zh-CN.md) | complete → next_wire · gap → no_send · waiting → park · other_answer → no_mix · stale_group → reject | none / normal | 5 / 4 |
| e39 · T12-01 | [list · 49](../memory.zh-CN.md) | twenty → one_page · zero → empty · one → one · nineteen → nineteen · twentyone → two_pages · multipage → complete · revoked → stop | none / normal | 7 / 6 |
| e40 · T12-02 | [list · 50](../memory.zh-CN.md) | valid → complete · missing → gap · duplicate → dedup_or_gap · reversed → no_splice · empty_stuck → no_progress · empty_nonterminal → check_gap · digest → reject | none / normal | 7 / 6 |
| e41 · T12-03 | [usage · 51](../memory.zh-CN.md) | first → known · middle → known · final → known · unsupported → unknown · absent → unknown · explicit_zero → known_zero · conflict → conflict · late → new_evidence · repeated_delta → dedup | none / normal | 9 / 8 |
| e42 · T12-04 | [evidence · 52](../memory.zh-CN.md) | frozen → scope_recorded · missing_identity → unknown · changed_version → separate · aborted → incomplete · rerun → separate · judge_error → unjudged | none / normal | 6 / 5 |
| e43 · T12-05 | [list · 53](../memory.zh-CN.md) | original → fixed · append → old_upper · remove → pinned_version · change → old_or_resync · reorder → stable · revoke → deny · snapshot_lost → resync | none / normal | 7 / 6 |
| e44 · T13-01 | [diagnose · 59](../memory.zh-CN.md) | idle → no_activity · polling → no_write · diagnostic → no_debit · unrelated_event → no_dispatch · actual_input → progress_once | none / normal | 5 / 4 |
| e45 · T13-02 | [diagnose · 60](../memory.zh-CN.md) | moving → lag · stalled → degrade · hard_error → degrade · probe_only → not_recovered · real_progress → recheck | none / normal | 5 / 4 |
| e46 · T13-05 | [checkpoint · 63](../memory.zh-CN.md) | progressing → reclaim · busy → observe · same_epoch_stall → throttle · new_epoch → rebase · reader_release → verify_progress | none / normal | 5 / 4 |
| e47 · T14-02 | [acknowledge · 66](../operations.zh-CN.md) | synced → unread · displayed → unread · displayed_again → reuse · other_display → distinct · master_read → read · first_read_replay → old_time · unauthorized → deny | none / normal | 7 / 6 |
| e48 · A3-01 | [turn_replan · 17](../continuation.zh-CN.md) | explicit → successor · activate_only → stay_parked · replay → reuse | none / normal | 3 / 2 |
| e49 · A3-02 | [turn_replan · 18](../continuation.zh-CN.md) | valid → eligible · unauthorized → deny · wrong_turn → reject · stale_revision → conflict · wrong_claim → reject | none / normal | 5 / 4 |
| e50 · A3-03 | [turn_replan · 19](../continuation.zh-CN.md) | active → bind · staged → reject · rejected → reject · replaced → reject · incompatible → reject | none / normal | 5 / 4 |
| e51 · A3-04 | [turn_replan · 20](../continuation.zh-CN.md) | fit → commit · still_small → park · unsupported → park · missing → repair · withdrawn → no_revival | none / normal | 5 / 4 |
| e52 · A3-05 | [turn_replan · 21](../continuation.zh-CN.md) | submitted → successor · race → one · before_commit → lookup · lost_receipt → reuse · changed_payload → conflict | none / normal | 5 / 4 |
| e53 · A3-06 | [begin_send · 22](../continuation.zh-CN.md) | replan_first → no_old_send · send_first → reconcile · old_unsent → close_atomically | none / normal | 3 / 2 |
| e54 · A3-07 | [lookup · 23](../continuation.zh-CN.md) | proven_unsent → recheck · sending → lookup · uncertain → lookup · abandoned → preserve_unknown | none / normal | 4 / 3 |
| e55 · A3-08 | [advance · 24](../continuation.zh-CN.md) | saved_text → reuse · saved_group → resolve_receipts · late_conflict → evidence_only | none / normal | 3 / 2 |
| e56 · A3-09 | [turn_resume · 25](../continuation.zh-CN.md) | free → resume · occupied → wait · exhausted → wait · pending_approval → wait · unresolved_correction → wait | none / normal | 5 / 4 |
| e57 · A3-10 | [advance · 26](../continuation.zh-CN.md) | own_group → continue · same_call_id → separate · other_turn_reply → no_splice | none / normal | 3 / 2 |
| e58 · A3-11 | [advance · 27](../continuation.zh-CN.md) | valid → ordered · missing → repair · duplicate → block · reversed → block · wrong_source → block · opaque_session → block | none / normal | 6 / 5 |
| e59 · A3-12 | [turn_resume · 28](../continuation.zh-CN.md) | unchanged → continue · corrected → revalidate · revoked → deny | none / normal | 3 / 2 |
| e60 · A3-13 | [turn_end · 29](../continuation.zh-CN.md) | authorized → closed · before_commit → lookup · committed → reuse · extra_input → separate | none / normal | 4 / 3 |
| e61 · A3-14 | [turn_end · 30](../continuation.zh-CN.md) | clear → eligible · call_pending → reconcile · authority_lost → deny · no_isolation → deny | none / normal | 4 / 3 |
| e62 · A3-15 | [turn_end · 31](../continuation.zh-CN.md) | end_first → closed · replan_first → reread · closed → no_reopen | none / normal | 3 / 2 |
| e63 · A3-16 | [encode · 32](../continuation.zh-CN.md) | equal → fit · below → fit · above → park | shared independent both / normal | 9 / 6 |
| e64 · A3-17 | [encode · 33](../continuation.zh-CN.md) | supported → eligible · zero → park · unknown_unbounded → park · output_over → reject · included → no_double | none / normal | 5 / 4 |
| e65 · A3-20 | [preview · 36](../continuation.zh-CN.md) | approved → check_receipt · denied → no_confirmation · expired → no_confirmation · crash → recover · reconnect → verify_stage | draft_first draft_middle draft_final buffered_first buffered_middle buffered_final / normal | 30 / 24 |
| e66 · A3-21 | [publish · 37](../continuation.zh-CN.md) | accepted → reference · before_publication → resume · after_publication → reuse · missing → reject · wrong → reject · invalid → reject · existing → report_only | none / normal | 7 / 6 |
| e67 · A3-22 | [claim · 38](../continuation.zh-CN.md) | independent → answer · completed_before_refusal_cut → reuse · completed_after_refusal_cut → reuse · queued_before_refusal_cut → progress · queued_after_refusal_cut → progress | none / normal | 5 / 4 |
| e68 · FX-01 | [fixture · 13](../fixture.zh-CN.md) | isolated → enabled · disabled → no_detail · unverified → reject · restart_change → split_manifest | none / normal (disabled), fixture (isolated unverified restart_change) | 4 / 3 |
| e69 · FX-02 | [submit · 14](../fixture.zh-CN.md) | own → allowed · other_answer → deny · observer_write → deny · forged → deny · admin → deny | none / fixture | 5 / 4 |
| e70 · FX-03 | [receipt · 15](../fixture.zh-CN.md) | committed → reuse · precommit → verify_absence · changed_text → conflict · unknown → lookup | none / fixture | 4 / 3 |
| e71 · FX-04 | [answer · 16](../fixture.zh-CN.md) | normal → link · equal_text → distinct · unanswered → separate · waiting_approval → pending · refused → one_turn_only · parked → waiting · reverse_order → link_by_id · restart → reconstruct | none / fixture | 8 / 7 |
| e72 · FX-05 | [answer · 17](../fixture.zh-CN.md) | published → answer · preview → not_answer · tool → not_answer · notice → not_answer · failure → not_answer · withdrawn → limit_access | none / fixture | 6 / 5 |
| e73 · FX-06 | [cutoff · 18](../fixture.zh-CN.md) | included → in_time · equal_included → in_time · equal_excluded → late · after → late · missing_watermark → unknown | none / fixture | 5 / 4 |
| e74 · FX-10 | [evidence · 22](../fixture.zh-CN.md) | corrected_use → proven · listed → discovery_only · read_unsent → read_only · sent_uncited → no_use_proof · stale → incorrect | none / fixture | 5 / 4 |
| e75 · FX-11 | [evidence_list · 23](../fixture.zh-CN.md) | complete → verified · disorder → reassemble_or_gap · empty_stalled → gap · duplicate → dedup · missing → gap · corrupt → gap · filter_change → resync | none / fixture | 7 / 6 |
| e76 · FX-12 | [sync · 24](../fixture.zh-CN.md) | reconnect → resume · unsealed → unknown_tail · restored → resync · repeated_takeover → reject_stale | none / fixture | 4 / 3 |
| e77 · FX-13 | [observe · 25](../fixture.zh-CN.md) | writable → append · full → gap · slow → bounded · read_only → independent_alert · loss_record_failed → unknown | none / normal fixture | 10 / 8 |
| e78 · FX-14 | [evidence · 26](../fixture.zh-CN.md) | complete → judgeable · disabled → unknown · phase_missing → unknown · no_right → unknown · tail_missing → unknown · gap → unknown · version_unknown → unknown | observed_zero observed_one / fixture | 14 / 12 |
| e79 · FX-15 | [evidence_list · 27](../fixture.zh-CN.md) | current → read · revoked → deny · withdrawn → deny · old_cursor → reject · exported → quarantine | none / fixture | 5 / 4 |
| e80 · FX-17 | [observe · 29](../fixture.zh-CN.md) | off → baseline · no_reader → compare · slow → compare · polling → compare | none / normal (off), fixture (no_reader slow polling) | 4 / 3 |
| e81 · FX-18 | [observe · 30](../fixture.zh-CN.md) | connected → no_business_change · disconnected → no_block · reconnect → read_back · notice → no_answer | none / fixture | 4 / 3 |
| e82 · FX-19 | [grant · 38](../fixture.zh-CN.md) | separate → least_privilege · submit_as_observer → deny · observer_as_admin → deny · output_not_granted → deny · isolation_lost → stop_detail | none / fixture | 5 / 4 |
| e83 · FX-20 | [project · 39](../fixture.zh-CN.md) | allowed → authorized_output · capture_off → none · grant_off → none · both_off → none · partial → mark_partial · refused → record_stop · parse_error → record_gap · adopted → not_publication · published → verify_publication_event | none / fixture | 9 / 8 |
| e84 · FX-22 | [answer · 41](../fixture.zh-CN.md) | complete → assemble · multibyte → whole_boundary · changed_revision → restart · duplicate → dedup · missing_middle → incomplete · revoked → deny | none / fixture | 6 / 5 |
| e85 · FX-23 | [diagnose · 42](../fixture.zh-CN.md) | healthy → base_events · degrade → visible · retry → record · recover → verify · exit → final_status · terminal_failed → independent_channel | none / normal fixture | 12 / 10 |
| e86 · FX-30 | [evidence_list · 49](../fixture.zh-CN.md) | intact → continuous · removed → gap · digest → corrupt · catalog → unknown · invalid_cursor → resync | none / fixture | 5 / 4 |
| e87 · FX-32 | [observe · 51](../fixture.zh-CN.md) | above_if_budget → allow_write · equal → stop · below → stop | open append gap seal directory_sync / normal fixture | 30 / 20 |
| e88 · FX-33 | [observe · 52](../fixture.zh-CN.md) | exact_budget → append · over → stop · sample_failed → stop · queue_full → gap · raced_writer → check_actual_write | none / normal fixture | 10 / 8 |
| e89 · FX-34 | [checkpoint · 53](../fixture.zh-CN.md) | fast → progress · slow → no_held_sql · overlapping → measure_progress · revoked → deny · stalled → bound_reads | none / fixture | 5 / 4 |
| e90 · FX-07 | [decision · 19](../fixture.zh-CN.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e91 · FX-08 | [commit · 20](../fixture.zh-CN.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e92 · FX-09 | [attempt · 21](../fixture.zh-CN.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e93 · FX-16 | [markers · 28](../fixture.zh-CN.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e94 · FX-21 | [dependencies · 40](../fixture.zh-CN.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| e95 · FX-33 | [resume_below_h · 52](../fixture.zh-CN.md) | fresh_pass → no_probe · fresh_fail → no_probe | none / normal fixture | 4 / 2 |
| e96 · FX-33 | [resume_at_h · 52](../fixture.zh-CN.md) | ready → new_volume · preflight_failed → no_probe · probe_failed → backoff | none / normal fixture | 6 / 4 |
| e97 · FX-33 | [resume_above_h · 52](../fixture.zh-CN.md) | ready → new_volume · preflight_failed → no_probe · probe_failed → backoff | none / normal fixture | 6 / 4 |
| g01 · T01-07 | [backup · 21](../foundation.zh-CN.md) | database_verified ∧ format_decodable ∧ backup_bound_frozen ∧ foreign_keys_ok ∧ reference_closure_ok ∧ digests_ok ∧ lengths_ok ∧ offline_sample_ok ∧ completion_synced | none / normal | 10 / 9 |
| g02 · T01-08 | [takeover · 22](../foundation.zh-CN.md) | old_instance_isolated ∧ post_snapshot_rights_known ∧ withdrawals_known ∧ post_snapshot_sends_reconciled ∧ scope_released ∧ epoch_current ∧ takeover_current | none / normal | 8 / 7 |
| g03 · T01-09 | [sync · 23](../foundation.zh-CN.md) | domain_matches ∧ restore_epoch_matches ∧ takeover_matches ∧ permissions_current ∧ subscription_matches ∧ watermark_contiguous ∧ whole_transaction | none / normal | 8 / 7 |
| g04 · T03-02 | [safe_exit · 61](../foundation.zh-CN.md) | handled ∧ closed ∧ durable ∧ authorized ∧ tool_available ∧ smallest_page_fits ∧ net_savings | none / normal | 8 / 7 |
| g05 · T03-07 | [recall · 66](../foundation.zh-CN.md) | eviction_proven ∧ live_request_clean ∧ tools_clean ∧ displayed_work_clean ∧ remote_history_excluded ∧ model_lists ∧ model_reads ∧ original_in_next_wire ∧ answer_cites ∧ correction_applied | none / normal | 11 / 10 |
| g06 · T05-01 | [prepare · 82](../foundation.zh-CN.md) | positive_usable ∧ input_fits ∧ shared_fits ∧ output_fits ∧ reasoning_supported ∧ complete_body ∧ current_limits ∧ current_rights | none / normal | 9 / 8 |
| g07 · T06-03 | [next_page · 98](../foundation.zh-CN.md) | domain_ok ∧ epoch_ok ∧ takeover_ok ∧ subject_ok ∧ role_ok ∧ grant_ok ∧ visibility_ok ∧ source_ok ∧ filters_ok ∧ revision_ok ∧ offset_ok | none / normal | 12 / 11 |
| g08 · FX-06 | [cutoff · 18](../fixture.zh-CN.md) | admitted ∧ unique_input ∧ linked_answer ∧ published ∧ visible ∧ complete_at_snapshot ∧ version_consistent | none / fixture | 8 / 7 |
| g09 · FX-14 | [zero_proof · 26](../fixture.zh-CN.md) | enabled ∧ stage_known ∧ authority_valid ∧ tail_confirmed ∧ range_continuous ∧ version_known | none / fixture | 7 / 6 |
| g10 · FX-22 | [reconstruct · 41](../fixture.zh-CN.md) | reply_owned ∧ single_revision ∧ contiguous ∧ complete_bytes ∧ digest_valid ∧ readable_at_delivery | none / fixture | 7 / 6 |
| g11 · FX-32 | [rotate · 51](../fixture.zh-CN.md) | measured ∧ budget_fits ∧ residual_strictly_above_low | none / fixture | 4 / 3 |
| g12 · FX-33 | [resume · 52](../fixture.zh-CN.md) | high_water_reached ∧ measurable ∧ budget_fits ∧ residual_above_low ∧ probe_passed | none / fixture | 6 / 5 |
| l01 · T03-07 | [recall · 66](../foundation.zh-CN.md) | `t03_07_disabled_vs_hung_l01_recall_two_sources_none_l_normal_wp07` | none / normal | 1 / 0 |
| l02 · FX-18 | [observe · 30](../fixture.zh-CN.md) | `fx_18_observer_toggle_l02_observe_toggle_none_l_fixture_wp07` | none / fixture | 1 / 0 |
| l03 · T01-07 | [restore · 21](../foundation.zh-CN.md) | `t01_07_concurrent_manifest_l03_restore_offline_copy_none_l_normal_wp07` | none / normal | 1 / 0 |
