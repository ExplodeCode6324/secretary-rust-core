# WP13-E · 对照与实际路径

[English](WP13-E.en.md) · [WP13](WP13.zh-CN.md) · [Series](Series.zh-CN.md) · [CSV](WP13-E.csv) · [Pairs](WP13-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · 族 / 组 / 本地目标 / 配对行 / 输入 / 其中实试 · 17 / 25 / 101 / 178 / 228 / 1

e12 固定单槽、待核外效和后台积压。全组合按两序解除。单故障与无故障对照按同一时间线走空步骤。g01 实读但积压不动不能报追平。g02 保留最后一个备份引用，核旧代未回收。g04 缺证不冻结。l01 用真实组合观察长期进展。

按同单正文建初态，每对用等价副本。入口旁为固定版 `053c49e` 对应语言的行号。按族号取全行条件、保护及恢复。e 以配对表左端为对照，按列出的轴和模式展开。g 先全真，再逐项去掉，核相关分支或证明，不能推断其他项失败。l 按完整测试名独立留证。末列按输入 / 配对行计。

FX-17 先只改开关，再在开启状态分别加慢读和连续轮询。FX-32 在五个写点各令 F − W 为 L+1、L、L−1。FX-33 首组固定足余量，单验批预算、采样、队列和抢占。后三组从已停写开始，固定 F 为 H−1、H、H+1。低于 H 即使预设下一批足额也不探测。达到 H 后预检失败不探测，预检通过才另验探测成败。

| 组 · 族 | 入口 · 行 | 变体 → 局部判据、合取项或真实测试名 | 轴 / 模式 | 数量 |
|---|---|---|---|---|
| e01 · T13-01 | [diagnose · 59](../memory.zh-CN.md) | idle → stable_activity · poll → zero_extra_write · diagnostic → zero_debit · unchanged_trigger → no_dispatch · became_due → one_progress | none / normal | 5 / 4 |
| e02 · T13-02 | [health · 60](../memory.zh-CN.md) | progressing → lag_only · stagnant → degraded · hard_error → degraded · probe_without_read → still_blocked · real_read → no_false_catchup | none / normal | 5 / 4 |
| e03 · T13-03 | [index · 61](../memory.zh-CN.md) | contiguous → advance · gap → hold · batch_interrupted → recover_key · race → single_swap · reader_pin → retain · backup_pin → retain | none / normal | 6 / 5 |
| e04 · T13-04 | [queue · 62](../memory.zh-CN.md) | baseline → all_progress · saturated_writer → receipt_progress · one_slot → fair · new_flood → old_progress · old_ready → new_progress · cancellation → release_checked | none / normal | 6 / 5 |
| e05 · T13-05 | [checkpoint · 63](../memory.zh-CN.md) | progressing → reclaim · busy → retry_bounded · same_generation_stuck → limit_read · generation_changed → rebase · slow_reader → bound_wait | none / normal | 5 / 4 |
| e06 · FX-13 | [observe · 25](../fixture.zh-CN.md) | normal → continuous · buffer_full → gap · slow → bounded · unwritable → alert · loss_report_failed → independent_exit | none / normal fixture | 10 / 8 |
| e07 · FX-17 | [observe · 29](../fixture.zh-CN.md) | off → baseline · no_reader → measure · slow → measure · polling → measure | none / normal (off), fixture (no_reader slow polling) | 4 / 3 |
| e08 · FX-29 | [observe · 48](../fixture.zh-CN.md) | healthy → progress · queue_full → gap · read_only → alert · no_space → gap · store_lost → stop_dispatch · both_lost → independent_alert · status_lost → unknown | none / normal fixture | 14 / 12 |
| e09 · FX-32 | [observe · 51](../fixture.zh-CN.md) | above_if_budget → allow_write · equal → stop · below → stop | open append gap seal directory_sync / normal fixture | 30 / 20 |
| e10 · FX-33 | [observe · 52](../fixture.zh-CN.md) | exact_budget → append · over → stop · sampling_failed → stop · full → gap · competed → verify_final_write | none / normal fixture | 10 / 8 |
| e11 · FX-34 | [checkpoint · 53](../fixture.zh-CN.md) | fast → progress · slow → bounded_wait · revoked → deny · overlap → measure_wal · same_epoch_stall → limit_read | none / fixture | 5 / 4 |
| e12 · XG-01 | [release · 75](../index.zh-CN.md) | clear → all_progress · slot_blocked → queue · pending_effect → quarantine · backlog → bound · combined → unrelated_progress | release_forward release_reverse / normal fixture | 20 / 16 |
| e13 · FX-07 | [decision · 19](../fixture.zh-CN.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e14 · FX-08 | [commit · 20](../fixture.zh-CN.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e15 · FX-09 | [attempt · 21](../fixture.zh-CN.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e16 · FX-16 | [markers · 28](../fixture.zh-CN.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e17 · FX-21 | [dependencies · 40](../fixture.zh-CN.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| e18 · FX-33 | [resume_below_h · 52](../fixture.zh-CN.md) | fresh_pass → no_probe · fresh_fail → no_probe | none / normal fixture | 4 / 2 |
| e19 · FX-33 | [resume_at_h · 52](../fixture.zh-CN.md) | ready → new_volume · preflight_failed → no_probe · probe_failed → backoff | none / normal fixture | 6 / 4 |
| e20 · FX-33 | [resume_above_h · 52](../fixture.zh-CN.md) | ready → new_volume · preflight_failed → no_probe · probe_failed → backoff | none / normal fixture | 6 / 4 |
| g01 · T13-02 | [recovered · 60](../memory.zh-CN.md) | dependency_probed ∧ functional_read ∧ actual_progress ∧ no_hard_fault | none / normal | 5 / 4 |
| g02 · T13-03 | [retire · 61](../memory.zh-CN.md) | switched ∧ no_reader ∧ no_backup ∧ no_other_hold | none / normal | 5 / 4 |
| g03 · FX-33 | [resume · 52](../fixture.zh-CN.md) | high_water_reached ∧ measurable ∧ budget_fits ∧ residual_above_low ∧ probe_passed | none / fixture | 6 / 5 |
| g04 · XG-01 | [freeze · 75](../index.zh-CN.md) | build_pinned ∧ config_pinned ∧ model_recorded ∧ evidence_complete ∧ residual_risks_disposed | none / normal | 6 / 5 |
| l01 · XG-01 | [soak · 75](../index.zh-CN.md) | `xg_01_combined_faults_l01_soak_combined_none_l_normal_wp13` | none / normal | 1 / 0 |
