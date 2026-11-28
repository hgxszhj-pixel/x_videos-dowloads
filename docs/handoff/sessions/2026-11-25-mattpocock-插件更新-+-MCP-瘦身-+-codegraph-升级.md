# 2026-11-25 — mattpocock 插件更新 + docs/agents 模板刷新 + MCP 瘦身 + codegraph 升级

日期：2026-11-25
范围：**本仓代码零改动**（只改 `CLAUDE.md` + `docs/agents/` 三个文件 + `HANDOFF.md`；其余全是库外的全局配置）。会话后期工作区有**另一会话**在改 `exam-lookup/*.py`，不是本轮的。

---

## 一、mattpocock-skills 插件：第二次升级，发现 `plugin update` 会**谎报**

### 起因

用户「更新一下mattpocock/skills」。2026-11-09 已升到 1.3.2 / SHA `4ae2317`。

### 第一次跑：真的已是最新

```bash
claude plugin marketplace update mattpocock   # ok（重新 clone 到 HEAD）
claude plugin update mattpocock-skills@mattpocock -y
# → "already at the latest version (1.3.2)"
```

GitHub API 核对：`mattpocock/skills` main HEAD = `4ae2317` (2026-10-31)，最新 release = v1.3.2 (2026-10-29) ⇒ 当时确实无更新。安装目录与 marketplace clone `diff -rq` **字节一致**（只差 `.in_use` 标记）。

### 但 16 天后（本次）真上游前进了，`plugin update` 仍然谎报

上游 main 到了 `d6539114` (2026-11-24)，比已装的 `4ae2317` **领先 11 个提交**。

```bash
claude plugin marketplace update mattpocock          # ok，clone 已到 d6539114
claude plugin update mattpocock-skills@mattpocock -y # → "already at the latest version (1.3.2)" ❌
```

`installed_plugins.json` 的 `gitCommitSha` **纹丝不动**仍是 `4ae2317`。

**根因**：这 11 个提交**没动 `plugin.json` 的 `version` 字段**（仍写 `1.3.2`），而 `plugin update` 比的就是版本字符串 ⇒ 短路返回 `up_to_date`，**连 cache 都不刷新**。

> 这是 2026-10-15 记录的同一个坑的**第三次复发**，但症状变了：11-09 的结论「先 `marketplace update` 再 `plugin update` 就够了」这次**不够用**——那条只解决 catalog 缓存滞后，解决不了 version 字符串相等时的短路。

### 有效解法（本次实测）

```bash
claude plugin uninstall mattpocock-skills@mattpocock   # 必须卸 —— update 短路了
claude plugin install  mattpocock-skills@mattpocock   # 重装才拿到新 SHA
```

装完 `gitCommitSha` = `d6539114`，cache 与 clone `diff -rq` 字节一致。

**连带坑**：`marketplace update` 的日志是 `Replacing the existing marketplace clone…` ⇒ **旧提交在新 clone 里没了**。想 diff 新旧得先 `git fetch origin <old-sha>` 把旧提交拉回来。

### 这 11 个提交的实际影响面（`git diff 4ae2317..d6539114`）

| 文件 | 变了吗 | 后果 |
|---|---|---|
| `.claude-plugin/plugin.json` | **未变** | 注册的 skill 集合不变 |
| `skills/engineering/setup-matt-pocock-skills/` | **未变** | 本仓 `docs/agents/` 三个模板副本**仍然有效**，不用再刷 |
| `skills/in-progress/chief-of-staff/` | 变了 | 在盘但**未注册为 skill**，对本仓无影响 |
| `skills/in-progress/software-factory/` | 变了 | 同上 |
| `.github/workflows/check.yml` + `scripts/check-frontmatter.mjs` | 新增 | CI 校验每个 SKILL.md frontmatter 能被安装器的 YAML parser 解析 |

把上游那个校验脚本用 PyYAML 移植了一份跑在**已装插件**上：**39 个 SKILL.md 全部解析通过**（无重复键、`name`/`description` 均非空）⇒ 下次重启不会有 skill 因 YAML 挂掉。

---

## 二、`docs/agents/` 三个文件刷新到上游 1.3.2 模板

