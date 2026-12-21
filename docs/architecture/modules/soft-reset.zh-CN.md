# 软重置 · 在同一主会话重新开始工作

[架构](../README.md) · [决策 D17](../decisions/architecture-decisions.zh-CN.md) · [Context](context.zh-CN.md) · [English](soft-reset.en.md)

即便窗口很空，长期重复带入已经过时的推理过程也可能干扰接续。软重置在一次连续空闲内，争取移出 Main 所有已闭合的历史组，包括平时保留的近期尾部。会话身份、停放轮次、任务、Log、保护中的责任与核查记录均延续。效果由 WP03 比较验证。

## 什么时间可以开始

[Main](main.zh-CN.md) 以最近一次真实前台输入受理或相关前台轮次让出活动槽的较晚时间开始计时。任一新前台活动推进持久活动代。后台维护、自动召回、时钟扫描、仅在后台执行的 Task 不刷新。计时使用可核实的经过时间，重启可沿用可信时间依据，时钟跳变无法解释则保守重新计时，保持代次。

[设置](settings.zh-CN.md) 可停用或指定阈值，建议初值 4 小时。应用服务在到期或启动时检查。无前台活动历史、没有可退出组、已成功处理该代、离线还原未接管时不发起。没有 Active、没有等待认领的输入或应优先接续的轮次才试做。Parked 的未决工具组与后续输入归属独立保存，若无法隔离则推迟。

## 状态与提交点

```mermaid
stateDiagram-v2
    [*] --> Waiting
    Waiting --> Preparing: idle threshold
    Preparing --> Maintaining: freeze eligible groups
    Maintaining --> Aligning: segments ready
    Aligning --> Verifying: scoped evidence
    Verifying --> Published: atomic switch
    Preparing --> Deferred: cannot isolate
    Maintaining --> Deferred: interrupted or failed
    Aligning --> Deferred: gap or foreground
    Verifying --> Deferred: stale or unsafe
    Deferred --> Preparing: repaired and still idle
    Deferred --> Superseded: activity changed
    Waiting --> Superseded: activity changed
    Published --> [*]
    Superseded --> [*]
```

[Context](context.zh-CN.md) 是一次重置的唯一写入者。按会话与活动代去重。Waiting 由时间与成功回执推导。Published 和 Superseded 是该代终态。新代重新计时。各阶段仅持久保存可复核的进度与依赖，执行中的一个长操作不能持有前台锁。

| 进入阶段 | 下一步需要的证据与禁止操作 |
|---|---|
| Preparing | 冻结活动代、驻留版本、可见来源上界、配置与候选整组。逐组验证已处理、原件可定位、实际有权直读。保护有效输入、必需指令和活跃工具协议。任一目标未满足则推迟，不能以部分清理报成功 |
| Maintaining | [维护](maintenance.zh-CN.md) 按退出范围复用有效成果，补齐必需摘要和待决线索，选少量仍相关的[摘录](conscious-excerpt.zh-CN.md)。不要求全部历史重新摘要 |
| Aligning | [双向对齐](alignment.zh-CN.md) 对照范围内原文与相关事项，检查遗漏、补充、更正及撤回。留存实际审阅范围和接续必需的处置依据。仅提出修复、必需来源缺失、关键冲突未解决均不足以通过 |
| Verifying | 逐项验证下表接续内容和读回能力，按当前模型试装最小下一轮。检查必需依赖可用、无未交接缺口。超窗或版本不符则推迟。此步既不调用模型也不授予发送许可 |
| Published | 在[同一事务](../system/persistence.zh-CN.md)内复核空闲条件、活动代、相关版本、授权和健康，交换窗口代、退出映射与接续引用，追加事件和唯一成功回执。原版本仅供核查。随后按真实新输入重新计量 |
| Deferred | 保存原因与可恢复步骤。修复、额度授权或有界退避到期后重验，范围改变重新冻结。无进展停止原样重试。输入优先，旧代失效时结束为 Superseded |

## 重置完成后带什么

| 内容 | 处理 |
|---|---|
| 基本信息 | 按当前授权重新生成系统指令、工具、时间和来源。提示本代经历空闲整理，精确历史须核原件 |
| 接续工作 | 从 [Work](conscious-work.zh-CN.md) 取当前目标、剩余条件、等待对象和操作核查入口。保留受权未展示数与分页。活跃组和检查点仍属于原轮 |
| 近期记忆 | 只带必要的主题摘要和少量有明确接续依据的原话。普通旧对话、已闭合工具往返和 Task 细节按引用回读。禁止把原历史拼成一篇长摘要全部回灌 |

**与裁剪的关系。** 软重置单独记原因与代次，不能用于解决本轮超窗。它允许移出近期尾部，故发布前至少满足[强裁的健康条件](context.zh-CN.md)，另需维护和对齐能力可用。失败维持原窗口，禁止自动转强裁。正常安全退出始终可独立推进。

**与强裁整理的关系。** 交换窗口本身不计强裁，也不清空待整理范围。重置期间 [Summarize](maintenance.zh-CN.md) 已核结的区间即使重置随后延期也保持回执。重用旧摘要不能解除后来新增的强裁。非本轮接续所需的待整理段留待后续处理，下一次装配按最新修订提示。停用维护时不启动重置，已准备的候选延期复验。

**竞态推演。** 09:00 前台结束，13:00 到期。13:01 对齐时输入先提交，旧候选转 Deferred 再失效，Main 用现行窗口立即处理。后台只复用仍有效的分段，迟到响应按原 Call 保存，不能发布旧候选。反过来若交换先提交，下一轮从新代开始。任一阶段断电，重启先查同代成功回执，已成功不重复，未成功按冻结版本重验。断电不能将同一轮重置重复计作两次退出。

**反馈边界。** 仅真实 Master 交互及处理该输入的前台轮次刷新计时。Feedback、Timer、环境输入及仅处理这些输入的轮次即使写入通知也不改变人工活动代。真实用户答复会刷新。普通进度不入 Main 队列。到期时已有待认领反馈则先处理，完成后按原空闲起点立刻重验。影响接续的待审问题、冲突或未核更正若无法安全保留，则推迟，处置后再验。
