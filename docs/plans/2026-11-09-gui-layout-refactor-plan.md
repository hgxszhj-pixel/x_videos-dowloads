# GUI 布局优化计划书（Dioxus 桌面端）

**项目**：x_videos-dowloads（Rust + Dioxus 0.7.9 desktop）
**日期**：2026-11-09
**状态**：方案待选（尚未动代码）
**硬约束**：不改核心逻辑（下载 / 解析 / 登录 / 课程池 / 历史 / 配置），功能零回归

---

## 0. 一句话结论

现在的界面不好看**不是配色问题，是三层结构缺失**：①没有样式层（134 处内联 style、0 个 class）；②没有布局骨架（9 个模块全堆在一条竖列里，一展开就把别的顶下去）；③没有尺度系统（9 种圆角、11 种字号、34 个散落色值）。

所以「换个好看的框架」解决不了它。建议顺序是：**先补样式层（方案 A），再上布局骨架（方案 B）**；组件库（方案 C）只在 B 阶段局部取用，不全盘引入。

---

## 1. 现状体检（都是实测数字，不是感觉）

| 指标 | 实测 | 说明 |
|---|---|---|
| 内联 `style:` 字符串 | **134 处** | `app.rs` 27、`app_course_pool.rs` 19、`components.rs` 16…… |
| `class:` 属性 | **0 处** | 项目里**没有任何 CSS 文件**服务于 GUI |
| border-radius 取值种类 | **9 种**（3/4/5/6/8/10/12/16px + 50%） | 没有刻度 |
| font-size 取值种类 | **11 种**（10/11/12/13/14/15/16/18/22/24/48px） | 相邻差 1px 的 12/13/14 混用 |
| 硬编码 hex 色值 | **57 处 / 34 个不同色** | 主题之外的散色，如 `#6f5cff`、`#4a4a6a`、`#f5f5f5` |
| 顶层堆叠模块 | **9 个** | 见下方 IA |
| 伪类（hover/focus/active） | **0** | 内联 style 写不了伪类，所以所有按钮只有 `transition` 没有目标态 |

### 1.1 顶层信息架构（`app.rs:198` 起，一条竖列从头排到尾）

```
① Header 卡   标题 + 4 个主题圆点 + ⚙️ + 📜历史 + 状态胶囊   ← 五个不相关的控件挤一行
② URL 卡      输入框 + 提示 + 4 个动作按钮 + 清空
③ ErrorPanel  （条件）
④ Settings    （条件，就地展开，把下面全推下去）
⑤ VideoCard   （条件）
⑥ BatchVideo  （条件）
⑦ CoursePool  （条件，min-height 360px）
⑧ Progress    （条件，与 ⑦ 互斥）
⑨ History     （条件，就地展开）
```

### 1.2 具体病症（可核对）

1. **低频设置占了最高位置**：主题切换（一年改不了几次）占据 header 右侧主位，和「历史」「状态」抢注意力。
2. **没有视图分区**：历史 / 设置是"就地展开"，展开后主内容被推走，没有返回路径，也无法两个视图并看。
3. **大窗口浪费**：整页 `padding: 24px` + 全宽卡片，窗口一拉宽，内容横向拉伸、纵向大片空白（你那张截图里约 60% 是空的）。
4. **主题只管一半**：`theme.gradient()` 管背景和部分按钮，但「分析课程」写死 `#6f5cff`、disabled 写死 `#4a4a6a`、灰底写死 `#f5f5f5`/`#e8e8e8` ⇒ 切主题时页面不统一，绿主题里挂着紫按钮。
5. **无交互态**：所有按钮 `transition: all .3s` 但没有 `:hover/:active/:focus-visible`，鼠标移上去什么也不变；⚙️ 是纯 emoji 无 `aria-label`，键盘 Tab 到看不见焦点。
6. **没有空状态**：课程池未加载时是一块 360px 高的空框，没有"粘贴课程链接 → 点分析课程"的引导。
7. **比例失衡**：输入框 52px 高、按钮 44px、卡片圆角 16px、内边距 24px —— 尺寸靠手感，没有 4px 网格。

