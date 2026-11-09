//! 历史记录面板 (📜) — 提取自原 app.rs:1105-1174
//!
//! 显示下载历史,支持点击回填 URL + 清空全部。
//! 渲染条件由 AppComponent 控制 (state.read().show_history),
//! 本组件内部不重复 guard。

use dioxus::prelude::*;

use super::components::{CardShadow, Chip, DestructivePillButton, WhiteCard};
use super::store::clear_global_history;
use super::types::{AppState, HistoryItem};

/// 从 URL 反推平台（只用于分组展示）。
///
/// 不用 `HistoryEntry.platform`：GUI 的 `HistoryItem` 没有这个字段，而补字段要动
/// `store.rs`（核心目录）。URL host 判定足够稳，且历史记录本来就是按 URL 存的。
fn platform_of(url: &str) -> &'static str {
    let u = url.to_ascii_lowercase();
    if u.contains("bilibili.com") || u.contains("b23.tv") {
        "bilibili"
    } else if u.contains("douyin.com") || u.contains("iesdouyin") {
        "douyin"
    } else if u.contains("x.com") || u.contains("twitter.com") || u.contains("t.co") {
        "x"
    } else if u.contains("youtube.com") || u.contains("youtu.be") {
        "youtube"
    } else if u.contains("tuling") || u.contains("zhixueyun") {
        "tuling"
    } else {
        "other"
    }
}

fn platform_label(p: &str) -> &'static str {
    match p {
        "bilibili" => "📺 B站",
        "douyin" => "🎵 抖音",
        "x" => "🐦 X",
        "youtube" => "▶️ YouTube",
        "tuling" => "📚 知学云",
        _ => "🔗 其它",
    }
}

/// 只允许 http/https —— 历史文件是明文 JSON，被改过的话不能让 `open` 去执行
/// `file://` 或任意自定义 scheme。
fn is_http_url(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://")
}

/// 在 Finder 里定位文件的结果。
#[derive(Debug, PartialEq)]
enum Reveal {
    Opened,
    /// 路径为空或文件已不在（被移走/删除）—— 不要去开一个空窗口
    Missing,
    Failed,
}

/// 在 Finder 里定位到文件（`open -R`）。
fn reveal_in_finder(path: &str) -> Reveal {
    if path.is_empty() || !std::path::Path::new(path).exists() {
        return Reveal::Missing;
    }
    match std::process::Command::new("open")
        .arg("-R")
        .arg(path)
        .spawn()
    {
        Ok(_) => Reveal::Opened,
        Err(_) => Reveal::Failed,
    }
}

/// 用系统默认浏览器打开视频页面。
fn open_in_browser(url: &str) {
    if !is_http_url(url) {
        return;
    }
    let _ = std::process::Command::new("open").arg(url).spawn();
}

