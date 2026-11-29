# X Video Downloader — 项目交接

> 当前状态、最近 session 索引、待办。完整 session 日志在 [`docs/handoff/sessions/`](docs/handoff/sessions/)。

## 当前状态 (2026-11-29 更新)

- **本轮(4 条内容分析 + 全局 rules/设置瘦身;本仓 Rust 代码零改动)**:
  - ① 头条《Claude Code多写思考草稿》⇒ Thinking Mode 的本质是 **API 输出结构多一段 thinking block**(模型先写推理草稿再答;草稿被当上下文读回),产物 `tt_agent_memory/内容笔记-7696484690290606655.md`
  - ② X「斯坦福 Claude 自动化课」**转推文案失真** ⇒ 实为 Stanford CS25 Fall 2023 的 LLM 原理课(讲义出自 karpathy.ai/llm.c,**讲者本人未自报姓名**,已从笔记里撤掉"Karpathy 讲"的断言),零 Claude 实操,产物 `x_agent_memory/内容笔记-2126771862503907334.md`
  - ③ X 推文(@Tomcruise AI)= Anthropic《Code execution with MCP》(2025-11-04) 的二次解读 —— 「150,000→2,000 省 98.7%」逐字属实,但略去沙箱+资源限额+监控的代价,承诺的「完整 prompt」在续帖里未登录抓不到,产物 `x_agent_memory/内容笔记-2126868331944964246.md`
  - ④ X 推文(@ReyAInami)= **Karpathy 斯坦福讲座**(2026-11,他回 OpenAI 一周内)—— **推文把真话改了词拼了句**:原话是「delete everything… **keep attention**」(39:56/40:21),不是 "keep Graph";「Prompting is going away」全片 **0 命中**;`agent` 仅 1 次且无关,`loop` 4 次全是"梯度下降外环 vs 上下文学习内环";讲座里的 graph 只指 45:30「通信相位=定向图上的消息传递」(Transformer 内部视角),产物 `x_agent_memory/内容笔记-2126691905736003832.md`
  - ⇒ 由①④提炼三条可迁移结论(LIMA:知识≠目标函数 / LLM 裁判偏爱长输出 / 让人改比让人写便宜)落地为全局瘦身:**会话常驻 rules 35,495 → 25,494 B(−28.2%)** + `settings.json` 开 `alwaysThinkingEnabled`/`effortLevel: high` + criteria **H11(A/B 先问差值超没超噪声)**/**H12(LLM 裁判先控长度偏置)** + 全局 CLAUDE.md `H1–H9`→`H1–H12`(挂起 3 周的 blocked 项收口) · 坑:**token 差值不可归因**(嵌套 `claude -p` 同配置方差 ±1.4k)⇒ 只报字节数;**判断常驻内容在不在要 grep 新 session 的 JSONL**;**续帖正文 X 不给**;**核验推文引语要在完整转写上 grep 关键词**(本片 1397 行覆盖到 69:10,0 命中即可判定"原片没这句") · 详见 `docs/handoff/sessions/2026-11-29-视频内容分析-+-全局rules瘦身.md`
- **上一轮(Mac 磁盘清理 + claude plugin 全量升级;本仓代码零改动)**: 从一条头条微头条(「Mac 空间被 Codex 偷吃 13GB?」)起头做机器体检 ⇒ **Codex 侧不是元凶**(`~/.codex` 721M→320M,孤儿市场克隆全清;那 13GB 场景是它的 **1/26**),**真大头是 `~/.claude/jobs/` 38G** —— 全是已结束 job 的 benchmark 整仓副本(5 个 git worktree + 17 个无 `.git` 快照)⇒ `claude rm <job-id>` + `git worktree remove` 清空;**磁盘可用 169Gi → 224Gi**(+56GiB)· 关键坑:**删掉的字节 ≠ 释放的字节** —— 被 hourly Time Machine 本地快照占着,`tmutil thinlocalsnapshots / 20000000000 1` 削掉才真落盘;**auto 模式下 `~/.claude/**` 的 rm/Edit 会被 blast-radius 拦**(两种失败态,见 memory)⇒ 走 `claude rm` / 各工具自带 cache clean 正路 · 同轮**全量升级 24 个插件**(含 6 个主版本跳跃)⇒ 旧版本 GC 527MB;**下架插件逐个查证后处置**:4 个移除(不是照单全删 —— `skillopt-sleep` 上游还活着,只是本地 market 源丢了,已从 `github.com/microsoft/SkillOpt` 恢复) · 详见 `docs/handoff/sessions/2026-11-29-Mac-磁盘清理-+-插件全量升级.md`
- **上上轮(下载器落盘大小校验:截断的 mp4 不能再被报成功)**: 用户连下 4 条 X 视频,发现 X 的 CDN 会**提前断连** —— `curl -sSL` **exit 0**、容器帧数/时长**看着正常**,但逐帧解码只解出 0.4%–5.3%(实测 3 条全中)⇒ 仓库的 `src/downloader/mod.rs` 写循环只累加 `downloaded`、**从不与 Content-Length 比对** ⇒ 半截文件报成功;现加 `verify_complete()`(两条写盘路径各调一次):字节数对不上 ⇒ **报错 + 删半成品**;`Content-Length` 才是精确值(**不能用** `VideoInfo.filesize`,那按码率估算)· 坑:判断 mp4 完整要**逐帧解码**,`nb_frames` 是打包时写死的、不可信 · 详见 `docs/handoff/sessions/2026-11-28-下载器落盘大小校验.md`
- **最新提交**: `2cfb8fd` docs(handoff): 纠正「X 走仓库 HLS 下载器」的错误方向 · **分支**: `gitbutler/workspace`(**本地 521 个 commit;已与 `origin/gitbutler/workspace` 同步,领先 0**),PR 目标 `main` · **工作区**: **不干净**(另一会话在改 `exam-lookup/*.py` + 未跟踪 `exam-lookup/.fast/`、`tt_agent_memory/`)
- **活跃产品线**: x-video-downloader / shanhu SaaS / exam-lookup
- **测试基线**: **425 passed** / 12 ignored(2026-11-28 实测,`cargo test --bin x-video-downloader -- --test-threads=1`;含 drission 4 + 单实例锁 2 + 原子写 1);2026-11-25 复跑 `cargo test --bins`(全 bin 口径,树上还有别的会话 WIP)= **421 passed** / 12 ignored + clippy 0 errors ⇒ 口径不同非回归;`pytest tests/test_eval_trace.py` 35 passed;commit 门禁冒烟 45/45 · hook 冒烟 18/18 · **2026-11-28 起并行跑不再串线**(测试态改 thread-local 隔离 + session_id 同毫秒碰撞修复,详见 Sessions 索引 11-28 trace 条)
- **perf baseline**: `docs/perf-baseline.md` 4 open issue 全闭环;**v3 埋点后需重锁**(见 Open Loops)
- **codegraph MCP**: v1.6.4 健康(11-25 轮 1.6.2 → 1.6.4,**MCP 用的平台包要单独 `npm i -g`**);索引按新引擎全量重建:228 files / 5,014 nodes / **12,205 edges**(旧引擎 8,578)。**`.claude/skills/gitnexus/*/` 那 6 个 skill 没有 MCP server 撑着(未注册)⇒ 是死 skill,别调用** —— 活的知识图谱只有 codegraph 一个,别再并行装第二套
- **关键 hook**: commit-msg(Intent Lock + handoff_size_guard + openloops_schema + Ref-trace + memory_prompt + DID/VC + eval_gate + review_eval),pre-commit(cargo fmt + clippy),Stop(fmt-gate + anti-slop + subagent-rate),PreCompact(HANDOFF persister + mini-handoff),PreToolUse(web-tier + rtk hook claude + blast-radius)
- **插件版本(2026-11-29 全量升级后)**: context-mode **2.2.4**(入口 `start.mjs`→`server.mjs`)· superpowers **7.0.2** · oh-my-claudecode **5.8.9** · lot-map **0.14.1** · 插件 24 个前进;**4 个移除**(apify-lead-generation + apify-actor-development:同绑已删项目 `ripgrep-soft-update`;everything-claude-code:被 `ecc@ecc` 取代;ralph-wiggum:命令与 `ralph-loop@claude-plugins-official` 重复)+ **skillopt-sleep 从上游 `github.com/microsoft/SkillOpt` 恢复**(market 源改指 `~/.claude/plugins/marketplaces-src/SkillOpt/plugins/claude-code`,仍是 disabled)· **需重启 Claude Code 才在 session 内生效** · 旧版本已 GC ⇒ 回滚要从 GitHub tag 重新 clone(见 Open Loops)
  - ⚠️ **skillopt-sleep 的 market 是 Folder 源**:`claude plugin marketplace update` 只重新校验本地目录、**不会 pull 底下的 git repo** ⇒ 要跟上游必须自己 `git -C ~/.claude/plugins/marketplaces-src/SkillOpt pull --ff-only`,再 `marketplace update` + `plugin update`

## Sessions 索引 (最近 → 更早)

每条链接到完整 session 文件。索引只保留**最近 18 条**,全部 58 个文件在 `docs/handoff/sessions/` 里按日期命名 —— 全量清单交给目录本身,不在这里再抄一份。

- 2026-11-29 — [两条视频内容分析(头条「思考草稿」+ X 上的 Stanford CS25 LLM 原理课 —— 转推文案失真)+ 全局 rules 瘦身(常驻 −28.2%)+ criteria H11/H12](docs/handoff/sessions/2026-11-29-视频内容分析-+-全局rules瘦身.md)
- 2026-11-29 — [Mac 磁盘清理 + claude plugin 全量升级 + 下架插件处置(Codex 不是元凶,真大头是 `~/.claude/jobs` 38G;磁盘 +56GiB;24 个插件升级;下架插件 4 移 1 恢复)](docs/handoff/sessions/2026-11-29-Mac-磁盘清理-+-插件全量升级.md)
- 2026-11-28 — [下载器落盘大小校验:截断的 mp4 不能再被报成功(X 的 CDN 会提前断连,curl 仍 exit 0)](docs/handoff/sessions/2026-11-28-下载器落盘大小校验.md)
- 2026-11-28 — [trace 测试并行串线:真根因是「全局栈 + 全局 env」被并行用例共享 ⇒ 测试态改 thread-local 隔离(生产零变化)+ 修 session_id 同毫秒碰撞](docs/handoff/sessions/2026-11-28-trace-测试隔离-+-session-id-碰撞修复.md)
- 2026-11-25 — [mattpocock 插件升到 HEAD `d6539114`(`plugin update` 谎报 up_to_date)+ docs/agents 模板刷新 + X 视频判定「Code Mode 不必上」+ MCP 按项目瘦身 + codegraph 1.6.4](docs/handoff/sessions/2026-11-25-mattpocock-插件更新-+-MCP-瘦身-+-codegraph-升级.md)
- 2026-11-09 — [全局工具链更新(mattpocock-skills 1.2.3→1.3.2)+ 头条视频内容分析 + hubeitel 安全评估交付](docs/handoff/sessions/2026-11-09-全局工具链更新-+-安全评估交付.md)
- 2026-11-09 — [GUI 布局重构:A 样式层化(134→6 内联)+ B-2 Office 式外壳(Tab/File 页/状态栏),修 3 个真 bug;同日追加历史页 📁 Finder 定位 + 按 URL 折叠 ×N](docs/handoff/sessions/2026-11-09-GUI-布局重构-A-样式层化-+-B-2-外壳.md)
- 2026-11-08 — [EGM 评审实跑:评审质量实测(已知答案测试,召回 10/10 · 0 误报 · 扇出 14 · ≈44 万 token)](docs/handoff/sessions/2026-11-08-EGM-评审实跑-+-评审质量实测.md)
- 2026-11-08 — [EGM 评估 + 安装(零上下文隔离评审,510–1185 token/session,无 hooks/MCP)](docs/handoff/sessions/2026-11-08-EGM-安装-+-零上下文隔离评审.md)
- 2026-11-08 — [Craft Anything 实测(头条文核实:15.8k★ / 321 工具 / 74 min / 39 M token)+ big-file-warn 二进制误判 + oh-my-zsh 更新修复](docs/handoff/sessions/2026-11-08-craft-anything-实测-+-omz更新修复-+-bigfile-warn-二进制误判.md)
- 2026-11-08 — [分支推送 origin(curl 28 重试)+ Orca 回滚副本清理](docs/handoff/sessions/2026-11-08-分支推送-+-Orca-备份清理.md)
- 2026-11-08 — [exam-lookup 未提交成果收编(8 commit / 44 文件 / +10526)](docs/handoff/sessions/2026-11-08-exam-lookup-8-commit-收编.md)
- 2026-11-08 — [Orca 更新 504 根因 + API 资产端点绕行 + `~/bin/orca-update`](docs/handoff/sessions/2026-11-08-orca-github-504-+-api-asset-绕行.md)
- 2026-11-06 — [Tendedero 扩展:接住第三方截图软件(Snipaste 等)—— 认图判据 + 通用规则按 app 认目录/文件名](docs/handoff/sessions/2026-11-06-tendedero-capture-apps-extension.md)
- 2026-11-06 — [rtk 全局失效根因(.zshrc 残留 alias)+ 迁移到 1.1.0 `rtk hook claude` 机制](docs/handoff/sessions/2026-11-06-rtk-alias-breakage-+-hook-migration.md)
- 2026-10-30 — [HLS 叶子阶段埋点 + TRACE_SCHEMA_VERSION v3 + 测试隔离修复](docs/handoff/sessions/2026-10-30-hls-leaf-stage-trace-+-schema-v3-+-test-isolation-fix.md)
- 2026-10-30 — [soul 声明式验收 checks + export 导出 + 并入项目 AGENTS.md(Hermit 接口形状)](docs/handoff/sessions/2026-10-30-soul-声明式-checks-+-export-+-AGENTS-合并.md)
- 2026-10-30 — [下载管线瓶颈分析 + 解析阶段提速 + trace 嵌套 session 修复(3 commit,406 passed)](docs/handoff/sessions/2026-10-30-download-pipeline-bottleneck-analysis-+-resolve-speedup-+-trace-nested-session-fix.md)

## Sessions Archive

完整 session 文件按日期命名在 [`docs/handoff/sessions/`](docs/handoff/sessions/)。**更早 (2026-09-01 之前)**: 摘要见 git history(`git log --oneline -- HANDOFF.md`)。含 WikiSkill 决策日志 + skill 健康度盘点(`756d49d`);SHANHU 珊瑚 v1 报告已推翻;智学云 skill(08-29);全局配置 5 hooks + 15 deny(08-28);tulingvip-m3u8 v3.2 + douyin-mp4 v1(08-25);web-protocol-recovery(08-22);opencode failover(08-21);多 provider(08-17);P1 重构(08-16);GUI 性能(08-13);小鹅通端到端 8.5GB(08-09)。

## Open Loops — Active (需要行动)

> SKILL.state 风格:每条 state slot 显式 owner/blocker/next/touched;history 见 `docs/handoff/sessions/`。新增条目用 `<verb-noun-action>` 标题,2 行内完成。

**本仓**

- **下载器落盘大小校验 ⇒ 截断的 mp4 被当成功(校验层已补,X 的可靠下载路径仍未做)** — owner: 引擎 · blocker: X 的 CDN 会提前断连(2026-11-28 实测:3 条 progressive mp4 直链全被截到 0.4%–5.5%,**curl 仍 exit 0**、容器帧数/时长**看着正常**,只有逐帧解码才看得出缺帧) · **2026-11-28 已补校验层**:`src/downloader/mod.rs` 新增 `verify_complete()`,两条写盘路径落盘后比 **Content-Length**(精确值;`VideoInfo.filesize` 按码率估算、不能用),短了 ⇒ 报错 + 删半成品;回归用例已实跑证明能红 · next: 给 X 加一条「用 ffmpeg 拉 m3u8」的下载路径 —— **别直接用仓库自研的 HLS parser**:`src/hls/parser.rs` 的 `extract_master_child_url` 取的是 master 的**第一个**子流 ⇒ 对 X 会拿到 **480p 且无音轨**(X 的音轨在独立的 EXT-X-MEDIA 组里);ffmpeg 自己会选最高变体并 mux 音轨(本轮 3 条大视频就是走它下成功的) · touched: 2026-11-28
- **真实课程端到端复测** — owner: 用户 · blocker: 需已登录的 ego-lite profile + 一门真实课程 · next: 跑一次批量下载,读 trace 里 `resolver_try_done` 的**真实**耗时,对照估算(0.5–0.8s/课节)确认提速幅度;顺带验 `backend` 字段(API 命中 / Drission fallback 各多少) · touched: 2026-10-30
- **perf 基线要重锁** — owner: 引擎 · blocker: 埋点换过两次(`resolver_try` → marker+真实耗时;后又加 3 个 `hls_*_done` 进 stall 白名单),`stall_count` 口径变 ⇒ `TRACE_SCHEMA_VERSION` 已是 **3**;**实证 2026-11-09**:`~/.local/share/x_videos-dowloads-trace/baseline-2026-10-12/*.ndjson` 里**没有 `schema_version` 字段** ⇒ 仍是 v2 口径,**确认未重锁**;`no-session/` 有 11-09 的数据可用 · next: `bash scripts/install_perf_baseline.sh` 在 v3 埋点下重锁;**baseline 与 current 必须同一套埋点版本**,否则 exit 3 拒绝出判决(机器强制) · touched: 2026-11-09
- **Stop hook 要认退出码 3/4** — owner: 用户(全局配置)· blocker: 改 `~/.claude/hooks/stop-trace-eval.sh` 被 auto mode 分类器以「自我修改」拒绝(试了 2 次都被拒) · next: hook 现在 `|| true` 吞退出码且只 grep `❌` ⇒ rc=3(版本不兼容需重锁基线)与 rc=4(current 无 session)都静默;需加 `EVAL_RC=$?` + `-eq 3` 分支 · touched: 2026-10-30
- **EGM 插件适配器路径未实测** — owner: 用户 · blocker: plugin 的 skill/agent 列表在**会话启动时**生成,实跑会话早于安装 ⇒ `/egm:egm-review` 报 `Unknown skill`,走的是 fallback ⇒ 验的是「方法」不是「适配器」· next: **新开 session** 拿一份小设计文档跑原生 `/egm:egm-review`,验 ①8+ reviewer 扇出 ②产物落 `.dev/docs/` ③reviewer 看不到 CLAUDE.md · touched: 2026-11-08

**跨项目 / 环境(冷却 >14d,动一次要你点头)**

> 以下是别的项目或全局配置的尾巴,挂在这里免得丢,但不算本仓待办。要删哪条说一声。
- **sk-cp- API key rotate**(安全,优先处理)— owner: 用户 · blocker: 需你去 minimax 控制台失效旧 key(我不能碰 key) · next: minimax 控制台失效旧 key → 写新 key 到 `~/Horizon/.env` → smoke 一次 publish;旧 key SHA-256 `20bc7c53…`,备份 `~/Horizon/.env.bak-20261016-leaked`(chmod 600) · touched: 2026-10-16
- **插件全量升级待重启 + 回滚路径已断** — owner: 用户 · blocker: 新版本(context-mode 2.2.4 / superpowers 7.0.2 / omc 5.8.9)需**重启 Claude Code** 才在 session 内生效;旧版本目录已被 GC(527MB)⇒ 备份 `~/.claude/_archive/plugin-backup-2026-11-29/installed_plugins.json.bak` 指向的路径**已不存在**,直接 cp 回去会指向空路径 · next: 重启后验 `claude mcp list` 仍 Connected + `ctx_fetch_and_index` 仍可用(2.2.4 入口 `start.mjs`→`server.mjs`,ctx_* API 可能变);要回滚 context-mode 1.0.169 ⇒ `git clone -b v1.0.169 https://github.com/mksglu/context-mode <installPath>` 再改 installPath/version/gitCommitSha(`589d8214…`) · touched: 2026-11-29
- **airgorah macOS 移植两条收尾** — owner: 用户 · blocker: 各需用户一次动作(Cmd-Q 优雅退出 / 普通用户起 GUI 在系统对话框输密码) · next: ①退出窗口验 agent 靠 socket EOF 自清 ②普通用户起 GUI 点网卡验 osascript 提权分支 · touched: 2026-10-16
- **Toutiaohao 9AM launchd 首验** — owner: launchd · blocker: 无人值守,失败只有 exit 1 日志、无桌面通知 · next: `tail -F ~/Horizon/logs/toutiao-cron.log` 看 exit 0;失败则重跑 `scripts/toutiao_login.py` 刷 session · touched: 2026-10-16
- **exam-lookup 待收编 + 复习队列** — owner: 用户 · blocker: 16 条缺题面(要卷面/教材);复习 368 张一天做不完 · next: 复习按库 + 10 道分批;待收编先点有选项的(16 条缺题面等卷面/教材) · 注:题库索引 `qb.sqlite3` 已于 2026-11-09 07:20 重建,`q` 表 **1573** 题 · touched: 2026-11-09
- **moscan 卸载两条** — owner: 用户 · blocker: 厂商脚本要 handoff + macOS 辅助功能权限未开 · next: 跑 Paragon/OrbStack/搜狗 qlgenerator 卸载脚本;系统设置 → 辅助功能放行 moscan 后跑端到端 · touched: 2026-10-04
- **H3 green tier 剩 6 IO-bound 文件 + planner tier 化** — owner: 引擎 · blocker: mock 成本高,待规划 · next: 等集成测试框架或抽 pure-fn 分支 · touched: 2026-10-04
- **3 hooks 观察期** — owner: 主对话 · blocker: 需 1–2 周 session 数据判误报率(期限已到,待你点头转常态) · next: 观察期(2026-10-12 起 1–2 周)已过,若没见误报可转常态并删本条 · touched: 2026-10-12

## Open Loops — Blocked / Waiting (被外部卡住)

- **validate_skill.py 第 6 类误报修复** — waiting-on: 需用户在 **auto mode 之外** 于权限提示里亲自批准改 `~/.claude/scripts/validate_skill.py`(分类器连续 3 次以自我修改拒绝,对话里的「继续」不算授权) · eta: 下次会话 · touched: 2026-10-22 · 影响: skills/ 下 11 个非技能目录(技能包/工具/`.git`/备份)被报「缺少 SKILL.md」,占全量扫描失败数 48%;**只影响噪声不影响安全** —— 边界已由 `e24cee5` 的 `deleted-skill-md` 变异用例机器守住
- **scribble demo3 提交(4 工具对比图)** — waiting-on: the-scribble-thing daily free quota (UTC reset @ 00:00 = Beijing 08:00);session-only cron `b30767c8` 需 Claude 进程在 08:00 前不退出 · eta: 2026-10-09 08:00 cron 跑 `run_tools_compare.sh` → 产出 `preview3.mp4` + `sprite_tools_compare.png`;失败则人工 `$5` 买 unlock code 重试 · touched: 2026-10-08
- **更早 sessions 归档清理 (≤ 2026-09-01)** — waiting-on: 不紧急,作为 free-text 聚合行保留可读性足够 · eta: 季度归档时一并处理 · touched: 2026-10-03

## Just Closed (last 10 sessions) — 详情见 sessions/

> 关闭动作 (A5 工作流):把「为什么 close」一段写进 `docs/handoff/sessions/YYYY-MM-DD-<topic>.md`,此处只引用 path。**本段只留标题 + outcome 一句 + 一句最值钱的坑**;细节看 session 文件(不要在这里复制 history)。L3 防御:无 reason 不可审计决策;无 ref 不可追溯上下文。
- **两条视频内容分析 + 全局 rules/设置瘦身** (2026-11-29) — reason: 用户连贴两个视频要「看内容」(头条 Claude Code 思考草稿 / X 上的「斯坦福 Claude 自动化课」),看完追问「对我以后用 Claude Code 开发有什么启发」,再两次「按照你建议执行」⇒ 从内容分析走到全局瘦身 · outcome: 两份内容笔记(`tt_agent_memory/` + `x_agent_memory/`,含转写与拼图);**X 那条转推文案失真** —— 实为 Stanford CS25 Fall 2023 的 Karpathy LLM 原理课(三处证据),零 Claude 实操;由此提炼三条可迁移结论 ⇒ 落地:**会话常驻 rules 35,495 → 25,494 B(−28.2%)**(社区速查下沉为 skill、删模型选型表、TS 备份移出注入树、instincts YAML 块与索引表二选一)+ `settings.json` 开 `alwaysThinkingEnabled`/`effortLevel: high` + criteria **H11**(A/B 先问差值超没超噪声,坐实 2026-10-27 挂起提案)**/H12**(LLM 裁判先控长度偏置)+ 全局 CLAUDE.md `H1–H9`→`H1–H12`(挂起 3 周的 blocked 项收口) · 坑: **① token 差值不可归因** —— 嵌套 `claude -p` 同配置 run-to-run 方差 ±1.4k ⇒ A/B 差值 748 token 落在噪声内,只报字节数;**② 判断常驻内容在不在要 grep 新 session 的 JSONL**(系统提示词会落盘),比 token 估算可靠;**③ 规则里的知识会过期** —— rule 12 点名的逆向 MCP 在本项目是 Disabled,照做必失败,已改成「先查可用性」 · ref: `docs/handoff/sessions/2026-11-29-视频内容分析-+-全局rules瘦身.md`
- **Mac 磁盘清理 + claude plugin 全量升级 + 下架插件处置** (2026-11-29) — reason: 用户贴头条微头条「Mac 空间被 Codex 偷吃 13GB?」问「看看我的 mac 有没有类似问题」,再「按照你建议执行」「4 个插件上游已下架待处置,按照你建议执行」⇒ 从抓头条一路做到机器体检 + 插件全量升级 + 下架插件逐个查证 · outcome: 磁盘可用 **169Gi → 224Gi**(+56GiB);`~/.claude` 42G→4.1G(`~/.claude/jobs` **38G** 全清)、`~/.codex` 721M→320M;**Codex 不是元凶**(推文那 13GB 场景是它的 1/26);插件 **24 个版本前进**(含 6 个主版本跳跃)+ 旧版本 GC 527MB;**下架插件「4 移 1 恢复」** —— 没照单全删:`skillopt-sleep` 上游 `microsoft/SkillOpt` 还活着、只是本地 market 源丢了 ⇒ 从上游稀疏 clone 恢复(且状态改回原 disabled) · 坑: **① 删掉的字节 ≠ 释放的字节** —— hourly Time Machine 本地快照占着,`tmutil thinlocalsnapshots / 20000000000 1` 削掉才真落盘;**② auto 模式下 `~/.claude/**` 的 rm/Edit 被 blast-radius 拦**(两种失败态:hook 没起⇒直接拒 / hook 起了⇒弹 pane 等 Proceed 超时;**用户批准后原样重跑同一命令即过**,不必换工具绕过)⇒ 走 `claude rm <job-id>` 与各工具自带 cache clean;**③ 旧版本目录被 GC ⇒ 回滚路径同时断掉**,备份指向的路径已不存在,要回滚得从 GitHub tag 重新 clone;**④ `claude plugin marketplace remove` 会连带卸载插件并删它的 options/secrets**,且 Folder 源的 `marketplace update` **不会 pull 底下的 git repo** · ref: `docs/handoff/sessions/2026-11-29-Mac-磁盘清理-+-插件全量升级.md`
- **下载器落盘大小校验:截断的 mp4 不能再被报成功** (2026-11-28) — reason: 用户连下 4 条 X 视频,第 4 条逐帧解码只有 423/94821 帧 ⇒ 查出 X 的 CDN 会提前断连且 **curl 仍 exit 0**、容器 metadata 看着正常 · outcome: `src/downloader/mod.rs` 新增 `verify_complete()`,两条写盘路径落盘后比 **Content-Length**(精确值;`VideoInfo.filesize` 是按码率估算、不能用),短了 ⇒ **报错 + 删半成品**;回归用例 `test_verify_complete_rejects_truncated_file` **临时关掉判据实跑确认会红**;`cargo test --bins` × 3 + 单线程全 425 passed · 坑: 判断 mp4 完整要**逐帧解码**,`nb_frames` 是打包写死的不可信;HLS(m3u8)+ffmpeg 同 CDN 能拿全 ⇒ 下一步让 X 优先走 HLS · ref: `docs/handoff/sessions/2026-11-28-下载器落盘大小校验.md`
- **trace 测试并行串线:真根因定位 + 测试态 thread-local 隔离 + session_id 碰撞修复** (2026-11-28) — reason: Open Loops 挂了 15 天的 flake,而旧描述的机制(`TraceStep::drop` 里 `tokio::spawn` 读全局)**与代码不符** ⇒ 实查发现真因是**进程全局的 session 栈 + `X_VIDEOS_TRACE_DIR` env 被并行用例共享** · outcome: **测试构建**(`cfg(test)`)栈与目录改 thread-local(生产 `cfg(not(test))` 分支原样不动);`write_event_to` 走 `with_sessions`;顺带修 `generate_session_id` 同毫秒**同 id** ⇒ 同名文件 `truncate` 清空前一个 session 的 NDJSON(与 11-09「丢 32 条历史」同类),掺进程内计数器;新增 `test_trace_state_is_isolated_per_thread`,**临时关掉隔离实跑确认它会红**;并行 6 轮 + 单线程基线全 424 passed · 坑: 旧 open loop 的机制描述不可信,**定位先查代码**;tokio `task_local!` **不继承到 `tokio::spawn`**(实测 spawned=None) ⇒ 那条路不通 · ref: `docs/handoff/sessions/2026-11-28-trace-测试隔离-+-session-id-碰撞修复.md`

