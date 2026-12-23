# WP05 · 保存一次真实响应，重开两次都不重发

[English](plan.en.md) · [独立测试预期](cases.zh-CN.md) · [#14](https://github.com/ExplodeCode6324/secretary-rust-core/issues/14) · [字段归属](https://github.com/ExplodeCode6324/secretary-rust-core/issues/14#issuecomment-7979433521) · [WP04 交接](https://github.com/ExplodeCode6324/secretary-rust-core/issues/14#issuecomment-7989592926)

**待复核方案，产品 NOT_TESTED。** ExplodeCode6324/secretary-rust-core，`codex/issue14-wp05-provider` → `main`，基线 `be9e3276d954d23bc32a1ebc5d7506cc7112022c`。Master 指定 Codex 只调度、验收，先审方案。本阶段不改程序、不发模型请求。

## 先交付什么

先用真实 Store、同一个生产适配器和受控接收端证明三个结果。许可前阻断时出站为零，意图已提交而结果不明时只能核查原尝试，成功已保存时只能复用。随后立即单独交付 **a01**，无需等工具循环或余下矩阵。一次无工具短问，流式成功保存后、解释和交付前停进程。两次独立冷开均按原槽读回同一请求、尝试、响应原件和可见输出。实发与扣次各一，复用增量均零。

**请 Master 审定两项。**

1. 批准实施并使用隔离开发凭据，先查一次模型能力，再按下文条件向 DeepSeek Flash 后继发至多 **1 次生成请求**。合成闭合历史加短问、无工具、`thinking.type=disabled`、`max_tokens=128`、`stream=true`、`retry_limit=0`。能力查询不计生成，分别留证。授权限包 3 的首演提交，不自动换模型、协议或补发。若包 4/5 改变首演真实链或无法证明等价，另请 Master 授权在最终候选重跑一次。若只批受控部分，真实路径保留 NOT_TESTED。
2. 建议 #14 以宿主见证切点、SIGKILL 和冷开验进程中断。物理断电另列 NOT_TESTED。[#12 决定](../2026-12-22-issue12-wp04/record.zh-CN.md)只适用于该单。若保留 [T02-02](../../architecture/acceptance/foundation.zh-CN.md) 的断电要求，须有获准的隔离设备、介质同步、断电和重启证据，缺证时相关验收仍待补。

## 依据与接入点

从 [#14 引用版](https://github.com/ExplodeCode6324/secretary-rust-core/tree/053c49e1215ea3330c5773de68d70796cb2ba7db/docs/architecture/acceptance/decisions) 对到基线。[WP05](../../architecture/acceptance/decisions/WP05.zh-CN.md) 已按[现行分层测试](../../../workflows/testing.md)更新，A–D、字段与配对数据仍作风险索引。按[归属](../../architecture/acceptance/routes.md)覆盖 24 族首验，接续 T01-12/13、FX-19，每个新增模块复验 FX-07/08/09/16/21。[#12](https://github.com/ExplodeCode6324/secretary-rust-core/issues/12) 的 A/B 提交、重开、原件与分页及 C 日志、权限已随 [#28](https://github.com/ExplodeCode6324/secretary-rust-core/pull/28) 合入，[合并后 CI](https://github.com/ExplodeCode6324/secretary-rust-core/actions/runs/51311713237) 成功。按 [WP04 最终记录](../2026-12-22-issue12-wp04/record.zh-CN.md)，6741/6742 初读与续读、7720 轮转与停机已补验。三项耦合子作用及 b16.1 的独立影响仍为 UNKNOWN，归原单。改变相关路径时重审。它们提供接入基础，真实派发、调用恢复与 [f111](../2026-12-22-issue12-wp04/testing-map.md) 尚待本单证明。

### 包 0 冻结的接口

- **输入与请求。** 在 [Store 与认证句柄](../../../src/application.rs) 后接入 [Call 端口与字段](../../architecture/contracts/fields-runtime.zh-CN.md)。宿主用 `record_input` 落合成历史问题，用 [Store::append_events](../../../src/log.rs) 以 `Author::Model` 追加关联的合成回答，再用 `record_input`、`Handle::input` 绑定当前问题。合成历史标明来历，不计模型实返。最小 `RequestPlan` 只消费同域合法原件引用、修订、区间、顺序和宿主当前受信状态。逐段核 WireSpan，不维护第二份驻留、裁剪或历史权威。正式 Context 归 #16。按已认证身份、现权、配置和持久步骤绑定角色、路由、所有者、序号、代次和命令键。模型只填必要业务内容，正文、同文标签与外来 JSON 均不能赋权、冒充引用或批准重试。
- **唯一权威。** [Call](../../architecture/modules/provider.zh-CN.md) 决定槽、许可、尝试和恢复，Provider 只映射协议。保留 [record_call](../../../src/log/original.rs) 公开原件接口。仅复用校验和引用逻辑，`prepare` 在同一 [UnitOfWork](../../architecture/system/dependencies.zh-CN.md) 事务安装 `Request.wire` 引用与 `Call.Prepared`，不另调原件提交。冷开复用只查 Call 槽，不经 `Handle::call`。最小宿主所有者经生产入口核验隔离域、输入、主体、修订、时限和有限次数，负责授权与扣次。Call 只持授权与余额依据，不自授或续额。
- **并发与故障。** 扩展 [Queue](../../../src/queue.rs) 的类型化 Call 命令与回执查询，单写线程独占 Store，禁止跨线程共享句柄或写连接。确认意图提交后，单向移交不可复制或序列化的 `SendPermit` 和已核字节给受限传输线程。消费前核派发仍开放且域锁有效。移交失败或许可遗失也不得重造。网络等待在队列和事务外，结果回队重验尝试和修订。等待票据超时只说明调用方未获结果，先查原键。
  - a12 本地提交未明时按原主体、键和意图绑定 `pending` 与持久 `dir.hold`，停写停发，退出故障队列并隔离连接。仅健康域 e 验进展。冷开走 Call 专用核查，禁用普通追加的 `Handle::recover`。无法落下停写标记也须保留原命令和未明边界，不能因重开成功或缺标记解禁。原键查清本地提交后才解除对应阻断，外部效果另核。
  - 意图已确认、仅外部结果不明时，`Sending → Uncertain` 只隔离原尝试及依赖，同域 B/U 和查询继续。
- **观测与传输。** [Trace](../../../src/trace/view.rs) 在宿主登记的连接下按能力分别保存授权和修订。只读与输出须同域、主体、会话、范围及连接，独立签发、独立撤回，任一失效即废止关联视图。仅输出权不能观察。只引入必要的低层 HTTP/TLS 依赖，校验证书与固定目标，限制等待和帧大小。以 [d04](../../../tests/unit/tests_static.rs) 限定网络仅在传输适配器，SQL 仅在存储适配器，[Cargo.toml](../../../Cargo.toml) 继续禁高层模型 SDK。

### 存储格式与证据

无部署旧域写入需求，选择单一可写格式。仅用 `Store::create` 在新隔离目录建域。[活动标记](../../../src/marker.rs) 的 `schema_version / writer_floor / object_version / checkpoint_version` 固定为 `2/2/1/2`，[SQLite](../../../src/schema.sql) 的 `user_version=2`。整包对象字节格式不变，版本仍为 1，新增引用角色与检查点按新 schema 校验。旧程序拒写新域。v1 仅允许 `Store::inspect` 读标记，拒开、拒发。混版、未知版本、缺 Call 表或标记与数据库不符均拒开，禁止冷开补表或改写旧目录。若需实际转换，先报 Master 并按 [T01-11](../../architecture/acceptance/decisions/Upgrade.zh-CN.md) 另核范围。

[Backup](../../../src/backup.rs) 只接受 v2 备份，`Manifest.schema_version=2`、`decoder_version=2`、`format=whole-v2`。离线 `decoder.sql` 列完整引用边与角色，不授予读取正文的权限。`FORMAT.txt` 说明版本、只读和受限边界。两文件均须与 v2 定义逐字节相符。旧备份和混版拒绝，保留原物。请求、检查、工具定义、受限帧、可见输出和传递来源纳入 [CAS 闭包](../../architecture/system/persistence.zh-CN.md)，共同覆盖重开、反查、备份、回收及原身份修复。普通读取、备份与导出不得绕过帧权限。分块未支持项单列。

T01-10 保留 [Store](../../../tests/unit/tests_store.rs)、[Backup](../../../tests/unit/tests_backup.rs) 和[字段](../../../tests/unit/tests_field_a.rs) 原断言目的。将旧硬编码合法值和越界值改为当前支持值与 `supported + 1`，按上述五项顺序分别为 `3/3/2/3/3` 的单变量反例。另验真实 v1 样本、混版、缺表及旧程序拒写新域，保留缺失、零值、错型、错误证明和无副作用检查。

## 分派与验收次序

每包一个新会话。功能包由子代理执行，独立 Claude Code 会话先冻结预期再写 `tests/` 用例，额度耗尽按 Master 指示改用 Gemini 桌面 CLI，记录实际作者、切换原因和覆盖缺口。独立测试执行者在相同冻结提交上实跑，集成子代理交命令与证据。调度者不代写、代跑或兼任独立复核。

| 包与依赖 | 交付和通过条件 |
|---|---|
| 0 · 接口冻结，方案获批后 | 集成子代理冻结 Call/Provider、宿主授权、事务、时钟、观测和故障切点接口，登记测试名册、协议版本、应用入口与文件归属。保留旧回归，明确旧域拒发、全新域可重开的判据，1A 落地验收。 |
| 1A、1B、1C、1T · 0 后并行 | 1A 做最小持久链、版本拒绝、冷开（含 `backup.rs` 共享开库校验）、T01-12/13 发前闭包及受限帧保护。4S 前禁止发布不完整备份或回收未核引用对象。1B 做流式协议、实编、反解和预算。1C 交 normal 状态、计量、来源与防泄露，不依赖 fixture 输出。1T 独立写首批用例和受控对端。各包按端口交付，只有集成者串行接线共享根模块、库表、依赖和 CI，防止覆盖或版本错配。 |
| 2 · K0 首批集成 | 1A/B、1C 必需部分和 1T 就绪，依次验 b07、b26、b31、b34 与 a12–13。等值、超限及缩小恢复，实发反解与前缀，许可前变化拒发，三笔事务回执未明与 C2 各切点。K0.7 与 K0.5/6 的等价切点共享执行，分别核判据。须同时核本地出站、独立接收记录、原键和扣次。关键保护缺证不得实发。 |
| 3 · K1 a01 / C1 | 同一候选 K0 全部通过且取得授权后，冻结首演 SHA、配置、提示和运行域。只跑 P1/P2 与 K1 步 1–8，冻结真实请求至两次冷开的可执行路径、依赖与配置。只发一次真实流，停机和两次冷开见首节。立即交首演记录和受保护的 Saved 引用，保留原域待 4C。无关工作 U 只走受控对端，单列计数。接收端总次数无独立证据写 UNKNOWN，不由本地推算。 |
| 4A、4B、4C、4S、4T · 首演后并行 | 4A 完成重试、a38 查单与取消能力、续办和计量，4B 完成能力、预算、布局和许可余项，4C 实现双授权、输出投影、撤权及观测故障，核 c29 阶段证据。4S 负责 `backup.rs`、备份和导出权限、回收、修复与 W4 全量复验（T01-12/13、a06–08、b25）。4T 按冻结预期补独立测试。K2 按 A、B、C 分别验收，D 和字段随所属入口查。实发暂缺授权或能力时先完成独立受控工作。 |
| 4C 实验 · 依赖包 3 的 Saved 与 4C 接口 | K1 步 9–13 单独交付同域零出站的复用、授权和拒绝披露证据。包 3 不等此项。缺真实 Saved 时保留缺口，不能用回放抵扣。 |
| 5 · 汇合 | 集成子代理冻结候选，测试执行者核六条系统路径、现行回归和候选差异，交独立复核。逐项比首演路径、依赖、配置和证据。能证明未变才引用原 SHA 结果，明确最终候选没有再次实发。改变或无法证明时，先复跑受控路径，再另请 Master 授权最终候选以独立运行号和新槽实发一次，不重投旧尝试，未获授权或缺证则真实链验收待补。独立目录可并行，同域故障、同盘压力、失锁和持有真实凭据的执行串行，防止干扰见证或重复派发。 |

## 适配器与许可

**唯一首选协议。** 2026-12-23 核对 [DeepSeek 模型表](https://api-docs.deepseek.com/quick_start/pricing/)，原 `deepseek-v4-flash` 映射到标称 DeepSeek-V4.1-Flash-1214，拟用官方 ID `deepseek-flash`。请求、公布与实返身份分列。实发前核 [GET /models](https://api-docs.deepseek.com/api/list-models/) 同一 ID 的 `context_window`、`max_output_tokens`、文本能力和 `api_capabilities.anthropic_messages.system_prompt_update=in-history`。仅使用 [DeepSeek Messages](https://api-docs.deepseek.com/guides/anthropic_api/) 的 `POST https://api.deepseek.com/anthropic/v1/messages`。该模式允许轮间 system，冲突时后置优先。仅将宿主当前受信状态置于此处，原文仍为数据。官方编码器或文档示例不能证明实际端点支持。

1. 按[分区与预算](../../architecture/modules/context.zh-CN.md)固定规则和稳定排序的完整工具定义、闭合历史、唯一后置受信块、当前输入与连续活动组。a01 用合成闭合历史和短问。只用已核能力，禁服务端工具、递延工具与自动裁剪。以实测能力快照、适用协议约束及已验文本估算上界证明请求在安全范围内。若后置位置、优先级、必要上限或截断行为无据，含 `leading-only`，则 Unsupported 或暂停，a01 不发。禁止退回头部、隐藏字段、普通文字或伪结果。
2. `limits → encode → inspect`。从冻结字节独立反解角色、工具 schema、范围、WireSpan 来源/修订和工具配对。比较两份受控长历史实发体到稳定历史末端，记单位、首个差异及原因、原生缓存、首字节、首个可见输出、完成与尾延迟、容量拒绝和 WAL/CAS 增量。模型内部模板或命中不可见则未知。
3. 原生及配置同单位取适用较小值。以带检查的有符号运算算 `U=min(I,W−O−R)−G−S`，省略不适用项。单验输出与推理上限。推理另占共享窗且有硬限才另扣 R，G 仅留未编码增长。最终全体估算须满足 `U>0` 且 `E≤U`。重组更新清单、状态和全部证明。保留方法、版本、字节长度、摘要与预留，事后实耗单列。
4. `prepare` 同槽同绑定复用，异体冲突。检查点或维护段、请求、检查与预算同笔。冻结首次 UTC 绝对截止、尝试上限和退避。装配及 `begin_send` 都要求 `now < valid_until`。意图事务再验 `now < deadline`、修订、全部前驱、现权与撤回、设置、工具、预算、余额和完整受保护原件。每笔含事件、引用与回执。意图、唯一尝试和扣次同笔，确认提交后才移交一次性、不可重造的许可。传输只消费绑定的目标和原字节，禁重编码、重定向、透明重试及认证落盘。
5. SSE 从 `message_start` 核内容块顺序与闭合、`message_delta` 原生停止和 `message_stop`。缺终帧先核查。受限原帧与剥离内部内容的输出分存，`save` 同笔绑定唯一成功、尝试与停止依据，业务解释在后。截断、工具错配、半合规或重复 ID 拒绝驱动，保留首错和原件。按[计量](../../architecture/contracts/measurement.zh-CN.md)分尝试、指标、单位和帧身份，增量去重、累计按版本、末值按协议。按 [Messages SSE](https://api-docs.deepseek.com/api/create-message/) 逐指标保存累计快照，`message_delta.usage` 覆盖同指标早值，不与 `message_start` 相加。省略字段保留上次已报值和出处。受控稀疏快照按 a33 取最后已报值。实服按指南取末次报告，末次漏必填指标须标协议缺证，该项最终值 UNKNOWN，早帧观测不抹除。用未命中输入、缓存读与缓存创建三项核总输入，输出已含的推理不重复计。缺失、冲突、迟到、已知零分别留证，费用缺证不补零，不能改业务结论。

## 恢复、披露与终验

- **A、D。** 提交不明隔离原连接，冷开按原主体、命令、槽和尝试查证。仅证实未提交且无待定效果才可原键重入。Sending 不明、断流、取消未确认或保存前中断均转 Uncertain，过期或无额度仍查原尝试。未声明查单或取消能力时显示人工处置。匹配完整结果只存一次，冲突保留。仅 Master 明示可放弃，迟到只附证。确认取消不证明未计费。仅确证瞬时未受理且退避、次数、期限和权限都允许时同槽新尝试。认证或永久拒绝终止，容量拒绝重算。停放、重拟、恢复不刷新累计用量和期限。
- **到期。** 全前驱链确证无发送意图且扣额证据完整为零才关为 ExpiredUnsent。仅 Master 明示 `call.renew`，所有者验原意图、预期修订、权限额度和当前检查点。同笔保存唯一后继、前驱、决定回执与新截止，不扩大次数。送出与重拟互斥，重放先查原键。4A 以最小宿主所有者验无工具首步 a25–30/d01 的 Call 侧 R0/R1。真实 Main 轮、既有工具回执与作业所有者联验留 NOT_TESTED，按归属后验，禁直写业务表。
- **C 与 f111。** 按[日志合同](../../architecture/contracts/fixture.zh-CN.md)保留 normal 白名单。从开始就建独立测试域。a01 属 `l_normal`，仅私域宿主分证实际返回与持久保存。4C 步 9 停进程、移除后续进程的实发凭据，发送守卫在意图提交前即拒绝。保持域和[标记](../../../src/marker.rs)不变，按 [c03](../../architecture/acceptance/decisions/WP05-C.zh-CN.md) 另启试验段，重验[存储、凭据、会话及投递隔离](../../architecture/contracts/fields-store.zh-CN.md)，宿主显式调用 `Trace::configure` 启用 fixture。扩展 [Trace](../../../src/trace/view.rs) 的采集开关和同主体、会话、范围、连接的只读与输出双授权，逐页重核直接及传递来源。
  - **同一真实 Saved，步 10–13。** 核对 Detail.output 的调用、尝试、来源、不可变引用和获准区间。授权前拒绝。采集开启、双授权齐备且来源安全时只投影当前复用阶段，逐字节核对获准输出和摘要。分别撤回只读权、输出权或用 `Handle::set_read(source, false)` 撤来源读权，旧视图失效，后续读取与续页不得披露。重新获权后另取新视图。不可逆的 `Handle::withdraw` 另用受控域。宿主在私域扫描详情、状态、异常和导出出口，核实无认证头、凭据、受限帧、隐藏内容或私有路径，只记命中与否。不改原件、原始返回或保存记录，不回填原启动段。步 9 和 13 核意图、尝试、扣次及出站增量均为零，Saved 摘要不变。
  - **受控流。** 单独注入合成秘密标记，核未存片段、协议拒绝与中断。缺证或无法分离的内容封闭，隐藏推理及原帧永不外显。真实未存片段的实时 fixture 采集未测。保留[原 f111](../../../tests/unit/tests_field_c.rs) 默认关闭和单独输出授权无权观察的反例。
- **六条系统路径。** 按 [C](../../architecture/acceptance/decisions/WP05-C.zh-CN.md) 分报 C1 共享 a01，C2 意图前、意图后传输前、接收后保存前、保存后回执前接收数 0/0/1/1，C3 未明与无关调用进展，C4 发送前及跨页撤权，C5 观测丢失与权威失写，C6 截止与续办。每条核合法与非法输入、故障中独立进展、解除、冷开及终态。失锁或权威失写停新派发，仅以隔离健康域对照。保全故障副本，修复后查原回执和效果，再用新工作验推进。观测恢复不能解除停发。
- **证据。** 按实际源码逐句核受影响判断，对照字段与配对。R0 逐风险实证，R1 核边界、失败、隔离与恢复，R2 核两侧及短路。记录类型依据、构造与失效边界。2,288 个模板与 853 行配对不作覆盖率分母。修订 [d04](../../../tests/unit/tests_static.rs) 时仅允许明确的基础设施模块访问网络或 SQL，保留分层、私有构造与反例。合并测试保存前后名册、断言映射与单点变异检出证明。
- **执行与复核。** 凭据仅从非部署开发检出的私有忽略目录加载，不进入证据或归档。本机拟跑 `cargo fmt --all -- --check`、`cargo build --locked`、`cargo clippy --locked --all-targets -- -D warnings`，按[现行 CI](../../../.github/workflows/rust.yml) 核登记、重开优先、常规、集成、文档、同盘及失锁分组并查重漏。实服入口单独授权，默认测试与 CI 禁实发。记录 SHA、环境、命令、测试名与变体、私有证据索引、首错、修复复测和 PASS/FAIL/UNKNOWN/NOT_TESTED。首演后逐项比较最终候选，复跑受控路径。涉及真实链的变化不得沿用旧通过或擅自补发。按[复核流程](../../../workflows/review.md)先由独立只读 Claude Code 提参考，再由未参与实施的本机 agy 先存独立结论、后逐项处置，披露测试作者。缺关键证据不签过。更新双语记录和索引，交 Master 终审，合并另需授权。

[WP06 #16](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16) 接真实轮、角色额度、设置激活、工具执行、采纳与发布。若本单引入首个真实异步消费者，补 WP04 a18 后续工作写入后回滚、无成功通知与提前发送，否则向 #16 明列。[WP07 #17](https://github.com/ExplodeCode6324/secretary-rust-core/issues/17) 接客户端和整域恢复。任务、维护按归属复验。本单不部署、不迁移旧数据、不执行工具或量化记忆。
