# WP12b-E · 对照与实际路径

[English](WP12b-E.en.md) · [WP12b](WP12b.zh-CN.md) · [Series](Series.zh-CN.md) · [CSV](WP12b-E.csv) · [Pairs](WP12b-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · 族 / 组 / 本地目标 / 配对行 / 输入 / 其中实试 · 7 / 7 / 45 / 73 / 87 / 1

g01 用活跃过且已到阈值的单代。仅在提交前插入输入，查旧决定失效，另让重置先提交，查次序和原协议。对不可独立的代次与活动列耦合。l01 真实改期不带关联 ID，核回扫、旧目标处置与下一次接续。

按同单正文建初态，每对用等价副本。入口旁为固定版 `053c49e` 对应语言的行号。按族号取全行条件、保护及恢复。e 以配对表左端为对照，按列出的轴和模式展开。g 先全真，再逐项去掉，核相关分支或证明，不能推断其他项失败。l 按完整测试名独立留证。末列按输入 / 配对行计。

| 组 · 族 | 入口 · 行 | 变体 → 局部判据、合取项或真实测试名 | 轴 / 模式 | 数量 |
|---|---|---|---|---|
| e01 · FX-07 | [decision · 19](../fixture.zh-CN.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e02 · FX-08 | [commit · 20](../fixture.zh-CN.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e03 · FX-09 | [attempt · 21](../fixture.zh-CN.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e04 · FX-16 | [markers · 28](../fixture.zh-CN.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e05 · FX-21 | [dependencies · 40](../fixture.zh-CN.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| g01 · T04-08 | [reset · 20](../memory.zh-CN.md) | enabled ∧ previous_activity ∧ threshold_reached ∧ elapsed_verified ∧ generation_current ∧ no_active ∧ no_unclaimed ∧ no_ready_priority ∧ waiter_safe ∧ not_already_reset ∧ maintenance_ready ∧ alignment_ready ∧ actual_read ∧ current_authority ∧ healthy ∧ continuation_fits | none / normal | 17 / 16 |
| l01 · T04-06 | [align · 18](../memory.zh-CN.md) | `t04_06_unlinked_change_l01_align_rescheduled_none_l_normal_wp12b` | none / normal | 1 / 0 |
