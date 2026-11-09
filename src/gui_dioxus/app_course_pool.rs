//! 课程池下载面板 (📚) — 提取自原 app.rs:707-839
//!
//! 课节复选框 + 全选/全不选 + 启动下载。
//! 渲染条件由 AppComponent 控制 (state.read().course_collection_state.visible),
//! 本组件内部不重复 guard。
//!
//! 包含 M7 修复:课程池下载完成后聚合成功/失败数 + 首条失败原因。
//! M11 修复在 handlers.rs course_download_pool_impl 内部(JoinError 可见)。

use std::sync::atomic::Ordering;
use std::sync::Arc;

use dioxus::prelude::*;

use super::components::{CardShadow, Chip, WhiteCard};
use super::handlers::{course_download_pool_impl, CourseItemSlot, CourseItemStatus};
use super::store::get_history_items;

use super::types::{
    format_size_fraction, format_speed, AppState, AppStateStoreExt, CourseCollectionStateStoreExt,
    CourseItemDisplayStoreExt,
};

/// 把 atomic slot status (u8) 翻译回 CourseItemDisplay.status 字符串。
/// 委托给 CourseItemStatus::from_u8 + .as_str(),与 set_status 共享同一枚举 ——
/// 编译器强制 write/read 双向对齐,新增变体会同时漏在两处。
fn slot_status_to_str(v: u8) -> &'static str {
    CourseItemStatus::from_u8(v)
        .map(|s| s.as_str())
        .unwrap_or("pending")
}

/// 聚合课程池底部进度(0.0..1.0)。**只统计本会话真在跑的项**:
/// - `Pending` / `Resolving`:不计入(未开始 / 还在解析,没下载进度可计)
/// - `Skipped` / `Exists`:不计入(用户取消 / 旧文件,非本次下载工作)
/// - `Downloading`:用当前 percent
/// - `Completed`:1.0
/// - `Failed`:用最后 percent(任务失败时保留已下载字节占比)
///
/// 修复前:snapshot 5 exists + 1 resolving + 3 pending → 全计入 → 5×100/9 ≈ 0.556
/// 底部进度条误显示 56% 但 item 6 还在解析,完全没有"开始下载"。
/// 修复后:同样 snapshot → 0 active → None → 进度条保持 0%。
fn aggregate_course_progress(snapshot: &[(u32, u8, u64, u64)]) -> Option<f32> {
    let mut sum = 0.0_f32;
    let mut active = 0usize;
    for (progress_raw, status_u8, _, _) in snapshot {
        let st = CourseItemStatus::from_u8(*status_u8)?;
        // 排除非 active 状态(未启动 / 已退出本会话)
        if !matches!(
            st,
            CourseItemStatus::Downloading | CourseItemStatus::Completed | CourseItemStatus::Failed
        ) {
            continue;
        }
        active += 1;
        let percent = *progress_raw as f32 / 100.0; // 0..100 范围
        sum += match st {
            CourseItemStatus::Completed => 100.0,
            _ => percent, // Downloading/Failed 用最后 progress
        };
    }
    if active == 0 {
        return None;
    }
    Some(sum / active as f32 / 100.0)
}

