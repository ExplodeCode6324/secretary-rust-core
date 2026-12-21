# WP02 v3 · 工作记忆与实体复核记录

[English](record.en.md) · [计划](plan.zh-CN.md) · [设计](../../architecture/README.md) · [前轮](../2026-12-21-issue4-detail/record.zh-CN.md) · [#4][i] · [PR #8][p]

2026-12-21 香港。ExplodeCode6324/secretary-rust-core，codex/issue4-wp02-architecture 从 36717b633eaf43b041c8cb7ebb98929bf4d13b6c 继续，目标 main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065。Master 要求按讨论将自主工作记忆、原文对齐、分段维护、软重置和 World 实体路径写入 docs/architecture。具体字段设计等 Master 确认。

## 依据与分工

- gh pr view、gh issue view、git status、git rev-parse 核对 PR、#4 和工作树。沿用[审计](../../audit/README.md)及前轮封存核验，git show 与 git grep 对照旧 main 6b12f725 和送测版 0fd78858。旧[投影][projection]、[双向核对][alignment]及[维护调度][idle]支持分层与独立轮转。未从所查路径证实完整的 4 小时自动近清空闭环。软重置、提前恢复、衰减规则和实时探测按本轮目标规格处理。
- Claude Code 计划首审 CHANGES_REQUIRED，补实时能力发现、未知处理、场景清单与英文双向表述。复审 CHANGES_REQUIRED，统一权威与权限后通过。三个子代理分写 A、B、C。Codex 编写 D，整合 E 并核对调用方。保留本地工作流和 Finder 文件。

## 规格核对

| 场景 | 对应合同与故障推演 |
|---|---|
| 三个月后恢复 | D07、D09、N19–N21。保护事项与活跃度分离，待办、缺段、无关联改期、独立对齐及恢复后重查 |
| 空闲重置 | D05、D06、D17、N14–N15、N22。新输入抢先、切换断电、降级禁强裁与实发缺口 |
| 陈院士微信 | D08、D18、N23–N24。重名、代管、探测失败、换账号、效果未知及原目标核查 |

Python 核对旧版工具、规则、状态、引用、双语结构、代码、数字与隐私标记。Mermaid 11 解析图，git diff --check 核空白。首轮链接检查发现尚未落盘的本记录双语入口，补齐后复查。WP01 §3 的预算与恢复、回执、用量与分页、实发证据及测量边界继续适用。仅做文档推演。未运行产品模型、操作设备或账户、执行 Rust 测试或故障注入。实际效果由 WP03 验证。

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8
[projection]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/memory-state.ts#L94-L154
[alignment]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/memory-and-prompts.md#L106-L136
[idle]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/memory-maintenance.ts#L241-L264

## 候选验收

Claude Code 对 247e7bb56c69faba97bc7eb4ea0387d2311ec49d 复核 #4、WP01 §3、相对 36717b6 的 57 个文件差异统计及相对 main 的 77 个文件全文。核对状态图与守卫、双语、义务保护、对齐、重置中断、探测、授权及恢复，无阻断。原判 PASS_PENDING_CI。main 未设置必需检查，Actions 工作流为零。复核者未独立执行工具校验。

执行侧复查时 zsh 将旧版变量后的冒号解释为修饰符，改用带花括号的版本再核两版。发现客户端遗留事项名称，统一为 conscious.resolve，补工作与实体入口。最终检查 32 对架构文档、22 份模块规格、18 项决定、24 条断言、26 个 Mermaid 图块、950 处相对路径及 14 个旧版文件引用，未见错误。沿用前轮 Git Data API 核对树与提交后非强制快进。增量独立复核和最终 SHA 见 [PR #8][p] 与 [#4][i]，保留草稿交 Master 讨论。
