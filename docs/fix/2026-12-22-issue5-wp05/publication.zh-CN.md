# #5 · WP05 发布稿

[English](publication.en.md) · [记录](record.zh-CN.md)

**仅排期，未发布。** Master 终审、合并与发布授权后重查 main 和重复单。M 为核实过的合入 SHA，I 为实际新单链接。将下面两份新单小节合成双语正文，相对路径换为 M 下完整 GitHub 链接。未绑定不发布。保存原文，操作前查并发，失败从已回读步骤继续。

## 新单 · WP05 一个真实 Provider 与可恢复的模型调用

[#2](https://github.com/ExplodeCode6324/secretary-rust-core/issues/2) · [#5](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5) · [WP04 #12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12) · M · [分工与排期](../../architecture/acceptance/index.zh-CN.md) · [清单](../../architecture/acceptance/decisions/WP05.zh-CN.md) · [归属](../../architecture/acceptance/routes.md)

#12 A/B 接口、重开、原件和分页通过后接入，验收还需 C。产品 NOT_TESTED。

- [ ] 分别登记功能实现者和测试执行者。已定设计优先独立分派，测试方先冻结预期、故障和恢复，再写用例，接口稳定后对同一候选实跑。未分开说明实际分工和缺口。双方均不兼任独立复核。
- [ ] 接通一个真实 Provider 并保留能力扩展点。以真实存储、适配器和受控对端核断点后，优先演示 a01，一次真实流式保存后冷开复用。核实际请求、逻辑调用、发送意图、尝试、成功原件、可见输出、原生停止和可得用量。接收端次数缺独立证明时记 UNKNOWN。
- [ ] 按 A、D 演练未派发、已派发未获完整响应、取消、明确拒绝、限次退避、断流、核查、到期与续办。禁 SDK 暗重试。不明只查原尝试。保存成功前不驱动工具，截断不执行。用量、模型版本、外部成本缺证不补零，不改变业务结果。
- [ ] 按 B 区分原生与配置上限、估算与实耗、输出和推理预留。按 v7 从冻结实发体反解稳定前缀、动态区、受信位置和工具配对，核许可前失配拒发。逐项对账请求、估算、用量和原生缓存。
- [ ] 按字段、配对表和实际源码逐句核条件，另跑 C 六条系统路径。交候选 SHA、配置、测试名、命令、私有证据引用、首错、恢复和缺测。验证 normal 与获权 fixture 分界、无关调用进展、失写停发与修复。失败时隔离副本，保留权威状态和原件，恢复后按原键核查。
- [ ] WP06 接真实轮、角色额度、设置、工具与发布。WP07 接客户端和完整恢复。按归属移交未接入部分。此单不执行工具或量化记忆，不迁移旧数据。

## 回读后再更新

1. 核 I 的范围与链接。#2 正式区追加「[I] — WP05 · 一个真实 Provider 与可恢复的模型调用。[验收](../../architecture/acceptance/decisions/WP05.zh-CN.md)」。WP01–04 改 WP01–05，待拆起点改 WP06。仅移除 WP05 待拆索引项和详情，依赖行保留并链接 I，保留 A/B 接入、C 验收。当前验收入口改用 M。
2. 核 #2 后在 #5 当前交付区补「WP05 [I] 已拆出，[逐判断](../../architecture/acceptance/decisions/WP05.zh-CN.md)与[系统测试](../../architecture/acceptance/decisions/WP05-C.zh-CN.md)可用。产品 NOT_TESTED。WP06–15 分批定版。」替换原待拆范围，当前排期链接改用 M。保留 #12、历史、未满足项和开放状态。
3. 逐页比对正文、SHA、依赖与勾选。独立 benchmark 两单不动，不自动指派。下一批先审 WP06 的独立循环和三条首试，再审 WP07 的 M1。
