//! 进程管理器(DESIGN.md §7):spawn / FSM / ready 检测 / 崩溃退避。
//!
//! 契约要点:
//! - 配置只经文件路径传递,密码不进命令行(D8);
//! - stderr 逐行读取,`Listening on <proto>://<addr>:<port>` = ready(naive_proxy_bin.cc:549);
//! - ready 兜底:10s 超时后主动 TCP 探测 listen 端口(§7.3);
//! - 崩溃退避 2/4/8/16/32s,存活 >60s 清零(§7.5);
//! - v1 单 Profile 运行(D4):内部状态,公开 API 一次一条。
//!
//! 所有权结构:Child 由 exit-watcher 任务持有;stop 经 oneshot 通道通知;
//! 重启由 exit-watcher 直接调 spawn_runtime(共享 app + inner)。

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpStream;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;

use crate::error::{AppError, CmdResult};

const READY_TIMEOUT: Duration = Duration::from_secs(10);
const MULTI_PORT_GRACE: Duration = Duration::from_millis(1500);
const STABLE_UPTIME: Duration = Duration::from_secs(60);
const MAX_RESTARTS: u32 = 5;
const STATE_LOG_MAX_BYTES: u64 = 512 * 1024;
const NAIVE_LOG_MAX_BYTES: usize = 5 * 1024 * 1024;
const BACKOFF: [Duration; 5] = [
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
    Duration::from_secs(16),
    Duration::from_secs(32),
];