/// 复制到系统剪贴板（macOS `pbcopy`）。
fn copy_to_clipboard(text: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let Ok(mut child) = Command::new("pbcopy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(stdin) = child.stdin.as_mut() {
        if stdin.write_all(text.as_bytes()).is_err() {
            return false;
        }
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

/// 按 URL 折叠重复记录（同一个视频下过多次）。
///
/// 只在**显示层**折叠，不删历史数据 —— 每多下一次就多一条记录是事实，
/// 但列表里没必要占 N 行；保留最新一条并带上「下过几次」的计数。
/// 输入顺序即显示顺序（调用方已按时间倒序排好），先出现的算最新。
pub(super) fn dedupe_by_url(items: Vec<HistoryItem>) -> Vec<(HistoryItem, usize)> {
    let mut out: Vec<(HistoryItem, usize)> = Vec::new();
    for item in items {
        if let Some(slot) = out.iter_mut().find(|(kept, _)| kept.url == item.url) {
            slot.1 += 1;
        } else {
            out.push((item, 1));
        }
    }
    out
}

/// 把 `completed_at`（"YYYY-MM-DD HH:MM"）分到今天/昨天/本周/更早。
/// 解析失败一律归「更早」，不 panic。
fn date_bucket(completed_at: &str, today: chrono::NaiveDate) -> &'static str {
    let date_part = completed_at.get(..10).unwrap_or("");
    let Ok(d) = chrono::NaiveDate::parse_from_str(date_part, "%Y-%m-%d") else {
        return "更早";
    };
    let days = (today - d).num_days();
    if days <= 0 {
        "今天"
    } else if days == 1 {
        "昨天"
    } else if days <= 7 {
        "本周内"
    } else {
        "更早"
    }
}

/// 按日期桶分组，返回固定顺序（今天/昨天/本周内/更早）的 (桶名, 条目)。
fn grouped_by_date(
    items: &[(HistoryItem, usize)],
    today: chrono::NaiveDate,
) -> Vec<(&'static str, Vec<(HistoryItem, usize)>)> {
    ["今天", "昨天", "本周内", "更早"]
        .into_iter()
        .map(|b| {
            let v = items
                .iter()
                .filter(|(i, _)| date_bucket(&i.completed_at, today) == b)
                .cloned()
                .collect::<Vec<_>>();
            (b, v)
        })
        .collect()
}

/// 历史记录面板
#[component]
pub(super) fn HistoryPanel(state: Store<AppState>) -> Element {
    // 当前筛选（None = 全部）。只影响本面板，不写 store。
    let mut filter = use_signal(|| None::<&'static str>);

    // 先把快照取出来：rsx 里多次 read() 会重复订阅，也拿不到可迭代的临时值
    // 同一个视频下过多次 → 显示层折叠成一行 + 次数，不删数据
    let all: Vec<(HistoryItem, usize)> =
        dedupe_by_url(state.read().history.iter().rev().cloned().collect());

    let all_count = all.len();

    // 按固定顺序统计各平台条数（按折叠后的行数算，跟列表看到的对得上）
    let mut groups: Vec<(&'static str, usize)> = Vec::new();
    for p in ["bilibili", "douyin", "x", "youtube", "tuling", "other"] {
        let n = all.iter().filter(|(i, _)| platform_of(&i.url) == p).count();
        if n > 0 {
            groups.push((p, n));
        }
    }

    let sel = *filter.read();
    let shown: Vec<(HistoryItem, usize)> = all
        .into_iter()
        .filter(|(i, _)| sel.is_none_or(|p| platform_of(&i.url) == p))
        .collect();

    rsx! {
        WhiteCard {
            shadow: CardShadow::Soft,
            scrollable: true,
            div {
                class: "hist-header",
                div {
                    class: "hist-title-group",
                    div { class: "hist-icon", "📜" }
                    div {
                        class: "hist-title",
                        "下载历史"
                    }
                }
                div {
                    class: "hist-actions",
                    DestructivePillButton {
                        onclick: move |_| {
                            // 清空全局历史
                            clear_global_history();
                            // 清空 UI 状态中的历史
                            state.write().history.clear();
                            state.write().show_history = false;
                        },
                        "🗑️ 清空历史"
                    }
                }
            }
            if state.read().history.is_empty() {
                div {
                    class: "hist-empty",
                    div { class: "hist-empty-icon", "📭" }
                    div { class: "hist-empty-text", "暂无下载记录" }
                }
            } else {
                // 平台筛选：只列出历史里出现过的平台，避免一排空 chip
                div {
                    class: "hist-filters",
                    Chip {
                        label: format!("全部 {all_count}"),
                        active: sel.is_none(),
                        onclick: move |_| filter.set(None),
                    }
                    for (p, n) in groups.iter().copied() {
                        Chip {
                            key: "{p}",
                            label: format!("{} {}", platform_label(p), n),
                            active: sel == Some(p),
                            onclick: move |_| filter.set(Some(p)),
                        }
                    }
                }
                if shown.is_empty() {
                    div {
                        class: "hist-empty",
                        div { class: "hist-empty-icon", "🔍" }
                        div { class: "hist-empty-text", "该平台没有记录" }
                    }
                }
                div {
                    class: "hist-list",
                    for (bucket, items) in grouped_by_date(&shown, chrono::Local::now().date_naive())
                        .into_iter()
                        .filter(|(_, v)| !v.is_empty())
                    {
                        div { class: "hist-date", "{bucket}" }
                        // 每个闭包都要一份自己的 url（move 会吃掉 item），所以在循环头里拆好
                        for (item, dup, url_open, url_copy, path) in items.into_iter().map(|(i, n)| {
                            let u = i.url.clone();
                            let p = i.file_path.clone();
                            (i, n, u.clone(), u, p)
                        }) {
                        div {
                            onclick: move |_| {
                                // 点击历史记录 → 回填 URL
                                state.write().url = item.url.clone();
                                state.write().error_display = None;
                            },
                            class: "hist-item",
                            div {
                                class: "hist-badge",
                                div { class: "hist-badge-icon", "✅" }
                            }
                            div {
                                class: "hist-body",
                                div {
                                    class: "hist-name",
                                    "{item.title}"
                                    if dup > 1 {
                                        span { class: "hist-dup", "×{dup}" }
                                    }
                                }
                                div {
                                    class: "hist-meta",
                                    "👤 {item.uploader}  |  ⏱️ {item.duration}  |  🕐 {item.completed_at}"
                                }
                            }
                            div {
                                class: "hist-row-actions",
                                button {
                                    class: "hist-act",
                                    title: "在浏览器中打开",
                                    onclick: move |e: MouseEvent| {
                                        e.stop_propagation();
                                        open_in_browser(&url_open);
                                    },
                                    "↗"
                                }
                                if path.is_some() {
                                    button {
                                        class: "hist-act",
                                        title: "在 Finder 中显示",
                                        onclick: move |e: MouseEvent| {
                                            e.stop_propagation();
                                            if let Some(ref p) = path {
                                                match reveal_in_finder(p) {
                                                    Reveal::Opened => {}
                                                    Reveal::Missing => {
                                                        state.write().status_message =
                                                            "文件已不在原位置（可能被移动或删除）".to_string();
                                                    }
                                                    Reveal::Failed => {
                                                        state.write().status_message =
                                                            "打开所在文件夹失败".to_string();
                                                    }
                                                }
                                            }
                                        },
                                        "📁"
                                    }
                                }
                                button {
                                    class: "hist-act",
                                    title: "复制链接",
                                    onclick: move |e: MouseEvent| {
                                        e.stop_propagation();
                                        let ok = copy_to_clipboard(&url_copy);
                                        state.write().status_message = if ok {
                                            "已复制链接".to_string()
                                        } else {
                                            "复制失败".to_string()
                                        };
                                    },
                                    "⧉"
                                }
                            }
                        }
                    }
                }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{date_bucket, is_http_url, platform_of, reveal_in_finder, Reveal};

    /// 分桶边界：今天/昨天/7 天内/更早，解析失败不能 panic
    #[test]
    fn date_bucket_splits_today_yesterday_week_older() {
        let today = chrono::NaiveDate::from_ymd_opt(2026, 11, 9).unwrap();
        assert_eq!(date_bucket("2026-11-09 10:00", today), "今天");
        assert_eq!(date_bucket("2026-11-08 23:59", today), "昨天");
        assert_eq!(date_bucket("2026-11-05 10:00", today), "本周内");
        assert_eq!(date_bucket("2026-09-01 10:00", today), "更早");
        assert_eq!(date_bucket("", today), "更早");
        assert_eq!(date_bucket("garbage", today), "更早");
    }

    /// 折叠规则：同 URL 只留第一条（调用方按时间倒序给），并累计次数
    #[test]
    fn dedupe_by_url_keeps_newest_and_counts() {
        let mk = |title: &str, url: &str| super::HistoryItem {
            title: title.to_string(),
            uploader: "u".to_string(),
            duration: "1:00".to_string(),
            completed_at: "2026-11-09 10:00".to_string(),
            url: url.to_string(),
            file_path: None,
        };
        let out = super::dedupe_by_url(vec![
            mk("新的", "https://a/1"),
            mk("别的", "https://b/2"),
            mk("旧的", "https://a/1"),
        ]);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].0.title, "新的", "保留时间上第一条");
        assert_eq!(out[0].1, 2, "同 URL 计数");
        assert_eq!(out[1].1, 1);
    }

    /// 不存在的路径不能去开 Finder（会开一个无选择项的窗口，用户以为程序坏了）
    #[test]
    fn reveal_reports_missing_without_spawning() {
        assert_eq!(reveal_in_finder(""), Reveal::Missing);
        assert_eq!(
            reveal_in_finder("/tmp/xvd-definitely-not-here-12345.mp4"),
            Reveal::Missing
        );
    }

    /// 只放 http/https 出去：历史 JSON 可被手改，不能让 open 执行 file:// 或自定义 scheme
    #[test]
    fn is_http_url_only_allows_web_schemes() {
        assert!(is_http_url("https://x.com/a"));
        assert!(is_http_url("HTTP://example.com"));
        assert!(!is_http_url("file:///etc/passwd"));
        assert!(!is_http_url("javascript:alert(1)"));
        assert!(!is_http_url(""));
    }

    /// 平台判定是纯字符串匹配，写错了会让筛选静默分错组 —— 锁住常见 host 形态
    #[test]
    fn platform_of_matches_known_hosts() {
        assert_eq!(
            platform_of("https://www.bilibili.com/video/BV1xx"),
            "bilibili"
        );
        assert_eq!(platform_of("https://b23.tv/abcd"), "bilibili");
        assert_eq!(
            platform_of("https://www.douyin.com/video/7400000000000000001"),
            "douyin"
        );
        assert_eq!(platform_of("https://x.com/a/status/123"), "x");
        assert_eq!(platform_of("https://twitter.com/a/status/123"), "x");
        assert_eq!(platform_of("https://youtu.be/abc"), "youtube");
        assert_eq!(platform_of("https://www.youtube.com/watch?v=1"), "youtube");
        assert_eq!(platform_of("https://kc.zhixueyun.com/course/1"), "tuling");
        assert_eq!(platform_of("https://example.com/v"), "other");
        // 大小写混写也要认（URL 里 host 不区分大小写）
        assert_eq!(
            platform_of("HTTPS://WWW.BILIBILI.COM/video/BV1"),
            "bilibili"
        );
    }
}
