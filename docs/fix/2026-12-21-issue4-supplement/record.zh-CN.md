# WP02 v7 · 逐项处置与交接

[English](record.en.md) · [计划](plan.zh-CN.md) · [#4 增补][i] · [WP03 #5][w] · [候选提交及复核][pr]

开工核对本地与远端 main 均为 8addee0316c7bff0ed76949e66a19d1e44d60270。对照 #4 正文中 2026-12-21 的补充及 v6 合并版。A、B、R 是补充编号，右列为既有验收体系的用例族，两者分开引用。以下记录取舍和实现落点，行为以[架构正文](../../architecture/README.md)为准。

| #4 | 判断与主责入口 | 验收落点 |
|---|---|---|
| A1 | 继承旧版稳定布局，移除动态系统头回退。[Provider](../../architecture/modules/provider.zh-CN.md) 实编核验 | WP05–WP06 · T02-13–15, XG-03 |
| A2 | 补 [Context](../../architecture/modules/context.zh-CN.md) 共享窗口闭合顺序与冲突重算，禁止整表覆盖 | WP06–WP07 · T03-14–15 |
| A3 | 简化为 [Work](../../architecture/modules/conscious-work.zh-CN.md) 单入口，区分草稿、接受、发布与补录 | WP06 · A3-18, A3-20–21, T11-10 |
| A4 | [Main](../../architecture/modules/main.zh-CN.md) 绑定完整原件和稳定单元，沿原轮核实语义 | WP06, WP08 · A3-23–24, A1-31 |
| A5 | [日志写入器](../../architecture/system/persistence.zh-CN.md) 逐批主动限写，保留原卷，竞态仍可能耗尽磁盘 | WP04 · FX-32–33 |
| A6 | [Store](../../architecture/contracts/fields-store.zh-CN.md) 分开逻辑版本与物理读、逻辑请求与存储布局 | WP04–WP07 · T01-12–13, T12-05, T13-05, FX-34 |
| B2 | 保留强裁健康门槛，验证安全退出够与不够 | WP06, WP12 · T03-03, T03-07 |
| B4 | [软重置](../../architecture/modules/soft-reset.zh-CN.md) 只隔离能可靠接回的未答问题 | WP12 · A4-20–21 |
| B7 | [对齐](../../architecture/modules/alignment.zh-CN.md) 增量和周期回扫各有用途 | WP12 · T04-14–15 |
| B8 | 保留范围阻断，明确可继续的核查、止损、读取与人工裁定 | WP06, WP08 · A1-31–33 |
| B10 | 保留真实待整理状态，停维护不阻止独立发送 | WP06, WP12 · T03-07, T04 |
| B12b | [World](../../architecture/modules/world.zh-CN.md) 沿现有凭据引用局部降级，后端待部署选择 | WP11, WP15 · T11-08, T09-15 |
| R1 | [Task](../../architecture/modules/task.zh-CN.md) 按成果预占，编辑逐步验权，外发单独防重 | WP08–WP09 · A2-32–37, T07-09, T09-14 |
| R2 | 仅 Master 明确 call.renew 续办已证未发过期步骤 | WP05–WP06 · T02-16–18 |
| R3 | 独立输入分轮，拒绝只处理原轮 | WP06 · A3-22, FX-04 |
| R4 | Rust 持久格式兼容与激活，首个真实升级再验中断 | WP04 · T01-10–11 |
| R5 | 保留 Fulfilled 历史，以有来源核查项承接争议 | WP12 · T11-11 |

## 核验与剩余范围

对照旧主线 6b12f725、送测 0fd78858 的 main-loop.ts、turn-context.ts、#123 稳定性测试和旧 Stage E 报告。核对写入前像、未知效果与恢复边界。旧代码提供具体先例，新增反例仍属规格推演。按 [WP01](../../audit/performance.zh-CN.md) 分母复算 89.36%、5.76%、51.84% 和约 127×，见[解释](../../architecture/contracts/measurement.zh-CN.md)。

持久化检查聚焦无法推断的选择。Store 独占格式激活决定，Context 保存闭合次序，Call 保存续办决定与前驱，Main 保存受理全集，Work 记实际接受和争议责任。按各章的版本、事件及回执恢复。窗口试装、已读提示和 WAL 诊断不创建新的业务权威。

计划经 Claude Code 参考与 agy 独立及综合复核通过。采纳 B8 分工、R4 失败恢复、统计口径和双语用词建议。四包整合时纠正流程图里重复接受的中间稿，补齐工作记录链接。检查双语行、字段、图、链接、JSON、编号连续性、旧版映射、git diff --check。44 对架构，22 模块，36 张 Mermaid，244 → 284 个候选用例族。准确候选与末轮复核见 PR。

原 Issue #4 保持关闭。#5 按[验收索引](../../architecture/acceptance/index.zh-CN.md)拆到独立条件、实际入口、保护和恢复。产品、真实协议前缀、在线效果、同盘故障、格式迁移与部署均 NOT_TESTED。未启动实验。

初轮 ba05459 相对 8addee0，Claude Code 与 agy 分别核对两种语言的补充差异，agy 综合结论 CHANGES_REQUIRED。新增布局时漏掉 ModelLimits.valid_until，旧能力快照可能越期。已恢复，T02-01 补装配与提交时效边界，T02-13 补轮内工具组。明确 Main 定位、任务材料位置、单次调用与累计额度，统一初态和 PR 引用。对照 v6 三份字段表，另两处替换为 Residency.owner 区分会话与执行、Work.registered_at 与接受回执分离登记和承诺。

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[w]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
[pr]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/10
