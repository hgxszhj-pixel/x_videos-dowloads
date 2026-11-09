//! Drission Client —— 纯 Rust CDP 浏览器自动化
//!
//! 替代 `scrapling_client.rs` 里 Python patchright 子进程,用于 TulingPython 解析器
//! 拦截播放器 m3u8 URL 与课程列表 API。通过持久 user-data-dir 复用登录态,
//! 解决原方案"每次临时 context 无登录态 → 付费课被重定向到登录页 → 拦不到 m3u8"的根因。
//!
//! 仅个人自用:drission 为 source-available 协议(禁商用),见
//! https://github.com/MageGojo/drission-rs/LICENSE

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{anyhow, Result};
use drission::cdp::{ChromiumBrowser, ChromiumOptions};
use tracing::{info, warn};

use crate::scrapling_client::ScraplingResponse;

/// 小鹅通课程相关 API 的 URL 子串(宽口径;具体响应靠 `data.list` 结构校验甄别)
/// 真实 endpoint 形态多样:
///   - xe.course.business_go.column.items.get/2.0.0      (课节列表,详情页)
///   - xe.course.business.column.base_info.get/2.0.0     (课程元信息)
///   - xe.course.business.core.info.get/2.0.0            (课程核心信息)
///   - xe.micro_page.pc.course_nav.get/1.0.0             (课程合集/章节导航,返回 spu_id)
const COURSE_API: &str = "xe.";

/// Drission 配置
#[derive(Debug, Clone)]
pub struct DrissionConfig {
    /// 持久化浏览器 profile 目录(复用登录态)。None = 临时 profile(等价旧 patchright 行为)
    pub user_data_dir: Option<PathBuf>,
    /// 是否无头。首次登录需置 false 让用户在弹出的浏览器里登录,profile 落盘后改 true
    pub headless: bool,
    /// 总超时(秒),用于 networkidle + 缓冲抽干的上界
    pub timeout_secs: u64,
}

impl Default for DrissionConfig {
    fn default() -> Self {
        Self {
            user_data_dir: Some(default_profile_dir()),
            headless: true,
            timeout_secs: 60,
        }
    }
}

/// 默认 profile 目录(2026-08-01 第三次重构):只返回项目自建 profile。
///
/// 历程:
/// 1.0 - 复用 ego-lite / Chrome 系统浏览器 profile(2026-07 起):
///       失败 → macOS Chromium 用 Keychain "<ProductName> Safe Storage"
///       entry 加密 cookies。ego-lite (ProductName="ego lite") 和
///       Drission 内置 Chromium (ProductName≠"ego lite") 密钥不同,
///       跨浏览器解密失败,服务端 Code:2506 "当前用户不存在"。
/// 2.0 - Drission headed + 项目自建 profile 让用户扫码(本 commit 前):
///       部分工作,但用户实际扫码的是 ego-lite(不是 Drission Chrome),
///       项目 profile 一直空 cookies,is_logged_in 持续 SessionExpired。
/// 3.0 - **当前**: macOS 用 AppleScript + ego-lite 直接检测与登录,
///       项目自建 profile 只在 is_logged_in fallback 和 DrissionClient
///       视频抓取(m3u8 拦截)时使用,不再用于登录窗口。
///       见 `is_logged_in_via_ego_lite` 与 `open_login_window_via_ego_lite`。
pub fn default_profile_dir() -> PathBuf {
    directories::ProjectDirs::from("com", "xvd", "x-video-downloader")
        .map(|d| d.cache_dir().join("tulingpyton_profile"))
        .unwrap_or_else(|| PathBuf::from("./tulingpyton_profile"))
}

/// 探测 profile 目录是否被其他 Chrome 实例占用（存在 SingletonLock / SingletonCookie）。
pub fn is_profile_dir_in_use(dir: &std::path::Path) -> bool {
    let candidates = [
        dir.join("SingletonLock"),
        dir.join("SingletonCookie"),
        dir.join("Default").join("SingletonLock"),
    ];
    candidates.iter().any(|p| p.exists())
}

/// 清理 profile 目录里持有者已死的 SingletonLock/Cookie/Socket。
///
/// 场景:Chrome 被 parent 进程 `kill -9` 后变成孤儿(PPID=1),自身不退,
/// SingletonLock 锁文件永远不释放。下次启动会因 `is_profile_dir_in_use` 误报
/// "被占用" 或 Chromium 启动等待锁导致 GUI 卡在"分析课程中..."。
///
/// 安全前提:ego-lite 的 profile 不在此路径(它在 `~/Library/Application Support/Citro Labs/ego lite/`),
/// 误清只会让我们自己 profile 重新登录,不会影响其他浏览器。
///
/// SingletonLock 在 macOS/Linux 上是 symlink → "hostname-PID";Windows 是文件。
/// 我们用 `kill -0 PID` 探测进程是否仍存活:不存活则三件套全删。
pub fn cleanup_stale_singleton_locks(dir: &std::path::Path) {
    let lock = dir.join("SingletonLock");
    if !lock.exists() {
        return;
    }

    // 读 symlink target 或文件内容,提取末尾 PID
    let target = std::fs::read_link(&lock)
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
        .or_else(|| std::fs::read_to_string(&lock).ok());

    let Some(target) = target else { return };

    let pid: i32 = match target
        .trim()
        .rsplit('-')
        .next()
        .and_then(|s| s.parse().ok())
    {
        Some(p) => p,
        None => return, // 解析失败 → 保守不清,留给 is_profile_dir_in_use 拦截
    };

    // kill -0:不真杀,只探测。exit 0 = 进程存在,非0 = 进程已死。
    let alive = std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    if !alive {
        let _ = std::fs::remove_file(dir.join("SingletonLock"));
        let _ = std::fs::remove_file(dir.join("SingletonCookie"));
        let _ = std::fs::remove_file(dir.join("SingletonSocket"));
        info!(
            target: "drission",
            "清理孤儿 Chrome 留下的 SingletonLock (PID {} 已死)",
            pid
        );
    }
}

/// 登录状态细粒度分类。SPA 检测常见 3 种情况,GUI 需区分提示:
/// - `LoggedIn`        找到 `data.user_info.user_id`
/// - `SessionExpired`  cookie 存在但服务端识别失败 (Code:2506 "当前用户不存在"),需重新扫码
/// - `NotLoggedIn`     user_info 为 null,从未在该浏览器登录过
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginStatus {
    LoggedIn,
    SessionExpired,
    NotLoggedIn,
}

/// macOS: 从 ego-lite 的 SQLite cookies 数据库读取并解密 vip.tulingpyton.cn 的 cookies,
/// 然后用 reqwest 直接调 user_info API。
///
/// 历程 (2026-08-01):
///   1.0 AppleScript `execute javascript` + 同步 XHR → 失败 (`missing value`,ego-lite 字典无此命令)
///   2.0 AppleScript `execute javascript "document.cookie"` + reqwest → 失败 (同上 execute javascript 不可用)
///   3.0 直接读 SQLite + Keychain AES-GCM 解密 + reqwest ← 当前方案,完全不靠 AppleScript 注入
///
/// Chromium 80+ cookies 加密:
///   Keychain "ego safe storage" entry 存密码(2026-08-01 实测,小写)
///   PBKDF2-HMAC-SHA1(password, "saltysalt", 1003, 16 bytes) 派生 AES 密钥
///   v10 格式: "v10" (3) + nonce (12) + ciphertext + tag (16),AES-128-GCM
#[cfg(target_os = "macos")]
async fn is_logged_in_via_ego_lite() -> LoginStatus {
    let cookies = match decrypt_ego_lite_cookies_for_vip() {
        Ok(c) => c,
        Err(e) => {
            warn!(target: "drission", "ego-lite cookie 提取失败: {}", e);
            return LoginStatus::NotLoggedIn;
        }
    };

    info!(target: "drission", "ego-lite 拿到 cookies (前 200): {}",
          cookies.chars().take(200).collect::<String>());

    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            warn!(target: "drission", "reqwest 初始化失败: {}", e);
            return LoginStatus::NotLoggedIn;
        }
    };

    let resp = match client
        .post("https://vip.tulingpyton.cn/xe.micro_page.common.public.data.get/1.0.0")
        .header("Content-Type", "application/json")
        .header("User-Agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
        .header("Cookie", &cookies)
        .header("Origin", "https://vip.tulingpyton.cn")
        .header("Referer", "https://vip.tulingpyton.cn/")
        // 请求体 `Modules` 字段名(首字母大写)匹配服务端校验错误信息
        // `Key: 'GetPublicDataReq.Modules' Error:Field validation for 'Modules' failed on the 'required' tag`,
        // 即 Go struct 字段名(无 json tag 时的默认序列化)。最小请求:只问 user_info,
        // 够判断登录态(LoggedIn/SessionExpired/NotLoggedIn),不浪费服务端计算其他模块。
        //
        // 2026-08-01 之前这里是 `{"type":"pc"}`,漏 Modules 字段 → 服务端返回
        // `code:-1` (校验失败) → 函数退化成 NotLoggedIn → 触发 Drission fallback (~30 秒)。
        // 修好后 ego-lite 路径能直接复用用户已登录的会话,无需启动 headless Chrome。
        //
        // 字段名/格式若推测错 → 仍是 code:-1 → 自动 fallback 到 Drission,不会回归。
        .body(r#"{"type":"pc","Modules":["user_info"]}"#)
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            warn!(target: "drission", "user_info API 请求失败: {}", e);
            return LoginStatus::NotLoggedIn;
        }
    };

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    info!(target: "drission", "user_info API 响应: status={} body 前 200: {}",
          status, body.chars().take(200).collect::<String>());

    let json: serde_json::Value = match serde_json::from_str(&body) {
        Ok(j) => j,
        Err(e) => {
            warn!(target: "drission", "user_info API 响应解析失败: {} (raw 前 100: {})",
                  e, body.chars().take(100).collect::<String>());
            return LoginStatus::NotLoggedIn;
        }
    };

    let msg = json.get("msg").and_then(|v| v.as_str()).unwrap_or("");
    if msg.contains("Code:2506") || msg.contains("当前用户不存在") {
        warn!(target: "drission", "ego-lite 登录已过期 (Code:2506)");
        // 顺手清掉项目自建 profile 里的旧 cookie(用户在 ego-lite 已失效,我们 profile 里的 cookie 大概率也失效;
        // 否则下次 fallback 启动 Drission 还会再报 Code:2506,提示用户重复扫码)
        clear_stale_tulingpyton_cookies(&default_profile_dir());
        return LoginStatus::SessionExpired;
    }

    if let Some(ui) = json.get("data").and_then(|d| d.get("user_info")) {
        if !ui.is_null() {
            if let Some(uid) = ui.get("user_id").and_then(|v| v.as_str()) {
                if !uid.is_empty() {
                    info!(target: "drission", "✓ ego-lite 已登录 (user_id={})", uid);
                    return LoginStatus::LoggedIn;
                }
            }
        }
    }
    LoginStatus::NotLoggedIn
}

/// ego-lite cookie 解密结果的进程内缓存有效期(秒)。
///
/// 取一个短 TTL 而不是「进程期不变」:用户重新扫码登录后,旧 cookie 会在
/// TTL 内继续被使用 —— 60s 足够覆盖一个批次的解析窗口,又不至于让
/// 「登录了但还是用旧 cookie」持续到重启。
const EGO_LITE_COOKIE_CACHE_TTL_SECS: u64 = 60;

/// ego-lite cookie 解密缓存条目:`(取回时刻, Cookies 库指纹, 原始条目列表)`。
#[cfg(target_os = "macos")]
type EgoCookieCache =
    std::sync::Mutex<Option<(std::time::Instant, u64, Vec<(String, String, String)>)>>;

/// ego-lite cookie 解密缓存。
///
/// 只缓存**成功**的结果 —— 失败通常是「ego-lite 没装 / 没登录过」,
/// 让用户登录后重试就该重新算,不该被负缓存挡住。
#[cfg(target_os = "macos")]
static EGO_LITE_COOKIE_CACHE: std::sync::OnceLock<EgoCookieCache> = std::sync::OnceLock::new();

