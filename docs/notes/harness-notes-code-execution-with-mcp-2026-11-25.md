# Harness Notes — Code Execution with MCP: 150,000 Tokens Down to 2,000

> 来源：X 推文 @franpradasAI（2026-11-24，76,130 播放 / 685 赞 / 77 转 / 1,128 收藏）
> 视频：https://x.com/franpradasAI/status/2125239279286985012
> 原始出处（视频页脚引用）：https://www.anthropic.com/research/code-execution-with-mcp
> 抓取日期：2026-11-25

## 视频实际形态（OCR 实测结论）

- 480×692 竖屏，24.13 s，723 帧，**纯音乐无人声**（faster-whisper 只识别出 `[0.00-24.00] Music`）
- 内容 = **一整页英文文章**，从头到尾不滚动、不切换；变化的只有橙色高亮带 + 六个图板的聚光框 + 动画计数器
- 页面署名 **Harness Notes**（2026 年 11 月），页脚明写 **`Independent notes, not affiliated with Anthropic`** ⇒ **第三方摘要，不是 Anthropic 官方提示词**
- 视觉：米白纸底（~#FAF8F2）、暖黑正文、赤陶橙强调色（~#C86B4E，标「模型」的方框）、柔和绿（~#4C7A5C，三个好消息标签）

## 标题 / 摘要（原文）

> **Code Execution with MCP: 150,000 Tokens Down to 2,000**
>
> Most MCP clients load every tool definition into context up front and pass every intermediate result through the model. Connected to thousands of tools, an agent reads hundreds of thousands of tokens before it reads the request. Anthropic's engineers turned MCP servers into code: every tool is a file, the agent opens only the files it needs and processes the data in a sandbox. In their example the tool context fell from 150,000 tokens to 2,000, a 98.7% saving in time and cost. We set out the six parts and give the prompt that sets them in Claude Code.

**摘要中译**：多数 MCP 客户端会预先把每个工具定义全部载入上下文，并把每份中间结果都过一遍模型。接上成百上千个工具后，agent 在读到请求之前就已读掉数十万 token。Anthropic 的工程师把 MCP 服务器变成代码：每个工具是一个文件，agent 只打开需要的文件，并在沙箱里处理数据。他们的示例里工具上下文从 150,000 降到 2,000 token，时间与成本省 98.7%。下面拆解六个部分，并给出在 Claude Code 里设置它们的提示词。

## Figure 1：六个部分

图注：*Six parts of code execution with MCP. Change boxes are the model; everything else runs as code in the sandbox.*

| # | 面板 | 图中文字 | 中译 |
|---|---|---|---|
| a | **Tools as files** | `$ /srv`, `manual/`, `get-document.ts`, `getdocument.ts`, `index.ts`, `load-document.ts`, `comm tools`, `other tools`, `context` | 工具即文件：每个工具一个 `.ts`，放在 `/srv/<server>/` 下 |
| b | **Load on demand** | `tool definitions in context 150,000` / `on demand 2,000` / `-98.7% time and cost` / `search.loadTool(name) reads 1 more / tool` | 按需加载：150,000 → 2,000，省 98.7% 时间与成本 |
| c | **Filter in code** | `getTool() = 10,000 rows` / `10,000 rows → 5 rows` / `Filtered in the sandbox, 5 rows reach the model` | 在代码里过滤：一万行 → 5 行，只有 5 行到达模型 |
| d | **Loops in code** | `skills /checklist`, `skills /SELF.md`, `check every 4 s`, `router /load checklist`, `handler: unknown` | 在代码里循环：轮询跑在沙箱里，不在模型里 |
| e | **Private by default** | `sheet → MCP client → checksum`, `mode: readall`, `final_1`, `readfinal.csv` | 默认私有：文本数据直接进表格，不经过模型 |
| f | **Skills** | `//skills`, `save-what-is-csv.ts`, `SKILL.md`, `(read working function)`, `saved next run` | 技能：跑通的代码存成 `.skills/<name>.ts` + `SKILL.md`，下次复用 |

## Listing 1：完整提示词（20 行，原文逐字）

> 副标题：*Fill in the braces. The rest runs as written.*
> 图注：*The full prompt, 20 lines. For fable 5.2 in Claude Code.*

