# WP02 第二轮 · 从决策到模块规格

[English](plan.en.md) · [任务 #4][i] · [草稿 PR #8][p] · [前轮证据](../2026-12-21-issue4-wp02/record.zh-CN.md)

2026-12-21 香港。ExplodeCode6324/secretary-rust-core 根目录，codex/issue4-wp02-architecture 自 517cde48cea815d99056b0148d288b00c165b5b7 继续，目标 main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065。Master 已批准按讨论方案细化，沿用 docs/architecture 作为唯一规格目录的例外。保留工作流与其他本地修改。仅文档，回退本轮差异即可，无数据变更或模型重测。

1. 先核对 #4、WP01、前轮封存证据与旧 main 6b12f725、送测版 0fd78858 的工具、提示和状态目录。用 decisions/architecture-decisions 集中裁定旧架构、16 个工具、26 条规则和 44 个旧状态，保留证据、代价与替代规格链接。
2. 先定身份、决策编号、工具合同和 Main 样板。Main 只负责秘书协调，执行交 Task。采用 conscious_query、conscious_update，区分持久事项与可重建看板。明确 14 个候选工具的入参、权限、结果和错误。按职责并行编写 modules 下的配对文档，文件互斥。Codex 负责 main、agent-runtime、provider、系统与整合。三个子代理分别负责 context/log，world/consciousness/maintenance/index，task/scheduler/execution/action/executor/scope。验收每个有状态模块的类型、所有者、输入输出、合法边与证据、重启、降级、不变量、验收和跳转。模型入口追加实际可见信息、提示、工具与失败反馈。
3. 串行整合双语 README、system 下的 overview、dependencies、persistence、recovery，modules/settings、notification 与 contracts 下的 invariants、diagnostics、measurement、client-api。替换原六对综合章节，修复旧记录链接，保留历史结论。本目录保存双语 plan、record，更新 docs/fix/README.md。逐场景走查从触发、持久记录、模型可见、动作到用户回执，含强裁跨请求、混合裁剪、故障降级进入与解除、降级禁强裁（含混合方案中强裁步骤）和安全退出不足时的暂停与恢复、重启、撤回、最小预算与禁止无效重试，以及调度、核查与永久失联。
4. 逐行核对 WP01 首页 §3 的 Master 反馈与决策表，校验 #4 十一项决定、十项验收、T01–T14、N01–N13 及新增断言、工具集合和状态迁移、双语、链接、隐私、文件范围和 git diff --check。按工作流请独立 Claude Code（不可用则 agy）复核计划和准确候选，按材料长度分包并做跨包复核。记录首错、处置与回审，核目标与实际 CI，回链 PR 和 issue 后交 Master。无合并、部署或关单。

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8