---

## 2. 外部方案调研（2026-11 现状）

| 选项 | 是什么 | 对本项目的关键事实 |
|---|---|---|
| **原生 CSS 文件**（官方推荐） | Dioxus 用标准 HTML/CSS；`asset!("/assets/app.css")` + `document::Stylesheet` | ⚠️ `asset!` 的打包/哈希重写**由 `dx` CLI 完成**；本项目是 `cargo build` + 无 `Dioxus.toml`，直接用 `asset!` 在 cargo 构建下资源解析不到（官方 issue #2526 就是这条）。替代：`<style>` 元素 + `include_str!("../assets/app.css")`，**零构建链改动** |
| **SCSS** | `asset!` 支持 `.scss` | 同样依赖 `dx`，同上 |
| **Tailwind** | `dx` 检测项目根 `tailwind.css` 时自动跑 CLI 生成 | 需要切到 `dx serve/build` 或手工跑 tailwind standalone CLI；纯 `cargo build` 不会生成样式 ⇒ 影响现有构建/发布脚本 |
| **dioxus-primitives** | DioxusLabs 的 headless 组件（Radix 风格，ARIA 无障碍），31 个：Dialog/Tabs/Tooltip/Progress/Select… | 只给行为与无障碍，样式自带；可作为局部替换 |
| **dioxus-components** | 上面那套的 shadcn 风格封装，`dx components add button` 把源码拷进项目 | 需要 `dx`（本机已装 `/usr/local/bin/dx`），拷进来后是普通 Rust 源码，之后可用 `cargo build`；主题走自己的 `dx-components.css` |
| **storytold/wordcraft**（参考实现，17.6k★） | Rust 写的 Word 替代品，**egui 0.37**（storytold 自家 fork），不是 Dioxus | 代码搬不过来，**布局范式可以照抄**。实测常量：标题栏 `MAC_TITLE_BAR=28px`、状态栏 `SCREEN_BAR_HEIGHT=30px`、左侧导航 `W=210px`、命令搜索框 `SEARCH_BOX_W=260px` |

**结论**：本项目 `cargo build` 的构建链是硬约束。任何"必须用 dx 才有样式"的方案都会把你的 `cargo run -- --gui` 改成 `dx serve`，这属于计划外风险 —— 只有方案 C 愿意付这个代价，且只值得为复杂交互组件（Dialog/Tooltip/Select）付。

---

## 3. 三个方案

### 方案 A：样式层化（最小侵入，先做）

**做什么**
- 新增 `assets/app.css`（约 300–400 行），在 `App` 根节点注入：`style { dangerous_inner_html: include_str!("../assets/app.css") }`（**不需要 dx、不需要 Dioxus.toml**）。
- CSS 变量做 token：`--bg / --surface / --text / --text-muted / --border / --accent / --radius-{sm,md,lg} / --space-{1..6} / --font-{xs,sm,md,lg,xl}`，四套主题各一组变量（`body[data-theme="forest"] { ... }`）。
- 134 处 `style:` → `class:`，逐屏替换；`theme.rs` 保留（`gradient()` 等继续给 CSS 变量赋值或直接废弃为常量映射），**不改任何 `state` 读写**。
- 补 `:hover/:active/:focus-visible/:disabled` 与 `prefers-reduced-motion`。

**不做什么**：不改结构、不改组件层级、不动 `handlers.rs`/`actions.rs`/`store.rs`。

| 项 | 评估 |
|---|---|
| 改动面 | 8 个 GUI 文件里的 style 字符串 + 新增 1 个 CSS 文件 |
| 新依赖 | **0**（`include_str!` 是 std；`dangerous_inner_html` 是 dioxus 内置） |
| 构建链影响 | **0**（仍 `cargo build`） |
| 工时 | 6–8 h（含逐屏核对） |
| 视觉收益 | 中高：配色统一、交互态、圆角/字号刻度 |
| 功能风险 | 低（标记结构不变，纯属性替换） |
| 回滚 | 删 CSS 文件 + `git revert` 该 commit；或不注入 style 即恢复原样 |

