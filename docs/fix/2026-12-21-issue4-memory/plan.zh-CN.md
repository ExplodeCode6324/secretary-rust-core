# WP02 v3 · 工作记忆、软重置与实体

[#4][i] · [PR #8][p] · [English](plan.en.md)

在 secretary-rust-core 的 codex/issue4-wp02-architecture 分支从 36717b633eaf43b041c8cb7ebb98929bf4d13b6c 继续，目标 main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065。Master 已授权按讨论修改 docs/architecture。只做双语架构和 docs/fix 记录。字段、实现及实测留后续确认。未授权合并、关单或操作真实账户。

复用 WP01、v2 归档核验和旧 main 6b12f725、送测 0fd78858，核对摘要、双向对齐、退出及 World 依据。区分旧机制与新增要求。A、B、C、D 可并行，各写独立章节，统一由 Work 管事项、Maintenance 管作业、Context 管退出、World 管登记，派生内容随时可失效。

- A · Consciousness、工作、摘要、摘录。验收自动登记与跟进、受保护事项退出限制、分段预算、真使用衰减、原文和重建，语义不可用仍能查义务。
- B · 维护与对齐。验收小请求独立提交和失败重试、全历史双向轮转发现遗漏、长期工作提前恢复、晚到更正、缺件和中断后续办。
- C · World 与执行路由。核对实体范围、别名歧义、代管凭据边界、陈院士微信场景、实时枚举并探测执行器能力、能力变化、不可观测保持未知且禁止按登记推定可用、失联与任务结果归属。
- D · Context 和软重置。验收可配置空闲、同周期去重、最小接续、前台打断、崩溃与降级、强裁通知及降级禁强裁。普通退出仍独立。

E 在各包完成后独占整合决策、索引、系统时序、持久化、恢复、相关模块和公共合同。按 #4 和 WP01 §3 逐项查来源、链接、图与迁移、双语、权威与权限、恢复断言及 git diff。按长期事项恢复、空闲软重置、陈院士微信委托三个场景推演，包括离线恢复、重放与并发。Claude Code 独立审核计划和准确提交。文档问题以新提交修正，无运行数据变更。

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8