/// 从 ego-lite 的 Cookies SQLite 数据库读 tulingpyton.cn 相关 cookies,
/// (库路径按 `Local State → profile.last_used` 发现在用的 profile,见 [`ego_lite_cookies_db_in`]),
/// 用 Keychain "ego safe storage" 派生 AES-128-GCM 密钥解密,返回 (host, name, value) 元组列表。
/// 共享底层,供 [`decrypt_ego_lite_cookies_for_vip`] 和
/// [`decrypt_ego_lite_cookies_for_host`] 两个包装函数使用。
///
/// **带进程内缓存** —— 解密一次的成本是:spawn `security` 子进程读 Keychain
/// (2026-10-30 实测 30-40ms)+ PBKDF2 1003 轮 + 打开 SQLite 解密全部 cookie。
/// 旧实现在每个调用点都重算一遍,批量解析 N 条课节 = N 次 Keychain 访问
/// (N 次可能弹权限授权窗)。缓存把 N 次降到 1 次。
///
/// 缓存的是**原始条目列表**(不过滤 host):过滤逻辑是纯内存操作,很便宜;
/// 真正贵的是解密那一步,所有 host 共享。
#[cfg(target_os = "macos")]
fn decrypt_ego_lite_cookies_raw() -> anyhow::Result<Vec<(String, String, String)>> {
    let cache = EGO_LITE_COOKIE_CACHE.get_or_init(|| std::sync::Mutex::new(None));
    // 指纹取自 Cookies 库本身:用户在 ego-lite 重新登录 → SQLite 被重写 →
    // 指纹变 → 缓存立即失效。缺库时用 0,让 uncached 实现去报那条清楚的错误。
    let fingerprint = ego_lite_cookies_db()
        .map(|db| cookies_db_fingerprint(&db))
        .unwrap_or(0);
    cached_with_ttl(
        cache,
        std::time::Duration::from_secs(EGO_LITE_COOKIE_CACHE_TTL_SECS),
        fingerprint,
        decrypt_ego_lite_cookies_raw_uncached,
    )
}

/// 带 TTL 的单值缓存 —— 把「命中」与「过期重算」拆成可单测的纯逻辑。
///
/// 抽成泛型是为了能注入**计数函数**:单测断言「TTL 内调用 N 次只真的算 1 次」。
/// 缓存很容易写成一个永远命中或永远不命中的空壳,而这两种错误**都不会让
/// 编译失败**,只有计数断言能抓住。
///
/// `compute` 取 `Fn` 而非 `FnOnce` 是为了测试能多次调用同一个闭包;
/// 实现内部每次只调它一次。
///
/// `fingerprint` 是数据源的「身份」:TTL 未到但指纹变了 ⇒ 必须重算。
/// 这是给「用户在 ego-lite 重新登录」准备的 —— 用户不会等满 60 秒再点重试。
fn cached_with_ttl<T: Clone>(
    cache: &std::sync::Mutex<Option<(std::time::Instant, u64, T)>>,
    ttl: std::time::Duration,
    fingerprint: u64,
    compute: impl Fn() -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    {
        let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, fp, value)) = guard.as_ref() {
            if at.elapsed() < ttl && *fp == fingerprint {
                return Ok(value.clone());
            }
        }
    }
    let value = compute()?;
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some((std::time::Instant::now(), fingerprint, value.clone()));
    Ok(value)
}

/// ego-lite Cookies 库的路径:**按 Local State 记录的在用 profile 找**,不写死 `Default/`。
///
/// 为什么必须发现而不是写死:ego-lite 支持多账号(`Profile 2` / `Profile 3` …),
/// 用户真正登录的那份在 `Profile N/Cookies` 里,`Default` 目录可能压根不存在。
/// 写死时该文件缺失 ⇒ 本函数上游 bail ⇒ `is_logged_in` 退化成 `NotLoggedIn`
/// ⇒ 回退到 Drission 那份旧 cookie ⇒ 服务端回 Code:2506 ⇒ 用户看到
/// 「登录已过期」,而他在 ego-lite 里重新扫码**怎么扫都修不好**
/// (程序读的根本不是他登录的那个 profile)。
///
/// 只在启动检查时调用一次,所以不加缓存。
#[cfg(any(target_os = "macos", test))]
fn ego_lite_cookies_db_in(base: &std::path::Path) -> Option<std::path::PathBuf> {
    // 1. Chromium 的权威口径:Local State → profile.last_used
    if let Ok(raw) = std::fs::read_to_string(base.join("Local State")) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(used) = json.pointer("/profile/last_used").and_then(|v| v.as_str()) {
                let db = base.join(used).join("Cookies");
                if db.is_file() {
                    return Some(db);
                }
            }
        }
    }
    // 2. 退路:任何 profile 下有 Cookies,取最近写入的那个
    let mut best: Option<(std::time::SystemTime, std::path::PathBuf)> = None;
    if let Ok(entries) = std::fs::read_dir(base) {
        for entry in entries.flatten() {
            let db = entry.path().join("Cookies");
            let Ok(mtime) = db.metadata().and_then(|m| m.modified()) else {
                continue;
            };
            let newer = match &best {
                Some((t, _)) => mtime > *t,
                None => true,
            };
            if newer {
                best = Some((mtime, db));
            }
        }
    }
    if let Some((_, db)) = best {
        return Some(db);
    }
    // 3. 最后的退路:老布局 Default/Cookies
    let db = base.join("Default").join("Cookies");
    db.is_file().then_some(db)
}

/// 上面那份的 HOME 包装。见 [`ego_lite_cookies_db_in`]。
#[cfg(target_os = "macos")]
fn ego_lite_cookies_db() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME")?;
    let base =
        std::path::PathBuf::from(home).join("Library/Application Support/Citro Labs/ego lite");
    ego_lite_cookies_db_in(&base)
}

/// Cookies 库的「身份指纹」:主库与 WAL 的 mtime + 大小。
///
/// 用作缓存键的一部分:用户在 ego-lite 里重新登录 ⇒ SQLite 被重写 ⇒ 指纹变
/// ⇒ 缓存立刻失效。只靠 TTL 的话,重登后最多 60 秒仍会用旧 cookie,
/// 表现出来就是「刚扫码完点重试还是说过期」。
#[cfg(any(target_os = "macos", test))]
fn cookies_db_fingerprint(db: &std::path::Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let mut wal = db.as_os_str().to_os_string();
    wal.push("-wal");
    for path in [db.to_path_buf(), std::path::PathBuf::from(wal)] {
        match path.metadata() {
            Ok(m) => {
                m.modified().ok().hash(&mut hasher);
                m.len().hash(&mut hasher);
            }
            // 文件不存在也要占位,否则「WAL 刚被删」与「WAL 没变」撞成同一个指纹
            Err(_) => 0u8.hash(&mut hasher),
        }
    }
    hasher.finish()
}

/// 解密 ego-lite cookie 的**未缓存**实现。见 [`decrypt_ego_lite_cookies_raw`]。
#[cfg(target_os = "macos")]
fn decrypt_ego_lite_cookies_raw_uncached() -> anyhow::Result<Vec<(String, String, String)>> {
    use rusqlite::Connection;

    // 1. ego-lite Cookies 库(发现在用 profile,不写死 Default/)
    let cookies_db = ego_lite_cookies_db().ok_or_else(|| {
        anyhow!(
            "ego-lite Cookies 库不存在:profile 下找不到任何 Cookies(用户可能从未在 ego-lite 登录)"
        )
    })?;

    // 2. Keychain 密码 (2026-08-01 实测: ego-lite 在 Keychain 注册的 service
    //    名是 "ego safe storage" (小写),不是 Chromium 默认的 "Chrome Safe Storage"
    //    也不是 ProductName "ego lite" + " Safe Storage" 的拼接)。
    let kc_out = std::process::Command::new("security")
        .args(["find-generic-password", "-s", "ego safe storage", "-w"])
        .output()
        .map_err(|e| anyhow!("security 命令失败: {e}"))?;
    if !kc_out.status.success() {
        anyhow::bail!(
            "Keychain 'ego safe storage' 读取失败 (用户可能从未在 ego-lite 登录,或拒绝 Terminal 访问 Keychain): {}",
            String::from_utf8_lossy(&kc_out.stderr)
        );
    }
    let password = String::from_utf8_lossy(&kc_out.stdout).trim().to_string();
    if password.is_empty() {
        anyhow::bail!("Keychain 'ego safe storage' 密码为空 (用户可能从未在 ego-lite 登录过)");
    }

    // 3. 派生 AES-128 key + 解析 v10 格式
    //    2026-08-01 Python 实测 (最终正确版):
    //      key = PBKDF2-HMAC-SHA1(Keychain_pw_utf8, salt=b"saltysalt", iter=1003, dklen=16)
    //      cookies v10 = "v10" (3) + IV (16 bytes 随机) + ciphertext (AES-128-CBC + PKCS7)
    //    跳过 v10 prefix 后前 16 字节是 IV,后面才是真正的密文。
    use pbkdf2::pbkdf2_hmac;
    use sha1::Sha1;
    let mut key = [0u8; 16];
    pbkdf2_hmac::<Sha1>(password.as_bytes(), b"saltysalt", 1003, &mut key);
    info!(target: "drission", "Keychain 密码: len={} → PBKDF2 key_hex={}",
          password.len(), key.iter().map(|b| format!("{:02x}", b)).collect::<String>());

    // 4. 读 SQLite cookies
    let conn =
        Connection::open(&cookies_db).map_err(|e| anyhow!("打开 Cookies SQLite 失败: {e}"))?;
    let mut stmt = conn
        .prepare(
            // 2026-09-14 扩展: SHANHU/万字 SaaS 接入 — 加 rexxi.cn / wanzibook.com /
            // tenwiseacademy.cn 3 域 (BUG-D 调查中 cookies=0 暴露 camoufox 流程不顺畅,
            // 用户决定走 ego-lite, 见 MEMORY.md:bug-d-isolation-and-cookies-zero).
            // 复用现有 LIKE '%xxx%' substring 风格, 不重构 helper 签名.
            "SELECT name, value, encrypted_value, host_key, expires_utc \
         FROM cookies WHERE host_key LIKE '%tulingpyton%' OR host_key LIKE '%ego-lite%' \
           OR host_key LIKE '%rexxi%' OR host_key LIKE '%wanzibook%' OR host_key LIKE '%tenwiseacademy%'",
        )
        .map_err(|e| anyhow!("SQL 准备失败: {e}"))?;

    let now_unix = chrono::Utc::now().timestamp();
    let mut entries: Vec<(String, String, String)> = Vec::new();
    let mut rows = stmt.query([]).map_err(|e| anyhow!("SQL 查询失败: {e}"))?;
    while let Some(row) = rows.next().map_err(|e| anyhow!("SQL next: {e}"))? {
        let name: String = row.get(0).unwrap_or_default();
        let plain_value: String = row.get(1).unwrap_or_default();
        let encrypted_value: Vec<u8> = row.get(2).unwrap_or_default();
        let host_key: String = row.get(3).unwrap_or_default();
        let expires_utc: i64 = row.get(4).unwrap_or(0);

        if expires_utc > 0 {
            let expires_unix = expires_utc / 1_000_000 - 11_644_473_600;
            if expires_unix < now_unix {
                continue;
            }
        }

        // 解密 v10 (AES-128-CBC + PKCS7, IV 在 cookie 里)
        let value: String = if !encrypted_value.is_empty() {
            let total = encrypted_value.len();
            if total < 3 + 16 + 16 || &encrypted_value[0..3] != b"v10" {
                continue;
            }
            let iv: [u8; 16] = encrypted_value[3..19]
                .try_into()
                .map_err(|_| anyhow!("IV 长度异常"))?;
            let ct = &encrypted_value[19..];
            if !ct.len().is_multiple_of(16) {
                continue;
            }
            use aes::cipher::generic_array::GenericArray;
            use aes::cipher::{BlockDecrypt, KeyInit};
            let cipher = aes::Aes128::new_from_slice(&key)
                .map_err(|e| anyhow!("AES key 初始化失败: {e}"))?;
            let mut prev = iv;
            let mut out = Vec::with_capacity(ct.len());
            for chunk in ct.as_chunks::<16>().0 {
                let original_ct: [u8; 16] = *chunk;
                let mut ga = GenericArray::clone_from_slice(chunk);
                cipher.decrypt_block(&mut ga);
                let mut plain: [u8; 16] = ga.into();
                for (o, p) in plain.iter_mut().zip(prev.iter()) {
                    *o ^= *p;
                }
                prev = original_ct;
                out.extend_from_slice(&plain);
            }
            // PKCS7 unpad
            let pad = match out.last() {
                Some(&b) if (1..=16).contains(&b) => b as usize,
                _ => continue,
            };
            if pad > out.len() || pad + 16 > out.len() {
                continue;
            }
            // Chromium 在 plaintext 前面加 16 字节随机 salt(2026-08-01 Python 实测)
            // — 跳过前 16 字节,然后 unpad
            out.drain(..16);
            out.truncate(out.len() - pad);
            String::from_utf8_lossy(&out).into_owned()
        } else {
            plain_value
        };
        if value.is_empty() || name.is_empty() {
            continue;
        }

        entries.push((host_key, name, value));
    }

    if entries.is_empty() {
        anyhow::bail!("ego-lite 找到 0 个 tulingpyton cookies (CBC 解密全失败,检查算法或过期)");
    }
    info!(target: "drission", "ego-lite 解密出 {} 个 cookies", entries.len());
    Ok(entries)
}

