# 本地客户端和同步协议

[架构](../README.md) · [English](client-api.en.md) · [D15](../decisions/architecture-decisions.zh-CN.md)

本地进程提供带身份校验的版本化请求与事件流。第一版通过受限本地套接字传递带长度的 UTF-8 JSON。TUI、自动化和 benchmark 共用应用入口。套接字不可用时启动器仍读取 stderr、退出原因和版本。管理权限由数据域所有者授予，单独给观测者只读权限，不开放公共监听。

| 入口 | 请求与可见结果 |
|---|---|
| 生命周期 | 启动参数指定独立域和配置。status 返回版本、域、恢复代、就绪能力与故障。stop 停新工作并返回未决清单。重启再查 status |
| command / receipt | 协议版本、域、command_id、意图、目标及适用的 expected_rev。返回受理、对象 ID、修订、tx_seq 或明确拒绝。超时凭原键查询。未确认输入仅显示为本地草稿 |
| snapshot / sync | 一致读快照与事务水位。按域、恢复代、主体、授权过滤和水位后续传。按完整事务应用，重复事务忽略。过大事务发失效标记后重取快照。缺口、分叉、权限改变先清受影响缓存再重同步 |
| log.list / log.read / evidence.list | 依[历史分页](../modules/log.zh-CN.md)。证据页固定对象修订及成员集合，带总数、范围、页摘要、完整集合摘要与结束标志。投影缺省、缺页、撤回与未知字段分开，无法验证完整性就不认证。展示上限不影响全量取证 |
| sync / evidence.list · fixture | [回答与日志投影](fixture.zh-CN.md)。投题方读取所属已发布答复，观察者分页读取获权事件、详细日志段和覆盖情况。均不执行控制或已读确认 |

**受限视图。** 下文示例为完整获权连接。受限连接的 tx_seq、水位、事件和引用均以不透明标记交付。总数与摘要仅覆盖获权投影。sync · answers 用 answer_event、answer_rev 和不透明 answer_source_id 固定一份已发布正文。answer_cursor 另绑定下一字节及原视图，每页在协商帧限内沿 UTF-8 边界取回。done 且长度、摘要与页连续性均通过才记完整。大事务失效后可由快照重新定位同一答案。断页或换权先重验，禁止跳页或混版。

**能力分离。** session.speak_as_master 仅授指定会话发言和本人的回执与收答。下表人工命令另需 admin.control 与相应对象权限。observe.readonly 只能读取授予的观测投影，读取模型正文还需 observe.model_output、采集已开启及逐页来源许可。测试身份不得以输入文字、工具请求或角色声明调用管理入口。
| diagnose | 按关联 ID 查模块健康、容量、任务结论、未决操作、原生续接、尝试及首错。只读查询不触发维护、刷新业务活动或泄露密钥 |

保留 Main 连续对话、流式预览、原文分页、设置与指令、逐对象继续/核查和审批。TUI 常驻输入区、历史与非模态故障栏，区分排队、已认领、预览、已发布与未决。任务能力接入时增加委托、目录、证据、等待答复、指导和取消，调度接入时提供唤醒、漏触发处置和通知，语义能力接入时提供来源、纠正与撤回。能力未启用则显示原因。旧全会话 resume 改为按对象续办。图片附件、外部推送、研究专用工具和完整图形客户端留待后续，不承诺旧命令拼写、旧协议或原数据迁移。

**流式边界。** 默认从首片起持续标明“草稿，未发布”，重连不得把预览升级成答复。要求零曝光时，从生成开始按输出上限在服务端缓冲整份候选，只发进度，禁止先输出再按关键词截断。批准页只给批准所需的约定范围与依据。若无法安全判明可展示性，继续隐藏该生成正文，仅由 Core 据 [Work](../modules/conscious-work.zh-CN.md) 回执生成确认或显示未接受处置。普通自由文本不具有接受效力，无法保证识别所有措辞。

只从提交事件恢复正式答复，按接受回执单独显示已接受但尚未答复的承诺。拒绝、撤销、过期和失配清除客户端草稿显示，不能收回已展示的预览。待核诊断按权限列原 input_seq、潜在范围、缺口和 input.review 入口。已结事项关联核查时同时显示原终态、当前争议和处置入口。

## 协议与直接控制

