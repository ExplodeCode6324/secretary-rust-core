# WP03 · WP04 批次记录

[English](record.en.md) · [#5](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5) · [草稿 PR #11][pr] · [获批计划](../2026-12-21-issue5-wp03/plan.zh-CN.md) · [验收](../../architecture/acceptance/decisions/WP04.zh-CN.md) · [发布稿](publication.zh-CN.md)

香港时间 2026-12-22。ExplodeCode6324/secretary-rust-core，codex/issue5-wp04-acceptance → main。Master 确认 80682c4 方案并要求已定设计优先独立分派测试编写。按批先做 04，后续 WP 仍为候选。以 c6eac53f4cb907c0a6ec4181c0322274a1a25fae 为基线。01e511c167e9cc6b0fd42e9e4cee335bb5416566 保留含计划复核记录的 03f5f03 文件树 6c07fa6，发布提交用隐私邮箱。原计划内本地提交号保留作为历史标识。

## 执行与验证

- 调度者核 main 和 #5、整合排期和追溯、清点字段、补应用和队列、对照 #2 起草发布稿。三个独立测试执行者并行设计 A 存储、B 原件与诊断、C 运行观测。复核另行委派。只改架构验收文档、导航与本轮记录，未改工作流、代码或数据。
- 本地 Python 逐行比对 git show 的 v7 双语原文、已审排期与当前套表。131 T、115 A、34 FX、4 XG 共 284 族，568 处原行与当前 ID 对应，阶段递进。人工核前置与并行交付，表中依赖均指向已提供能力。核 26 条旧规则、D01–18、N01–24、WP01 证据编号、相对链接、双语表行及编号。首轮校核时发布稿指向尚未写入的本记录，中文首演简写 T01-05。补记录和完整编号后重查。
- 以 row 联接双语判断与 CSV，核 46 族、九列测试名、状态与词根。119 组共 1,233 行，另核 124 个记录字段与 20 个输入位置共 1,228 行，2,461 个名称无重复。a22 与 b17 各 3 × 4，c05 有 50 行。核 git diff --check 及变更清单。尚无 Rust 工程或本轮必需 CI。未执行产品、模型或断电试验。全部 NOT_TESTED，条件可达性与实现分母须由编码单核实。
- 复核范围为本批候选及相对已审计划的变化。按[流程](../../../workflows/review.md)同版先 Claude Code 参考，再由独立本地 agy 留存判断并逐条综合。送审时待结论，最后准确 SHA、审阅范围、处置和 CI 以 [PR #11][pr] 报告为准。Master 终审、合并和发布待定。未建子单，未迁移 #2、#5 或 benchmark，保留 #5 开放。恢复按发布稿回读和保留并发变更。

[pr]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/11
