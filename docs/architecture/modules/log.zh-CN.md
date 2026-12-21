# Log · 从历史事件找回原件

[架构](../README.md) · [English](log.en.md) · [决策 D02、D04、D06](../decisions/architecture-decisions.zh-CN.md) · [Context](context.zh-CN.md)

**“执行器说已经发出”** 可以是 TaskLog 中完整、可核验的一条记录。它证明执行器作过该陈述。是否满足交付要求取决于 [Execution](execution.zh-CN.md) 的验收条件和 [Action](action.zh-CN.md) 的渠道证据。把陈述记入长期事实须经 [World](world.zh-CN.md) 单独决定。

## 1 · 一次记录，多种读取方式

Log 独占事件追加、原件目录、来源关系及撤回记录。领域所有者在提交变更时提供事件，Store 负责[字节与事务](../system/persistence.zh-CN.md)。模型没有通用追加、重写或撤回日志的工具。 [运行日志](../contracts/fixture.zh-CN.md) 分卷存放诊断信息，独立于这里的原件和事件。分卷不改变来源、可见性或历史游标。

```rust
enum Stream {
    Main(SessionId),
    Task(TaskId, Option<ExecutionId>),
    System,
}
struct Event {
    domain_id: DomainId, tx_seq: TxSeq, event_seq: EventSeq,
    stream: Stream, recorded_at: UtcInstant, kind: EventKind,
    subject: SubjectRef, correlation_id: CorrelationId,
    causes: Vec<EventSeq>, sources: Vec<SourceId>,
}
struct Source {
    id: SourceId, origin: EventSeq, actor: ActorRef, content: ObjectRef,
    format: Format, dependencies: Vec<SourceSpan>, scope: ScopeRef,
}
```

| 归属 | 可定位的证据 |
|---|---|
| MainLog | 输入、回答、工具往返、委托、进度与报告。后几项引用 Task、Execution 和对应事件，不复制整个执行过程 |
| TaskLog | 任务目标、执行步骤、会话观察、交付物、可取得的进程与效果证据。创建 Execution 之前也可按 task_id 查询 |
| System | 配置切换、可持久化的组件故障与恢复、系统维护事件。访问另行授权 |

- 一个事件只归属一条流。每笔事务只有一个 tx_seq，可含多个域内严格递增的 event_seq。时间过滤用 Core 记录的 UTC 时间，原生时钟只作来源信息。统一时间线按 event_seq 排序，按 correlation_id 分组，以 causes 表示因果。客户端按完整事务[同步](../contracts/client-api.zh-CN.md)，浏览历史的分页边界不表示事务边界。
- 每份原文有永久不复用的 source_id，绑定首次记录的事件、所属域、主体角色、不可变内容摘要和长度。相同字节可以共用存储，来源身份和权限不能互换。区分 Master、计时器、环境、模型推断、工具观察与执行方报告。处理派生内容时保存来源区间与实际作者，转述不能升级权限。
- 历史入口按 [Task](task.zh-CN.md) 和 Execution 权威记录联查。由 Main 的结果链接或历史目录进入 task_id，再取 execution_id、TaskLog、source_id 和原件。外部 Agent 的原生会话 ID 只在对应执行器实例和版本内解释。卸载执行器不破坏上述路径。

## 2 · 追加、撤回与损坏

| Log 入口 | 前提与迁移 | 中断与重新启用 |
|---|---|---|
| `append` | CAS 发布成功、身份有效且引用可验证。新来源从不存在到 Available。事件、领域变更、引用与命令回执一次提交 | 未提交的字节不能被列举。确认丢失按原键查事务。已提交事件不可就地修改 |
| 更正 | 新事件引用被更正的事件和新来源。旧表述按历史时点保留 | 依赖项回到领域所有者核实当前修订。禁止执行旧工具结果来重建事实 |
| `withdraw` | 仅获权管理命令按预期修订将 Available 转为 Withdrawn。同笔提交撤回依据、可见性代次与来源失效事件 | 重复命令返回原回执。Withdrawn 为该身份终态。重新提供须新授权、新来源，不得解除旧撤回 |

缺件或损坏是读取故障，不修改上述来源状态。读取时拒绝链接、长度错误及摘要不符，向获权主体返回 MissingObject 或 CorruptObject 和受限定位符。向 [Supervisor](../contracts/diagnostics.zh-CN.md) 报告，暂停受影响的读取、退出和依赖决策。[恢复](../system/recovery.zh-CN.md) 须按同一身份、摘要和长度修复，验证权限后实际读页才解除。不得用摘要、搜索副本或相似字节补写。

