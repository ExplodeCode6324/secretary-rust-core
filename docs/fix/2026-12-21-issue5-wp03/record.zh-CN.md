# WP03 · 计划复核记录

[English](record.en.md) · [送审方案](plan.zh-CN.md) · [#5](https://github.com/ExplodeCode6324/secretary-rust-core/issues/5) · [v7 处置](../2026-12-21-issue4-supplement/record.zh-CN.md) · [前序复核](https://github.com/ExplodeCode6324/secretary-rust-core/pull/10#issuecomment-7917565809)

香港时间 2026-12-21 领取，22 日复核。ExplodeCode6324/secretary-rust-core，codex/issue5-wp03 → main。远端与本地起点 c6eac53f4cb907c0a6ec4181c0322274a1a25fae，git rev-parse 核实与 3189a05 同树 63104d0。#5 已分配给 ExplodeCode6324。按 Master 要求先交方案，未建 PR。

## 证据与范围

- 先读临时交接，再核 #2、#5 正文和四条评论，benchmark #10/#11 及 v7。已将先行顺序、17 项处置、v6 与 v7 来源、试用、分权、接续与晚到证据的去向写入[计划](plan.zh-CN.md)、[工作项](issues.zh-CN.md)、[追溯](trace.zh-CN.md)及[排期](routes.md)。完整 Main 14 工具、首试 5 工具，非首批字段在各自实施前补，改架构先交 Master。既有合并授权不覆盖本轮。
- 主代理安排计划与工作项，独立子代理分别拟存储、首试和追溯样板。主代理核对并整合。git fetch origin main 成功。后续 git ls-remote 遇 HTTP/2 帧错误，HTTP/1.1 重试为空回复。GitHub 接口复查 main 未变，四张工作项正文未变，#5 仍开放。未改网络配置。
- 两轮以 git archive 隔离送审，同轮同材料，附 Issue 快照、git diff --stat、检查结果及增量差异。git diff --check 通过。用本地 Python 比较 v7 中英每个验收 ID 及目标行、排期、链接、双语表行数和标识、26 条旧规则、D01–D18、N01–N24、WP01 各组来源。284 族，568 处双语原行定位一致，另列三条试用。复核了低水位 5 × 5 × 2 和 UTF-8 600 字节样本。非实测。main 无必需检查，仓库未建 Rust 测试入口。

## 两次复核

1. 9a8e1705e02b1e4224853acdd3d99c5fe302322d。Claude Code Opus 5.5 读英文正文和部分中文、抽查排期，给出 10 项参考。agy 首次命令工具受限，空回复未计结论，另启只读会话。Gemini Neon XHigh 核 12 个变更文件与相关 v7 合同、调用及证据，先存独立判断，再逐条综合为 CHANGES_REQUIRED。采纳分批交付、唯一入口、双检查点与迁移核对。纠正参考意见中 A3 起点和 FX-34 阶段，A3-16/17 在 05，慢观察者在 07。XG-04 承接规则 15 的接管部分。
2. 80682c4ca776ed790054dee875175ba4c9669236。修订 11 份计划文件。分开合前定稿与合后发布，校正 04–06 层次、Index 与 M4 联调，明确 ID 归属、原键核查及两类分母。Claude Code Opus 5.5 检查增量与相关入口。新会话 agy Gemini Neon High 核双语差异及受影响结论，先存独立判断，再核参考意见。两轮原始报告与首次失败仅留私有工作区。

**综合结论为 PASS_PENDING_CI，适用必需 CI 为空，交 Master 看方案。** 首轮与本轮综合报告 SHA-256 前缀分别为 60b0dfb3e0fdf32f 与 1561966c10d4e584。两轮先存独立意见再提供 Claude 意见。本轮核对 11 份变动文档、v7 相关合同与受影响用例，确认首轮四类阻塞已解除。送审包校验 180 处本地链接（含记录索引）。复核者按归档核对，未自行运行校验命令或重查远端，也未对 284 族逐行重审。

## 已接受的定版注意事项

agy 核实 Claude 列出的八项修复，七条非阻塞意见中 1、3、6、7 采纳，2、4、5 部分采纳。以下按批落实，保留送审稿原貌。

- 04 只等 #5 对应部分，存储样板第 9 行的“定版”限于该部分。04 只验存储层短读，07 才验完整客户端。05 接入可与 04 C 并行，验收仍须 C 的日志和权限证据。06 英文明确仅核未知调用和本地提交。
- 公共 index 保留 WP 级导航，逐族归属用一份双语 routes 防止双份漂移。更新原验收总则时明确换键只测隔离新请求，结果未知严禁换键补发。
- [Action](../../architecture/modules/action.zh-CN.md) 的 Approval 共五态，过期、撤销、失配均是 Invalidated 的原因。混合判断的三组独立对和扩展变体分母分开报。命名按计划九个结构化字段映射，C 为受控、L 为真实。排期页概述不作解析规则，名称只查重，不从下划线反推字段。
- 未开始逐句清单定版或 Rust 分支验证。后续 Issue 仅为拟稿，未改父页或 benchmark。所有在线试用、性能、恢复及部署均 NOT_TESTED。临时交接使用完按其说明删除，仅清理其专属忽略行，保留原始证据和工作流本地覆盖。