/// 取全部 tulingpyton/ego-lite cookies(不做 host 过滤),用于登录态检测 user_info API。
#[cfg(target_os = "macos")]
fn decrypt_ego_lite_cookies_for_vip() -> anyhow::Result<String> {
    let entries = decrypt_ego_lite_cookies_raw()?;
    Ok(entries
        .into_iter()
        .map(|(_, n, v)| format!("{n}={v}"))
        .collect::<Vec<_>>()
        .join("; "))
}

/// 按 target_host + allowed_roots 过滤 cookies(浏览器行为:对目标 host 只发送匹配 host_key 的 cookies),
/// 用于 host-sensitive API 调用如 `_alive/api/get_lookback_list`。否则全 host 的 cookie
/// 会触发服务端 400 (2026-08-29 实测 ego-lite 36 条 cookie 全发,vip.tulingpyton.cn 返回 400)。
///
/// **参数语义**:
/// - `target_host`:本次请求要发往的主机(如 `vip.tulingpyton.cn`)
/// - `allowed_roots`:目标平台全部根域(如 `["tulingpyton.cn", "xiaoeknow.com"]`)。
///   浏览器对同根域下的 cookie 会一起发出,跨根域则不带。漏配会导致跨域请求丢 cookie,
///   进而 CDN 403 / API 400(2026-08-29 实测漏掉 `.tulingpyton.cn` 子域 cookie,xet.tech CDN 返回 403)。
///
/// **示例**:小鹅通 = `&["tulingpyton.cn", "xiaoeknow.com"]`,
/// 智学云 = `&["zhixueyun.com", "e.189.cn", "mylearning.cn"]`(后者用于天翼 OAuth 链路)。
#[cfg(target_os = "macos")]
pub(crate) fn decrypt_ego_lite_cookies_for_host(
    target_host: &str,
    allowed_roots: &[&str],
) -> anyhow::Result<String> {
    let entries = decrypt_ego_lite_cookies_raw()?;
    let suffix = format!(".{target_host}");
    let mut seen = std::collections::HashSet::new();
    let mut parts = Vec::new();
    for (host, name, value) in entries {
        // target_host 子域匹配(支持 `vip.X` 形式去掉 vip. 后再比)
        let trim_vip_suffix = format!(".{}", target_host.trim_start_matches("vip."));
        let host_matches_target = host == target_host
            || host == suffix
            || host.ends_with(&suffix)
            || host.ends_with(&trim_vip_suffix);
        // allowed_roots 全域匹配(每个 root 都支持精确 + 子域两种形式)
        let host_matches_root = allowed_roots.iter().any(|root| {
            let root_dotted = format!(".{root}");
            host == *root || host == root_dotted || host.ends_with(&root_dotted)
        });
        if !host_matches_target && !host_matches_root
            || name.is_empty()
            || value.is_empty()
            || !seen.insert(name.clone())
        {
            continue;
        }
        parts.push(format!("{name}={value}"));
    }
    if parts.is_empty() {
        anyhow::bail!("ego-lite 未找到匹配 {target_host} 的 cookies");
    }
    Ok(parts.join("; "))
}

/// (2026-08-29 新增)ego-lite 解密 → 智学云 Bearer token(authorization cookie 的 value)。
///
/// **host 链路**(OAuth 全链路):
/// - `.zhixueyun.com` —— 智学云主站
/// - `.e.189.cn` —— 天翼账号 (open.e.189.cn)
/// - `.mylearning.cn` —— mylearning SSO bridge
///
/// **使用场景**:`ZhiXueYunResolver::get_token()` 第 5 级 fallback,
/// 用户用 ego-lite 扫码登录一次,后续直接复用 SQLite 解密。
#[cfg(target_os = "macos")]
pub(crate) fn decrypt_ego_lite_authorization_for_zhixueyun() -> Option<String> {
    let entries = decrypt_ego_lite_cookies_raw().ok()?;
    for (host, name, value) in entries {
        let is_zxy_host = host == ".zhixueyun.com"
            || host.ends_with(".zhixueyun.com")
            || host == ".e.189.cn"
            || host.ends_with(".e.189.cn")
            || host == ".mylearning.cn"
            || host.ends_with(".mylearning.cn");
        if is_zxy_host && name == "authorization" && value.starts_with("Bearer__") {
            return Some(value.trim_start_matches("Bearer__").to_string());
        }
    }
    None
}

/// 轻量级登录态检测:优先级
/// 1. **macOS + ego-lite**:AppleScript 注入同步 XHR,直接复用用户已登录的 ego-lite 会话
///    (cookie 加密密钥 = ego-lite 的 Keychain entry,自动一致)
/// 2. **fallback** (非 macOS / ego-lite 未开):Drission headless + 项目自建 profile
///
/// 旧方案 (Drission 启动浏览器) 的根本问题 (2026-08-01 复盘):
///   跨浏览器 cookie 加密密钥不匹配。macOS Chromium 系用 Keychain entry
///   "<ProductName> Safe Storage" 加密 cookies:ego-lite (Citro Labs fork)
///   ProductName="ego lite" → "ego lite Safe Storage"。Drission 自带 Chromium
///   ProductName 另算 → 解密失败 → 服务端收到空 cookie → Code:2506。
///   即使用户在 ego-lite 登录态完好,Drission 也读不出 cookies。
///   改用 AppleScript 直接在 ego-lite 里发请求,完全避开密钥不匹配问题。
pub async fn is_logged_in(url: &str) -> LoginStatus {
    // macOS 优先:AppleScript + ego-lite(用户在系统浏览器已登录)
    #[cfg(target_os = "macos")]
    {
        match is_logged_in_via_ego_lite().await {
            LoginStatus::LoggedIn => return LoginStatus::LoggedIn,
            LoginStatus::SessionExpired => return LoginStatus::SessionExpired,
            LoginStatus::NotLoggedIn => {
                // ego-lite 未开/无 window/JS 注入失败 — fallback 到 Drission
                warn!(target: "drission", "ego-lite 检测失败 (未开/无 window),fallback 到 Drission");
            }
        }
    }

    let profile = default_profile_dir();
    log_candidate_profiles();
    info!(target: "drission", "is_logged_in (Drission fallback): 检测 {} (profile={:?})", url, profile);

    // 多 URL 兜底: 课程 URL → 首页。任何一路拿到 user_info 都算登录。
    // SPA 不同页触发 user_info API 时机不一致,只测一个 URL 容易假阴性。
    let mut urls = vec![url.to_string()];
    let homepage = "https://vip.tulingpyton.cn";
    if !urls.iter().any(|u| u == homepage) {
        urls.push(homepage.to_string());
    }

    for (i, probe_url) in urls.iter().enumerate() {
        info!(target: "drission", "is_logged_in: 第 {}/{} 路探测 {}",
              i + 1, urls.len(), probe_url);
        let status = check_login_at(profile.clone(), probe_url).await;
        match status {
            LoginStatus::LoggedIn => return LoginStatus::LoggedIn,
            LoginStatus::SessionExpired => {
                // 任何一路拿到过期信号 → 立即返回过期 (无需继续探)
                return LoginStatus::SessionExpired;
            }
            LoginStatus::NotLoggedIn => continue,
        }
    }
    warn!(
        target: "drission",
        "is_logged_in: {} 路探测全部 NotLoggedIn (URL={url}, profile={profile:?})\n  → 用户从未在该浏览器登录 / headless Chrome 无法读 profile cookies / SPA 未触发 user_info API",
        urls.len()
    );
    LoginStatus::NotLoggedIn
}

/// 清理项目自建 profile 中所有 `*.tulingpyton.cn` 失效 cookies。
///
/// 仅清理 `~/Library/Caches/com.xvd.x-video-downloader/tulingpyton_profile`(我们自己的数据),
/// **不**碰 ego-lite 的 profile(第三方 app 的数据,改了等于污染别人)。
///
/// 触发时机:服务端响应 `Code:2506` / "当前用户不存在" 时 → 这些 cookie 已失效,
/// 留着只会让下次启动又触发一次 Code:2506 误报,用户每次都被提示"重新扫码"。
///
/// 返回实际删除的 row 数(0 表示 profile 不存在 / SQLite 暂时被 Chrome 句柄锁住)。
/// 锁住时**不重试** — 下次 `is_logged_in` 会自然再试一次(`browser.quit()` 之后通常锁已释放)。
fn clear_stale_tulingpyton_cookies(profile_dir: &std::path::Path) -> usize {
    use rusqlite::Connection;

    let cookies_db = profile_dir.join("Default").join("Cookies");
    if !cookies_db.exists() {
        return 0;
    }

    let conn = match Connection::open(&cookies_db) {
        Ok(c) => c,
        Err(e) => {
            // 通常是 Chrome 句柄还没释放(刚刚 `browser.quit()`),下次调用会重试
            warn!(target: "drission", "  ✗ 打开 Cookies SQLite 失败 (跳过本次清理): {e}");
            return 0;
        }
    };

    // WAL checkpoint:把 WAL 强制 truncate 掉,确保 Chrome 下次启动读到的是我们改完的 main DB
    // (否则 WAL replay 会把我们 DELETE 的行"还原"回来)
    let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");

    match conn.execute(
        "DELETE FROM cookies WHERE host_key LIKE '%tulingpyton.cn'",
        [],
    ) {
        Ok(n) => {
            info!(target: "drission", "  ✓ 清理 {} 个失效 tulingpyton cookies ({:?})",
                  n, cookies_db);
            n
        }
        Err(e) => {
            warn!(target: "drission", "  ✗ DELETE tulingpyton cookies 失败: {e}");
            0
        }
    }
}

/// 单 URL 探测:启动 headless Chrome → 导航 → 拦 common.public.data.get → 分类登录状态
async fn check_login_at(profile: PathBuf, url: &str) -> LoginStatus {
    use drission::cdp::{ChromiumBrowser, ChromiumOptions};

    let opts = ChromiumOptions::new()
        .headless(true)
        .user_data_dir(profile.clone())
        .window_size(1280, 800)
        .add_arg("--mute-audio");
    let browser = match ChromiumBrowser::launch(opts).await {
        Ok(b) => b,
        Err(e) => {
            warn!(target: "drission", "  浏览器启动失败 ({e}) — 可能 profile 被占用/锁住");
            return LoginStatus::NotLoggedIn;
        }
    };
    let tab = match browser.new_tab(None).await {
        Ok(t) => t,
        Err(e) => {
            warn!(target: "drission", "  new_tab 失败 ({e})");
            let _ = browser.quit().await;
            return LoginStatus::NotLoggedIn;
        }
    };
    let listen = tab.listen();
    if let Err(e) = listen.start(&["common.public.data.get"]).await {
        warn!(target: "drission", "  监听启动失败 ({e})");
        let _ = browser.quit().await;
        return LoginStatus::NotLoggedIn;
    }
    if let Err(e) = tab.get(url).await {
        warn!(target: "drission", "  导航到 {url} 失败 ({e})");
    }
    let _ = tab
        .wait()
        .network_idle(1.0, Some(Duration::from_secs(15)))
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    // 关键: 等够久收 API 响应(之前 5s 太短,实际需要 ~10s 等 SPA 渲染+fetch)
    let packets = listen
        .wait_count(50, Some(Duration::from_secs(15)))
        .await
        .unwrap_or_default();
    let _ = listen.stop().await;
    let _ = browser.quit().await;

    info!(target: "drission", "  拦截到 {} 个 common.public.data.get 响应", packets.len());

    for (idx, p) in packets.iter().enumerate() {
        let Some(j) = p.json() else { continue };
        // 诊断:首个 packet body 预览(看 user_info 是 null / 过期 / 缺字段)
        if idx == 0 {
            let body = p.response.body.as_str();
            let preview: String = body.chars().take(400).collect();
            info!(target: "drission", "  [packet #0 preview] {}", preview);
        }
        // 优先识别 SessionExpired (服务端 msg 含 Code:2506 / 当前用户不存在)
        // 这种 cookie 仍然在 profile 里,但服务端已拒绝识别 → 必须重新扫码
        let msg = j.get("msg").and_then(|v| v.as_str()).unwrap_or("");
        if msg.contains("当前用户不存在") || msg.contains("Code:2506") {
            warn!(target: "drission", "  登录已过期 ✗ (Code:2506 当前用户不存在) — cookie 还在但服务端不识别");
            // 顺手清掉本地 profile 里的失效 cookies,否则下次启动又会重复一次 Code:2506 误报。
            // `browser.quit()` 在前面已 await,SQLite 锁通常已释放;若仍锁住则跳过,下次 is_logged_in 会重试。
            clear_stale_tulingpyton_cookies(&profile);
            return LoginStatus::SessionExpired;
        }
        if let Some(ui) = j.get("data").and_then(|d| d.get("user_info")) {
            if !ui.is_null() && ui.get("user_id").and_then(|v| v.as_str()).is_some() {
                info!(target: "drission", "  已登录 ✓ (user_id={:?})",
                      ui.get("user_id").and_then(|v| v.as_str()));
                return LoginStatus::LoggedIn;
            }
        }
    }
    LoginStatus::NotLoggedIn
}