**验收**：`cargo build` + `cargo test` 全绿；4 套主题逐一切换无残留旧色；Tab 键走一圈能看到焦点环；窗口 800/1200/1600 宽无横向滚动。

---

### 方案 B：布局骨架重构（收益最大，A 之后做）

**做什么**
- 把单列页面改成三区：**左侧导航 220px（下载 / 课程池 / 历史 / 设置）+ 右侧工作区 + 底部状态栏 28px**。
- 视图用 `enum View { Download, CoursePool, History, Settings }` 切换（纯粹的 GUI 侧状态，新增字段只加到 `AppState`，不影响任何下载逻辑）。
- 主题切换从 header 移到设置页（或侧栏底部），header 只留「标题 + 当前状态」。
- 每个视图独立滚动（`overflow-y: auto`），不再互相顶开。
- 内容列 `max-width: 960px` 居中，解决大窗口拉伸/空白。
- 课程池加空状态引导卡；下载视图内「单视频 / 批量」用 Tabs 而非两个条件块叠着。

**不做什么**：不新增功能；不改任何 `handlers/*` 的处理流程；不改数据结构（只在 `AppState` 增 `view: View` 一个字段）。

| 项 | 评估 |
|---|---|
| 改动面 | `app.rs` 主结构重排、`app_history.rs`/`app_settings.rs` 从"就地展开"改为"视图内容"、新增 `layout.rs`（导航+状态栏），其余组件原样搬入 |
| 新依赖 | 0 |
| 构建链影响 | 0 |
| 工时 | 10–14 h |
| 视觉收益 | **高**：直接解决"堆叠 / 空白 / 层级混乱 / 无处返回" |
| 功能风险 | 中低（结构重排易漏条件渲染；用「功能回归清单」兜） |
| 回滚 | 视图枚举默认值改回 Download 且只渲染原竖列 = 一小时内可退；或按 commit 粒度回滚 |

**验收**：见 §5 功能回归清单（9 项）+ 三个窗口宽度截图对比。

---

### 方案 B 的两种形态（其中 B-2 参考 storytold/wordcraft）

用户提的 `storytold/wordcraft`（17.6k★，Rust 写的 Word 替代品）确实是**「专用软件样式」的教科书**，先把它拆开看：

```
① 标题栏            28px   左:自动保存·保存·撤销·重做   中:文档名(灰)   右:命令搜索 260px·社区·头像
② 菜单 Tab 行              File Home Insert Draw Design Layout References Mailings Review View Help
                          激活项=底部强调色下划线;右端 Comments · Editing ▾ · Share(实心强调色按钮)
③ Ribbon 功能区           按组排布,组标题在底部(Clipboard/Font/Paragraph/Styles/Editing/Voice/Editor)
                          竖细线分组,可折叠;大图标+文字与纯图标行混排
④ 左侧 Navigation  210px  自带搜索框 + 分段 Tab(Headings/Pages/Results) + 可折叠树 + 折叠按钮
   画布                    页面隐喻(白纸 + 标尺)+ 灰底工作区
⑤ 状态栏            30px   左:第 1 页/共 2 页 · 357 词 · 语言   右:视图切换 · 缩放滑杆 · 100%
```

File 后台页（backstage）是另一套壳：左侧竖导航 `Home/New/Open/Info/Save/Save As/Print/Export/Options`
＋ 底部 `Discord/About`，右侧内容区（问候语 + 模板卡片 + Recent 的**空状态文案**）。

**可搬的三条范式**（与具体技术栈无关）：

