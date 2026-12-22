# #5 · WP06–15 排期与验收设计

[English](record.en.md) · [PR #15](https://github.com/ExplodeCode6324/secretary-rust-core/pull/15) · [方案 80682c4](../2026-12-21-issue5-wp03/plan.zh-CN.md) · [前一轮](../2026-12-22-issue5-wp06/record.zh-CN.md) · [发布稿](publication.zh-CN.md)

ExplodeCode6324/secretary-rust-core · `codex/issue5-wp06-acceptance` → `main` · [基线 053c49e](https://github.com/ExplodeCode6324/secretary-rust-core/commit/053c49e1215ea3330c5773de68d70796cb2ba7db) · [WP02 v7](https://github.com/ExplodeCode6324/secretary-rust-core/tree/c6eac53f4cb907c0a6ec4181c0322274a1a25fae/docs/architecture)

Master 要求本轮排完 [#2](https://github.com/ExplodeCode6324/secretary-rust-core/issues/2) 剩余工作。子代理分工拆解各单、共用规则、系统路径和发布稿，调度者验收。沿用 WP04 #12、WP05 #14 及独立仓两张单。将 WP06 首试和 WP07–15 的十张单一并交审。按依赖和可见成果排序，缺工时基线，未设日期。只做排期，未合并本 PR、未建新单、未领取下游工作。

## 对照 [#5](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5) 十项完成标准

下表记录设计核对及待办。现有第 6 项仅确认分工和建单。本轮未修改勾选或关闭 Issue。

| 项 | 可复核的交付与余项 |
|---|---|
| 1 | [追溯](../../architecture/acceptance/trace.zh-CN.md)从 WP01 故障和 v7 的 D01–18、N01–24 落到稳定场景与[逐族排期](../../architecture/acceptance/routes.md)。26 项旧裁定保留 12、重写 13、废弃 1。历史实证与推演分列 |
| 2 | [队列](../../architecture/acceptance/index.zh-CN.md)区分接口、联验与优先级。WP09、WP10 可独立准备，WP11 事实部分可自 M1 开始。WP07 先交接口，B01 再回供最小联通。无旧仓改造或整套模拟前置 |
| 3 | [WP04 #12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12) 先验提交中断与重开，[WP05 #14](https://github.com/ExplodeCode6324/secretary-rust-core/issues/14) 先验保存后重启不重发。[WP06](../../architecture/acceptance/decisions/WP06.zh-CN.md) 独立循环和三条首试单验，后续逐单先交最小可运行路径 |
| 4 | [系统路径](../../architecture/acceptance/system-tests.zh-CN.md)在 WP07 验冷启回读、客户端及离线还原，WP09 验真实委托，WP10 验跨重启调度，WP12b 验语义故障下 M1–M3 和恢复追赶。复用须版本和条件等价，分列未证范围 |
| 5 | [测试分工](../../architecture/acceptance/decisions/Series.zh-CN.md)与[条件规则](../../architecture/acceptance/decisions/WP04-conditions.zh-CN.md)覆盖 T01–T14、审计推演与组合故障。调度者优先另派测试执行 agent，按实际源码补每句判断的条件、短路与独立翻转，另交正常、保护与恢复的系统证据 |
| 6 | [B01](https://github.com/ExplodeCode6324/secretary-rust-benchmark/issues/1) 和 [B02](https://github.com/ExplodeCode6324/secretary-rust-benchmark/issues/2) 属独立公开仓。Core 保留生产客户端、自测与联验。执行器只投题并从获权 fixture 日志提取状态和已发布输出。私有题库保留原文，不进入公开仓 |
| 7 | [计量](../../architecture/contracts/measurement.zh-CN.md)约束分母、未知、展示截断、候选、重试和性能。[量化前置](../../architecture/acceptance/black-box.zh-CN.md)未满足时不评记忆。B02 同版消融最早在 M4，正式比较需 WP13 冻结，WP14 分析 |
| 8 | v7 管行为，验收目录管排期、条件和场景。子单引用固定合入版本，父页待发布后收敛为链接，旧批记录保留 |
| 9 | [发布稿](publication.zh-CN.md)覆盖 WP06–15，含 WP12a、WP12b 共用详情迁移规则。实际建单、#2 和 #5 串行更新与回读均待授权 |
| 10 | LongMemEval 与排期独立。新证据按实际版本、截止和可比范围补入受影响单。涉及权威、接口、持久化或恢复假设才定向修订相应设计。未知留缺，不补算未执行结果 |

## 验证与复核边界

对照 #2 剩余详情和 #5 里程碑，用 Python 标准库和 Git 逐行核 284 族（T 131、A 115、FX 34、XG 4）的 568 处 v7 中英来源、现行编号、归属顺序、旧裁定、13 行排期与 11 行发布依赖。技术与联验依赖可拓扑排序。场景族原行内容保留，行号按 #13 固定合入版本核对，现行页按编号定位。核中英编号、链接、表行和 `git diff --check`。全量清单、准确候选、适用 CI 与最终复核以 PR #15 的对应记录为准。

[8b9eac2](https://github.com/ExplodeCode6324/secretary-rust-core/commit/8b9eac2ac0313956fdc321a01486f808a1e5e0f9) 仅覆盖 WP05 发布留档及 WP06 原稿。Claude Code 参考，本地 agy 独立初审后核实参考意见并汇总为 `PASS_PENDING_CI`。其后明确 default 须全部适用策略允许，跨表证据只在前提相同且逐断言映射时共用。d03 重启只查原键，换键移至 d07 隔离副本。d05 分预检、提交前复验和冷启后预检，真实提交断点归 d24。

扩围后的候选按[流程](../../../workflows/review.md)重新做 Claude 参考、agy 独立复核和汇总，完整报告后附 PR #15。旧结论不覆盖新增范围。Master 终审、合并与发布待定。可在发布前撤回草稿而不影响已建单。未构建产品、运行产品模型、评测记忆或部署。实际语句覆盖与系统结果均为 **NOT_TESTED**。
