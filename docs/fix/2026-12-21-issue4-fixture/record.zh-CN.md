# WP02 v5 · Fixture 观测与复核

[English](record.en.md) · [计划](plan.zh-CN.md) · [合同](../../architecture/contracts/fixture.zh-CN.md) · [验收](../../architecture/acceptance/fixture.zh-CN.md)

Master 已确认 #4 的 v4 设计，要求增加非侵入式 fixture 观测后终审。PR #8 从 4af399bd19ced2b820194202b8a0afadc728f20e 增量接续，目标 main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065。依据 #4、#5、D16、客户端、权威事务、模块和测量合同。Claude Code 首次计划复核 CHANGES_REQUIRED，明确共享 Fixture Helper 的独立边界、敏感信息过滤、背压和 #5 的定版权，双语计划复核 PASS。

复用正常客户端的投题、收答和日志投影。将权威事件与可丢失的过程观察分开，逐模块列判断和取证，覆盖跨轮、批量、断流与恢复。FX-01 至 FX-18 随实现展开。新增正文、同步决策、协议、测量、首试及索引。范围只含文档，产品场景 NOT_TESTED。没有执行 benchmark 或修改实例。
