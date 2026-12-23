#[cfg(not(unix))]
fn main() {
    eprintln!("boiler_worker is only supported on Unix platforms");
    std::process::exit(1);
}

#[cfg(all(unix, target_os = "macos", target_arch = "aarch64"))]
mod macho_jit;

#[cfg(unix)]
fn main() {
    if let Err(e) = unix_worker::run() {
        eprintln!("boiler_worker fatal: {e}");
        std::process::exit(1);
    }
}

#[cfg(unix)]
mod unix_worker {
    use boiler_prelude::libc;
    use boiler_prelude::serde_json::{self, json, Value};
    use std::collections::HashMap;
    use std::ffi::{CStr, CString};
    use std::fs::{self, File, OpenOptions};
    use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::io::{AsRawFd, RawFd};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    type CdylibEntry = unsafe extern "C-unwind" fn() -> i32;

    struct FdGuard(RawFd);

    impl Drop for FdGuard {
        fn drop(&mut self) {
            if self.0 >= 0 {
                unsafe {
                    libc::close(self.0);
                }
            }
        }
    }

    struct TempPathGuard(PathBuf);

    impl Drop for TempPathGuard {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    struct EnvRestoreGuard {
        saved_env: Vec<(String, Option<String>)>,
        orig_cwd: Option<PathBuf>,
    }

    impl EnvRestoreGuard {
        fn new(orig_cwd: Option<PathBuf>) -> Self {
            Self {
                saved_env: Vec::new(),
                orig_cwd,
            }
        }

        fn set(&mut self, key: &str, val: Option<&str>) {
            if !self.saved_env.iter().any(|(k, _)| k == key) {
                self.saved_env
                    .push((key.to_string(), std::env::var(key).ok()));
            }
            match val {
                Some(v) => std::env::set_var(key, v),
                None => std::env::remove_var(key),
            }
        }
    }

    impl Drop for EnvRestoreGuard {
        fn drop(&mut self) {
            for (k, prev) in self.saved_env.drain(..).rev() {
                match prev {
                    Some(v) => std::env::set_var(&k, v),
                    None => std::env::remove_var(&k),
                }
            }
            if let Some(ref cwd) = self.orig_cwd {
                let _ = std::env::set_current_dir(cwd);
            }
        }
    }

    unsafe fn dlerror_string() -> String {
        let ptr = libc::dlerror();
        if ptr.is_null() {
            "unknown dlerror".to_string()
        } else {
            CStr::from_ptr(ptr).to_string_lossy().into_owned()
        }
    }

    fn write_json_line<W: Write>(out: &mut W, val: &Value) -> io::Result<()> {
        let mut s = serde_json::to_string(val).unwrap_or_else(|e| {
            format!(
                "{{\"id\":0,\"ok\":false,\"error\":{}}}",
                serde_json::to_string(&e.to_string())
                    .unwrap_or_else(|_| "\"serialize error\"".to_string())
            )
        });
        s.push('\n');
        out.write_all(s.as_bytes())?;
        out.flush()
    }

    fn read_capture_file(f: &mut File) -> String {
        let _ = f.seek(SeekFrom::Start(0));
        let mut buf = Vec::new();
        let _ = f.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    }

    fn reset_capture_file(f: &mut File) -> io::Result<()> {
        f.set_len(0)?;
        f.seek(SeekFrom::Start(0))?;
        Ok(())
    }

    fn restore_cwd(orig_cwd: &Option<PathBuf>) {
        if let Some(ref cwd) = orig_cwd {
            let _ = std::env::set_current_dir(cwd);
        }
    }

