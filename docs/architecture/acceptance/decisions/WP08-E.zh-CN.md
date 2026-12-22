# WP08-E · 对照与实际路径

[English](WP08-E.en.md) · [WP08](WP08.zh-CN.md) · [Series](Series.zh-CN.md) · [CSV](WP08-E.csv) · [Pairs](WP08-E-pairs.csv) · [Routes](../routes.md)

**NOT_TESTED** · 族 / 组 / 本地目标 / 配对行 / 输入 / 其中实试 · 8 / 10 / 47 / 75 / 92 / 1

在同一问题附近插入分项与最终任务反馈，隔开通知和正式答复。g01 逐次去掉一环，只有完整获权的本人答复可取。g02 断开观察后按原问题续取，核观察无已读或活动副作用。l01 经正式入口完成内置任务并独立核验目标。

按同单正文建初态，每对用等价副本。入口旁为固定版 `053c49e` 对应语言的行号。按族号取全行条件、保护及恢复。e 以配对表左端为对照，按列出的轴和模式展开。g 先全真，再逐项去掉，核相关分支或证明，不能推断其他项失败。l 按完整测试名独立留证。末列按输入 / 配对行计。

| 组 · 族 | 入口 · 行 | 变体 → 局部判据、合取项或真实测试名 | 轴 / 模式 | 数量 |
|---|---|---|---|---|
| e01 · FX-05 | [answer · 17](../fixture.zh-CN.md) | published → answer · partial → not_answer · final_feedback → not_answer · tool → not_answer · notice → not_answer · withdrawn → no_body | none / fixture | 6 / 5 |
| e02 · FX-18 | [observe · 30](../fixture.zh-CN.md) | offline → progress · connected → no_control · toggled → recover_by_id · task_feedback → no_reply_mix · unrelated_notice → no_read | none / fixture | 5 / 4 |
| e03 · FX-07 | [decision · 19](../fixture.zh-CN.md) | complete → traceable · first_false → show_first · multiple_failures → first_evaluated_failure · not_applicable → explain · short_circuit → skipped · unknown → unknown · reevaluated → reject_evidence | none / fixture | 7 / 6 |
| e04 · FX-08 | [commit · 20](../fixture.zh-CN.md) | complete → reconcile · trial → uncommitted · before_commit → check_receipt · rollback → no_visible_effect · receipt_lost → lookup · unresolved → no_retry · wrong_transaction → reject_link | none / fixture | 7 / 6 |
| e05 · FX-09 | [attempt · 21](../fixture.zh-CN.md) | known → correlate · first_error → preserve · retry → link · reuse → original_result · recovered_new_attempt → link · predecessor_missing → gap · local_refusal → zero_remote_only_if_proven · unknown → no_resend | none / fixture | 8 / 7 |
| e06 · FX-16 | [markers · 28](../fixture.zh-CN.md) | clean → allowlisted · credential → never_show · hidden_reasoning → never_show · ungranted → never_show · withdrawn → deny_reuse | error request result path / normal fixture | 40 / 32 |
| e07 · FX-21 | [dependencies · 40](../fixture.zh-CN.md) | complete → current_rights · proven_independent → check_scope · missing_origin → deny · indirect_withdrawal → deny · unbound → deny · changed_revision → revalidate · revoked → deny | none / fixture | 7 / 6 |
| g01 · FX-05 | [classify · 17](../fixture.zh-CN.md) | main_publication ∧ linked_input ∧ final_answer ∧ readable ∧ complete | none / fixture | 6 / 5 |
| g02 · FX-18 | [observe · 30](../fixture.zh-CN.md) | read_only ∧ matching_session ∧ allowed_projection ∧ no_side_effect | none / fixture | 5 / 4 |
| l01 · T09-01 | [execute · 35](../operations.zh-CN.md) | `t09_01_route_policy_l01_execute_native_task_none_l_normal_wp08` | none / normal | 1 / 0 |
