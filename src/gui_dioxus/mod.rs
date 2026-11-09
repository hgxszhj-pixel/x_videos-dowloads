//! Dioxus GUI 入口
//!
//! 迁移自 gui.rs 的 Slint 实现。
//!
//! 结构:
//! - [`app`]       - 主 `AppComponent`（RSX 视图）
//! - [`theme`]     - 主题配置
//! - [`types`]     - 显示用数据结构与状态
//! - [`store`]     - 全局 History / 配置热重载 / 通知
//! - [`handlers`]  - 视频信息解析与下载实现

mod actions;
mod app;
mod app_batch_progress;
mod app_batch_video;
mod app_course_pool;
mod app_history;
mod app_settings;
mod app_video_card;
mod bridge;
mod components;
mod handlers;
mod poller;
mod store;
mod theme;
mod types;

use dioxus::desktop::launch::launch;
use dioxus::desktop::{tao, Config};
use tracing::{error, info, Level};
use tracing_subscriber::FmtSubscriber;

use crate::history::History;
use crate::yt_dlp::YtDlp;

/// 运行 Dioxus GUI
/// 单实例锁：同一份数据目录只允许一个 GUI 在跑。
///
/// 为什么需要：`history.json` 是「整份读进内存 → 整份写回」，两个 GUI 同时跑时
/// 各自持有一份内存快照，谁后写谁的赢；一个内存里是空列表的实例保存一次，
/// 就能把另一个实例的 32 条历史覆盖成 `[]`（2026-11-09 实测丢过）。
/// 锁 = `<data_dir>/gui.lock` 里写 pid；发现 pid 还活着就拒绝启动，
/// pid 已死（上个实例被 kill -9）则视为陈旧锁并接管。
mod single_instance {
    use std::io::Write;
    use std::path::{Path, PathBuf};

    pub struct Guard {
        path: PathBuf,
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    fn pid_alive(pid: u32) -> bool {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    /// 拿到锁返回 Guard（drop 时释放）；已有活着的实例则返回它的 pid。
    pub fn acquire(dir: &Path) -> Result<Guard, u32> {
        let path = dir.join("gui.lock");
        let _ = std::fs::create_dir_all(dir);

        for _ in 0..2 {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => {
                    let _ = write!(f, "{}", std::process::id());
                    return Ok(Guard { path });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let pid: u32 = std::fs::read_to_string(&path)
                        .ok()
                        .and_then(|s| s.trim().parse().ok())
                        .unwrap_or(0);
                    if pid != 0 && pid_alive(pid) {
                        return Err(pid);
                    }
                    // 陈旧锁（上个实例被 kill -9，来不及 drop）：接管
                    let _ = std::fs::remove_file(&path);
                }
                Err(e) => {
                    // 锁文件都建不了就别拦着用户启动，只记一笔
                    tracing::warn!("无法创建单实例锁 {:?}: {}", path, e);
                    return Ok(Guard { path });
                }
            }
        }
        Err(0)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn second_acquire_is_refused_while_first_is_alive() {
            let dir = std::env::temp_dir().join(format!("xvd-lock-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let first = acquire(&dir).expect("首次应能拿到锁");
            // 锁文件里写的是本进程 pid ⇒ pid_alive 为真 ⇒ 第二次必须被拒
            assert_eq!(acquire(&dir).err(), Some(std::process::id()));
            drop(first);
            assert!(acquire(&dir).is_ok(), "释放后应能重新拿到");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn stale_lock_from_dead_pid_is_taken_over() {
            let dir = std::env::temp_dir().join(format!("xvd-lock-stale-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("gui.lock"), "999999").unwrap();
            assert!(acquire(&dir).is_ok(), "死 pid 的锁应被接管");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

pub fn run_gui() {
    // 初始化 tracing: 写 /tmp/x-video-downloader.log (always writable) + stderr 兜底。
    // 2026-08-01 修: 之前此函数无 subscriber,所有 info!/warn!/error! 调用全丢,排查问题盲飞。
    // main() 里也有 init 但 cli.gui 直接 return 走 run_gui,那段是 dead code。
    let log_path = std::path::PathBuf::from("/tmp/x-video-downloader.log");
    let file_writer = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path);
    match file_writer {
        Ok(file) => {
            FmtSubscriber::builder()
                .with_max_level(Level::INFO)
                .with_target(false)
                .with_writer(file)
                .init();
            eprintln!("[GUI 日志] tail -f {}", log_path.display());
        }
        Err(e) => {
            eprintln!(
                "[GUI 日志] 无法打开 {}: {} — 回退 stderr-only",
                log_path.display(),
                e
            );
            FmtSubscriber::builder()
                .with_max_level(Level::INFO)
                .with_target(false)
                .with_writer(std::io::stderr)
                .init();
        }
    }

    info!("Starting Dioxus GUI...");

    // 检查 yt-dlp
    if !YtDlp::new().is_available() {
        error!("yt-dlp not found");
        eprintln!("Error: yt-dlp not found. Install with: brew install yt-dlp");
        return;
    }

    // 初始化 History
    // 初始化全局 History 实例（带缓存）
    let data_dir =
        directories::ProjectDirs::from("com", "x-video-downloader", "X Video Downloader")
            .map(|dirs| dirs.data_dir().to_path_buf())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
    // 单实例：两个窗口各持一份内存历史、整份写回 ⇒ 后写的会覆盖先写的（实测丢过数据）
    let _instance_guard = match single_instance::acquire(&data_dir) {
        Ok(guard) => guard,
        Err(pid) => {
            error!("另一个 GUI 实例正在运行 (pid {pid})，本次不启动");
            eprintln!(
                "已有实例在运行 (pid {pid})。\n同一份下载历史只能由一个窗口写，同时开会互相覆盖；\n先关掉那个窗口再启动。"
            );
            return;
        }
    };

    let history = match History::new(&data_dir) {
        Ok(h) => h,
        Err(e) => {
            error!("Failed to initialize history: {}", e);
            eprintln!("Failed to initialize history: {}", e);
            return;
        }
    };
    store::init_global_history(history);

    // 启动 Dioxus Desktop (设置窗口标题为 "X Video Downloader", 覆盖默认 "Dioxus App")
    let window_config = Config::default()
        .with_window(tao::window::WindowBuilder::new().with_title("X Video Downloader"));
    launch(app::AppComponent, vec![], vec![Box::new(window_config)]);
}