    fn load_mem_specs(specs: &[Value]) -> Result<Vec<Value>, String> {
        let derived_tables = boiler_prelude::derive_sql_table_names(specs);
        let mut loaded = Vec::with_capacity(specs.len());
        for (spec, table) in specs.iter().zip(derived_tables) {
            let path = spec
                .get("path")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "missing `path` in load spec".to_string())?;
            let sheet = spec.get("sheet").and_then(|v| v.as_str());
            let filter_regex = spec.get("filter_regex").and_then(|v| v.as_str());
            let indexes: Vec<String> = match spec.get("index") {
                Some(Value::Array(arr)) => arr
                    .iter()
                    .filter_map(|v| v.as_str().map(str::trim))
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect(),
                Some(Value::String(s)) if !s.trim().is_empty() => s
                    .split(',')
                    .map(str::trim)
                    .filter(|x| !x.is_empty())
                    .map(str::to_string)
                    .collect(),
                _ => Vec::new(),
            };
            let info = boiler_prelude::mem_sql_load_cached_opts(
                &table,
                path,
                sheet,
                filter_regex,
                &indexes,
            )
            .map_err(|e| format!("{e:#}"))?;
            loaded.push(info);
        }
        Ok(loaded)
    }

    fn handle_mem(req: &Value, id: u64) -> Value {
        let orig_cwd = std::env::current_dir().ok();
        let _env_guard = EnvRestoreGuard::new(orig_cwd);
        if let Some(cwd) = req
            .get("cwd")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Err(e) = std::env::set_current_dir(cwd) {
                return json!({
                    "id": id,
                    "ok": false,
                    "error": format!("failed to set cwd `{cwd}`: {e}"),
                });
            }
        }

