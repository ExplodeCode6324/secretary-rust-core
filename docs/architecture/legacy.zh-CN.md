# 旧保证如何进入 Rust Core

[架构入口](README.md) · [English](legacy.en.md) · [实现审计](../audit/implementation.zh-CN.md) · [故障与反馈](../audit/README.md)

按旧 [main 规则][M] 和 [冻结规则][F] 的原编号裁定。两版各 26 条，第 12、13 条的范围有变化。main 要求新退出具备完整周期证明，冻结版限定为普通退出，另为超窗裁剪举证。[冻结提示与退出说明][P] 和 [诊断合同][D] 中的压力判定、移出与实际请求分别取证。下表规定 WP03 应继承的验收语义，不宣称 Rust 已通过旧测试。

**保留**指保留语义并重新实现。**重写**指调整行为或责任边界。**废弃**指取消原约束，表内仍指出需要独立保护的事实。A、B、X、P 编号指向 WP01。目标合同分别见[存储](storage.zh-CN.md)、[运行时](runtime.zh-CN.md)、[记忆](memory.zh-CN.md)及[验收](acceptance.zh-CN.md)。

## 逐条裁定

| 原号与主题 | 决定 · 依据 | 所有者、理由与替代验收 |
|---|---|---|
| 01 单写 | 保留 · A01 | 存储按数据域独占写入。第二进程、失权或关闭后的写入均须失败。SQLite 串行事务取代 helper。 |
| 02 持久确认 | 保留 · A01 P04 | 存储在提交后才发布状态。丢回执按原命令重查，避免二次安装。删除自制 journal 的管道 ACK。 |
| 03 不可变原件 | 保留 · A01 | CAS 先发布再引用。拒绝链接替换、截短及等长篡改，可定位受损来源。孤件不能证明领域提交。 |
| 04 成功响应 | 保留 · A02 | Call 完整保存成功响应后才按稳定身份执行工具。断电后复用已存响应，已执行工具查原回执。 |
| 05 模型重试 | 重写 · B01 B02a B02b P03 | Call 跨重启累计尝试。只有可安全重复的暂时失败才有界退避。预算让出、授权拒绝、容量不足和发送结果未知分流，废弃固定三次及全会话阻断。 |
| 06 审批 | 重写 · A03 A05 | Approval 按展示摘要、范围、目标与修订核验。默认放行，显式严格模式内置逐项批准，取消“记住”旁路。变更后旧授权不能派发。 |
| 07 未决效果 | 重写 · A03 B06 | Action 保留目标前后证据和核查入口。核实写入或未生效才能据此推进。部分生效单列，未验证裁定不证明可重试。存活未知仍隔离相关资源。允许 Master 终止跟进，保留未知，禁止据此宣告正常结算。 |
| 08 进程启动 | 重写 · A03 A07 | Action 先记尝试与可用身份，Execution 按尝试绑定后到的原生会话。无可靠未启动证明就先核查。删专用启动帧要求，退出码不能证明目标效果。 |
| 09 执行根 | 保留 · A03 | Execution 冻结 Scope 修订和根。编辑仅影响后续执行，冲突检测仍覆盖占用的旧根，禁止并发冲突写。 |
| 10 隔离 | 保留 · A03 A07 B07 | Scope 与 Executor 在两档下均须落实边界。拒绝越界、链接逃逸及访问其他工作区、Core 私有数据、凭据或受保护服务。声明不明不能当作隔离达标。 |
| 11 命令身份 | 保留 · A01 | 命令入口按主体、动作和规范载荷去重，同键异意图冲突。首次变更同事务。长操作中断查持久进度，不能以新键盲重试。 |
| 12 维护 | 重写 · A04 B05 | 维护按冻结来源保存分段及成功结果。提取失败只补缺段，待审提案不能视为接受。周期进度不再授予退出资格。 |
| 13 退出 | 重写 · A06 B04 | Context 校验来源、当前权限、实际直读与协议整组，记录唯一移出映射。取消周期及索引水位门槛。降级禁强裁，混合路径同样适用。裁剪不补记维护成功。 |
| 14 内部变更 | 重写 · A03 A04 X05 | World 区分人工与有据自动接受。Main 仅凭有效 Master 证据补偿同会话自动接受，Master 可补偿任意无冲突批次，均查版本及后继。Scope 扩权需 Master 明示。领域变更与回执原子提交，禁止外效使用本地提交捷径。 |
| 15 同步 | 保留 · A01 | Log 绑定主体、域、恢复代次与事务位置。完整交付或明确失效重读。还原分叉不能续用旧游标。 |
| 16 定时唤醒 | 保留 · A01 | Schedule 到点与 Main 唯一入队同事务。只可取消待触发项，重复 tick 不重复入队，定时来源无 Master 身份。 |
| 17 通知 | 重写 · A01 B02b | Notification 分开记录渠道接受、逐客户端展示和首次已读。外发若启用走 Action，取消固定四次重发，渠道失联不伪造已读。 |
| 18 迁移表 | 废弃 · A01 A03 | 取消运行时读取旧 JSON 状态对作为准入。各领域以类型化命令检查前态、修订和证据，拒绝非法组合，离线还原也核验关系。 |
| 19 执行指导 | 重写 · A03 A07 B08 | Execution 关联指导和受影响轮次。内置在继续前核对旧响应及新指导，外部分记可证阶段。缺确认保留未知，禁止捏造采用或统一判失败。 |
| 20 事项承诺 | 重写 · A04 B05a | Ledger 从首次接受起独立保存来源、修订和剩余义务。稳定操作去重，任务进展不自动结清。终态重开须更新的 Master 依据。 |
| 21 有界投影 | 保留 · A04 B05b | Consciousness 可省略，Ledger 允许按版本查全。只读不刷新活动。删除固定槽数与字节数，跨页仍须证明完整性。 |
| 22 条件 | 保留 · A03 P04 | Schedule 根据实际观察区分满足、不满足、未知，派发前复查。结果、原因、指纹与证据不变时不改修订或重复通知。 |
| 23 冻结读取 | 保留 · A04 A06 X03 | Log 与 World 固定成员范围，逐页重验权限、撤回与完整性。空页可续，历史引用、缓存和索引不能复活撤回正文。Task 不继承 Main 读权。 |
| 24 补读 | 重写 · A04 X02 | 维护区分补充阅读与必读范围。缺读须标明，发布前重核依据。读过不证明已接受事实、已处理全部来源或已经退出。 |
| 25 对齐修复 | 重写 · A04 B05 | 对齐以已核来源、前序修订及事件界限提议修复，由目标所有者拒绝过时写。删除旧日志帧顺序约束。审阅不覆盖失败记录或改变驻留。 |
| 26 RFC 研究 | 重写 · A03 B06 X04 | 废弃专用提案格式。若提供研究工具，Action 将网络尝试、命中、核验与原件绑定同一执行，跨执行借证无效。失联先核查，不能重发未知操作。 |

