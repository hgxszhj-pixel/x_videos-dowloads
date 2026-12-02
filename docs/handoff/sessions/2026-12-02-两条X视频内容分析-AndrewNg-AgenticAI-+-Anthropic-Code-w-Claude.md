# 2026-12-02 两条 X 视频内容分析 —— Andrew Ng《Agentic AI》课程 + Anthropic「Code w/ Claude」大会演讲

> 产物：`x_agent_memory/内容笔记-2127721417798267126.md`、`x_agent_memory/内容笔记-2127949641144811887.md`
> （+ `asr-<id>.txt`、`sheets-<id>/`）

## 任务
用户连发两条 X 推文问「视频的内容」：
① `x.com/HeyShobhan/status/2127721417798267126`（Andrew Ng agentic 课程，1h46m）
② `x.com/RahulTechX/status/2127949641144811887`（Claude Code 28 分钟）

## 结论

### ① Andrew Ng《Agentic AI》—— 真课，但推文是**逐字搬运** + 章节名有一处对不上
- 真实性：每页幻灯片页脚 **`Andrew Ng`** + **`DeepLearning.AI`** 徽标；封面 `Agentic AI / "Welcome!"`；讲义 `Introduction to Agentic Workflows`。
- **@HeyShobhan 的文案与 @AmitSha77280075（2026-11-17，1669 赞）一字不差**，连章节表都一样；
  视频是从 1280×720 **降码成 640×360** 重传。
- **「1 hour course」❌** → 实为 **1h45m52s**。
- **「1:20:30 self-improving AI agent loops」❌** → 那一段实际是 **Planning**（客服 agent / 邮件助理 / JSON 计划格式）；
  最接近"自我改进"的是 **Reflection 模式**，在 33:05。
- 内容结构：非 agentic vs agentic 工作流 → 自主度分级 → HumanEval 基准（GPT-3.5 48% / GPT-4 67%）→
  并行化 → eval（代码 vs LLM 裁判）→ **4 种设计模式（Reflection / Tool use / Planning / Multi-agent）** →
  实用技巧（错误归因、trace/span、few-shot、拆步骤、微调）→ Planning 示例 → 多 agent 团队与通信模式（层级 / 全互联）。
- **零代码画面**、**不绑任何框架**（无 AutoGen/LangChain/CrewAI/MCP；RAG 仅 1 次提及）。

### ② Anthropic「Code w/ Claude」大会演讲 —— 内容属实，但包装过度
- 画面是**舞台实录**（讲台 "AI" 徽标 + 每帧 "AI" 水印 + "Live"/"Q+A" 角标 + 观众提问 + QR 结尾卡），
  **不是**"某人开屏幕录的提示词教学"。
- **全片无任何姓名/头衔/署名** → "The engineer who created Claude Code from scratch" **无法从画面证实**；
  外部证据（YouTube 多个 1673s 重传的标题与章节表逐段吻合）指向 Boris Cherny 与 Anthropic 官方「Code w/ Claude」场次。
- 推文四项内容清单 **CLAUDE.md / memory 快捷键 / 并行会话 / 提示词写法** —— 画面里 **逐条可查**。
- 「纯金 / 300 美元课程不及 / 改变游戏」= 营销话术；「刚发的新视频」❌ —— 同内容最早可查发布于 **2026-05-18**（约 6.5 个月前）。

## 方法（沿用并强化上一条的方法）
- 直链/元信息：`api.vxtwitter.com/<user>/status/<id>`（免登录）。
- 下载：**8/16 路 Range 并行**（单连接 ~300 KB/s）；**必须按数字序拼接**（字典序会得到"大小对、内容坏"的文件）。
- 画面：`ffmpeg` 抽帧 → PIL 拼 2×3 sheet（烧 MM:SS）→ `multimodal-looker` 子代理读（**每条视频 3–5 个子代理并行**）。
- 小字复核：**macOS Vision OCR**（Swift + `VNRecognizeTextRequest`）。
- 出处：YT 章节表 / 描述里的原帖链接做交叉验证；同内容多渠道重传比对时长与章节。
- 听内容：faster-whisper small（**必须 `HF_HUB_OFFLINE=1`**，否则模型校验请求 SSL 失败 → 进程池全崩）。

## 踩坑
1. `rm -f secA/*.jpg` 这种 glob 删除会被 **blast-radius 守卫拦下**（无匹配文件 → 判定为"要删东西"）⇒
   批量抽帧前别写这类删除语句，或改成 `find … -delete` / 不删。
2. 并行 Range 下载的拼接顺序（见上）。
3. `faster-whisper` 的 HF 版本校验（见上）。
4. 640×360 低分辨率下，小字**必须** OCR 复核；同一画面不同子代理读出的结果会打架
   （本轮有一个把 `Andrej` 读成 `Anika`，一个把课程标题读成 "Agentic AI" 而另一个读成 "Practical Tips for Building Agentic AI"——两者其实是同一门课的不同讲义段）。

## 关联
- 上一条同会话笔记：`x_agent_memory/内容笔记-2127755234248122407.md`（Karpathy《How I use LLMs》后半段）
- 记忆：`video-provenance-yt-vtt-fingerprint-2026-12-02`、`x-video-fetch-recipe-2026-11-29`
