# exam-lookup 网页 UI 审计与整改（Hallmark sloplint，2026-12-03）

> 工具：[Hallmark](https://github.com/Nutlope/hallmark) 的 `sloplint.mjs`（已装为 Claude Code plugin `hallmark@hallmark`），
> 定位：**反 AI 味设计 lint**（16 条 Floor + Reflex + Finish 三层门禁）。
> 本轮：**审计 → 整改 → 落成只读门禁**。整改只动 `exam-lookup/ask.html`（唯一的活页）。

## 怎么跑（可复算）
```bash
cd exam-lookup
bash scripts/ui_lint.sh            # 静态层(秒级)
bash scripts/ui_lint.sh --render   # 加真浏览器渲染层(慢,8 个宽度)
```
门禁脚本会自己找 `~/.claude/plugins/cache/hallmark/hallmark/*/hallmark/scripts/sloplint.mjs`（版本号用 glob 兜住升级）；
找不到就**跳过不算失败**。渲染层需要 `puppeteer-core`（`HALLMARK_PUPPETEER` 指到装有它的目录）+ 本机 Chrome。

## 先划清边界（审计前必做，否则数字全是噪音）
- **只审自研页**：`ask.html` 是唯一活页（`webui.py` 的 `GET /` 直接吐它，`exam-lookup/.gitignore` 只放行 `!ask.html`）。
  `kb.html` / `edu.html` / `ml.html` 是**未跟踪的本地残file**；`ks.html`(360搜索) `sg2.html`(搜狗) `ctyun.html` `help.html`(天翼云)
  `s.html`(考试酷) `g.html`(Gitee) 是**第三方页面快照** —— 整目录一起审会得到 1240 条 FAIL，
  其中约 1200 条来自抓取件（ks.html 一家 1487 条）。**门禁只审 `ask.html`。**
- **Hallmark 的营销页门禁不适用**（Floor 不可豁免 ⇒ 只能在门禁脚本里显式排除）：
  `20`(CSS 首行盖 Hallmark stamp，只对 Hallmark 自己产出的页面有意义)、
  `19`(文案里的破折号，规则针对英文散文；本页是中文)、
  `77`(页面要 6–9 个 section，落地页要求)、`79`(首屏不许有空白)、`44b`(hero 三件套) —— 本页是**单屏工具**。

## 整改前 → 整改后
| | 静态层 | 渲染层 |
|---|---|---|
| 整改前 | **31 FAIL** / 11 REFLEX / 4 WARN | **32 FAIL** / 12 REFLEX / 4 WARN |
| 整改后 | **0 FAIL** / 11 REFLEX / 0 WARN | **0 FAIL** / 11 REFLEX / 0 WARN |

剩的 11 条 REFLEX 是「纯白底」（`7b`）—— 本页刻意用高对比中性色（文件里写明「主色走高对比中性色」），REFLEX 本就不拦发布。

## 改了什么（ask.html）
| # | 问题 | 修法 |
|---|---|---|
| 1 | **移动端 tab 炸行**：320px 下 6 个 tab 换行，「免费资源」换 4 行 | `.tab{white-space:nowrap;flex:0 0 auto}` + `.tabs{max-width:100%;overflow-x:auto;scrollbar-width:none}` |
| 2 | **横向滚动条（三个宽度全中，实测 scrollWidth 389/789/1461 vs 视口 375/768/1440）** | 根因：`.top` 是 body 的**直接子元素**，却带着 `.wrap` 的横向负 margin(-1.25rem) ⇒ 比视口宽 21px。改成 `margin:-1.4rem 0 1.25rem`（满宽交给块级本身，内容对齐交给 `.topin` 的 max-width + 同样 padding）；窄屏同理 |
| 3 | `.skip` 跳转链���用 `left:-9999px`，靠 clip 硬切 | 改 `transform:translateY(-250%)`（聚焦时 `transform:none`），横向不再溢出 |
| 4 | **textarea / select 边框对比度 1.31:1 < 3:1**（非文本对比度） | 新增 `--control-line` token（暗 #6b6b73 / 亮 #8b8b93，均 ≥3:1），控件边框改用它 |
| 5 | 颜色字面量散在 CSS/JS 里（`#fff` / `#2b6` / `#c33` / `#2a2f3a` / `#12141a`） | 全部进 `:root` token：`--on-chip` / `--embed-bg` / `--embed-line`，并把 `var(--accent,#2b6)` 的字面量 fallback 去掉；JS 里 `el.style.border` 也改用 `var(--ok)/var(--bad)` |
| 6 | 进度条动画 `transition:width`（动画 width 是性能坑） | 改 `transform:scaleX()` + `transform-origin:left`，JS 四处从 `style.width` 改成 `style.transform` |
| 7 | 中点 meta 串 ×7（「选库练习 · 答完立刻看对错和解析 · …」——AI 味最重处） | 改逗号/分号 + `<br>` 分行 |
| 8 | 文案里的破折号 | 顺手改掉几处（其余保留：中文破折号是正常标点，见白名单） |
| 9 | textarea 焦点环用 `border + box-shadow` 且带渐入过渡（焦点环必须即时出现） | 焦点环统一走 `outline`（与全局 `:focus-visible` 规则一致），去掉 box-shadow 过渡 |
| 10 | 长按钮标签「导出本库 md（丢进 Obsidian / Notion）」 | 标签缩短为「导出本库 md」，括号内容进 `title` |
| 11 | `.moremenu` 既有边框又有宽柔阴影 | 二选一：保边框（浅色下白底需要边），去掉 `--shadow-md` |
| 12 | `.status` 数字未用等宽数字 | 加 `font-variant-numeric:tabular-nums` |

## 验证
- `bash scripts/ui_lint.sh` → **0 FAIL / 11 REFLEX / 0 WARN**，退出 0；`--render` 同上 ✓
- `python3 webui.py selftest` → **OK**（webui.py 对 ask.html 有 `isOrd` 断言契约，未破坏）✓
- 内联 JS `node --check` → 语法 OK ✓
- puppeteer 实测横向溢出：375/768/1440 三宽度 `scrollWidth == clientWidth` ✓（改前 389/789/1461）
- 截图人工确认：375px 下 tab 单行 + 横向可滚；1440px 顶栏满宽、内容对齐 ✓

## 已知遗留（有意不改）
- **REFLEX 7b 纯白底 ×11**：中性配色是本页刻意的设计（见文件头注释），REFLEX 不拦发布。
- **Hallmark 未装时门禁跳过**（退出 0 而不是失败）—— 门禁不能因为"工具没装"把提交堵死。
- 编辑期 Floor hook（`install-hook.mjs`）**未装**：它要改全局设置，需单独拍板。

## 关联
- 门禁脚本：`exam-lookup/scripts/ui_lint.sh`（白名单写在脚本头部，改白名单要连理由一起改）
- 工具本体：`~/.claude/plugins/cache/hallmark/hallmark/2.0.0/hallmark/`（SKILL.md 18KB + references/ 30+ + scripts/ 14 个）
- 与本仓既有 anti-slop Stop hook 同域（那个管文本，这个管前端）
