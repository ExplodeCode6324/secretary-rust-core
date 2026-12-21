# WP02 v7 · WP03 前的架构补充

[English](plan.en.md) · [#4][i] · [#5][w]

secretary-rust-core，codex/issue4-wp02-supplement → main，基线 8addee0316c7bff0ed76949e66a19d1e44d60270。按 #4 正文 2026-12-21 补充段更新已有双语架构与候选验收。#4 保持关闭，交 #5 定版排期。仅规格，产品 NOT_TESTED。

## 四包与验收

1. A1、A2、R2、B2、B10。Context、Provider、Runtime、Settings、运行字段及基础验收。核实际可见稳定前缀、唯一窗口按修订增量、强裁健康与停用语义、未发过期后明确授权新调用。保证组序、来源、累计额度及未知尝试不因重启丢失。
2. A3、A4、R3、R5、B4、B7、B8。Main、Work、对齐、软重置、通知、客户端、主会话字段与接续和记忆验收。验单入口接受、独立输入单轮、原件单元覆盖、争议核查、未答问题隔离与待核解除。
3. R1、B8、B12b。Task、Execution、Action、Scope、Executor、World、调度、派发与操作验收。核一份成果多步编辑、一次性外效、未知隔离与无头凭据恢复。
4. A5、A6、R4 及整合。存储、逻辑请求、分页、诊断、观测、测量、首试、决策、不变量和索引。验证现卷低水位、权威失写、短读与 WAL 进展、备份闭包及 升级前一致备份、失败恢复与旧二进制拒写。WP05 明确协议，WP06 首试核前缀和承诺成本。

按文件分工可并行。跨包共同采用 conscious_update → Work.accept，独立输入分轮，当前 Residency 增量提交。第 4 包最后串查全部接口与用例，交叉文件由唯一负责方修改。每个新增持久事实须列唯一写者、依据、重启与恢复，能推导的不另存权威。

回查 WP01 与旧版固定代码，区分证据、反例与待测项。逐项记录 A1–A6、B 表六项及 R1–R5 的取舍、边界与正反恢复。检查双语字段、链接、图、用例编号、旧规则映射与差异。Claude Code 先参考复核，agy 独立判断后综合。提交 PR 及回填依据供 Master 复审，未获本轮合并授权。

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[w]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/5

先核远端 main 与上述基线。B8 由第 2 包写受理和裁定，第 3 包写派发与 A1 验收。复算 89.36%、5.76%、51.84% 与 127× 的对象和分母。