2026-11-09 那轮发现本仓 `docs/agents/` 是手写旧版（写着 `to-issues` skill，上游已改名 `to-tickets`；缺 GitHub 原生子 issue / 依赖边约定；`domain.md` 指向不存在的 `CONTEXT.md`）。上游 changelog 明写「Re-run `/setup-matt-pocock-skills` to refresh `docs/agents/`」。

本轮按 1.3.2 seed 模板重写（`setup-matt-pocock-skills/` 下的三个文件），**与上游字节一致**（`diff -q` 通过）：

| 文件 | 内容 |
|---|---|
| `docs/agents/issue-tracker.md` | GitHub tracker 模板（`--parent` / `--blocked-by` / `search_tools` / wayfinding 段） |
| `docs/agents/triage-labels.md` | 五个 canonical role 映射表 |
| `docs/agents/domain.md` | single-context 布局 + GLOSSARY/ADR 消费规则 |
| `CLAUDE.md` | Agent Skills 表加一行 `Domain docs` |

**没有**创建 `GLOSSARY.md` —— 上游模板明写「If any of these files don't exist, proceed silently」，`/domain-modeling` 会懒创建。

**补建 4 个 GitHub label**（仓里原本只有 `wontfix`）：
`needs-triage` / `needs-info` / `ready-for-agent` / `ready-for-human`。

模板里每个 gh 命令都对着本机 `gh 2.101.0` 验过存在（`--parent` / `--blocked-by` / `--add-sub-issue` / `--add-blocked-by` / `gh issue view --json blockedBy`）。

---

## 三、X 视频分析 → 判定「Code Mode 不必上」

用户给一条 X 推文：`https://x.com/franpradasAI/status/2125239279286985012`（@franpradasAI，西语，76,130 播放 / 1,128 收藏，2026-11-24）。

### 视频实际形态（**与一开始的假设相反**）

- 480×692 竖屏 / 24.13 s / 723 帧 / **纯音乐无人声**（faster-whisper 跑出唯一一段 `[0.00-24.00] Music`）
- 内容 = **一整页英文文章**（不滚动不切），只有橙色高亮带 + 六个图板聚光框 + 计数器在动，逐段点亮 6 个章节
- 署名 **Harness Notes**（2026 年 11 月），页脚明写 **`Independent notes, not affiliated with Anthropic`** ⇒ **第三方摘要，不是 Anthropic 官方提示词**
- 主题 = Anthropic 的 *Code Execution with MCP*（Claude Code 的 Code Mode 基础）：工具变成文件 + 按需加载，**150,000 → 2,000 tokens（省 98.7%）**

### 六项技术

`01 Tools as files` · `02 Load on demand` · `03 Filter in code` · `04 Loops in code` · `05 Private by default` · `06 Skills`

附完整 20 行提示词 + 中译 + OCR 低置信度标注（第 16/17 行 `tool.toool` 只有 60–70% 置信度）→ `docs/notes/harness-notes-code-execution-with-mcp-2026-11-25.md` + `docs/notes/assets/*.mp4`。

### 实测本机：差 45 倍

脚本 `scripts/mcp_token_audit.py`（逐个 spawn MCP server → `tools/list` → tiktoken `cl100k_base` 计数；结果写 `~/.cache/mcp-token-audit/`，不写仓库）。

| server | 工具 | schema token | 名字常驻 token | 本项目启用 |
|---|---:|---:|---:|---|
| cua-computer-use | 56 | 20,614 | 752 | ❌ |
| camoufox-reverse | 44 | 12,539 | 597 | ❌ |
| js-reverse-mcp | 90 | 11,778 | 1,277 | ❌ |
| thread-manager | 10 | 1,205 | 151 | ❌（家目录已禁） |
| codegraph | 1 | 411 | 13 | ✅ |
| mempalace | 19 | 1,643 | 352 | ✅ |
| context-mode | 11 | 6,498 | 127 | ✅ |
| oh-my-claudecode | 55 | 7,094 | 905 | ✅ |
| **合计（全机配置）** | **286** | **61,782** | **4,181** | |
| **本项目启用** | **86** | **15,646** | **1,397** | |

