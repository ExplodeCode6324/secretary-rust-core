# AgentRuntime · 可恢复的原生模型循环

[架构](../README.md) · [English](agent-runtime.en.md) · [D03、D06、D13](../decisions/architecture-decisions.zh-CN.md)

同一循环服务 [Main](main.zh-CN.md) 和[内置任务](executor.zh-CN.md)。角色注入指令、工具定义、访问范围、日志流、结果验收器和可执行命令。外部执行器只提供它自身的观察。维护作业可以直接使用 [Call](provider.zh-CN.md)，不进入交互工具循环。

## 恢复点与控制流

```rust
enum Owner { Main(TurnId), Task(ExecutionId) }
struct StepRef { owner: Owner, ordinal: u64, generation: u32 }
enum Yield { Next(StepRef), Wait(Dependency), Output(ResponseId), Stop(Reason) }
trait AgentRuntime {
    fn advance(&mut self, step: StepRef, role: &RoleContract) -> Result<Yield, Fault>;
}
```

下图是调度一次 advance 时选择的动作。持久位置仅由 Turn 或 Execution 持有，图中节点由该位置、Call 和 [Action](action.zh-CN.md) 的已提交记录推导。进程重开不从内存节点继续。

```mermaid
flowchart TD
  R[Resolve step] -->|No slot| B[Build Context]
  R -->|Prepared| S[Check and send]
  S -->|Expired with no send| E[Close and wait for Master]
  R -->|ExpiredUnsent| E
  E -->|call.renew validated and successor prepared| R
  R -->|Sending after crash or Uncertain| V[Verify attempt]
  R -->|Saved| P[Interpret saved response]
  B -->|Prepared| S
  S -->|Saved| P
  P -->|Complete calls| T[Resolve each tool receipt]
  T -->|All results settled| G[Commit closure delta and step]
  G -->|Committed| N[Next step]
  G -->|Revision conflict| D[Reload residency and reuse receipts]
  D -->|Revalidated| G
  D -->|Missing proof or retry limit| W
  N --> R
  P -->|Final| F[Validate and publish via owner]
  V -->|Response recovered| P
  B -->|Capacity| W[Wait on dependency]
  V -->|Unknown| W
  T -->|Approval or missing proof| W
  W -->|Changed dependency| R
```

| 入口观察 | 下一步与不变量 |
|---|---|
| 无槽 | 先检查本轮额度、指导修订和取消，再构造角色输入。由 [Context](context.zh-CN.md) 产出带 context_status 的实际请求。检查点与 Prepared 同笔提交 |
| Prepared 或已发 | 交 [Provider](provider.zh-CN.md) 处理。当前代次不得隐藏旧代未决或已保存响应。已关闭的槽只可按其处置证据终止或创建关联替代代次 |
| Saved 文本 | 先检查终止原因和角色结果合同。拒绝或截断不触发工具。Main 校验答复与承诺，任务交 Execution 验收。发布键为所有者和响应 ID，断电后只补未发布项 |
| Saved 工具组 | 校验所有调用的完整性、唯一 ID、冻结 schema 和参数，按原顺序处理。未知工具、权限变化或坏参数给类型化拒绝，禁止回退到猜测的命令。并存正文仅作草稿 |
| 组内断电 | 逐项查原回执，复查可见性，补齐协议。未派发项重验现权，未明项核查。不可拆组发送或绕过等待先执行后项 |
| 组已闭合 | 以 GroupId 与当前驻留修订提交[闭合增量](context.zh-CN.md)，同笔保存有序结果、步骤前移和所有者修订。竞争失败从最新修订重算，原 Call、Saved 和工具回执不变。指导或撤回改变已存调用时保留原件，未做部分明确拒绝后重拟 |

## 工具分派和反馈

1. 以 `(response_id, ordinal, tool_call_id)` 唯一定位调用。Core 绑定主体、来源、规范参数摘要、目标版本和预期证据。传给工具的命令 ID 由该键确定。参数变化视为冲突。无法唯一配对的协议整组拒绝，不伪造 ID 或回复。
2. 按角色工具表与实时授权取交集。两种模式下纯读逐页核权，免逐次批准。查询不写业务进度，宿主另存读页和结果证据，交回或复用前再验权。事务外读取按 [Action](action.zh-CN.md) 登记尝试和结算，Main 仅可经 task_query 使用获权的只读设备探测。strict 对非纯读工具逐次审批，拒绝或失效返回明确结果。
3. 本地变更由领域所有者与回执同笔提交。此循环中的外部业务效果只能由内置任务获派发许可后执行。未明外效不得当作失败返回以诱导重试。保存依赖并交所有者停放，状态查询或取消可走独立控制入口。
4. 对可修复错误返回字段位置、原因、允许范围和纠正方式。每次修复消耗有限步骤，按错误指纹、对象版本和参数摘要识别无进展。相同错误无新依据时让出，不能用新 tool_call_id 重置。错误、超时、容量和等待用户分开展示。

## 模型可见边界和验收

