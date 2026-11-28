# 2026-11-28 — trace 测试并行串线：真根因定位 + 测试态 thread-local 隔离 + session_id 碰撞修复

日期：2026-11-28
范围：`src/core/trace.rs` + `src/hls/downloader.rs`（测试代码为主）+ HANDOFF。

---

## 一、起因：Open Loops 里挂了两周多的那条

> **trace 测试并行串线** — owner: 引擎 · blocker: `X_VIDEOS_TRACE_DIR` + session 栈是**进程全局**，
> 而 `TraceStep::drop` 里 `tokio::spawn` 的写事件任务在**写的那一刻**才取 `current_session_id()`
> ⇒ 上个测试的残留任务会把自己的 step(hls_merge/sleep_step)写进下一个测试的 session 文件，
> `test_trace_step_raii` 断言 `lines[1]` 就炸(并行跑复现 1/423,单线程必过)

**这条描述的机制是错的**。2026-11-28 实查：

- `src/core/trace.rs` 里**根本没有 `tokio::spawn`**（全文件唯一一处 `spawn` 是注释里的 "给 tokio::spawn 的任务一点时间 flush"）；
- `TraceStep::drop` / `TraceStage::drop` 都是**同步** `write_event_to`，而且**早在构造时就绑定了 `self.session_id`**（2026-10-30 就改过了）⇒ "drop 时才读全局" 这条早就不成立。

真实机制是**更朴素的两件事**：

1. `X_VIDEOS_TRACE_DIR` 是**进程全局 env** ⇒ 并行用例互相改目录；
2. session 栈 `SESSIONS` 是**进程全局 Mutex** ⇒ 并行用例互相看到对方的 session。

⇒ 用例 A 开 session、用例 B 改 env、随后 A 的 `current_session_id()` 拿到 B 的 session
⇒ A 的事件写进 **B 的文件** ⇒ `test_trace_step_raii` 的 `lines[1]` 读到别人的 step。

这跟 `src/hls/downloader.rs:1220` 那段注释记的症状完全对上（"实测症状:`test_trace_step_raii`
读到 `hls_manifest` 而不是 `sleep_step`"）—— 那次只给 hls 用例补了 `#[serial]`,
**没解决"全局 env + 全局栈"这个根**,所以 11-13 又记了一条 open loop。

## 二、复现与验证口径

| 尝试 | 结果 |
|---|---|
| `cargo test --bins` × 5 | 全绿(423 passed)⇒ 复现率低,不是每次都撞 |
| `cargo test --bins` × 6(修后) | 全绿(**424 passed**,含新增用例) |
| `cargo test --bin x-video-downloader -- --test-threads=1` | 424 passed(仓的基线口径) |

⇒ **旧代码上复现不了**（1/423 级别的概率，5 次全绿）。
所以修法必须**自己造一个确定性回归用例**，而不是靠碰运气。

## 三、修法：只改测试构建，生产语义零变化

### 3.1 session 栈 → thread-local（仅 `cfg(test)`）

```rust
#[cfg(not(test))]
static SESSIONS: LazyLock<Mutex<Vec<TraceSessionState>>> = ...;   // 生产:原样

#[cfg(test)]
thread_local! {
    static TEST_SESSIONS: RefCell<Vec<TraceSessionState>> = ...;   // 测试:线程内私有
}
```

`with_sessions()` 按 cfg 分派：生产走原来的 `Mutex`（含 poison-tolerant），测试走 `RefCell`
（borrow 冲突会立刻炸，而不是静默等待）。

**为什么测试态线程隔离就够**：`cargo test` 每个用例一个线程；`#[tokio::test]` 默认
**current_thread** runtime ⇒ 用例体 + 用例内 `tokio::spawn` 的子任务**都在同一线程**
⇒ thread-local 不会让子任务"看不到"本用例的 session（不丢埋点）。

（**验证过**：tokio 的 `task_local!` **不会**继承到 `tokio::spawn` —— 实测
`PROBE_RESULT spawned=None`。所以"用 task_local 传 session id 给子任务"这条路不通，
线程隔离 + 显式绑定才是可行解。）

### 3.2 trace 目录 → thread-local 覆盖（仅 `cfg(test)`）

新增 `set_test_trace_dir(dir)`（`#[cfg(test)] pub`），`trace_root()` 优先读线程内覆盖，
再退 env var，再退默认目录。测试里 18 处
`std::env::set_var("X_VIDEOS_TRACE_DIR", &tmp)` 改成 `set_test_trace_dir(tmp.clone())`。

### 3.3 `write_event_to` 改走 `with_sessions`