#[derive(Debug, Clone, serde::Serialize)]
// rename_all 管「变体名」(Starting→starting),rename_all_fields 管「字段名」
// (profile_id→profileId)。两者必须同时存在:只写 rename_all_fields 会让变体
// 序列化成 PascalCase("Running"),前端 switch 的小写 case 全部匹配不上,
// 状态事件被静默吞掉 → UI 永远卡「处理中」/「启动超时」。
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RuntimeState {
    Idle,
    Starting {
        profile_id: String,
    },
    Running {
        profile_id: String,
    },
    Stopping {
        profile_id: String,
    },
    Stopped {
        profile_id: String,
        reason: StopReason,
        exit_code: Option<i32>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum StopReason {
    User,
    Crash,
    FailedToStart,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogEvent {
    pub profile_id: String,
    pub ts: u64,
    pub line: String,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct ListenAuth {
    pub user: String,
    pub pass: String,
}

#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct ListenEndpoint {
    pub proto: String,
    pub addr: String,
    pub port: u16,
    #[serde(default)]
    pub auth: Option<ListenAuth>,
}

/// 一次运行所需的全部上下文(重启复用)
#[derive(Debug, Clone)]
pub struct StartCtx {
    pub profile_id: String,
    pub config_json: String,
    pub config_dir: PathBuf,
    pub binary: PathBuf,
    pub listen: Vec<ListenEndpoint>,
    pub auto_restart: bool,
}

/// 将监听地址与端口解析为本机可连接/绑定的 SocketAddr(0.0.0.0→127.0.0.1,::→::1,兼容带[]的 IPv6)
pub fn parse_local_socket_addr(addr: &str, port: u16) -> Option<SocketAddr> {
    let trimmed = addr.trim().trim_matches(['[', ']']);
    let ip: IpAddr = match trimmed {
        "0.0.0.0" => IpAddr::V4(Ipv4Addr::LOCALHOST),
        "::" => IpAddr::V6(Ipv6Addr::LOCALHOST),
        other => other.parse().ok()?,
    };
    Some(SocketAddr::new(ip, port))
}

/// spawn 前预检:listen 端口已占用 → 立即报错,不让进程起又崩(§7.1)。
/// 报错带上被占端口,前端可直接提示「端口 1080 已被占用」。
/// SO_REUSEADDR 平台差异不适用 Windows(tcp_socket_win 直接 bind 失败)。
async fn preflight_ports(listen: &[ListenEndpoint]) -> CmdResult<()> {
    for l in listen {
        let Some(sock_addr) = parse_local_socket_addr(&l.addr, l.port) else {
            return Err(AppError::Bad(format!(
                "本地监听地址无效: {}:{}",
                l.addr, l.port
            )));
        };
        let sock = tokio::net::TcpListener::bind(sock_addr).await;
        if sock.is_err() {
            return Err(AppError::Bad(format!(
                "本地监听端口 {}:{} 已被占用,请更换端口或关闭占用程序",
                l.addr, l.port
            )));
        }
        // 立即 drop 释放探测用绑定;竞态窗口极小,naive bind 失败仍会被日志捕获
    }
    Ok(())
}

pub struct Manager {
    pub app: tauri::AppHandle,
    pub inner: Arc<Mutex<Inner>>,
}

impl Default for Inner {
    fn default() -> Self {
        Self {
            profile_id: None,
            state: RuntimeState::Idle,
            ready: false,
            started_at: None,
            restarts: 0,
            stopping: false,
            stop_tx: None,
            active_listen: Vec::new(),
        }
    }
}

pub struct Inner {
    pub profile_id: Option<String>,
    pub state: RuntimeState,
    pub ready: bool,
    pub started_at: Option<Instant>,
    pub restarts: u32,
    pub stopping: bool,
    pub stop_tx: Option<tokio::sync::oneshot::Sender<()>>,
    pub active_listen: Vec<ListenEndpoint>,
}

fn now_ts() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// emit 状态事件,并追加一行 JSON 到 runtime/current/state.log(超过 512KB 自动轮转截断),
/// 用于事后与前端 ui.log 对账,判定事件是否真的离开后端。
fn emit_state(app: &tauri::AppHandle, state: &RuntimeState) {
    use tauri::Emitter;
    let line = serde_json::to_string(state).unwrap_or_default();
    let p = crate::paths::data_root(app)
        .join("runtime")
        .join("current")
        .join("state.log");
    let truncate = std::fs::metadata(&p)
        .map(|m| m.len() > STATE_LOG_MAX_BYTES)
        .unwrap_or(false);
    let mut opts = std::fs::OpenOptions::new();
    opts.create(true).write(true);
    if truncate {
        opts.truncate(true);
    } else {
        opts.append(true);
    }
    if let Ok(mut f) = opts.open(&p) {
        use std::io::Write;
        let _ = writeln!(f, "{} {line}", now_ts());
    }
    let _ = app.emit("runtime:state", state);
    // 同步刷新托盘图标/菜单(UI_SPEC §8.1):窗口隐藏到托盘后,托盘是唯一状态指示器
    crate::tray::refresh(app, matches!(state, RuntimeState::Running { .. }));
}

fn emit_log(app: &tauri::AppHandle, profile_id: &str, line: &str) {
    use tauri::Emitter;
    let _ = app.emit(
        "runtime:log",
        LogEvent {
            profile_id: profile_id.to_string(),
            ts: now_ts(),
            line: line.to_string(),
        },
    );
}

/// 启动自愈:上一实例被强杀/崩溃时,它 spawn 的 naive 会变成孤儿继续占着
/// 监听端口(→ preflight 拒绝 → 用户只看到「端口被占用」却找不到占用者)。
/// 依据 pidfile 清理;先校验进程名确为 naive.exe,防 PID 复用误杀无辜。
#[cfg(windows)]
pub fn cleanup_orphan_naive(app: &tauri::AppHandle) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let pid_path = crate::paths::data_root(app)
        .join("runtime")
        .join("current")
        .join("naive.pid");
    let Ok(content) = std::fs::read_to_string(&pid_path) else {
        return;
    };
    let pid = content.trim().to_string();
    if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
        let _ = std::fs::remove_file(&pid_path);
        return;
    }
    let is_naive = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains("naive.exe")
        })
        .unwrap_or(false);
    if is_naive {
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid, "/F", "/T"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    let _ = std::fs::remove_file(&pid_path);
}

/// Unix(macOS/Linux) 启动自愈:依据 naive.pid 校验进程名含 naive 后发 SIGTERM 清理孤儿。
#[cfg(unix)]
pub fn cleanup_orphan_naive(app: &tauri::AppHandle) {
    let pid_path = crate::paths::data_root(app)
        .join("runtime")
        .join("current")
        .join("naive.pid");
    let Ok(content) = std::fs::read_to_string(&pid_path) else {
        return;
    };
    let pid = content.trim().to_string();
    if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
        let _ = std::fs::remove_file(&pid_path);
        return;
    }
    let is_naive = std::process::Command::new("ps")
        .args(["-p", &pid, "-o", "comm="])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .to_lowercase()
                .contains("naive")
        })
        .unwrap_or(false);
    if is_naive {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid])
            .output();
    }
    let _ = std::fs::remove_file(&pid_path);
}

