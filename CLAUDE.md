# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

@AGENTS.md

@andrej-karpathy-skills:karpathy-guidelines

---

# 项目定位

Rust **bin-only** 视频下载器（二进制名 `x-video-downloader`），CLI + Dioxus 0.7 GUI 双模式。
多平台解析：X/Twitter / TikTok / 抖音 / Bilibili / 图灵 / 智学云 / 珊瑚(SHANHU) / NNYY。

`exam-lookup/` 是**同仓内独立的 Python 子项目**（本地备考查题站，零第三方依赖，
sqlite fts5+trigram）。它与 Rust 主程序没有代码依赖，改动互不影响；别把它当 Rust 代码的一部分。

---

# 构建与验证命令

> ⚠️ 本 crate **bin-only（无 `[lib]` 目标）**：`cargo test --lib` 会报
> `no library targets`，必须用 `--bins`。

```bash
cargo test --bins                          # 全部单测
cargo test --bins <filter>                 # 跑单个测试，如 cargo test --bins hls_parse
cargo build                                 # Debug 构建
cargo build --release                      # opt-level=3 + LTO + codegen-units=1 + strip
cargo clippy --all-targets -- -D warnings  # lint 必过（pre-commit 与 eval-gate 都卡这条）
cargo fmt                                   # rustfmt.toml：max_width=100
bash scripts/mutation_smoke.sh smoke       # 变异测试，防 AI 假测试
```

**没有 `cargo verify` 这个 cargo 别名**（`cargo verify` → `error: no such command`）。
上面的 `cargo test --bins` → `cargo build` → `cargo clippy` 三连才是启动验证动作。
详见 [`~/.claude/skills/cargo-verify-on-startup/SKILL.md`](~/.claude/skills/cargo-verify-on-startup/SKILL.md)。

**Rust 单测全部内联在 `src/**/*.rs` 的 `#[cfg(test)]` 模块里** —— `tests/` 目录只有 Python
脚本，没有 Rust 集成测试。新增测试就写在被测文件末尾的 `#[cfg(test)] mod tests`。

**Bench 不是 criterion**：`benches/*` 用 `harness = false` 自定义计时，bench crate 通过
`#[path = "../src/hls/parser.rs"] mod hls_parser;` 直接引用源码。

---

# 架构大图

```
URL
 └─ get_video_info (src/resolver_chain.rs)  ← 埋 trace: cli_resolve / cli_resolve_attempt[_done]
      解析顺序 **按 URL 分叉**（这是最容易看错的一段）：
      · x.com/twitter  → FxTwitter → yt-dlp        （Scrapling 走不到，ytdlp 失败即返回错误）
      · 其他平台        → ResolverRegistry 主 resolver → yt-dlp → FxTwitter → Scrapling
        ResolverRegistry (src/platform/mod.rs): 全局单例, 首次调用按 config 构建并冻结为 Arc;
        按 hostname 选主 resolver, 主失败则并发跑其余 resolver + 默认 YtDlpResolver(每个 5s timeout)
        实现 trait: PlatformResolver (src/platform/base.rs)
        已注册: DouYin / TikTok / Bilibili / YouTube / Nnyy / ZhiXueYun(feature) / TulingPython / Shanhu
        默认兜底: YtDlpResolver
 └─ decide_path (src/commands/download/dispatch.rs)  ← 纯函数, 不做 I/O
      DownloadStrategy::Native → strategy_native.rs  (reqwest + Authorization header)
      DownloadStrategy::Hls    → HLS 路径
      Default / YtDlp         → strategy_ytdlp.rs   (yt-dlp 子进程)
      CLI --direct             → strategy_direct.rs   (跳过解析, m3u8 自动识别)
 └─ 下载
      普通文件  → src/downloader/parallel.rs (默认 4 线程分段, + merge.rs 拼接)
      m3u8      → src/hls/ (parser / crypto AES-128-CBC / downloader 并发分段)
 └─ src/muxer.rs  (ffmpeg: mux = -c:v copy / -c:a aac; mux_with_quality 才重编码;
                  check_ffmpeg / mux / mux_with_quality / download_and_mux)
 └─ 输出文件 + src/commands/download/history_writer.rs 写历史
```

**GUI 是与 CLI 并行的第二套下载实现**（`src/gui_dioxus/`）：`store.rs` 存 `AppState`
（Dioxus Signal），`app.rs` 是 `AppComponent`，`handlers.rs` 落下载实现，`poller.rs`
轮询进度 coroutine，`bridge.rs` 用 `document::eval()` 注入 JS 把外部浏览器拖入的 URL
推回 Rust。

关键差异：GUI **不经过** `commands/download/` 与 `resolver_chain::get_video_info`，
而是在 `handlers.rs` 里**自建 `ResolverRegistry`**（局部变量，非全局单例）后直接调
`downloader::VideoDownloader`。两条路只共享 `platform/`、`downloader/`、`hls/`、
`muxer.rs`、`core/trace.rs`、`history.rs`。