原来直接摸 `SESSIONS.lock()` ⇒ 测试构建里那个 static 已被 cfg 掉 ⇒ 编译不过。
改成走 `with_sessions(...)`（测试=thread-local，生产=全局 Mutex），
`append_no_session_event` 的 fallback 顺带挪到锁外（它不碰 session 栈，无死锁风险）。

## 四、顺带挖出一个真 bug：session_id 会碰撞

新写的回归用例第一次跑就红了：

```
assertion `left != right` failed: 两个线程不应拿到同一个 session id
```

**根因**：`generate_session_id` 的"随机"部分完全由 `(nanos, ts_ms)` 推导，而 `nanos` 取自
`SystemTime::subsec_nanos()` —— **平台分辨率可能只有毫秒级** ⇒ **同一毫秒内开的两个 session
拿到同一个 id**。而 `trace_session_open` 对同名文件是 `.truncate(true)`
⇒ **后开的那个会把前一个的 NDJSON 清空**（事件丢失）。

这跟 11-09 那次「修 2026-11-09 丢 32 条历史」是同一类后果（历史文件被覆盖），只是发生在 trace 侧。

**修法**：掺一个进程内单调计数器 `SESSION_SEQ: AtomicU64` 进 hash mix ⇒ 同进程内 id 必然唯一
（id 格式、长度、前缀语义全不变，`eval_trace.py` 不受影响 —— 它只把 session_id 当不透明串）。

## 五、回归用例（能红，已实跑证明）

`src/core/trace.rs` → `test_trace_state_is_isolated_per_thread`：

- 两个线程各设各的 trace 目录、各开各的 session ⇒ 各自的 `trace_root()` 必须看到自己的目录、
  各自的 `current_session_id()` 必须是自己开的那个；
- **主线程**（没开过 session）`current_session_id()` 必须是空 ⇒ 栈没泄漏到别的线程。

**"能红"证明**：临时把 `with_sessions` / `trace_root` 的 cfg(test) 分支换回全局版
（脚本改 7 处 cfg 标记）后实跑：

```
panicked at src/core/trace.rs:1911: assertion `left == right` failed: 线程 A 的 trace 目录被别的线程改了
test result: FAILED. 0 passed; 1 failed
```

恢复隔离后：`test result: ok. 1 passed` ⇒ 用例确实咬得住契约。

## 六、坑

1. **旧 open loop 的机制描述是错的**（"drop 时读全局"、"tokio::spawn 的写事件任务"）——
   `trace.rs` 里压根没有 spawn，且 `TraceStep` 早在构造时绑定 session_id。
   定位问题先**查代码，别信上一轮的描述**。
2. `#[cfg]` 掉的 item 上的 `///` doc comment 在另一个 cfg 分支里会报
   "unused doc comment" ⇒ cfg'd 的 item 用 `//` 普通注释。
3. `thread_local!` 是宏调用，**item 位置不能挂 `///`**（同样报 unused doc comment）。
4. `RefCell` 版的 `with_sessions` 闭包里若嵌套调用 `with_sessions` 会 panic
   （全局 Mutex 版是死锁）—— 现有调用点无嵌套，已跑全量测试确认。
5. `cargo-mutants` **本机没装** ⇒ `bash scripts/mutation_smoke.sh smoke` 直接跳过（rc=0）。
   本轮"能红"证明用的是手工关隔离的方式，强度不低于变异测试。

## 七、验证

- `cargo test --bins` × 6（并行）: **424 passed / 0 failed / 12 ignored**
- `cargo test --bin x-video-downloader -- --test-threads=1`（仓基线口径）: 424 passed
- `cargo clippy --all-targets -- -D warnings`: 0 error 0 warning
- `cargo fmt --check`: clean
- 新增用例「能红」已实跑确认（见第五节）

## 八、产出

| 路径 | 内容 |
|---|---|
| `src/core/trace.rs` | `cfg(test)` thread-local 栈 + 目录;`write_event_to` 走 `with_sessions`;`generate_session_id` 加序号+进程号防碰撞;新增 `set_test_trace_dir` / `take_test_trace_dir` + `test_trace_state_is_isolated_per_thread` |
| `src/hls/downloader.rs` | 测试里 1 处 `set_var` → `set_test_trace_dir`;删掉遗留的 `remove_var` |
| `src/gui_dioxus/handlers.rs` | 测试的 `redirect_trace_dir` / `restore_trace_dir` 从 `std::env::set_var` 迁到 thread-local 覆盖 |
| `docs/dna/trace-schema.md` | 更正「session_id = ULID、字典序=时间序」的错误说法(与实现不符) |
| `HANDOFF.md` | 闭环该 open loop;基线 423 → 424 |

