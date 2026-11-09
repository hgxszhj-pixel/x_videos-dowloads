//! 主应用组件（Dioxus RSX 视图）

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use dioxus::prelude::*;
use notify::{RecursiveMode, Watcher};
use std::sync::mpsc::RecvTimeoutError;
use std::time::Duration;

use crate::config::AppConfig;

use super::actions::{
    sync_course_action_to_state, sync_fetch_action_to_state, use_fetch_action,
    use_fetch_course_action,
};
use super::app_batch_progress::BatchProgressPanel;
use super::app_batch_video::BatchVideoPanel;
use super::app_course_pool::CoursePoolPanel;
use super::app_video_card::VideoInfoCard;
use super::components::{
    CardShadow, DestructivePillButton, ErrorPanel, ThemeSwatch, UrlInput, WhiteCard,
};
use super::handlers::{batch_download_impl, open_tuling_login, start_download_impl};
use super::poller::{use_progress_poller, PollMsg};
use super::store::{
    add_completed_download, get_history_items, persist_theme, reload_config, send_notification,
};
use super::theme::AppTheme;
use super::types::{
    AppState, BatchItemState, BatchState, CourseCollectionState, CourseItemDisplay, ErrorDisplay,
    HistoryItem, VideoInfoDisplay,
};

/// 顶层视图（B-2 外壳）
#[derive(Clone, Copy, PartialEq)]
enum View {
    Download,
    CoursePool,
    History,
    File,
}

/// 「打开登录窗口」按钮。
///
/// 抽成组件是因为它有两个入口：下载页按钮行（主流程旁）和 File 页「账号」卡
/// （低频动作的常驻入口）。互斥状态（登录中 / 分析中禁用）由调用方算好 `busy` 传入，
/// 组件自己不读 course_action。
#[component]
fn OpenLoginButton(state: Store<AppState>, class: String, busy: bool) -> Element {
    let mut state = state;
    rsx! {
        button {
            onclick: move |_| {
                if state.read().is_logging_in {
                    return;
                }
                let target_url = state.read().url.clone();
                state.write().is_logging_in = true;
                state.write().status_message =
                    "正在打开 ego-lite(请在弹出窗口扫码,180s 自动关闭)...".to_string();
                spawn(async move {
                    let result = open_tuling_login(&target_url).await;
                    state.write().is_logging_in = false;
                    match result {
                        Ok(_) => {
                            state.write().status_message =
                                "登录窗口已关闭，请重新分析课程".to_string();
                        }
                        Err(e) => {
                            state.write().error_display = Some(ErrorDisplay::new(
                                "login",
                                format!("打开 ego-lite 失败：{e}"),
                                "请检查系统是否已安装 ego-lite (https://github.com/citrolabs/ego-lite) 或清理残留进程。",
                            ));
                        }
                    }
                });
            },
            disabled: busy.then_some("disabled"),
            class: "{class}",
            if state.read().is_logging_in {
                "⏳ 登录窗口中..."
            } else {
                "🔑 打开登录窗口"
            }
        }
    }
}

/// 主题外壳：把四条 CSS 变量（--bg / --card-bg / --gradient / --accent）挂在外层 div 上。
///
/// 为什么要拆成四个组件、而不是一个 `div { style: "{theme.css_vars()}" }`：
/// 实测 Dioxus 0.7.9 桌面端**同一节点上的 style 属性在值变化后不会被 patch**
/// （首帧写进去的值一直留着，连 `background-color: #00ff00` 这种普通属性都不生效，
/// 而同一个节点里的文本节点是正常更新的）。所以「换主题」不能靠改属性，只能靠
/// **换节点**：四个组件类型不同 ⇒ 组件边界变化 ⇒ 旧子树卸载、新子树挂载。
macro_rules! themed_frame {
    ($name:ident, $theme:ident) => {
        #[component]
        fn $name(children: Element) -> Element {
            let vars = AppTheme::$theme.css_vars();
            rsx! {
                div { class: "app", style: "{vars}", {children} }
            }
        }
    };
}
themed_frame!(PurpleFrame, Purple);
themed_frame!(OceanFrame, Ocean);
themed_frame!(SunsetFrame, Sunset);
themed_frame!(ForestFrame, Forest);

#[component]
fn ThemedFrame(theme: AppTheme, children: Element) -> Element {
    if theme == AppTheme::Purple {
        rsx! { PurpleFrame { {children} } }
    } else if theme == AppTheme::Ocean {
        rsx! { OceanFrame { {children} } }
    } else if theme == AppTheme::Sunset {
        rsx! { SunsetFrame { {children} } }
    } else {
        rsx! { ForestFrame { {children} } }
    }
}

