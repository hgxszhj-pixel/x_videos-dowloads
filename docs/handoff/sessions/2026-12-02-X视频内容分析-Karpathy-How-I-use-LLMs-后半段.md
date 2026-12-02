# 2026-12-02 X 视频内容分析 —— Karpathy《How I use LLMs》后半段（@crangerus 转推剪辑）

> 产物：`x_agent_memory/内容笔记-2127755234248122407.md`（+ `asr-2127755234248122407.txt`、`sheets-2127755234248122407/`）

## 任务
用户给一条 X 推文（`x.com/crangerus/status/2127755234248122407`）问「视频的内容？」。

## 结论（一句话）
视频**是真的 Karpathy 录屏**，但**不是新片**：是 @crangerus 把 Karpathy **2025-02-27** 的 YouTube
《How I use LLMs》（`EWvNQjAaOHw`，**131:12**，约 **301.7 万播放**）的**后 60+ 分钟（约 54%）**
剪出来重传，且中间还被剪掉约 4–5 分钟 ⇒ 推文的「70 分钟 / 顶配工作流 / Prompts→Context→Tools→Workflows」
是**加工过的叙事**，且模型栈（ChatGPT 4o / Grok 3 / Claude 3.5·3.7 / DALL·E 3）**过期 21 个月**。

## 关键证据链（都可复算）
1. **身份三证（屏上文字，非认脸）**：
   - 54:05 ChatGPT 个性化弹窗「Anything else ChatGPT should know about you?」= **`I am Andrej Karpathy. Yes - the AI researcher.`**（第一人称，最硬）
   - 31:05 `grok.com` 问候语 `Good morning, Andrej Karpathy`
   - 45:05 后台标签页 `Andrej Karpathy - YouTube`；37:05 Spotify 播客页标题 `Andrej Karpathy`，
     URL `open.spotify.com/show/3K4LRyMCP44kBbiOziwJ...` **与 YouTube 描述里的链接完全一致**（交叉验证）
2. **归属原片**：用 YouTube 自动字幕 VTT 反查片尾烧录字幕
   （片 66:03 "that's a pretty good intro for now" ↔ YT `131:06` 同句逐字一致）⇒
   本片 = YT 后半段；再在中段取 10 个锚点算偏移，偏移从 ~60:30 漂到 ~65:00 ⇒ **中间有剪辑**。
3. **内容结构**：YouTube 21 个章节 + 片内字幕 + 抽帧拼图（12 张 sheet，67 帧）三方对齐。
4. **转写核验**：1434 段覆盖 0:00–66:06.5，>12s 断档仅 1 处；
   **口播里 `Andrej`/`Karpathy` 0 命中** ⇒ 身份只来自屏上文字；
   `NotebookLM`/`Excalidraw`/`Grok`/`Veo` 口播 0 命中但画面里都有 ⇒ **画面 ≠ 口播，两侧都要查**。

## 方法（可复用）
- 取直链/元信息：`https://api.vxtwitter.com/<user>/status/<id>`（免登录）。
- 下载：**16 路 Range 并行**（单连接只有 300 KB/s）。
- 看画面：`ffmpeg` 每 60s 抽帧 → PIL 拼 2×3 sheet（烧 MM:SS）→ `multimodal-looker` 子代理读。
- 读小字：**macOS Vision OCR**（`swiftc` 编译一个 30 行 swift）——比缩略图可靠，**必须全分辨率复核人名/handle**。
- 听内容：faster-whisper small（8 进程 × 8 分块）+ YouTube VTT 互校。

## 踩坑（本轮实测）
1. **并行 Range 下载必须按数字顺序拼**：`cat part_*` 是字典序（`part_1, part_10, …, part_2`）⇒
   文件大小完全正确、**内容损坏**，只有解码时才报 `Invalid NAL unit size`。
2. **faster-whisper 要 `HF_HUB_OFFLINE=1`**：模型已缓存，但仍会去 huggingface.co 校验版本，
   SSL 失败 ⇒ 整个进程池崩、零输出。
3. **缩略图拼图上的小字会读错**：子代理把名字读成 "Anika"，全分辨率 OCR 是 "Andrej"。
   ⇒ 人名/handle 类字段一律 OCR 复核。
4. **VTT 自动字幕有滚动重复**：直接按 cue 打印会被重复行淹没，要先去重再按分钟归并。

## 关联
- 上一条同讲者笔记：`x_agent_memory/内容笔记-2126691905736003832.md`（CS25 讲座，第三次标题党）
- 抓取配方记忆：`x-video-fetch-recipe-2026-11-29.md`
