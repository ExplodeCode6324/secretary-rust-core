# WP12a-E · 对照与实际路径

[English](WP12a-E.en.md) · [WP12a](WP12a.zh-CN.md) · [Series](Series.zh-CN.md) · [CSV](WP12a-E.csv) · [Pairs](WP12a-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · 族 / 组 / 本地目标 / 配对行 / 输入 / 其中实试 · 7 / 8 / 37 / 65 / 80 / 2

g01 固定已保存响应，分别改一条引文与一个来源修订。前者拒绝非法段，后者重验冲突。核旧有效版及未处理区间。l01 验真实保护事项，l02 经实际维护模型更新一段，核后续装配与回答。

按同单正文建初态，每对用等价副本。入口旁为固定版 `053c49e` 对应语言的行号。按族号取全行条件、保护及恢复。e 以配对表左端为对照，按列出的轴和模式展开。g 先全真，再逐项去掉，核相关分支或证明，不能推断其他项失败。l 按完整测试名独立留证。末列按输入 / 配对行计。

| 组 · 族 | 入口 · 行 | 变体 → 局部判据、合取项或真实测试名 | 轴 / 模式 | 数量 |
|---|---|---|---|---|
| e01 · FX-07 | [decision · 19](../fixture.zh-CN.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e02 · FX-08 | [commit · 20](../fixture.zh-CN.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e03 · FX-09 | [attempt · 21](../fixture.zh-CN.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e04 · FX-16 | [markers · 28](../fixture.zh-CN.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e05 · FX-21 | [dependencies · 40](../fixture.zh-CN.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| g01 · T04-01 | [publish · 13](../memory.zh-CN.md) | schema_valid ∧ ids_known ∧ quotes_exact ∧ fields_allowed ∧ no_contradiction ∧ within_limit ∧ same_revision ∧ source_current | none / normal | 9 / 8 |
| l01 · T11-02 | [work · 34](../memory.zh-CN.md) | `t11_02_proof_grade_l01_work_protected_none_l_normal_wp12a` | none / normal | 1 / 0 |
| l02 · T04-01 | [maintain · 13](../memory.zh-CN.md) | `t04_01_invalid_segment_l02_maintain_segment_none_l_normal_wp12a` | none / normal | 1 / 0 |