/// 诊断:列出 Application Support 下所有 candidate profile,帮助定位 ego-lite 实际路径
fn log_candidate_profiles() {
    #[cfg(target_os = "macos")]
    {
        use std::path::Path;
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            let app_support = home.join("Library").join("Application Support");
            info!(target: "drission", "is_logged_in 诊断: 扫描 {:?}", app_support);
            if let Ok(entries) = std::fs::read_dir(&app_support) {
                let mut found = Vec::new();
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let lower = name.to_lowercase();
                    // 过滤 Chromium-based / ego / Chrome 相关目录
                    if lower.contains("ego")
                        || lower.contains("chrome")
                        || lower.contains("chromium")
                        || lower.contains("citrolabs")
                    {
                        found.push(format!(
                            "{name}  ({})",
                            if entry.path().exists() {
                                "exists"
                            } else {
                                "missing"
                            }
                        ));
                    }
                }
                if found.is_empty() {
                    info!(target: "drission", "  未找到 ego/chrome/citrolabs 相关 profile");
                } else {
                    for f in &found {
                        info!(target: "drission", "  {}", f);
                    }
                }
            }
        }
        let _ = Path::new("");
    }
    #[cfg(not(target_os = "macos"))]
    {
        info!(target: "drission", "is_logged_in 诊断: 非 macOS,跳过 profile 扫描");
    }
}

/// 启动浏览器让用户登录小鹅通。
/// - macOS + ego-lite 已开 → AppleScript 打开 ego-lite 让用户在熟悉的环境扫码登录
///   (避免 Drission headed 的 Keychain 加密密钥不匹配问题)
/// - 其他平台 → Drission headed Chrome + 项目自建 profile
///
/// GUI 在捕获 "需要登录" 错误后调用此函数。
pub async fn open_login_window(url: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        return open_login_window_via_ego_lite(url).await;
    }
    #[cfg(not(target_os = "macos"))]
    {
        return open_login_window_via_drission(url).await;
    }
}

/// macOS: AppleScript 打开 ego-lite 让用户扫码登录小鹅通。
/// 不做任何 polling — 用户在熟悉的浏览器手动登录,关闭/切换 tab 后 is_logged_in
/// 自然能查到。
#[cfg(target_os = "macos")]
async fn open_login_window_via_ego_lite(url: &str) -> Result<()> {
    use std::process::Command;

    info!("打开 ego-lite 让用户登录小鹅通 (url={})", url);

    let script = format!(
        r#"tell application "ego lite"
            activate
            open location "{url}"
        end tell"#,
        url = url.replace('\\', "\\\\").replace('"', "\\\"")
    );

    Command::new("osascript")
        .arg("-e")
        .arg(&script)
        .output()
        .map_err(|e| anyhow!("osascript 失败: {e}"))?;

    info!("ego-lite 已打开,等待用户在小鹅通登录...");
    Ok(())
}

/// 非 macOS / 无 ego-lite:Drission headed + 项目自建 profile(2026-08-01 旧方案)。
/// Keychain 加密密钥一致性:headed 写入与 headless 检测共享同一 profile → 同 key 解密。
#[cfg(not(target_os = "macos"))]
async fn open_login_window_via_drission(url: &str) -> Result<()> {
    use drission::cdp::{ChromiumBrowser, ChromiumOptions};
    use std::time::Duration;

    let profile = default_profile_dir();
    info!(
        "打开 Drission headed Chrome 让用户登录小鹅通 (profile={:?})",
        profile
    );

    let opts = ChromiumOptions::new()
        .headless(false)
        .user_data_dir(profile)
        .window_size(1280, 800)
        .add_arg("--no-first-run");
    let browser = ChromiumBrowser::launch(opts)
        .await
        .map_err(|e| anyhow!("Drission headed 启动失败: {e}"))?;
    let tab = browser
        .new_tab(Some(url))
        .await
        .map_err(|e| anyhow!("new_tab 失败: {e}"))?;

    let listen = tab.listen();
    let _ = listen.start(&["common.public.data.get"]).await;
    let _ = tab.get(url).await;

    let mut logged_in = false;
    for i in 0..36 {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let packets = listen
            .wait_count(50, Some(Duration::from_millis(500)))
            .await
            .unwrap_or_default();
        for p in &packets {
            if let Some(j) = p.json() {
                if let Some(ui) = j.get("data").and_then(|d| d.get("user_info")) {
                    let uid = ui
                        .get("user_id")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty());
                    if !ui.is_null() && uid.is_some() {
                        info!("检测到登录成功 (user_id={:?})", uid);
                        logged_in = true;
                        break;
                    }
                }
            }
        }
        if logged_in {
            break;
        }
        if i % 6 == 5 {
            warn!("已等待 {} 秒还未检测到登录,继续等...", (i + 1) * 5);
        }
    }
    let _ = listen.stop().await;
    let _ = browser.quit().await;

    if logged_in {
        info!("用户登录完成,headed 浏览器已关闭");
    } else {
        warn!("180s 内未检测到登录成功,headed 浏览器已关闭 (用户可能未完成扫码)");
    }
    Ok(())
}

/// 纯 Rust CDP 客户端,`fetch` 返回与 `ScraplingClient` 同形的 `ScraplingResponse`,
/// 便于 `TulingPythonResolver` 零改动切换。
pub struct DrissionClient {
    config: DrissionConfig,
}

impl DrissionClient {
    pub fn new() -> Result<Self> {
        Self::with_config(DrissionConfig::default())
    }

    pub fn with_config(config: DrissionConfig) -> Result<Self> {
        Ok(Self { config })
    }

    /// 拦截页面网络响应,等价 `ScraplingClient::fetch`。
    ///
    /// 通过 `user_data_dir` 持久 profile 复用登录态;监听 m3u8 与课程列表 API;
    /// 关闭站点隔离以捕获 iframe(小鹅通播放器)内的 m3u8 请求。
    pub async fn fetch(&self, url: &str) -> Result<ScraplingResponse> {
        info!("Drission CDP 拦截: {}", url);

        let mut opts = ChromiumOptions::new()
            .headless(self.config.headless)
            .stealth(true)
            .window_size(1280, 800)
            .add_arg("--mute-audio")
            // 允许无用户手势自动播放,让播放器起播加载 m3u8
            .add_arg("--autoplay-policy=no-user-gesture-required")
            // 小鹅通播放器在 iframe,关闭站点隔离让 m3u8 请求可被监听抓到
            .add_arg("--disable-features=IsolateOrigins,site-per-process");
        if let Some(ref dir) = self.config.user_data_dir {
            opts = opts.user_data_dir(dir.clone());
            // 启动前先清孤儿 Chrome 留下的 SingletonLock,避免 launch 等待或失败
            cleanup_stale_singleton_locks(dir);
        }

        let browser = ChromiumBrowser::launch(opts)
            .await
            .map_err(|e| anyhow!("启动浏览器失败: {e}"))?;

        // 无论拦截成功与否都关闭浏览器
        let response = self.capture(&browser, url).await;
        let _ = browser.quit().await;
        response
    }

    async fn capture(&self, browser: &ChromiumBrowser, url: &str) -> Result<ScraplingResponse> {
        let tab = browser
            .new_tab(None)
            .await
            .map_err(|e| anyhow!("新建标签失败: {e}"))?;

        // 导航前开监听(URL 子串过滤,等价旧 patchright handle_response 的 URL 判断)
        let listen = tab.listen();
        listen
            .start(&["m3u8", COURSE_API])
            .await
            .map_err(|e| anyhow!("开启监听失败: {e}"))?;

        let idle_timeout = Duration::from_secs(self.config.timeout_secs.min(30));

        // 导航(等 Page load)+ 显式 networkidle(对齐 patchright wait_until="networkidle")
        let _ = tab.get(url).await;
        let _ = tab.wait().network_idle(1.0, Some(idle_timeout)).await;
        // 留时间给播放器起播
        tokio::time::sleep(Duration::from_secs(3)).await;

        // 课节/视频页(headless 没真实点击)需要主动触发 play:
        //   1. 找 video 元素调 .play()(部分浏览器允许 programmatic play)
        //   2. 找"播放"按钮(文字/aria-label/className)点一下
        // 课程列表页无 video 元素,JS 静默 no-op,不污染。
        let _ = tab
            .run_js(
                r#"
                (() => {
                    const v = document.querySelector('video');
                    if (v) { try { v.muted = true; v.play(); } catch(e) {} }
                    document.querySelectorAll('button, [role=button], .play, .video-play').forEach(b => {
                        const t = (b.textContent || '') + '|' + (b.className || '') + '|' + (b.getAttribute('aria-label') || '');
                        if (/play|播放|开始/.test(t)) { try { b.click(); } catch(e) {} }
                    });
                    return !!v;
                })()
                "#,
            )
            .await;
        // 等播放器发起 m3u8 请求
        tokio::time::sleep(Duration::from_secs(5)).await;

        // 抽干缓冲(patchright 是 push 流,这里是 pull 缓冲,语义等价)
        let packets = listen
            .wait_count(500, Some(Duration::from_secs(15)))
            .await
            .unwrap_or_default();

        // 拆解:body 已由库自动 fetch(Network.getResponseBody),无需手动 .text()
        //
        // 同一页面可能同时触发多个含 data.list 的 xe.* 响应(例:课程详情页同时含
        // `xe.micro_page.pc.course_nav.get`(合集导航,项是 p_xxx 含自身)和
        // `xe.course.business_go.column.items.get`(真实课节列表,项是 l_xxx)。
        // 选错源会陷入"递归展开合集树"的死循环,所以优先选含 l_* 项的响应。
        let mut m3u8_urls = Vec::new();
        let mut course_list: Option<serde_json::Value> = None;
        let mut nav_fallback: Option<serde_json::Value> = None;
        for p in &packets {
            let url_lower = p.url.to_lowercase();
            if url_lower.contains("m3u8") && !m3u8_urls.contains(&p.url) {
                m3u8_urls.push(p.url.clone());
            }
            if url_lower.contains(COURSE_API) && p.method != "OPTIONS" {
                let Some(j) = p.json() else { continue };
                let Some(list) = j
                    .get("data")
                    .and_then(|d| d.get("list"))
                    .and_then(|l| l.as_array())
                else {
                    continue;
                };
                // 含 l_* 项 → 真课节,优先采用
                let has_live_item = list.iter().any(|item| {
                    item.get("id")
                        .or_else(|| item.get("resource_id"))
                        .or_else(|| item.get("spu_id"))
                        .and_then(|v| v.as_str())
                        .map(|s| s.starts_with("l_"))
                        .unwrap_or(false)
                });
                if has_live_item {
                    course_list = Some(j);
                    // 不 break:继续扫剩余 packet,看是否有 m3u8 同 packet 命中
                    // (本场景下 m3u8 来自 live_pc 页,与此 page 解耦,跳过)
                } else if nav_fallback.is_none() {
                    nav_fallback = Some(j);
                }
            }
        }
        if course_list.is_none() {
            course_list = nav_fallback;
        }

        // 翻页:column.items.get/2.0.0 单页 20 项,total > 20 时需要后续页(2026-07-31
        // 实测 25 项课,page_index=2 才拉满;fixture tuling_column_items_real 27 项同情形)。
        // 在浏览器上下文里 fire-and-forget 调后续页,listen 会继续捕获。
        if let Some(ref mut cl) = course_list {
            let (total, page_size) = read_total_and_page_size(cl);
            if total > page_size {
                if let Some((column_id, app_id)) = extract_pagination_params(cl, url) {
                    let total_pages = total.div_ceil(page_size);
                    let js = build_pagination_js(&column_id, &app_id, page_size, total_pages);
                    info!(
                        "Drission 翻页:column_id={} total={} page_size={} pages=2..{}",
                        column_id, total, page_size, total_pages
                    );
                    let _ = tab.run_js(&js).await;
                    // 等后续页响应落袋(每页 ~1s,留 3s/页 余量)
                    let wait_secs = ((total_pages - 1) as u64 * 2 + 3).min(20);
                    tokio::time::sleep(Duration::from_secs(wait_secs)).await;
                    let more_packets = listen
                        .wait_count(200, Some(Duration::from_secs(5)))
                        .await
                        .unwrap_or_default();
                    merge_paginated_items(cl, &more_packets, page_size);
                } else {
                    warn!("Drission 翻页失败:无法从响应/URL 提取 column_id");
                }
            }
        }
        let _ = listen.stop().await;

        let html = tab.html().await.unwrap_or_default();
        if m3u8_urls.is_empty() {
            warn!("Drission 未拦截到 m3u8");
        } else {
            info!("Drission 拦截到 {} 个 m3u8", m3u8_urls.len());
        }

        Ok(ScraplingResponse {
            html,
            url: url.to_string(),
            status: 200,
            error: None,
            m3u8_urls,
            course_list,
        })
    }
}

