# WP01 审计计划

[issue #3](https://github.com/ExplodeCode6324/secretary-rust-core/issues/3) · secretary-rust-core · codex/issue3-wp01-audit → main（d7749d5）。Master 要求用留存测试核查真实失败并提建议，交 Master 裁决。以 ee39cf39 的七项目标为准。

下列包可并行，使用不同文件和只读快照。先确认来源再归因。统一报告在 docs/audit/README.md 与英文对应稿，附双语分章。

- A 核对 Secretary 0fd78858 和执行时远端 main 的源码、修复、状态机和不变量。以正常启动、输入、配置申请、Main、工具、任务、维护、持久化与重启为入口。验收逐域写权、投影、同步等待、中断后的耐久事实、继续条件、PROGRAM 语义和版本差异。
- B 对照 Benchmark 921fc2d8 的报告、分类、H、逐臂记录、实际 runner 和本地封存。校验清单与对象，按臂、请求、事件、题次和判定关联，复算恢复 36/7、缓存 75/294、退出 29、长负载与 C16、X/M6 130→43 和四题，区分第零次和本轮、截止与答题。每类保留首错与级联、版本、责任、恢复和最小缺证。
- C 分角色和分母列出请求、预算、成本、等待、维护及本地性能。区分实测、复算、静态及未知。仅在提交或检查点取舍确有需要时进行隔离合成测量。
- 汇总依赖 A/B/C，单人整合避免 ID 与口径冲突。核对链接、版本、覆盖、证据、双语和隐私，给出 WP02 待决项与后续验收。候选提交交独立复核后报 Master。仅收已封存或定时点的新证据并标影响。

旧库、在途 LongMemEval、凭据和部署保持原状。私有副本仅离线查验，失败重建临时副本，禁止重发、恢复运行或改判。不改程序、不跑完整模型或裁判、不合并或关单。

## 验收细化

工作目录 secretary-rust-core。Master 在本轮对话指定 docs/audit/，用 README.md、README.en.md 及 implementation、cases、performance 的 .zh-CN.md/.en.md 分章。docs/fix/2026-12-20-issue3-wp01/plan 与 record 双语记录计划、执行、验证、复核，更新 docs/fix/README.md。排除既有 workflows 改动和 .DS_Store。Codex 负责 B 主体与整合，子代理分担 A、B 四题、C，Claude Code 独立复核。依据 Master 要求按 #3 交付，由 Codex 在草稿 PR 与 issue 回链提交和公开证据，保留 Master 终审。

1. 版本与责任表核对执行时 ls-remote 的旧 main 6b12f72597a1ca78cfd7f071fb059225f49cfe5e，后续仅检查有影响的变化。完整采用 #3 A 的所有域和专项，含双 Log、Scope/Task/Execution、Scheduler、World、Consciousness、Settings、UI、Context 所有者，语义维护与索引分别禁用/出错/挂起、安全与强裁前等待/检查点/原件/异常和模型列举分段回读，配置版本不符及申请在途/失败对输入/Main/调度的影响与待核查动作、裁剪补丁解决的问题和新增约束。分清用户约束和历史或 Agent 约束、正式设计/临时修补/修复/遗留。
2. 差异与故障表按稳定 ID 区分产品、模型预算、外部服务或 Agent、测量执行/观测/评分，标记现存/已修复/历史特有/待证。私有封存用批次与摘要定位，不披露原文。逐项采用 #3 十条口径，含第零次摘要触发、响应、提交、提取、完整周期、后续进入请求与答题效果。逐项采用 #3 B 所有线索和核查顺序，分别标记每项的封存现象、源码可达风险和已证历史原因，另标已修复项。争议项有结论或最小补证。
3. 性能表逐项采用 #3 C，含 Main、Task、维护、外部执行器、裁判与 Core 启动恢复、Context、日志、索引、提交、内存磁盘增长、积压。区分标价与账单，裁判和 Provider 故障不计入 Core。
4. 待决表关联证据与 WP02 取舍。LongMemEval 新证据记录接入时间、版本与影响，结束后链接承接 issue。
5. 无旧库修复、完整重测或全状态穷举前置。
