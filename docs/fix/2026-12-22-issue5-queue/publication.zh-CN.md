# #5 · WP06–15 正式单与追踪页发布稿

[English](publication.en.md) · [工作记录](record.zh-CN.md) · [PR #15](https://github.com/ExplodeCode6324/secretary-rust-core/pull/15)

**尚未发布。** Master 终审并授权合并与建单后，一次按下表从上至下发布 11 张 Core 单。不预占编号，不分派、不领取、不启动实施。已有 [WP04 #12][12]、[WP05 #14][14]、[B01][b1] 和 [B02][b2] 不重建。此稿接替 [WP06 发布稿](../2026-12-22-issue5-wp06/publication.zh-CN.md)的追踪步骤，保留其新单正文。

## 标题、依赖与正文源

用第一列作标题，方括号保留为普通文本。每张单分中文和英文两节，各取对应语言的同一行。第二列置于正文开头，WP 代号加实际 Issue 链接。第三列链接指向该语言的精确正文源。WP06 仅取旧稿的「新单」节，含验收框，止于「发布后依次回读」前。其余十单在第二列后加入下节公共正文，再逐字附本单清单全文，移除重复一级标题。各附表、原始证据和命令模板保留链接。两种语言必须使用同一 M。

| 标题 | 必要依赖、交付次序与联验 | 正文源 |
|---|---|---|
| [WP06] 独立 Runtime 与 Main 三条文本首试 | [WP04 #12][12]、[WP05 #14][14] | [新单](../2026-12-22-issue5-wp06/publication.zh-CN.md) |
| [WP07] 本地客户端、完整还原与 M1 | WP04、WP06。先交接口给 [B01][b1]，最小联通后签 M1 | [WP07](../../architecture/acceptance/decisions/WP07.zh-CN.md) |
| [WP08] Scope、Task、Execution 与原生即时任务 | WP06、WP07。用原生 Adapter，无须 Scheduler | [WP08](../../architecture/acceptance/decisions/WP08.zh-CN.md) |
| [WP09] 外部 Executor Adapter 与真实任务委托（M2） | WP08。联验真实外部 Agent，扩 [B01][b1] 任务观测 | [WP09](../../architecture/acceptance/decisions/WP09.zh-CN.md) |
| [WP10] Scheduler、持久唤醒与跨重启调度（M3） | WP08 任务入口与 WP06 Main。交付接 WP09，无外部协议依赖，扩 [B01][b1] 触发观测 | [WP10](../../architecture/acceptance/decisions/WP10.zh-CN.md) |
| [WP11] World 事实、实体与基础索引 | WP04、WP07。设备联验加 WP09，交付接 WP10 | [WP11](../../architecture/acceptance/decisions/WP11.zh-CN.md) |
| [WP12a] 工作视图、分段维护与坏段恢复 | WP07、WP08、WP11，定时接 WP10 | [WP12a](../../architecture/acceptance/decisions/WP12a.zh-CN.md) |
| [WP12b] 双向对齐、空闲软重置、恢复追赶与 M4 | WP12a、WP10。M4 联验加 WP09 和 [B01][b1] 任务、触发及语义扩展。同版消融另需 [B02][b2] 条件 | [WP12b](../../architecture/acceptance/decisions/WP12b.zh-CN.md) |
| [WP13] 全链路可靠性、持续运行与资源验证 | WP09、WP10、WP12b。交付可复现冻结候选 | [WP13](../../architecture/acceptance/decisions/WP13.zh-CN.md) |
| [WP14] 独立基准比较与差异分析 | WP13 冻结、[B01][b1] 完整验收。[B02][b2] 执行获准的正式比较，Core 分析结果 | [WP14](../../architecture/acceptance/decisions/WP14.zh-CN.md) |
| [WP15] 新数据域启用与使用验收 | WP13、WP14 结果及 Master 确认用途。部署和接管另需授权 | [WP15](../../architecture/acceptance/decisions/WP15.zh-CN.md) |

## WP07–15 公共正文

[总追踪 #2][2] · [架构 #4][4] · [排期 #5][5] · M · [次序与分工](../../architecture/acceptance/index.zh-CN.md) · [逐族归属](../../architecture/acceptance/routes.md) · [规则与故障](../../architecture/acceptance/trace.zh-CN.md) · [测试写法](../../architecture/acceptance/decisions/Series.zh-CN.md) · [系统路径](../../architecture/acceptance/system-tests.zh-CN.md) · [测量](../../architecture/contracts/measurement.zh-CN.md)

**产品 NOT_TESTED。** 先交本单最小可运行片段，分别复核，每个阶段仅签已接通的范围。

- [ ] 启动时登记实现者与测试执行者。设计已定，调度者优先另派独立执行 agent 先写测试、冻结预期和反例。未分开时说明原因、实际分工和缺口。两者均不兼任独立复核者。
- [ ] 按本单清单、适用的 04+ 和[首次真实升级](../../architecture/acceptance/decisions/Upgrade.zh-CN.md)逐项核对。用生产入口和真实类型，必要时以合法小夹具建初态。按源码逐句映射判断、原子条件真与假、短路、独立翻转、边界及不可达依据，补齐新增分支。
- [ ] 同一候选另跑整系统正常、注错、保护、无关工作、重启和恢复路径。查禁发、原键结果、可见输出和恢复后实际进展。未知效果先隔离查证，禁止盲重发。保留首错，修复后重跑受影响路径。
- [ ] 提交候选 SHA、配置、命令、测试名、条件与路径各自结果、缺测及证据引用。实跑缺证记 UNKNOWN。按[工作流](../../../workflows/review.md)复核。跨仓只按[黑盒合同](../../architecture/acceptance/black-box.zh-CN.md)联验，执行器只投题并从获权 fixture 日志取状态和已发布输出。设施完整验收、适用范围、冻结条件和授权全部满足后才量化记忆。私有原件只在私域留存。

## 发布、追踪页拟稿与恢复

1. 独立复核者按流程核实 PR 头、合并结果、适用 CI 和授权。M 取 main 上已核实的完整合入 SHA。用 `https://github.com/ExplodeCode6324/secretary-rust-core/blob/M/` 加按原文件目录解析的仓内路径，替换所有相对链接并保留锚点。M 本身链接合入提交。展开引用式链接，保留历史固定版本和跨仓网址。校验双语、长度、链接与占位符，超限或有歧义先修稿。保存 [#2][2]、[#5][5] 的原文、状态、更新时间和检查框。按全部状态查重。
2. 每单建成即回读仓库、真实编号、链接、两语正文、依赖、范围、验收、恢复、无指派和未勾状态，再更新 #2。拟用「- [ ] 实际链接 — WP 代号 · 标题短述 · M 下本单清单」。在正式区按序追加，将依赖表对应项链接到新单，仅删除已完整移交的待拆索引项和详情。WP12a 和 WP12b 均回读前保留共用详情并注明已转部分。每次据实更新已拆范围，保留未拆内容、独立仓链接与既有状态。
3. 回读 #2 后再更新 #5「当前交付」。过程稿为「[PR #15](https://github.com/ExplodeCode6324/secretary-rust-core/pull/15) 已合入 M。WP06 起已发布至当前单（逐单实际链接），其余待发布。本单开放，产品 NOT_TESTED。」保留 #11、#13 历史交付和已发单链接。回读后继续下一单。每步写前复查版本，若并发、超时或结果未知，先回读比差异，保留他人修改，从首个缺失步骤恢复，禁止重复开单或整页回滚。
4. 全部回读后，#2 最终只保留原有及新增各单的真实链接、概述与逐单完成框，含 [B01][b1]、[B02][b2] 独立跟踪。公共排期链接置于 #5 概述内。原有完成状态逐项保留，新单均未完成。去除已迁出的详表和拆分说明前，核对每项要求已由对应新单、#5 或固定设计承接。
5. #5 最终替换过程稿为「PR #15 已合入 M。WP06–15 共 11 单均已发布（逐单实际链接）。[排期](../../architecture/acceptance/index.zh-CN.md)、[逐族](../../architecture/acceptance/routes.md)、[追溯](../../architecture/acceptance/trace.zh-CN.md)、[条件](../../architecture/acceptance/decisions/WP04-conditions.zh-CN.md)、[系统路径](../../architecture/acceptance/system-tests.zh-CN.md)、[联验](../../architecture/acceptance/black-box.zh-CN.md)与[计量](../../architecture/contracts/measurement.zh-CN.md)均固定到 M。产品全部 NOT_TESTED。本单保持开放。」用固定链接替换已迁移的重复规范，保留目标、来源、完成标准、LongMemEval 接续、历史交付与未决项。按[记录](record.zh-CN.md)十项逐一附证，仅在验收且获准后同步相应勾选。最后逐单核对 #2、#5、子单和 B01/B02 依赖，留回读结果与差异。关闭 #5、领取后续单和变更独立仓状态均须另行授权。

[2]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/2
[4]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[5]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[12]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/12
[14]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/14
[b1]: https://github.com/ExplodeCode6324/secretary-rust-benchmark/issues/1
[b2]: https://github.com/ExplodeCode6324/secretary-rust-benchmark/issues/2
