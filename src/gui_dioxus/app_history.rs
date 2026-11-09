//! 历史记录面板 (📜) — 提取自原 app.rs:1105-1174
//!
//! 显示下载历史,支持点击回填 URL + 清空全部。
//! 渲染条件由 AppComponent 控制 (state.read().show_history),
//! 本组件内部不重复 guard。

use dioxus::prelude::*;

use super::components::{CardShadow, CloseButton, DestructivePillButton, WhiteCard};
use super::store::clear_global_history;
use super::types::AppState;

/// 历史记录面板
#[component]
pub(super) fn HistoryPanel(state: Store<AppState>) -> Element {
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
                    CloseButton {
                        onclick: move |_| { state.write().show_history = false; },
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
                div {
                    class: "hist-list",
                    for item in state.read().history.iter().rev().cloned() {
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
