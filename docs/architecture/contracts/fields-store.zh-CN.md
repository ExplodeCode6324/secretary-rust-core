# 首批字段与接口 · WP04 存储、来源及读取

[架构](../README.md) · [English](fields-store.en.md) · [运行时](fields-runtime.zh-CN.md) · [主会话](fields-main.zh-CN.md) · [验收](../acceptance/index.zh-CN.md)

三篇定义首批逻辑字段和调用边界。模块章节规定允许的状态迁移。底层可拆表或聚合存储，同名引用指向原记录。前期可通过类型化入口验证，TUI 接入后仍走同一命令。

## 读表规则

- 所有记录按 domain_id 隔离，表中省略共同前缀。ID 是不透明的分类型身份，外键核对域、类型和存在性，已分配的身份禁止复用。Ref 表示相应身份及明确版本，指向不可变记录时只需身份。可变记录带 rev，首次为 1，每次成功更改递增。唯一键跨重启有效。
- N 为非负整数，Signed 为有符号整数，Pos 为正整数，Seq 为域内有序序号，0 只表示尚无记录的起点。拒绝溢出和有损转换。Utc 为绝对时刻，顺序以 Seq 为准。Text 为 UTF-8，Digest 为 SHA-256。Enum 取值见所属模块。
- 括号内同组字段共享类型。后缀 ? 可缺，默认缺省，其余必填且无隐式默认。条件必填项在对应状态不许缺。方括号是有序列表，空列表须显式提供。未知与已知空值分开。命令由宿主从连接和持久状态补齐身份及权限，模型不得指定。

## [Store](../system/persistence.zh-CN.md)

| 对象 | 逻辑字段 | 约束及验证点 |
|---|---|---|
| Domain | domain_id ID, restore_epoch N, takeover_id ID, schema_version Pos, tx_head Seq, event_head Seq, profile Enum, isolation_proof Ref? | 单写，提交推进事务及实际事件上界。还原增代，接管换身份，普通重启沿用。fixture 必有当前隔离证明，覆盖存储、凭据、投题会话和投递目的，启动与接管重验，失效禁用测试入口 |
| Active directory | directory_id ID, writer_floor Pos, schema_version Pos, formats Ref, completion Ref | Store 持锁发布的唯一活动选择。formats 固定对象和检查点格式，completion 引用已验证的转换依据或首次建域证明。升级中断按[激活边界](../system/persistence.zh-CN.md)恢复 |
| Command | v Pos, domain_id ID, restore_epoch N, takeover_id ID, principal ID, command_id ID, op Text, target Ref?, expected_rev Pos?, args ObjectRef | 域内按 principal、command_id 唯一。创建可省目标，变更指定目标及预期修订。首次接入握手绑定的字段可不在每帧重复。principal 为稳定调用者引用。args 是规范化意图，含受影响目标集合 |
| Receipt | command Ref, intent_digest Digest, tx_seq Seq, outcome Enum, subjects [Ref], result ObjectRef?, followups [Ref] | 一条命令至多一份已提交回执。摘要覆盖路由、目标、预期版本和内容。受理异步工作必须给定位引用，最终结果按业务对象查 |
| ObjectRef | digest Digest, length N, format Text, version Pos, role Enum | 以逻辑全体字节计长度和摘要。物理布局封装在 Store，发布和恢复核全部依赖。共享字节仍分来源、用途和权限。禁止按裸摘要读取 |
| Backup | snapshot_id ID, domain_id ID, restore_epoch N, takeover_id ID, schema_version Pos, database_digest Digest, tx_head Seq, event_head Seq, settings Ref, objects [ObjectRef], missing [Ref], complete Bool | 上界取自备份副本。保留反向引用目录和解码版本。缺件时拒绝完整标记。离线核查不签发运行许可 |

所有请求、响应、回执、同步水位和游标绑定域、恢复代和接管身份。历史回执保留原身份。旧分支请求先拒绝并重新同步，接管后查旧证据必须由当前获权连接发起。

**提交顺序。** 每个写入口先校验主体、域和恢复代。在写事务中先查原键，再核新命令前置条件。同意图重放优先返回原回执，返回正文仍验现权。异载荷或新命令修订过期返回 Conflict。域变更、业务唯一键、事件、后续工作与回执全成或全退。若响应丢失，按原键查 receipt。连接故障不等于未提交。仅确认未提交且无未决外效才按原键重试。拒绝新命令不得覆盖旧回执。

## [Log](../modules/log.zh-CN.md)

| 对象 | 逻辑字段 | 约束及验证点 |
|---|---|---|
| Event | event_seq Seq, tx_seq Seq, stream Enum, recorded_at Utc, kind Enum, subject Ref, correlation_id ID, causes [Seq], sources [ID] | event_seq 域内唯一。流绑定 Main 会话、Task 及可选执行，或 System。因果引用只能指向已有的更早事件 |
| Source | source_id ID, origin Seq, actor Ref, content ObjectRef, dependencies [SourceSpan], scope Ref, visibility Enum, withdrawal Seq? | origin 为首次事件，actor 含原作者和角色。内容不可变，撤回只更新可见性及其修订，Withdrawn 必有撤回事件。相同正文不能合并来源 |
| SourceSpan | source_id ID, content_rev Pos, start N, end N | 半开字节区间，起点 ≤ 终点 ≤ 长度。空区间不证明读到正文。文字页不得截断字符 |
| Cursor | restore_epoch N, takeover_id ID, principal Ref, role Enum, grant_rev Pos, visibility_epoch ID, filter Digest, upper Seq, last_key Key, snapshot Ref?, source Ref?, offset N? | 按域防篡改。追加流固定上界，可变成员另需 snapshot 指向可重读的修订或有序版本清单。正文续读绑定来源版本和下一字节。失去快照返回 ResyncRequired |
| Page | upper Seq, members [Ref], total N, next Cursor?, done Bool, coverage [SourceSpan], gaps [Ref] | total 仅计获权成员。done 为真时无 next，否则必须推进。无法证明覆盖时标缺，不把不可见成员数泄露给调用者 |

