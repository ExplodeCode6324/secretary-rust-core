# #5 · WP04 发布与 WP05 排期

[English](record.en.md) · [PR #13](https://github.com/ExplodeCode6324/secretary-rust-core/pull/13) · [已批方案](../2026-12-21-issue5-wp03/plan.zh-CN.md) · [发布稿](publication.zh-CN.md) · [WP05](../../architecture/acceptance/decisions/WP05.zh-CN.md)

## 已办发布

Master 确认后，独立复核者核 [#11 报告](https://github.com/ExplodeCode6324/secretary-rust-core/pull/11#issuecomment-7936907932)、目标和适用检查，合并 fd89c22d450d24157f107c079b8667d4bfbfe19e 至 main。核 [45470b61a9f92e29ed84d34e1cf6de9698c46ef2](https://github.com/ExplodeCode6324/secretary-rust-core/commit/45470b61a9f92e29ed84d34e1cf6de9698c46ef2) 两亲本为 v7 c6eac53 与该候选，合入树一致。无要求的 CI，非必需 Copilot 配额耗尽。快进本地 main，清理合入的 WP04 本地和远端分支。

已建 [WP04 #12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12) 和公开新仓的 [B01 #1](https://github.com/ExplodeCode6324/secretary-rust-benchmark/issues/1)、[B02 #2](https://github.com/ExplodeCode6324/secretary-rust-benchmark/issues/2)，核 B02 依赖 B01。公开前核 e739d0f 的三个文档及仓库范围。私有题库保留原文，仍私存。旧仓不动。已将 [#2](https://github.com/ExplodeCode6324/secretary-rust-core/issues/2) 的 WP04 待拆正文移交 #12，更新 [#5](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5) 和跨仓追踪，逐一回读五单正文相符。#5 保持开放。

## 本批计划与执行

ExplodeCode6324/secretary-rust-core · codex/issue5-wp05-acceptance → main，基于 45470b6。沿用 80682c4 方案和 Master 最新边界，仅做 #5。未领取、实施或运行任何后续单。

- 按 #2 的六条 WP05 要求，A 负责真实调用、恢复、重试和用量，B 负责上限、稳定前缀和实编对账，C 负责日志和系统故障。三名执行 agent 并行拆场景。调度者核分工、状态和引用，追加字段、重放断点、历史参数，串行整合排期和发布稿。先收 a01，#12 A/B 可接入，C 为验收条件。后续批次保留候选，WP06 的三条首试各自可验，WP07 收完整 M1。
- 用 Git 与一次性 Python 标准库 csv、re 和 pathlib 比对 v7 双语源行、逐族阶段、引用、测试名、两端与去重计数。核 284 族、568 处原行、26 条旧规则、13 行排期。WP05 覆盖 32 族、2,288 个唯一输入名、853 个配对行、531 个局部目标、89 个逻辑位置、d01 的 3×4 组合。WP04 回归 2,463 个输入名。组内校核修正 A 续办与历史链编号，初查发布稿时记录页尚未写入，补齐后重查链接。执行 git diff --check 和公开范围检查。
- [复核流程](../../../workflows/review.md)要求先 Claude Code 参考，再本地 agy 独立留档、逐条综合。准确 SHA、完整报告及结论以本页 PR 的对应评论为准。终审、合并和发布待定。风险为实际分支尚未产生、真实接收证据可能不足。所有产品项 NOT_TESTED。无 Rust、模型、设施或量化实验，无业务数据变更。撤回文档候选不改变已发布单。

## 增量复核

00011fc4e7c1db8da37015b1094136ba9b0aa2c6 · CHANGES_REQUIRED. agy 独立核对排期、清单、证据与发布边界后初判可过，指出 c02 台账方位。综合 Claude 意见后确认真实与受控归档混淆阻断。对照已批首试第 7–8 行，修复唯一真实 a01 为 l，路径 1 共享原键，其余全 c。采纳其余有效部分，统一先受控再真实，a25 分离 WP05 无工具与 WP06 工具回执复验，统一 #11 基线称谓并改正台账方位。增量重新核对双语、命名、配对和计数，按同一顺序回审。
