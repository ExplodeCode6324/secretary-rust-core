# WP05 · 包 0 接口与首演边界

[English](interfaces.en.md) · [方案](plan.zh-CN.md) · [用例](cases.zh-CN.md) · [复核条件](record.zh-CN.md) · [路由](route.zh-CN.md)

Master 于 2026-12-24 批准实施与两项决定，指定 OpenCode API 和 DeepSeek Flash。[路由增量](route.zh-CN.md)统一替代原方案及用例 §4.2、§4.3 a31–a35、§7 中直连 Messages 的协议、能力、流和计量判据。授权只含一次能力查询和首演至多一次生成。能力缺证拒发，禁换路和补发。采用宿主见证的 SIGKILL，物理断电未测。

## 已冻结的接口

基于 `76b9bc4` 和 [Call 合同](../../architecture/modules/provider.zh-CN.md) 拆分 [共享类型](../../../src/call.rs)。以下为实施契约，包 0 尚未交付运行行为。

- **1A** 实现存储端口 `CallPort`。同域当前输入和历史经原件、角色、来源与传递权限核验后解析。宿主用当前输入来源、Main、步号 0 和代次 0 绑定首槽。准备、意图、保存分别同笔安装事件、依据和回执。意图与尝试和扣次同笔，只有新提交可返回派发数据。再次查键不能取得许可。受限帧与可见输出分存，普通日志、备份和原件读取不授予帧权限。
- **1B** 负责协议、预算和传输。由 `provider::encode` 冻结实发体，`provider::inspect` 独立反解角色、工具、半开字节区间与稳定历史末端。保留预算方法、长度和摘要。只有 `SendPermit::send` 可消费绑定的目标、尝试和字节。生产只向 `https://opencode.ai` 的 `GET /inference/v1/models` 和 `POST /inference/openai/v1/chat/completions` 两条精确路径送认证，均校验证书和主机名，禁重定向及自动重试。P1 查询独立于生成，不经 `SendPermit`、不扣生成次数。测试构建以合成凭据和本机受控端口覆盖两条路径。传输线程不持写连接，发送前再验许可对应队列和锁。认证不入证据。
- **1C** 接宿主、队列与 normal 观测。先由 `Store` 记录输入和闭合历史，释放后经 `Queue` 的 `Calls` 端口依次执行 `prepare_call`、`begin_send`、队外派发、`finish_call`。以 `call_snapshot` 与 `saved_output` 分别核状态和获权输出。持久时刻为 UTC 毫秒，装配和意图事务内分别检查当前时间，耗时另用单调时钟。远端未明仅隔离原尝试。本地提交未明停写故障域，冷开由 `Handle::reconcile_call` 按原主体、命令键和槽查证，禁止借普通追加恢复逻辑重入。
- **1T** 由 Claude Code 在 `tests/` 独立编写，按[已冻结名册](cases.zh-CN.md)经[路由增量](route.zh-CN.md)替换后的判据执行 K0 与 K1，4T、包 5 与复核沿用同一口径。沿用 [CI 分组](../../../.github/workflows/rust.yml)及逐文件登记校验，普通用例入库测试，压力与失锁单独串行，真实试验仅显式授权后手工启动。测试构建经现有同步观察点在准备、意图、保存各次提交前后留证。C2 复用意图与保存四个切点，受控端到达数依次为 0、0、1、1。同步点不可代做判断。

## 首演至终验

1A 同步升级活动标记、库、清单、离线说明与校验，唯一可写组合为 `2/2/1/2/2`，清单为 `whole-v2`。v1 仅可检查标记，禁止迁移和混版。保持不含 Call 的旧备份回归。4S 证明完整闭包、权限、回收与修复前，对含 Call 记录或引用的域拒绝备份与回收。

在首演提交标记以下真实路径和依赖，包 5 逐项核对。

| 边界 | 核对对象 |
|---|---|
| 宿主与存储 | `queue.rs` 与 `call/host.rs` 的授权、事务调用和许可签发，`sqlite/call.rs` 的 `resolve_call`、`prepare_call_tx`、`begin_send_tx`、`finish_call_tx` |
| 实发与计量 | `call/provider.rs` 的能力、编码、反解、预算、SSE 终止及逐指标用量，`call/transport.rs` 的 `SendPermit::send`、目标、认证隔离和流式接收，锁定依赖和实用配置 |
| 两次冷开 | `Store::open`、`Queue::open`、`sqlite::open`、`backup::validate`、`marker.rs`、`schema.sql`、对象读取、`src/call.rs` 与 `call/host.rs` 的 `call_snapshot` 和 `saved_output`，步 8 核两次重开的 `normal` 白名单及零新增效果 |

1A–1C 尽量在首演前完成上述路径。4C 后续披露用原保存结果，不可逆撤回仅在独立受控域，覆盖用例步 12 的独立副本措辞。零新增意图、尝试、扣次和出站。4A、4B、4S 若改变真实路径或无法证明等价，终验很可能需另请一次实发授权。

包 0 仅做接口编译。初次 shell 缺少工具路径，补入 Cargo 工具目录后 `cargo check --locked --offline` 通过，有接口尚未接线的未使用代码警告。产品测试与真实请求未执行。

**增量回审时待对齐。** 实发前核实宿主 P1 认证采集、原始摘要绑定与截止来源，受控验证两条传输路径、能力覆盖和时效边界。检查小请求预算及关思考偏差，补验跨帧未命中数、一致性、缺项、缓存写入不支持及空内容不得通过首演。以冻结候选的执行证据验收，接口或解析器存在不能代替验证。
