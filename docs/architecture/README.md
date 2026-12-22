# Secretary · Rust Core 架构

[English](README.en.md) · [架构决策](decisions/architecture-decisions.zh-CN.md) · [总体设计](system/overview.zh-CN.md) · [验收断言](contracts/invariants.zh-CN.md) · [工作记录](../fix/2026-12-21-issue4-supplement/record.zh-CN.md)

**WP02 v7 · 设计规格。** Secretary 在一个持续存在的主会话里接收要求、记住承诺、安排工作、核验结果并向 Master 汇报。窗口可以缩小，执行器可以离线，但仍应能回答三件事。原要求是什么？已经完成了什么？下一步凭什么继续？

[任务 #4][issue] 的正式基线以合入 main 的修订为准。引用时附提交 SHA、文档路径和决定或断言编号。本文定义目标行为，[WP03][wp3] 承接实现和测试。每个文件有对应语言入口。类型片段用于表达接口约束，未实现的模块不得报告已可用。

## v7 复审入口

- [WP06 首试](acceptance/trial.zh-CN.md)先核稳定前缀与当前受信状态，再看缓存与延迟。[Work](modules/conscious-work.zh-CN.md) 只经工具首次接受承诺。[同一成果的多次编辑](modules/task.zh-CN.md)与一次性外发分开验收。
- [运行日志与 fixture](contracts/fixture.zh-CN.md)规定输出、答复归属和完整性。[分卷](system/persistence.zh-CN.md)每卷上限 16 MiB，原卷由 Master 管理。[观测验收](acceptance/fixture.zh-CN.md)验证追踪是否干扰业务或漏掉证据。
- 旧委托现在能否发、能发几次，见[最终放行](modules/action.zh-CN.md)与[履约次数](modules/task.zh-CN.md)。超窗由谁继续、执行未结束怎样转达，见 [Main](modules/main.zh-CN.md) 与 [Execution](modules/execution.zh-CN.md)。
- 首批字段与接口按[存储及 Log](contracts/fields-store.zh-CN.md)、[模型与工具](contracts/fields-runtime.zh-CN.md)、[主会话与工作](contracts/fields-main.zh-CN.md)阅读。下文原有类型片段只示意状态，完整字段以这三章为准。
- [WP03 用例索引](acceptance/index.zh-CN.md)给出 WP04–15 的交付顺序、技术依赖、测试分工、条件清单和系统路径。[第一次试用](acceptance/trial.zh-CN.md)提前到 WP06，WP07 完成 M1。验收设计定版，产品全部 NOT_TESTED。

## 建议阅读路径

1. 评审架构，先看 [18 项决策](decisions/architecture-decisions.zh-CN.md) 的证据和代价，再读[跨模块时序](system/overview.zh-CN.md)、[进程与依赖](system/dependencies.zh-CN.md)、[所有权与事务](system/persistence.zh-CN.md)和[恢复顺序](system/recovery.zh-CN.md)。
2. 评审模型行为，从 [Main 的 14 个工具](modules/main.zh-CN.md)进入[原生循环](modules/agent-runtime.zh-CN.md)，沿 [Context 的请求 100–102](modules/context.zh-CN.md) 检查强裁后模型实际看到了什么，最后看 [Provider](modules/provider.zh-CN.md) 怎样核对实发体。
3. 评审任务，从[要求与验收](modules/task.zh-CN.md)出发，经[计划](modules/scheduler.zh-CN.md)、[执行](modules/execution.zh-CN.md)、[操作](modules/action.zh-CN.md)追到效果凭据，再检查[履约](modules/consciousness.zh-CN.md)和[汇报](modules/notification.zh-CN.md)。
4. 追踪长期工作，先看[自主记忆](modules/consciousness.zh-CN.md)，再看[三个月后恢复](modules/alignment.zh-CN.md)与[空闲重置](modules/soft-reset.zh-CN.md)。在[陈院士的微信案例](modules/world.zh-CN.md)中核对实体、设备和可执行权限。

## 22 份模块规格

| 责任区 | 规范入口 | 需要核对的关键边界 |
|---|---|---|
| 主会话与推理 | [Main](modules/main.zh-CN.md) · [AgentRuntime](modules/agent-runtime.zh-CN.md) · [Provider](modules/provider.zh-CN.md) | 谁认领输入、谁驱动循环、谁保存模型响应 |
| 历史与窗口 | [Log](modules/log.zh-CN.md) · [Context](modules/context.zh-CN.md) | 可按权限取回的原件与当次实际可见内容 |
| 工作记忆 | [Consciousness](modules/consciousness.zh-CN.md) · [工作](modules/conscious-work.zh-CN.md) · [摘要](modules/conscious-summary.zh-CN.md) · [原文](modules/conscious-excerpt.zh-CN.md) | 义务、活跃度和原件可见性 |
| 记忆维护 | [Maintenance](modules/maintenance.zh-CN.md) · [双向对齐](modules/alignment.zh-CN.md) · [软重置](modules/soft-reset.zh-CN.md) | 分段纠错、长期恢复与窗口切换 |
| 实体与查找 | [World](modules/world.zh-CN.md) · [Index](modules/index.zh-CN.md) | 已接受的实体关系、登记能力和检索候选 |
| 委托与调度 | [Task](modules/task.zh-CN.md) · [Scheduler](modules/scheduler.zh-CN.md) · [Execution](modules/execution.zh-CN.md) · [Executor](modules/executor.zh-CN.md) | 目标、触发、一次执行与实际能力 |
| 操作与资源 | [Action / Approval](modules/action.zh-CN.md) · [Scope](modules/scope.zh-CN.md) | 授权、核查和冲突资源释放 |
| 配置与汇报 | [Settings](modules/settings.zh-CN.md) · [Notification](modules/notification.zh-CN.md) | 版本切换、在途工作及实际送达 |

## 公共合同与待证问题

[客户端与管理入口](contracts/client-api.zh-CN.md) · [健康与诊断](contracts/diagnostics.zh-CN.md) · [观测与测量](contracts/measurement.zh-CN.md) · [N01–N24](contracts/invariants.zh-CN.md)

以下由 WP03 安排后续证据，不改变首批权威和恢复边界。后到批次按版本单列，只有推翻保证的证据才触发对应决定回审。

- Provider 与 Executor 实现者用真实请求、停止、权限、续接和失联实验选择首个服务及外部执行器。
- Runtime 与 Context 负责人用小窗口、长积压和等待分布校准近期保护、队列份额、健康期限及分段参数。
- 记忆与 benchmark 负责人以同版直接读取对照、纠正样例和成本决定检索及摘要优化。存储负责人以冷重开、还原及写放大确定检查点粒度。客户端负责人按使用反馈与权限验证安排附件、外发推送及图形端。

[issue]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[wp3]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5
