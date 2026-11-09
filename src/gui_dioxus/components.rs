//! 可复用 Dioxus UI 组件
//!
//! 抽离自 `app.rs` 中重复出现的 RSX 模式（Card 容器 / 主题切换 swatch / 关闭 ×
//! / 浏览按钮 / 危险红胶囊 / URL 输入 / 设置文本 / 设置数字输入）。
//! 强类型 props 接管样式细节，避免外层 inline style 字符串蔓延。

use dioxus::events::{FormEvent, KeyboardEvent};
use dioxus::prelude::*;

use super::theme::AppTheme;
use super::types::AppState;

// ============================================================================
// WhiteCard — 半透明白色内容卡片
// ============================================================================

/// Card 阴影强度
#[derive(Clone, Copy, PartialEq)]
pub(super) enum CardShadow {
    /// 4px/20px/0.08 — 视频信息 / 批量列表 / 历史
    Soft,
    /// 8px/32px/0.12 — 设置 / 进度面板
    Elevated,
}

/// 半透明白色内容卡片容器；6 处重复 pattern 抽于此（Settings / Video info / Batch list / Single progress / Batch progress / History）
#[component]
pub(super) fn WhiteCard(
    children: Element,
    #[props(default = CardShadow::Soft)] shadow: CardShadow,
    #[props(default = false)] scrollable: bool,
) -> Element {
    let mut class = String::from("card");
    class.push_str(match shadow {
        CardShadow::Soft => " card--soft",
        CardShadow::Elevated => " card--elevated",
    });
    if scrollable {
        class.push_str(" card--scroll");
    }
    rsx! {
        div {
            class: "{class}",
            {children}
        }
    }
}

// ============================================================================
// ThemeSwatch — 圆形主题色切换按钮（28×28）
// ============================================================================

/// 顶部 4 个主题切换 swatch（紫 / 海洋 / 日落 / 森林）
/// 通过 `use_context::<Signal<AppTheme>>()` 读当前主题，
/// 当前主题等于 prop 时加 box-shadow ring 标记选中状态（Dioxus 0.7 lens 细粒度 reactivity）
#[component]
pub(super) fn ThemeSwatch(
    theme: AppTheme,
    onclick: EventHandler<MouseEvent>,
    #[props(default)] title: Option<String>,
) -> Element {
    let current = use_context::<Signal<AppTheme>>();
    let mut class = format!("swatch swatch--{}", theme.css_name());
    if current.cloned() == theme {
        class.push_str(" swatch--selected");
    }
    rsx! {
        button {
            onclick: move |e| onclick.call(e),
            title: title.unwrap_or_default(),
            class: "{class}",
        }
    }
}

/// 筛选 chip（历史页 / 课程池共用）：选中态同样不能靠改 class（同节点属性不 patch），拆两个组件换身份。
#[component]
pub(super) fn ActiveChip(label: String, onclick: EventHandler<MouseEvent>) -> Element {
    rsx! {
        button { class: "hist-chip hist-chip--active", onclick: move |e| onclick.call(e), "{label}" }
    }
}

#[component]
pub(super) fn IdleChip(label: String, onclick: EventHandler<MouseEvent>) -> Element {
    rsx! {
        button { class: "hist-chip", onclick: move |e| onclick.call(e), "{label}" }
    }
}

#[component]
pub(super) fn Chip(label: String, active: bool, onclick: EventHandler<MouseEvent>) -> Element {
    if active {
        rsx! { ActiveChip { label, onclick } }
    } else {
        rsx! { IdleChip { label, onclick } }
    }
}

// ============================================================================
// ErrorPanel — 结构化错误提示（icon + 类型 + message + suggestion + 重试）
// ============================================================================