**关键**：Claude Code 把 MCP schema **deferred** 了——常驻在系统提示里的只有**工具名字**。真实常驻 = 1,397 token，不是 61,782。对比 Anthropic 的 150,000，**差 107 倍**。

> **2026-11-28 复测修正**：上表在「配置去重 + `thread-manager` 路径修好 + 审计脚本补读 `~/.mcp.json` scope」之后重测。原表（276 工具 / 60,525）漏了 `codegraph` + `mempalace`（定义已挪到 `~/.mcp.json`，脚本只读 `~/.claude.json`），且 `thread-manager` 当时 ERR 计 0 ⇒ 现为 286 工具 / 61,782。**结论不变**（量级仍差两个数量级 ⇒ 不上 Code Mode）。

### 逐项判定

| # | 技术 | 你有吗 |
|---|---|---|
| 01 | Tools as files | 不需要（deferred 已按需给） |
| 02 | Load on demand | ✅ **Claude Code 内置**（deferred tools + `ToolSearch`） |
| 03 | Filter in code | ✅ `ctx_execute` / `ctx_batch_execute` |
| 04 | Loops in code | ✅ `download-agent-loop` |
| 05 | Private by default | ❌ **唯一缺口**，只在碰真 PII 时要紧 |
| 06 | Skills | ✅ `~/.claude/skills` 全家桶 |

**六项里四项已有（其中一项是 harness 自带），真缺的只有 05。** ⇒ 判定**不上 Code Mode**，不为 MCP 生成 `/services/{server}/{tool}.ts` 文件树。

---

## 四、执行：per-project 禁用 + 坏配置清理 + codegraph 升级

### 4.1 逆向 MCP 三兄弟 → 本项目禁用（134 工具）

`~/.claude.json` → `projects.<绝对路径>.disabledMcpServers` 是**按项目**的，不是全局。

```json
"disabledMcpServers": [
  "cua-computer-use", "sequential-thinking", "shadcn", "miniapp-reverse-mcp",
  "camoufox-reverse", "js-reverse-mcp"   // ← 本轮新增这 2 条
]
```

实测：本项目 `⊘ Disabled for this project`，`~/Downloads` 仍 `✔ Connected` ⇒ 别的目录的逆向工作线不受影响，**要用时 `/mcp` 里开回来**。

效果：工具 220 → 86，常驻名字 **3,331 → 1,397 token**（省 1,934，占 MCP 常驻成本 58%）。

> 踩坑：一开始用 json 覆盖写，把原有的 4 条**冲掉了**；diff 时发现后合并成并集修正。改前要 diff 备份。

### 4.2 `thread-manager` MCP 是坏的

配置指向 `~/.claude/skills/thread-manager/dist/index.js`，**该路径不存在**（实际装在 `~/.agents/skills/thread-manager/dist/`）⇒ 每次连接 `MODULE_NOT_FOUND`。改成 `.agents` 路径后实测能启动、注册 8 个工具。

（注：它本来就在家目录项目的 `disabledMcpServers` 里 ⇒ 仍需 `/mcp` 开启才用得上。）

### 4.3 codegraph 冲突清理

`claude mcp list` 一直报 `Conflicting scopes`：同名 server 在两个 scope 各有一份，**OAuth token 按 endpoint 存**。

- `~/.mcp.json`（家目录，project scope）里的 codegraph 指向一个**已删的** `~/.npm/_npx/febab48ff478372d/...` ⇒ 连不上。真身在 `~/.local/lib/node_modules/@colbymchenry/codegraph-darwin-x64/bin/codegraph`
- `~/.claude.json` 的 `projects.x_videos-dowloads.mcpServers.codegraph` 是 local scope 的重复项 ⇒ 删
- `~/.claude.json` 的 `projects.~.mcpServers.mempalace` 与 `~/.mcp.json` 的重复 ⇒ 删一份

结果：`Conflicting scopes` 警告**彻底消失**，codegraph ✔ Connected。

> 踩坑：`claude mcp remove <name> -s project` **只动 `.mcp.json`**（仓库根那份），不动 `~/.claude.json` 的 `projects.<path>.mcpServers`（那才是 "local" scope）。必须手改 JSON。

### 4.4 codegraph 1.6.2 → 1.6.4（双包坑）

