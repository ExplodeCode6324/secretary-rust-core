# MITNC 与主复核流程记录

[English](record.en.md) · [计划](plan.zh-CN.md) · [本分支 PR][pr]

Master 要求变更项目许可和复核顺序，单独开 PR 等待终审。基线 a3856e8678c4ed6a3eddd6d46796f1b7e41c2065，目标 main。基线无 LICENSE、Cargo.toml 或 README 许可声明。新增 [LICENSE](../../../LICENSE) 与双语 README 入口。上游 the-shop/mitnc 固定版本见计划，按字节比对只替换版权方 The Shop 为 secretary-rust-core contributors，保留 Copyright (c) 2026。

Claude Code 计划初审 CHANGES_REQUIRED，agy 独立审查后综合裁定 PASS_PENDING_CI。不存在待移除的旧许可或包字段。采纳记录与报告分离的建议，补全英文的文件互斥说明。AGENTS.md 作入口，注册表指定角色，review.md 规定先隔离参考意见、留存独立判断、再综合裁定。三份均为中英同文件。

从公开基线独立检出，未引入本机专用覆盖。核对上游差异、相对链接、表格、双语职责、路径与 git diff --check。仅许可与工程文档，无产品测试或部署。准确候选和两阶段复核报告随 [PR][pr] 留存。未授权合并。

[pr]: https://github.com/ExplodeCode6324/secretary-rust-core/pulls?q=is%3Apr+head%3Acodex%2Fmitnc-review-policy
