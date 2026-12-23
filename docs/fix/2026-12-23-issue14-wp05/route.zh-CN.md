# WP05 · OpenCode 上的 DeepSeek Flash

[English](route.en.md) · [冻结方案](plan.zh-CN.md) · [冻结用例](cases.zh-CN.md) · [复核条件](record.zh-CN.md)

2026-12-24，Master 批准实施、首演和进程中断口径，指定默认使用 OpenCode API 与 DeepSeek Flash。本增量是 1B、1T、4T、包 5 及复核共同采用的 OpenCode 协议和计量判据。它替换 `76b9bc4` 方案及用例 §4.2（协议、P1/P2、步 3 和计量）、§4.3（a31–a35）和 §7 中直连 DeepSeek Messages 的路由、能力、流和用量约定。其他门槛及受控增量和稀疏快照用例保留。包 0 只核公开资料，未读取凭据或请求模型服务。端点、传输、计量与冷开均为 NOT_TESTED。

## 目标与证据

- 依据 [OpenCode 模型表](https://opencode.ai/docs/console/models/) 和[推理接口](https://opencode.ai/docs/console/api/inference/)，锁定普通付费 `deepseek-v4.1-flash`，公布名称 DeepSeek V4.1 Flash 1214。仅用 `POST https://opencode.ai/inference/openai/v1/chat/completions`。凭据仅通过 `Authorization: Bearer` 发送到上述生成端点和下述 P1 精确地址。不选 Go、免费或加速版本，不回退直连、其他模型或协议。
- [OpenCode 对应目录项](https://github.com/anomalyco/models.dev/blob/aaad62a0bb0c8ad8452d0ba36241ab5a24df2ff9/providers/opencode/models/deepseek-v4.1-flash.toml#L1-L22)第 4–8、18–22 行将此网关 Chat Completions 路径与 `thinking.type=disabled` 的实测说明、透传及中段系统更新关联。[基础模型](https://github.com/anomalyco/models.dev/blob/aaad62a0bb0c8ad8452d0ba36241ab5a24df2ff9/models/deepseek/deepseek-v4.1-flash-1214.toml#L16-L29)标称窗口 1,000,000、输出 384,000，单位为 token。[OpenCode 客户端](https://github.com/anomalyco/opencode/blob/325012a1f9dba4c89d2adf9e713eec84a1932e67/packages/ai/src/protocols/openai-chat.ts#L693-L773)依据能力原位编码轮间系统消息。客户端代码不能证明线上网关内部的具体实现。
- [上游模型记录](https://github.com/anomalyco/models.dev/blob/aaad62a0bb0c8ad8452d0ba36241ab5a24df2ff9/providers/deepseek/models/deepseek-flash.toml#L19-L43)关联 `in-history`。[DeepSeek 指南](https://api-docs.deepseek.com/guides/tool_calls/)明确 Chat Completions 支持轮间 `system`，该模式下冲突以后置为准。[1214 编码器](https://huggingface.co/deepseek-ai/DeepSeek-V4.1-Flash-1214/blob/8108c1f477ea07125394e8be834696f6f9b13cfe/encoding/encoding.py)提供对应角色模板。此链只支撑下述受限配置，不能替代网关能力实查或证明模型遵循指令。

## 新版请求与首错

[旧 Zen 说明](https://github.com/anomalyco/opencode/blob/v1.3.0/packages/web/src/content/docs/zen.mdx#L95-L112)列出 `/zen/v1/models` 和 `/zen/v1/chat/completions`。本轮用新版路径。GET 不带请求体。POST 带 `Content-Type: application/json`，顶层 `model` 用裸 ID，`messages` 是含 `role` 和 `content` 的有序对象数组，其他字段见 P2。勿加客户端前缀 `opencode/` 或套用 Messages 的顶层系统字段。保留脱敏首错，先离线核对路径和协议（重定向、404、405），再查认证与模型读权（401、403）、模型 ID 与请求体（400、422）、配额和可用性（429、5xx）。状态码本身不证明未受理，不用旧路径重试。

## 放行顺序

1. K0 用同一生产编解码器和受控对端。未通过前禁实发。P1 仅一次带认证的 [GET https://opencode.ai/inference/v1/models](https://opencode.ai/docs/console/api/models/)。P1 不使用 `SendPermit`，不扣生成次数。两条精确 HTTPS 路径均须校验证书及主机名、隔离认证、禁重定向和自动重试。只接受成功且结构完整的清单，`data` 中目标 ID 唯一，`type=chat`，`modalities.input`、`modalities.output` 含 `text`，`api["chat-completions"].base_url` 精确匹配 `https://opencode.ai/inference/openai/v1`。清单不得改写发送目标。
2. `limit.context`、`limit.output` 和存在时的 `limit.input` 均须为正整数，取适用的更紧约束。完整声明省略独立输入项时使用共享窗，简化清单拒绝。按[字段定义](https://github.com/anomalyco/models.dev/blob/aaad62a0bb0c8ad8452d0ba36241ab5a24df2ff9/packages/core/src/schema-v2.ts#L407-L425)，逐字段先取目标项的 `api["chat-completions"].capabilities`，仅缺项时取同项根部 `capabilities`。要求 `system_updates`、`reasoning.toggle` 为真，`reasoning.supported` 若声明也须为真。`stream_usage` 显式为真则启用，两处均省略时按 [OpenCode 客户端默认](https://github.com/anomalyco/opencode/blob/325012a1f9dba4c89d2adf9e713eec84a1932e67/packages/ai/src/protocols/openai-chat.ts#L1003-L1005)启用。有效值为假或 `api["chat-completions"].compatibility.stream_usage` 显式禁用则拒绝。空值、错型、矛盾路径不得当成省略。
   - 有效期采用首演宿主策略。认证 GET 完整收齐时记录 UTC 毫秒 `observed_ms`，检查加法溢出并设 `valid_until_ms = observed_ms + 600000`，服务明确给出更早截止时从早。缺可信时钟、过期或溢出即停。此十分钟是本地上限，不是网关承诺。绑定实收清单摘要、模型项、时间、适配器修订及目标，重解、重开不得刷新期限。装配与提交意图前均复核原件、授权及 `observed_ms ≤ now < valid_until_ms`。缺证、拒权、协议变化或超时则不补查、不发生成，记录首错。
3. P2 仅在以下条件同时满足时认定 a01 的位置、优先级和截断控制成立。固定的 OpenCode Chat Completions 适配器修订 1 必须与上列透传、后置优先和模板证据对应，P1 完整有效且端点一致。`inspect` 只接受已冻结的五条小型纯文本消息。固定规则、合成闭合历史、唯一后置受信 `system`、本次短问依次排列，逐段从冻结体反解并核来源。无工具、媒体或自动裁剪，`thinking.type=disabled`、`max_tokens=128`、`stream=true`、`stream_options.include_usage=true`。按字节级分词的保守界 `E = wire.len() + 1024` 估计 token，计入完整 UTF-8 JSON 和转义，并用额外 1024 覆盖五消息 1214 模板的分隔符、首尾及生成前缀，另留正安全余量，按方案核 `U>0`、`E≤U` 和输出上限，令窗口溢出不可达。区分字节计数、估算方法和实耗。公开资料未保证任意请求永不静默裁剪。无法证明该输入形状下的截断控制、优先级或位置时，许可前停发，不把模型名或调用方布尔值当证明。
4. 仅包 3 首演一个生成请求。实发前以受控接收记录证明无重定向、连接重试、SDK 重试或许可重造。核认证目标、冻结字节、意图和扣次。网关内部重试、上游路由和接收次数无独立证据记 UNKNOWN。区分本地出站、网关返回和上游效果。已发未明只核原尝试，不切路或重投。

## 流和用量

按 [Chat Completions](https://api-docs.deepseek.com/api/create-chat-completion/) 核 SSE。绑定请求、返回 ID、模型与单一选择，按序累积 `delta.content`，隔离 `reasoning_content` 和原帧。同流中出现的返回 ID 和模型各自须跨帧一致，变化记冲突。实返版本名可与请求裸 ID 不同。非空意外推理仅留受限证据，标注关思考未达预期，不展示、不据此补发。首演成功须自然停止 `finish_reason="stop"`、终帧 `data: [DONE]` 和完整非空可见内容。长度截断、拒绝、错配和工具分支不得驱动工具或交付未保存内容。缺终帧或传输未明先查原尝试。保存后再解释，冷开两次新增意图、尝试、扣次与出站均为零。

兼容停止帧携带用量及网关单独的空 `choices` 用量帧。`usage` 各指标都是整次尝试的终值。同帧去重，异帧等值合并不相加，异值记冲突并保留两帧和出处。单帧省略或空值不抹除其他帧的值和出处。始终缺失记 UNKNOWN，不补零或反推，不改变业务结论。合并后仅在对应字段齐全时核对：`prompt_cache_hit_tokens` 与 `prompt_tokens_details.cached_tokens` 为同一命中数，命中加 `prompt_cache_miss_tokens` 应等于 `prompt_tokens`，`completion_tokens` 已含 `completion_tokens_details.reasoning_tokens`。本协议 `cache_write` 为 Unsupported。按 [OpenCode 计费字段](https://opencode.ai/docs/console/api/inference/#cost)分记 `usage.cost`、`usage.opencode` 下的 `billing_source`、`list_cost` 和 `estimated`，不得将流内报价当成独立结算证据。请求名、公布版本与实返身份分列。保留首演原域供 4C 零出站复验，最终候选变更真实链或不能证明等价时另请授权。