| 范式 | 现状问题 | 搬过来变成 |
|---|---|---|
| 状态栏常驻底部（30px） | 现在状态胶囊挤在 header，和标题/主题/历史抢位 | header 只剩标题；状态、进度摘要、当前账号恒在底栏 |
| 低频功能收进 File/Options | 主题切换占 header 主位；设置就地展开顶走内容 | 「File」页放 主题/输出目录/并发/Cookie/关于；历史单独成页 |
| 左侧面板自带搜索 + 分段 Tab | 课程池只是一块高 360px 的列表，无筛选 | 课程池左侧或顶部有「搜索课节 / 只看未下载 / 只看失败」分段 |

**不搬的**：③ Ribbon。我们是下载器，命令不到 10 个；ribbon 那套密度是为上百个排版命令准备的，照搬只会显得空。所以 B-2 保留"三层壳"（标题栏 → 视图切换 → 内容 → 状态栏），不做 ribbon。

| 形态 | 长什么样 | 改动 | 收益 | 风险 |
|---|---|---|---|---|
| **B-1 侧栏式**（本计划原方案） | 左 220px 竖导航 + 工作区 + 底栏 | 中 | 高 | 中低 |
| **B-2 Office 式（参考 wordcraft）** | 标题栏 28px + 顶部视图 Tab 行（下载/课程池/历史）+「File」页（主题/设置/关于）+ 工作区 + 状态栏 30px | 中高 | **最高**：最贴近"专用软件"的观感，且把主题/设置从主页彻底清走 | 中（多一个「页」的概念，要处理返回路径） |

两者共用同一套 A 阶段产出的 CSS token 与组件，差别只在导航位置与是否引入「File 页」。B-2 多约 3–4 h。

---

### 方案 C：接入 dioxus-primitives / dioxus-components（局部，可选）

**做什么**
- `dx components add tooltip dialog tabs progress` 拷入源码，替换 3–4 处自研交互控件（⚙️ 提示、清空确认、课程池 Tab、进度条）。
- 复用其 ARIA 语义，省掉自己写键盘可达性。

**不做什么**：不全盘替换、不引入 Tailwind（保持 `cargo build`）。

| 项 | 评估 |
|---|---|
| 改动面 | 新增 `components/` 目录（拷入的源码）+ 3–4 处调用点 |
| 新依赖 | `dioxus-primitives`（crates.io）+ `dx` 一次性拷源码（本机已有） |
| 构建链影响 | 低（拷入后是普通源码，仍 `cargo build`；但引入第三方 crate 版本需与 0.7.9 对齐） |
| 工时 | 4–6 h |
| 视觉收益 | 低-中（主要是交互与无障碍，不是布局） |
| 功能风险 | 中（第三方组件与 dioxus 版本漂移；Dialog 会改模态行为） |
| 回滚 | 移除拷入目录 |

**结论**：现在**不建议**。等 A+B 落地后，如果发现「提示/确认/选项卡」还缺无障碍，再单点引入 1–2 个。

---

## 4. 对比与推荐

| 维度 | A 样式层化 | B-1 侧栏式 | B-2 Office 式 | C 组件库 |
|---|---|---|---|---|
| 解决"难看" | ●●●○○ | ●●●○○ | ●●●●● | ●●○○○ |
| 解决"不合理"（结构/层级） | ○○○○○ | ●●●●○ | ●●●●● | ●○○○○ |
| 像"专用软件"的程度 | ●●○○○ | ●●●○○ | ●●●●● | ●●●○○ |
| 改动风险 | 低 | 中低 | 中 | 中 |
| 工时 | 6–8 h | 10–14 h | 13–18 h | 4–6 h |
| 新依赖 | 0 | 0 | 0 | +1 crate + dx 拷贝 |
| 动核心逻辑 | 否 | 否 | 否 | 否 |
| 可回滚性 | 极好 | 好 | 好 | 一般 |

**推荐路径**：**A → B-2 →（可选）C**。

