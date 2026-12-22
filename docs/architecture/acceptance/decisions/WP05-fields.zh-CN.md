# WP05 · 每个输入位置怎么测

[English](WP05-fields.en.md) · [排期](WP05.zh-CN.md) · [输入清单](WP05-fields.csv) · [运行合同](../../contracts/fields-runtime.zh-CN.md) · [通用约束](../../contracts/fields-store.zh-CN.md)

v7 英文运行合同第 11–18 行，ModelLimits f001、BudgetEvidence f013（O/R/G/S 分列）、CallSlot f025、Request f029、Call f039、Attempt f051、Response f060、Usage f067 起，共 73 个显式字段。第 36–39 行的九个入口从 f074 至 f089，含 prepare 和 call.renew 共 16 个逻辑参数。877 个输入模板均 NOT_TESTED。类型名按逻辑解释，Basis 指续办依据，不规定序列化或增加接口。entry 是测试入口或状态到达路径，记录不能由调用者任填。

## 同一前态下的对照

- 每个 object / field / context 从同一合法夹具独立开始。按 [A](WP05-A.zh-CN.md) 走到目标边，按 [B](WP05-B.zh-CN.md) 固定预算和权限。只改这一项。主机绑定域、身份、修订和授权，按 [WP04](WP04-fields.zh-CN.md) 另验隐含项。类型系统已排除的输入在最早可达的解码、读取、恢复或编译边界举证，禁止开放业务写口注错。除非测试失配，连带重算派生值。取不到独立对照就列约束与最近合法输入。
- present 与 missing 互作对照，取符合 context 的一侧为基线。initial、普通后继 ordinary、显式续办 renewed 分开。只有后继有前驱，只有续办有决定回执。Sending 和 Uncertain 必须有 current_attempt，其余状态分别查历史和绑定。response 只随 Saved，disposition 只随 Closed。Usage 仅 Known 带值，含零。other 逐个展开剩余状态。可缺版本、远端 ID 和原生停止码时保持未知，不推断未受理。null 在区分空与省略的逻辑层拒绝，协议允许空时先按协议归一并单验。
- baseline 复现合法边。absent 按合同允许缺省。reject 在该边拒绝非法表示或组合。block 阻断相关依赖，先查已有尝试，禁止补发、扩大权限、伪造完整性或丢弃已存成功。对晚到统计只隔离有问题的统计。check 表示只判形状，另按实际语义核准入。数值以实现声明的无损上下界为准，负余额留证不发，显式空列表不等于未知。每个 each_arm 按冻结版本逐臂展开，unresolved 要区分非法内部值与外部可映射的未知值，均不授予新许可。compare_time 在阈值前一刻、相等和后一刻分别核限制刷新与新发送截止，过期仍可查证。
- 每张测试单附合法对照、首失败位置、真实求值顺序、前后快照、原件引用、尝试和收发计数、[C](WP05-C.zh-CN.md) 证据。检查无违规改变和无关调用进展。恢复合法输入、修复引用并复验现权，提交未知先查原键，证明可续才继续。模板数不计条件数。