/// 顶部导航的一个 Tab。/// 顶部导航的一个 Tab。
///
/// 选中态用 if/else 出两棵不同的树（而不是动态换 class）：本仓实测根节点属性在
/// 换值时不一定被 patch，换成不同分支强制替换 DOM，选中态一定跟手。
#[component]
fn ActiveTab(label: String, onclick: EventHandler<MouseEvent>) -> Element {
    rsx! {
        button { class: "tab tab--active", onclick: move |e| onclick.call(e), "{label}" }
    }
}

#[component]
fn IdleTab(label: String, onclick: EventHandler<MouseEvent>) -> Element {
    rsx! {
        button { class: "tab", onclick: move |e| onclick.call(e), "{label}" }
    }
}

#[component]
fn Tab(label: String, active: bool, onclick: EventHandler<MouseEvent>) -> Element {
    // 选中态同样不能靠改 class（同节点属性不 patch），换成不同组件 ⇒ 节点重建
    if active {
        rsx! { ActiveTab { label, onclick } }
    } else {
        rsx! { IdleTab { label, onclick } }
    }
}

/// 主应用组件
#[component]
pub(super) fn AppComponent() -> Element {
    let mut state = use_store(AppState::default);
    let video_info = use_signal(VideoInfoDisplay::default);

    // 进度信号(P0-2):独立 Signal 而非 store 字段,单字段写只触发依赖该 Signal 的
    // 进度条区域重渲染,不再因 progress/speed/size 变更而刷新整个 251 行 rsx。
    let mut progress_signal = use_signal(|| 0.0_f32);
    let mut speed_signal: Signal<String> = use_signal(String::new);
    let mut size_signal: Signal<String> = use_signal(String::new);
    // 剩余时间(由 poller.rs 根据 total_bytes/speed/progress 算好再写入,
    // 避免 UI 里反向解析字符串或重复读原子)
    let mut eta_signal: Signal<String> = use_signal(String::new);

    // 主题 Signal — components.rs 中 ThemeSwatch / ErrorPanel / 另一组件
    // 通过 use_context::<Signal<AppTheme>>() 读当前主题,避免订阅整个 AppState Store。
    // 这里必须提供(Signal<AppTheme> 是 Copy,不会 move 原 binding)。
    let mut theme_signal: Signal<AppTheme> = use_signal(|| state.read().theme.clone());
    use_context_provider(|| theme_signal);

    // 验收钩子：XVD_GUI_VIEW=settings|history|course 启动即打开对应面板。
    // 纯 UI 侧开关，用来在「不能点鼠标」的环境里截图核对面板样式；不设该变量时行为不变。
    // course 会塞 3 条演示课节（pending/downloading/completed），只为把列表渲染出来。
    use_hook(move || {
        let mut st = state;
        match std::env::var("XVD_GUI_VIEW").unwrap_or_default().as_str() {
            "settings" => st.write().show_settings = true,
            "history" => st.write().show_history = true,
            "video" => {
                let mut vi = video_info;
                vi.set(VideoInfoDisplay {
                    url: "https://example.com/demo".to_string(),
                    title: "演示视频 · 逆向工具链总览（第 3 讲）".to_string(),
                    uploader: "谦让和平".to_string(),
                    duration: "12:34".to_string(),
                    selected: true,
                    ..Default::default()
                });
                st.write().has_video_info = true;
            }
            "batch" => {
                let mk = |t: &str, u: &str| VideoInfoDisplay {
                    title: t.to_string(),
                    uploader: u.to_string(),
                    duration: "08:20".to_string(),
                    selected: true,
                    ..Default::default()
                };
                {
                    let mut cc = st.write();
                    cc.batch_video_state.items = vec![
                        mk("演示批量 · 第一讲 环境搭建", "谦让和平"),
                        mk("演示批量 · 第二讲 抓包与协议", "谦让和平"),
                    ];
                    cc.batch_video_state.visible = true;
                    cc.batch_state.items = vec![
                        BatchItemState {
                            status: "downloading".to_string(),
                            progress: 0.37,
                            speed: "5.10 MiB/s".to_string(),
                            visible: true,
                            speed_arc: None,
                            cancel_flag: None,
                        },
                        BatchItemState {
                            status: "pending".to_string(),
                            progress: 0.0,
                            speed: String::new(),
                            visible: true,
                            speed_arc: None,
                            cancel_flag: None,
                        },
                    ];
                    cc.batch_state.visible = true;
                    cc.batch_state.progress = 0.18;
                    cc.batch_state.status = "演示：2 个视频，1 个下载中".to_string();
                    cc.batch_state.aggregate_speed = "5.10 MiB/s".to_string();
                }
            }
            "course" => {
                let demo = |index: u32, title: &str, status: &str| {
                    let mut it = CourseItemDisplay {
                        index,
                        title: title.to_string(),
                        selected: index != 3,
                        status: status.to_string(),
                        ..Default::default()
                    };
                    if status == "downloading" {
                        it.progress = 0.42;
                        it.speed = "6.42 MiB/s".to_string();
                        it.total_bytes = 574_029_612;
                        it.downloaded_bytes = 241_092_437;
                    }
                    it
                };
                let mut cc = st.write();
                cc.course_collection_state.items = vec![
                    demo(1, "第 1 讲 · 课程导论与学习路径", "pending"),
                    demo(2, "第 2 讲 · 环境搭建与第一个工程", "downloading"),
                    demo(3, "第 3 讲 · 逆向工具链总览", "completed"),
                ];
                cc.course_collection_state.status = "已解析 3 个课节（演示数据）".to_string();
                cc.course_collection_state.visible = true;
            }
            _ => {}
        }
    });

    // 进度轮询 coroutine — 替代手写 spawn(async move { loop { ... } }) 轮询循环
    // P0-2: progress_signal/speed_signal/size_signal 经 PollMsg::Single 由下载按钮传,
    // use_progress_poller 不再需要这 3 个参数
    let poller = use_progress_poller(state);

    // config watcher shutdown flag — use_drop 必须在 render 期注册(Dioxus 0.7 hook placement),
    // 在 use_effect 内调用会违反 Rules of Hooks 并导致 cleanup 不可靠。
    // 实际 Arc 在下方 use_effect 里创建,通过此 signal 桥传给 use_drop。
    let mut watcher_shutdown: Signal<Option<Arc<AtomicBool>>> = use_signal(|| None);
    use_drop(move || {
        if let Some(flag) = watcher_shutdown.cloned() {
            flag.store(true, Ordering::Relaxed);
        }
    });

    // fetch action — 替代手写 submit_urls 闭包（latest-wins 自动 cancel）
    let mut fetch_action = use_fetch_action();
    sync_fetch_action_to_state(state, video_info, fetch_action);

    // 课程池 action — 与 fetch 互斥：URL 提交时先尝试 course，失败回退到单视频
    let mut course_action = use_fetch_course_action();
    sync_course_action_to_state(state, fetch_action, course_action);

    // 课程池进度轮询由 app_course_pool.rs:142 的 polling task 负责(2026-08-09 修复,
    // 带聚合 + 终态退出 + mount-once guard)。这里故意不重复 spawn,避免双 polling
    // 各跑一遍相同 slot 原子读 + store 写,造成 33 项 × 2 = 66 次冗余 op/500ms。

    // 拖放 URL bridge — 解锁 HANDOFF §明日继续 #5（macOS WKWebView 监听外部 drop）
    use_effect(move || {
        crate::gui_dioxus::bridge::install_drag_drop_bridge(state);
    });

    // 启动配置文件监控
    // 加载历史记录到 UI state
    use_effect(move || {
        let mut history_items = get_history_items();
        // 验收钩子：本地历史被清空过（2026-11-09），截图时用演示条目把「最近下载」
        // 这块渲染出来；只在显式设了 XVD_GUI_VIEW 时生效，正常启动行为不变。
        if history_items.is_empty() && std::env::var("XVD_GUI_VIEW").is_ok() {
            history_items = vec![
                HistoryItem {
                    title: "演示 · 迈向工具箱总览（第 3 讲）".to_string(),
                    uploader: "课程录像".to_string(),
                    duration: "12:34".to_string(),
                    completed_at: format!("{} 10:12", chrono::Local::now().format("%Y-%m-%d")),
                    url: "https://www.bilibili.com/video/BV1demoA".to_string(),
                    file_path: Some("/Users/hgxszhj/Movies/demo-a.mp4".to_string()),
                },
                HistoryItem {
                    // 同一个视频下过两次 —— 用来演示列表里的 ×2 折叠
                    title: "演示 · 迈向工具箱总览（第 3 讲）".to_string(),
                    uploader: "课程录像".to_string(),
                    duration: "12:34".to_string(),
                    completed_at: format!(
                        "{} 08:05",
                        (chrono::Local::now() - chrono::Duration::days(1)).format("%Y-%m-%d")
                    ),
                    url: "https://www.bilibili.com/video/BV1demoA".to_string(),
                    file_path: Some("/Users/hgxszhj/Movies/demo-a.mp4".to_string()),
                },
                HistoryItem {
                    title: "演示 · 环境搭建与第一个工程（第 2 讲）".to_string(),
                    uploader: "课程录像".to_string(),
                    duration: "18:07".to_string(),
                    completed_at: format!(
                        "{} 09:40",
                        (chrono::Local::now() - chrono::Duration::days(1)).format("%Y-%m-%d")
                    ),
                    url: "https://www.douyin.com/video/7400000000000000001".to_string(),
                    file_path: Some("/Users/hgxszhj/Movies/demo-b.mp4".to_string()),
                },
                HistoryItem {
                    title: "演示 · 课程导论与学习路径（第 1 讲）".to_string(),
                    uploader: "课程录像".to_string(),
                    duration: "09:51".to_string(),
                    completed_at: format!(
                        "{} 21:33",
                        (chrono::Local::now() - chrono::Duration::days(3)).format("%Y-%m-%d")
                    ),
                    url: "https://x.com/demo/status/1234567890".to_string(),
                    file_path: None,
                },
            ];
        }
        state.write().history = history_items;
    });

    use_effect(move || {
        let config_path = AppConfig::config_path();
        if let Some(path) = config_path {
            if let Some(parent) = path.parent() {
                let parent = parent.to_path_buf();
                // shutdown flag 通过 component-scoped signal 注册,use_drop 在 AppComponent 卸载时设 true
                let shutdown = Arc::new(AtomicBool::new(false));
                watcher_shutdown.set(Some(shutdown.clone()));
                let shutdown_thread = shutdown;

                std::thread::spawn(move || {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let mut watcher = match notify::recommended_watcher(
                        move |res: Result<notify::Event, notify::Error>| {
                            // 之前 .ok() 静默吞掉 watcher 回调错误,改成显式 warn
                            if let Err(e) = res {
                                tracing::warn!("config watcher 回调错误: {}", e);
                                return;
                            }
                            let _ = tx.send(());
                        },
                    ) {
                        Ok(w) => Some(w),
                        Err(e) => {
                            tracing::warn!(
                                "无法创建 config watcher: {} (config 热重载将不可用)",
                                e
                            );
                            None
                        }
                    };

                    if let Some(ref mut w) = watcher {
                        if let Err(e) = w.watch(&parent, RecursiveMode::NonRecursive) {
                            tracing::warn!("config watcher watch({:?}) 失败: {}", parent, e);
                        }
                    }

                    // 500ms 超时循环 + shutdown 检查，避免 for _ in rx 永久阻塞
                    while !shutdown_thread.load(Ordering::Relaxed) {
                        match rx.recv_timeout(Duration::from_millis(500)) {
                            Ok(()) => reload_config(),
                            Err(RecvTimeoutError::Timeout) => continue,
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    }
                });
            }
        }
    });

    // 启动时从 AppConfig 加载主题
    use_effect(move || {
        if let Ok(cfg) = AppConfig::load() {
            let theme = match cfg.theme.as_str() {
                "Ocean" => AppTheme::Ocean,
                "Sunset" => AppTheme::Sunset,
                "Forest" => AppTheme::Forest,
                _ => AppTheme::Purple,
            };
            // 同步到 context signal：ThemeSwatch 靠它判断「当前选中」。
            // 只写 state 不写 signal 时，signal 停在上电默认值（Purple），
            // 选中环就会画到紫色那颗上（2026-11-09 修）。
            theme_signal.set(theme.clone());
            state.write().theme = theme;
        }
    });

    // 触发 fetch action 的薄包装：清除旧 UI 状态 + 启动 action
    // use_action 自动 cancel 上一 in-flight（latest-wins）
    let mut trigger_fetch = move || {
        // 启动时清掉旧 UI 状态
        state.write().is_fetching = true;
        state.write().status_message = "Fetching...".to_string();
        state.write().error_display = None;
        state.write().has_video_info = false;
        fetch_action.call(state.read().url.clone());
    };

    // 触发课程池分析：成功后渲染下载池；失败回退到单视频
    let mut trigger_course = move || {
        if course_action.pending() {
            // 已有一次分析在跑（最新一次获胜，旧任务会被 cancel）
            // 二次点击不重复触发，避免并发 Chromium 锁 profile 失败
            return;
        }
        let url = state.read().url.clone();
        if url.is_empty() {
            return;
        }
        // profile 被其他 Chrome 实例占用时直接提示，避免启动崩溃
        let profile = crate::drission_client::default_profile_dir();
        if crate::drission_client::is_profile_dir_in_use(&profile) {
            state.write().error_display = Some(ErrorDisplay::new(
                "login",
                "浏览器 profile 被占用",
                "请先关闭本应用专用 headed 登录窗口，或结束残留的 Chrome 进程后重试。",
            ));
            return;
        }
        state.write().is_fetching = true;
        state.write().status_message = "分析课程中...".to_string();
        state.write().error_display = None;
        state.write().course_collection_state = CourseCollectionState::default();
        course_action.call(url);
    };

    // ── 顶层视图（B-2 外壳：顶部 Tab + File 页 + 底部状态栏）──
    let view = use_signal(|| View::Download);
    // 切视图时同步旧的两个 flag：仓库里还有代码直接读写 show_history / show_settings，
    // 保留它们是不想动到核心逻辑，只做双向映射。
    let go = move |v: View| {
        let mut view = view;
        let mut st = state;
        view.set(v);
        st.write().show_history = v == View::History;
        st.write().show_settings = v == View::File;
    };
    // 反向同步：别处把 show_* 改了（清空历史 / 保存设置 / 验收钩子），或者课程分析出结果了
    use_effect(move || {
        let mut view = view;
        let (hist, settings, has_course) = {
            let r = state.read();
            (
                r.show_history,
                r.show_settings,
                r.course_collection_state.visible,
            )
        };
        let cur = *view.read();
        let want = if hist {
            Some(View::History)
        } else if settings {
            Some(View::File)
        } else if has_course && cur == View::Download {
            Some(View::CoursePool)
        } else if cur == View::History || cur == View::File {
            Some(View::Download)
        } else {
            None
        };
        if let Some(w) = want {
            if w != cur {
                // 进 File 页先把配置读进 state（原来是齿轮按钮点击时做的）。
                // 不读的话输入框是空的，用户一点「保存」就把配置清空了。
                if w == View::File {
                    if let Ok(cfg) = AppConfig::load() {
                        let mut s = state.write();
                        s.settings_output_dir = cfg.output_dir.to_string_lossy().to_string();
                        s.settings_ms_token = cfg.douyin_ms_token.clone().unwrap_or_default();
                        s.settings_cookie_file = cfg
                            .cookie_file
                            .as_ref()
                            .map(|p| p.to_string_lossy().to_string())
                            .unwrap_or_default();
                        s.settings_concurrent = cfg.concurrent_downloads as u32;
                    }
                }
                view.set(w);
            }
        }
    });

    // 关于页要展示的配置路径（拿不到就显示 —）
    let cfg_path = AppConfig::config_path()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "—".to_string());

    rsx! {
        // 样式层：CSS 经 include_str! 编进二进制（静态注入，实测最稳）。
        // 不走 asset!() —— 那条路要 dx CLI 做哈希重写，本项目构建是 cargo build。
        style { dangerous_inner_html: include_str!("../../assets/app.css") }
        // 主题变量由 ThemedFrame 挂在外层 div 上（四个分支各一份常量表，
        // 换主题时节点被替换而不是改属性 —— 详见该组件注释）
        ThemedFrame { theme: state.read().theme.clone(),
            // ── 顶部栏：品牌 + 视图 Tab + File ──────────────────────────────
            div {
                class: "appbar",
                div { class: "appbar-brand", "🎬 X Video Downloader" }
                div {
                    class: "appbar-tabs",
                    Tab { label: "📥 下载", active: view() == View::Download, onclick: move |_| go(View::Download) }
                    Tab { label: "📚 课程池", active: view() == View::CoursePool, onclick: move |_| go(View::CoursePool) }
                    Tab { label: "📜 历史", active: view() == View::History, onclick: move |_| go(View::History) }
                }
                div {
                    class: "appbar-right",
                    Tab { label: "⚙️ File", active: view() == View::File, onclick: move |_| go(View::File) }
                }
            }

            // 工作区：不同视图各自独立滚动，不再互相顶开
            div {
                class: "workspace",
                if view() == View::Download {

            // URL 输入区
            div {
                class: "url-card",
                div {
                    class: "url-box",
                    UrlInput {
                        placeholder: "Paste video URL here... (支持批量，多个用空格或逗号分隔)".to_string(),
                        value: state.read().url.clone(),
                        on_input: move |e: dioxus::events::FormEvent| { state.write().url = e.value().to_string(); },
                        on_submit: move |_: dioxus::events::KeyboardEvent| { trigger_fetch(); },
                        font_size: "15px".to_string(),
                    }
                }
                div {
                    class: "url-hint",
                    "💡 支持 X.com, Twitter, TikTok, 抖音, Bilibili 等平台"
                }
                div {
                    class: "actions",
                    button {
                        onclick: move |_| trigger_fetch(),
                        class: "abtn abtn--fetch",
                        if state.read().is_fetching { "加载中..." } else { "📥 获取信息" }
                    }
                    button {
                        onclick: move |_| trigger_course(),
                        disabled: (course_action.pending() || state.read().is_logging_in).then_some("disabled"),
                        class: "abtn abtn--course",
                        if course_action.pending() { "⏳ 分析中..." } else { "📚 分析课程" }
                    }
                    // 智能下载:单 URL → start_download_impl,多 URL → batch_download_impl 自动分流
                    // 与课程池"开始下载选中"互补 — 不同数据源(URL 输入 vs 已分析课节)
                    button {
                        onclick: move |_| {
                            let url_list: Vec<String> = state.read().url.split([' ', ','])
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect();

                            if url_list.is_empty() {
                                state.write().error_display = Some(ErrorDisplay::new("parse", "请输入有效的 URL", "请输入视频链接后重试"));
                                return;
                            }

                            if url_list.len() == 1 {
                                let url = url_list[0].clone();
                                let title = video_info.read().title.clone();
                                state.write().is_downloading = true;
                                state.write().status_message = "Downloading...".to_string();
                                progress_signal.set(0.0);
                                speed_signal.set(String::new());
                                size_signal.set(String::new());
                                eta_signal.set(String::new());

                                let progress_arc = Arc::new(AtomicU32::new(0));
                                let speed_arc = Arc::new(AtomicU64::new(0));
                                let total_bytes_arc = Arc::new(AtomicU64::new(0));
                                let cancel_flag = Arc::new(AtomicBool::new(false));
                                state.write().cancel_flag = Some(cancel_flag.clone());
                                let progress_arc_clone = progress_arc.clone();
                                let speed_arc_clone = speed_arc.clone();
                                let total_bytes_arc_clone = total_bytes_arc.clone();
                                let cancel_flag_clone = cancel_flag.clone();

                                let format_id = state.read().selected_format_id.clone();
                                let mut state = state;
                                let mut progress_signal_for_task = progress_signal;
                                spawn(async move {
                                    match start_download_impl(&url, None, &title, Some(progress_arc_clone), Some(speed_arc_clone), Some(total_bytes_arc_clone), Some(cancel_flag_clone), format_id, crate::types::DownloadStrategy::Native).await {
                                        Ok(_) => {
                                            state.write().is_downloading = false;
                                            state.write().cancel_flag = None;
                                            state.write().status_message = "🔄 合并中...".to_string();
                                            tokio::time::sleep(tokio::time::Duration::from_millis(1500)).await;
                                            state.write().status_message = "Download completed".to_string();
                                            progress_signal_for_task.set(1.0);
                                            add_completed_download(title.clone(), url.clone(), None);
                                            send_notification("Download Complete", &format!("{} has been downloaded successfully", title));
                                        }
                                        Err(e) => {
                                            state.write().is_downloading = false;
                                            state.write().cancel_flag = None;
                                            state.write().error_display = Some(e);
                                            state.write().status_message = "Download failed".to_string();
                                            send_notification("Download Failed", &title.to_string());
                                        }
                                    }
                                });

                                poller.send(PollMsg::Single {
                                    progress_arc: progress_arc.clone(),
                                    speed_arc: speed_arc.clone(),
                                    total_bytes_arc: total_bytes_arc.clone(),
                                    progress_signal,
                                    speed_signal,
                                    size_signal,
                                    eta_signal,
                                });
                            } else {
                                let progress_arcs: Vec<Option<Arc<AtomicU32>>> = url_list.iter().map(|_| Some(Arc::new(AtomicU32::new(0)))).collect();
                                let speed_arcs: Vec<Option<Arc<AtomicU64>>> = url_list.iter().map(|_| Some(Arc::new(AtomicU64::new(0)))).collect();
                                let cancel_flags: Vec<Option<Arc<AtomicBool>>> = url_list.iter().map(|_| Some(Arc::new(AtomicBool::new(false)))).collect();

                                let batch_items: Vec<BatchItemState> = url_list.iter().enumerate().map(|(idx, _url)| {
                                    BatchItemState {
                                        status: "pending".to_string(),
                                        progress: 0.0,
                                        speed: String::new(),
                                        visible: true,
                                        speed_arc: speed_arcs[idx].clone(),
                                        cancel_flag: cancel_flags[idx].clone(),
                                    }
                                }).collect();

                                state.write().batch_state = BatchState {
                                    visible: true,
                                    progress: 0.0,
                                    status: format!("准备下载 {} 个视频", url_list.len()),
                                    items: batch_items,
                                    aggregate_speed: String::new(),
                                };
                                state.write().is_downloading = true;

                                let progress_arcs_for_poll: Vec<Arc<AtomicU32>> = progress_arcs.iter().filter_map(|a| a.clone()).collect();
                                let total_count = url_list.len();

                                poller.send(PollMsg::Batch {
                                    progress_arcs: progress_arcs_for_poll,
                                    total_count,
                                });

                                let mut state = state;
                                spawn(async move {
                                    let results = batch_download_impl(
                                        url_list,
                                        progress_arcs,
                                        speed_arcs,
                                        cancel_flags,
                                    )
                                    .await;
                                    {
                                        let mut s = state.write();
                                        for (idx, _url, _success, status, progress) in results {
                                            if let Some(item) = s.batch_state.items.get_mut(idx) {
                                                item.status = status;
                                                item.progress = progress;
                                            }
                                        }
                                        s.batch_state.visible = false;
                                        s.is_downloading = false;
                                    }
                                });
                            }
                        },
                        class: "abtn abtn--download",
                        "⬇️ 下载"
                    }
                    OpenLoginButton {
                        state,
                        class: "abtn abtn--login".to_string(),
                        busy: state.read().is_logging_in || course_action.pending(),
                    }
                    button {
                        onclick: move |_| {
                            // 单事务写:5 个字段一次性提交,避免多次 state.write() micro-tx
                            // 让 ErrorPanel / Status 等 reactive 订阅者漏掉某次更新
                            let mut s = state.write();
                            s.url = String::new();
                            s.error_display = None;
                            s.status_message = "Enter video URL".to_string();
                            s.has_video_info = false;
                            s.course_collection_state = CourseCollectionState::default();
                        },
                        class: "btn-clear",
                        "🗑️ 清空"
                    }
                }
            }

            // 错误提示 - 结构化（ErrorDisplay 类型驱动，抽到 ErrorPanel 组件）
            ErrorPanel { state }

            // 视频信息 - 拆到 app_video_card.rs (Step 3)
            if state.read().has_video_info {
                VideoInfoCard { state, video_info }
            }

            // 批量视频信息显示 - 拆到 app_batch_video.rs (Step 4)
            if state.read().batch_video_state.visible {
                BatchVideoPanel { state, poller }
            }

            // 智能下载按钮已挪到 URL 操作行(与 获取信息/分析课程/打开登录窗口 同行),
            // 不再单独占一行 — 课程模式下避免巨型绿色条占位。

            // 进度显示 — P0-2: 进度条读 Signal 而非 store 字段,
            // 重渲染范围从整个 AppComponent 缩到仅本区域
            // A+C 互斥:course pool 显示时单下载进度让位(避免双进度条视觉冲突)
            if state.read().is_downloading
                && !state.read().batch_state.visible
                && !state.read().course_collection_state.visible
            {
                WhiteCard {
                    shadow: CardShadow::Elevated,
                    div {
                        class: "dl-header",
                        div {
                            class: "dl-title",
                            "📥 下载中... {(progress_signal.cloned() * 100.0).round() as i32}%"
                        }
                        div {
                            class: "dl-meta",
                            span { "⚡ {speed_signal.cloned()}" }
                            if !eta_signal.cloned().is_empty() {
                                span {
                                    class: "dl-eta",
                                    "⏱️ ETA {eta_signal.cloned()}"
                                }
                            }
                        }
                    }
                    div {
                        class: "dl-track",
                        div {
                            class: "dl-fill",
                            style: "width: {progress_signal.cloned() * 100.0}%;",
                        }
                    }
                    if !size_signal.cloned().is_empty() {
                        div {
                            class: "dl-size",
                            "📦 大小: {size_signal.cloned()}"
                        }
                    }
                    // 取消按钮（仅在 cancel_flag 存在时显示）
                    if state.read().cancel_flag.is_some() {
                        div {
                            class: "dl-cancel-row",
                            DestructivePillButton {
                                onclick: move |_| {
                                    if let Some(flag) = state.read().cancel_flag.clone() {
                                        flag.store(true, Ordering::Relaxed);
                                    }
                                },
                                "🛑 取消下载"
                            }
                        }
                    }
                }
            }

            // 批量下载进度显示 - 拆到 app_batch_progress.rs (Step 5)
            if state.read().batch_state.visible {
                BatchProgressPanel { state }
            }

            // 最近下载：主页默认状态下下方那一大片空白，用最近 3 条填上（只读，
            // 点「重新解析」把 URL 填回顶部输入框，不自动开始下载）
            if !state.read().history.is_empty() {
                WhiteCard {
                    shadow: CardShadow::Soft,
                    div {
                        class: "recent-head",
                        div { class: "recent-title", "🕘 最近下载" }
                        button {
                            class: "recent-more",
                            onclick: move |_| go(View::History),
                            "查看全部 →"
                        }
                    }
                    for (item, _) in super::app_history::dedupe_by_url(
                        state.read().history.to_vec(),
                    )
                    .into_iter()
                    .take(3)
                    {
                        div {
                            class: "recent-row",
                            div {
                                class: "recent-main",
                                div { class: "recent-name", "{item.title}" }
                                div { class: "recent-meta", "{item.uploader} · {item.completed_at}" }
                            }
                            button {
                                class: "recent-again",
                                onclick: move |_| {
                                    let mut s = state.write();
                                    s.url = item.url.clone();
                                    s.status_message = "已填入地址，按「获取信息」或「下载」".to_string();
                                    s.error_display = None;
                                    s.has_video_info = false;
                                },
                                "重新解析"
                            }
                        }
                    }
                }
            }

                }   // end View::Download

                if view() == View::CoursePool {
                    if state.read().course_collection_state.visible {
                        CoursePoolPanel { state, progress_signal }
                    } else {
                        WhiteCard {
                            shadow: CardShadow::Elevated,
                            div { class: "empty",
                                div { class: "empty-icon", "📚" }
                                div { class: "empty-title", "还没有课程" }
                                div { class: "empty-text", "回到「下载」页，粘贴课程链接后点「分析课程」" }
                            }
                        }
                    }
                }

                if view() == View::History {
                    super::app_history::HistoryPanel { state }
                }

                if view() == View::File {
                    WhiteCard {
                        shadow: CardShadow::Elevated,
                        div { class: "set-label", "🎨 主题" }
                                            div {
                                class: "swatches",
                                ThemeSwatch {
                                    theme: AppTheme::Purple,
                                    title: Some("紫色主题".to_string()),
                                    onclick: move |_| {
                                        state.write().theme = AppTheme::Purple;
                                        theme_signal.set(AppTheme::Purple);
                                        persist_theme("Purple");
                                    },
                                }
                                ThemeSwatch {
                                    theme: AppTheme::Ocean,
                                    title: Some("海洋主题".to_string()),
                                    onclick: move |_| {
                                        state.write().theme = AppTheme::Ocean;
                                        theme_signal.set(AppTheme::Ocean);
                                        persist_theme("Ocean");
                                    },
                                }
                                ThemeSwatch {
                                    theme: AppTheme::Sunset,
                                    title: Some("日落主题".to_string()),
                                    onclick: move |_| {
                                        state.write().theme = AppTheme::Sunset;
                                        theme_signal.set(AppTheme::Sunset);
                                        persist_theme("Sunset");
                                    },
                                }
                                ThemeSwatch {
                                    theme: AppTheme::Forest,
                                    title: Some("森林主题".to_string()),
                                    onclick: move |_| {
                                        state.write().theme = AppTheme::Forest;
                                        theme_signal.set(AppTheme::Forest);
                                        persist_theme("Forest");
                                    },
                                }
                            }

                    }
                    WhiteCard {
                        shadow: CardShadow::Soft,
                        div { class: "set-label", "🔑 账号" }
                        div {
                            class: "set-hint",
                            "课程分析要走知学云账号。登录窗口打开后用手机扫码；登录态由 ego-lite 保存，正常情况下不用每次登录。"
                        }
                        div {
                            class: "set-actions",
                            OpenLoginButton {
                                state,
                                class: "btn-soft".to_string(),
                                busy: state.read().is_logging_in,
                            }
                        }
                    }
                    super::app_settings::SettingsPanel { state }
                    WhiteCard {
                        shadow: CardShadow::Soft,
                        div { class: "set-label", "ℹ️ 关于" }
                        div {
                            class: "about-row",
                            span { class: "about-key", "版本" }
                            span { class: "about-val", "v{env!(\"CARGO_PKG_VERSION\")}" }
                        }
                        div {
                            class: "about-row",
                            span { class: "about-key", "配置文件" }
                            span { class: "about-val", "{cfg_path}" }
                        }
                        div {
                            class: "about-row",
                            span { class: "about-key", "运行日志" }
                            span { class: "about-val", "/tmp/x-video-downloader.log" }
                        }
                    }
                }
            }

            // ── 底部状态栏 ──
            div {
                class: "statusbar",
                span { class: "statusbar-text", "{state.read().status_message}" }
                span {
                    class: "statusbar-right",
                    "{state.read().theme.css_name()} · v{env!(\"CARGO_PKG_VERSION\")}"
                }
            }
        }
    }
}