```
 1  CODE MODE FOR MCP * FABLE 5.2
     (MCP SERVERS) {TASK} (PRIVATE FILES)
 2  01 TOOLS AS FILES
 3  Generate /services/{server}/{tool}.ts for every tool in {MCP SERVERS}.
 4  Each file: typed input, typed output, one callMCP Tool call.
 5  02 LOAD ON DEMAND
 6  Never load every definition. List /servers, open only what {TASK} needs.
 7  Add search,toolQuery, detail: name | description | full schema.
 8  03 FILTER IN CODE
 9  Filter, join and count tool results inside the sandbox.
10  Log a count and at most 5 rows back to the model, never the raw dump.
11  04 LOOPS IN CODE
12  Write polling, retries and branches as code that runs on its own.
13  No tool call → sleep round trips through the model.
14  05 PRIVATE BY DEFAULT
15  The client swaps {PRIVATE FILES} for {EMAIL_1}, {PHONE_1} tokens.
16  Read values go tool.toool: The model only ever sees the tokens.
17  Real values go tool.toool
18  06 SKILLS
19  Save working code to .skills/<name>.ts with a SKILL.md next to it.
20  Run all generated code in a sandbox with time and memory limits.
```

**逐行中译**

| 行 | 中译 |
|---|---|
| 1 | MCP 代码模式 * FABLE 5.2 —— （MCP 服务器）{任务}（私密文件） |
| 2 | 01 工具即文件 |
| 3 | 为 {MCP SERVERS} 中每个工具生成 `/services/{server}/{tool}.ts` |
| 4 | 每个文件：类型化输入、类型化输出、一次 MCP Tool 调用 |
| 5 | 02 按需加载 |
| 6 | 永远不要载入全部定义。只列 `/servers`，只打开 {TASK} 需要的 |
| 7 | 加上 search / toolQuery，detail 级别：name \| description \| 完整 schema |
| 8 | 03 在代码里过滤 |
| 9 | 在沙箱内部对工具结果做过滤、join、计数 |
| 10 | 只把计数和最多 5 行回传模型，绝不把原始数据整坨丢回去 |
| 11 | 04 在代码里循环 |
| 12 | 把轮询、重试、分支写成自己能跑的代码 |
| 13 | 「没有工具调用 → sleep」不要每次都绕回模型 |
| 14 | 05 默认私有 |
| 15 | 客户端把 {PRIVATE FILES} 换成 `{EMAIL_1}`、`{PHONE_1}` 这类占位 token |
| 16 | 真实取值直接交给工具：模型自始至终只看得见 token |
| 17 | 真实值直接交给工具 |
| 18 | 06 技能 |
| 19 | 把跑通的代码存成 `.skills/<name>.ts`，旁边放一个 `SKILL.md` |
| 20 | 所有生成的代码都在沙箱里跑，并设时间与内存上限 |

### OCR 低置信度标注（重要）

- **第 16 / 17 行**是全片最难辨认处（置信度约 60–70%）：
  - 第 16 行开头读作 **"Read"** 但也可能是 "Real"（按语义 "Real values go to the tool: the model only ever sees the tokens." 更通顺）
  - 令牌形似 **`tool.toool`**，疑为 `tool.toTool` / `tool.tool` 的排版或转写错误
  - 尾句 **"The model only ever sees the tokens."** 清晰可信
- 第 4 行 `one callMCP Tool call.` 的连写确实在画面里（原意应为 `one call.` + `MCP Tool call.`）
- 第 7 行 `search,toolQuery, detail:` 的缺空格也在画面里
- 第 1 行的分隔符渲染成 `*`，可能是 `·`

## 与 Anthropic 官方原文的对照

官方工程博客 <https://www.anthropic.com/research/code-execution-with-mcp>（`/engineering/` 旧路径 308 跳转到 `/research/`）的五个 Benefits 小节与视频六段对应关系：

| 官方小节 | 视频段落 |
|---|---|
| Progressive disclosure | (a) Tools as files + (b) Load on demand |
| Context efficient tool results | (c) Filter in code |
| More powerful and context-efficient control flow | (d) Loops in code |
| Privacy-preserving operations | (e) Private by default |
| State persistence and skills | (f) Skills |

官方原话：*"the agent discovers tools by exploring the filesystem … This reduces the token usage from 150,000 tokens to 2,000 tokens—a time and cost saving of 98.7%."*

**需要保留的怀疑**：
- 98.7% 来自**单一案例**（Google Drive 会议纪要 → Salesforce），Anthropic 未公布 benchmark、模型、工具数量与 token 计数方式
- Anthropic 自己另有更小的数字：Tool Search Tool 约 77K → 8.7K；Programmatic Tool Calling 43,588 → 27,297
- 官方明确提示：跑 agent 生成的代码需要安全执行环境，复杂度与运维开销高于直接调工具
- 视频里的 20 行提示词是 **Harness Notes 作者的重写**，不是 Anthropic 官方发布的提示词

## 媒体文件

- 视频：`assets/harness-notes-code-execution-with-mcp.mp4`（736 KB，原始 480×692；OCR 的原始素材就是它，可复看核对）
- 逐帧图（临时，**未入库**）：`~/.claude/jobs/1d86c114/tmp/xvid/frames/`（2 fps 共 48 张）、`kept_0.3/`（感知去重后 22 张）
