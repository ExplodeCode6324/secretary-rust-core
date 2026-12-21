# Scope · 访问边界、资源占用与隔离

[架构](../README.md) · [English](scope.en.md) · [D12](../decisions/architecture-decisions.zh-CN.md)

只有 Scope 可以授予范围并写入资源占用。授权解决某项操作能否访问目标，占用解决此刻能否安全并行。即使同一主体持有两份合法授权，也可能需要排队。

```rust
struct ScopeRef { id: ScopeId, rev: Revision, root: Option<RootIdentity> }
enum ResourceKey { Root(RootIdentity), Object(ObjectIdentity), Destination(Channel, TargetId) }
enum Hold { Active(Owners), Fenced(RiskSet), Released(ProofSet) }
enum Owner { Run(ExecutionId), Operation(ActionId) }
```

## 权限版本与实际执行

- 只有 Master 可以在[管理入口](../contracts/client-api.zh-CN.md) 按展示摘要及 expected_rev 导入或扩大范围。import / revise 校验根身份、读写权限、允许的程序与外发目标，原子写 ScopeChanged 和回执。撤销保留旧修订并禁止依赖该授权的新派发。模型只能通过 [task_query](task.zh-CN.md) 查询获权范围。
- [Execution](execution.zh-CN.md) 固定根引用，派发只能使用冻结范围与当前许可的交集。旧根仍占用时继续检查冲突，禁止自动迁到新根。无法确认原根身份或交集为空时中止相关访问，显式重建任务后再用新根。
- 工作区限定在持有的根句柄下。对读取、写入和交付物均拒绝绝对路径、越界、链接别名和检查后置换。新建按父目录身份与规范名称占用，已有对象还核实体身份，处理嵌套根、大小写与别名。不能保证安全寻址或版本前提则拒绝。
- 子进程必须具备操作系统级隔离，限制工作根和获准输入，隔开 HOME、临时目录、Core 数据、兄弟工作区、凭据与内部服务。网络只允许相应能力获准的目的地。远端只接收获准材料。[执行器](executor.zh-CN.md) 无法证明所需能力时返回 Unsupported。default 和 strict 共用该底线。
- 纯读免批不扩大访问范围。逐页核对原绑定与现权的交集、资源身份、内容版本及可见性。读取中途换根、撤权或会话变更，丢弃失效内容，不能自动跟随新目标。[只读观察](action.zh-CN.md) 不能新增、解除或绕过冲突占用。无法证明隔离或取得一致版本时拒绝该读取。

## 占用迁移

| 命令 | 证据与原子变化 |
|---|---|
| acquire · ∅ → Active | 在[派发](action.zh-CN.md)事务内验证资源全集，按规范键一次取得全部或全部等待。写 HoldAcquired。重入仅复用同一持有者的同一操作 |
| quarantine · Active → Fenced | 停止跟进时同笔转存仍有风险的主体和目标，写 HoldFenced。还原时若存疑，先为可疑范围建立隔离再允许其他范围恢复 |
| release · Active 或 Fenced → Released | 仅凭原 Action 的效果及进程风险解除依据，逐持有者移除。最后一项解除后写 HoldReleased。根还要求关联执行已结束或同笔结束。Released 只读，后来取得为新记录 |

同一执行共享根，目标仍逐项排他检查。其他执行不能同时占用相同或相交的根。目标冲突按物理身份及业务目标判断，发送按渠道与目的地校验，不因更换请求键或文案而绕过。权威查询、针对原操作的核查和止损控制可在占用中按独立权限执行，不能借此新建业务效果。

等待只持已有占用，新增资源请求不能持部分新锁。按持有者和待取键检查等待环，遇环拒绝本次扩展并返回 Conflict 及可见阻塞引用。请求方必须撤回扩展，选择独立范围或结束已可安全结算的执行。禁止无变化重复抢占。

**恢复断言。** 从持久占用和关联操作重建冲突检查。租期、重启、换根或进程 ID 消失不能解禁。构造相交根、并发覆盖写和双向等待，验证冲突写不派发，独立工作继续。原执行已结束且迟到证明核清后，原范围可再次使用。

**共享设备。** [World](world.zh-CN.md) 中的账户保管关系只参与定位。Scope 独立核验设备、应用、操作者和获准目的地。Computer Use 派发须同时占用交互会话及对应发送目标，按设备上的实际共享桌面判冲突。若两个 Agent 共用同一桌面，即使操作不同联系人也不得争用焦点。更换设备不能绕过原目的地的未决隔离。

## 释放后的业务检查

释放仅允许其他合格操作重新竞争该资源。[Task](task.zh-CN.md) 持久保留每次交付的授权和已用证据。新 Task、新会话、重新授权或外部设备重连后，都要在同一[派发事务](action.zh-CN.md)核对待核更正、业务机会和相交的占用。即使新授权成立，原目的地仍被隔离时也只能核查。原风险解除后，已成功的旧交付仍不重发。