`codegraph upgrade` 报「✓ `codegraph` on your PATH now reports v1.6.4」——**但 MCP 跑的不是 PATH 上那个**：

| 包 | 角色 | 升级后 |
|---|---|---|
| `@colbymchenry/codegraph` | PATH 上的 shim（`~/.local/bin/codegraph`） | 1.6.4 ✅ |
| `@colbymchenry/codegraph-darwin-x64` | **平台二进制，MCP 配的就是它** | 仍 1.6.2 ❌ |

单独升平台包（MCP 配置路径不用改）：

```bash
npm i -g @colbymchenry/codegraph-darwin-x64@1.6.4
```

旧索引要全量重建（`sync` 只重读变更文件、不换引擎）：

```bash
codegraph index -f /Users/hgxszhj/x_videos-dowloads
# → 228 files / 5,014 nodes / 12,205 edges（旧引擎 11,033 ⇒ 多找出 1,172 条边）
```

---

## 五、坑清单

1. **`claude plugin update` 不可信** —— version 字符串相等时短路返回 `up_to_date` 且不刷新 cache。判断新旧只能比 `installed_plugins.json` 的 `gitCommitSha`；不一致就 uninstall + install。
2. **`marketplace update` 会替换整个 clone** ⇒ 旧提交消失，diff 前先 `git fetch origin <old-sha>`。
3. **`disabledMcpServers` 是 per-project**（在 `~/.claude.json` 的 `projects.<path>` 里），不是全局；且改的时候要**并集**不要覆盖。
4. **`claude mcp remove -s project` 只动 `.mcp.json`**，不动 `~/.claude.json` 的 local scope 副本。
5. **同名 MCP server 必须只留一份**，否则 `Conflicting scopes` + OAuth token 按 endpoint 存 ⇒ 认证不互通。
6. **`codegraph` 有两个 npm 包**，`upgrade` 只升 shim，MCP 用的平台包要单独升。
7. **codegraph 升级后 `sync` 不够**，要 `index -f` 全量重建。
8. **`~/.claude.json` 用 `json.load` → `json.dumps(indent=2, ensure_ascii=False)` 往返字节一致** ⇒ 可安全用它改配置而不炸格式（仍要备份）。
9. **视频 OCR 别信「西语口播」的猜测** —— faster-whisper 先跑一遍能证明有没有人声；本例是纯音乐 + 一整页静态英文文章，只能靠抽帧 OCR。

## 六、产出

| 路径 | 内容 |
|---|---|
| `docs/notes/harness-notes-code-execution-with-mcp-2026-11-25.md` | 视频逐帧原文 + 六段拆解 + 20 行 prompt 中英对照 + OCR 低置信度标注 + 官方原文对照 |
| `docs/notes/assets/harness-notes-code-execution-with-mcp.mp4` | 原片 736 KB（OCR 原始素材，可复看核对） |
| `docs/notes/code-mode-assessment-2026-11-25.md` | 完整评估（实测表 + 逐条判定 + 两个待修 + 复现命令） |
| `scripts/mcp_token_audit.py` | 可重跑的 MCP schema token 审计脚本（结果落 `~/.cache/mcp-token-audit/`，不写仓库） |
| `docs/agents/` 三个文件 + `CLAUDE.md` | 刷新到上游 1.3.2 模板（本仓唯一代码侧改动） |

备份：`~/.claude.json.bak.20261125`、`~/.mcp.json.bak.20261125`。

## 七、记忆同步

- `~/.claude/projects/-Users-hgxszhj-x-videos-dowloads/memory/mcp-agent-trim-2026-10-15.md` → 新增「2026-11-25 复测」段（实测表 / 六条判定 / per-project 禁用机制 / 五个坑 / codegraph 双包坑）+ `MEMORY.md` 索引行
- `~/.claude/projects/-Users-hgxszhj-x-videos-dowloads/memory/reverse-mcp-wiring.md` → 标注本项目已禁用、全局接线仍在
- `~/.claude/projects/-Users-hgxszhj-x-videos-dowloads/memory/claude-plugins-official-marketplace-lag-2026-10-15.md` → 新增「2026-11-25 复验：version 字符串相同时 `plugin update` 谎报 up_to_date ⇒ 必须 uninstall+install」