## 九、code-reviewer 复审（0 CRITICAL / 2 HIGH / 4 MEDIUM / 6 LOW）与处置

审的是「测试态隔离」这个改动本身(生产语义有没有被改坏)。结论:**设计站得住,没找到生产语义回归**,
但「修得对、修得不全」。逐条处置:

| 级别 | 问题 | 处置 |
|---|---|---|
| HIGH | `test_integration_4_fault_points` **另有**一个既存 flake(1/24 复现):`fetch_video_info_ok` 合成事件 duration 写死 20,而 RAII 实测也恰好 20 ⇒ **并列** ⇒ `sort_by_key` 稳定排序保留文件顺序 ⇒ top2 变成 `["download_one","fetch_video_info_ok"]` ⇒ 断言炸 | 把 RAII 的 sleep 由 20ms 提到 **50ms**(真实耗时与合成值不可能并列),断言同步改成 `>= 50`。**改断言/时序,不改实现** |
| HIGH | 两个 hls 测试(`test_max_concurrent_e2e_mock_server` / `test_aes_key_fetched_once…`)**不开 session、不设目录** ⇒ 事件落到 no-session fallback ⇒ 写进用户真实 trace 目录 `~/.local/share/x_videos-dowloads-trace/no-session/` —— **那是 perf 基线的采集源**(`install_perf_baseline.sh` 会把它拷进 baseline)⇒ 直接污染性能判决 | `cfg(test)` 下 `trace_root()` **绝不**回落到 `$HOME`,默认落临时目录;顺手删掉已被测试写脏的 `no-session/2026-11-28.ndjson`(1102 行,全是 `session_id:""` 的 hls_* 事件,零条真实事件) |
| MEDIUM | `gui_dioxus/handlers.rs` 的测试仍在用 `std::env::set_var` / `remove_var`(Unix 上 `set_var` **不是线程安全的**) | 迁到 thread-local 覆盖(`take_test_trace_dir` + `set_test_trace_dir`) |
| MEDIUM | hls 测试里遗留的 `std::env::remove_var("X_VIDEOS_TRACE_DIR")` —— 它从没拥有过这个全局变量,删掉会毁掉用户 shell 里的同名变量 | 删除该行 |
| MEDIUM | thread-local 栈把「跨线程丢事件」变成**静默**失败(落到 no-session fallback,best-effort 吞错) | `cfg(test)` 下 `write_event_to` 在「session_id 非空但本线程栈里找不到」时 `eprintln!` 一次(带 `AtomicBool` 去重) |
| MEDIUM | `generate_session_id` 只保证**进程内**唯一,而文件仍以 `truncate(true)` 打开 ⇒ 两个进程(GUI + CLI)撞 id 仍会互相清空 | id 掺进**进程号**;真正兜底是 `create_new(true)`,本轮不做(改动面更大) |
| LOW | id 格式注释说「26 字符,首 10 位时间」—— 与实现不符(prefix + 16 base32,**没有**字典序=时间序) | 改注释;同时更正 `docs/dna/trace-schema.md` 里同样错误的说法 |
| LOW | 新用例用了固定临时目录名(两次 `cargo test` 并行会互删) | 加 nanos 后缀 |
| LOW | 新用例在 `--test-threads=1` 下依赖「主线程栈是空的」 | 改成在**全新线程**上断言(确定) |
| LOW | 迁移后残留的过期注释(hls 的 `#[serial]` 说明、`reset_globals` 注释、`trace_session_open` 文档) | 逐条改写,注明「机制已变」 |

### 复审给出的几条**事实**(已实测/查证,可直接复用)

- 全仓 **零个** `#[tokio::test(flavor = "multi_thread")]` ⇒ 所有异步用例都是 current_thread runtime
  ⇒ `tokio::spawn` 的子任务在**用例自己的线程**上 ⇒ thread-local 隔离**不会**让子任务丢埋点。
- 8 个 `with_sessions` 调用点里**没有嵌套**(RefCell 版会 panic,全局 Mutex 版会死锁 —— 现在证明不存在)。
- `eval_trace.py` / `heuristic_judge_trace.py` / `trace_link.py` **都不解析** session_id 格式
  ⇒ id 格式不变 ⇒ 无下游影响;`TRACE_SCHEMA_VERSION` 保持 3。
- macOS 上 `subsec_nanos()` 其实是 ns 分辨率(`clock_gettime(CLOCK_REALTIME)`)⇒ 同毫秒碰撞**本来也不太可能**;
  但 `truncate` 才是真正的破坏者(跨进程仍会)。计数器是廉价保险。