⇒ 改 `commands/download/strategy_*.rs` **不会**影响 GUI 行为，反之亦然。
改下载核心时两边都要看；只改一边的 bug 报告多半来自另一边。

**Trace**：`src/core/trace.rs` 写 NDJSON 到
`~/.local/share/x_videos-dowloads-trace/YYYY-MM-DD/<session_id>.ndjson`，
5 元组 schema（`ts/session_id/step/input/output/duration_ms`）见
[`docs/dna/trace-schema.md`](docs/dna/trace-schema.md)。下游脚本
`scripts/eval_trace.py` / `scripts/heuristic_judge_trace.py` / `scripts/trace_link.py` 消费它。
测试态用 `set_test_trace_dir()`（**thread-local**，不要用 `X_VIDEOS_TRACE_DIR` env —— 并行用例会互相踩）。

**平台鉴权类 resolver 是特例**：`src/platform/shanhu*.rs`、`zhixueyun*.rs`、`tulingpython.rs`
需要 cookie / token 注入（Chromium、ego-lite、drission CDP），与 `youtube.rs`/`tiktok.rs`
这类纯 URL 解析器不是一类东西。

---

# Commit 规则（Intent Lock）

每次 commit message 必须包含一行 `Intent: <一句话>`，否则被 `.git/hooks/commit-msg` 拒绝。

`commit-msg` 是 **7 段顺序门禁**（Intent Lock → HANDOFF size guard → open_loops schema →
memory-prompt → eval-gate → Ref-trace 注入 → DID/VC trailer），
每段的触发条件与逃生口见 [`docs/dna/commit-gates.md`](docs/dna/commit-gates.md)。

**双份拷贝**：门禁脚本源在 `scripts/git_hooks/*`（git 跟踪），安装副本在 `.git/hooks/*`。
改完源必须跑 `bash scripts/install_git_hooks.sh` 同步，否则生效的是旧版本。

详见 [`scripts/README_intent_lock.md`](scripts/README_intent_lock.md)。

---

# 编程理念

**核心原则**: 谨慎优于速度，简单优于复杂，直接解决当前问题而非预判未来需求。

---

# Agent Skills

| Task | Location |
|------|----------|
| Issue tracker | `docs/agents/issue-tracker.md` |
| Triage labels | `docs/agents/triage-labels.md` |
| Domain docs | `docs/agents/domain.md` |
| GitNexus | See `.claude/skills/gitnexus/*/` |
| 下载策略端到端 | `.claude/skills/download-agent-loop/SKILL.md` |
| 开发流程手册 | [`docs/notes/claude-code-playbook-2026-12-03.md`](docs/notes/claude-code-playbook-2026-12-03.md)（三条 AI 课程提炼的可执行清单：计划三列 / 上下文优先 / 归因到层 / 改规则要跑分 / 并行与多 agent 协议） |

# DNA（分档派 + 消灭派，2026-09-13 采纳）

AI 编辑代码前**按档 grep** 三份文档，把"踩过的坑不再踩"从口头约定升级为流程约束。**不每轮必读** — 见表格"何时读"列,仅在该列触发时查；常规改动直接动键盘。

| 文档 | 何时读 | 核心规则 |
|------|--------|---------|
| [`docs/dna/三档地盘.md`](docs/dna/三档地盘.md) | **任何编辑前** | 🟢 自由档 / 🟡 审查档 / 🔴 禁止档 — 🔴 档（平台 endpoint、鉴权/cookie 注入、浏览器 flag）改前必 grep `~/.claude/projects/-Users-hgxszhj-x-videos-dowloads/memory/MEMORY.md` |
| [`docs/dna/新功能前必查.md`](docs/dna/新功能前必查.md) | **写新代码前** | 30 秒 grep 3 项：skill / 项目内模块 / 血泪教训 |
| [`docs/dna/review-checklist.md`](docs/dna/review-checklist.md) | **PR/review 时** | 5 阶段 pre-merge 清单：机械门禁 → 三档合规 → 变异测试 → 文档同步 → Commit 模板 |

变异测试（防 AI 假测试）：`bash scripts/mutation_smoke.sh` [smoke|full|manual]

---

**核心洞见**: 过度复杂的代码往往遵循设计模式和最佳实践。问题在于**时机**：在需要之前添加复杂性会导致代码更难理解、引入更多 bug，花更长时间实现，更难测试。

**好代码是简单解决今天问题的代码，而非提前解决明天问题的代码。**

<!-- rtk-instructions v2 -->
<!-- 完整 RTK 命令文档已移至 docs/rtk-commands.md -->
**RTK Commands**: `rtk <cmd>` 自动过滤输出，60-90% token 节省
<!-- /rtk-instructions -->
