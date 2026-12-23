use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct WorkerRunResponse {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub exec_ms: f64,
    pub jit_unsupported: bool,
}

/// Locate the `boiler_worker` binary from env override, the private toolchain bundle's `bin/`,
/// exe sibling, or workspace target dirs.
pub fn find_worker_bin() -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("BOILER_WORKER_BIN") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    #[cfg(windows)]
    let bin_name = "boiler_worker.exe";
    #[cfg(not(windows))]
    let bin_name = "boiler_worker";

    // The bundle's worker is linked against that bundle's prelude and libstd: use it exactly when
    // `resolve_toolchain` uses the bundle.
    if let Some(root) = crate::setup::usable_private_toolchain_root() {
        let bundled = root.join("bin").join(bin_name);
        if bundled.is_file() {
            return Some(bundled);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        let mut bases = Vec::new();
        if let Some(dir) = exe.parent() {
            bases.push(dir.to_path_buf());
        }
        if let Ok(canon) = std::fs::canonicalize(&exe) {
            if let Some(dir) = canon.parent() {
                if !bases.iter().any(|b| b == dir) {
                    bases.push(dir.to_path_buf());
                }
            }
        }
        for dir in bases {
            let sibling = dir.join(bin_name);
            if sibling.is_file() {
                return Some(sibling);
            }
            if dir.file_name().and_then(|s| s.to_str()) == Some("debug") {
                if let Some(parent) = dir.parent() {
                    let rel = parent.join("release").join(bin_name);
                    if rel.is_file() {
                        return Some(rel);
                    }
                }
            }
            if dir.file_name().and_then(|s| s.to_str()) == Some("deps") {
                if let Some(parent) = dir.parent() {
                    let sibling_up = parent.join(bin_name);
                    if sibling_up.is_file() {
                        return Some(sibling_up);
                    }
                    if parent.file_name().and_then(|s| s.to_str()) == Some("debug") {
                        if let Some(target_root) = parent.parent() {
                            let rel = target_root.join("release").join(bin_name);
                            if rel.is_file() {
                                return Some(rel);
                            }
                        }
                    }
                }
            }
        }
    }

    [
        PathBuf::from("target/release").join(bin_name),
        PathBuf::from("target/prelude/release").join(bin_name),
    ]
    .into_iter()
    .find(|candidate| candidate.is_file())
}

/// Walk upward from `cwd` to locate the enclosing `.git` or `.boiler` workspace root.
pub fn resolve_workspace_root(cwd: &Path) -> PathBuf {
    let canon = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
    for dir in canon.ancestors() {
        if dir.join(".git").exists() || dir.join(".boiler").exists() {
            return dir.to_path_buf();
        }
    }
    canon
}

/// Compute a deterministic short Unix socket path for `(prelude_dir, cwd, scope)`.
pub fn daemon_socket_path_for(prelude_dir: &Path, cwd: &Path, scope: &str) -> PathBuf {
    #[cfg(unix)]
    let uid = unsafe { libc::geteuid() };
    #[cfg(not(unix))]
    let uid = 0u32;

    // The fingerprint keeps a daemon from before an upgrade (same path, new prelude) from being reused.
    let canon_prelude = format!(
        "{}\n{}",
        std::fs::canonicalize(prelude_dir)
            .unwrap_or_else(|_| prelude_dir.to_path_buf())
            .display(),
        crate::runner::prelude_fingerprint(prelude_dir)
    );
    let key = match scope.trim().to_ascii_lowercase().as_str() {
        "global" => format!("global\n{canon_prelude}"),
        "cwd" => {
            let canon_cwd = std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.to_path_buf());
            format!("cwd\n{canon_prelude}\n{}", canon_cwd.display())
        }
        _ => {
            let ws_root = resolve_workspace_root(cwd);
            format!("ws\n{canon_prelude}\n{}", ws_root.display())
        }
    };
    let fp = crate::runner::fnv1a_64(key.as_bytes());
    let short = &fp[..fp.len().min(12)];
    PathBuf::from(format!("/tmp/bl_d_{uid}_{short}.sock"))
}

