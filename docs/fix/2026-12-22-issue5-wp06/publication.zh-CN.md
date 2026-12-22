# #5 · WP06 正式单与追踪页拟稿

[English](publication.en.md) · [记录](record.zh-CN.md)

仅排期，未发布。获终审、合并和发布授权后，核 main 的合入 SHA 为 M，查重、保存现有 #2 与 #5。将以下双语新单小节合成正文，替换 M，相对路径换为 M 下完整 GitHub 链接。未核实不发布。I 为实际新单链接。每步前查并发，失败从已回读步骤继续。

## 新单 · WP06 独立 Runtime 与 Main 三条文本首试

[#2](https://github.com/ExplodeCode6324/secretary-rust-core/issues/2) · [#5](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5) · [WP04 #12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12) · [WP05 #14](https://github.com/ExplodeCode6324/secretary-rust-core/issues/14) · M · [清单](../../architecture/acceptance/decisions/WP06.zh-CN.md) · [试用](../../architecture/acceptance/decisions/WP06-D.zh-CN.md) · [归属](../../architecture/acceptance/routes.md)

依赖 WP04 存储、权限与观测和 WP05 真实调用与恢复。全部 NOT_TESTED。每个交付点可单独复核。

- [ ] 登记实现与测试负责人。优先分派独立测试执行 agent，按冻结合同先写预期和反例，接口稳定后在同一候选补齐源码逐条件与整系统测试。未能分派记录原因和缺口。两人均不兼任独立复核者。
- [ ] 先交 a51。独立原生循环接真实模型与无害实际工具，经受控回放再实试。保存工具定义、冻结调用、结果、流式草稿和正式结论。核实际调用、读页、配对、下一实发体和角色验收。Runtime 经角色与 Context 接口推进，持久位置归所有者，不引入 Main 策略、调度器或高级语义依赖。
- [ ] 接最小 Settings、Context、Main、Work、本地通知和只读诊断。在单槽、隔离域经正常文本入口和五工具逐条交付 d01 更正与禁令回读、d02 超窗让槽及同轮重拟、d03 本地唯一提醒。每条单报 normal、获权 fixture、真实试用与受控故障。冻结长历史对比两份实际请求，验共同前缀、动态受信状态、工具顺序、预算及原生计量。单验首次承诺批准与已有承诺汇报。
- [ ] 工具执行前持久化身份与记录。分别中断请求保存、工具派发、结果提交和发布，按原键查证。复用已知结果，未明只核查，不重发、不复造许可。保持组和来源可恢复，支持受控引用与逐页核权。核纯读两档免批、写入按绑定与现权审批、失权和失写保护。恢复后验实际推进。
- [ ] 以真实角色入口验引导、取消、等待答复与继续。区分控制受理、交付或进入请求、确认处置。核已完成结果、未决依赖、额外输入不抢答、轮次公平、共享驻留与重启。交候选 SHA、命令、逐句条件对、系统路径、私有证据引用、首错、恢复和缺测。隔离失败域，先只读核实，再按已证状态恢复。
- [ ] WP07 收完整 M1、双客户端、还原和最小桥接。任务、外效许可、占用和 action.verify 留 WP08 起。此单不启动 benchmark，不量化记忆，不迁移或部署。

## 发布后依次回读

1. 回读 I 后在 #2 正式区追加「[I] — WP06 · 独立 Runtime 与 Main 三条文本首试。[验收](../../architecture/acceptance/decisions/WP06.zh-CN.md)」。将 WP01–05 改 WP01–06，待拆起点改 WP07。只删待拆 WP06 索引项和详情，保留依赖行并链接 I，当前验收链接更新到 M。
2. 回读 #2 后在 #5 当前交付区将待拆范围改为「WP06 [I] 已拆出，[逐判断](../../architecture/acceptance/decisions/WP06.zh-CN.md)与[系统试用](../../architecture/acceptance/decisions/WP06-D.zh-CN.md)可用。产品 NOT_TESTED。WP07–15 分批定版，本单保持开放。」更新当前排期链接到 M，保留历史交付、未满足条件与跨仓边界。
3. 比对实际链接、勾选和正文。不开工、不指派，B01、B02 不动。下一批按 WP07 的 M1 排期复核。
