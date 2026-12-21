# Supervisor · 健康与诊断

[架构](../README.md) · [English](diagnostics.en.md) · [D15](../decisions/architecture-decisions.zh-CN.md)

Supervisor 在独立控制路径消费有期限的探针、进度和实际失败，按组件与范围发布 `(state, epoch, observed_at, valid_until, reason, affected, next_probe)`。同一进程内状态切换与 Context 退出提交按代次串行判定，跨重启换进程代。健康只决定可依赖的能力，不改业务结论、额度或容量。

- 配置明确停用才是 Disabled。启用、启动或快照过期为 Unknown。初次探测通过且无遗留故障可转 Healthy。硬错误、有限重试耗尽或超过设置期限无进展转 Degraded。单次可纠正错误和持续推进中的水位差单独展示。
- 故障标记可持久化时与原因同存。重启不可证明已解除时按故障路径复验。修复后探测通过转 Recovering，受损功能实查通过且积压至少推进一批（若有）才恢复 Healthy，复发回 Degraded。只有达到[记忆章](../modules/context.zh-CN.md)的健康条件才允许强裁。
- 诊断按组件、对象、错误类别和代次合并，保留首错、最近时间、次数和后续因果，展示影响范围、当前替代路径、下一步与恢复事件。存储故障经 stderr 和独立进程状态接口发出脱敏错误，即使数据库和语义服务都挂起也有超时出口。无法持久记录时明确仅进程内可见。
- Working view 指 Summary、Excerpt 和 Metadata 的可重建投影，排除权威 Work。正常与 fixture 分别按[运行日志](fixture.zh-CN.md)记录，不以读者在线为条件。观测失写由独立状态出口报告。获权界面分列本次启动的强裁告警和跨重启待整理范围。

## 从一个故障找到下一步

`diagnose(subject, cursor?)` 按受权对象返回状态和观测时间，不拼成一个全局成功位。下列字段可单独缺失，带原因和负责入口。

| 字段 | 用途 |
|---|---|
| component, epoch, reason, first_event, affected, next_probe | 识别组件故障和降级范围，显示替代路径、探测与追赶进度 |
| turn_id, step, wait, dependency, next_action | 解释是等待用户、授权、能力、配额、容量或操作核查，提供可用的直接入口 |
| request_id, attempt_id, checkpoint, context_status, manifest, budget | 分开展示试算、实际退出、实发和回读证据。按权限展开缺口和下一页 |
| task_id, execution_id, action_id, effect, process, holds, proofs | 分开结论、资源占用、外效和进程。可核查时列明入口，否则标注未知 |
| input_seq, potential_scope, pending_ranges, verified_through | 仅向获权方展示阻断依据与 input.review 入口，区分语义待核、证据缺失和等待授权 |
| free_bytes, low, high, batch_bytes, observation_gap | [低水位](../system/persistence.zh-CN.md)停写、恢复探测与权威失写分列。无法取样或记录缺口时保留未知 |
| reader_age, wal_pages, checkpointed_pages, busy | 按同一 WAL 代比较推进，换代或截断重新取基线。持续无进展触发限读与核查，独立验证写入继续 |

验收同时挂起 Working view 与索引，令主会话达到容量上限。诊断须显示三个独立问题，保留输入、只读原件和修复入口。读页可用的旧组仍可安全退出。修复后验证健康代次变化、受影响请求继续及重复错误合并。再模拟不可写，确认独立出口能报告未受理且不产生新派发。

## 从症状定位失效段

- “忘了这件工作”按授权展示 Work 当前义务、保护状态、关注信号、对齐覆盖与未读区间、修正决定、工作记忆入选或省略原因和最终实发证据。逐段报告。摘要可用不能掩盖 Work 写入失败。
- “空闲后没有整理”展示最近前台活动、阈值、候选与生效代、延期原因、下一条件和回执。分别观测摘要、原文读取、对齐和窗口交换。
- “找得到人但发不出去”按授权展示关系链中断位置、登记与实时能力差异、目标歧义、审批及外效核查阶段。屏蔽密钥、验证内容和无权查看的账户关系。