/// Default Unix socket path for the warm CLI `boiler_worker` daemon.
/// Scoped by workspace root (`.git`/`.boiler`) by default; override via `BOILER_DAEMON_SOCK` or `BOILER_DAEMON_SCOPE=global|cwd`.
pub fn default_daemon_socket_path(prelude_dir: &Path) -> PathBuf {
    if let Ok(raw) = std::env::var("BOILER_DAEMON_SOCK") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    let scope = std::env::var("BOILER_DAEMON_SCOPE").unwrap_or_else(|_| "workspace".to_string());
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    daemon_socket_path_for(prelude_dir, &cwd, &scope)
}

const PING: &str = "{\"id\":0,\"op\":\"ping\"}\n";

/// A query has no time limit. When its call is cancelled, it has this time to end by itself,
/// because the tables of the session are gone when its worker is stopped.
const CANCELLED_QUERY_GRACE: Duration = Duration::from_secs(10);

/// Lines of worker stderr kept to explain why a worker died.
const STDERR_TAIL_LINES: usize = 12;

/// Format the last lines of a dead worker's stderr for an error message ("" when it printed nothing).
fn format_stderr_tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return String::new();
    }
    let tail = &lines[lines.len().saturating_sub(STDERR_TAIL_LINES)..];
    format!("\nworker stderr:\n  {}", tail.join("\n  "))
}

/// One stderr note when a worker that should run cannot start and the caller runs the script directly.
pub fn note_fallback(err: &anyhow::Error) {
    eprintln!(
        "boiler: boiler_worker failed to start, running directly (slower): {err:#}\n\
         boiler: run `boiler setup --auto` to reinstall the toolchain bundle"
    );
}

enum Transport {
    Stdio {
        child: Option<Child>,
        stdin: Option<ChildStdin>,
        rx: Option<Receiver<std::io::Result<String>>>,
        /// Drains the worker's stderr (so it never blocks) and returns its last lines at EOF.
        stderr: Option<thread::JoinHandle<String>>,
    },
    #[cfg(unix)]
    Daemon { sock_path: PathBuf },
}

pub struct WarmWorker {
    transport: Transport,
    next_id: u64,
}

impl Default for WarmWorker {
    fn default() -> Self {
        Self::new()
    }
}

impl WarmWorker {
    pub fn new() -> Self {
        Self {
            transport: Transport::Stdio {
                child: None,
                stdin: None,
                rx: None,
                stderr: None,
            },
            next_id: 1,
        }
    }

    #[cfg(unix)]
    pub fn daemon(sock_path: PathBuf) -> Self {
        Self {
            transport: Transport::Daemon { sock_path },
            next_id: 1,
        }
    }

    pub fn is_available(&self) -> bool {
        if std::env::var("BOILER_NO_WORKER").as_deref() == Ok("1") {
            return false;
        }
        #[cfg(unix)]
        if matches!(self.transport, Transport::Daemon { .. })
            && std::env::var("BOILER_NO_DAEMON").as_deref() == Ok("1")
        {
            return false;
        }
        find_worker_bin().is_some()
    }

    /// True when the shared daemon works for another client now.
    pub fn is_busy(&self) -> bool {
        #[cfg(unix)]
        if let Transport::Daemon { sock_path } = &self.transport {
            return UnixStream::connect(sock_path).is_ok_and(|mut s| {
                let _ = s.set_read_timeout(Some(Duration::from_millis(200)));
                s.write_all(PING.as_bytes()).is_ok() && s.read(&mut [0]).is_err()
            });
        }
        false
    }

    pub fn prewarm(&mut self) {
        if self.is_available() {
            let _ = self.ensure_started();
        }
    }