        let action = req.get("action").and_then(|v| v.as_str()).unwrap_or("");
        let res: Result<Value, String> = match action {
            "list" => boiler_prelude::mem_keys()
                .map(|keys| json!(keys))
                .map_err(|e| format!("{e:#}")),
            "get" => {
                let key = req.get("key").and_then(|v| v.as_str()).unwrap_or("");
                boiler_prelude::mem_get(key).map_err(|e| format!("{e:#}"))
            }
            "set" => {
                let key = req.get("key").and_then(|v| v.as_str()).unwrap_or("");
                let val = req.get("value").cloned().unwrap_or(Value::Null);
                boiler_prelude::mem_set(key, &val)
                    .map(|()| Value::Null)
                    .map_err(|e| format!("{e:#}"))
            }
            "rm" => {
                let key = req.get("key").and_then(|v| v.as_str()).unwrap_or("");
                boiler_prelude::mem_rm(key)
                    .map(|existed| json!(existed))
                    .map_err(|e| format!("{e:#}"))
            }
            "clear" => boiler_prelude::mem_clear()
                .map(|()| Value::Null)
                .map_err(|e| format!("{e:#}")),
            "tables" => boiler_prelude::mem_sql_list_tables()
                .map(|tables| json!({ "tables": tables }))
                .map_err(|e| format!("{e:#}")),
            "inspect" => {
                let path = req
                    .get("path")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(".");
                boiler_prelude::mem_inspect_path(path).map_err(|e| format!("{e:#}"))
            }
            "load" => {
                let specs = req
                    .get("load")
                    .and_then(|v| v.as_array())
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                if specs.is_empty() {
                    Err("missing `load` array or `path`".to_string())
                } else {
                    load_mem_specs(specs).map(|loaded| json!({ "loaded": loaded }))
                }
            }
            "sql" => (|| {
                let specs = req
                    .get("load")
                    .and_then(|v| v.as_array())
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                let loaded = if specs.is_empty() {
                    Vec::new()
                } else {
                    load_mem_specs(specs)?
                };
                let out_path = req
                    .get("out")
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty());

                // `[[name, sql], ...]` keeps the order the client wrote; an object is also taken
                // (this worker's serde_json sorts object keys).
                let qpairs: Vec<(&str, &Value)> = match req.get("queries") {
                    Some(Value::Array(arr)) => arr
                        .iter()
                        .filter_map(|p| Some((p.get(0)?.as_str()?, p.get(1)?)))
                        .collect(),
                    Some(Value::Object(m)) => m.iter().map(|(k, v)| (k.as_str(), v)).collect(),
                    _ => Vec::new(),
                };
                if !qpairs.is_empty() {
                    let mut qlist = Vec::with_capacity(qpairs.len());
                    for (k, v) in qpairs {
                        let Some(qs) = v.as_str().map(str::trim).filter(|s| !s.is_empty()) else {
                            return Err(format!("query `{k}` must be a non-empty SQL string"));
                        };
                        qlist.push((k.to_string(), qs.to_string()));
                    }
                    let flatten = req.get("flatten").and_then(|v| v.as_bool()).unwrap_or(true);
                    let max_rows =
                        req.get("max_rows").and_then(|v| v.as_u64()).unwrap_or(200) as usize;
                    let mut text = boiler_prelude::mem_sql_run_queries(
                        &qlist,
                        flatten,
                        out_path.map(Path::new),
                        max_rows,
                    )
                    .map_err(|e| {
                        // Tables loaded by this call stay loaded; say so, so the retry skips `path`.
                        let names: Vec<String> = loaded
                            .iter()
                            .map(|l| {
                                format!(
                                    "{} ({} rows)",
                                    l["table"].as_str().unwrap_or("?"),
                                    l["rows"]
                                )
                            })
                            .collect();
                        if names.is_empty() {
                            format!("{e:#}")
                        } else {
                            format!("{e:#}\nloaded and still available: {}", names.join(", "))
                        }
                    })?;
                    if !loaded.is_empty() {
                        text.pop(); // the object's closing `}`
                        text.push_str(&format!(",\"loaded\":{}}}", Value::Array(loaded)));
                    }
                    // Sent as text: parsing it here would sort its keys again.
                    return Ok(json!({ "__boiler_ordered_json": text }));
                }

                let sql = req.get("sql").and_then(|v| v.as_str()).unwrap_or("");
                if sql.trim().is_empty() {
                    if loaded.is_empty() {
                        return Err("missing `sql` query".to_string());
                    }
                    return Ok(json!({ "loaded": loaded }));
                }
                let mut out_obj = serde_json::Map::new();
                if !loaded.is_empty() {
                    out_obj.insert("loaded".to_string(), Value::Array(loaded));
                }
                if let Some(out_file) = out_path {
                    let title = req.get("title").and_then(|v| v.as_str());
                    let n = boiler_prelude::mem_sql_write_query_opts(sql, out_file, title)
                        .map_err(|e| format!("{e:#}"))?;
                    out_obj.insert("written_path".to_string(), json!(out_file));
                    out_obj.insert("written_rows".to_string(), json!(n));
                    out_obj.extend(boiler_prelude::mem_written_info(out_file));
                } else {
                    let res = boiler_prelude::mem_sql_run(sql).map_err(|e| format!("{e:#}"))?;
                    if let Some(Value::Array(mut rows)) = res.get("rows").cloned() {
                        let max_rows =
                            req.get("max_rows").and_then(|v| v.as_u64()).unwrap_or(200) as usize;
                        if max_rows > 0 && rows.len() > max_rows {
                            let total_rows = rows.len();
                            rows.truncate(max_rows);
                            out_obj.insert("truncated".to_string(), json!(true));
                            out_obj.insert("total_rows".to_string(), json!(total_rows));
                        }
                        out_obj.insert("rows".to_string(), Value::Array(rows));
                    } else {
                        out_obj.insert("affected".to_string(), res["affected"].clone());
                    }
                }
                Ok(Value::Object(out_obj))
            })(),
            other => Err(format!("unknown mem action `{other}`")),
        };
        match res {
            Ok(result) => json!({ "id": id, "ok": true, "result": result }),
            Err(error) => json!({ "id": id, "ok": false, "error": error }),
        }
    }

    struct WorkerState {
        pid: u32,
        devnull_file: File,
        orig_stderr_guard: FdGuard,
        out_file: File,
        err_file: File,
        stdin_path: PathBuf,
        _stdin_guard: TempPathGuard,
        loaded_libs: HashMap<PathBuf, *mut libc::c_void>,
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        loaded_jits: HashMap<PathBuf, super::macho_jit::LoadedJit>,
    }

    impl WorkerState {
        fn init(redirect_stdout_to_devnull: bool) -> io::Result<Self> {
            std::env::set_var("BOILER_WORKER_MODE", "1");

            let orig_stderr_fd = unsafe { libc::dup(2) };
            if orig_stderr_fd < 0 {
                return Err(io::Error::last_os_error());
            }
            let orig_stderr_guard = FdGuard(orig_stderr_fd);

            let devnull_file = OpenOptions::new()
                .read(true)
                .write(true)
                .open("/dev/null")?;
            if redirect_stdout_to_devnull && unsafe { libc::dup2(devnull_file.as_raw_fd(), 1) } < 0
            {
                return Err(io::Error::last_os_error());
            }

            let pid = std::process::id();
            let out_path = PathBuf::from(format!("/tmp/boiler_worker_{pid}_out"));
            let err_path = PathBuf::from(format!("/tmp/boiler_worker_{pid}_err"));
            let out_file = OpenOptions::new()
                .create(true)
                .truncate(true)
                .read(true)
                .write(true)
                .open(&out_path)?;
            let _ = fs::remove_file(&out_path);

            let err_file = OpenOptions::new()
                .create(true)
                .truncate(true)
                .read(true)
                .write(true)
                .open(&err_path)?;
            let _ = fs::remove_file(&err_path);

            let stdin_path = PathBuf::from(format!("/tmp/boiler_worker_{pid}.stdin"));
            let stdin_guard = TempPathGuard(stdin_path.clone());

            Ok(Self {
                pid,
                devnull_file,
                orig_stderr_guard,
                out_file,
                err_file,
                stdin_path,
                _stdin_guard: stdin_guard,
                loaded_libs: HashMap::new(),
                #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
                loaded_jits: HashMap::new(),
            })
        }

        fn execute_entry(&mut self, id: u64, req: &Value, entry: CdylibEntry) -> Value {
            let cwd = req.get("cwd").and_then(|v| v.as_str()).unwrap_or("");
            let args: Vec<String> = req
                .get("args")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let stdin_opt = req.get("stdin").and_then(|v| v.as_str());
            let env_pairs: Vec<(String, String)> = req
                .get("env")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|pair| {
                            let items = pair.as_array()?;
                            let k = items.first()?.as_str()?.to_string();
                            let v = items.get(1)?.as_str()?.to_string();
                            Some((k, v))
                        })
                        .collect()
                })
                .unwrap_or_default();

            let orig_cwd = std::env::current_dir().ok();
            if !cwd.is_empty() {
                if let Err(e) = std::env::set_current_dir(cwd) {
                    return json!({
                        "id": id,
                        "exit_code": 1,
                        "stdout": "",
                        "stderr": format!("boiler_worker: failed to set cwd `{cwd}`: {e}"),
                        "exec_ms": 0.0,
                    });
                }
            }

            let mut env_guard = EnvRestoreGuard::new(orig_cwd);
            let args_json = serde_json::to_string(&args).unwrap_or_else(|_| "[]".to_string());
            env_guard.set("BOILER_WORKER_ARGS_JSON", Some(&args_json));

            if let Some(stdin_text) = stdin_opt {
                if let Err(e) = fs::write(&self.stdin_path, stdin_text.as_bytes()) {
                    drop(env_guard);
                    return json!({
                        "id": id,
                        "exit_code": 1,
                        "stdout": "",
                        "stderr": format!("boiler_worker: failed to write stdin file: {e}"),
                        "exec_ms": 0.0,
                    });
                }
                let stdin_str = self.stdin_path.to_string_lossy().into_owned();
                env_guard.set("BOILER_WORKER_STDIN_FILE", Some(&stdin_str));
            } else {
                let _ = fs::remove_file(&self.stdin_path);
                env_guard.set("BOILER_WORKER_STDIN_FILE", None);
            }

            for (k, v) in &env_pairs {
                env_guard.set(k, Some(v));
            }

            if let Err(e) = reset_capture_file(&mut self.out_file)
                .and_then(|()| reset_capture_file(&mut self.err_file))
            {
                drop(env_guard);
                return json!({
                    "id": id,
                    "exit_code": 1,
                    "stdout": "",
                    "stderr": format!("boiler_worker: failed resetting capture fds: {e}"),
                    "exec_ms": 0.0,
                });
            }
            let _ = io::stdout().flush();
            let _ = io::stderr().flush();

            unsafe {
                libc::dup2(self.out_file.as_raw_fd(), 1);
                libc::dup2(self.err_file.as_raw_fd(), 2);
            }

            let t0 = Instant::now();
            // On panic, the panic hook already wrote `thread '..' panicked at ..` to stderr.
            let code =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { entry() }))
                    .unwrap_or(101);
            let exec_ms = t0.elapsed().as_secs_f64() * 1000.0;

            let _ = io::stdout().flush();
            let _ = io::stderr().flush();
            unsafe {
                libc::fflush(std::ptr::null_mut());
                libc::dup2(self.devnull_file.as_raw_fd(), 1);
                libc::dup2(self.orig_stderr_guard.0, 2);
            }

            let stdout_str = read_capture_file(&mut self.out_file);
            let stderr_str = read_capture_file(&mut self.err_file);
            let _ = fs::remove_file(&self.stdin_path);
            drop(env_guard);

            json!({
                "id": id,
                "exit_code": code,
                "stdout": stdout_str,
                "stderr": stderr_str,
                "exec_ms": exec_ms,
            })
        }

        fn handle_run_dylib(&mut self, id: u64, req: &Value) -> Value {
            let dylib = req.get("dylib").and_then(|v| v.as_str()).unwrap_or("");
            if dylib.is_empty() {
                return json!({
                    "id": id,
                    "exit_code": 1,
                    "stdout": "",
                    "stderr": "boiler_worker: missing `dylib` path in run request",
                    "exec_ms": 0.0,
                });
            }
            let dylib_path = PathBuf::from(dylib);
            let handle = if let Some(&h) = self.loaded_libs.get(&dylib_path) {
                h
            } else {
                let c_path = match CString::new(dylib.as_bytes()) {
                    Ok(c) => c,
                    Err(e) => {
                        return json!({
                            "id": id,
                            "exit_code": 1,
                            "stdout": "",
                            "stderr": format!("boiler_worker: invalid dylib path `{dylib}`: {e}"),
                            "exec_ms": 0.0,
                        });
                    }
                };
                let h = unsafe { libc::dlopen(c_path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
                if h.is_null() {
                    let err = unsafe { dlerror_string() };
                    return json!({
                        "id": id,
                        "exit_code": 1,
                        "stdout": "",
                        "stderr": format!("boiler_worker: dlopen failed for `{dylib}`: {err}"),
                        "exec_ms": 0.0,
                    });
                }
                self.loaded_libs.insert(dylib_path, h);
                h
            };

            unsafe {
                libc::dlerror();
            }
            let sym_name =
                CString::new("boiler_cdylib_entry").expect("static symbol name has no NUL");
            let sym = unsafe { libc::dlsym(handle, sym_name.as_ptr()) };
            if sym.is_null() {
                let err = unsafe { dlerror_string() };
                return json!({
                    "id": id,
                    "exit_code": 1,
                    "stdout": "",
                    "stderr": format!("boiler_worker: dlsym(boiler_cdylib_entry) failed for `{dylib}`: {err}"),
                    "exec_ms": 0.0,
                });
            }
            let entry: CdylibEntry = unsafe { std::mem::transmute(sym) };
            let orig_cwd = std::env::current_dir().ok();
            let resp = self.execute_entry(id, req, entry);
            restore_cwd(&orig_cwd);
            resp
        }

        fn handle_run_obj(&mut self, id: u64, req: &Value) -> Value {
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            {
                let obj = req.get("obj").and_then(|v| v.as_str()).unwrap_or("");
                if obj.is_empty() {
                    return json!({
                        "id": id,
                        "jit_unsupported": true,
                        "exit_code": 1,
                        "stdout": "",
                        "stderr": "boiler_worker: missing `obj` path in run_obj request",
                        "exec_ms": 0.0,
                    });
                }
                let obj_path = PathBuf::from(obj);
                let reload = req.get("reload").and_then(|v| v.as_bool()) == Some(true);
                if reload {
                    self.loaded_jits.remove(&obj_path);
                }
                let entry = if let Some(loaded) = self.loaded_jits.get(&obj_path) {
                    loaded.entry
                } else {
                    let packs = req.get("packs").and_then(|v| v.as_array());
                    let packs: Vec<&str> = packs
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_str())
                        .collect();
                    match super::macho_jit::load_object(&obj_path, &packs) {
                        Ok(loaded) => {
                            let e = loaded.entry;
                            self.loaded_jits.insert(obj_path, loaded);
                            e
                        }
                        Err(e) => {
                            return json!({
                                "id": id,
                                "jit_unsupported": true,
                                "exit_code": 1,
                                "stdout": "",
                                "stderr": e.to_string(),
                                "exec_ms": 0.0,
                            });
                        }
                    }
                };
                let orig_cwd = std::env::current_dir().ok();
                let resp = self.execute_entry(id, req, entry);
                restore_cwd(&orig_cwd);
                resp
            }
            #[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
            {
                let _ = req;
                json!({
                    "id": id,
                    "jit_unsupported": true,
                    "exit_code": 1,
                    "stdout": "",
                    "stderr": "in-process Mach-O JIT only enabled on macOS aarch64",
                    "exec_ms": 0.0,
                })
            }
        }

        fn handle_request(&mut self, req: &Value) -> (Value, bool) {
            let id = req.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
            let op = req.get("op").and_then(|v| v.as_str()).unwrap_or("run");
            match op {
                "ping" => (json!({ "id": id, "ok": true, "pid": self.pid }), false),
                "shutdown" => (json!({ "id": id, "ok": true }), true),
                "mem" => (handle_mem(req, id), false),
                "run_obj" => (self.handle_run_obj(id, req), false),
                "run" | "" => (self.handle_run_dylib(id, req), false),
                other => (
                    json!({
                        "id": id,
                        "ok": false,
                        "exit_code": 1,
                        "stdout": "",
                        "stderr": format!("unknown worker op `{other}`"),
                        "exec_ms": 0.0,
                    }),
                    false,
                ),
            }
        }
    }

    fn run_stdio_loop() -> io::Result<()> {
        let proto_out_fd = unsafe { libc::dup(1) };
        if proto_out_fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut proto_out =
            unsafe { <File as std::os::unix::io::FromRawFd>::from_raw_fd(proto_out_fd) };
        let mut state = WorkerState::init(true)?;

        let stdin = io::stdin();
        let reader = BufReader::new(stdin.lock());
        for line_res in reader.lines() {
            let line = line_res?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let req: Value = match serde_json::from_str(trimmed) {
                Ok(v) => v,
                Err(e) => {
                    write_json_line(
                        &mut proto_out,
                        &json!({
                            "id": 0,
                            "ok": false,
                            "error": format!("invalid request JSON: {e}"),
                        }),
                    )?;
                    continue;
                }
            };
            let (resp, should_stop) = state.handle_request(&req);
            write_json_line(&mut proto_out, &resp)?;
            if should_stop {
                break;
            }
        }
        Ok(())
    }

    struct SocketCleanup(PathBuf, PathBuf);
    impl Drop for SocketCleanup {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
            let _ = fs::remove_file(&self.1);
        }
    }

    fn run_socket_server(sock_path: &Path, idle_secs: u64) -> io::Result<()> {
        if let Some(parent) = sock_path.parent() {
            fs::create_dir_all(parent)?;
        }
        // Coordinate concurrent daemon startups with a non-blocking exclusive flock.
        let lock_path = sock_path.with_extension("lock");
        let _lock_file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(&lock_path)?;
        let flock_rc =
            unsafe { libc::flock(_lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if flock_rc < 0 {
            let err = io::Error::last_os_error();
            let would_block = err.kind() == io::ErrorKind::WouldBlock
                || err.raw_os_error() == Some(libc::EWOULDBLOCK)
                || err.raw_os_error() == Some(libc::EAGAIN);
            if would_block {
                // Another live daemon already holds the lock for this socket.
                return Ok(());
            }
            return Err(err);
        }

        if sock_path.exists() {
            if UnixStream::connect(sock_path).is_ok() {
                // Another healthy daemon already serves this socket.
                return Ok(());
            }
            let _ = fs::remove_file(sock_path);
        }

        let listener = UnixListener::bind(sock_path)?;
        let pid_path = sock_path.with_extension("pid");
        let _ = fs::write(&pid_path, std::process::id().to_string().as_bytes());
        let _cleanup = SocketCleanup(sock_path.to_path_buf(), pid_path);
        let _ = fs::set_permissions(sock_path, fs::Permissions::from_mode(0o600));

        let mut state = WorkerState::init(true)?;
        boiler_prelude::__boiler_init_tls();
        let mut last_active = Instant::now();
        let idle_limit = Duration::from_secs(idle_secs.max(5));

        loop {
            let elapsed = last_active.elapsed();
            if elapsed >= idle_limit {
                break;
            }
            let rem_ms = (idle_limit - elapsed).as_millis().min(30_000) as libc::c_int;
            let mut pfd = libc::pollfd {
                fd: listener.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let ready = unsafe { libc::poll(&mut pfd, 1, rem_ms) };
            if ready < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(err);
            }
            if ready == 0 {
                continue;
            }

            let (stream, _) = match listener.accept() {
                Ok(pair) => pair,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            last_active = Instant::now();

            let mut write_stream = stream.try_clone()?;
            let mut reader = BufReader::new(stream);
            let mut line = String::new();
            let mut stop_server = false;
            // A client can go away at any time. This ends the connection and not the worker, which
            // has the tables of the session.
            loop {
                line.clear();
                if !matches!(reader.read_line(&mut line), Ok(n) if n > 0) {
                    break;
                }
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                last_active = Instant::now();
                let req: Value = match serde_json::from_str(trimmed) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = write_json_line(
                            &mut write_stream,
                            &json!({
                                "id": 0,
                                "ok": false,
                                "error": format!("invalid request JSON: {e}"),
                            }),
                        );
                        continue;
                    }
                };
                let (resp, should_stop) = state.handle_request(&req);
                let sent = write_json_line(&mut write_stream, &resp);
                if should_stop {
                    stop_server = true;
                }
                if should_stop || sent.is_err() {
                    break;
                }
            }
            if stop_server {
                break;
            }
        }
        Ok(())
    }

    pub fn run() -> io::Result<()> {
        let args: Vec<String> = std::env::args().collect();
        let mut serve_sock: Option<PathBuf> = None;
        let mut idle_secs: u64 = 300;

        let mut i = 1;
        while i < args.len() {
            match args[i].as_str() {
                "--serve" => {
                    i += 1;
                    if let Some(p) = args.get(i) {
                        serve_sock = Some(PathBuf::from(p));
                    } else {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "missing socket path after --serve",
                        ));
                    }
                }
                "--idle-secs" => {
                    i += 1;
                    if let Some(v) = args.get(i) {
                        idle_secs = v.parse().unwrap_or(300);
                    }
                }
                _ => {}
            }
            i += 1;
        }

        if let Some(sock) = serve_sock {
            // The daemon outlives the program that started it. A pipe of that program that it
            // kept open would make the reader of the pipe wait until the daemon ends.
            let open_max = unsafe { libc::sysconf(libc::_SC_OPEN_MAX) }.clamp(256, 65_536);
            for fd in 3..open_max as libc::c_int {
                unsafe { libc::close(fd) };
            }
            run_socket_server(&sock, idle_secs)
        } else {
            run_stdio_loop()
        }
    }
}