impl Default for DrissionClient {
    fn default() -> Self {
        Self::new().expect("DrissionClient 初始化失败")
    }
}

/// 从 course_list 响应里读 total 和 page_size。total 字段名两套:`total`(旧) / `total_count`(新)。
fn read_total_and_page_size(course_list: &serde_json::Value) -> (usize, usize) {
    let data = course_list.get("data");
    let total = data
        .and_then(|d| d.get("total").or_else(|| d.get("total_count")))
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    let page_size = data
        .and_then(|d| d.get("list"))
        .and_then(|l| l.as_array())
        .map(|a| a.len())
        .filter(|n| *n > 0)
        .unwrap_or(20);
    (total, page_size)
}

/// 从首条 item 提取 (column_id, app_id)。column_id 优先取 item.jump_url 的 pro_id,
/// fallback 到父 URL 的 product_id。app_id 直接读 item.app_id。
fn extract_pagination_params(
    course_list: &serde_json::Value,
    parent_url: &str,
) -> Option<(String, String)> {
    let first = course_list.get("data")?.get("list")?.as_array()?.first()?;
    let jump = first.get("jump_url").and_then(|v| v.as_str()).unwrap_or("");
    let app_id = first
        .get("app_id")
        .and_then(|v| v.as_str())
        .unwrap_or("appssry6rs71641")
        .to_string();
    // column_id from jump_url (pro_id=) or parent URL (product_id=)
    let column_id = find_id_in_url(jump, "pro_id=")
        .or_else(|| find_id_in_url(parent_url, "product_id="))
        .or_else(|| find_id_in_url(parent_url, "pro_id="))?;
    Some((column_id, app_id))
}

fn find_id_in_url(url: &str, key: &str) -> Option<String> {
    let idx = url.find(key)?;
    let after = &url[idx + key.len()..];
    let end = after.find(['&', '#']).unwrap_or(after.len());
    let val = &after[..end];
    if val.starts_with("p_") {
        Some(val.to_string())
    } else {
        None
    }
}

/// 生成翻页 JS:在浏览器 fetch 后续页,触发 listen 捕获。
/// `page_size` 是首条响应里 list 的长度(通常 20,API 实际接受的最大值)。
fn build_pagination_js(
    column_id: &str,
    app_id: &str,
    page_size: usize,
    total_pages: usize,
) -> String {
    format!(
        r#"
        (async () => {{
            const API = 'https://vip.tulingpyton.cn/xe.course.business_go.column.items.get/2.0.0';
            const CID = {column_id:?};
            const PS = {page_size};
            const APP = {app_id:?};
            for (let p = 2; p <= {total_pages}; p++) {{
                try {{
                    await fetch(API, {{
                        method: 'POST',
                        headers: {{ 'Content-Type': 'application/json' }},
                        body: JSON.stringify({{
                            column_id: CID,
                            page_index: p,
                            page_size: PS,
                            content_app_id: APP,
                            sort: 'desc'
                        }})
                    }});
                }} catch (e) {{ /* swallow,next page still tries */ }}
            }}
        }})()
        "#
    )
}

