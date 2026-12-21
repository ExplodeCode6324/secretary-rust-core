# Alignment · 核对遗漏与恢复长期工作

[架构](../README.md) · [English](alignment.en.md) · [分段维护](maintenance.zh-CN.md) · [工作事项](conscious-work.zh-CN.md)

**恢复时最危险的错误是找回了最初要求，却漏掉后来的更正。** [Maintenance](maintenance.zh-CN.md) 管核对计划、进度和证据，不另设常驻 Agent。沿用[冻结版][freeze]与[旧 main][old] 的双向核对和历史轮转。Rust 增加提前恢复和重置前限定范围的核验。

## 三种入口，共用核验流程

| 入口 | 冻结范围与时机 | 允许交付 |
|---|---|---|
| 周期 | 配置周期到期登记一次，离线错过多次合并为一次。空闲时按代次固定整个会话的历史上界，包括已退出原文、任务记录、既有事项及相关有效 World | 提交修正建议、记录已审区间和缺口。到达末端后从起点开新代次，保留未补缺口 |
| 定向 | [Work](conscious-work.zh-CN.md) 的关注时点由 [Scheduler](scheduler.zh-CN.md) 发信号，或当前输入、相关执行、更正重新涉及该项。按事项、修订和触发依据去重 | 恢复特定工作的有效背景。不得把到期或恢复成功当作执行授权。重启补扫到期未处理项 |
| 重置前 | [Context](soft-reset.zh-CN.md) 提交本轮空闲标识、驻留修订、拟退出范围和事件上界。检查全部拟退出材料、关联未决事项及其必要依据 | 仅向 Context 交还该范围的核验结果。新输入使该轮重置失效。已提交且仍有效的独立分段保留 |

每次只领取预算允许的若干段。前台优先，临近到期的恢复先于一般整理，等待时间参与调度，持续为周期扫描留出后台份额。全历史核对跨多个空闲周期推进，重置及定向恢复不用等整代扫完。每个入口只复用来源、范围、可见性、所依赖修订及核验政策均匹配的结果。

## 两个方向如何闭合

```mermaid
flowchart TD
    S[Freeze scope] --> F[Check existing claims]
    S --> R[Enumerate originals independently]
    R --> D[Discover omissions]
    D --> V[Check later evidence]
    F --> V
    V --> G{Required gaps or conflicts?}
    G -->|Yes| H[Record gap and defer dependent decision]
    H -->|Evidence changes| S
    G -->|No| P[Submit differences to owners]
    P --> T{Scope still current?}
    T -->|No| S
    T -->|Yes| C[Publish scoped result]
```

1. **正向。** 从工作、承诺、摘要中的主张回查 [Log](log.zh-CN.md) 的原始要求、接受、修改和解除证据，核对 [Task](task.zh-CN.md) 验收、实际效果、汇报及 [World](world.zh-CN.md) 事实的当前版本。按来源身份、原文区间和时点区分原话、观察与推断。
2. **反向。** 从 MainLog、TaskLog 及关联事实的独立目录按序分页，不依赖工作记忆已有引用、检索命中或近期变化提示。即使事项集合为空也要查，尤其查被遗忘的非任务约定和没有挂接 ID 的更正。模型仅提出遗漏候选。
3. **核后文。** 对可能改变当前决定的主张，从依据发生处核到冻结上界，包含未关联的后续 Master 输入。跨段传递带出处的候选和冲突，未查完不得把旧要求重新激活。
4. **交接。** 分别记录主张核验、独立发现、后文核验和领域处置。轮转各路径，缺件标明未核范围，先推进无关段。已审无变化只记游标，不刷新活跃时间。按[维护交接](maintenance.zh-CN.md)向各所有者提交最小修订。原件缺失、撤权或冲突时可报告差异，但依赖结论保持待核。

**增量与回扫。** Maintenance 随分段回执保存方向、核验区间、所依赖版本和缺口。重启按有效回执恢复下一页。定向或重置核验复用连续有效边界，第二次只查新增尾部。撤权、原件失效或纠正仅撤销受影响的覆盖和依赖结论，连续边界不得跨缺口，其他有效段仍可复用。边界无据则从原始来源重新核，起点不明从会话开始。

周期独立发现仍按代从原件目录起点轮转，故意复查已读旧段以发现历史遗漏。摘要、索引或已读水位不能代替核验。发现未登记承诺或已履约后的反证时，提交有出处的建议交[领域所有者与 Work](conscious-work.zh-CN.md)核定，不直接接受承诺、改写终态或产生外效。

发布前以同一事务检查读取过的版本和新到的业务事件。有晚到的相关更正或尚不能排除关联的新输入时，冻结增量，补核受影响结论。撤回立即遮蔽。作业自己的进度事件不扩展核查范围。离线还原只允许读与定位缺件，恢复运行权限后先核作业及交接回执再续办。

**重置交接。** 返回核对范围、事件上界、当前依据修订、各方向覆盖、缺口与相关处置回执。只有全部必需段已核、接续所需修正已生效或有证据驳回、无影响接续的未决冲突，才报告本范围核验通过。覆盖证明不保证模型没有漏判。普通退出、强裁许可和重置发布均由 [Context](context.zh-CN.md) 独立裁定。

**强裁范围。** 周期核对即使只见到已归档的强裁记录，也须按现权追到原文。发现遗漏时可请求 [Summarize](maintenance.zh-CN.md) 补做。Align 已审、后文核完、Restore 成功和重置核验通过均不能单独解除待整理标记。来源撤回后停止追读旧身份，依赖判断须另找有效依据。

## 推演 · 三个月后跟进项目

- 1 月 15 日 Master 要求 4 月 15 日跟进。Work 保留原件和待办条件。即使多次软重置、只展示 Minimal，也能按事项定位。4 月 12 日是本例预设关注日。
- 关注信号到达，读取原始约定并独立枚举后文，发现 Master 另在未关联的对话里改为 4 月 20 日。旧 Task 的成功只证明准备工作完成。若更正所在页损坏，显示缺口并停用旧日期作行动依据，仍可回答无关问题。
- 修复后重启，续读缺页，核查后续是否又有变更。Work 按授权依据确认修订并重排关注信号。独立的执行计划须经其所有者另行核对，旧计划不得据此继续派发。Restore 交 [Summary](conscious-summary.zh-CN.md) 发布关联背景，按需取[原文](conscious-excerpt.zh-CN.md)供 Main 继续。重复信号不重复登记、发送或刷新活跃度。

[freeze]: https://github.com/ExplodeCode6324/Secretary/blob/0fd78858ae022308f0870ccd94bbc67276f65e8d/docs/memory-and-prompts.md#L106-L136
[old]: https://github.com/ExplodeCode6324/Secretary/blob/6b12f72597a1ca78cfd7f071fb059225f49cfe5e/docs/memory-and-prompts.md#L94
