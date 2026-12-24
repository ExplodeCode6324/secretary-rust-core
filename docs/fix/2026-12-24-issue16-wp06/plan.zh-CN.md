# WP06 · 先验独立 Runtime，再交三条 Main 文本试用

[English](plan.en.md) · [#16](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16) · [独立用例](cases.zh-CN.md) · [验收范围](../../architecture/acceptance/decisions/WP06.zh-CN.md) · [系统路径](../../architecture/acceptance/system-tests.zh-CN.md)

**给 Master 的第一个交付是 a51 的实发证据。** 模型自己读到一页随机原文，下一次实际请求带上唯一配对结果，角色验收最终答复。先做同路径受控恢复。此时只开放 `log_read`，无需等待五工具或整套回归。之后按 d01 → d02 → d03 各交一份可独立判断的结果。

## 范围与分工

- `ExplodeCode6324/secretary-rust-core`，`codex/issue16-wp06-runtime` → `main`，起点 `b4ec206f29b5773365b5688a9eb8340e932fa40e`（含 #29、#30）。以该版[归属](../../architecture/acceptance/routes.md)、[试用](../../architecture/acceptance/trial.zh-CN.md)、[字段](../../architecture/acceptance/decisions/WP06-fields.zh-CN.md)及下述两条 issue 决定为准。用 `git diff --numstat cb6b88d b4ec206` 核对排期与当前版。WP06 总表双语各 +3/−3，A–D、fields 及 CSV 未变。合同中 [fields-store](../../architecture/contracts/fields-store.zh-CN.md#host-field-assignment) 双语各新增 12 行，已纳入首包。80 族首验、37 族接续、5 族 04+ 的可达部分及三条试用均为 NOT_TESTED。
- Master 决策。调度 agent 仅分派和验收。功能由 Codex 子代理负责，每包新会话。独立 Claude Code 按[分层测试](../../../workflows/testing.md)先冻结预期和反例，接口稳定后补测试代码、条件对照和系统执行，额度耗尽才转 gemini-app-cli，记录实际作者、切换原因和缺口。集成子代理负责装配、运行环境与封存。两侧均不得兼任独立复核。
- 当前只交方案与用例。按[复核流程](../../../workflows/review.md)另开 Claude Code 参考会话，本地 agy 独立留存初判再逐条核实参考意见。通过后请 Master 审定实施范围和下述实试，批准前不实施、不实发。候选另行复核、CI 和终审，合并另授权。

## 第一包 · a51

**先补两个实际限制。** [WP05 交接](../2026-12-23-issue14-wp05/coverage.zh-CN.md)的实服证明限无工具首步。[宿主](../../../src/call/host.rs)和[适配器](../../../src/call/provider.rs)限制实发形状，原防截断依据只适用短历史。[槽](../../../src/call.rs)、[索引](../../../src/schema.sql)与[链校验](../../../src/sqlite/call.rs)只认输入的第零步。

**S0 → S1。** 按[用例 §4–5](cases.zh-CN.md)，候选可编译即跑 S0 的 WP04 a22→a20→a14→b01、分页、撤权和原键回执，以及 WP05 a12、a13、C3。S1 在任何 a51 实试前通过V1–V2 存储、a51 形状的 ST1–ST5、以下权限门槛及 L1–L6 受控和回放组，含 L4e 裁剪后重读。L7 首次实发再核实际定义与模型自主选择。

1. 由宿主经受理和认领直接建立正式 Input、Turn、Step 和 Allowance，M 包沿用同一权威，固定来源、角色、设置和额度。只允许所有者从已提交位置派生槽，按归属、步骤序号、代次隔离准备、查找、续办和冷开校验。只在该路径扩展 `call.renew`、链重验及恢复至带工具的 `ordinal >= 1`（a16/a53）。Call 独占发送状态。旧接口保留原限制，不开放调用方自填权限、槽或额度，不原地迁移旧域。
2. [Runtime.advance](../../architecture/modules/agent-runtime.zh-CN.md) 只取 StepRef、角色合同及 Context、Call、工具端口。Turn 独占持久位置。复用 [Queue](../../../src/queue.rs) 单写者、SQLite、CAS 和 [Call](../../../src/call/host.rs)。请求检查点与 Prepared 同笔，派发前重验配置、权限、指导和版本。Sending、尝试、角色扣额、事件和回执同笔。事务外一次性许可仅发送冻结字节。按真实能力、受信位置、预算与防截断依据放行新形状，无法证明则 Unsupported，禁止沿用旧断言。
3. 按[字段决定](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16#issuecomment-7979434532)先验 `log_read` 可达的 H1–H5。程序按工具、当前轮和授权绑定作者、路由、原键及作用域。模型和工具正文显式标为 Model、Tool，绝不套用默认 Master。只暴露必要参数，所有工具对象 schema 显式 `"additionalProperties": false`。L1/L7 按 H6 仅接受宿主按当前来源、版本、范围和轮次签发的候选引用。自由文本、伪字段及格式合法但不在候选集的 SourceId 均不能定位原件。解引用与读页均重验现权。
4. 从 Saved 解析完整原生组，按冻结定义校验 ID、顺序和参数。实际执行前持久化 `(response_id, ordinal, tool_call_id)`、主体、来源、规范参数摘要、版本和命令键。事务外读先登记尝试，逐页核权，结算和复用前再验。闭组以 GroupId 和当前驻留修订同笔写有序结果、增量及步骤前移。冲突只重算增量。拒绝、截断、不可配对或半组不派发，组内等待不得越过。可修错沿原轮有限纠正，同错无进展让槽。
5. 按 [A a51](../../architecture/acceptance/decisions/WP06-A.zh-CN.md) 在新域经生产入口建前态，禁止直写业务表。仅在测试构建用可解除的同步点控制时序。先受控断在 Saved 后、读尝试前后、工具结果提交后，冷开查原键，再独立实试。L4/c17 分清建项与读尝试，登记前中断从首次尝试开始，登记后中断先结清无结果状态，仅 c41 全过才可另启读尝试。四个切点中断前 I/O 为 0/0/1/1。交工具定义、实参解码、实际页和授权、裁剪后重读、配对、下一实发体、流式草稿与正式结论的私证链。只答对或脚本代读不能通过。Runtime 不依赖 Main 策略、Scheduler、Task 或高级语义。

### S1 存储版本和首个异步消费者

- 新域统一用 v3。[标记](../../../src/marker.rs) 的 schema、object、checkpoint、writer floor 为 `3/1/3/3`，`user_version=3`，[备份](../../../src/backup.rs)用 `whole-v3`。同次更新 schema、标记、`verify_calls`、`DECODER`、`call_originals`、引用保留和格式测试。S1 先验旧 v2 域与备份打开或校验均类型化拒绝，数据库、WAL、标记、原件及备份前后零改动，禁止初始化、降级或改写。再验新表和非零 ordinal 引用的 v3 备份校验往返，原件、槽、链与水位一致。整域还原仍归 #17。
- **S1/S2/S4 及其余各阶段同一规则。** 统一扩展 [Receipt](../../../src/types.rs) 的结果与后续定位，提交、回放、解码共用同一合同。首个写持久后续工作或异步回执的命令，无论是最小受理/认领、M 包 `main.accept`、Work 或通知，进入任何实试前先过 F3（a18 写后故障）与 F4（f029/030），断言见下文事务段。仅当源码与回执实测证明无此类入口时才明列缺项交 #17 复查。

### 全部实试的准入与停发

1. 按 [WP05 路由](../2026-12-23-issue14-wp05/route.zh-CN.md) 保留精确 HTTPS 目标、禁重定向和自动重试、P1 认证目录及更早到期规则。新形状 `adapter_rev=2`，不接受旧能力证明，冻结体不得跨修订解释。装配及提交意图前均核有效目录原件、唯一模型、协议地址、文本能力、原生限制、`tools.supported=true`、`system_updates=true`、推理可关闭与流式计量。发送前核目录身份、公布版本与适配依据。仅响应才可见的实返身份在收到后另核，错配停后续派发，不能充当本次预检。新形状实发固定 `thinking.type=disabled`、`max_tokens=2048`，每个新槽 `credit=1`、`retry_limit=0`。每步均需新的已提交位置和许可，角色累计额度另核。
2. 先用生产 `encode` 和 `inspect` 对受控收包逐字节反解。固定规则与稳定排序定义、闭合历史、唯一后置受信 system、当前输入、连续有序的 `assistant(tool_calls)` 与 `tool` 结果，逐段核角色、配对、来源、去重及稳定末端。a13 另证等长分支。仅在 P1 与冻结版本的网关协议、后置优先和模板证据共同支持该形状时认定 AfterHistory。
3. 以路由所引 1214 模板与字节级分词依据，为每种放行形状冻结可复算展开。令 B 为实际 UTF-8 JSON 字节数，T 为模板展开中全部普通文本字节数（含头尾、角色分隔、逐条消息、工具定义及注入说明、参数转换和转义、结果及生成前缀），K 为另计的特殊 token 数量上界。逐项计入重复展开，按普通文本每字节至多一个 token 取 `E=max(B,T+K)`，保留分项、模板版本及载荷摘要。先用独立模板对照核可变历史、工具组、转义和多字节边界，校验实际模板计数不超过 E。不得沿用五条消息固定加数。
4. 按 [Context](../../architecture/modules/context.zh-CN.md) 取冻结配置与原生限制的较紧共享窗 W、输入上限 I、输出上限。无单独输入限制时省略 I。O=2048、R=0，冻结未编码增长 G 和正安全余量 S。仅当输出及字节限制满足、`U=min(I,W-O-R)-G-S` 为正且 `E<=U` 时准入，每次重组重新编码估算，已知超窗按 Capacity 处置。仅在上述证据覆盖该版本与形状、无自动裁剪且预算排除溢出时推导本次 `no_truncation`。不推断网关普遍保证。证据缺失、能力矛盾、隐式扩展无界、算术溢出或截断不可控均在发送意图前 Unsupported 停发并报 Master。不得改走其他模型、沿用旧布尔或用事后 usage 倒推。

## 后续工作包与验收顺序

第一包通过后，按冻结端口并行开展以下功能包。各包自带可独验的正常和失败路径。测试方可同步在独立文件和隔离域补证。集成方串行合并共享 schema、组合根、队列接线和测试注册，避免两个写者改同一权威。同域插入、故障、重启及同槽实发按步骤互斥。互不共享状态的副本可并行。

| 包 | 交付与通过条件 |
|---|---|
| M · [Main](../../architecture/modules/main.zh-CN.md) | 正常文本 `main.accept` 及获权来源两臂。原件、来源、待核范围、受理和去重回执同笔。单槽逐请求认领，park 留精确依赖，resume 重核更正，finish 按所有者与响应唯一发布至 MainLog。受理、认领、审批、引导、取消、答复、重拟和结束经真实角色或管理入口。无关请求与已就绪原轮均有进展。 |
| S · [Settings](../../architecture/modules/settings.zh-CN.md) 与 [Context](../../architecture/modules/context.zh-CN.md) | 暂存、激活、版本绑定及重验。按实编码预算保留受信动态块、原文顺序及完整工具组。先缩可选视图再安全退出或强裁，保留缺页、待整理、检查点和退出清单。不可拆输入超窗零发送。跨轮从当前共享驻留重建，旧检查点只解释原请求。 |
| R · [工具与授权](../../architecture/modules/action.zh-CN.md) | 复用首包的受控来源引用和 `log_read`，扩展至 `log_list` 及其他工具，纯读在 default、strict 均免批。按[字段决定](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16#issuecomment-7979434532)只向模型索取必要参数。程序按工具、轮、授权绑定作者、路由及原键，伪字段不能覆盖，模型正文不得默认 Master。写入须有现权，适用策略均允许 default 或有精确有效批准，必要消费与业务回执同笔。 |
| W · [Work](../../architecture/modules/conscious-work.zh-CN.md) | `conscious_query`、`conscious_update` 保存事实、保护项、未决范围及来源。核对原文分段和覆盖，争议留给 Master。首次承诺经 Work.accept 持久接受后才可确认。待批让槽，拒绝明确未接受且保留已有义务。 |
| N · [通知](../../architecture/modules/notification.zh-CN.md) | `master_notify` 只写本地。按授权、分项、机会唯一发布。分别核对通知、呈现、已读及原始时间。接受回执不授予通知权。 |
| O · [诊断与观察](../../architecture/contracts/fixture.zh-CN.md) | 只读查轮、依赖、尝试、缺口与正式输出。normal 仅脱敏白名单。fixture 分开投题与观察，逐页核观察、输出和间接来源权，撤权停披露。读者不刷新活动、不代批、不置已读。 |

**S2 → S3 → S4 逐条集成。** M、S、R、W、N、O 接通后只注册上述五工具。先以 [C](../../architecture/acceptance/decisions/WP06-C.zh-CN.md) c01、c07、c11、c17、c24 作为 S2 实试前置，验三态受理重放与撤权、UTF-8 分页（衔接 S0 b01）、两档纯读、恢复和 fixture 同文并发独立分轮。各工具在首次实试前先过相应 H1–H6 受控检查，新形状先过 ST1–ST5。按 [B](../../architecture/acceptance/decisions/WP06-B.zh-CN.md) 与 [D](../../architecture/acceptance/decisions/WP06-D.zh-CN.md)，每条先过受控保护和恢复，再分别在 normal 与独立获权 fixture 做真实试用。分报两种配置的实试、受控故障、首错及未触发项。

1. **d01** 核复议恰一次保护登记及禁止项，隔轮无 ID 更正随机代号。核两组原文实际退出并冷开，排除请求、Work、工具和远端历史泄题。自然追问时模型自主列举、读页，下一实发含两份依据，正式答复采用新值并保留禁令和未决事项。泄题或远端不明不可判。d04 验损坏、撤权与修复。
2. **d02** 不可拆 A 保留认领、容量原因和零发送，B 实际答复。切大窗不自动恢复。显式重拟 A 后同轮唯一后继，保留原来源、累计扣额和唯一处置。d05 验仍不足、失权、结束或未明。
3. **d03** strict 明示批准，本地发布提交后回执前停进程。重启查原键，只消费一次批准，原通知时间与未读状态不变。d06–07 另验 default、拒绝、换键同机会复用和明确新机会。

## 联验与交付

- **S5 真实路径。** 拟沿用 OpenCode `deepseek-v4.1-flash`。每次在非部署检出新建隔离空域，不复用旧域或自动加载凭据。按[开发流程](../../../workflows/development.md)私管凭据。先核目录、模型和返回版本、窗口、输出、思考、工具、时效和重试限制，冻结提示、时间、权限、单槽及输入。保留全部 16 个 `lane=l` 模板。除 a51 和 d01–03 六项外，a13 时钟、驻留修订、裁剪、工作视图、工具排列、同轮两组各取一对独立实发和新许可，a14 验伪历史标签。核稳定历史末端前公共前缀、首差、动态受信块、工具顺序、预算与原生计量。a15 验变更拦截，a50 复用实发分冷暖记延迟与 WAL/CAS 增量。a43 严格首承诺批准和 a46 既有承诺汇报分验往返、等待、调用、实发量及发布时点。模板数不代表发送次数。已批准范围内调试复测无费用、次数或 token 总量预算，保留业务和实验限制。实际额度不足通知 Master。
- **跨轮与恢复。** d08 串 A 停放、B 更正、C 完成并唯一提醒、丢回执、重启、显式恢复 A、D 追问。核 B/C/A 闭合序、原时间、更正优先和不复活已退出组。S6 可在独立副本与 S2–S5 并行，用 d09–17 补组内审批、额度、语义核对、控制、强裁、已读、承诺、未知尝试和分页。分验控制受理、交付或进入请求、确认处置。取消保留已提交结果，答复只解绑定问题、修订、来源和唯一等待者，其余依赖不动。续额保留累计扣额，自动续额须有可证进展、批次和期限。复验 [WP05 a25](../../architecture/acceptance/decisions/WP05-A.zh-CN.md)，前一步真实工具成功，下一步过期且明确未发，只有 Master 明确续办才可推进，原工具零重做。
- **事务。** 分断请求保存、工具派发、结果提交与发布。d18–30 等持久命令在两种日志模式交叉提交前、提交后回执前、回执后与同键同文、异文、同义换键、撤权。换键只在隔离对照验业务唯一性。按[首消费决定](https://github.com/ExplodeCode6324/secretary-rust-core/issues/16#issuecomment-7989594603)复验 [WP04-A](../../architecture/acceptance/decisions/WP04-A.zh-CN.md) a12/a15 后续修订后原键原意图取旧回执，事务与事件上界不动。a18 首个持久异步消费者核 f029/030 结果、唯一定位与丢失全部定位，subjects 可定位则允许空 followups。写后注入 `after_followup`，并发仅见旧态，整笔回滚，无提前派发或成功通知，恢复先查原键。新开放 f106/108/127 重验空父链、来源区间和列表绑定。入口仍缺则列责任和补验条件，留 #17 复查。
- **恢复边界。** 失写或失锁停写停发，隔离失败域。提交未明显式停队列并核返回，冷开先只读按原主体、键和意图查证。拒绝或读错不证明未提交。已知复用，未明只查原尝试，不重投或复造许可。确证无提交、无待决效果才按现权重入。恢复后验真实推进及无关工作。进程强退与隔离介质断电分别取证，缺环境留 NOT_TESTED。
- **S7 同一候选。** 受影响 R0 必实测，R1 验合法、边界、失败隔离与恢复，R2 可随行。按源码记录关键判断位置、条件对与短路，类型依据仅限可信内部构造。旧模板用于查风险。实编、受控、模型自主行为分报。核 [CI](../../../.github/workflows/rust.yml) 的 `cargo build --locked`、测试发现、离线分组、独占组和手动忽略清单，默认及 CI 禁实发。同步更新 [测试入口](../../../tests/README.md)、嵌套模块发现和手动实试精确忽略清单，防止 WP06 名称因 `_a14_`、`_a20_`、`_a22_`、`_b01_` 子串误入 WP04 重开组，用 `cargo test --locked --lib -- --ignored --list` 核登记、用离线演练核路径。登记准确 SHA、命令、环境、运行身份、请求 ID、用量、私证引用、首错及修复后新域复测。按 PASS、FAIL、UNKNOWN、NOT_TESTED 分报，早期演示不抵候选复验。缺关键证据不签过。
- **边界。** [#17](https://github.com/ExplodeCode6324/secretary-rust-core/issues/17) 接完整 M1、双客户端、长历史多次退出及并发分页、配置切换中断、整域还原和最小桥接。WP08 起接任务、外效许可、占用和 action.verify。World、索引、语义维护和软重置关闭。不做 benchmark、记忆量化、迁移或部署。
