# Excerpt · 暂留相关原文

[工作记忆](consciousness.zh-CN.md) · [English](conscious-excerpt.en.md) · [D07](../decisions/architecture-decisions.zh-CN.md)

Excerpt 只保存 [Log](log.zh-CN.md) 原件定位、内容修订和有界区间。优先保留当前工作直接引用的 Master 原话、纠正及容易被概括丢失的限定。Core 按已验证的来源边与当前主题选择，通常无需模型调用。

```mermaid
stateDiagram-v2
    [*] --> Selected: linked source
    Selected --> Retained: verified and admitted
    Selected --> Released: unavailable or over budget
    Retained --> Released: stale or cold or displaced
    Released --> [*]
```

- [Context](context.zh-CN.md) 提出拟退出组或当前话题改变时，Excerpt 选择仍有直接关联的完整语义片段。核实原件可读、来源顺序、修订、访问范围、最小必要长度及独立容量，按关联、近期和稳定身份取舍。同一区间合并去重，原文已在请求中则不再注入。试算不发布，依赖退出成功的选择随退出提交或事后凭回执补建。
- 每次使用重新授权并从原件展开，按历史数据展示，绑定实际装配区间。不得拆分活跃工具协议或伪造工具结果。只有真实进入请求的有效原文区间才影响强裁缺口。无法容纳完整限定时仅给允许披露的读取入口。必需证据按 Context 保护，不能借摘录替换未完成输入。
- 摘录采用更短的独立保留期。失去关联、超过期限、预算回收、来源撤回或更正即释放引用，原件和义务不变。重启后复核关联、原件和期限，缺件立即屏蔽并标记缺口。后续再相关需重新选择。

**验收。** 摘录保留“先别迁移”。组装后撤回来源，发送前应拒绝原载荷。回收摘录后验证 [Work](conscious-work.zh-CN.md) 仍保留待核限制，禁止自动推断允许迁移。
