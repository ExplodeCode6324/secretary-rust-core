# WP02 v6 · 主复核修订与运行日志

[English](plan.en.md) · [#4][i] · [PR #8][p] · [主复核][r]

secretary-rust-core，codex/issue4-wp02-architecture 从 92c59905df4ca17905aaaca5dd979edd2b5ef3f9 接续，目标 main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065。Master 确认 B1–B5 修订，指定纯读一律免逐次批准、强裁整理后解除、放宽单次启动内告警阈值及正常与 fixture 分级日志。只更新 docs/architecture 和 docs/fix，复核通过后合并 #8 并清理其分支。#9 等待独立终审。

## 分工与验收

以下四包按文件分开可并行，最后统一接口与引用。每包补中英文条件、边界、失败、重启与解除场景。

1. Main、Task、Notification 与派发用例。按范围自动核结创建输入与无关自由文本，定义模型不可用时的保守阻断与解除，既有更正与不确定项保留。冻结授权分项和机会，验证并发、换键、重述及明确追加。
2. Context、分段维护、软重置和基础用例。强裁待整理区间持久化，独立于原文是否临时装入。按提交计次，初设每次启动 10 次提醒、20 次建议停机维护，可配且不自动停机。覆盖撤回、局部失败和停用语义能力。
3. Action、Runtime、Executor、Settings 与操作用例。授权范围内纯读免批，每页重验。事务外读无副作用才可安全重试。相对时长换算实例截止时刻。
4. 合同、字段、客户端与日志。分离会话投题、管理和只读权限。普通日志脱敏，fixture 提供获权模型输出，区分实返、工具和公开回答。Detail 含来源依赖和范围，对外隐藏 detail_seq，用不透明身份去重。来源撤回、去重、背压、终端及无读者路径可验。统一决策、不变量、摘要表及其他复核意见。
   两种模式均逐卷限 16 MiB，写前按大小、UTC 日界和启动轮转。超大项分片，跨卷续读。Master 管理容量，不做总量淘汰、过期清理、自动删除或覆盖。验证中断、缺卷与磁盘写满时的告警和缺口。

核对 #4、#5、审查原文、全部变动、双语、编号、链接、Mermaid、旧版映射及 git diff --check。Claude Code 先参考复核，agy 独立留存判断后综合。纠错追加提交并增量回审。只验设计，产品与真实模型未测，不操作实例。

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8
[r]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8#issuecomment-7912340964
