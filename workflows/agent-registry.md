# Agent 注册表

本文件集中维护各职责的 agent 可用列表与调用方式。[AGENTS.md](../AGENTS.md) 和各工作流引用本表；职责分工、工作包交付和验收要求仍按对应工作流执行。

## 调度 agent

由 Master 指定，不设默认 agent。

## 执行 agent

| 可用 agent | 调用方式与要求 |
| --- | --- |
| agy（Antigravity CLI） | 通过 Antigravity CLI 执行工作包。 |
| Gemini 桌面应用 | 通过 `../gemini-app-cli` 项目提供的 CLI 调用桌面应用。 |
| 本机 Hermes | 使用本机 Hermes 的独立 session 执行工作包。 |
| 本机 WorkBuddy CLI | 命令入口为 `codebuddy`；使用 MiniMax M4、最高思考强度、1M 上下文，显式传入 `codebuddy --model minimax-m4 --effort max --context-window 1m`；非交互任务追加 `-p` 和任务提示。 |
| 子代理 | 调度agent支持的子代理 |

## 复核 agent

| 可用 agent | 调用方式与要求 |
| --- | --- |
| 本机 Claude Code | 默认通过本机 Claude Code CLI 复核计划与本地实现。复核者不得参与本轮调度或编码 |
| agy（Antigravity CLI） | Claude Code的fallback |