impl Manager {
    pub fn new(app: tauri::AppHandle) -> Arc<Self> {
        Arc::new(Self {
            app,
            inner: Arc::new(Mutex::new(Inner::default())),
        })
    }

    pub async fn status(&self) -> RuntimeState {
        self.inner.lock().await.state.clone()
    }

    pub async fn active_listen(&self) -> Vec<ListenEndpoint> {
        let g = self.inner.lock().await;
        if matches!(g.state, RuntimeState::Running { .. }) {
            g.active_listen.clone()
        } else {
            Vec::new()
        }
    }

    pub async fn start(&self, ctx: StartCtx) -> CmdResult<()> {
        {
            let mut inner = self.inner.lock().await;
            if !matches!(inner.state, RuntimeState::Idle)
                && !matches!(inner.state, RuntimeState::Stopped { .. })
            {
                return Err(AppError::AlreadyRunning(
                    inner.profile_id.clone().unwrap_or_default(),
                ));
            }
            // 在锁内立即占坑 Starting,防止并发 start_runtime 触发 TOCTOU 双启进程
            inner.profile_id = Some(ctx.profile_id.clone());
            inner.ready = false;
            inner.stopping = false;
            inner.restarts = 0;
            inner.state = RuntimeState::Starting {
                profile_id: ctx.profile_id.clone(),
            };
        }
        if let Err(e) = spawn_runtime(self.app.clone(), self.inner.clone(), ctx).await {
            let mut inner = self.inner.lock().await;
            inner.profile_id = None;
            inner.ready = false;
            inner.stopping = false;
            inner.started_at = None;
            inner.stop_tx = None;
            inner.active_listen.clear();
            inner.state = RuntimeState::Idle;
            return Err(e);
        }
        Ok(())
    }

    pub async fn stop(&self) -> CmdResult<()> {
        let (tx, profile_id) = {
            let mut inner = self.inner.lock().await;
            match inner.profile_id.clone() {
                None => return Err(AppError::NotRunning),
                Some(id) => {
                    inner.stopping = true;
                    inner.state = RuntimeState::Stopping {
                        profile_id: id.clone(),
                    };
                    (inner.stop_tx.take(), id)
                }
            }
        };
        emit_state(
            &self.app,
            &RuntimeState::Stopping {
                profile_id: profile_id.clone(),
            },
        );
        if let Some(tx) = tx {
            let _ = tx.send(());
        }
        // 轮询等待 exit-watcher 落定最终状态(kill 后通常 <200ms;上限 3s)
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            let done = {
                let g = self.inner.lock().await;
                matches!(g.state, RuntimeState::Stopped { .. } | RuntimeState::Idle)
            };
            if done {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        Ok(())
    }
}

/// 共享 spawn:写 config → 起进程 → 派生 stderr/ready/exit 三个任务。
/// 注意:finalize 会经 spawn_runtime_task 递归回来(崩溃重启),
/// 递归经 Box<dyn Future + Send> 打断,否则 opaque type 无法证明 Send。
async fn spawn_runtime(
    app: tauri::AppHandle,
    inner: Arc<Mutex<Inner>>,
    ctx: StartCtx,
) -> CmdResult<()> {
    // D9:每次连接重写 runtime config
    std::fs::create_dir_all(&ctx.config_dir)?;
    let config_path = ctx.config_dir.join("config.json");
    std::fs::write(&config_path, ctx.config_json.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&config_path, std::fs::Permissions::from_mode(0o600));
    }

    // §7.1:端口预检(被占则明确报错,避免进程起又崩后玄学「启动失败」)
    preflight_ports(&ctx.listen).await?;

    if !ctx.binary.exists() {
        return Err(AppError::Spawn(format!(
            "naive 二进制不存在:{}",
            ctx.binary.display()
        )));
    }

    let mut cmd = Command::new(&ctx.binary);
    cmd.arg(&config_path)
        .current_dir(&ctx.config_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW:防控制台闪窗(creation_flags 为 tokio Command 固有方法)
        cmd.creation_flags(0x0800_0000);
    }

