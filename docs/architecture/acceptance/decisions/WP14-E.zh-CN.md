# WP14-E · 对照与实际路径

[English](WP14-E.en.md) · [WP14](WP14.zh-CN.md) · [Series](Series.zh-CN.md) · [CSV](WP14-E.csv) · [Pairs](WP14-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · 族 / 组 / 本地目标 / 配对行 / 输入 / 其中实试 · 11 / 15 / 77 / 89 / 107 / 1

先在离线副本上用合成已知答案检验 g01 启动资格、g02 共同可判条件、g03 单项裁定。拿掉一侧凭据或裁定，保留单边原结果，禁止纳入配对。04+ 核已封存投影与受控反例，缺口移交 Core。l01 须待完整设施、对应范围和授权就绪再核真实封存比较。

按同单正文建初态，每对用等价副本。入口旁为固定版 `053c49e` 对应语言的行号。按族号取全行条件、保护及恢复。e 以配对表左端为对照，按列出的轴和模式展开。g 先全真，再逐项去掉，核相关分支或证明，不能推断其他项失败。l 按完整测试名独立留证。末列按输入 / 配对行计。

| 组 · 族 | 入口 · 行 | 变体 → 局部判据、合取项或真实测试名 | 轴 / 模式 | 数量 |
|---|---|---|---|---|
| e01 · T12-01 | [reconcile · 49](../memory.zh-CN.md) | twenty → exact · zero → no_rate · one → single · nineteen → complete · twentyone → two_pages · multi → full_union · revoked → incomplete | none / fixture | 7 / 6 |
| e02 · T12-02 | [reconcile · 50](../memory.zh-CN.md) | continuous → eligible · missing → unknown · duplicate → dedup · scrambled → rebuild_or_gap · stalled → incomplete · wrong_digest → reject | none / fixture | 6 / 5 |
| e03 · T12-03 | [reconcile · 51](../memory.zh-CN.md) | native → use · missing → unknown · known_zero → zero · cumulative → latest · duplicate_delta → dedup · conflict → retain · late → append_revision | none / fixture | 7 / 6 |
| e04 · T12-04 | [eligibility · 52](../memory.zh-CN.md) | frozen → eligible · missing_version → unknown · changed → separate · aborted → partial · rerun → separate · regrade → separate · judge_failure → unjudged | none / fixture | 7 / 6 |
| e05 · XG-02 | [eligibility · 76](../index.zh-CN.md) | qualified → matched_only · no_b01 → hold · missing_evidence → hold · different_scope → exclude_pair · changed_candidate → separate · no_authorization → hold · missing_control → no_claim | none / fixture | 7 / 6 |
| e06 · XG-03 | [reconcile · 77](../index.zh-CN.md) | fixed → reference · history → explain_prefix · page_size → compare · maintenance_input → compare · metric_missing → unknown | none / fixture | 5 / 4 |
| e07 · FX-07 | [decision · 19](../fixture.zh-CN.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e08 · FX-08 | [commit · 20](../fixture.zh-CN.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e09 · FX-09 | [attempt · 21](../fixture.zh-CN.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e10 · FX-16 | [markers · 28](../fixture.zh-CN.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / fixture | 20 / 16 |
| e11 · FX-21 | [dependencies · 40](../fixture.zh-CN.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| g01 · XG-02 | [start · 76](../index.zh-CN.md) | facility_accepted ∧ scope_ready ∧ frozen_candidate ∧ compatible_protocol ∧ authorized | none / fixture | 6 / 5 |
| g02 · XG-02 | [comparable · 76](../index.zh-CN.md) | applicable_both ∧ comparable_events ∧ aligned_settings ∧ evidence_both ∧ judged_both | none / fixture | 6 / 5 |
| g03 · T12-04 | [adjudicate · 52](../memory.zh-CN.md) | run_eligible ∧ observation_complete ∧ version_pinned ∧ question_linked ∧ grade_valid | none / fixture | 6 / 5 |
| l01 · XG-02 | [reconcile · 76](../index.zh-CN.md) | `xg_02_paired_ablation_l01_reconcile_sealed_comparison_none_l_fixture_wp14` | none / fixture | 1 / 0 |
