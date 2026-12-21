# Index · 可重建的检索

[架构](../README.md) · [English](index.en.md) · [决策 D04、D09](../decisions/architecture-decisions.zh-CN.md)

Index 只写检索副本、处理水位和发布代次。[Log](log.zh-CN.md) 按序枚举和原文分页、[World](world.zh-CN.md) 按事实 ID 和结构化键查询均不调用 Index。首次可用版本可以没有搜索服务。索引无权更正事实、授予读取、判定维护完成或批准裁剪。

## 可见能力与回源

[Main](main.zh-CN.md) 在有可用检索代且具备相应读取权时注册 `log_recall(query, filters?, cursor?, limit?)`。查询限制在调用者获权的流、会话、任务、执行或时间范围内。来自 World 的检索仅通过 `world_search` 返回，避免把未接受的历史陈述当作事实。检索模块不运行自主 Agent，不新增行动工具。

```rust
enum Engine { Lexical, Vector }
struct Generation {
    id: GenerationId, engine: Engine, config: Revision,
    through: EventSeq, excluded: Vec<ExclusionRef>,
}
struct Hit { object: ObjectRef, rev: Revision, source: SourceSpan, rank: u32 }
struct Page {
    generation: GenerationId, through: EventSeq, requested: EventSeq,
    gaps: Vec<RangeRef>, hits: Vec<Hit>, next: Option<Cursor>,
}
```

1. 首次查询固定授权范围、可见性代次、查询摘要、配置、世代、处理上界与请求时的来源上界。按该快照确定候选顺序，分数相同按稳定对象 ID、修订和区间排序。保存有界结果快照或不可变读取代，游标绑定最后扫描位置，禁止跨代拼接。超过结果上限要明确标出并引导缩小范围。
2. 返回前逐项回源核对身份、版本、权限和撤回，采用当前事实时还要核对生效状态。过时、撤回、损坏或无权的内容不得借片段、摘要、缓存或数量泄露。可见性或权限范围变化、快照失效时返回 `ResyncRequired`，清除旧页再查询。空页须给前进游标或明确结束。
3. 命中只提供定位。模型按 [Context 提示](context.zh-CN.md)用 `log_read` 核对所需区间；语义召回缺失、无命中或水位滞后时按 `log_list` 直接找原文。无可用代返回 `Unavailable`。候选、获权原文、实际送入请求和最终引用分别[测量](../contracts/measurement.zh-CN.md)。

## 构建、追赶与发布

Index 按数据域、引擎和来源流维护独立进度。只消费已提交事件，按事务边界取批。连续水位表示截至该点已核对所有相关变更，已知排除项另列。扫描范围可以超过水位，未完成的区间不能计作已覆盖。

| Index 操作 | 前置与提交 | 中断后的下一步 |
|---|---|---|
| `build` | 无代、格式变化或损坏时，以固定来源快照创建未发布代。待建与在用代分别标识，旧代仅在可验证且配置兼容时继续服务 | 校验来源和构建版本，从已提交批次续建。无法证明一致时丢弃待建代重建 |
| `advance` | 按对象、修订和来源片段幂等更新，纠正时移除旧命中，撤回时写删除标志。变更、处理上界、排除原因、事件和回执同笔提交。拒绝倒退 | 崩溃查批次键与水位，补未提交批次。坏来源留下缺口并通知所有者，不能静默跳过 |
| `swap` | 核对固定上界内成员、版本、缺口及抽样回读。与当前在用代比较修订，禁止同配置水位倒退。原子切换指针，保留有读者的旧代 | 提交不明按回执及指针核对。退役代不可重新写入，最后读者和备份释放后才回收 |

优先评估本地 SQLite FTS5 处理词面检索。向量检索须先证明语义覆盖收益、资源成本和数据边界。计算在写事务外完成。若引入独立文件，先发布不可变对象再在 [SQLite 事务](../system/persistence.zh-CN.md)中安装代引用。切换前仍由现行读取代服务。

**故障与验收。** 启用后持续推进的积压只标滞后。硬错或超过期限无进展时由 [Supervisor](../contracts/diagnostics.zh-CN.md) 降级，禁强裁，保留直接读取与安全退出。测试在第一页后撤回来源并暂停索引，旧游标须失效，直读不得返回撤回正文，但其他来源仍能读回。恢复后核对故障路径，推进一批积压并验证水位与去重，再按健康规则恢复。确认后续页不再出现撤回命中。