每帧为 4 字节大端无符号长度和对应字节数的 JSON 对象。连接由本机身份和配对凭据绑定主体，禁止相信载荷自称的角色。握手确认协议版本、域、restore_epoch、takeover_id、最大帧长、可用能力和访问范围。超长或无效帧在受理前拒绝，大结果走分页。示例中的 ID 为示意。

```json
{"v":1,"domain_id":"d1","restore_epoch":3,"takeover_id":"k7","command_id":"c9","op":"main.accept","args":{"text":"列出未完成的承诺"}}
```

```json
{"v":1,"domain_id":"d1","restore_epoch":3,"takeover_id":"k7","command_id":"c9","result":"Accepted","input_id":"i42","revision":1,"tx_seq":81}
```

查询与写入使用不同入口。查询不生成领域活动。错误包括类型、关联键、可披露依据、是否需要先核查及下一入口。Conflict 要求重读，Unknown 要求按原身份核查，Denied 不反射敏感字段，Unsupported 标明不具备的能力。旧恢复代命令先拒绝再重同步，客户端不得对不明命令分配新键重试。

| 人工入口 | 所需依据与效果 |
|---|---|
| turn.replan / turn.end | Master 以原轮修订重拟或明确结束。[轮次合同](../modules/main.zh-CN.md)保留原输入、耗额与未决核查 |
| input.review | Master 按来源序号、影响范围、依据和预期修订裁定关联。Main 复验，应用更正与冻结旧派发同笔，不允许一键清空所有待核 |
| task.control · reply | 答复明确绑定执行、问题和修订。重复查原控制，交付不明不能再次提交新回答 |
| turn.reply / resume, call.abandon | 问题 ID、修订与明确答复，或原调用与未知风险确认。放弃不宣告未收费 |
| call.renew | 仅 Master 明示原 [Call](../modules/provider.zh-CN.md) 槽、预期修订与依据。仅零发送且因过期关闭才可授权新期限。重试、换窗及续额无此权力 |
| approval.decide, scope.import / revise, settings.stage / activate | Master 直接决定，检查目标版本、范围和展示摘要，不以模型输出代签 |
| schedule.resolve, execution.discontinue, turn.discontinue | Master 指定漏触发和跳过或补办，或确认核查耗尽、未决清单和风险摘要。引用 [Execution](../modules/execution.zh-CN.md) 与 [Scope](../modules/scope.zh-CN.md)，不提供手动清空隔离的命令 |
| action.verify, task.control, notification.acknowledge | 绑定原对象、问题或尝试及操作者。核查不能重做业务操作，展示不代表已读 |
| log.withdraw, world.decide, conscious.resolve | 核验来源权限、目标修订和后继依赖。撤回立即限制读取，事实和义务各由所属模块决定 |

**验收。** 在提交受理与回复之间断线，重新连接后按原键取得同一输入。同步时跨越大事务，验证旧快照不会混入半笔新状态。对同一命令伪造载荷、过期授权和恢复代，分别确认冲突、拒绝与重同步。

## 额度控制

Master 调用 turn.resume 或 execution.resume 时，可明确附加 grant_id（前驱）、expected_rev、increment 和 command_id。返回 QuotaGranted、后继授权 ID 及仍待解除的依赖。普通 resume 不增额。maintenance.reauthorize 另需原作业 ID、修订、修复依据和后继上限。全部仅开放给直接管理身份，展示授权来源、已用次数和本次增量。超时查回执。参见[内置续办](../modules/agent-runtime.zh-CN.md)和[维护重授权](../modules/maintenance.zh-CN.md)。

## 工作记忆与实体入口

TUI 按现权分页列出未完成 [Work](../modules/conscious-work.zh-CN.md)、保护、下次关注与处置依据。摘要、摘录、对齐冲突与缺口另列。conscious.resolve 复用 Work 校验器，隐藏或重置不能取消事项。

获权状态栏显示本次 Core 启动的强裁次数、阈值与待整理状态。默认达到 10 次提醒，达到 20 次建议停机维护，保持服务与输入可用。单列运行日志写入状态、失写告警和手动管理空间提示。

[World](../modules/world.zh-CN.md) 按实体提供来源、别名、关系、有效期、修改与停用入口。设备页并列登记情况与实时观察，主动探测须经获权命令。关系冲突、授权不足、无法验证和确认不支持分别显示。批准页展示精确目标及作用范围，禁止暴露凭据内容。
