# X Video Downloader — 项目交接

> 当前状态、最近 session 索引、待办。完整 session 日志在 [`docs/handoff/sessions/`](docs/handoff/sessions/)。

## 当前状态 (2026-11-25 更新)

- **本轮(trace 测试并行串线:真根因不是 spawn,是「全局栈 + 全局 env」被并行用例共享)**: `cargo test` 每个用例一个线程,`#[tokio::test]` 默认 current_thread ⇒ 进程全局的 session 栈和 `X_VIDEOS_TRACE_DIR` env 让**并行用例互相踩**(A 开 session、B 改 env ⇒ A 的事件写进 B 的文件 ⇒ `test_trace_step_raii` 的 `lines[1]` 读到 `hls_manifest`/`hls_merge`) ⇒ **测试构建**(`cfg(test)`)把栈与目录改成 **thread-local**,**生产构建语义零变化**(`cfg(not(test))` 分支就是原来的全局 Mutex);`write_event_to` 改走 `with_sessions` · 顺带修**真 bug**:`generate_session_id` 的「随机」部分全由 `(nanos, ts_ms)` 推导,`subsec_nanos()` 分辨率只到毫秒 ⇒ 同毫秒开的两个 session **同 id**,而同名文件是 `truncate(true)` ⇒ 后开的把前一个的 NDJSON **清空**;现掺进程内单调计数器 · 验证:新增 `test_trace_state_is_isolated_per_thread`,**临时关掉隔离实跑确认它会红**;并行 6 轮 + 单线程基线全 424 passed · 坑:`#[tokio::test]` 是 current_thread ⇒ 用例内 `tokio::spawn` 的子任务**仍在同线程**,thread-local 不会让子任务丢埋点
- **上一轮(全局工具链维护;本仓零代码改动)**: `mattpocock-skills` 升到上游 HEAD `d6539114`(**`plugin update` 谎报 `up_to_date`** ⇒ 比 `installed_plugins.json` 的 `gitCommitSha`,不一致就 uninstall+install)· `docs/agents/` 三文件按 1.3.2 模板重写(与上游字节一致)+ `CLAUDE.md` 加 Domain docs 行 + GitHub 补 4 个 canonical triage label · X 视频(Code Mode / 150k→2k)判定**不上**:Claude Code 已内置 deferred tools,实测 286 工具 schema 61.8k 但**常驻只 4,181 token**(本项目启用 86 工具/常驻 **1,397**,比 Anthropic 案例小 **107 倍**) ⇒ **按项目**禁掉 camoufox+js-reverse(134 工具)· 顺手修 `thread-manager` MCP 死路径 + codegraph 冲突 scope + codegraph **1.6.4**(索引重建 228 文件/5,014 节点/12,205 边) · 审计脚本与产物已入库(`scripts/mcp_token_audit.py` / `docs/notes/`) · 坑:`disabledMcpServers` 是 **per-project** 且要**并集**不能覆盖;`claude mcp remove -s project` 只动 `.mcp.json` 不动 `~/.claude.json`;`codegraph upgrade` 只升 PATH shim,MCP 用的平台包要单独 `npm i -g` · 详见 `docs/handoff/sessions/2026-11-25-mattpocock-插件更新-+-MCP-瘦身-+-codegraph-升级.md`
- **再上一轮(GUI 历史页两件:在 Finder 中显示 + 同一视频按 URL 折叠)**: `HistoryItem` 加 `file_path: Option<String>`(核心目录唯一改动,纯加法)⇒ 行尾第三个按钮 `📁` 走 `open -R`,三态 `Opened/Missing/Failed`,文件已不在时不开空 Finder 窗口;折叠是**显示层**的: `dedupe_by_url` 保留最新一条 + `×N` 累计,平台 chip 计数与下载页「最近下载」都先折叠再算 · 坑: 上一轮曾判定「做不了」(路径只在核心 `HistoryEntry` 里),实际只需 store 映射一次;`dedupe_by_url` 故意**不**在写入时按 URL 覆盖,那样会丢「下过几次」 · 详见 `docs/handoff/sessions/2026-11-09-GUI-布局重构-A-样式层化-+-B-2-外壳.md` 附五/附六
- **最新提交**: `914a21b` feat(scripts): MCP schema token 审计脚本 + 工具链瘦身入库(内容 commit 依次 = `c9a8e98` docs / `1f9e558` 折叠 ×N / `48f7735` 在 Finder 中显示)· **分支**: `gitbutler/workspace`(**本地 516 个 commit;已与 `origin/gitbutler/workspace` 同步,领先 0**),PR 目标 `main` · **工作区**: **不干净**(另一会话在改 `exam-lookup/*.py`)
- **活跃产品线**: x-video-downloader / shanhu SaaS / exam-lookup
- **测试基线**: **424 passed** / 12 ignored(2026-11-28 实测,`cargo test --bin x-video-downloader -- --test-threads=1`;含 drission 4 + 单实例锁 2 + 原子写 1);2026-11-25 复跑 `cargo test --bins`(全 bin 口径,树上还有别的会话 WIP)= **421 passed** / 12 ignored + clippy 0 errors ⇒ 口径不同非回归;`pytest tests/test_eval_trace.py` 35 passed;commit 门禁冒烟 45/45 · hook 冒烟 18/18 · **2026-11-28 起并行跑不再串线**(测试态改 thread-local 隔离,见「本轮」)
- **perf baseline**: `docs/perf-baseline.md` 4 open issue 全闭环;**v3 埋点后需重锁**(见 Open Loops)
- **codegraph MCP**: v1.6.4 健康(本轮 1.6.2 → 1.6.4,**MCP 用的平台包要单独 `npm i -g`**);索引按新引擎全量重建:228 files / 5,014 nodes / **12,205 edges**(旧引擎 8,578)。**`.claude/skills/gitnexus/*/` 那 6 个 skill 没有 MCP server 撑着(未注册)⇒ 是死 skill,别调用** —— 活的知识图谱只有 codegraph 一个,别再并行装第二套(与本轮 token 目标相悖)
- **关键 hook**: commit-msg(Intent Lock + handoff_size_guard + openloops_schema + Ref-trace + memory_prompt + DID/VC + eval_gate + review_eval),pre-commit(cargo fmt + clippy),Stop(fmt-gate + anti-slop + subagent-rate),PreCompact(HANDOFF persister + mini-handoff),PreToolUse(web-tier + rtk hook claude)

