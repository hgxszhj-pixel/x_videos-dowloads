# Claude Code 本地开发可执行清单（playbook）

> 2026-12-03 汇总。来源：三条 AI 课程/大会视频的内容核实结论（见 `x_agent_memory/内容笔记-*.md`）
> —— Karpathy《How I use LLMs》、Andrew Ng《Agentic AI》、Anthropic「Code w/ Claude」（Boris Cherny）。
> 目标：把视频里的方法论翻译成**本机每天写代码能直接执行的动作**。

## 0. 三条视频各贡献了什么

| 视频 | 本质 | 可迁移点 |
|---|---|---|
| Karpathy《How I use LLMs》（2025-02，YouTube 131 min，X 上流传的是剪到 66 min 的后半段） | 把 LLM 当"初级分析师/同事"：上下文 → 工具 → 人工确认 → 自己怀疑产物 | 上下文优先、工具优先、**对模型给的数保持怀疑** |
| Andrew Ng《Agentic AI》（DeepLearning.AI） | agentic 工作流 + 4 种设计模式 + **evals 与错误归因** | 方法论密度最高：先建 eval → 看 trace → 归因到层 → 只改那层 |
| Anthropic「Code w/ Claude」（大会演讲，Boris Cherny） | Claude Code 官方最佳实践：权限分层 / 记忆分层 / 工具 / 并行多开 | 唯一直接讲本机这条工具的一条 |

## 1. 13 条按阶段的执行清单

### 动手前
1. **上下文给足**（Boris "Tip #5/#6"：上下文越多模型越强，但上下文要花时间调）
   → 判断每条信息是"每次都要懂"还是"偶尔才要"，分别放常驻 / skill / command / 文件。
2. **计划写成三列**：步骤 → **验证命令** → 完成判据（Andrew Ng 的 plan-as-JSON 换成人话版）。
3. **内部比较 2–3 个方案**再落一个：改动量 / 风险 / 可回滚性，把"选了哪个、为什么"写进计划。

### 执行中
4. **危险命令逐条确认**（Boris：Cursor 每条命令都要人确认）——本机已用 `ask` 规则兜住 `rm -rf` / force-push。
5. **并行化**：互不相干的改动各起 worktree / 后台任务，别在一个工作区串行等
   （Andrew Ng：3 次并行搜索 → 9 个并行抓取；Boris "Multi-claude"：终端标签 / worktrees / SSH+TMUX / GH Actions）。
6. **选工具前先判层**：prompt / 检索 / 工具 / 模型 / 代码（Andrew Ng 的 Possible causes）。

### 收尾
7. **改规则或 prompt 必须跑分**：`scripts/review_eval.py` + `revert_rate.py`，差值不超噪声就回退；
   先建 ~20 条最小集起步（Andrew Ng："Quick and dirty is ok to start!"）。
8. **核模型给的数**：表格 / 结论 / 代码要自己验一遍（Karpathy 当场质疑模型算出的 1.7 万亿）。
9. **失败归因到层再改**：prompt 层改措辞与示例 / 检索层改召回排序 / 工具层改参数降级 /
   模型层换模型或分步 / 代码层才动实现。
10. **反思提前**：方案阶段就过独立 critic 子代理（Reflection 模式），别等写完再评。

### 环境层
11. **配置三层**：项目 `CLAUDE.md`（共享，入库）/ `CLAUDE.local.md`（个人，不入库）/ `~/.claude/`（跨项目）。
12. **派子代理写清三件事**：角色、通信方式（只回结论 or 可追问）、验证动作。
13. **模型/档位按任务形状选**：评审 / 扫库用便宜模型，主力编码用主力模型，改 prompt / 规则用强模型
    （Karpathy："Be aware of the model you're using, pricing tiers"）。

## 2. 可直接贴进 CLAUDE.md 的 6 段