## 从旧状态看下一步

[main 目录][CM] 与 [冻结目录][CF] 相同，共 8 类、44 个状态、96 条迁移记录。[旧通用检查][G] 只约束 Input、Execution、Operation 的状态对，不能据此推定每条守卫均已执行。下表左列沿用旧拼写，右列给行为映射。相同等待动作合并，保留类型化原因与依赖对象。此表不提供旧数据导入协议。

| 原对象与状态 | 新归属、迁移依据与简化 |
|---|---|
| Input · ACCEPTED / CLAIMED / HANDLED / WITHDRAWN | Main 受理后可认领或撤回。绑定 Turn 后按原检查点继续，处理证据落盘才结清。已认领后撤回只限制原文并触发复核，已有外效仍须核查。 |
| Execution · CREATED / READY / DISPATCHING / RUNNING | Execution 创建即 Ready。通过复查并登记启动 Action 同笔转 Running。启动是否送达查该 Action，重启只查同次尝试。 |
| Execution · WAIT_PRECONDITION / WAIT_DECISION / WAIT_AUTH / RESULT_UNKNOWN / CANCEL_REQUESTED | Waiting 保存条件、决策、授权或待核依赖。取消是控制请求，需等确认时才进入 Waiting。分别等有效观察、用户决定、有效授权、核查或停机证据。取消与完成竞态查实际结果。 |
| Execution · SUCCEEDED / FAILED / CANCELLED / EXPIRED | Finished 保留结果及原因。另增 Discontinued 供 Master 停止跟进，保留隔离，不映射为旧成功或失败。核验交付、明确失败或取消生效。过期在派发前可按取消处置，派发后须核查取消与效果，继续工作另建关联执行。 |
| Operation · PREPARED / WAIT_AUTH / AUTHORIZED | Action 的 Planned 加审批依据。授权有效仍需派发前复查。未派发可中止并作废授权。纯本地变更可同笔结算。 |
| Operation · DISPATCHED / RESULT_UNKNOWN / SUCCEEDED / FAILED / CANCELLED | InFlight 后按证据结算或进入 Reconciling。已知结果归 Settled，派发前撤销归 Aborted。效果与进程独立取证。删除旧授权恢复及 World 重派兼容边。 |
| Authorization · PENDING / APPROVED / REJECTED / REVOKED / EXPIRED / CONSUMED | Approval 受理后凭匹配决定授予或拒绝。撤销与到期同归 Invalidated 并留原因。派发事务消费一次，失效或已消费均须重新申请。 |
| AttachmentImport · PENDING / READY / FAILED | 可选导入由 Log 来源入口管理。预留后验证 CAS 才可引用，明确失败释放预留，存疑按原 ID 对账。未启用则明确拒绝。 |
| Feedback · QUEUED / DELIVERED / HANDLED / SUPPRESSED | Main 排队后原子关联唯一输入，处理进度读该输入。无效提示记原因抑制，避免维护第二份已处理状态。 |
| MemoryItemState · OPEN / COMPLETED / CANCELLED | Ledger 的 Open 可按证据追加进展。范围结清转 Fulfilled，有权撤销转 Cancelled。重开见第 20 条。 |
| MemoryCommitment · OPEN / COMPLETED / CANCELLED | 同由 Ledger 按第 20 条迁移。承诺保留接受依据与履行条件，不能由看板或任务终态代替。 |

[图片附件][I] 若启用，继续预留容量、校验原件、保护在途输入。沿用 K=0，后续新轮只见元数据，显式复用才重新送图。撤回前核实无在途交付及冲突。诊断保留只读与稳定请求证据，废弃配置升级必等记忆重算、旧 DTO 和副本同步前置（A05）。新增的直接读回、局部恢复、真实能力及完整分页保证见[验收](acceptance.zh-CN.md)。

[M]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/docs/invariants.md
[F]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/invariants.md
[P]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/memory-and-prompts.md
[D]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/api/v1/diagnostics-contract.md
[CM]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/src/state_machine/catalog.json
[CF]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/state_machine/catalog.json
[G]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/src/pi_secretary/src/state-transitions.ts#L22-L46
[I]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/api/v1/attachments.md