/// UI 展示用的状态文案 (rsx! {} 不允许 if-else,提一个函数绕开)
/// 统一覆盖所有 6 个 status,避免半行带图标/半行裸字符串的视觉割裂
fn status_display(s: &str) -> String {
    match s {
        "exists" => "✓ 已下载".to_string(),
        "completed" => "✅ 已完成".to_string(),
        "failed" => "❌ 失败".to_string(),
        "skipped" => "⏭️ 已跳过".to_string(),
        "downloading" => "⬇️ 下载中".to_string(),
        "resolving" => "🔍 解析中".to_string(),
        "pending" => "· 待下载".to_string(),
        "cancelled" => "⊘ 已取消".to_string(),
        // 未来新增 status 原样输出,不 panic
        _ => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_filter_covers_active_and_failed() {
        assert!(matches_filter("downloading", "all"));
        assert!(matches_filter("pending", "all"));
        assert!(matches_filter("downloading", "active"));
        assert!(matches_filter("resolving", "active"));
        assert!(!matches_filter("pending", "active"));
        assert!(!matches_filter("completed", "active"));
        assert!(matches_filter("failed", "failed"));
        assert!(!matches_filter("downloading", "failed"));
    }

    /// 所有 6 个 status 必须命中已知分支(防止新增 status 时漏改 UI 显示)
    #[test]
    fn test_status_display_covers_all_known_statuses() {
        assert_eq!(status_display("exists"), "✓ 已下载");
        assert_eq!(status_display("pending"), "· 待下载");
        assert_eq!(status_display("cancelled"), "⊘ 已取消");
        assert_eq!(status_display("completed"), "✅ 已完成");
        assert_eq!(status_display("failed"), "❌ 失败");
        assert_eq!(status_display("skipped"), "⏭️ 已跳过");
        assert_eq!(status_display("downloading"), "⬇️ 下载中");
        assert_eq!(status_display("resolving"), "🔍 解析中");
    }

    /// 未知 status 走 fallback (原样输出),不 panic
    /// —— 与 ErrorDisplay::label 的 fallback 策略一致
    /// (pending 原本也在这一档,2026-11-09 起有了中文文案「· 待下载」)
    #[test]
    fn test_status_display_falls_back_for_unknown() {
        assert_eq!(status_display("future_thing"), "future_thing");
        assert_eq!(status_display(""), "");
    }

    /// 课程池底部进度聚合:`(progress_raw, status_u8, _, _)` 四元组列表
    /// status_u8 用 CourseItemStatus::as_u8() 写出,避免 magic 数字
    fn snap(progress_pct: u32, st: CourseItemStatus) -> (u32, u8, u64, u64) {
        (progress_pct, st.as_u8(), 0, 0)
    }

    /// 用户截图复现:5 exists + 1 resolving + 3 pending → 不应有任何 active 项
    /// 修复前:agg 把 9 项全算 → 5×100/9 ≈ 0.556(底部"56% 已下载"误导)
    /// 修复后:仅 active(Downloading/Completed/Failed)算 → None → 进度保持 0%
    #[test]
    fn test_aggregate_excludes_pending_resolving_exists_skipped() {
        let snapshot = vec![
            snap(10000, CourseItemStatus::Exists),
            snap(10000, CourseItemStatus::Exists),
            snap(10000, CourseItemStatus::Exists),
            snap(10000, CourseItemStatus::Exists),
            snap(10000, CourseItemStatus::Exists),
            snap(0, CourseItemStatus::Resolving),
            snap(0, CourseItemStatus::Pending),
            snap(0, CourseItemStatus::Pending),
            snap(0, CourseItemStatus::Pending),
        ];
        assert_eq!(
            aggregate_course_progress(&snapshot),
            None,
            "9 项无任何 active → None(进度保持 0%,不显示 56% 误导)"
        );
    }

    /// 单一 active 项:100% Completed → 1.0
    #[test]
    fn test_aggregate_completed_is_full() {
        let snapshot = vec![snap(10000, CourseItemStatus::Completed)];
        assert_eq!(
            aggregate_course_progress(&snapshot),
            Some(1.0),
            "1 项 Completed → 100% (active 分母 = 1,sum = 100)"
        );
    }

    /// 混合:1 Downloading 50% + 1 Completed 100% → 平均 75%
    #[test]
    fn test_aggregate_mixes_downloading_and_completed() {
        let snapshot = vec![
            snap(5000, CourseItemStatus::Downloading),
            snap(10000, CourseItemStatus::Completed),
        ];
        assert_eq!(
            aggregate_course_progress(&snapshot),
            Some(0.75),
            "active=2, sum=50+100=150, overall=150/2/100=0.75"
        );
    }

    /// Failed 用最后 percent(任务失败时保留已下载字节占比,不归零)
    #[test]
    fn test_aggregate_failed_uses_last_progress() {
        let snapshot = vec![snap(3000, CourseItemStatus::Failed)];
        assert_eq!(
            aggregate_course_progress(&snapshot),
            Some(0.30),
            "Failed 30% → active 计入,sum=30,overall=0.30"
        );
    }

    /// 未知 u8 status (例如旧 wire format 残留值) → from_u8 返回 None → helper 返回 None
    #[test]
    fn test_aggregate_unknown_status_returns_none() {
        let snapshot = vec![(5000_u32, 99_u8, 0_u64, 0_u64)];
        assert_eq!(
            aggregate_course_progress(&snapshot),
            None,
            "未知 u8 → from_u8 None → 整条 helper None → 进度不变(不 panic)"
        );
    }
}

/// 列表筛选判定（纯函数，便于测试）。
/// filter: "all" / "active"（解析中或下载中）/ "failed"
fn matches_filter(status: &str, filter: &str) -> bool {
    match filter {
        "active" => matches!(status, "resolving" | "downloading"),
        "failed" => status == "failed",
        _ => true,
    }
}

/// 课程池下载面板
#[component]
pub(super) fn CoursePoolPanel(
    state: Store<AppState>,
    /// P0-2:聚合进度信号,从 AppComponent 顶层 Signal 传入,polling task 写 Signal
    /// 而非 store.download_progress,避免整个 AppComponent 重渲染
    progress_signal: Signal<f32>,
) -> Element {
    // 在 rsx! 外构造 reactive sub-store。
    // 注:链式 `.course_collection_state().items()` 返回 `Store<Vec<CourseItemDisplay>, MappedMutSignal<...>>`,
    // 不是默认 `Store<T, WriteSignal<T>>` —— 不能用 `Store<T>` 标注,会让编译器期望 `WriteSignal` lens。
    // 让编译器自动推断。per-item sub-store 上的字段访问器触发 reactive 订阅。
    let items_store = state.course_collection_state().items();

    // 列表筛选：全部 / 进行中 / 失败。
    // 只在 status 变化时重渲染（进度走 progress()，不是 status()），所以按状态过滤
    // 不会把「每个进度 tick 都重建整列表」的代价带回来。
    let mut filter = use_signal(|| "all".to_string());
    let cur = filter.read().clone();
    let visible: Vec<usize> = (0..items_store.len())
        .filter(|i| matches_filter(&items_store.index(*i).status()(), &cur))
        .collect();

    rsx! {
        WhiteCard {
            shadow: CardShadow::Elevated,
            div {
                class: "cp-header",
                div {
                    class: "cp-title",
                    "📚 课程池（已选 {state.read().course_collection_state.items.iter().filter(|i| i.selected).count()} / 共 {items_store.len()}）"
                }
            }
            // 全选/全不选 + 状态
            div {
                class: "cp-toolbar",
                button {
                    onclick: move |_| {
                        let mut cc = state.write();
                        for item in cc.course_collection_state.items.iter_mut() {
                            item.selected = true;
                        }
                    },
                    class: "cp-btn cp-btn--primary",
                    "全选"
                }
                button {
                    onclick: move |_| {
                        let mut cc = state.write();
                        for item in cc.course_collection_state.items.iter_mut() {
                            item.selected = false;
                        }
                    },
                    class: "cp-btn cp-btn--muted",
                    "全不选"
                }
                // P-3 (2026-08-29): 覆盖已下载开关 — 默认关闭(跳过已存在),开启时全部覆盖重下
                button {
                    onclick: move |_| {
                        let mut cc = state.write();
                        cc.course_collection_state.overwrite_existing =
                            !cc.course_collection_state.overwrite_existing;
                    },
                    class: if state.read().course_collection_state.overwrite_existing {
                        "cp-btn cp-btn--warn"
                    } else {
                        "cp-btn cp-btn--muted"
                    },
                    if state.read().course_collection_state.overwrite_existing {
                        "🔄 覆盖已下载 (开)"
                    } else {
                        "⊘ 跳过已下载 (关)"
                    }
                }
                div {
                    class: "cp-status",
                    "{state.read().course_collection_state.status}"
                }
            }
            // 筛选：只影响列表显示，不动选中状态
            div {
                class: "cp-filters",
                for (key, label) in [("all", "全部"), ("active", "进行中"), ("failed", "失败")] {
                    Chip {
                        key: "{key}",
                        label: label.to_string(),
                        active: cur == key,
                        onclick: move |_| filter.set(key.to_string()),
                    }
                }
            }
            // 列表
            //
            // 关键:`items_store.clone().index(idx)` 拿到 `Store<CourseItemDisplay>` sub-store
            // (每个 idx 自己的 signal)。`.selected() / .status() / .title() / .index()` 是
            // `CourseItemDisplayStoreExt` 生成的访问器,调用 sub-store 作为 Fn() 触发订阅 ——
            // 字段变化时仅该 idx 重渲染,不会触发整个列表。
            // 旧代码 `state.read().items.iter()` 走 `Vec::iter()` 返回 `&CourseItemDisplay` 快照,
            // 无订阅,UI 永远停在 pending。
            //
            // 注:`Store::index(self, idx)` 消费 self,每次调用都需要 .clone()。
            // rsx! 不允许 for body 内 `let` 绑定(语法解析限制),所以每个属性位置直接构造 sub-store。
            if visible.is_empty() && !items_store.is_empty() {
                div {
                    class: "cp-empty",
                    "该筛选没有课节"
                }
            }
            div {
                class: "cp-list",
                for idx in visible.iter().copied() {
                    // 字段访问器返回 sub-store,if 条件 / 算术需要 ()() 双括号。
                    // 仅在 active 状态显示进度条 — terminal (completed/failed/skipped/cancelled) 隐藏。
                    div {
                        key: "{idx}",
                        class: "cp-row",
                        input {
                            r#type: "checkbox",
                            checked: items_store.index(idx).selected(),
                            // 下载中禁用 checkbox,避免选中状态与实际下载错位
                            disabled: state.read().is_downloading,
                            onchange: move |evt: dioxus::events::FormEvent| {
                                let checked = evt.value() == "true";
                                state.write().course_collection_state.items[idx].selected = checked;
                            },
                        }
                        span {
                            class: "cp-idx",
                            "{items_store.index(idx).index()}"
                        }
                        span {
                            class: "cp-name",
                            "{items_store.index(idx).title()}"
                        }
                        span {
                            class: "cp-state",
                            "{status_display(&items_store.index(idx).status()())}"
                        }
                        // P3-1:per-item 进度条 + 速度/大小/ETA — 仅 active 状态显示
                        if items_store.index(idx).status()() == "resolving"
                            || items_store.index(idx).status()() == "downloading"
                        {
                            div {
                                class: "cp-track",
                                div {
                                    class: "cp-fill",
                                    style: "width: {items_store.index(idx).progress()() * 100.0}%;",
                                }
                            }
                            // 详细信息行:速度 + 大小分数(仅 total_bytes 已知时显示,避免 6.42 MiB/s + 0 B 误导)
                            div {
                                class: "cp-detail",
                                span {
                                    class: "cp-speed",
                                    "{items_store.index(idx).speed()}"
                                }
                                if items_store.index(idx).total_bytes()() > 0 {
                                    span {
                                        class: "cp-size",
                                        "{format_size_fraction(items_store.index(idx).downloaded_bytes()(), items_store.index(idx).total_bytes()())}"
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // 启动下载
            div {
                class: "cp-footer",
                button {
                    // P3-2:下载中禁用启动按钮,避免双击触发第二轮 download pool
                    disabled: state.read().is_downloading,
                    onclick: move |_| {
                        let cc = state.read().course_collection_state.clone();
                        if cc.items.is_empty() {
                            return;
                        }
                        let selected_count = cc.items.iter().filter(|i| i.selected).count();
                        if selected_count == 0 {
                            state.write().status_message = "未选中任何课节".to_string();
                            return;
                        }
                        // 为每项建一个进度槽（Arc<CourseItemSlot>），由 use_effect 轮询把原子值写回 Store
                        let slots: Vec<Arc<CourseItemSlot>> = (0..cc.items.len())
                            .map(|_| Arc::new(CourseItemSlot::default()))
                            .collect();
                        // 清掉残留的 batch_state(避免误显示"准备下载 1 个视频")
                        state.write().batch_state.visible = false;
                        state.write().is_downloading = true;
                        state.write().status_message = format!("开始下载 {selected_count} 个课节");
                        // 把每个 slot 挂到对应 item（供 use_effect 轮询）
                        {
                            let mut s = state.write();
                            for (i, slot) in slots.iter().enumerate() {
                                if let Some(it) = s.course_collection_state.items.get_mut(i) {
                                    it.slot = Some(slot.clone());
                                }
                            }
                        }
                        let mut state_for_task = state;
                        // 同步启动轮询 task:把 atomic slot.progress/status 推回 store,
                        // 修复"下载在跑但 UI 卡在 0%/resolving"的显示滞后 bug
                        let mut state_for_polling = state_for_task;
                        let slots_for_polling: Vec<Arc<CourseItemSlot>> = slots.clone();
                        // P0-2:进度信号句柄 move 进 spawn,聚合进度写到 Signal 而非 store
                        let mut progress_signal_for_polling = progress_signal;
                        spawn(async move {
                            let mut interval = tokio::time::interval(std::time::Duration::from_millis(500));
                            // 第一 tick 立即执行,不烧 500ms 空白
                            interval.tick().await;
                            loop {
                                // 1) 读所有 slot 的 (progress, status, speed, total_bytes)
                                let snapshot: Vec<(u32, u8, u64, u64)> = state_for_polling
                                    .read()
                                    .course_collection_state
                                    .items
                                    .iter()
                                    .map(|i| {
                                        i.slot
                                            .as_ref()
                                            .map(|s| {
                                                (
                                                    s.progress.load(Ordering::Relaxed),
                                                    s.status.load(Ordering::Relaxed),
                                                    s.speed.load(Ordering::Relaxed),
                                                    s.total_bytes.load(Ordering::Relaxed),
                                                )
                                            })
                                            .unwrap_or((0, 0, 0, 0))
                                    })
                                    .collect();
                                // 2) 写回 store (只在变化时写,避免无谓 render)
                                {
                                    let mut s = state_for_polling.write();
                                    for (i, (progress_raw, status_u8, speed_raw, total_bytes_raw)) in
                                        snapshot.iter().enumerate()
                                    {
                                        if let Some(item) =
                                            s.course_collection_state.items.get_mut(i)
                                        {
                                            let percent = *progress_raw as f32 / 100.0;
                                            if (item.progress - percent).abs() > 0.05 {
                                                item.progress = percent;
                                            }
                                            let status_str =
                                                slot_status_to_str(*status_u8);
                                            if item.status != status_str {
                                                item.status = status_str.to_string();
                                            }
                                            // 速度:格式化字符串写回,UI 显示
                                            let speed_str = format_speed(*speed_raw);
                                            if item.speed != speed_str {
                                                item.speed = speed_str;
                                            }
                                            // 总字节:已知 (>0) 时写回
                                            if *total_bytes_raw > 0 {
                                                item.total_bytes = *total_bytes_raw;
                                                // 已下载 = percent × total
                                                let downloaded =
                                                    ((percent as f64 / 100.0)
                                                        * *total_bytes_raw as f64)
                                                        as u64;
                                                item.downloaded_bytes = downloaded;
                                            }
                                            // 单项 percent 已写回 item.progress(上面);
                                            // 聚合进度走专门的 helper,排除 Pending/Resolving/Skipped/Exists,
                                            // 避免底部进度条在"还在解析"或"全是历史文件"时显示虚假百分比
                                        }
                                    }
                                    // P0-2: 推到顶层 Signal 而非 store.download_progress
                                    // 缩小重渲染范围到进度条区域
                                    if let Some(overall) = aggregate_course_progress(&snapshot) {
                                        let current = progress_signal_for_polling.cloned();
                                        if (current - overall).abs() > 0.005 {
                                            progress_signal_for_polling.set(overall);
                                        }
                                    }
                                }
                                // 3) 所有项到达终态(Completed/Failed/Skipped/Exists)→ 退出轮询
                                let all_done = snapshot
                                    .iter()
                                    .zip(slots_for_polling.iter())
                                    .all(|((_, st, _, _), _)| {
                                        CourseItemStatus::from_u8(*st)
                                            .is_some_and(CourseItemStatus::is_terminal)
                                    });
                                if all_done {
                                    break;
                                }
                                interval.tick().await;
                            }
                        });
                        spawn(async move {
                            let results = course_download_pool_impl(cc, slots).await;
                            // 聚合每项 (id, status) → 用户能看到成功/失败/已下载数 + 失败原因
                            let mut success = 0usize;
                            let mut failed = 0usize;
                            let mut exists = 0usize;
                            let mut first_failure: Option<String> = None;
                            for (_id, status) in &results {
                                if status == "completed" {
                                    success += 1;
                                } else if status == "exists" {
                                    exists += 1;
                                } else if let Some(msg) = status.strip_prefix("failed: ") {
                                    failed += 1;
                                    if first_failure.is_none() {
                                        first_failure = Some(msg.to_string());
                                    }
                                }
                            }
                            let summary = match (success, failed, exists) {
                                (0, 0, 0) => "课程池下载结束(无课节)".to_string(),
                                (s, 0, e) => format!("课程池下载完成: {s} 新下 + {e} 已存在"),
                                (0, f, e) => format!("课程池下载失败: {f} 个失败 / {e} 已存在。首条: {}", first_failure.as_deref().unwrap_or("")),
                                (s, f, e) => format!("课程池下载结束: {s} 新下 / {f} 失败 / {e} 已存在。首条失败: {}", first_failure.as_deref().unwrap_or("")),
                            };
                            state_for_task.write().is_downloading = false;
                            // 刷新下载历史 — course_download_pool_impl 内已 add_completed_download,
                            // 这里拉一次让 HistoryPanel 立刻看到新课程项(否则要等下次 reload 才出现)
                            state_for_task.write().history = get_history_items();
                            state_for_task.write().status_message = summary;
                        });
                    },
                    class: "cp-start",
                    if state.read().is_downloading {
                        "⏳ 下载中..."
                    } else {
                        "▶ 开始下载选中"
                    }
                }
            }
        }
    }
}