## 入口与拒绝

| 入口 | 输入 → 输出 | 不可越过的条件 |
|---|---|---|
| append | Command, [Event], [Source] → Receipt | 仅限宿主组合提交，缺件或无效来源拒绝，孤立字节不成为可见记录 |
| log.withdraw | Command, source_id, reason → Receipt | 仅获权更新，撤回事件、来源状态、可见性代次同笔。不得自动恢复正文 |
| log.list | filters / manifest, limit Pos, cursor? → Page | 两种模式互斥。默认列当前授权流，限制时段和序号。固定首次上界，续页重验。条件失配或过期返回 ResyncRequired |
| log.read | source_id, offset N, max_bytes Pos, cursor? → SourceSpan, length, digest, bytes, next?, done | 越界拒绝。末尾返回空终页。首字符放不下返回 Capacity。缺件、损坏、撤权分别给 MissingObject、CorruptObject、Denied。返回前重查依赖权限 |
| snapshot / sync | subject, filter, watermark? → snapshot / transactions | 首次按一致快照设水位，后续只交完整事务。缺口或恢复代变化须重同步，禁止跨代拼接 |

[客户端](client-api.zh-CN.md)查询不写业务记录。按对象诊断至少返回组件、健康代次、观测时间、失效时间、原因及恢复入口。存储不可写时仍能从独立进程出口获知失败。[验收](../acceptance/index.zh-CN.md)重点核 T01、T12，重启后对照原命令回执、来源身份、原件区间和页上界。

## [运行观测](fixture.zh-CN.md)的内部记录

| 记录 | 逻辑字段 | 使用范围 |
|---|---|---|
| Grant | principal Ref, domain_id ID, session_id ID?, capability Enum, scope Ref, revision Pos | 按连接重验。投题、管理、观察与输出读取分别授权 |
| Detail | domain_id ID, restore_epoch N, takeover_id ID, boot_id ID, detail_seq Seq, schema_version Pos, module Enum, kind Enum, stage Enum, observed_at Utc, elapsed_ms N, correlation_id ID, parents [Ref], scope Ref, dependencies [SourceSpan], provenance Ref, commit Ref?, output Ref? | 事务外也要固定来源闭包或无依赖证明。证明不全禁止披露，仅保留安全的缺证状态 |
| TraceView | view_id ID, principal Ref, grant_rev Pos, visibility_epoch ID, filter Digest, bounds Ref, position Ref, coverage Ref, identity_map Ref | 继承域、接管和恢复代。内部位置与身份映射分页保存，令牌对外不透明。换视图不得按旧键拼接 |
| TraceIdentity | view_id ID, boot_id ID, detail_seq Seq, detail_id ID | 同一视图按启动和序号唯一映射随机身份。仅对获权行分配。内部键不出域。断线续用，映射丢失则重取视图，禁止把跨视图记录相加 |

<a name="host-field-assignment"></a>

## 宿主怎样分配字段

后续模块和客户端接入时，宿主程序按已认证的连接、持久状态和调用位置确定字段归属。程序自行填写能确定的字段名和值，设计工具参数时尽量减少模型必须输出的字段名。模型只提供任务所需的内容、语义判断或从获权候选中作出的选择。程序校验选择并写入相应字段。即使正文含有同名字段，也不能据此设置命令键、关联标识、会话、主体、能力或范围。

- 首次使用时，宿主按调用位置把文本绑定到具体类型。域内按主体分配非空的 `Command.command_id`。事件可由宿主指定非空白的 `Event.correlation_id`，省略时由程序生成。其他类型的标识即使字节相同也不影响这两个标签的分配。不得据此查找来源、建立引用或授予访问权。
- 绑定后沿用原命令键和意图，核对原件及其关联。重放、冲突、外键和访问权限仍按各自规则验证。按关联标识筛选只返回原已获权的记录。
- 只有受信宿主可签发 Grant。主体、会话和范围由宿主按已核验的上下文分别填写。签发时允许形状合法的同字节文本。使用时核对原连接上登记的完整授权和该操作的权限，并核对适用的主体、范围和对象绑定。签发成功不能代替使用时的检查。会话投题仍须绑定指定会话，篡改或撤销的授权不得沿用。

[字段验收](../acceptance/decisions/WP04-fields.zh-CN.md)区分首次分配、已绑定值的改写和授权使用。WP05 核对编码后的模型请求，WP06 核对工具入参到命令的映射，WP07 核对客户端解码与连接绑定。各阶段检查程序可填写的字段没有转嫁给模型，伪造的元数据不能改变实际绑定。