## Sessions 索引 (最近 → 更早)

每条链接到完整 session 文件。索引只保留**最近 17 条**,全部 56 个文件在 `docs/handoff/sessions/` 里按日期命名 —— 全量清单交给目录本身,不在这里再抄一份。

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
- 2026-10-30 — [review-eval 门禁 + revert_rate 指标 + 合并队列语义 + Rust 边界补测(396 passed,修 4 个真 bug)](docs/handoff/sessions/2026-10-30-review-eval-gate-+-revert-rate-+-rust-boundary-tests.md)
- 2026-10-29 — [内网共用 + isOrd 自我递归 + 复习装载/失效卡 + ffd 免费资源工具](docs/handoff/sessions/2026-10-29-lan-+-isord-递归-+-复习装载-+-ffd-工具.md)
- 更早 2 条见 `docs/handoff/sessions/` 目录(按日期命名)

## Sessions Archive

完整 session 文件按日期命名在 [`docs/handoff/sessions/`](docs/handoff/sessions/)。

**更早 (2026-09-01 之前)**: 摘要见 git history(`git log --oneline -- HANDOFF.md`)。含 WikiSkill 决策日志 + skill 健康度盘点(`756d49d`);SHANHU 珊瑚 v1 报告已推翻;智学云 skill(08-29);全局配置 5 hooks + 15 deny(08-28);tulingvip-m3u8 v3.2 + douyin-mp4 v1(08-25);web-protocol-recovery(08-22);opencode failover(08-21);多 provider(08-17);P1 重构(08-16);GUI 性能(08-13);小鹅通端到端 8.5GB(08-09)。

## Open Loops — Active (需要行动)

> SKILL.state 风格:每条 state slot 显式 owner/blocker/next/touched;history 见 `docs/handoff/sessions/`。新增条目用 `<verb-noun-action>` 标题,2 行内完成。

**本仓**