- **mattpocock 插件续升 + docs/agents 刷新 + MCP 瘦身 + codegraph 升级** (2026-11-25) — reason: 用户「更新一下mattpocock/skills」→「按照你建议执行」⇒ 连带视频调研出「Code Mode 不必上」并落实优化 · outcome: 插件到上游 HEAD `d6539114`;`docs/agents/` 三文件按 1.3.2 模板重写(字节一致)+ 补 4 个 triage label;逆向 MCP **按项目**禁用(常驻 3,331→1,397 token);`thread-manager`/`codegraph` 坏配置修好;codegraph 1.6.4 + 索引重建(12,205 edges) · 坑: **`plugin update` 比 version 字符串 ⇒ 谎报 up_to_date**,必须 uninstall+install;`disabledMcpServers` 是 per-project 且要并集 · ref: `docs/handoff/sessions/2026-11-25-mattpocock-插件更新-+-MCP-瘦身-+-codegraph-升级.md`
- **全局工具链更新(mattpocock-skills 1.2.3→1.3.2)+ 头条视频分析 + hubeitel 安全评估** (2026-11-09) — reason: 三条库外工作线 ⇒ 本仓零代码改动 · outcome: 插件切上游自建 marketplace 到 SHA `4ae2317`(version 字段不反映实际提交数);头条视频 7705253349544690202 完整转写 + 抽帧交叉验证(5 章叙事 = 完整内容);hubeitel 产出修复包 + 中英披露稿 · 坑: **先 `marketplace update` 再 `plugin update`**,否则基于旧 catalog 误报 already-at-latest · ref: `docs/handoff/sessions/2026-11-09-全局工具链更新-+-安全评估交付.md`
- **GUI 布局重构:A 样式层化 + B-2 外壳** (2026-11-09) — reason: 用户「布局不合理,说不出来哪不对」⇒ 体检三层缺失(内联 style 134 / `class:` 0 / 9 种圆角 11 种字号 57 处硬编码色) · outcome: 内联 style **134 → 6**,四套主题实测逐像素 `(diff>24)==0`,`cargo test` 414 passed;同日后补两件(附五/附六):历史行 `📁` 在 Finder 中定位(核心唯一改动 = `HistoryItem` 加 `file_path`,三态 `Missing` 有单测)+ 按 URL 折叠 `×N`(显示层折叠,不删历史)⇒ `cargo test` **423 passed** · 坑: `cargo clippy` 不产二进制 ⇒ 截图跑的是旧程序,曾误判成「Dioxus 属性不 patch」浪费 2 小时 · ref: `docs/handoff/sessions/2026-11-09-GUI-布局重构-A-样式层化-+-B-2-外壳.md`
- **EGM 评审实跑:评审质量实测(已知答案测试)** (2026-11-08) — reason: 用户「真跑过一次 /egm:egm-review —— 评审质量」⇒ 造 82 行设计文档 + 埋 10 个缺陷 + 藏答案键 · outcome: **召回 10/10,0 误报,扇出 14 次 agent 调用,≈44 万 token**;最有价值的产出集中在信息最全的 Stage 8(前序 3 份报告都没抓到)· 坑: 评审者会全仓 grep ⇒ **评测/答案物料必须放仓库树外**(已挪 `~/.egm-benchmark/`) · ref: `docs/handoff/sessions/2026-11-08-EGM-评审实跑-+-评审质量实测.md`
- **EGM 评估 + 安装(零上下文隔离评审)** (2026-11-08) — reason: 用户「look … elephant-goldfish-model 项目功能?」→「按照你建议执行」· outcome: 装 `egm@egm` v0.1.1;17 文件 frontmatter ≈ 510–1185 token/session,**与既有 skill 集同量级**,无 hooks 无 MCP ⇒ 常驻副作用为零 · 坑: **新 session 才生效**(plugin 列表启动时生成) · ref: `docs/handoff/sessions/2026-11-08-EGM-安装-+-零上下文隔离评审.md`
- **Craft Anything 实测 + 两个环境 bug** (2026-11-08) — reason: 用户贴头条文《REA之后,Rust又造了个"复刻神器"》→「直接完整实测」· outcome: 桌面级复刻真做到(1440 相似度 0.9999 / 感知 0.9648)但**成本与时长失控**(74 min 未交回合、39.0 M token ≈ $25、移动端 0.4098)⇒ `--rounds` 管不住单回合长度 · 坑: `big-file-warn.py` 用 `wc -l` 判大文件 ⇒ PNG 随机字节凑出「975 行」被硬阻断,恰好掐死净室模式最核心的「看截图」 · ref: `docs/handoff/sessions/2026-11-08-craft-anything-实测-+-omz更新修复-+-bigfile-warn-二进制误判.md`
## 决策索引

- 跨项目决策: [`~/.claude/memory/decisions.md`](file:///Users/hgxszhj/.claude/memory/decisions.md)
- 项目特定: [`~/.claude/projects/-Users-hgxszhj-x-videos-dowloads/memory/MEMORY.md`](file:///Users/hgxszhj/.claude/projects/-Users-hgxszhj-x-videos-dowloads/memory/MEMORY.md)
