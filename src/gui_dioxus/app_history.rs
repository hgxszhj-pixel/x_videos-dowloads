//! 历史记录面板 (📜) — 提取自原 app.rs:1105-1174
//!
//! 显示下载历史,支持点击回填 URL + 清空全部。
//! 渲染条件由 AppComponent 控制 (state.read().show_history),
//! 本组件内部不重复 guard。

use dioxus::prelude::*;

use super::components::{CardShadow, DestructivePillButton, WhiteCard};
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

/// 筛选 chip：选中态同样不能靠改 class（同节点属性不 patch），拆两个组件换身份。
#[component]
fn ActiveChip(label: String, onclick: EventHandler<MouseEvent>) -> Element {
    rsx! {
        button { class: "hist-chip hist-chip--active", onclick: move |e| onclick.call(e), "{label}" }
    }
}

#[component]
fn IdleChip(label: String, onclick: EventHandler<MouseEvent>) -> Element {
    rsx! {
        button { class: "hist-chip", onclick: move |e| onclick.call(e), "{label}" }
    }
}

#[component]
fn Chip(label: String, active: bool, onclick: EventHandler<MouseEvent>) -> Element {
    if active {
        rsx! { ActiveChip { label, onclick } }
    } else {
        rsx! { IdleChip { label, onclick } }
    }
}

/// 历史记录面板
#[component]
pub(super) fn HistoryPanel(state: Store<AppState>) -> Element {
    // 当前筛选（None = 全部）。只影响本面板，不写 store。
    let mut filter = use_signal(|| None::<&'static str>);

    // 先把快照取出来：rsx 里多次 read() 会重复订阅，也拿不到可迭代的临时值
    let all: Vec<HistoryItem> = state.read().history.iter().rev().cloned().collect();

    // 按固定顺序统计各平台条数，只保留实际出现过的
    let mut groups: Vec<(&'static str, usize)> = Vec::new();
    for p in ["bilibili", "douyin", "x", "youtube", "tuling", "other"] {
        let n = all.iter().filter(|i| platform_of(&i.url) == p).count();
        if n > 0 {
            groups.push((p, n));
        }
    }

    let sel = *filter.read();
    let shown: Vec<HistoryItem> = all
        .into_iter()
        .filter(|i| sel.is_none_or(|p| platform_of(&i.url) == p))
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
                        label: format!("全部 {}", state.read().history.len()),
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
                    for item in shown.iter().cloned() {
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
                                }
                                div {
                                    class: "hist-meta",
                                    "👤 {item.uploader}  |  ⏱️ {item.duration}  |  🕐 {item.completed_at}"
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
    use super::platform_of;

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