```markdown
## 计划格式（动手前）
计划一律三列：步骤 → 验证命令 → 完成判据。多步任务先计划再动手；
用户已说"直接做"时不复述计划，但仍要在内部走完这三列。

## 上下文优先
给模型的上下文越多越强，但上下文要调：常驻只放"每次都要懂"的，
按需放 skill / command / 文件。每次新增常驻内容前先问：这条是每次都要，还是偶尔才要？

## 改动前先比较
改动 ≥2 处时，先比较 2–3 个方案（改动量 / 风险 / 可回滚性），
在计划里写清"选了哪个、为什么、另一个为什么不用"；
只有语义有分歧或操作不可逆时才问用户。

## 失败归因到层
复盘先定位坏在哪一层：prompt / 检索 / 工具 / 模型 / 代码。哪层坏改哪层。

## 改规则要跑分
改了 CLAUDE.md / rules / prompt ⇒ 跑 scripts/review_eval.py + revert_rate.py，
差值不超噪声就回退（判据 criteria H11）。先建 20 条左右的最小集，quick-and-dirty 起步。

## 并行与多 agent
互不相干的改动各起一个 worktree / 后台任务，不在一个工作区里串行等。
派子代理写清：角色、通信方式（只回结论 or 可追问）、验证动作。
```

**落地状态（2026-12-03）**：第 3/4/6 段已进全局 `~/.claude/CLAUDE.md`（执行哲学层）；
第 5 段（改规则要跑分）也已进全局；第 1/2 段是本仓 `CLAUDE.md` 的补充项，可选择性贴入。

## 3. 每次任务收尾的 8 问

1. 我改的这一层，真是坏的那一层吗？
2. 计划里每步的验证命令**真跑过**吗？（不是"应该过了"）
3. 改的是规则 / prompt 吗？跑分了吗？差值超噪声了吗？
4. 模型给的数字 / 结论我自己核过吗？
5. 新增的上下文放对层了吗（常驻 vs 按需）？
6. 有没有本该并行、却被我串行等的事？
7. 模型 / 档位选对了吗？
8. 别人能复算我的结论吗？（有命令、路径、时间戳、原文引用）

## 4. 不要照抄的 4 点

- **Boris 是 2026-05 的官方口径**（`/vibe`、`ctrl+r`、SDK 支持语言列表、`managed-settings.json` 路径）⇒ 用前先 `claude --help` 核。
- **Andrew Ng 的 HumanEval 数字**（GPT-3.5 48% / GPT-4 67%）是 2024 基准 ⇒ 别拿来做 2026 的选型依据。
- **"不绑任何框架"是课程取向**，不是通用建议（本机已有 codegraph MCP，不需要 AutoGen 之类）。
- **Boris 的 "Propose fixes → 用户挑一个" 与本地「自决白名单」冲突**
  （`rules/common/instincts.md` 明确说命名 / 文件组织 / 措辞等默认自决、不向用户索取 input）
  ⇒ 用上面第 3 条的"内部比较 + 说明理由"改写，**别照抄成打断用户**。

## 5. 本机已有、不要重复造

`review_eval.py` · `revert_rate.py` · `eval_trace.py` · `heuristic_judge_trace.py` · `mutation_smoke.sh` ·
`code-review-canonical`（隔离 reviewer）· skill `criteria`（H1–H12 判据）· NDJSON trace（5 元组）·
git worktrees / gitbutler · context-optimizer 的 scout + runner（Haiku 分工）· 双份拷贝同步约定
（`scripts/` 是源，`.git/hooks/` 是安装副本）

## 关联
- 三条视频的完整核实笔记：`x_agent_memory/内容笔记-2127755234248122407.md`（Karpathy）、
  `…-2127721417798267126.md`（Andrew Ng）、`…-2127949641144811887.md`（Anthropic）
- 核实流程已固化成 skill：`~/.claude/skills/x-video-provenance/SKILL.md`
- 全局规则：`~/.claude/CLAUDE.md`（执行哲学 / 13 Rules / 落位五选一）