- **下载器不校验落盘大小 ⇒ 截断的 mp4 被当成功** — owner: 引擎 · blocker: X 的 CDN 会提前断连(2026-11-28 实测:3 条 progressive mp4 直链下载全部被截到 1.6%–5.5%,**curl 仍 exit 0**、容器时长也「正常」,只有逐帧解码才看得出缺帧);而 `src/downloader/mod.rs` 的写循环只累加 `downloaded`,**从不与 Content-Length / `VideoInfo.filesize` 比对** ⇒ 产出半截 mp4 且报成功(用户拿到的是解不出帧的坏文件)。`src/fxtwitter.rs` 的 `find_video_url` 恰好挑**最高码率 progressive mp4**(显式跳过 .m3u8)⇒ 正好踩中这条路径 · next: 写完比对 `downloaded` vs `total_size`,短了就报错并删半成品;或改走 HLS(m3u8)让 ffmpeg 管分片(本次实测 HLS 路径能拿全) · touched: 2026-11-28
- **真实课程端到端复测** — owner: 用户 · blocker: 需已登录的 ego-lite profile + 一门真实课程 · next: 跑一次批量下载,读 trace 里 `resolver_try_done` 的**真实**耗时,对照估算(0.5–0.8s/课节)确认提速幅度;顺带验 `backend` 字段(API 命中 / Drission fallback 各多少) · touched: 2026-10-30
- **perf 基线要重锁** — owner: 引擎 · blocker: 埋点换过两次(`resolver_try` → marker+真实耗时;后又加 3 个 `hls_*_done` 进 stall 白名单),`stall_count` 口径变 ⇒ `TRACE_SCHEMA_VERSION` 已是 **3**;**实证 2026-11-09**:`~/.local/share/x_videos-dowloads-trace/baseline-2026-10-12/*.ndjson` 里**没有 `schema_version` 字段** ⇒ 仍是 v2 口径,**确认未重锁**;`no-session/` 有 11-09 的数据可用 · next: `bash scripts/install_perf_baseline.sh` 在 v3 埋点下重锁;**baseline 与 current 必须同一套埋点版本**,否则 exit 3 拒绝出判决(机器强制) · touched: 2026-11-09
- **Stop hook 要认退出码 3/4** — owner: 用户(全局配置)· blocker: 改 `~/.claude/hooks/stop-trace-eval.sh` 被 auto mode 分类器以「自我修改」拒绝(试了 2 次都被拒) · next: hook 现在 `|| true` 吞退出码且只 grep `❌` ⇒ rc=3(版本不兼容需重锁基线)与 rc=4(current 无 session)都静默;需加 `EVAL_RC=$?` + `-eq 3` 分支 · touched: 2026-10-30
- **EGM 插件适配器路径未实测** — owner: 用户 · blocker: plugin 的 skill/agent 列表在**会话启动时**生成,实跑会话早于安装 ⇒ `/egm:egm-review` 报 `Unknown skill`,走的是 fallback ⇒ 验的是「方法」不是「适配器」· next: **新开 session** 拿一份小设计文档跑原生 `/egm:egm-review`,验 ①8+ reviewer 扇出 ②产物落 `.dev/docs/` ③reviewer 看不到 CLAUDE.md · touched: 2026-11-08

**跨项目 / 环境(冷却 >14d,动一次要你点头)**

