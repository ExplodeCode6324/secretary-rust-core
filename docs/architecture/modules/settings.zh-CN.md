# Settings · 配置、指令与授权版本

[架构](../README.md) · [English](settings.en.md) · [D14](../decisions/architecture-decisions.zh-CN.md)

Settings 接收 Master 的不可变候选（配置、指令、工具模式、授权策略及兼容版本，密钥仅存引用）。Staged 只可验证或撤销。校验失败记 Rejected，原版继续。通过后在事务中比较原生效修订、核对本地支持及必需配置，切换指针并发布版本事件，旧版成为只读历史。竞争失败重新基于最新修订提交。崩溃按生效指针和申请回执判断，未决候选不自行生效。运行后回退是以已知良好内容创建新版本并重新校验，禁止自动降权或回滚授权。

新轮认领固定生效版本，执行及维护分段记录各自绑定。普通调参不触发同步重建。旧轮按原协议找已存响应与结果。每次新派发在持久意图提交点重新核对当前授权、范围、来源和能力，该点是权限切换的排序边界，后续撤销阻止未来派发，对已放行尝试另行取消和核查。未放行的旧计划不兼容时隔离该项，展示所缺版本。补齐兼容读取器或明确终止旧计划并按新版本重拟，保留旧尝试，未决外效仍须核查。

## 三个容易混淆的版本

```rust
struct Binding { settings: Revision, instructions: Revision, schema: Digest }
struct Gate { grant_rev: Revision, scope_rev: Revision, visibility: Epoch }
enum Application { Staged(Candidate), Rejected(Reason), Withdrawn, Activated(Binding) }
```

Binding 固定“本轮以什么解释”。Gate 回答“现在是否还有权进行”。第三种是已编码的请求体版本，由 [Call](provider.zh-CN.md) 保管。前两者相同也不能假设实发内容相同。每次生效产生 SettingsActivated 事件及变更类别，TUI 通过 active、history 和 application 查询实际版本、指令摘要和排除原因，绝不回显密钥。

| 切换点 | 所有者的动作和恢复依据 |
|---|---|
| stage / validate | Master 提交 expected_rev、非秘密设置与指令。Staged 可撤销为 Withdrawn。校验器在写事务外检查引用存在、版本可读、窗口关系和必需能力。失败存 Rejected，不切指针 |
| activate | 复核候选摘要、前驱与权限后，同笔写 Activated、事件和当前指针。只允许一个生效版本。竞争失败以 Conflict 拒绝过时申请，不自动合并。终态不再改写 |
| 未发送 / 已发送 | 旧轮的普通参数继续固定。若新授权收紧或必需能力失效，废止不可用的未发许可，拒绝原计划或重拟。已发送按原版本核查，成功响应与工具意图仍可定位 |
| 已批准 / 待派发 | [Approval](action.zh-CN.md) 查展示摘要、策略、目标及当前授权。变更为 strict 后，未覆盖的内置操作取得新批准。切回 default 不复用旧批准，不跳过隔离或撤回 |
| 维护或适配器失效 | 新 [Context](context.zh-CN.md) 不等待旧维护。不可解码的段或会话仅允许核查和导出可读部分，补齐兼容支持后验证指纹再接续。已启用但失效不能冒充 Disabled |

**验收。** 版本 A 有已存模型回复和待执行工具，切至 B 并撤权时断电。重启应读唯一生效指针。若 B 已提交，复用 A 回复但拒绝该工具，下一轮用 B。再试一个无效申请，验证 B 未改变，独立输入和原操作核查都能继续。

## 发送额度预授权

Master 可按 Main 或内置执行设置 `send_allowance`，指定首批上限及可选的 `auto_renew`。后者缺省关闭，启用须指定每批增量、最大续办批数和总期限。首份授权的 predecessor 为空。应用服务在扫描等待项时按所有者与前驱键提交[续办命令](agent-runtime.zh-CN.md)，不创建 Scheduler 计划。所有者核对进展、已用批次及原绑定与当前授权的交集，撤权立即阻止新续办，放宽设置不扩大旧轮授权。维护不适用。

## 记忆策略的生效范围

按版本管理分段容量、衰减阈值、对齐周期、恢复提前量、空闲阈值及开关。启用[软重置](soft-reset.zh-CN.md)须具备相应维护与核查能力。修改时保留原活动时间及同代成功记录，作废不兼容的未发布候选。缩短阈值不能消除受保护工作、补发历史业务操作或刷新真实使用时间。停用整理仍可直接查 Work 与 Log。

**原轮显式换窗。** 只有 [Main 的 turn.replan](main.zh-CN.md) 可为容量或协议受阻的停放轮绑定新计划代次。新代只解释后续步骤。既有调用、工具结果和审批不重新归属。生效指针竞争失败须重读，不能因换窗取得新授权、清空额度消耗或重新建立输入。