/// 结构化错误面板（替换 app.rs 中 38 行 inline RSX）
/// 主题通过 `use_context::<Signal<AppTheme>>()` 读取；点击"重试"清空 `error_display` + 重置 `status_message`
#[component]
pub(super) fn ErrorPanel(state: Store<AppState>) -> Element {
    let err_opt = state.read().error_display.clone();

    match err_opt {
        Some(err) => {
            // 把 state rebind 为 mut，以便 move 进 onclick 闭包
            let mut state = state;
            let icon = err.icon();
            rsx! {
                div {
                    class: "error-panel",
                    div {
                        class: "error-row",
                        div {
                            class: "error-icon",
                            "{icon}"
                        }
                        div {
                            class: "error-body",
                            div {
                                class: "error-title",
                                "{err.label()} · {err.error_type}"
                            }
                            div {
                                class: "error-message",
                                "{err.message}"
                            }
                            if !err.suggestion.is_empty() {
                                div {
                                    class: "error-suggestion",
                                    "💡 {err.suggestion}"
                                }
                            }
                            button {
                                onclick: move |_| {
                                    state.write().error_display = None;
                                    state.write().status_message = "Ready".to_string();
                                },
                                class: "btn btn--danger",
                                "🔄 重试 / 清除"
                            }
                        }
                    }
                }
            }
        }
        None => rsx! {},
    }
}

// ============================================================================
// BrowseButton — 蓝色实心浏览按钮（文件 / 目录选择）
// ============================================================================

/// 设置面板里"浏览..."按钮（输出目录 / Cookie 文件 2 处共享 `.btn--browse`）
/// 主题通过 `use_context::<Signal<AppTheme>>()` 读取（AppComponent 提供）
#[component]
pub(super) fn BrowseButton(label: String, onclick: EventHandler<MouseEvent>) -> Element {
    rsx! {
        button {
            onclick: move |e| onclick.call(e),
            class: "btn btn--browse",
            "{label}"
        }
    }
}

// ============================================================================
// DestructivePillButton — 危险红胶囊按钮（取消 / 清空 destructive action）
// ============================================================================

/// 危险红胶囊按钮（取消下载 / 清空历史 2 处共享 `#ff4444` radius-16 样式）
#[component]
pub(super) fn DestructivePillButton(
    children: Element,
    onclick: EventHandler<MouseEvent>,
) -> Element {
    rsx! {
        button {
            onclick: move |e| onclick.call(e),
            class: "btn btn--pill-danger",
            {children}
        }
    }
}

// ============================================================================
// UrlInput — 顶层 URL 输入框（裸 input，无 border，Enter 提交）
// ============================================================================

/// 顶层 URL 输入框（嵌在外层带边框的 div 中，input 本身裸，Enter 触发 submit）
#[component]
pub(super) fn UrlInput(
    placeholder: String,
    value: String,
    on_input: EventHandler<FormEvent>,
    on_submit: EventHandler<KeyboardEvent>,
    #[props(default = "15px".to_string())] font_size: String,
) -> Element {
    rsx! {
        input {
            r#type: "text",
            placeholder: "{placeholder}",
            value: "{value}",
            oninput: move |e| on_input.call(e),
            onkeydown: move |e| {
                if e.key() == Key::Enter {
                    on_submit.call(e);
                }
            },
            class: "input-url",
            style: "font-size: {font_size};",
        }
    }
}

// ============================================================================
// SettingsTextInput — 设置面板文本输入框（完整 border + radius）
// ============================================================================

/// 设置面板文本输入框（output dir / msToken / cookie file 等）
#[component]
pub(super) fn SettingsTextInput(
    value: String,
    on_input: EventHandler<FormEvent>,
    #[props(default = "flex: 1".to_string())] width: String,
) -> Element {
    rsx! {
        input {
            r#type: "text",
            value: "{value}",
            oninput: move |e| on_input.call(e),
            class: "input-field",
            style: "{width};",
        }
    }
}

// ============================================================================
// SettingsNumberInput — 设置面板数字输入框（u32 自动 parse + clamp）
// ============================================================================

/// 设置面板数字输入框（并发下载数等）
#[component]
pub(super) fn SettingsNumberInput(
    value: u32,
    min: u32,
    max: u32,
    on_change: EventHandler<u32>,
) -> Element {
    rsx! {
        input {
            r#type: "number",
            value: "{value}",
            min: "{min}",
            max: "{max}",
            oninput: move |evt| {
                if let Ok(n) = evt.value().parse::<u32>() {
                    on_change.call(n.clamp(min, max));
                }
            },
            class: "input-field input-field--full",
        }
    }
}