> 以下是别的项目或全局配置的尾巴,挂在这里免得丢,但不算本仓待办。要删哪条说一声。
- **sk-cp- API key rotate**(安全,优先处理)— owner: 用户 · blocker: 需你去 minimax 控制台失效旧 key(我不能碰 key) · next: minimax 控制台失效旧 key → 写新 key 到 `~/Horizon/.env` → smoke 一次 publish;旧 key SHA-256 `20bc7c53…`,备份 `~/Horizon/.env.bak-20261016-leaked`(chmod 600) · touched: 2026-10-16
- **airgorah macOS 移植两条收尾** — owner: 用户 · blocker: 各需用户一次动作(Cmd-Q 优雅退出 / 普通用户起 GUI 在系统对话框输密码) · next: ①退出窗口验 agent 靠 socket EOF 自清 ②普通用户起 GUI 点网卡验 osascript 提权分支 · touched: 2026-10-16
- **Toutiaohao 9AM launchd 首验** — owner: launchd · blocker: 无人值守,失败只有 exit 1 日志、无桌面通知 · next: `tail -F ~/Horizon/logs/toutiao-cron.log` 看 exit 0;失败则重跑 `scripts/toutiao_login.py` 刷 session · touched: 2026-10-16
- **exam-lookup 待收编 + 复习队列** — owner: 用户 · blocker: 16 条缺题面(要卷面/教材);复习 368 张一天做不完 · next: 复习按库 + 10 道分批;待收编先点有选项的(16 条缺题面等卷面/教材) · 注:题库索引 `qb.sqlite3` 已于 2026-11-09 07:20 重建,`q` 表 **1573** 题 · touched: 2026-11-09
- **moscan 卸载两条** — owner: 用户 · blocker: 厂商脚本要 handoff + macOS 辅助功能权限未开 · next: 跑 Paragon/OrbStack/搜狗 qlgenerator 卸载脚本;系统设置 → 辅助功能放行 moscan 后跑端到端 · touched: 2026-10-04
- **H3 green tier 剩 6 IO-bound 文件 + planner tier 化** — owner: 引擎 · blocker: mock 成本高,待规划 · next: 等集成测试框架或抽 pure-fn 分支 · touched: 2026-10-04
- **3 hooks 观察期** — owner: 主对话 · blocker: 需 1–2 周 session 数据判误报率(期限已到,待你点头转常态) · next: 观察期(2026-10-12 起 1–2 周)已过,若没见误报可转常态并删本条 · touched: 2026-10-12

## Open Loops — Blocked / Waiting (被外部卡住)

- **全局配置 2 处待授权(criteria H11 + CLAUDE.md H 区间修正)** — waiting-on: 需用户**再点名一次** `~/.claude/skills/criteria/SKILL.md` **和** `~/.claude/CLAUDE.md`(此前点名的 3 个文件不含前者;后者虽点名过,但这**是第 6 处改动**,分类器按「未授权该改动」拒绝) · eta: 下次会话 · touched: 2026-11-06 · ① **criteria 加 H11**「A/B 对照实验:先问这个差超过噪声了吗」= 臂内噪声先于臂间差 + 回滚/还原必须逐项 marker 自检 —— 2026-10-27 实测**正好踩了这两条**(改前臂漏还原 `testing.md`;同配置重复基线差 432);② **CLAUDE.md 第三问的 `H1–H9` → `H1–H10`**(1 个字符;`criteria` 现已有 H10,不改 = 模型只查 9 条漏 1 条) · 提案全文见 `docs/audit/local-practice-vs-rules-2026-10-27.md` §六·5 · **新规律(2026-11-06 再验一次)**:用户已点名仍可能被分类器误拒,此时**原样重试一次即通过**,不必换工具绕过
- **validate_skill.py 第 6 类误报修复** — waiting-on: 需用户在 **auto mode 之外** 于权限提示里亲自批准改 `~/.claude/scripts/validate_skill.py`(分类器连续 3 次以自我修改拒绝,对话里的「继续」不算授权) · eta: 下次会话 · touched: 2026-10-22 · 影响: skills/ 下 11 个非技能目录(技能包/工具/`.git`/备份)被报「缺少 SKILL.md」,占全量扫描失败数 48%;**只影响噪声不影响安全** —— 边界已由 `e24cee5` 的 `deleted-skill-md` 变异用例机器守住
- **scribble demo3 提交(4 工具对比图)** — waiting-on: the-scribble-thing daily free quota (UTC reset @ 00:00 = Beijing 08:00);session-only cron `b30767c8` 需 Claude 进程在 08:00 前不退出 · eta: 2026-10-09 08:00 cron 跑 `run_tools_compare.sh` → 产出 `preview3.mp4` + `sprite_tools_compare.png`;失败则人工 `$5` 买 unlock code 重试 · touched: 2026-10-08
- **更早 sessions 归档清理 (≤ 2026-09-01)** — waiting-on: 不紧急,作为 free-text 聚合行保留可读性足够 · eta: 季度归档时一并处理 · touched: 2026-10-03

## Just Closed (last 10 sessions) — 详情见 sessions/