    /// Spawn the stdio worker if it is not running and prove it started with one `ping` round trip
    /// (the dynamic loader can kill it before `main`). No-op for the daemon transport, whose spawn
    /// `connect_or_spawn_daemon` checks.
    pub fn ensure_started(&mut self) -> Result<()> {
        let Transport::Stdio {
            child,
            stdin,
            rx,
            stderr,
        } = &mut self.transport
        else {
            return Ok(());
        };
        if let Some(ref mut c) = child {
            match c.try_wait() {
                Ok(None) => {}
                Ok(Some(_)) | Err(_) => {
                    stdin.take();
                    rx.take();
                    stderr.take();
                    if let Some(mut old) = child.take() {
                        let _ = old.kill();
                        let _ = old.wait();
                    }
                }
            }
        }
        if child.is_none() {
            if std::env::var("BOILER_NO_WORKER").as_deref() == Ok("1") {
                bail!("warm worker disabled via BOILER_NO_WORKER=1");
            }
            let bin = find_worker_bin().ok_or_else(|| anyhow!("boiler_worker binary not found"))?;
            let mut spawned = crate::runner::without_other_pipes(&mut Command::new(&bin))
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .with_context(|| format!("failed to spawn boiler_worker at {}", bin.display()))?;
            let mut c_stdin = spawned
                .stdin
                .take()
                .context("missing boiler_worker stdin pipe")?;
            let c_stdout = spawned
                .stdout
                .take()
                .context("missing boiler_worker stdout pipe")?;
            let c_stderr = spawned
                .stderr
                .take()
                .context("missing boiler_worker stderr pipe")?;
            let (tx, c_rx) = mpsc::channel();
            thread::spawn(move || {
                let reader = BufReader::new(c_stdout);
                for l in reader.lines() {
                    if tx.send(l).is_err() {
                        break;
                    }
                }
            });
            // Script output never reaches this pipe (the worker captures fds 1/2 per run and returns
            // them in JSON); only the worker's own failures (loader errors, fatal) land here.
            *stderr = Some(thread::spawn(move || {
                let mut tail = VecDeque::new();
                for line in BufReader::new(c_stderr).split(b'\n').map_while(Result::ok) {
                    if tail.len() == STDERR_TAIL_LINES {
                        tail.pop_front();
                    }
                    tail.push_back(String::from_utf8_lossy(&line).into_owned());
                }
                Vec::from(tail).join("\n")
            }));
            *child = Some(spawned);
            let pong = c_stdin
                .write_all(PING.as_bytes())
                .and_then(|()| c_stdin.flush())
                .is_ok()
                && match c_rx.recv_timeout(Duration::from_secs(30)) {
                    Ok(Ok(l)) => {
                        serde_json::from_str::<Value>(&l)
                            .ok()
                            .and_then(|v| v.get("ok")?.as_bool())
                            == Some(true)
                    }
                    _ => false,
                };
            *stdin = Some(c_stdin);
            *rx = Some(c_rx);
            if !pong {
                let why = self.stdio_death_reason();
                bail!("boiler_worker at {} failed to start{why}", bin.display());
            }
        }
        Ok(())
    }

