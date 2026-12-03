# exam-lookup 网页 UI 审计（Hallmark sloplint，2026-12-03）

> 工具：[Hallmark](https://github.com/Nutlope/hallmark) 的 `sloplint.mjs`（已装为 Claude Code plugin `hallmark@hallmark`），
> 定位：**反 AI 味设计 lint**。本轮用它的 **Floor / Reflex / Finish 三层门禁**给 exam-lookup 的自研页面做体检。
> 只做**审计**，未改任何页面代码。

## 怎么跑（可复算）
```bash
SL=~/.claude/plugins/cache/hallmark/hallmark/2.0.0/hallmark/scripts/sloplint.mjs
node "$SL" exam-lookup/ask.html exam-lookup/edu.html exam-lookup/kb.html            # 静态层
export HALLMARK_PUPPETEER=<装有 puppeteer-core 的目录>                              # 渲染层需要
export CHROME_PATH="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
node "$SL" exam-lookup/ask.html --render                                           # 真浏览器 8 个宽度
```
产物：`exam-lookup/.hallmark/shots/`（skill 自带 .gitignore，不入库）。

## 结论：自研 3 页 = 43 FAIL / 15 REFLEX / 7 WARN（静态）+ ask.html 渲染层 32 FAIL / 12 REFLEX / 4 WARN
> ⚠️ **先把抓取件剔掉**：`exam-lookup/` 里的 `ks.html`(360搜索快照) `sg2.html`(搜狗) `ctyun.html` `help.html`(天翼云)
> `s.html`(考试酷) `g.html`(Gitee) 都是**第三方页面快照**，审计它们没有意义 —— 它们贡献了 1240 条 FAIL 中的
> **约 1200 条**（ks.html 一家 1487 条），真正的自研页面只有 ask / edu / kb。

## 真问题（按性价比排序）
| # | 问题 | 证据 | 修法 |
|---|---|---|---|
| 1 | **移动端 tab 栏炸行**：320px 下 6 个 tab 文字换行，「免费资源」换 4 行 | gate 49a，渲染层 | tab 容器 `flex-wrap: nowrap` + 横向滚动，或标签缩短 |
| 2 | **三页都没有 `:focus-visible`** | gate 26a ×3 | 给 `button/a/input/select` 统一加焦点环（≥3:1 即时出现） |
| 3 | **三页都没有 `overflow-x: clip`** | gate 34 ×3 | `html, body { overflow-x: clip }` |
| 4 | **颜色字面量没进 token** | gate 48：ask 42 处 / kb 15 处 / edu 5 处 | `kb.html` `edu.html` **一个 `var(--)` 都没有**；ask.html 有 88 个 `var(--)` 但仍混着 42 个字面量 → 收进 `:root` token |
| 5 | **中点 meta 串**（AI 味最重处） | gate 63：ask 4 处 | 如「选库练习 · 答完立刻看对错和解析 · …」→ 换行/分栏/发丝线分隔，或只留 byline 一处 |
| 6 | **1440px 下 hero 下方 385px 空白** | gate 79（渲染层） | 首屏内容居中或加视觉，别拿文案填 |
| 7 | `<svg>` 缺 `aria-hidden`/`aria-label` | gate 33（help.html） | 装饰性图标加 `aria-hidden="true"` |
| 8 | 文案里的破折号 / 缺 `lang` 与 meta description | gate 19、F23 | 破折号换逗号冒号；`<html lang="zh-CN">` + 一句 meta description |

**REFLEX 里值得看的**：间距不在 4px 网格（gate 24b，452 条里绝大多数来自抓取件）；纯白底（7b，工具型页面可保留）；
`:active`/`:disabled` 态缺失（26b）。

## **不适用**于本仓的 Hallmark 专属规则（别照抄）
- **gate 20「CSS 首行必须是 Hallmark stamp」** —— 只对 Hallmark 自己产出的页面有意义，自研页无脑忽略。
- **gate 77「页面要 6–9 个 section」** —— 那是营销落地页的要求；ask.html 是**单屏工具**，1 个 section 是对的。
- **gate 44b「hero 三件套必须在 1280×800 内可见」** —— 同上，工具页没有 hero 叙事。
- **gate 8「禁编造指标/证言/logo 墙」** —— 本仓没有这类内容，本来就不触发。

## 复跑建议
把静态层挂成一条**只读门禁**（不改代码、只报数），例如给 exam-lookup 加
`bash scripts/ui_lint.sh`（跑 sloplint + 按本仓白名单过滤 gate 20/44b/77），新页面进来时跑一次；
渲染层（`--render`）较慢，适合手动触发而不是每次提交都跑。

## 关联
- 工具本体：`~/.claude/plugins/cache/hallmark/hallmark/2.0.0/hallmark/`（SKILL.md 18KB + references/ 30+ + scripts/ 14 个）
- 仓库现状：`exam-lookup/design-system/exam-lookup/` 只有 **MASTER.md + pages/practice.md 两份规范**，**没有 CSS token 文件**
  —— 这是 gate 48 这么多命中的根因：规范写了，token 层还没落地。
