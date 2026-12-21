# 项目许可与主复核流程

Master 指定 secretary-rust-core 采用 MITNC-1.0，先 Claude Code 参考复核，再由本地 agy 独立判断并逐条综合。分支 codex/mitnc-review-policy，目标 main，起点 a3856e8678c4ed6a3eddd6d46796f1b7e41c2065。独立于 PR #8，建 PR 后等待 Master 终审，不改产品架构、不合并此 PR。

1. 许可包在根目录加入 [MITNC-1.0 原版][lic]，版权行仅将 The Shop 替换为 secretary-rust-core contributors，保留 Copyright (c) 2026。README 双语回链 LICENSE，核对上游固定提交、正文逐字一致及现有许可声明。
2. 流程包与许可包互不改写，可并行。更新 AGENTS.md、workflows/agent-registry.md 和 workflows/review.md。核对 Claude 意见只作参考、agy 先独立后综合、报告逐项给证据和分歧理由、增量回审、Master 终审与合并授权。按公开基线编辑，保留本地非公开覆盖。
3. 合并检查两包的双语、引用、隐私和 git diff，写入 docs/fix。计划与候选均先 Claude 再 agy，先留独立判断再提供 Claude 意见。实际提交版本和完整报告随 PR 留存。问题以追加提交修正。仅文档，无运行数据恢复或模型实验。

[lic]: https://github.com/the-shop/mitnc/blob/c60939f0d38bcd3368c16680de33d2cf96adb87a/LICENSE