固定指令和动态视图按 [Context](context.zh-CN.md) 分区。模型不能改权限、分配身份或将未决结果标为成功。语义待核时由模型选择 Core 提供的单元 ID，宿主复核原件、分段版本与完整覆盖。Saved 格式错误沿原轮有界纠错，保留未决范围和已成功工具，禁止重发原调用或另起分类循环。

[Main](main.zh-CN.md) 首次承诺只经 conscious_update → Work.accept，按当前策略同笔消费必要批准并写接受回执。待批停放，拒绝、撤销、过期或失配按未接受说明结案。流式草稿不能确认承诺。最终答复只能引用已提交回执，已有承诺不重复审批，未登记文字不自动产生授权。独立输入分轮，拒绝不清除其他轮的责任。

**断点练习。** 同一响应先创建任务，再发本地通知。创建已提交，协议结果未写完时断电。重开先按原键找到任务，禁止新建第二个。若通知此时需要批准，停在第二项。收到匹配决定后完成或返回拒绝，按原顺序交齐两项再产生下一请求。分别检查业务行数、审批、协议消息和实际请求。

## 让出模型槽与补充额度

一次调度允许推进多少次模型发送由角色所有者管理。该额度按已提交的发送尝试计数，独立于 Context 窗口、单次逻辑调用的最大尝试次数和外部服务限流。20 只是 N12 的故障注入值。

```rust
struct Allowance {
    grant_id: GrantId, predecessor: Option<GrantId>, policy_rev: Revision, limit: u64, used: u64,
    progress_at_grant: ProgressRef, issued_at: InstantUtc, expires_at: Option<InstantUtc>,
}
```

- [Main](main.zh-CN.md) 认领轮次或 [Execution](execution.zh-CN.md) 开始内置执行时，按生效配置持久化首份 Allowance。后继授权另存新记录并引用前驱，保留累计次数、尝试及剩余工作。在每次发送前由所属对象消费一份，唯一键为 grant_id 与 attempt_id，和 Call 进入 Sending、事件、回执同笔提交。已存响应的解释、核查和协议补齐不扣发送额度。提交结果不明先查原键。启用自动续办时首批发放即按 [Settings](settings.zh-CN.md) 固定绝对 expires_at，自动后继沿用同一上界。
- 无余额或已过期时，不创建新发送尝试。保存 QuotaYielded、原步骤、工具进度和剩余意图。Main 转 Parked，Execution 转 Waiting，等待 Quota(grant_id)。已有 Prepared 保持未发。重启与新输入不能清零计数，已进入 Sending 的尝试不得因崩溃退款。有期限时仅 now < expires_at 可扣额，恰好到期也让出。
- 仅两条补充路径。Master 经[直接管理接口](../contracts/client-api.zh-CN.md) 带预期修订、前驱授权和新增限额批准。或由应用服务在下一调度机会依据 [Settings](settings.zh-CN.md) 中 Master 的预授权提交有界续办命令，要求剩余批次、总期限有效，且相对该批开始有可验证进展，例如新增已验收条件或已消费必读区间。仅生成新 ID、重复文本或工具重试均不算进展。无进展交 Master，禁止自动续额。
- 所有者按前驱只接受一个后继，提交 QuotaGranted 并仅移除匹配依赖。重复命令返回原回执。其他依赖均已解除、获得槽且当前授权仍有效才从原 StepRef 继续。变更请求内容要重新组装。补充额度不能重开 Closed、绕过 NoProgress 或解除 Uncertain。[维护](maintenance.zh-CN.md) 另按作业授权。

## 跨轮恢复工具组

轮 A 停放时固定其未闭合组、原始调用顺序、逐项执行结果和继续位置。独立轮 B 只装入自己的组与可见的闭合历史，不装入 A 的悬空调用或孤立结果。B 即使使用同名工具、相同 tool_call_id，也不能提供 A 的配对结果。若协议依赖共享远端会话而无法隔离，禁用该续接方式，按各轮已存内容重新编码。无法独立编码时返回 Unsupported，展示兼容配置和[重拟或结束](main.zh-CN.md)入口。

A 恢复时，先按其原检查点和原协议解释 Saved。已有回执直接复用，未决先核查，未做项逐一验权。需要换窗才能继续时，可以先按原协议在本地完成核查和配对，不为此发模型请求或越过其他依赖。尚不可闭合则继续等待。下一次发送前在当前窗口代次核权限、原件与更正，整组连续编码。B 的相关结论只可在组外按来源引用，不能覆盖 A 检查点。对最终编码反查调用、顺序及结果全匹配。缺项、重复、错配或不受支持时不发，保留检查点并展示补证、切换或结束路径。

A 的旧 retained 只供核查。对当前 Residency 复验已提交退出与软重置，再按 GroupId 去重。A 合入时失配只重算本次增量。未闭合组按原身份保留在所属步骤，补齐前不得进入任何待发请求。Context 关闭组时保留原输入序和来源时间，不能把闭合顺序当成指令生效顺序。