    /// Reap the stdio worker after it died (or stopped answering) and describe why: its exit status
    /// and the tail of its stderr.
    fn stdio_death_reason(&mut self) -> String {
        let Transport::Stdio {
            child,
            stdin,
            rx,
            stderr,
        } = &mut self.transport
        else {
            return String::new();
        };
        stdin.take();
        rx.take();
        let status = child.take().and_then(|mut c| {
            let deadline = Instant::now() + Duration::from_millis(500);
            loop {
                match c.try_wait() {
                    Ok(Some(st)) => return Some(st),
                    Ok(None) if Instant::now() < deadline => {
                        thread::sleep(Duration::from_millis(5))
                    }
                    _ => {
                        let _ = c.kill();
                        return c.wait().ok();
                    }
                }
            }
        });
        // Bounded wait: a background child a script started may still hold the pipe open.
        let tail = stderr
            .take()
            .and_then(|h| {
                let deadline = Instant::now() + Duration::from_millis(500);
                while !h.is_finished() && Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(5));
                }
                h.is_finished().then(|| h.join().ok()).flatten()
            })
            .unwrap_or_default();
        let status = status.map(|st| format!(" ({st})")).unwrap_or_default();
        format!("{status}{}", format_stderr_tail(&tail))
    }

    /// Stop the worker with all that its script started. Returns the commands that still ran.
    pub fn reset(&mut self) -> Vec<String> {
        match &mut self.transport {
            Transport::Stdio {
                child,
                stdin,
                rx,
                stderr,
            } => {
                stdin.take();
                rx.take();
                stderr.take();
                if let Some(mut c) = child.take() {
                    if matches!(c.try_wait(), Ok(None)) {
                        let running = crate::runner::stop_tree(c.id());
                        let _ = c.kill();
                        let _ = c.wait();
                        return running;
                    }
                }
                Vec::new()
            }
            #[cfg(unix)]
            Transport::Daemon { sock_path } => kill_daemon_by_pidfile(sock_path),
        }
    }

    fn send_and_recv(&mut self, req: &Value, timeout_secs: u64) -> Result<Value> {
        crate::runner::stop_if_cancelled()?;
        let mut line = serde_json::to_string(req)?;
        line.push('\n');
        let limit = crate::runner::time_limit(timeout_secs);

        match &mut self.transport {
            Transport::Stdio { .. } => {
                self.ensure_started()?;
                let Transport::Stdio { stdin, rx, .. } = &mut self.transport else {
                    unreachable!();
                };

                let write_res = {
                    let s = stdin.as_mut().context("boiler_worker stdin closed")?;
                    s.write_all(line.as_bytes()).and_then(|()| s.flush())
                };
                if let Err(e) = write_res {
                    let why = self.stdio_death_reason();
                    bail!("failed writing request to boiler_worker: {e}{why}");
                }

                let line_res = {
                    let r = rx
                        .as_ref()
                        .context("boiler_worker stdout receiver missing")?;
                    match crate::runner::recv_or_cancel(r, limit) {
                        Err(RecvTimeoutError::Timeout) if req["op"] == "mem" => {
                            r.recv_timeout(CANCELLED_QUERY_GRACE)
                        }
                        res => res,
                    }
                };

                let resp_line = match line_res {
                    Ok(Ok(l)) => l,
                    Ok(Err(e)) => {
                        let why = self.stdio_death_reason();
                        bail!("failed reading response from boiler_worker: {e}{why}");
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        let running = self.reset();
                        return Ok(json!({
                            "exit_code": 124,
                            "stdout": "",
                            "stderr": crate::runner::timeout_message_for(timeout_secs, &running),
                            "exec_ms": timeout_secs as f64 * 1000.0,
                        }));
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        let why = self.stdio_death_reason();
                        bail!("boiler_worker exited unexpectedly{why}");
                    }
                };
                serde_json::from_str(&resp_line)
                    .with_context(|| format!("invalid JSON from boiler_worker: {resp_line}"))
            }
            #[cfg(unix)]
            Transport::Daemon { sock_path } => {
                let mut reader = BufReader::new(connect_or_spawn_daemon(sock_path)?);
                let mut resp_line = String::new();
                // The daemon works for one client at a time. It answers the ping when it is our
                // turn, and only then our time limit starts. It stops the daemon, so it must not
                // end while the run of another client is there.
                for (msg, limit) in [(PING, None), (line.as_str(), limit)] {
                    let stream = reader.get_mut();
                    let _ = stream.set_read_timeout(limit);
                    stream
                        .write_all(msg.as_bytes())
                        .and_then(|()| stream.flush())
                        .context("failed writing request to boiler_worker daemon")?;
                    resp_line.clear();
                    match reader.read_line(&mut resp_line) {
                        Ok(0) => {
                            bail!(
                                "boiler_worker daemon closed connection unexpectedly{}",
                                daemon_log_tail(sock_path)
                            );
                        }
                        Ok(_) => {}
                        Err(e)
                            if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                        {
                            let running = kill_daemon_by_pidfile(sock_path);
                            return Ok(json!({
                                "exit_code": 124,
                                "stdout": "",
                                "stderr": crate::runner::timeout_message_for(timeout_secs, &running),
                                "exec_ms": timeout_secs as f64 * 1000.0,
                            }));
                        }
                        Err(e) => {
                            return Err(e)
                                .context("failed reading response from boiler_worker daemon")
                        }
                    }
                }
                serde_json::from_str(&resp_line)
                    .with_context(|| format!("invalid JSON from boiler_worker daemon: {resp_line}"))
            }
        }
    }

    fn run_req(
        &mut self,
        req: &Value,
        timeout_secs: u64,
        max_output: usize,
    ) -> Result<WorkerRunResponse> {
        let resp = self.send_and_recv(req, timeout_secs)?;
        let exit_code = resp.get("exit_code").and_then(|v| v.as_i64()).unwrap_or(1) as i32;
        let raw_stdout = resp.get("stdout").and_then(|v| v.as_str()).unwrap_or("");
        let raw_stderr = resp.get("stderr").and_then(|v| v.as_str()).unwrap_or("");
        let exec_ms = resp.get("exec_ms").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let jit_unsupported = resp
            .get("jit_unsupported")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);

        let stdout_bytes = crate::runner::truncate_and_save(raw_stdout.as_bytes(), max_output);
        let stderr_bytes = crate::runner::truncate_and_save(raw_stderr.as_bytes(), max_output);

        Ok(WorkerRunResponse {
            exit_code,
            stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
            stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
            exec_ms,
            jit_unsupported,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_dylib(
        &mut self,
        dylib: &Path,
        cwd: &Path,
        args: &[String],
        stdin: Option<&str>,
        extra_env: &[(String, String)],
        timeout_secs: u64,
        max_output: usize,
    ) -> Result<WorkerRunResponse> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({
            "id": id,
            "op": "run",
            "dylib": dylib.to_string_lossy(),
            "cwd": cwd.to_string_lossy(),
            "args": args,
            "stdin": stdin,
            "env": extra_env,
        });
        self.run_req(&req, timeout_secs, max_output)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_obj(
        &mut self,
        obj: &Path,
        pack_libs: &[&Path],
        cwd: &Path,
        args: &[String],
        stdin: Option<&str>,
        extra_env: &[(String, String)],
        reload: bool,
        timeout_secs: u64,
        max_output: usize,
    ) -> Result<WorkerRunResponse> {
        let id = self.next_id;
        self.next_id += 1;
        let req = json!({
            "id": id,
            "op": "run_obj",
            "obj": obj.to_string_lossy(),
            "packs": pack_libs,
            "cwd": cwd.to_string_lossy(),
            "args": args,
            "stdin": stdin,
            "env": extra_env,
            "reload": reload,
        });
        self.run_req(&req, timeout_secs, max_output)
    }

    pub fn call_mem(
        &mut self,
        action: &str,
        key: Option<&str>,
        value: Option<&Value>,
        sql: Option<&str>,
    ) -> Result<Value> {
        self.call_mem_req(action, key, value, sql, None, None)
    }

    pub fn call_mem_req(
        &mut self,
        action: &str,
        key: Option<&str>,
        value: Option<&Value>,
        sql: Option<&str>,
        load: Option<&[Value]>,
        out: Option<&str>,
    ) -> Result<Value> {
        self.call_mem_req_ext(action, key, value, sql, load, out, None)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn call_mem_req_ext(
        &mut self,
        action: &str,
        key: Option<&str>,
        value: Option<&Value>,
        sql: Option<&str>,
        load: Option<&[Value]>,
        out: Option<&str>,
        extra: Option<&serde_json::Map<String, Value>>,
    ) -> Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        let cwd = std::env::current_dir()
            .ok()
            .map(|p| p.to_string_lossy().into_owned());
        let mut obj = serde_json::Map::new();
        obj.insert("id".to_string(), json!(id));
        obj.insert("op".to_string(), json!("mem"));
        obj.insert("action".to_string(), json!(action));
        if let Some(k) = key {
            obj.insert("key".to_string(), json!(k));
        }
        if let Some(v) = value {
            obj.insert("value".to_string(), v.clone());
        }
        if let Some(s) = sql {
            obj.insert("sql".to_string(), json!(s));
        }
        if let Some(specs) = load.filter(|s| !s.is_empty()) {
            obj.insert("load".to_string(), Value::Array(specs.to_vec()));
        }
        if let Some(o) = out.filter(|s| !s.trim().is_empty()) {
            obj.insert("out".to_string(), json!(o));
        }
        if let Some(c) = cwd {
            obj.insert("cwd".to_string(), json!(c));
        }
        if let Some(extra_map) = extra {
            for (k, v) in extra_map {
                obj.insert(k.clone(), v.clone());
            }
        }
        let req = Value::Object(obj);
        let resp = self.send_and_recv(&req, 0)?;
        if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
            let result = resp.get("result").cloned().unwrap_or(Value::Null);
            // `queries` results come as JSON text: the worker's serde_json would sort their keys,
            // this binary's keeps them (`preserve_order`).
            match result.get("__boiler_ordered_json").and_then(Value::as_str) {
                Some(text) => Ok(serde_json::from_str(text)?),
                None => Ok(result),
            }
        } else {
            let err = resp
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown worker mem error");
            bail!("{err}");
        }
    }
}