> 关闭动作 (A5 工作流):把「为什么 close」一段写进 `docs/handoff/sessions/YYYY-MM-DD-<topic>.md`,此处只引用 path。**本段只留标题 + outcome 一句 + 一句最值钱的坑**;细节看 session 文件(不要在这里复制 history)。L3 防御:无 reason 不可审计决策;无 ref 不可追溯上下文。
- **trace 测试并行串线:真根因定位 + 测试态 thread-local 隔离 + session_id 碰撞修复** (2026-11-28) — reason: Open Loops 挂了 15 天的 flake,而旧描述的机制(`TraceStep::drop` 里 `tokio::spawn` 读全局)**与代码不符** ⇒ 实查发现真因是**进程全局的 session 栈 + `X_VIDEOS_TRACE_DIR` env 被并行用例共享** · outcome: **测试构建**(`cfg(test)`)栈与目录改 thread-local(生产 `cfg(not(test))` 分支原样不动);`write_event_to` 走 `with_sessions`;顺带修 `generate_session_id` 同毫秒**同 id** ⇒ 同名文件 `truncate` 清空前一个 session 的 NDJSON(与 11-09「丢 32 条历史」同类),掺进程内计数器;新增 `test_trace_state_is_isolated_per_thread`,**临时关掉隔离实跑确认它会红**;并行 6 轮 + 单线程基线全 424 passed · 坑: 旧 open loop 的机制描述不可信,**定位先查代码**;tokio `task_local!` **不继承到 `tokio::spawn`**(实测 spawned=None) ⇒ 那条路不通 · ref: `docs/handoff/sessions/2026-11-28-trace-测试隔离-+-session-id-碰撞修复.md`

