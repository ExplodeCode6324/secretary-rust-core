# WP02 v4 · 审计修订、首批接口与早期验收

[English](plan.en.md) · [#4][i] · [PR #8][p] · [WP03 #5][w]

secretary-rust-core，codex/issue4-wp02-architecture 从 914f527809cf0deb3ca83d767f669c7a2c996864 继续，目标 main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065。按 Master 对审计复评第 1–3 项及第 4 项在 #5 标注并补全验收场景的最新授权，在 docs/architecture 写双语设计，提前拟定首批字段和验收，docs/fix 记录。#5 标注排期与用例要求，保持候选，不代替 WP03 定版。暂不决定内置 benchmark、fix 或测试模式，不建实现 Issue、不编码、不合并、不关单。

## 范围、顺序及通过条件

对照 Master 提供的 914f527 审计和复评、#2、#4、#5、WP01 与 v3。以下按统一身份和模块边界并行，文件互斥，E 待各包交付后整合。

- A · A1/A2 修订 Task、Execution、Scope、Action、Scheduler。检查未关联更正、最后放行、按业务授权防重、并发、已完成、未知、部分履约与追加授权。补时钟和首次触发边界。
- B · A3/A4 修订 Main、Runtime、Context、配置与通知等。验换窗或正常结束、跨轮工具组、非终态问题与部分反馈、审批驳回、空闲和独立窗口。A 与 B 共享的 Execution 由 A 写，E 核对交接。
- C · WP04–WP07 首批字段和接口，覆盖真实读写入口、类型与可空、键与修订、职责、事务、错误、分页、失效、恢复及最小 Work。核对 A/B 同名语义，不提前固定远期存储实现。
- D · 在 docs/architecture/acceptance 单独存放 #5 的候选场景，由 WP03 承接定版，Issue 引用同一组中英对应文档。WP02 只裁定行为与断言。覆盖验收入口、三条首试路径、T01–T14、N01–N24 与审计反例。场景按稳定 ID 映射候选实施包，列初态、判断条件、独立真反例、边界、故障点、重启重放、恢复、断言与证据。A 承接 A1/A2、B 承接 A3/A4 的用例，尽可能覆盖每一个判断的每一个条件。补离线重复接管、单槽公平及额度争用。
- E · 同步决定、合同、图、权威表与引用。检查双语结构与语义、字段关联、场景唯一性和分支覆盖、源码版本、链接、Mermaid、隐私和 git diff。Claude Code 复核计划与准确候选，增量回审。PR 和 #5 回链，通知 Master。文档问题以新提交修复，无运行数据变更。测试为待实现要求，不宣称真实通过。

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8
[w]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