    let mut child: Child = match cmd.spawn() {
        Ok(c) => c,
        #[cfg(unix)]
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            // macOS 打包拷贝资源可能丢执行位:补 +x 后重试一次
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&ctx.binary, std::fs::Permissions::from_mode(0o755));
            cmd.spawn().map_err(|e2| AppError::Spawn(e2.to_string()))?
        }
        Err(e) => return Err(AppError::Spawn(e.to_string())),
    };
    let stderr = child.stderr.take().expect("stderr piped");
    let pid = child
        .id()
        .map(|p| p.to_string())
        .unwrap_or_else(|| "?".into());
    // pidfile:供启动自愈(cleanup_orphan_naive)在 app 被强杀/崩溃后清理孤儿 naive
    if pid != "?" {
        let _ = std::fs::write(ctx.config_dir.join("naive.pid"), pid.as_bytes());
    }

    let starting_state = RuntimeState::Starting {
        profile_id: ctx.profile_id.clone(),
    };
    {
        let mut g = inner.lock().await;
        g.profile_id = Some(ctx.profile_id.clone());
        g.ready = false;
        g.started_at = Some(Instant::now());
        g.stopping = false;
        g.active_listen = ctx.listen.clone();
        g.state = starting_state.clone();
    }
    emit_state(&app, &starting_state);
    emit_log(
        &app,
        &ctx.profile_id,
        &format!("spawn naive (pid {pid}), config: {}", config_path.display()),
    );

    let listen_count = ctx.listen.len().max(1);

    // ── stderr reader:日志事件 + ready 行检测 + **落盘** ──
    // 落盘动机:naive 秒退时(如端口冲突/证书错误/路径编码),若只有管道+异步
    // 任务,事件可能尚未派发或 UI 已放弃,失败原因随进程一起蒸发,用户只看到
    // 玄学的「启动失败」。落盘后 runtime/current/naive.log 永久可查(单次上限 5MB)。
    let log_path = ctx.config_dir.join("naive.log");
    let mut log_file = std::fs::File::create(&log_path).ok();
    {
        let app = app.clone();
        let inner = inner.clone();
        let profile_id = ctx.profile_id.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            let mut listening_seen = 0usize;
            let mut written_bytes = 0usize;
            while let Ok(Some(line)) = lines.next_line().await {
                emit_log(&app, &profile_id, &line);
                if written_bytes < NAIVE_LOG_MAX_BYTES {
                    if let Some(f) = log_file.as_mut() {
                        use std::io::Write;
                        if writeln!(f, "{line}").is_ok() {
                            written_bytes += line.len() + 1;
                        }
                    }
                }
                // ready 行:naive 真实输出带日志前缀(如
                // "[1008/213741:INFO:naive_proxy_bin.cc(479)] Listening on socks://127.0.0.1:3081"),
                // 不能用 starts_with;多监听端点时需等全部端点 Listening 就绪,防止双端口竞态。
                if line.contains("Listening on ") {
                    listening_seen += 1;
                    if listening_seen >= listen_count {
                        let to_emit = {
                            let mut g = inner.lock().await;
                            if !g.ready && matches!(g.state, RuntimeState::Starting { .. }) {
                                g.ready = true;
                                g.state = RuntimeState::Running {
                                    profile_id: profile_id.clone(),
                                };
                                Some(g.state.clone())
                            } else {
                                None
                            }
                        };
                        if let Some(st) = to_emit {
                            emit_state(&app, &st);
                        }
                    }
                }
            }
        });
    }

    // ── ready 探测:250ms 起持续 TCP 探测(不等 10s 超时) ──
    // 动机:naive 默认 LOG_NONE 时 stderr 不会出现 "Listening on" 行,
    // 仅靠日志判 ready 会让 UI 在 starting 状态挂 10s。
    {
        let app = app.clone();
        let inner = inner.clone();
        let listen = ctx.listen.clone();
        let profile_id = ctx.profile_id.clone();
        tokio::spawn(async move {
            let started = Instant::now();
            let deadline = started + READY_TIMEOUT;
            while Instant::now() < deadline {
                {
                    let g = inner.lock().await;
                    if g.ready || !matches!(g.state, RuntimeState::Starting { .. }) {
                        return;
                    }
                }
                // 端口探测:优先确认全部 listen 端口可连;超过 1.5s 后任意一端口可连即兜底放行
                let mut ok_count = 0usize;
                for l in &listen {
                    if let Some(sock) = parse_local_socket_addr(&l.addr, l.port) {
                        if tokio::time::timeout(
                            Duration::from_millis(300),
                            TcpStream::connect(sock),
                        )
                        .await
                        .map(|r| r.is_ok())
                        .unwrap_or(false)
                        {
                            ok_count += 1;
                        }
                    }
                }
                let all_ready = ok_count == listen.len();
                let partial_ready = ok_count > 0 && started.elapsed() >= MULTI_PORT_GRACE;
                if all_ready || partial_ready {
                    let to_emit = {
                        let mut g = inner.lock().await;
                        if !g.ready && matches!(g.state, RuntimeState::Starting { .. }) {
                            g.ready = true;
                            g.state = RuntimeState::Running {
                                profile_id: profile_id.clone(),
                            };
                            Some(g.state.clone())
                        } else {
                            None
                        }
                    };
                    if let Some(st) = to_emit {
                        emit_state(&app, &st);
                        emit_log(&app, &profile_id, "(ready 由端口探测确认)");
                    }
                    return;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            // 超时未 ready:交给 exit-watcher 判定 FailedToStart;naive 自身很快会退出
            emit_log(&app, &profile_id, "ready 超时且端口探测失败,等待进程退出…");
        });
    }

    // ── exit watcher:持有 Child,处理 stop / 崩溃 / 退避重启 ──
    {
        let app = app.clone();
        let inner = inner.clone();
        let ctx = ctx.clone();
        tokio::spawn(async move {
            let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
            {
                let mut g = inner.lock().await;
                g.stop_tx = Some(stop_tx);
            }

            tokio::select! {
                _ = stop_rx => {
                    let _ = child.kill().await;
                    let code = child.wait().await.ok().and_then(|s| s.code());
                    finalize(&app, &inner, StopReason::User, code, &ctx).await;
                }
                status = child.wait() => {
                    let code = status.ok().and_then(|s| s.code());
                    let (stopping, ready) = {
                        let g = inner.lock().await;
                        (g.stopping, g.ready)
                    };
                    let reason = if stopping {
                        StopReason::User
                    } else if !ready {
                        StopReason::FailedToStart
                    } else {
                        StopReason::Crash
                    };
                    finalize(&app, &inner, reason, code, &ctx).await;
                }
            }
        });
    }

    Ok(())
}

/// 退出落定:更新状态 + 事件 + 退避重启决策
async fn finalize(
    app: &tauri::AppHandle,
    inner: &Arc<Mutex<Inner>>,
    reason: StopReason,
    exit_code: Option<i32>,
    ctx: &StartCtx,
) {
    // 进程已退出:清理 pidfile(重启路径会重新写入)
    let _ = std::fs::remove_file(ctx.config_dir.join("naive.pid"));
    let (uptime, stopped_state) = {
        let mut g = inner.lock().await;
        let up = g.started_at.map(|t| t.elapsed());
        let st = RuntimeState::Stopped {
            profile_id: ctx.profile_id.clone(),
            reason,
            exit_code,
        };
        g.state = st.clone();
        g.stop_tx = None;
        g.started_at = None;
        g.active_listen.clear();
        (up, st)
    };
    emit_state(app, &stopped_state);

    // 崩溃自动重启(§7.5)。注意:crash → backoff 期间是「即将自动重启」,
    // 前端将其显示为 failed + 副行提示,而非转回 idle(避免按钮振荡)。
    if reason != StopReason::Crash || !ctx.auto_restart {
        if reason == StopReason::Crash {
            let mut g = inner.lock().await;
            g.restarts = 0;
        }
        return;
    }

    let stable = uptime.map(|d| d >= STABLE_UPTIME).unwrap_or(false);
    let backoff_opt: Option<Duration> = {
        let mut g = inner.lock().await;
        if stable {
            g.restarts = 0;
        }
        if g.restarts >= MAX_RESTARTS {
            // 放弃重启:语义为启动失败(failed-to-start),前端据此显示「↻ 重试」而非卡在处理中
            let failed = RuntimeState::Stopped {
                profile_id: ctx.profile_id.clone(),
                reason: StopReason::FailedToStart,
                exit_code,
            };
            g.state = failed.clone();
            drop(g);
            emit_log(
                app,
                &ctx.profile_id,
                &format!("已达最大自动重启次数({MAX_RESTARTS}),停止重试"),
            );
            emit_state(app, &failed);
            return;
        }
        let idx = (g.restarts as usize).min(BACKOFF.len() - 1);
        g.restarts += 1;
        Some(BACKOFF[idx])
    };
    let Some(backoff) = backoff_opt else {
        return;
    };
    emit_log(
        app,
        &ctx.profile_id,
        &format!("进程异常退出(code={exit_code:?}),{backoff:?} 后自动重启"),
    );
    tokio::time::sleep(backoff).await;

    // 重启前确认没有新的运行/用户操作
    {
        let g = inner.lock().await;
        if g.stopping || !matches!(g.state, RuntimeState::Stopped { .. }) || g.stop_tx.is_some() {
            return;
        }
    }
    let _ = spawn_runtime_task(app.clone(), inner.clone(), ctx.clone()).await;
}

/// 递归屏障:finalize → 重启 → spawn_runtime 的循环经此装箱打断
///(直接 await 会让编译器无法证明 async fn 的 opaque future 是 Send)。
fn spawn_runtime_task(
    app: tauri::AppHandle,
    inner: Arc<Mutex<Inner>>,
    ctx: StartCtx,
) -> std::pin::Pin<Box<dyn std::future::Future<Output = CmdResult<()>> + Send + 'static>> {
    Box::pin(spawn_runtime(app, inner, ctx))
}

