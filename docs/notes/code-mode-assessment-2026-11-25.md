# Code Mode 评估：这套 harness 值不值得上「工具即文件 / 按需加载」

> 触发：X 视频 *Code Execution with MCP: 150,000 Tokens Down to 2,000*（Harness Notes 第三方摘要）
> 原始出处：https://www.anthropic.com/research/code-execution-with-mcp
> 实测数据：本机 MCP server 逐个握手 + `tools/list`，tiktoken `cl100k_base` 精确计数
> 脚本：`scripts/mcp_token_audit.py` / 结果 `~/.cache/mcp-token-audit/mcp_token_audit.json`
> 日期：2026-11-25

## 结论

**不需要上。** Claude Code 已经内置了 Code Mode 的核心技术（deferred tools + `ToolSearch`），
而本机的工具 schema 体量比 Anthropic 案例小两个数量级。真正值得做的是按项目禁用不需要的 MCP server
（**已于 2026-11-25 落地**，见下）。

## 实测数据

工具定义进上下文的成本 = `name` + `description` + `inputSchema` 的 JSON 序列化后 token 数。

| server | 工具数 | schema token | 名字常驻 token | 本项目启用 |
|---|---:|---:|---:|---|
| user/cua-computer-use | 56 | 20,614 | 752 | ❌ 已禁用 |
| user/camoufox-reverse | 44 | 12,539 | 597 | ❌ 本轮禁用 |
| user/js-reverse-mcp | 90 | 11,778 | 1,277 | ❌ 本轮禁用 |
| project:hgxszhj/thread-manager | 10 | 1,205 | 151 | ❌ 家目录已禁用 |
| mcpjson/codegraph | 1 | 411 | 13 | ✅ |
| mcpjson/mempalace | 19 | 1,643 | 352 | ✅ |
| plugin:context-mode | 11 | 6,498 | 127 | ✅ |
| plugin:oh-my-claudecode | 55 | 7,094 | 905 | ✅ |
| **合计（全机配置）** | **286** | **61,782** | **4,181** | |
| **本项目实际启用** | **86** | **15,646** | **1,397** | |

**常驻真实成本 = 1,397 token**（只有工具名字）。
schema 是 deferred 的，本会话里 86 个工具我必须先 `ToolSearch` 才能拿到 schema。

> **2026-11-28 复测修正**：上表是「配置去重 + `thread-manager` 路径修好」之后重测的。
> 两个变化：① `thread-manager` 从 ERR 变成 10 个工具（路径修好后能启动）；②
> `codegraph` / `mempalace` 的定义已从 `~/.claude.json` 挪到 `~/.mcp.json`（消 `Conflicting scopes`），
> 而审计脚本当时只读 `~/.claude.json` ⇒ **漏统计这两个 server** ⇒ 已修（脚本现在两个 scope 都读）。
> 结论不变：量级差 45 倍，不上 Code Mode。

### 与 Anthropic 案例的量级对比

| | Anthropic 案例 | 本机（本项目） | 倍数 |
|---|---:|---:|---|
| 工具定义全量载入 | 150,000 | 15,646 | 9.6× 小 |
| 优化后 | 2,000 | 1,397（名字） | — |
| 工具数 | 未公布 | 86 | — |

差了 **107 倍**（150,000 → 1,397）。这不是同一个量级的问题。

## 六项技术逐项判定

| # | Anthropic 的技术 | 你有吗 | 判定 |
|---|---|---|---|
| 01 | Tools as files（每个工具一个 `.ts`） | — | **不需要**：deferred tool 已按需给 schema，生成文件树只是换一种包装 |
| 02 | Load on demand | ✅ Claude Code 内置 | **已有**：deferred tools + `ToolSearch` 就是它 |
| 03 | Filter in code（沙箱内过滤再回模型） | ✅ `ctx_execute` / `ctx_batch_execute` | **已有** |
| 04 | Loops in code（轮询不绕回模型） | ✅ `download-agent-loop` skill | **已有** |
| 05 | Private by default（PII 换占位 token） | ❌ | **唯一缺口**，但只在处理 PII 时才要紧 |
| 06 | Skills（跑通的代码存成 skill） | ✅ `~/.claude/skills` 全家桶 | **已有** |

**六项里你已有四项（其中一项是 harness 自带的），真正缺的只有 05。**

## 真正值得做的（按性价比排序）

### 1. 按项目禁用不需要的 MCP server ⭐

三套逆向 MCP（camoufox + js-reverse + cua）合计 **190 工具 / 44,931 schema token = 全部的 73%**。
本项目 `x_videos-dowloads` 是 Rust 下载器，不是逆向项目——`cua-computer-use` 早就禁用了，
`camoufox-reverse` 和 `js-reverse-mcp`（134 工具 / 24,317 token）同理。

**✅ 已落地（2026-11-25）**：加进 `~/.claude.json` → `projects.<abs path>.disabledMcpServers`
（**per-project，不是全局**；别的目录照常 Connected，要用时 `/mcp` 里开回来）。

效果：常驻名字 **3,331 → 1,397**（camoufox 597 + js-reverse 1,277 + cua 752 + thread-manager 151 被摘掉，合计省 1,934）。

### 2. `thread-manager` MCP 是坏的 ⭐ —— **✅ 已修（2026-11-25）**

配置指向 `~/.claude/skills/thread-manager/dist/index.js`，该路径**不存在**：
实际装在 `~/.agents/skills/thread-manager/dist/`。每次连接报 `MODULE_NOT_FOUND`。

已改 `~/.claude.json` 里 `projects./Users/hgxszhj.mcpServers.thread-manager.args` 指过去，
实测能启动并注册 10 个工具。（它本来就在家目录项目的禁用名单里，要用仍需 `/mcp` 开启。）

### 3. codegraph 版本落后 —— **✅ 已升（2026-11-25）**

审计日志：`[CodeGraph] v1.6.4 is available (this server is running v1.6.2)`。

`codegraph upgrade` 只升 PATH 上的 shim，**MCP 跑的是另一个平台包**，要单独升：
`npm i -g @colbymchenry/codegraph-darwin-x64@1.6.4`（MCP 配置路径不用改）。
升级后旧索引要 `codegraph index -f` 全量重建（`sync` 不换引擎）。
⇒ 索引重建后 228 files / 5,014 nodes / **12,205 edges**（旧引擎 8,578）。

## 不要做的事

- **不要为 MCP 生成 `/services/{server}/{tool}.ts` 文件树。** 你的痛点是 1.4k token，不是 150k。
- **不要照抄那 20 行提示词。** 它是 Harness Notes 作者给 Claude Code 的重写，
  而且里面 `search.loadTool(name)` / `tool.toool` 之类的东西和 Claude Code 实际 API 不对应。
- **不要为「按需加载」再写一层工具。** `ToolSearch` 已经是它了。

## 05（Private by default）要不要补？

只有当 agent 要处理真实 PII 时才需要。当前这套 harness 里，
`exam-lookup` / `shanhu` 这两条线会碰到学员手机号、邮箱——那时再补一个占位符层。
现在补属于投机性实现。

## 复现

```bash
python3 -I scripts/mcp_token_audit.py
```

输出写到 `~/.cache/mcp-token-audit/mcp_token_audit.json`（**不写仓库**，免得每次跑都把工作区搞脏）。

会逐个 spawn MCP server、握手、`tools/list`、tiktoken 计数，输出上表 + `mcp_token_audit.json`。
已知：`thread-manager` 会 ERR（见上）；`codegraph` 在 `~/Downloads` 下没有 `.codegraph/` 索引会降级（从项目目录跑则正常）。
