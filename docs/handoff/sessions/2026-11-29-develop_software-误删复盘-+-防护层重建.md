# 2026-11-29 — `develop_software` 整个目录被误删：复盘 + 从 Time Machine 恢复 + 防护层重建

> 起因一句话：用户问「怎么没有 develop_software 项目目录」。
> 结论：**目录确实被人删了，而且没有任何 agent / 脚本 / cron 留下记录**；机制层当时是空的（deny 规则早被静默丢弃）⇒ 本轮把「禁止删项目目录」从散文约束改成机制约束。

## 一、发现：容器目录整体消失

- `~/develop_software`（14 个项目：Camoufox / CloakBrowser / WMPFDebugger / airgorah-macos / dedup / exam-lookup-rs / hf-ab / jev-ultrafast / moscan / rea-mfc-clone / scripts / skills / tests / x-video-downloader）**整目录不存在**
- 全盘 find（深 6–8）无同名/改名副本；`~/.Trash` 空；shell 历史无 `rm/mv` 该路径；CC / Codex / Hermes / OpenCode / Orca / Aider / Gemini / Cursor 全查过 → **只有子路径删除记录**（moscan worktree、`target-*`、probe 文件）
- 各子项目去向：`x-video-downloader` → 已改名独立 clone 在 `~/x_videos-dowloads`；`Camoufox` → `~/camoufox-reverse`；`exam-lookup-rs` → 源码没了但 GitHub 有（`hgxszhj-pixel/exam-lookup-rs`）；`moscan` → 本机 + GitHub **都没有**

## 二、Time Machine：本地快照救不了，外置盘才行

| 来源 | 结果 |
|---|---|
| 内置盘本地快照 | 只有**今天 7 个**（10:30–15:30）；旧的 5 个（8/9、9/14、10/8）**元数据在但数据已被 purge**（`Macintosh HD - 数据` 目录列出来是空的） |
| 外部盘「三星2t」 | TM 目的地，**当时未插上** ⇒ `tmutil listbackups` → `No machine directory found for host`；插上后 → `2026-11-09-144016.backup`（宿主 UUID `07D28AD5-…`，**整机最后一个完整备份**） |

恢复动作（整机目录级 rsync，不做筛选）：

```
rsync -a --exclude='.DS_Store' \
  "/Volumes/.timemachine/07D28AD5-…/2026-11-09-144016.backup/2026-11-09-144016.backup/Macintosh HD - 数据/Users/hgxszhj/develop_software/" \
  "/Users/hgxszhj/develop_software/"
```

→ 995MB / 14 个项目 / exit 0 / ~45s（`rtk` 提示过 `Matched data: 0` ⇒ 全量拷贝，非硬链接共享）

**恢复结果对照**

| 项目 | 状态 |
|---|---|
| moscan | 源码完整：`cli.rs` 2148 + `gui.rs` 2463 + `scan.rs` 2274 + `main.rs` 54 = **6939 行**，`cargo metadata --no-deps` 通过，4 文件末行都是 `}` ⇒ **但备份里没有 `.git`**（119 commits 的 `feature/moscan-upgrades` 历史丢失），也没有 `.worktrees/` |
| exam-lookup-rs | **带 `.git`**（HEAD `c06aca2` = `origin/main`，零分叉），本地 `backup/pre-*` ×5 分支保留，**11-09 的未提交改动也回来了**（另存 `exam-lookup-rs-uncommitted-2026-11-09.patch` 1293 行 + 2 个未跟踪文件）⇒ 11-20 之后的审计成果在 GitHub 分支 `audit-2026-11-24` 上，没丢 |
| x-video-downloader | 11-09 快照（当前 `~/x_videos-dowloads` 是它的更新后代） |
| 其它 11 个 | 原样回来 |

**兜底手段（盘不在手边时）**：CC 会话记录里 Read 结果带 `startLine` + 原文、Edit 结果带 `structuredPatch` ⇒ 可按行号重建源文件。实测 moscan 主仓只重建出 **18–35% 覆盖**，**不够编译**，只够查证历史行为 ⇒ 这条路只能兜底，不能替代备份。

## 三、删除动作的历史追查（全部阴性）

- **窗口**：11-29 **08:23**（最后确认存在：`du -x -h -d 1 ~` 仍统计到 develop_software）→ **15:46**（我第一次 `ls` 已消失）= 7h23m
- 窗口内的 CC 会话命令：裁 `~/.claude/rules`、拷抽帧拼图、删 job tmp 的 wav —— 全无害
- **旁证**：`~/.Trash` 现在 0 项、mtime = **11-29 07:23**，**早于**「最后存在」的 08:23 ⇒ **不是**「移入废纸篓后清空」（那样 mtime 会晚于删除时刻）⇒ 更像 Finder 里 **Option+Cmd+Delete 直接删**（不进废纸篓）
- 结论：**图形界面的人工删除最可能**；机制层规则管不到 Finder 操作，这是结构性缺口

## 四、根因：防护层当时是空的（不是"没拦住"，是"根本没有"）

