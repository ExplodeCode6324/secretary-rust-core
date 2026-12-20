# WP01 执行、验证与复核

[计划](plan.zh-CN.md) · [统一报告](../../audit/README.md) · [English](record.en.md) · [#3](https://github.com/ExplodeCode6324/secretary-rust-core/issues/3)

2026-12-20，Master 在本轮对话指定“本次issue中要求的输出放在docs/audit下面，由我来做裁决”。secretary-rust-core 的 codex/issue3-wp01-audit 从 main 的 d7749d52f73160d76e0ddd8439f107879229384c 建立，目标 main。GitHub 已领取。已有 workflows 两处修改及 Finder 文件不纳入。仅提交报告、两表、隔离探针记录及工作流要求的双语记录和索引。

## 计划和分工

Claude Code 独立文本复核。首次调用仅输出工具意图，参数修正后取得有效复核。R1 CHANGES_REQUIRED，补文件范围、验收清单、归因与回链责任。R2 CHANGES_REQUIRED，增加封存、源码可达、历史原因三层证据与所有专项核查顺序。R3 PASS，采纳日期和实际 SHA 说明。复核未替代实际查库。Codex 子代理分别完成 A、X01–05、C 及主报告英译，主代理校验归档、复算 B、整合并核查。未调用在途实验、改动旧库或重发模型及评分请求。

## 可复核的路径

1. 用 git fetch、git ls-remote、git log -1 --format='%H %T'、git merge-base、git archive、git diff 和 git show 定位主报告版本。旧 main 实际回读为 6b12f72597a1ca78cfd7f071fb059225f49cfe5e。本地 Benchmark 原检出缺发布对象，另行克隆，核对正式批的七份检出与发布树。公开证据目录两份清单均用 shasum -a 256 -c 通过。以下私有定位仅用批次和摘要，不发布原件。
2. 正式批 b8-20261216-021909-7766cead，objects.tar.gz SHA-256 为 80a0bb7a2efd4628920785b9795779b0511f5d83d9029baa7699db9bcb6bba4d。独立回执一致。审阅并校验恢复脚本后运行 python3 -B restore.py ORIGINAL_BATCH_ROOT NEW_PRIVATE_DIR，269306 对象、280441 成员全部通过原摘要。按 manifest 路径逐一核 seal 成员集合、长度与摘要，父链以 frozen 摘要起算，426 份 head 共 65644 事件。216 个工作 end 与验据和 seal 相符，810 行。G/replay.py 的临时副本首次路径错误，校正归档根和冻结 summary 源码位置后，216 臂复算与 final、匿名分类一致，798 行分支内。
3. 临时 Python 3.9.6 核查使用 G/lib.py 的 events、blob、storepack。对最后 Session、原生调用、退出作业和实际消息按 B01–04 关联，生成两张匿名 CSV。native-store 没有全部响应对象，改用完整 CAS。294 条原 SSE 在 Node 22.22.0 下用冻结 providerUsage(new Response(bytes)) 逐条深比较。B06 由原冻结检出的纯函数离线重建，输入为已校验时间线、引用、回执及其请求体，未重新认证整套隔离环境。X01–05 的首页初查误用转义字符串，改用解码工具正文后再对全文前缀、标记和裁判事件核验。
4. 第 0 次另查 20261210 的 issue122-stage-e-artifacts-and-exports，清单 f843fe43ebeb9e60294da91a6f8bd0b363b38ef0a8561f9476143acf5844f3a8，压缩包 f30476f9d3f171a880cdedb669054085a1508f4a797e7e5d5d7718d748db811d。逐项校验 424891 个清单条目，复核主批、补评、补跑中的 218、218、8 份 v2 seal（含重复执行材料），按 run.id 替换后再复算 B05。先前 #8 调试历史包 a1be79a4b559d4481dbbdf6c581b16bb52af00c6521fb226314702685f677e83 另核 139333 个对象和 151 份不同 seal，仅作来源核对。B11 使用稳定回执，挂载目录不可列举时通过私有归档服务器的只读命令核对。
5. P01–04 由回执、原生库和正式表复算。P05 在隔离目录按锁文件做最小测量，首错、脚本和 542 条合成数值见[性能章](../../audit/performance.zh-CN.md)。不对 Rust、长期负载或线上恢复作性能断言。

## 候选

整合检查覆盖 #3 的 A/B/C、四项交付和十条统计口径，核对引用及中英文数字、表格和结论。分支候选交独立复核与 Master 终审，未授权合并、关单或部署。

[草稿 PR #7](https://github.com/ExplodeCode6324/secretary-rust-core/pull/7) 指向 main。Claude Code 对 463725d936052ef8c8bd34e17a791ec669b29e8e 的完整双语文档、两表及探针复算输出给出 CHANGES_REQUIRED。复核者未接触私有原文。已采纳 5 项意见，补状态、版本和责任索引，按臂逐行解释 57 与 54 的差额，附两批绑定样本原判，移除私有主机代称，明确 S 的维护开销分母，统一英文来源链接。Git 推送遇到 TLS 错误，改用 GitHub Git Data API 校验同树同提交后更新本分支。最终候选与回审结论以 PR 和 #3 的固定提交回链为准。无适用的 Rust 编译入口，草稿初查无 CI 检查项。