#[cfg(test)]
mod wire_format_tests {
    use super::*;

    /// 契约测试:RuntimeState 的 JSON 形状必须与 src/lib/ipc.ts 的 TS 类型逐字对齐。
    /// 历史事故:`rename_all_fields` 只改字段不改变体名,序列化成 "Starting"/"Running",
    /// 前端 switch 的小写 case 全部匹配不上 → 状态事件被静默吞掉,UI 永远卡「处理中」。
    #[test]
    fn runtime_state_matches_ipc_ts() {
        let cases: Vec<(RuntimeState, &str)> = vec![
            (RuntimeState::Idle, r#"{"state":"idle"}"#),
            (
                RuntimeState::Starting {
                    profile_id: "p1".into(),
                },
                r#"{"state":"starting","profileId":"p1"}"#,
            ),
            (
                RuntimeState::Running {
                    profile_id: "p1".into(),
                },
                r#"{"state":"running","profileId":"p1"}"#,
            ),
            (
                RuntimeState::Stopping {
                    profile_id: "p1".into(),
                },
                r#"{"state":"stopping","profileId":"p1"}"#,
            ),
            (
                RuntimeState::Stopped {
                    profile_id: "p1".into(),
                    reason: StopReason::User,
                    exit_code: Some(0),
                },
                r#"{"state":"stopped","profileId":"p1","reason":"user","exitCode":0}"#,
            ),
            (
                RuntimeState::Stopped {
                    profile_id: "p1".into(),
                    reason: StopReason::FailedToStart,
                    exit_code: None,
                },
                r#"{"state":"stopped","profileId":"p1","reason":"failed-to-start","exitCode":null}"#,
            ),
            (
                RuntimeState::Stopped {
                    profile_id: "p1".into(),
                    reason: StopReason::Crash,
                    exit_code: Some(1),
                },
                r#"{"state":"stopped","profileId":"p1","reason":"crash","exitCode":1}"#,
            ),
        ];
        for (state, expected) in cases {
            assert_eq!(serde_json::to_string(&state).unwrap(), expected);
        }
    }

    #[test]
    fn log_event_matches_ipc_ts() {
        let ev = LogEvent {
            profile_id: "p1".into(),
            ts: 123,
            line: "hi".into(),
        };
        assert_eq!(
            serde_json::to_string(&ev).unwrap(),
            r#"{"profileId":"p1","ts":123,"line":"hi"}"#
        );
    }

    #[test]
    fn parse_local_socket_addr_handles_ipv4_and_ipv6() {
        assert_eq!(
            parse_local_socket_addr("127.0.0.1", 1080).unwrap().to_string(),
            "127.0.0.1:1080"
        );
        assert_eq!(
            parse_local_socket_addr("0.0.0.0", 1080).unwrap().to_string(),
            "127.0.0.1:1080"
        );
        assert_eq!(
            parse_local_socket_addr("::", 8080).unwrap().to_string(),
            "[::1]:8080"
        );
        assert_eq!(
            parse_local_socket_addr("::1", 8080).unwrap().to_string(),
            "[::1]:8080"
        );
        assert_eq!(
            parse_local_socket_addr("[::1]", 8080).unwrap().to_string(),
            "[::1]:8080"
        );
        assert!(parse_local_socket_addr("localhost", 1080).is_none());
    }
}