impl Drop for WarmWorker {
    fn drop(&mut self) {
        if matches!(self.transport, Transport::Stdio { .. }) {
            self.reset();
        }
    }
}

#[cfg(unix)]
fn kill_daemon_by_pidfile(sock_path: &Path) -> Vec<String> {
    let pid_path = sock_path.with_extension("pid");
    let pid = std::fs::read_to_string(&pid_path)
        .ok()
        .and_then(|raw| raw.trim().parse::<i32>().ok())
        .filter(|pid| *pid > 0);
    let running = pid.map_or(Vec::new(), |pid| crate::runner::stop_tree(pid as u32));
    let _ = std::fs::remove_file(&pid_path);
    let _ = std::fs::remove_file(sock_path);
    running
}

/// The daemon's stderr goes to `<sock>.log` (no reader could drain a pipe after we return).
#[cfg(unix)]
fn daemon_log_tail(sock_path: &Path) -> String {
    format_stderr_tail(
        &std::fs::read_to_string(sock_path.with_extension("log")).unwrap_or_default(),
    )
}

#[cfg(unix)]
const SANDBOX_BLOCKED: &str = "daemon socket connect blocked by OS/sandbox";

#[cfg(unix)]
fn connect_or_spawn_daemon(sock_path: &Path) -> Result<UnixStream> {
    match UnixStream::connect(sock_path) {
        Ok(s) => return Ok(s),
        Err(e) if e.kind() == ErrorKind::PermissionDenied => {
            bail!("{SANDBOX_BLOCKED} at {}", sock_path.display());
        }
        Err(_) => {}
    }
    if std::env::var("BOILER_NO_WORKER").as_deref() == Ok("1")
        || std::env::var("BOILER_NO_DAEMON").as_deref() == Ok("1")
    {
        bail!("warm daemon disabled via environment");
    }
    let bin = find_worker_bin().ok_or_else(|| anyhow!("boiler_worker binary not found"))?;
    let idle = std::env::var("BOILER_DAEMON_IDLE_SECS").unwrap_or_else(|_| "300".to_string());
    // O_NOFOLLOW: /tmp is shared, so never follow a symlink planted at the log path.
    let log = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(sock_path.with_extension("log"))
        .map(Stdio::from)
        .unwrap_or_else(|_| Stdio::null());
    let mut child = Command::new(&bin)
        .arg("--serve")
        .arg(sock_path)
        .arg("--idle-secs")
        .arg(&idle)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .with_context(|| format!("failed to spawn boiler_worker daemon at {}", bin.display()))?;

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut child_exited_ok = false;
    loop {
        match UnixStream::connect(sock_path) {
            Ok(s) => return Ok(s),
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                if !child_exited_ok {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                let _ = std::fs::remove_file(sock_path);
                let _ = std::fs::remove_file(sock_path.with_extension("pid"));
                bail!("{SANDBOX_BLOCKED} at {}", sock_path.display());
            }
            Err(_) => {}
        }
        if !child_exited_ok {
            if let Ok(Some(status)) = child.try_wait() {
                if status.success() {
                    // Another racing daemon already won the flock and is binding `sock_path`.
                    child_exited_ok = true;
                } else {
                    bail!(
                        "boiler_worker daemon at {} exited early with {status}{}",
                        bin.display(),
                        daemon_log_tail(sock_path)
                    );
                }
            }
        }
        if Instant::now() >= deadline {
            if !child_exited_ok {
                let _ = child.kill();
                let _ = child.wait();
            }
            bail!(
                "timed out waiting for boiler_worker daemon socket at {}{}",
                sock_path.display(),
                daemon_log_tail(sock_path)
            );
        }
        thread::sleep(Duration::from_millis(5));
    }
}