## 3 · 模型实际能走通的路径

[Main](main.zh-CN.md) 和[原生执行器](executor.zh-CN.md) 在自己的授权范围内使用前两个工具。Task 只能读取交付给自己的获权材料及自身范围日志。Main 的私有来源引用不会自动授予 Task 读权。直读使用 SQLite 关系索引与 CAS，无需语义维护或搜索服务。模型不能传入本地路径、裸摘要或自选调用者身份。

| 模型工具 → 接口 | 输入 | 成功输出 |
|---|---|---|
| `log_list` → `log.list` | 按 stream、session_id、task_id、execution_id、UTC 半开时间段、after_seq 组合过滤，或单独传入 manifest。两种模式均可指定 cursor、limit | 已授权成员总数、事件和来源 ID、角色、关联、长度、可读区间、next、done。清单另列组、缺页区间、待整理区间、不可用标记和退出原因（含既往强裁），按权限过滤 |
| `log_read` → `log.read` | source_id、offset、max_bytes、可选 cursor。限制每页大小 | 来源和内容修订、摘要、总字节数、实际半开区间、原文、next、done。按格式返回文本或允许的原件分片 |
| `log_recall` → [Index](index.zh-CN.md) | Main 可选。query、可选 filters、cursor 和 limit | 候选来源、匹配范围、水位和覆盖缺口。回源验权，取证仍调用 log_read。不可用时改按流或清单直读 |

**清单模式。** [Context](context.zh-CN.md) 构建清单，应用层核对所属域、角色、会话或执行、驻留修订，再把不可变成员选择传给 Log。Log 按清单内稳定序号枚举并复核来源。工具往返导致驻留修订前进时，原清单仍按其绑定版本只读续页。清单 ID 既不授予权限也不允许通过旧快照绕过撤回。调用方可按当前有效清单重新定位原区间。清单成员与待整理状态反映构建时点。回源仍查现权，失权或撤回后仅展示允许的缺口，禁止泄露受限身份、数量或内容。读回本身不消除待整理状态。

**分页与权限。** 首次列举固定已提交上界。防篡改游标绑定域、恢复代、takeover_id、主体、角色、权限和可见性代次、筛选条件、上界、最后扫描键。正文续读另绑定 source_id、内容版本和下一字节。事件页按 event_seq 严格向前，清单按序号向前。禁止将偏移误作成员编号。空页仅当 next 前进时可继续，done 才是结束。跨页新增成员留给下一快照。只统计获准范围，受限成员仅在允许时显示缺口。

每页都按当前权限、撤回和来源依赖链检查，再向外发布。访问已失效则 Denied，游标范围变化、分叉或过期则 ResyncRequired。旧缓存、已存工具结果、派生文本、历史导出和待发请求均须重新验权。不知道依赖是否可用时不得返回正文。已发请求不能追溯撤回，保留受限证据，新的派发重新组装。

**逐页推进示例。** 清单 m128 指向 s7 的 [0,600) 字节。按当前预算申请 256 字节，若 UTF-8 字符跨界就只返回 [0,254)。下一页从 254 开始，不能从 256 开始。首字符都放不下则返回 Capacity 与最小可行字节数。若要求继续而位置重复且未取得新范围，返回 NoProgress。显式重读仍按原范围验权返回。按照 [Runtime](agent-runtime.zh-CN.md) 的限额缩页、纠错或停放。default 和 strict 的纯读均逐页核权免批。

查询本身不写业务状态、不刷新活动或触发维护。Runtime 另以工具调用身份保存返回页、配对结果与续读断点。重启时从已保存结果恢复，检查哪一页实际进入请求。读取前、已返回未入请求、已入请求、已被回答引用要分别可查。禁止以重跑历史命令来取得输出。

## 4 · 验收

- 卸载执行器、关闭语义模块并冷重启。从 Main 委托事件定位 TaskLog，列举 21 个来源，在第 20 个成员后插入新事件。原快照必须取得原 21 个且无重复，换快照后才见新增项。取回 s7 的所有字节并核对摘要和实际请求。
- 在两页之间撤回 s7，复用旧游标、工具结果和授权缓存均不得读回受限内容。以独立有效来源继续，检查不相干的读取和对话仍能完成。另测缺件修复后按原身份继续。详见[验收合同](../contracts/invariants.zh-CN.md)。
