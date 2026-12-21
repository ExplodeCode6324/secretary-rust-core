# WP02 架构设计计划

[English](plan.en.md) · [#4](https://github.com/ExplodeCode6324/secretary-rust-core/issues/4) · [WP01](../../audit/README.md)

2026-12-21 香港。ExplodeCode6324/secretary-rust-core 根目录，codex/issue4-wp02-architecture 从 main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065 建立，目标 main。Master 授权设计、独立复核后提交讨论。按指示全部规格放 docs/architecture，中文 README.md、英文 README.en.md 和以下各章 .zh-CN.md / .en.md。本目录保留 plan、record 双语稿，更新 docs/fix/README.md。保留原工作区其他变化。

1. 先锁输入。核 #2/3/4/5、README、WP01 A/B/X/P 和 Master 反馈、旧 #150/151、旧 Secretary main 6b12f72597a1ca78cfd7f071fb059225f49cfe5e 与送测 0fd78858ae022308f0870ccd94bbc67276f65e8d 的源码、规则、状态目录与测试。只读核私有封存身份及影响决策的实际故障样本，分开原始观察、复用结论和未知，公开材料去敏。验收为有版本和证据边界的输入清单。
2. 定义共享身份、写入和恢复规则后并行编写分章。storage 交付权威/依赖表、事务、历史分页、备份还原与配置。memory 交付 Context、请求预算、强裁健康门槛、World、承诺、Consciousness、索引与语义校验。runtime 交付 Main、Provider、Task、Execution、Action、Executor、调度、审批与资源等待。legacy 对旧不变量逐项裁定并覆盖原状态机及验收语义。各章独立写入，验收要求每个状态有权属、下一步、证据、合法组合及恢复条件，跨章引用一致。
3. 串行整合 README 和 acceptance，集中核对跨章约束避免出现第二权威。覆盖 #4 十一项决定、所有交付及十项验收，串起对话、读回、委托、故障与恢复，定义最小 TUI/API、测量、旧流程取舍、新不变量及保护与恢复断言，逐 ID 关联 WP01 和 WP03 待证事项、范围、责任与所需证据。首批接口与恢复不留空。
4. 检查来源和版本、逐项覆盖、双语含义与标识、链接、隐私、git diff --check 和文件范围。记录命令、首错和缺口。按工作流由独立 Claude Code（不可用则 agy）复核计划及草稿 PR 准确提交，修订回审，核实适用 CI，PR 与 #4 回链。交 Master 终审讨论，保留合并决定。只做文档，可回退本轮差异。无实现、迁移、部署、合并、关单或模型重测，不接触在途跑批。后到证据按 #4 定向分流。

## 分工与边界

本轮按 Master 明示例外使用 docs/architecture 作为唯一设计入口，record 记明，不改 AGENTS 或工作流，不在 design-cn/en 另存副本。核对 ee39cf39 README 与当前版、两版 memory-and-prompts.md。差异分别标版本，送测现象以同批送测版为准。Codex 负责来源、storage、整合、验证与交付，子代理各写 memory、runtime、legacy 一对。共享约束由 acceptance 统一定义六类故障矩阵、模块健康和独立诊断出口，进程 Supervisor 是唯一健康发布者，memory 只消费其快照作裁剪决策。record 记设计候选 SHA，交付者在 PR 和 #4 回链最终受审 SHA，合并经另行授权后由办理人回链合并版本。