/// Connect to (or start) the daemon; on a start failure print one note, since every caller then
/// runs the script directly. A sandbox that blocks the socket stays silent (expected there).
#[cfg(unix)]
pub fn daemon_available_or_spawn(sock_path: &Path) -> bool {
    match connect_or_spawn_daemon(sock_path) {
        Ok(_) => true,
        Err(e) => {
            if !e.to_string().starts_with(SANDBOX_BLOCKED) {
                note_fallback(&e);
            }
            false
        }
    }
}

#[cfg(not(unix))]
pub fn daemon_available_or_spawn(_sock_path: &Path) -> bool {
    false
}

#[cfg(unix)]
pub fn daemon_status(sock_path: &Path) -> Result<Option<u32>> {
    let Ok(mut stream) = UnixStream::connect(sock_path) else {
        return Ok(None);
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    stream.write_all(b"{\"id\":1,\"op\":\"ping\"}\n")?;
    stream.flush()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let resp: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
    if resp.get("ok").and_then(|v| v.as_bool()) == Some(true) {
        Ok(resp.get("pid").and_then(|v| v.as_u64()).map(|p| p as u32))
    } else {
        Ok(None)
    }
}

#[cfg(unix)]
pub fn daemon_start(sock_path: &Path) -> Result<u32> {
    let mut stream = connect_or_spawn_daemon(sock_path)?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    stream.write_all(b"{\"id\":1,\"op\":\"ping\"}\n")?;
    stream.flush()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let resp: Value = serde_json::from_str(&line)?;
    Ok(resp.get("pid").and_then(|v| v.as_u64()).unwrap_or(0) as u32)
}

#[cfg(unix)]
pub fn daemon_stop(sock_path: &Path) -> Result<bool> {
    let Ok(mut stream) = UnixStream::connect(sock_path) else {
        let _ = std::fs::remove_file(sock_path);
        let _ = std::fs::remove_file(sock_path.with_extension("pid"));
        return Ok(false);
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.write_all(b"{\"id\":1,\"op\":\"shutdown\"}\n");
    let _ = stream.flush();
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    let _ = reader.read_line(&mut line);

    let deadline = Instant::now() + Duration::from_millis(500);
    while sock_path.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    let _ = std::fs::remove_file(sock_path);
    let _ = std::fs::remove_file(sock_path.with_extension("pid"));
    Ok(true)
}

#[cfg(not(unix))]
pub fn daemon_status(_sock_path: &Path) -> Result<Option<u32>> {
    Ok(None)
}

#[cfg(not(unix))]
pub fn daemon_start(_sock_path: &Path) -> Result<u32> {
    bail!("boiler daemon is only supported on Unix")
}

#[cfg(not(unix))]
pub fn daemon_stop(_sock_path: &Path) -> Result<bool> {
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_worker_bin_env_override() {
        let prev = std::env::var("BOILER_WORKER_BIN").ok();
        let tmp_bin = std::env::temp_dir().join(format!(
            "boiler_worker_test_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::write(&tmp_bin, b"stub").unwrap();
        std::env::set_var("BOILER_WORKER_BIN", &tmp_bin);
        assert_eq!(find_worker_bin().as_deref(), Some(tmp_bin.as_path()));

        let missing = tmp_bin.with_extension("missing");
        std::env::set_var("BOILER_WORKER_BIN", &missing);
        assert_ne!(find_worker_bin().as_deref(), Some(missing.as_path()));

        let _ = std::fs::remove_file(&tmp_bin);
        match prev {
            Some(v) => std::env::set_var("BOILER_WORKER_BIN", v),
            None => std::env::remove_var("BOILER_WORKER_BIN"),
        }
    }

    #[test]
    fn test_workspace_daemon_socket_scoping() {
        let base = std::env::temp_dir().join(format!("boiler_ws_scope_{}", std::process::id()));
        let ws_a = base.join("ws_a");
        let ws_a_sub = ws_a.join("packages/app");
        let ws_b = base.join("ws_b");
        let prelude = base.join("prelude");
        std::fs::create_dir_all(ws_a.join(".boiler")).unwrap();
        std::fs::create_dir_all(&ws_a_sub).unwrap();
        std::fs::create_dir_all(ws_b.join(".git")).unwrap();
        std::fs::create_dir_all(&prelude).unwrap();

        let s_a_root = daemon_socket_path_for(&prelude, &ws_a, "workspace");
        let s_a_sub = daemon_socket_path_for(&prelude, &ws_a_sub, "workspace");
        let s_b = daemon_socket_path_for(&prelude, &ws_b, "workspace");
        assert_eq!(s_a_root, s_a_sub);
        assert_ne!(s_a_root, s_b);
        assert!(s_a_root.to_string_lossy().len() < 80);

        let g_a = daemon_socket_path_for(&prelude, &ws_a, "global");
        let g_b = daemon_socket_path_for(&prelude, &ws_b, "global");
        assert_eq!(g_a, g_b);

        let _ = std::fs::remove_dir_all(&base);
    }
}