/// 把翻页响应的 data.list 合并到首条响应的 data.list。
/// 字段名差异:首条可能是 `total`,新页可能是 `total_count` → 统一保留首条的。
fn merge_paginated_items(
    course_list: &mut serde_json::Value,
    more_packets: &[drission::net::DataPacket],
    _expected_page_size: usize,
) {
    let Some(root_list) = course_list
        .get_mut("data")
        .and_then(|d| d.get_mut("list"))
        .and_then(|l| l.as_array_mut())
    else {
        return;
    };
    let mut added = 0usize;
    for p in more_packets {
        if !p.url.contains(COURSE_API) || p.method == "OPTIONS" {
            continue;
        }
        let Some(j) = p.json() else { continue };
        let Some(more_list) = j
            .get("data")
            .and_then(|d| d.get("list"))
            .and_then(|l| l.as_array())
        else {
            continue;
        };
        let before = root_list.len();
        root_list.extend(more_list.iter().cloned());
        added += root_list.len() - before;
    }
    if added > 0 {
        info!(
            "Drission 翻页合并:新增 {added} 项,合计 {} 项",
            root_list.len()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ego-lite cookie 缓存的行为契约(2026-10-30 提速)。
    ///
    /// 这三条断言是**能红的**:把缓存读去掉 / 把 TTL 判断写反 / 把失败也缓存,
    /// 至少一条会失败。缓存写错不会让编译失败,只有计数断言能抓住。
    mod cookie_cache {
        use super::super::cached_with_ttl;

        /// 与 `EGO_LITE_COOKIE_CACHE` 同形:`(取回时刻, 指纹, 值)`。
        type Cache<T> = Mutex<Option<(std::time::Instant, u64, T)>>;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Mutex;
        use std::time::Duration;

        /// TTL 内必须只真的算一次 —— 缓存写空就退化成 N 次 Keychain 访问。
        #[test]
        fn cache_hit_avoids_recompute() {
            let cache: Cache<String> = Mutex::new(None);
            let calls = AtomicUsize::new(0);
            let compute = || {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok::<_, anyhow::Error>("cookie".to_string())
            };
            assert_eq!(
                cached_with_ttl(&cache, Duration::from_secs(60), 0, compute).unwrap(),
                "cookie"
            );
            assert_eq!(
                cached_with_ttl(&cache, Duration::from_secs(60), 0, compute).unwrap(),
                "cookie"
            );
            assert_eq!(
                calls.load(Ordering::SeqCst),
                1,
                "TTL 内第二次调用必须命中缓存,不该再算一次"
            );
        }

        /// TTL 过期必须重算 —— 否则改了 cookie 也不生效。
        #[test]
        fn expired_cache_recomputes() {
            let cache: Cache<String> = Mutex::new(None);
            let calls = AtomicUsize::new(0);
            let compute = || {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok::<_, anyhow::Error>("cookie".to_string())
            };
            cached_with_ttl(&cache, Duration::from_millis(0), 0, compute).unwrap();
            cached_with_ttl(&cache, Duration::from_millis(0), 0, compute).unwrap();
            assert_eq!(calls.load(Ordering::SeqCst), 2, "TTL=0 必须每次重算");
        }

        /// 失败**不能**被缓存 —— 否则用户登录后仍拿旧失败结果,永远起不来。
        ///
        /// 断言的是**行为**(失败后重试能成功)而不是实现细节(调用次数):
        /// 如果有人把缓存类型改成能存错误,这次调用会返回缓存里的 Err,
        /// 断言立刻红。
        #[test]
        fn failure_is_not_cached() {
            let cache: Cache<String> = Mutex::new(None);
            let calls = AtomicUsize::new(0);
            let compute = || {
                if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                    Err::<String, anyhow::Error>(anyhow::anyhow!("boom"))
                } else {
                    Ok("cookie".to_string())
                }
            };
            assert!(
                cached_with_ttl(&cache, Duration::from_secs(60), 0, compute).is_err(),
                "首次调用应当失败"
            );
            assert_eq!(
                cached_with_ttl(&cache, Duration::from_secs(60), 0, compute).unwrap(),
                "cookie",
                "失败不该被缓存 —— 用户登录后重试必须能成功"
            );
        }

        /// 指纹变了就必须重算,即便 TTL 一秒都没过。
        ///
        /// 这是「用户刚扫码登录完就点重试」那条路:只认 TTL 的话最多有 60 秒
        /// 仍拿旧 cookie,用户看到的是「登录了还是说过期」。
        #[test]
        fn fingerprint_change_invalidates_cache() {
            let cache: Cache<String> = Mutex::new(None);
            let calls = AtomicUsize::new(0);
            let compute = || {
                let n = calls.fetch_add(1, Ordering::SeqCst);
                Ok::<_, anyhow::Error>(format!("cookie-{n}"))
            };
            let first = cached_with_ttl(&cache, Duration::from_secs(60), 111, compute).unwrap();
            // 同指纹 → 命中
            let hit = cached_with_ttl(&cache, Duration::from_secs(60), 111, compute).unwrap();
            assert_eq!(first, hit);
            assert_eq!(calls.load(Ordering::SeqCst), 1, "同指纹应当命中缓存");
            // 换指纹(用户重新登录,Cookies 库被重写)→ 必须重算
            let fresh = cached_with_ttl(&cache, Duration::from_secs(60), 222, compute).unwrap();
            assert_eq!(calls.load(Ordering::SeqCst), 2, "指纹变了必须重算");
            assert_ne!(first, fresh, "重算必须拿到新值,不能返回旧值");
        }
    }

    /// ego-lite 的 Cookies 库发现规则(多账号 profile)。
    ///
    /// 背景:用户真正的登录态在 `Profile 2/Cookies`,而 `Default/` 根本不存在。
    /// 写死 `Default` 会让上层退化成 NotLoggedIn → 回退 Drission 旧 cookie →
    /// 服务端 Code:2506。这三条锁住「发现」而不是「猜」。
    mod ego_lite_profile {
        use super::super::ego_lite_cookies_db_in;
        use std::fs;

        fn write(path: &std::path::Path, body: &str) {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        }

        /// Local State 说在用 Profile 2 ⇒ 必须取 Profile 2 的 Cookies(哪怕没有 Default)。
        #[test]
        fn follows_last_used_profile() {
            let dir = tempfile::tempdir().unwrap();
            let base = dir.path();
            write(
                &base.join("Local State"),
                r#"{"profile":{"last_used":"Profile 2","info_cache":{"Profile 2":{},"Profile 3":{}}}}"#,
            );
            write(&base.join("Profile 2/Cookies"), "db");
            write(&base.join("Profile 3/Cookies"), "db");

            let found = ego_lite_cookies_db_in(base).expect("应当找到 Profile 2 的 Cookies");
            assert_eq!(found, base.join("Profile 2/Cookies"));
        }

        /// 没有 Local State 时退路:取最近写入的那个 profile。
        #[test]
        fn falls_back_to_newest_cookies() {
            let dir = tempfile::tempdir().unwrap();
            let base = dir.path();
            write(&base.join("Profile 2/Cookies"), "db");
            std::thread::sleep(std::time::Duration::from_millis(20));
            write(&base.join("Profile 9/Cookies"), "db");

            let found = ego_lite_cookies_db_in(base).expect("应当找到某个 profile 的 Cookies");
            assert_eq!(
                found,
                base.join("Profile 9/Cookies"),
                "应取 mtime 最新的那份"
            );
        }

        /// 老布局(只有 Default/Cookies)仍然要能用 —— 别为了修新情况弄坏旧情况。
        #[test]
        fn falls_back_to_default_layout() {
            let dir = tempfile::tempdir().unwrap();
            let base = dir.path();
            write(&base.join("Default/Cookies"), "db");

            let found = ego_lite_cookies_db_in(base).expect("应当找到 Default/Cookies");
            assert_eq!(found, base.join("Default/Cookies"));
        }
    }

    #[test]
    fn test_default_config_has_persistent_profile() {
        let cfg = DrissionConfig::default();
        assert!(cfg.user_data_dir.is_some(), "默认应启用持久 profile");
        assert!(cfg.headless);
    }

    #[test]
    fn test_client_constructs_without_launching_browser() {
        // new() 只存配置,不启动浏览器,可在无 Chrome 环境下运行
        assert!(DrissionClient::new().is_ok());
    }

    #[test]
    fn test_profile_dir_returns_self_built_under_project_cache() {
        // 2026-08-01 第三次重构:不再优先复用系统浏览器 profile(跨浏览器 Keychain
        // 加密密钥不匹配,见 `default_profile_dir` 注释)。统一只返回项目自建目录。
        let dir = default_profile_dir();
        let s = dir.to_string_lossy();
        assert!(
            s.contains("tulingpyton_profile"),
            "default_profile_dir 必须返回项目自建路径 (含 tulingpyton_profile),实际: {dir:?}"
        );
    }

    /// 回归测试 (Code:2506 自动清理):
    /// `clear_stale_tulingpyton_cookies` 必须只删 `*.tulingpyton.cn` 相关 cookie,
    /// **不能**误伤其他域(否则把用户其他网站登录态也清了,等于 bug)。
    ///
    /// 2026-08-01:曾考虑过用 `host_key LIKE '%tulingpyton%'`,会误删 `nottulingpyton.com`
    /// 之类不相关域;改用 `LIKE '%tulingpyton.cn'` 后缀匹配才安全。
    #[test]
    fn clear_stale_tulingpyton_cookies_only_removes_target_host() {
        use rusqlite::Connection;

        let dir = tempfile::tempdir().expect("create tempdir");
        let default_dir = dir.path().join("Default");
        std::fs::create_dir_all(&default_dir).unwrap();
        let db_path = default_dir.join("Cookies");

        // 准备一个最小 Chromium cookies schema (DELETE 谓词只用到 host_key,但其它列也加上
        // 以匹配真实 Chromium 表结构,避免未来 schema 严格化时炸)
        let conn = Connection::open(&db_path).expect("open SQLite");
        conn.execute_batch(
            r#"
            CREATE TABLE cookies (
                host_key TEXT NOT NULL,
                name TEXT,
                value TEXT,
                encrypted_value BLOB,
                expires_utc INTEGER
            );
            "#,
        )
        .expect("create table");

        // 5 行:3 个 tulingpyton 相关(应被删) + 2 个其他域(应保留)
        let rows: &[(&str, &str, &str)] = &[
            (".vip.tulingpyton.cn", "user_id", "u123"),
            ("vip.tulingpyton.cn", "session", "abc"),
            (".tulingpyton.cn", "sub_cookie", "xyz"),
            ("x.com", "tw_session", "should_keep_1"),
            // 反例:包含 `tulingpyton` 子串但不是 `.cn` 后缀 → 不应删
            ("nottulingpyton.com", "decoy", "must_keep_3"),
            ("github.com", "user_session", "must_keep_4"),
        ];
        for (host, name, value) in rows {
            conn.execute(
                "INSERT INTO cookies(host_key, name, value, encrypted_value, expires_utc) \
                 VALUES (?, ?, ?, ?, ?)",
                rusqlite::params![host, name, value, Vec::<u8>::new(), 0i64],
            )
            .expect("insert");
        }
        drop(conn);

        // 调清理函数
        let n = clear_stale_tulingpyton_cookies(dir.path());
        assert_eq!(
            n, 3,
            "应删除 3 个 tulingpyton.cn 相关 cookie (含子域),实际 {n}"
        );

        // 验证剩余行(只剩 3 个非目标域)
        let conn = Connection::open(&db_path).expect("reopen SQLite");
        let mut stmt = conn
            .prepare("SELECT host_key FROM cookies ORDER BY host_key, name")
            .unwrap();
        let hosts: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(
            hosts,
            vec![
                "github.com".to_string(),
                "nottulingpyton.com".to_string(),
                "x.com".to_string(),
            ],
            "应只保留非 tulingpyton.cn 的 cookie (含 decoy 反例)"
        );
    }

    /// 回归测试:profile 目录不存在时必须返回 0,不能 panic。
    #[test]
    fn clear_stale_tulingpyton_cookies_handles_missing_profile() {
        let dir = tempfile::tempdir().unwrap();
        // 不创建 Default/Cookies
        assert_eq!(clear_stale_tulingpyton_cookies(dir.path()), 0);
    }

    /// 回归测试:CDP 监听的 COURSE_API 子串必须能匹配小鹅通真实课节 API 的 URL,
    /// 否则 `course_list` 永远为 `None` → `list_collection` 返回空 → GUI 提示
    /// "未识别到课程条目"。
    ///
    /// 真实 endpoint 于 2026-07-28 通过 `integration_probe` 抓取
    /// (`https://vip.tulingpyton.cn/p/t_pc/course_pc_detail/column/p_6a05c4dae4b0694c5bc3237e`)
    /// 得到;fixture 测试只验证 `extract_video_list` 解析层,无法覆盖到 CDP 拦截层。
    #[test]
    fn course_api_substring_matches_real_tuling_course_endpoints() {
        let real_endpoints = [
            "https://vip.tulingpyton.cn/xe.course.business_go.column.items.get/2.0.0",
            "https://vip.tulingpyton.cn/xe.course.business.column.base_info.get/2.0.0",
            "https://vip.tulingpyton.cn/xe.course.business.core.info.get/2.0.0",
            "https://vip.tulingpyton.cn/micro_page/xe.micro_page.pc.course_nav.get/1.0.0?app_id=appssry6rs71641",
        ];
        for url in &real_endpoints {
            assert!(
                url.to_lowercase().contains(COURSE_API),
                "COURSE_API = {COURSE_API:?} must substring-match real endpoint {url}; \
                 otherwise CDP listener filters it out and course_list stays None."
            );
        }
    }

    /// 真实 E2E 回归:课程合集页(返回 5 个 chapter)→ 递归到每个 chapter → 聚合所有视频。
    /// 修复 COURSE_API 子串错字 + 字段别名(spu_id/title)后,应能拿到 ~23 个视频。
    ///
    /// **离线覆盖**:解析层在 `src/platform/tulingpython.rs::tests` 有完整覆盖
    /// (12 个 #[test],含 `parse_channel_items_p_subcourses_are_marked_for_recursion_only`
    /// 和 `parse_channel_items_live_replays_get_rewritten_jump_url` 两个基于 fixture 的 E2E)。
    /// 本测试只用于验证 Drission CDP 监听器能否拦截真实接口响应。
    ///
    /// 用法:
    ///   cargo test integration_course_pool -- --ignored --nocapture
    ///   COURSE_URL=https://... cargo test integration_course_pool -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "需真实浏览器 + 已登录 profile,会联网"]
    async fn integration_course_pool() {
        let _ = tracing_subscriber::fmt().try_init();
        let url = std::env::var("COURSE_URL").unwrap_or_else(|_| {
            "https://vip.tulingpyton.cn/p/t_pc/course_pc_detail/column/p_69e86659e4b0694c5bb4b923?product_id=p_69e86659e4b0694c5bb4b923".to_string()
        });

        println!("\n========== COURSE POOL E2E (recursive list_collection) ==========");
        println!("URL: {url}");

        // 走真实的 list_collection:合集页返回 chapter,递归到每个 jump_url 拉视频
        use crate::platform::PlatformResolver;
        let resolver =
            crate::platform::TulingPythonResolver::new().expect("TulingPythonResolver 初始化失败");
        let entries = resolver
            .list_collection(&url)
            .await
            .expect("list_collection 失败");

        println!("聚合 {} 个视频条目:", entries.len());
        for (i, e) in entries.iter().take(10).enumerate() {
            println!("  [{:>2}] id={} name={}", i + 1, e.id, e.name);
        }
        if entries.len() > 10 {
            println!("  ... 还有 {} 个", entries.len() - 10);
        }
        // 按 id 前缀统计 l_/p_ 分布
        let live = entries.iter().filter(|e| e.id.starts_with("l_")).count();
        let sub_course = entries.iter().filter(|e| e.id.starts_with("p_")).count();
        println!("分布: 直播回放(l_)={live}  子课程/页(p_)={sub_course}");
        println!("==============================================================\n");

        assert!(
            entries.len() >= 20,
            "期望至少 20 个视频条目,实际 {} — fix 已回归?",
            entries.len()
        );
    }

    /// 诊断用:打印 course_nav.get 响应体的前 3000 字符,看 5 项里到底有什么
    /// (jump_url? 章节子课程? 还是实际视频?)
    ///
    /// 用法:
    ///   cargo test integration_diag_dump_course_nav -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "诊断用,需真实浏览器,会联网"]
    async fn integration_diag_dump_course_nav() {
        let _ = tracing_subscriber::fmt().try_init();
        let url = std::env::var("COURSE_URL").unwrap_or_else(|_| {
            "https://vip.tulingpyton.cn/p/t_pc/course_pc_detail/column/p_69e86659e4b0694c5bb4b923?product_id=p_69e86659e4b0694c5bb4b923".to_string()
        });

        use drission::cdp::{ChromiumBrowser, ChromiumOptions};
        use std::time::Duration;

        let opts = ChromiumOptions::new()
            .headless(true)
            .user_data_dir(default_profile_dir())
            .window_size(1280, 800)
            .add_arg("--mute-audio")
            .add_arg("--autoplay-policy=no-user-gesture-required")
            .add_arg("--disable-features=IsolateOrigins,site-per-process");
        let browser = ChromiumBrowser::launch(opts).await.expect("launch 失败");
        let tab = browser.new_tab(None).await.expect("new_tab 失败");
        let listen = tab.listen();
        listen.start(&["course_nav"]).await.expect("listen 失败");

        let _ = tab.get(&url).await;
        let _ = tab
            .wait()
            .network_idle(1.0, Some(Duration::from_secs(20)))
            .await;
        tokio::time::sleep(Duration::from_secs(3)).await;

        let _packets = listen
            .wait_count(100, Some(Duration::from_secs(5)))
            .await
            .unwrap_or_default();
        let _ = listen.stop().await;
        let _ = browser.quit().await;
        println!("==========================================\n");
    }

    /// 课节页深度诊断:打开 /v4/course/alive/l_xxx 或 /live_pc/pc/l_xxx,
    /// 注入 Network 监听捕获所有 m3u8/.ts 请求 + 主动调 video.play() / 点击播放器按钮,
    /// 打印 player 实际行为(URL pattern、headers、JS 状态)。
    ///
    /// 用法:
    ///   cargo test integration_diag_lesson_player -- --ignored --nocapture
    ///   LESSON_URL=https://...l_xxx  cargo test integration_diag_lesson_player -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "诊断用,需真实浏览器,会联网"]
    async fn integration_diag_lesson_player() {
        let _ = tracing_subscriber::fmt().try_init();
        let url = std::env::var("LESSON_URL").unwrap_or_else(|_| {
            "https://vip.tulingpyton.cn/v4/course/alive/l_6a33d37ee4b0694c351b977a?type=2&resource_type=4&resource_id=l_6a33d37ee4b0694c351b977a&app_id=appssry6rs71641&pro_id=p_6981db02e4b0694c5bb0b781&conduit_id=p_6981db02e4b0694c5bb0b781&conduit_type=live_group".to_string()
        });

        use drission::cdp::{ChromiumBrowser, ChromiumOptions};
        use std::time::Duration;

        let opts = ChromiumOptions::new()
            .headless(true)
            .user_data_dir(default_profile_dir())
            .window_size(1280, 800)
            .add_arg("--mute-audio")
            .add_arg("--autoplay-policy=no-user-gesture-required")
            .add_arg("--disable-features=IsolateOrigins,site-per-process");
        let browser = ChromiumBrowser::launch(opts).await.expect("launch 失败");
        let tab = browser.new_tab(None).await.expect("new_tab 失败");
        let listen = tab.listen();
        listen
            .start(&[
                "m3u8",
                ".ts",
                ".flv",
                "alive",
                "play_url",
                "pull_url",
                "hls",
                "column.items",
                "common.public",
            ])
            .await
            .expect("listen 失败");

        println!("\n========== LESSON PLAYER DIAG ==========");
        println!("URL: {url}");

        let _ = tab.get(&url).await;
        let _ = tab
            .wait()
            .network_idle(1.0, Some(Duration::from_secs(15)))
            .await;
        tokio::time::sleep(Duration::from_secs(3)).await;

        // 阶段 1: DOM 检查
        println!("\n--- 阶段 1: DOM 检查 ---");
        let dom_state = tab.run_js(
            r#"
            JSON.stringify({
                video_count: document.querySelectorAll('video').length,
                video_srcs: Array.from(document.querySelectorAll('video')).map(v => v.src || v.currentSrc),
                iframes: document.querySelectorAll('iframe').length,
                url: location.href,
                title: document.title
            })
            "#,
        ).await;
        println!(
            "{}",
            dom_state
                .ok()
                .and_then(|v| v.as_str().map(|s| s.to_string()))
                .unwrap_or_else(|| "no result".to_string())
        );

        // 阶段 2: 触发 play(4 种尝试)
        println!("\n--- 阶段 2: 触发 play ---");
        let _ = tab.run_js(
            r#"
            (() => {
                document.querySelectorAll('video').forEach(v => { try { v.muted = true; v.play(); } catch(e) {} });
                document.querySelectorAll('button, [role=button], [class*=play]').forEach(b => {
                    if (b.offsetParent === null) return;
                    const t = ((b.textContent || '') + '|' + (b.className || '')).toLowerCase();
                    if (/play|播放|开始|▶/.test(t)) { try { b.click(); } catch(e) {} }
                });
            })()
            "#,
        ).await;

        // 阶段 3: 等 8 秒收集视频流
        println!("\n--- 阶段 3: 等 8 秒收网络 ---");
        tokio::time::sleep(Duration::from_secs(8)).await;

        let packets = listen
            .wait_count(200, Some(Duration::from_secs(3)))
            .await
            .unwrap_or_default();
        let _ = listen.stop().await;

        let mut video_count = 0;
        for p in &packets {
            let u = p.url.to_lowercase();
            let is_video = u.contains("m3u8")
                || u.contains(".ts")
                || u.contains(".flv")
                || u.contains(".mp4")
                || u.contains("play_url")
                || u.contains("alive")
                || u.contains("pull_url");
            if is_video {
                video_count += 1;
                println!(
                    "  [{}] status={} body_len={} {}",
                    p.method,
                    p.response.status,
                    p.response.body.len(),
                    p.url
                );
                if u.contains("m3u8") || u.contains("play_url") {
                    let preview: String = p.response.body.chars().take(500).collect();
                    println!("      body 预览: {preview}");
                }
            }
        }
        println!("\n视频相关请求总数: {video_count}");

        for p in &packets {
            let u = p.url.to_lowercase();
            let kind = if u.contains("m3u8") || u.contains(".ts") || u.contains(".flv") {
                "VIDEO"
            } else if u.contains("play_url") || u.contains("alive") {
                "PLAYER_API"
            } else if u.contains("xe.") {
                "XE_API"
            } else if u.contains("vip.tulingpyton.cn") || u.contains("static") || u.contains("cos.")
            {
                "ASSET"
            } else {
                "OTHER"
            };
            println!(
                "  [{kind:12}] {p_method} {p_url}",
                kind = kind,
                p_method = p.method,
                p_url = p.url
            );
        }

        // 阶段 4: video 元素最终状态
        let final_state = tab
            .run_js(
                r#"
            JSON.stringify(Array.from(document.querySelectorAll('video')).map(v => ({
                src: v.src || v.currentSrc,
                paused: v.paused,
                readyState: v.readyState,
                duration: v.duration,
                networkState: v.networkState,
                error: v.error ? v.error.message : null
            })))
            "#,
            )
            .await;
        println!(
            "{}",
            final_state
                .ok()
                .and_then(|v| v.as_str().map(|s| s.to_string()))
                .unwrap_or_else(|| "no result".to_string())
        );

        let _ = browser.quit().await;
        println!("\n========== END DIAG ==========");
    }

    /// 端到端:单视频下载(完整 fetch → m3u8 → reqwest 下载 → 落盘 .mp4)
    ///
    /// 模式 A(默认,需要登录):
    ///   SINGLE_VIDEO_URL=https://.../l_xxx cargo test single_video_download_e2e -- --ignored --nocapture
    ///
    /// 模式 B(跳过 login,小鹅通 URL 也跑不通,但能看到 CDP flow):
    ///   BYPASS_LOGIN=1 SINGLE_VIDEO_URL=... cargo test single_video_download_e2e -- --ignored --nocapture
    ///
    /// 模式 C(完全跳过小鹅通,用公共测试 m3u8 验证 HLS 下载):
    ///   USE_PUBLIC_TEST=1 cargo test single_video_download_e2e -- --ignored --nocapture
    ///   (默认 URL: mux.dev 大象之梦公开测试流)
    #[tokio::test]
    #[ignore = "需真实浏览器,会联网"]
    async fn single_video_download_e2e() {
        let _ = tracing_subscriber::fmt().try_init();
        let use_public = std::env::var("USE_PUBLIC_TEST").is_ok();
        let bypass_login = std::env::var("BYPASS_LOGIN").is_ok();

        // 模式 C: 公共测试 m3u8 (验证 HLS 下载链路)
        if use_public {
            println!("\n========== SINGLE VIDEO DOWNLOAD E2E [模式 C: 公共测试] ==========");
            let test_url = std::env::var("SINGLE_VIDEO_URL").unwrap_or_else(|_| {
                "https://test-streams.mux.dev/x36xhzz/x36xhzz.m3u8".to_string()
            });
            println!("m3u8 URL: {test_url}");

            let client = reqwest::Client::builder()
                .user_agent("Mozilla/5.0")
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .unwrap();
            let resp = client.get(&test_url).send().await.expect("m3u8 GET 失败");
            let status = resp.status();
            let ct = resp.headers().get("content-type").cloned();
            let bytes = resp.bytes().await.unwrap_or_default();
            println!(
                "\nm3u8 GET: status={} content-type={:?} bytes={}",
                status,
                ct,
                bytes.len()
            );
            let head = String::from_utf8_lossy(&bytes[..bytes.len().min(800)]);
            println!("m3u8 前 800 字符:\n{head}");
            std::fs::write("/tmp/single_video_test.m3u8", &bytes).ok();
            println!("\n保存到: /tmp/single_video_test.m3u8");
            println!("==================================================");
            return;
        }

        // 模式 A/B: 小鹅通 URL
        let url = std::env::var("SINGLE_VIDEO_URL").unwrap_or_else(|_| {
            "https://vip.tulingpyton.cn/p/t_pc/course_pc_detail/column/p_6981db02e4b0694c5bb0b781?product_id=p_6981db02e4b0694c5bb0b781&resource_id=l_69de2160e4b0694c5baf5082".to_string()
        });

        if !bypass_login
            && super::is_logged_in("https://vip.tulingpyton.cn/").await
                != super::LoginStatus::LoggedIn
        {
            panic!("profile 未登录 → 请先在 GUI 里点 🔑 打开登录窗口 扫码登录\n(或设 BYPASS_LOGIN=1 跳过 login 检查)");
        }
        println!(
            "\n[模式 {}] login check 跳过={}",
            if bypass_login { "B" } else { "A" },
            bypass_login
        );

        use crate::platform::PlatformResolver;
        let resolver =
            crate::platform::TulingPythonResolver::new().expect("TulingPythonResolver 初始化失败");
        let info = match resolver.get_video_info(&url).await {
            Ok(i) => i,
            Err(e) => panic!("get_video_info 失败: {e:?}\n(URL 可能需要登录/真实课节页)"),
        };
        println!("\n========== SINGLE VIDEO DOWNLOAD E2E ==========");
        println!("URL: {url}");
        println!("m3u8 URL: {}", info.url);
        println!("title: {}", info.title);
        println!("strategy: {:?}", info.download_strategy);

        let client = reqwest::Client::builder()
            .user_agent("Mozilla/5.0")
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .unwrap();
        let resp = client.get(&info.url).send().await.expect("m3u8 GET 失败");
        let status = resp.status();
        let ct = resp.headers().get("content-type").cloned();
        let bytes = resp.bytes().await.unwrap_or_default();
        let is_m3u8 = info.url.contains(".m3u8")
            || ct
                .as_ref()
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .contains("mpegurl");
        println!(
            "\nm3u8 GET: status={} content-type={:?} bytes={} is_m3u8={}",
            status,
            ct,
            bytes.len(),
            is_m3u8
        );
        if !is_m3u8 {
            println!("⚠️ URL 不像 m3u8(签名 URL 通常带 ?token=xxx)");
        }
        if status.is_success() && bytes.len() > 100 {
            let head = String::from_utf8_lossy(&bytes[..bytes.len().min(500)]);
            println!("m3u8 前 500 字符:\n{head}");
        }

        let save_path = "/tmp/single_video_test.m3u8";
        std::fs::write(save_path, &bytes).ok();
        println!("\n保存到: {}", save_path);
        println!("================================================");
    }

    // 真实集成探测:需本机 Chrome/Chromium,会联网,默认不跑。
    // 用法:cargo test integration_probe --ignored --nocapture
    //       PROBE_URL=https://... cargo test integration_probe --ignored --nocapture
    #[tokio::test]
    #[ignore = "需真实浏览器,会联网"]
    async fn integration_probe() {
        let _ = tracing_subscriber::fmt().try_init();
        let url = std::env::var("PROBE_URL").unwrap_or_else(|_| {
            "https://vip.tulingpyton.cn/p/t_pc/live_pc/pc/l_69eb507ae4b0694c34ff3b91".to_string()
        });

        use drission::cdp::{ChromiumBrowser, ChromiumOptions};
        use std::time::Duration;

        let opts = ChromiumOptions::new()
            .headless(true)
            .user_data_dir(default_profile_dir())
            .window_size(1280, 800)
            .add_arg("--mute-audio")
            .add_arg("--autoplay-policy=no-user-gesture-required")
            .add_arg("--disable-features=IsolateOrigins,site-per-process");

        let browser = ChromiumBrowser::launch(opts).await.expect("launch 失败");
        let tab = browser.new_tab(None).await.expect("new_tab 失败");
        let listen = tab.listen();
        // 宽口径:捕获所有视频/直播相关请求用于诊断(生产 fetch 只盯 m3u8 + 课程 API)
        listen
            .start(&["m3u8", ".flv", ".mp4", "xe."])
            .await
            .expect("listen 失败");

        let _ = tab.get(&url).await;
        let _ = tab
            .wait()
            .network_idle(1.0, Some(Duration::from_secs(20)))
            .await;
        tokio::time::sleep(Duration::from_secs(8)).await;

        let packets = listen
            .wait_count(1000, Some(Duration::from_secs(10)))
            .await
            .unwrap_or_default();
        let _ = listen.stop().await;

        println!("\n========== PROBE RESULT ==========");
        println!("URL: {}", url);
        println!("捕获 {} 个匹配请求:", packets.len());
        for p in &packets {
            println!(
                "  [{}] status={} body_len={} {}",
                p.method,
                p.response.status,
                p.response.body.len(),
                p.url
            );
            // 打印小鹅通 API 的响应体(都很小),用于判断直播/课程状态
            if p.url.contains("xe.") && p.response.body.len() < 6000 && !p.response.body.is_empty()
            {
                println!("      body: {}", p.response.body);
            }
        }
        let title = tab.title().await.unwrap_or_default();
        let html = tab.html().await.unwrap_or_default();
        let lower = html.to_lowercase();
        let looks_login = lower.contains("登录")
            || lower.contains("login")
            || lower.contains("请先登录")
            || lower.contains("扫码登录");
        println!("title: {}", title);
        println!("html len: {}", html.len());
        println!("疑似登录页: {}", looks_login);
        let preview: String = html.chars().take(1500).collect();
        println!(
            "--- html preview (前 1500 字符) ---\n{}\n--- end preview ---",
            preview
        );
        let _ = browser.quit().await;
    }

    /// 交互式登录 + 抓流:headless=false 弹出浏览器,用户在窗口登录后,
    /// 自动导航到直播页抓流。用于验证"登录态"是否解决 No permission。
    /// 用法:cargo test integration_login_and_capture -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "交互式:需用户在弹出浏览器窗口登录"]
    async fn integration_login_and_capture() {
        let _ = tracing_subscriber::fmt().try_init();
        let url = std::env::var("PROBE_URL").unwrap_or_else(|_| {
            "https://vip.tulingpyton.cn/p/t_pc/live_pc/pc/l_69eb507ae4b0694c34ff3b91".to_string()
        });

        use drission::cdp::{ChromiumBrowser, ChromiumOptions};
        use std::time::Duration;

        let opts = ChromiumOptions::new()
            .headless(false)
            .user_data_dir(default_profile_dir())
            .window_size(1280, 800)
            .add_arg("--mute-audio")
            .add_arg("--autoplay-policy=no-user-gesture-required")
            .add_arg("--disable-features=IsolateOrigins,site-per-process");

        let browser = ChromiumBrowser::launch(opts).await.expect("launch 失败");
        // 先开首页让用户登录
        let tab = browser
            .new_tab(Some("https://vip.tulingpyton.cn"))
            .await
            .expect("new_tab 失败");

        println!("\n========== 交互登录 ==========");
        println!("浏览器已打开 vip.tulingpyton.cn");
        println!(">>> 请在弹出的浏览器窗口登录你的小鹅通账号(扫码/账号密码)。 <<<");
        println!(">>> 登录后请确认能看到你的课程,然后等待。 <<<");
        println!(">>> 约 3 分钟后自动跳转到直播页开始抓流。 <<<");

        // 先开监听(覆盖稍后的直播页导航)
        let listen = tab.listen();
        let _ = listen
            .start(&[
                "m3u8", ".flv", ".mp4", "xe.alive", "pull_url", "play_url", "hls",
            ])
            .await;

        // 给用户 3 分钟登录
        tokio::time::sleep(Duration::from_secs(180)).await;

        println!("\n========== 登录等待结束,导航到直播页抓流 ==========");
        let _ = tab.get(&url).await;
        let _ = tab
            .wait()
            .network_idle(1.0, Some(Duration::from_secs(20)))
            .await;
        tokio::time::sleep(Duration::from_secs(8)).await;

        let packets = listen
            .wait_count(1000, Some(Duration::from_secs(15)))
            .await
            .unwrap_or_default();
        let _ = listen.stop().await;

        println!("\n========== 抓流结果 ==========");
        println!("捕获 {} 个匹配请求:", packets.len());
        let mut stream_found = false;
        for p in &packets {
            let is_stream =
                p.url.contains("m3u8") || p.url.contains(".flv") || p.url.contains(".mp4");
            if is_stream {
                stream_found = true;
            }
            println!(
                "  [{}] status={} body_len={} {}{}",
                p.method,
                p.response.status,
                p.response.body.len(),
                p.url,
                if is_stream { "  ← 视频流" } else { "" }
            );
            if (p.url.contains("alive") || is_stream)
                && p.response.body.len() < 6000
                && !p.response.body.is_empty()
            {
                println!("      body: {}", p.response.body);
            }
        }
        let title = tab.title().await.unwrap_or_default();
        println!("\ntitle: {}", title);
        println!("是否抓到视频流: {}", stream_found);
        let _ = browser.quit().await;
    }

    // ═══════ 翻页 helper 单元测试 ═══════

    #[test]
    fn read_total_and_page_size_handles_both_field_names() {
        // 旧端点用 `total`
        let v1 = serde_json::json!({ "data": { "list": [{"id": "a"}, {"id": "b"}], "total": 27 } });
        assert_eq!(read_total_and_page_size(&v1), (27, 2));
        // 新端点用 `total_count`
        let v2 = serde_json::json!({ "data": { "list": [{"id": "a"}], "total_count": 25 } });
        assert_eq!(read_total_and_page_size(&v2), (25, 1));
        // 空 list 兜底 page_size=20
        let v3 = serde_json::json!({ "data": { "list": [], "total": 5 } });
        assert_eq!(read_total_and_page_size(&v3), (5, 20));
        // 无 data 字段
        let v4 = serde_json::json!({});
        assert_eq!(read_total_and_page_size(&v4), (0, 20));
    }

    #[test]
    fn extract_pagination_params_reads_jump_url_or_fallback() {
        // 优先从首条 jump_url (pro_id=) 提取
        let v1 = serde_json::json!({
            "data": { "list": [{
                "app_id": "appssry6rs71641",
                "jump_url": "/v4/course/alive/l_x?pro_id=p_abc&conduit_id=p_abc"
            }]}
        });
        let (cid, app) = extract_pagination_params(&v1, "https://x.com/").unwrap();
        assert_eq!(cid, "p_abc");
        assert_eq!(app, "appssry6rs71641");
        // jump_url 缺失 → fallback 父 URL product_id
        let v2 = serde_json::json!({
            "data": { "list": [{ "app_id": "appssry6rs71641" }]}
        });
        let (cid, app) = extract_pagination_params(
            &v2,
            "https://vip.tulingpyton.cn/p/t_pc/course_pc_detail/column/p_xxx?product_id=p_yyy",
        )
        .unwrap();
        assert_eq!(cid, "p_yyy");
        assert_eq!(app, "appssry6rs71641");
        // app_id 缺失 → 默认值
        let v3 = serde_json::json!({
            "data": { "list": [{ "jump_url": "/x?pro_id=p_zzz" }]}
        });
        let (cid, app) = extract_pagination_params(&v3, "https://x.com/").unwrap();
        assert_eq!(cid, "p_zzz");
        assert_eq!(app, "appssry6rs71641");
        // 啥都拿不到
        let v4 = serde_json::json!({ "data": { "list": [] } });
        assert!(extract_pagination_params(&v4, "https://x.com/").is_none());
    }

    #[test]
    fn find_id_in_url_handles_query_and_fragment() {
        assert_eq!(
            find_id_in_url(
                "/v4/course/alive/l_x?pro_id=p_abc&conduit_id=p_abc",
                "pro_id="
            ),
            Some("p_abc".to_string())
        );
        assert_eq!(
            find_id_in_url("https://x.com/?product_id=p_zzz#section", "product_id="),
            Some("p_zzz".to_string())
        );
        // 非 p_ 开头忽略
        assert_eq!(
            find_id_in_url("https://x.com/?product_id=l_xxx", "product_id="),
            None
        );
        assert_eq!(find_id_in_url("https://x.com/foo", "product_id="), None);
    }

    #[test]
    fn build_pagination_js_emits_correct_fetch_calls() {
        let js = build_pagination_js("p_xxx", "appssry6rs71641", 20, 2);
        // JS 用变量 CID/PS/APP,值已 inline 在 const 声明
        assert!(js.contains("const CID = \"p_xxx\""));
        assert!(js.contains("const PS = 20"));
        assert!(js.contains("const APP = \"appssry6rs71641\""));
        assert!(js.contains("column_id: CID"));
        assert!(js.contains("page_size: PS"));
        assert!(js.contains("content_app_id: APP"));
        assert!(js.contains("sort: 'desc'"));
        assert!(js.contains("for (let p = 2; p <= 2; p++)")); // total_pages=2 → 只 p=2
                                                              // 关键 endpoint
        assert!(js.contains("xe.course.business_go.column.items.get/2.0.0"));
    }

    /// 诊断用 E2E: 直接调 is_logged_in,看 headless Chrome 是否真的读到 ego-lite profile 的 cookies。
    /// 用户报告"已用 ego-lite 登录却仍报需要登录",此测试隔离 GUI 流程直接验证 is_logged_in。
    ///
    /// 用法:
    ///   cargo test diag_is_logged_in_real_profile -- --ignored --nocapture 2>&1 | tee /tmp/iso.log
    ///   LOGIN_URL=https://...  cargo test diag_is_logged_in_real_profile -- --ignored --nocapture
    #[tokio::test]
    #[ignore = "诊断用:需真实已登录 profile,会联网"]
    async fn diag_is_logged_in_real_profile() {
        let _ = tracing_subscriber::fmt().try_init();
        let url = std::env::var("LOGIN_URL").unwrap_or_else(|_| {
            "https://vip.tulingpyton.cn/p/t_pc/course_pc_detail/column/p_69e86659e4b0694c5bb4b923?product_id=p_69e86659e4b0694c5bb4b923".to_string()
        });

        let profile = default_profile_dir();
        println!("\n========== IS_LOGGED_IN DIAG ==========");
        println!("URL:    {url}");
        println!("profile: {:?}", profile);
        println!("profile exists: {}", profile.exists());
        if profile.exists() {
            println!("profile contents (前 20 项):");
            if let Ok(entries) = std::fs::read_dir(&profile) {
                for (i, entry) in entries.flatten().take(20).enumerate() {
                    println!("  [{:2}] {:?}", i + 1, entry.file_name());
                }
            }
            // 检查 Default/Cookies 是否存在(关键 cookie 存储)
            let cookies_path = profile.join("Default").join("Cookies");
            let cookies_sqlite = profile.join("Default").join("Cookies-journal");
            println!("Default/Cookies exists: {}", cookies_path.exists());
            println!(
                "Default/Cookies-journal exists: {}",
                cookies_sqlite.exists()
            );
            if cookies_path.exists() {
                let meta = std::fs::metadata(&cookies_path);
                println!("Default/Cookies size: {:?}", meta.map(|m| m.len()));
            }
        }

        let result = super::is_logged_in(&url).await;
        println!("\n========== RESULT ==========");
        println!("is_logged_in({url}) = {result:?}");
        println!("=========================================\n");

        // 不 assert! — 此测试只是 dump 状态,让用户看到真实情况。
        // 如果 result = false 但用户报告已登录,看 dump 的 profile 内容能定位问题
        // (Cookies 不存在 → ego-lite 根本没登录小鹅通;Cookies 存在 → headless Chrome 版本不匹配读不到)
        let _ = result;
    }

    /// 诊断用:直接打 user_info API,验证 ego-lite 路径新请求体字段名(`Modules`)是否正确。
    /// 2026-08-01 旧 body `{"type":"pc"}` 服务端返回 `code:-1` (Field validation for 'Modules' failed)。
    /// 修成 `{"type":"pc","Modules":["user_info"]}` 后:
    ///   - 若 200 + code:0 → user_info 模块成功(可能 user_info 为 null 表示未登录,也可能返回用户数据)
    ///   - 若 200 + code:-1 仍报 Modules 错误 → 字段名/格式仍不对,需再调整
    ///   - 若 200 + Code:2506 → 字段名对了但 cookie 失效,符合预期
    ///
    /// 用法:
    ///   cargo test diag_ego_lite_modules_body -- --ignored --nocapture
    /// (需要 ego-lite 已登录过小鹅通,且已授权 Terminal 访问 Keychain)
    #[tokio::test]
    #[ignore = "诊断用:需 ego-lite 已登录态 + Keychain 访问,会联网"]
    async fn diag_ego_lite_modules_body() {
        let _ = tracing_subscriber::fmt().try_init();

        // 取 ego-lite cookies(复用 production 代码,保证字段名/解密算法一致)
        let cookies = match super::decrypt_ego_lite_cookies_for_vip() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("❌ 解密 ego-lite cookies 失败: {e}");
                return;
            }
        };
        println!("✓ 解密出 {} 字节 cookies", cookies.len());

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap();

        // 测两种候选 body,用户从输出能立刻看出哪个对
        for (label, body) in &[
            (
                "Modules(大写 M, 数组)",
                r#"{"type":"pc","Modules":["user_info"]}"#,
            ),
            (
                "modules(小写 m, 数组)",
                r#"{"type":"pc","modules":["user_info"]}"#,
            ),
        ] {
            println!("\n========== 试 body: {label} ==========");
            println!("body: {body}");
            match client
                .post("https://vip.tulingpyton.cn/xe.micro_page.common.public.data.get/1.0.0")
                .header("Content-Type", "application/json")
                .header("User-Agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
                .header("Cookie", &cookies)
                .header("Origin", "https://vip.tulingpyton.cn")
                .header("Referer", "https://vip.tulingpyton.cn/")
                .body(*body)
                .send()
                .await
            {
                Ok(resp) => {
                    let status = resp.status();
                    let text = resp.text().await.unwrap_or_default();
                    let preview: String = text.chars().take(400).collect();
                    println!("status: {status}");
                    println!("body 前 400: {preview}");
                    if text.contains("Field validation for 'Modules'") {
                        println!("❌ 此 body 仍报 Modules 校验失败 → 字段名不对");
                    } else if text.contains("Code:2506") || text.contains("当前用户不存在") {
                        println!("⚠️  body 字段名对了,但 cookie 已失效 (Code:2506) — 重新扫码后即可");
                    } else if text.contains("\"user_info\"") || text.contains("user_id") {
                        println!("✅  body 字段名对了,且服务端返回了 user_info 数据!");
                    } else {
                        println!("?  未知响应(可能正确,需看 body 内容判断)");
                    }
                }
                Err(e) => eprintln!("❌ 请求失败: {e}"),
            }
        }
    }
}