理由：
1. A 把「随机像素」变成「有刻度的系统」，B 才好在稳定底座上搭骨架；反过来先做 B，等于在散装样式上重排，返工更大。
2. 你提 wordcraft 的方向是对的：桌面软件之所以"像软件"，靠的是**外壳层次**（标题栏/视图切换/状态栏/后台页），不是配色。B-2 就是把这层外壳搬过来，去掉不适合下载器的 ribbon。
3. C 现在不做：它解决交互无障碍，不解决布局；等 B-2 落地后若发现提示/确认/选项卡还缺 ARIA 语义，再单点引入 1–2 个。

---

## 5. 核心保护边界（写死在计划里）

**绝对不碰**：`src/gui_dioxus/handlers.rs`、`actions.rs`、`store.rs`、`poller.rs`、`types.rs`、`src/drission_client.rs`、`src/resolver_chain.rs`、`src/platform/**`、`src/commands/**`、`src/hls/**`、`src/downloader/**`、`src/core/**`。

**允许改**：`src/gui_dioxus/app*.rs`（rsx 结构与 class 属性）、`components.rs`（class 属性）、`theme.rs`（token 映射）、新增 `assets/app.css`、可在 `store.rs` **只增**一个 `view` 字段（若方案 B 采纳；如你要求"一个字都不改"，可把 view 放进 `App` 组件的 `use_signal`，完全不碰 store）。

**功能回归清单（每阶段手工过一遍，逐项打勾）**
1. 粘贴单条 URL → 获取信息 → 卡片信息正确
2. 粘贴多条 URL（空格/逗号）→ 批量信息行数正确
3. 单视频下载 → 进度条推进 → 完成 → 文件落地且可播放
4. 批量下载 → 逐条状态（pending/resolving/downloading/completed/exists/failed）正确
5. 分析课程 → 课节列表 → 全选/反选 → 开始下载 → 逐节进度
6. 登录过期 → 错误条文案与「打开登录窗口」按钮可用
7. 历史：读写、清空、条目可点击回填
8. 设置：输出目录、并发数、cookie 文件、ms_token 保存后重启仍生效
9. 四套主题切换 + 重启后主题保持

**机器验证**：每阶段 `cargo build`、`cargo test`（当前基线 **414 passed / 12 ignored**）、`cargo clippy --all-targets -- -D warnings` 全绿才合并。

---

## 6. 执行计划（分阶段，每阶段可独立回滚）

### 执行记录

| 阶段 | 状态 | 结果 / 证据 |
|---|---|---|
| 0 基线留证 | ✅ 完成 | `docs/plans/assets/gui-before-default.png`（2048×1255 窗口，深绿底 + 顶部两张卡，**下方约 70% 是空区**） |
| 1 CSS 注入冒烟 | ✅ 通过 | `docs/plans/assets/gui-spike-css-injected.png`（窗口四边可见 `#ff00aa` 3px 描边 = CSS 注入成功、变量可读）；随后改回纯 token 再比对基线：**明显差异(>24) = 0 px**，最大通道差 15（抗锯齿噪声）⇒ 注入本身零视觉影响。落在 `d9fd196` |
| 2 方案 A 样式层化 | ✅ 完成（2026-11-09） | 全部 GUI 屏已 class 化：共享组件 9 个、主界面外壳、课程池、历史、设置、视频卡、批量列表、批量进度、单下载进度。内联 style **134 → 7**，剩下 7 处都是动态值（进度百分比宽度 ×3、字号/宽度 prop ×2、主题变量 ×1、动态 theme class ×1）。四套主题实测背景 (26,26,45)/(13,25,45)/(43,32,31)/(19,37,31)，分析课程按钮随之变色。逐像素回归：设置/历史/课程池/视频卡/批量 五屏改造前后 **0 px**（最大通道差 ≤3）。期间修 3 个真 bug：①选中环写成字面量 `{ALERT_RED}` 从未插值；②主题载入后不写 context signal；③根节点 class/data-theme 属性在 Dioxus 0.7.9 桌面端只在首帧求值 ⇒ 换主题 DOM 不刷新，改用内联 CSS 变量。见 `ce3b209` / `3be080a` / `e405b98` / `4d2ef27` |
| 3 方案 B-2 外壳 | ✅ 完成（2026-11-09） | 顶部 40px 栏（品牌 + 下载/课程池/历史 Tab + File）、工作区独立滚动、底部 30px 状态栏、课程池空状态；按 Tab 切换实测 4 个视图各自正确渲染 |
| 4 收尾打磨 | ✅ 完成（2026-11-09） | 下载页按钮分三级（主行动实心 / 次行动描边 / 低优先无框 + 清空靠右并入同一行）、课程池卡片去掉重复的 ✕（关闭统一走 Tab） |