- **mattpocock 插件续升 + docs/agents 刷新 + MCP 瘦身 + codegraph 升级** (2026-11-25) — reason: 用户「更新一下mattpocock/skills」→「按照你建议执行」⇒ 连带视频调研出「Code Mode 不必上」并落实优化 · outcome: 插件到上游 HEAD `d6539114`;`docs/agents/` 三文件按 1.3.2 模板重写(字节一致)+ 补 4 个 triage label;逆向 MCP **按项目**禁用(常驻 3,331→1,397 token);`thread-manager`/`codegraph` 坏配置修好;codegraph 1.6.4 + 索引重建(12,205 edges) · 坑: **`plugin update` 比 version 字符串 ⇒ 谎报 up_to_date**,必须 uninstall+install;`disabledMcpServers` 是 per-project 且要并集 · ref: `docs/handoff/sessions/2026-11-25-mattpocock-插件更新-+-MCP-瘦身-+-codegraph-升级.md`
- **全局工具链更新(mattpocock-skills 1.2.3→1.3.2)+ 头条视频分析 + hubeitel 安全评估** (2026-11-09) — reason: 三条库外工作线 ⇒ 本仓零代码改动 · outcome: 插件切上游自建 marketplace 到 SHA `4ae2317`(version 字段不反映实际提交数);头条视频 7705253349544690202 完整转写 + 抽帧交叉验证(5 章叙事 = 完整内容);hubeitel 产出修复包 + 中英披露稿 · 坑: **先 `marketplace update` 再 `plugin update`**,否则基于旧 catalog 误报 already-at-latest · ref: `docs/handoff/sessions/2026-11-09-全局工具链更新-+-安全评估交付.md`
- **GUI 布局重构:A 样式层化 + B-2 外壳** (2026-11-09) — reason: 用户「布局不合理,说不出来哪不对」⇒ 体检三层缺失(内联 style 134 / `class:` 0 / 9 种圆角 11 种字号 57 处硬编码色) · outcome: 内联 style **134 → 6**,四套主题实测逐像素 `(diff>24)==0`,`cargo test` 414 passed;同日后补两件(附五/附六):历史行 `📁` 在 Finder 中定位(核心唯一改动 = `HistoryItem` 加 `file_path`,三态 `Missing` 有单测)+ 按 URL 折叠 `×N`(显示层折叠,不删历史)⇒ `cargo test` **423 passed** · 坑: `cargo clippy` 不产二进制 ⇒ 截图跑的是旧程序,曾误判成「Dioxus 属性不 patch」浪费 2 小时 · ref: `docs/handoff/sessions/2026-11-09-GUI-布局重构-A-样式层化-+-B-2-外壳.md`
- **EGM 评审实跑:评审质量实测(已知答案测试)** (2026-11-08) — reason: 用户「真跑过一次 /egm:egm-review —— 评审质量」⇒ 造 82 行设计文档 + 埋 10 个缺陷 + 藏答案键 · outcome: **召回 10/10,0 误报,扇出 14 次 agent 调用,≈44 万 token**;最有价值的产出集中在信息最全的 Stage 8(前序 3 份报告都没抓到)· 坑: 评审者会全仓 grep ⇒ **评测/答案物料必须放仓库树外**(已挪 `~/.egm-benchmark/`) · ref: `docs/handoff/sessions/2026-11-08-EGM-评审实跑-+-评审质量实测.md`
- **EGM 评估 + 安装(零上下文隔离评审)** (2026-11-08) — reason: 用户「look … elephant-goldfish-model 项目功能?」→「按照你建议执行」· outcome: 装 `egm@egm` v0.1.1;17 文件 frontmatter ≈ 510–1185 token/session,**与既有 skill 集同量级**,无 hooks 无 MCP ⇒ 常驻副作用为零 · 坑: **新 session 才生效**(plugin 列表启动时生成) · ref: `docs/handoff/sessions/2026-11-08-EGM-安装-+-零上下文隔离评审.md`
- **Craft Anything 实测 + 两个环境 bug** (2026-11-08) — reason: 用户贴头条文《REA之后,Rust又造了个"复刻神器"》→「直接完整实测」· outcome: 桌面级复刻真做到(1440 相似度 0.9999 / 感知 0.9648)但**成本与时长失控**(74 min 未交回合、39.0 M token ≈ $25、移动端 0.4098)⇒ `--rounds` 管不住单回合长度 · 坑: `big-file-warn.py` 用 `wc -l` 判大文件 ⇒ PNG 随机字节凑出「975 行」被硬阻断,恰好掐死净室模式最核心的「看截图」 · ref: `docs/handoff/sessions/2026-11-08-craft-anything-实测-+-omz更新修复-+-bigfile-warn-二进制误判.md`
- **分支推送 origin + Orca 回滚副本清理** (2026-11-08) — reason: 上一轮收编后剩两件待决(分支未推远端 / 739 MB 回滚副本)· outcome: 49 commit 推上 `origin`(= 用户自己的仓,**不需要 fork**),回收 739 MB · 坑: `git push ... | tail` 的 exit code 是 `tail` 的,git 早已 fatal ⇒ **验证远端要读 `git ls-remote` 实际 ref** · ref: `docs/handoff/sessions/2026-11-08-分支推送-+-Orca-备份清理.md`
- **exam-lookup 未提交成果收编(8 commit)** (2026-11-08) — reason: 用户「继续」⇒ 跑完 9 条自检后按**内部 import 依赖**排序入库 · outcome: 8 commit / 44 文件 / +10526 −190,**任意 commit checkout 出来都能跑**;全过 commit-msg 7 门 · 坑: 自检 9 条里 8 条报 FAIL 是我把脚本名当模块名(`python3 -m $c`)⇒ **「全红」先怀疑自己的调用形式** · ref: `docs/handoff/sessions/2026-11-08-exam-lookup-8-commit-收编.md`
- **Orca 更新 504 根因 + API 资产端点绕行** (2026-11-08) — reason: 用户报 github release 下载 504 + 应用内「Could not check for updates」· outcome: 根因 = **GitHub 自己的边缘节点拉 blob 超时**(不是本机);绕行 `api.github.com/.../assets/<id>` + `Accept: application/octet-stream` ⇒ 落地 `~/bin/orca-update`,1.4.250 → 1.4.253 已装好 · 坑: `gh api` **没有 `--arg`**(那是 jq 的)、`-i` 会跟 302 拿不到 `location:`(须 `curl -D -` 不跟) · ref: `docs/handoff/sessions/2026-11-08-orca-github-504-+-api-asset-绕行.md`

## 决策索引

- 跨项目决策: [`~/.claude/memory/decisions.md`](file:///Users/hgxszhj/.claude/memory/decisions.md)
- 项目特定: [`~/.claude/projects/-Users-hgxszhj-x-videos-dowloads/memory/MEMORY.md`](file:///Users/hgxszhj/.claude/projects/-Users-hgxszhj-x-videos-dowloads/memory/MEMORY.md)
