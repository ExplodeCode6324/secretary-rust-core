# WP02 · fixture 观测设计

[English](plan.en.md) · [#4][i] · [PR #8][p] · [WP03][w]

Master 已确认 v4，要求补齐 fixture 模式后交终审。secretary-rust-core 原分支 codex/issue4-wp02-architecture 从 4af399bd19ced2b820194202b8a0afadc728f20e 接续，目标 main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065。依据 #4、#5 和现有合同。仅改 docs/architecture 与 docs/fix 双语规格和记录。

1. 先定 fixture 观测合同。隔离域通过正常入口投题、收答、只读追踪，按因果键和水位重连。明确权威、权限、缺证、撤回、背压和非干预边界。区分外部执行器、宿主与评分。
2. 以该合同为依据，模块日志矩阵和 WP03 验收候选可并行起草。逐项覆盖 22 个模块与基础设施、保护和恢复、计量及日志缺口。逐条件扩展，覆盖早期最小路径。入口、测量、决策、索引和记录由同一人依次整合。
3. 核对原版、双语一致、模块及用例编号、图语法、链接、敏感信息和差异。Claude Code 独立复核计划、候选与增量。错误用后续文档提交修复。同步 PR 和 #5，交 Master 终审。无产品实施、实验、实例或数据变更，不修改 benchmark 仓库，不合并或关单。

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8
[w]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5

**边界。** WP03 共享 Fixture Helper 仅供隔离模块测试。fixture 模式不直写内部状态、不设专用业务分支或私有读取接口。仅通过现有协议追踪已授权日志。敏感内容过滤优先，观测缓存有界、溢出显式报缺，业务不等观察者。WP02 只提供场景候选，#5 引用同一组文档承接定版。
