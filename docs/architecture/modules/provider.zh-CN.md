# Provider 与 Call · 一次请求的寿命

[架构](../README.md) · [English](provider.en.md) · [D06、D13](../decisions/architecture-decisions.zh-CN.md)

Call 是 Core 的逻辑调用所有者。Provider Adapter 只做协议映射，不能决定授权、执行业务工具、重试或替换请求。包括维护在内的原生调用均走此入口。外部 Agent 内部请求只记可观察数据。

```rust
trait Provider {
    fn limits(&self, model: ModelRef) -> Result<ModelLimits, Unsupported>;
    fn encode(&self, plan: RequestPlan) -> Result<WireRequest, EncodeError>;
    fn inspect(&self, body: &WireRequest) -> Result<VisibleInput, EncodeError>;
    fn send(&self, permit: SendPermit, body: WireRequest) -> FrameStream;
    fn lookup(&self, attempt: AttemptRef) -> LookupResult;
}
enum Call { Prepared(RequestRef), Sending(AttemptId), Saved(ResponseId),
            Uncertain(AttemptId), Closed(Disposition) }
```

## 发送边界

1. 按角色、所有者 ID、步骤和代次找唯一槽。检查更早未决调用与已有响应。模型能力快照包含原生窗口、独立输入和输出上限、推理是否共用输出、计量单位、工具及系统角色支持、端侧截断、状态查询和取消能力。没有声明的能力不使用。
2. [Context](context.zh-CN.md) 提供交互状态和规则，[维护](maintenance.zh-CN.md) 提供冻结分段及其覆盖声明。encode 生成完整请求体，inspect 从该体重读指令、受信动态块、工具名与 schema、角色、范围和工具配对关系，核对原计划。不得把 context_status 放在模型不可见的 metadata。维护不继承 Main 的窗口或工具。
3. 完整载荷按 Context 公式计量并记录估算方法、预留、长度和摘要。固定请求体连同非秘密协议依据先保存。动态认证头和密钥不进日志。发送时用同一请求体，不得再次套模板或临时新增工具。同槽异载荷冲突。
4. 发送意图提交前复核当前授权、撤回、版本、预算与工具可用性。提交后签发只能移动消费一次的 SendPermit，绑定尝试、目标和载荷摘要。禁止重启后重新构造许可、SDK 隐藏重试或重定向到未绑定的目标。

**响应边界。** 原始帧及其可能包含的隐藏推理只作受限协议证据，与普通原件读权分离。仅获权协议处理可读取，不能通过预览、Log 工具、导出、答复或运行日志回显原始帧或隐藏推理。适配器按协议分离可见输出、工具调用和内部内容。无法可靠分离的部分不外显。正常运行日志只记脱敏状态和计量，[fixture](../contracts/fixture.zh-CN.md) 可按范围投影获权模型输出，标明是否完整，区分工具意图和实际发布答复。

## 迁移与恢复

| 边 | 必需证据与后续行为 |
|---|---|
| 新槽 → Prepared | 已验完整体、指令与策略修订、预算证明、请求检查点或维护段引用同笔提交。未明提交先查回执 |
| Prepared → Closed | 仅在确证未发或未受理时，因到期、尝试已耗尽或计划失效而关闭。新发送必须满足 now < deadline。超时不能证明已发尝试未受理 |
| Prepared → Sending | 核对时限和次数，记录唯一 attempt_id、累计次数、剩余额度、时间与请求 ID（若有），提交前不得发 |
| Sending → Saved | 完整成功响应、停止原因与请求关联先持久提交。Saved 为终态，复用已存成功，工具需另验完整性 |
| Sending → Prepared / Closed | 仅确证未受理的瞬时失败可按冻结次数、退避与期限回 Prepared。认证失败、明确拒绝、单次调用重试耗尽等记原因终止该调用。容量拒绝须重新计量，不原样重试 |
| Sending → Uncertain | 断流、缺终帧、发送后崩溃、取消缺确认、重启发现 Sending 且结论不清。只查相同尝试或等待可核实证据，缺查询能力显示人工处置 |
| Uncertain → Saved / Prepared / Closed | 匹配完整响应可保存，确证未受理才适用上行重试条件。Master 显式放弃可关槽，保留未知费用与结果，迟到响应只附证。另发需独立授权，不解除关联 Action 的未知 |

流式文本只作预览。完整传输与可用业务输出分开。可识别的终止原因区分正常结束、工具调用、长度限制、拒绝、取消、错误和未知。保留原生值。截断片段永不执行，完整但格式错的响应按[原生循环](agent-runtime.zh-CN.md) 有界修复。确认取消可结束等待但不证明未收费。

## 用量与验收

通道按字段声明增量、累计快照或终帧。增量按帧身份去重累加，累计以更新版本替换，明确末帧优先按协议解释。不能证明帧身份或合并规则时标记冲突。若缓存读依次为缺失、0，结果为已知 0。若两个互斥终值为 0 和 512，保留冲突和原帧。迟到统计单独更新证据修订，不能重发或改业务结论。详见[计量](../contracts/measurement.zh-CN.md)。

验收分别在意图提交前、提交后未取回响应、响应保存后工具前断电。观察零发送、先核查、复用原响应三种分支。另将受信状态移入隐藏字段或删去工具定义，须在发送许可签发前失败，并允许更换受支持的适配器后继续。

**两层上限。** 单个逻辑调用的重试次数或期限耗尽才按相应失败边关闭。轮次、内置执行或维护的发送额度用尽仅阻止新 Sending，保留未发槽和已存响应，交[角色所有者](agent-runtime.zh-CN.md)或[维护](maintenance.zh-CN.md)保存等待。Call 只记录所用授权及余额快照，不能自行补充额度。按 [Settings](settings.zh-CN.md) 在首次 Prepared 固定绝对截止。重试、恢复及同一步骤的后继代次沿用已有尝试和剩余时间上限。Sending 超时缺证进入 Uncertain，核查和接收原尝试的迟到证明不受新发送期限阻断。

**停放与重拟。** 停放保留 Prepared 且禁止取得发送许可。原轮恢复若检查点、配置、授权、预算和工具仍匹配，可按原槽推进。变化则不发送旧载荷。重拟或结束时检查全部前驱。Sending 和 Uncertain 先核查，Saved 只能沿原版本解释，不创建同一步骤的替代请求。Closed 只有在原处置允许时才能按[重拟](main.zh-CN.md)继续。关闭旧 Prepared 和发布后继绑定必须原子完成，发送和重拟竞争只允许一方成功。
