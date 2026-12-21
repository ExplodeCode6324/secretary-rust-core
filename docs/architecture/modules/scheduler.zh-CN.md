# Scheduler · 到期、唤醒与错过的触发

[架构](../README.md) · [English](scheduler.en.md) · [D10](../decisions/architecture-decisions.zh-CN.md)

Scheduler 读时钟和条件，向所有者提交命令。Schedule 独占计划、触发凭据和 Wake。它只能请求 [Execution](execution.zh-CN.md) 创建执行或 [Main](main.zh-CN.md) 接收输入。创建后，由各自所有者决定下一步。

```rust
enum ScheduleSpec { Wake { at: InstantUtc, note: SourceRef }, Work { rule: Rule, task: TaskSpec } }
enum Plan { Armed(Next), Paused(PauseReason), Ended(EndReason) }
enum PauseReason { Manual, Missed(OccurrenceId), InvalidRule }
enum Wake { Pending, Fired(InputId), Cancelled }
enum Condition { Met(Proof), NotMet(Reason), Unknown(Fingerprint) }
```

## 登记及查询

- `schedule_create` 接收 ScheduleSpec、来源、时区和适用的截止条件。Wake 一次性入库。Work 的一次或周期规则与新 [Task](task.zh-CN.md) 同事务创建，不立刻派发。回执含 schedule_id、修订、下一 UTC 时点及适用的 task_id。
- `schedule_query` 按授权和版本列举规则、计算时区版本、下一时点、条件及核对时刻、漏触发和关联输入或执行。读取无副作用。
- `schedule_control` 绑定 ID、expected_rev 和命令。Work 支持 pause、resume、cancel、revise，Wake 仅可取消 Pending。修订仅改未来规则，保留生效边界和旧触发。不得修改已冻结任务要求。仅 Master 的[管理入口](../contracts/client-api.zh-CN.md) 可裁定漏触发。

## 从时钟到一笔提交

1. 以日历时区及明确偏移计算 UTC 时点。重复的当地时间按实际 UTC 区分，不存在的当地时间记录跳过。规则修订与普通行修订分开。唯一键为 (schedule_id, rule_rev, due_utc)，外部事件另按来源与事件 ID 去重。时区数据失配暂停求证，不能重算旧时点身份。
2. 只扫描有界的到期批次。条件调用在事务外执行，记录范围、版本和有效期。NotMet 等待条件变化，Unknown 显示原因并有界退避，均不视作授权。稳定观察不改业务修订、事件、活动时间或通知。派发前重新验证条件及其观察版本。
3. 提交前复核计划状态、条件、任务和未结前次执行。事务中唯一插入 occurrence、推进游标、创建 Ready 执行并写事件与回执。到期且条件尚未满足的触发在截止前保留原位置，届满则按漏触发处理。唯一冲突返回已有结果。触发成功只证明已入队。

| Schedule 的迁移 | 证据和影响 |
|---|---|
| 新建 → Armed，Armed → Armed 或 Ended | 有合法下一时点才 Armed。OccurrenceFired 同笔推进，耗尽即 Ended |
| Armed → Paused | 人工暂停、规则不可用、已过截止或与前次执行重叠。后两项写 OccurrenceMissed 与待决 ID，给出可选处置 |
| Paused → Armed 或 Ended | 手动暂停可明确继续，规则失效需有效修订。漏触发须 Master 按计划修订及漏触发 ID 跳过或补办一次。后续过期时点仍逐项记录，不自动补发 |
| Armed 或 Paused → Ended | 取消未来工作，保留漏触发记录，不代替在途取消。Ended 需新计划才可再启用 |
| Pending → Fired 或 Cancelled | 到期与取消按修订竞争。WakeFired 同笔写唯一 TIMER 输入并保留来源，已过唤醒时刻则标迟到。两个终态均不重开 |

补办沿原 occurrence 写唯一处置，只有前次已结、目标仍有效且 [Scope](scope.zh-CN.md) 允许时才创建唯一执行。条件不具备则保留待决，不能借修订绕过。TIMER 只在原计划范围内提醒，无法授予新权限。外部状态输入同样保留原生产者身份。

## 故障与验收

重启从到期索引和未决漏触发恢复，先查原键。备份还原先按[恢复规则](../system/recovery.zh-CN.md) 排除截点后已经执行的可能。停机暂停入队。积压由有界轮转处理，保留前台队列和诊断机会。

**断言。** 在入队提交后、派发前断电，随后重复送达并回拨时钟，应只有一个关联执行。令它持续未决，检查下次重叠触发暂停而无关计划仍执行。修复后连续两次提交同一补办决定，仍只有一次有效入队。另对 Wake 竞态核实只有取消成功或一条 TIMER。

## 重新关注与业务执行分离

[Work](conscious-work.zh-CN.md) 提供开放事项的下一关注时间和修订。Scheduler 以该事项、修订与关注时点唯一投递内部到期信号给[定向对齐](alignment.zh-CN.md)，只触发资料恢复。信号与持久接收回执同笔提交，失联重查原键。启动按当前开放事项重建到期索引并合并漏过的同一提醒，已结、改期或撤回的旧信号必须重验。无需等待最近一次全历史轮转结束。

没有业务 Schedule 时，恢复资料不能新建执行、发送消息或承诺按时提醒。若同时有实际业务计划，照原触发身份受理，派发时缺必要证据只阻塞相关执行。恢复资料不补派执行。

## 第一次触发与时间边界

- 用提交时可验证的 UTC 时刻作为激活边界。周期计划第一项为不早于激活的首个有效时点，允许相等。改版仅认切换后严格更晚的时点，切换时刻及以前到期项按旧版处理并保留漏触发依据。改版、时区变化或补办不能重置 [Task 业务次数](task.zh-CN.md)。同一授权分项、同一获准时点的不同计划只对应一个履约机会。
- Work 采用到期含、截止不含的区间，未指定截止则无时间上界。截止必须晚于到期。一次性 Work 登记时已过到期但仍在区间内，登记后进入正常扫描。已到截止则直接记录漏触发并暂停，由 Master 决定。补办须另有明确适用时段，不复用已过期许可。Wake 独立按迟到提醒处理。
- 回拨不能后退持久游标，向前跳跃按实际区间逐项判断。时钟不可信时保留原位置暂停受影响触发，重新验证时间后有界补扫。重复通知和并发扫描按计划触发键去重。入队后再按[最后放行](action.zh-CN.md)复核可用时段、条件、业务授权和更正。到期后的审批等待不能延长截止，已入队未派发且到截止的执行按过期收尾，保留原入队事实。

同一发生项内的合法改稿沿原执行和[成果机会](task.zh-CN.md)推进。改稿不生成触发，跨过截止不再允许新写。按既有执行规则核查已产生的效果与未交付范围。
