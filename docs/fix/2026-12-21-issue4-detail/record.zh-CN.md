# WP02 v2 · 详细设计与核对记录

[English](record.en.md) · [计划](plan.zh-CN.md) · [架构](../../architecture/README.md) · [初稿证据](../2026-12-21-issue4-wp02/record.zh-CN.md) · [#4][i] · [PR #8][p]

2026-12-21 香港。ExplodeCode6324/secretary-rust-core，codex/issue4-wp02-architecture → main a3856e8678c4ed6a3eddd6d46796f1b7e41c2065。Master 认为 517cde48cea815d99056b0148d288b00c165b5b7 过于简略，批准按决策、系统、模块、合同重写，明确模型感知裁剪并授权决定事项命名。沿用 docs/architecture 例外。第一版的复核不延伸到第二版。详细设计首次提交 7980380ef5375345cca8debb2b998e5be812c382。

## 执行与边界

- GitHub 读取 #4 和 PR #8，git fetch origin main、git rev-parse 和 gh pr view 核对版本。复用前轮同批归档核验，不再复制原件。git show 与 git diff 重查两版 main-tools.ts、instructions.ts 和状态目录。旧工具同名不等于行为相同。先前 shell 把变量后的冒号误作修饰符，改用带花括号的 SHA。未重新评分或接触在途实验。
- Claude Code 计划首审 CHANGES_REQUIRED，补 WP01 §3 各行、降级进入和解除、混合强裁禁止及安全退出不足的恢复。双语回审 PASS。采纳文件层级措辞建议。按 Main 样板和统一工具合同，三个子代理交付历史与窗口、事项与知识、任务与执行。Codex 编写其余模块及系统和公共合同并整合。保留既有本地工作流修改和 Finder 文件。
- D07 选择 conscious 名称，Items 保持独立耐久，Board 可选。D03 将第三方发送交 Task，保留本地通知。D06 让模型直接看见当次裁剪与仍缺的历史。旧综合章节移入对应规格，旧工作记录仅改链接。未实现 Rust，未验证真实模型能否正确执行指令。

## 规格验收

| #4 决定 | 主要核对点 |
|---|---|
| 1、2、9 | 依赖、权威表、设置、Log、离线还原。N01、N02、N07、N10、N18 |
| 3、4、7、10 | 请求 100–102、校验、模型提示、来源、纠正与看板故障。N03–N05、N09、N14、N15、N17 |
| 5、6、11 | 等待、控制、派发、授权、占用与释放。N06–N08、N11–N13、N16、N18 |
| 8 | 最小客户端、直接管理入口、健康与计量。N08、N10、N11、N14 |

Python 按两版源码核对旧工具 16 项、规则 26 条、8 类状态机 44 个状态；核 27 对规格、16 条决定、14 个 Main 工具、8 个内置 Task 工具、N01–N18 和 T01–T14。检查相对路径、固定 blob、代码块、JSON、数字、标题、表格、隐私标记和 git diff --check。逐章对照术语与行为，按 WP01 §3 核预算与恢复、退出、路由与回执、用量与分页、检索与实发绑定、性能测量。属于文档检查和路径推演，所有业务断言仍待 WP03 实测。

独立复核对准提交，最终交付版本及回审结论回链 [PR #8][p] 和 [#4][i]。仅交 Master 讨论，未授权合并、部署或关单。

[i]: https://github.com/ExplodeCode6324/secretary-rust-core/issues/4
[p]: https://github.com/ExplodeCode6324/secretary-rust-core/pull/8

## 候选复核

Claude Code 对 75a82cbae632638efb414e234c916fd3a923e73d 给出 CHANGES_REQUIRED。N12 仅描述停放，缺失额度所有者、跨重启计数和授权续办路径。对应 WP01 第 19 臂，补充 Main、Execution、Maintenance 的持久扣减、可授权主体、原步骤恢复与重复授权检查。区分单次调用重试上限和跨调用额度，补齐维护后继作业规则。

首次推送遇到 HTTP/2 传输错误。经 GitHub Git Data API 逐笔核对父提交、树与提交 ID，非强制快进原草稿分支。

Claude Code 全量回审 06521b451bc45afba41642179663bd65edf8e349，核对 #4、WP01 §3、Master 要求、首审意见和双语全文，确认额度阻断已解，结论 PASS_PENDING_CI。复核摘要的 67 是相对初稿的差异统计，实际送入的是相对 main 的 63 个文件全文。已核 main 无必需检查、Actions 工作流为零、候选无检查项。采纳三项非阻断建议，Main 明示多个依赖及槽位等待，Allowance 补前驱，Settings 明示默认关闭的预授权和应用服务的命令职责。增量另送复核，准确提交及结论见 [PR #8][p]。