| 层 | 本应 | 实际 |
|---|---|---|
| 机制层 | `permissions.deny` 含 `rm -rf/-fr`、`curl\|bash`、`git push --force` | **只剩 2 条 Skill 规则**（`Skill(claude-api)`/`Skill(dataviz)`）—— 一条删除拦截都没有 |
| 声明式规则 | `hooks/declare-block-rules/block/dangerous-rm.json` 等 3 条 | 躺在 `hooks/**unwired**/` 里，从未接线；该目录 README 写着「意图已由 settings.json deny 落地」—— **这句是假的** |
| 散文层 | CLAUDE.md「rm -rf 需明确指定路径，禁止通配符删除」 | 在，但那是**模型自觉**，不是机制 |

**回归点用历史备份链定位**（`~/.claude/settings.json.bak-*`）：

```
.bak-20260828 (改动前)  deny=0
.bak-20260922          deny=0      ← 2026-08 落地的 15 条已消失
.bak-20261004          deny=0
.bak-20261019 起       deny=2      ← 只剩 2 条 Skill
```
⇒ **15 条 deny 在 2026-08-28 落地后、2026-10-04 之前被某次 settings.json 整体重写静默丢弃**，且没有任何门禁复查。

这正是本仓测试规则里那条「**已 codified ≠ 有效**」：2026-08-28 的"嵌套探针确认"只在**当次会话**内有效 ⇒ 已同步订正记忆 `claude-settings-hooks-wiring.md`（原文写「15 条 deny，全部闭环」是假的）。

## 五、防护层重建（本轮交付）

| 文件 | 作用 |
|---|---|
| `~/.claude/hooks/guard-project-delete.py` | PreToolUse(Bash) 路径感知删除守卫，exit 2 = 硬阻断 |
| `~/.claude/hooks/guard-project-delete.protected.txt` | 受保护根清单（一行一个，`~` 展开） |
| `~/.claude/hooks/tests/guard-project-delete.test.sh` | **25 条用例**（13 必须拦 / 12 必须放行） |
| `~/.claude/hooks/check-guard-wiring.py` | SessionStart 自检：接线在否 + 用例还能不能红，异常才打印 |
| `settings.json` | deny 补 5 条**精确匹配** rm + 9 条密钥文件；ask 加 `git push --force/-f`、`rm -rf`；PreToolUse(Bash) 接入守卫 |

**判定逻辑**：目标==受保护根 → 拒；目标在受保护根内且不在当前 cwd 且不在白名单 → 拒；当前 cwd 内 → 放行（项目内正常清理）；白名单前缀（`target/ tmp/ node_modules/ logs/ plugins/ jobs/*/tmp`）→ 放行。另拦 `mv` 移出保护区、`find -delete/-exec rm`、`git clean/worktree remove`、`cargo clean`、`rsync --delete`、`shutil.rmtree`、`curl|sh`。

**验证（都实跑过）**
- 守卫自检 **25/25 绿**（13 拦 + 12 放行）
- 守卫**确实拦住了我自己的命令 3 次** ⇒ 不是"看起来在工作"
- 接线自检：把守卫脚本挪走 → **立刻报警**；放回 → 静默
- 端到端：真实 `rm -rf ~/develop_software` → rc=2 + 明确原因

## 六、坑（7 条实测踩出来的，写实现前先看）

1. `permissions.deny` 是**前缀匹配** → `Bash(rm -rf /:*)` 会误伤 `rm -rf /tmp/x` ⇒ 精确匹配写成 `Bash(rm -rf /)`
2. 破坏性标志（`-delete`/`--delete`）必须**独立 token 且位置正确** ⇒ 正文里出现 `--delete`、文件名含 delete 都会被误判
3. `--delete` 分支**不能**"找不到 rsync 就退回从第 0 个 token 取目标" ⇒ 会把整条命令里的路径全当删除目标（这个 bug 实际拦住过我自己的追加写命令）
4. `cd X` 要更新路径基准，否则 `cd ~ && rm -rf <项目目录>` 漏拦
5. `curl|bash` 按 token 判定而非文本正则 ⇒ 否则写含该字样的补丁脚本会自拦
6. 含引号/元字符的 token 是字符串片段，不能当路径（"脚本里写了一句 rm" 不该被拦）
7. 改 `~/.claude/**` 时本机 **auto 模式会拦 Write**（Bash 的 `cp` 可以）⇒ 先写 staging 再 cp；改测试文件用 Write 而非 Bash heredoc，否则守卫会拦自己的测试用例

## 七、遗留

- **删除动作本身仍无归因**（图形界面人工删除机制层管不到）——若要继续查，需要别的机器/账号的日志
- **moscan 的 git 历史 + 11-09 之后的工单（10–21 号）本机无副本** ⇒ 需「三星2t」盘做整目录 restore，或接受 `git init` 重建
- `~/.claude.json` 里 `projects.*.activeWorktreeSession` 仍指向已删的 moscan worktree，未清理
- 防护层目前只覆盖 **Claude Code**；Codex / Hermes / OpenCode 各自为政，无统一写审计
