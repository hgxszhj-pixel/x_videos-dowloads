//! 单视频信息卡片 — 提取自原 app.rs:562-609
//!
//! 抓取成功后展示 title / uploader / duration / 画质 select。
//! 渲染条件由 AppComponent 控制 (state.read().has_video_info),
//! 本组件内部不重复 guard。

use dioxus::prelude::*;

use super::components::{CardShadow, WhiteCard};
use super::types::{AppState, VideoInfoDisplay};

/// 单视频信息卡片
#[component]
pub(super) fn VideoInfoCard(
    state: Store<AppState>,
    video_info: Signal<VideoInfoDisplay>,
) -> Element {
    rsx! {
        WhiteCard {
            shadow: CardShadow::Soft,
            div {
                class: "vc-header",
                div { class: "vc-icon", "🎬" }
                div {
                    class: "vc-title",
                    "{video_info.read().title}"
                }
            }
            div {
                class: "vc-grid",
                div {
                    class: "vc-cell",
                    div { class: "vc-label", "👤 上传者" }
                    div { class: "vc-value", "{video_info.read().uploader}" }
                }
                div {
                    class: "vc-cell",
                    div { class: "vc-label", "⏱️ 时长" }
                    div { class: "vc-value", "{video_info.read().duration}" }
                }
                div {
                    class: "vc-cell",
                    div { class: "vc-label", "📁 画质" }
                    div {
                        class: "vc-value",
                        select {
                            class: "vc-select",
                            onchange: move |evt| {
                                let format_id = evt.value();
                                if !format_id.is_empty() {
                                    state.write().selected_format_id = Some(format_id);
                                }
                            },
                            option { value: "", "默认最佳" }
                            for format in video_info.read().formats.iter() {
                                option { value: "{format.format_id}", "{format.resolution} ({format.ext}) - {format.filesize}" }
                            }
                        }
                    }
                }
            }
        }
    }
}