| 阶段 | 内容 | 产出 | 验收 | 预计 |
|---|---|---|---|---|
| 0 | 基线留证：三个窗口宽度截图 + 记录当前 9 项清单结果 | `docs/plans/assets/gui-before-*.png` | 截图可复现 | 0.5 h |
| 1 | Spike：验证 `style { dangerous_inner_html }` + `include_str!` 在 `cargo build` 下生效（10 行 CSS 变色试验） | 一段可删的实验代码 | 窗口底色变化即通过 | 0.5 h |
| 2 | 方案 A：token + CSS + 逐屏替换 | `assets/app.css` + 8 文件 class 化 | §5 清单全过 + 机器验证 | 6–8 h |
| 3 | 方案 B-2：外壳（标题栏 28px / 视图 Tab 行 / 状态栏 30px）+ File 页（主题·设置·关于）+ 各视图空状态 | `layout.rs` + `app.rs` 重排 + `backstage.rs` | 清单全过 + 三宽度截图 | 13–18 h |
| 4 | （可选）方案 C 局部 | 拷入 1–2 个 primitives | 无障碍抽查（Tab/朗读） | 4–6 h |

每阶段一个 commit，消息带 `gui(style):` / `gui(layout):` 前缀，便于单独回滚。

---

## 7. 风险与未验证项（照实写）

- **`style` 注入路径已核实（源码级）**：`dioxus-html 0.7.9` 的 `elements.rs:679` 有 `style None { ... }` 元素，`attribute_groups.rs:363` 有 `dangerous_inner_html`，两者都在 ⇒ `style { dangerous_inner_html: include_str!("../assets/app.css") }` 语法成立。剩下的只是运行时冒烟（WKWebView 里 `<style>` 节点是否即时生效），阶段 1 的 spike 从"可行性验证"降级为"10 分钟冒烟"。若万一不通，退路是继续用 `theme.rs` 常量但把 134 处收敛成 12 个 `Style` 结构体（收益打折，风险为零）。
- **`asset!` 不能用**：本项目无 `Dioxus.toml`、构建走 `cargo build`，而 `asset!` 的哈希重写由 `dx` 完成（官方 issue #2526）。所以方案 A 刻意绕开它。
- **dioxus 0.7.9 的 CSS 兼容性**：desktop 走系统 WebView，`-webkit-background-clip: text` 这类写法 macOS 上没问题，Windows 上要复核（当前代码已在用，属既存风险）。
- **工时是估算**：按 134 处 style 逐条替换 + 逐屏核对估；若中途发现某屏结构本身要改（大概率是课程池），B 阶段会多 2–3 h。
- **测试覆盖不到 UI**：没有 GUI 自动化测试，所有视觉验收靠截图与手工清单 ⇒ 阶段 0 的基线截图是关键证据。

---

## 附：已按你的两个回复定稿

1. **路径**：A（样式层化）→ B-2（Office 式外壳，参考 wordcraft）→（可选）C。C 暂不做。
2. **导航形态**：**顶部视图 Tab 行 + File 页**（B-2），不做左侧竖栏 —— 理由：视图只有 3 个（下载/课程池/历史），顶部 Tab 更省横向空间，且与 wordcraft 的"File + 视图 Tab"外壳一致；窄窗口下 Tab 行可折叠为图标。
3. 主题切换、输出目录、并发数、Cookie、ms_token 全部搬进「File → Options」页；主页不再有主题圆点。
