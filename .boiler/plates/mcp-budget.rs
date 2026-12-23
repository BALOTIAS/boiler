use std::io::Write as _;
use std::process::{Command as ProcCommand, Stdio};

let boiler_bin = env_var("BOILER_BIN")
    .filter(|s| !s.trim().is_empty())
    .unwrap_or_else(|| "./target/release/boiler".to_string());
let boiler_abs = fs::canonicalize(&boiler_bin)
    .with_context(|| format!("missing boiler binary at {boiler_bin}"))?;

let payload = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n";

fn probe_mcp(bin: &Path, cwd: &Path, global_plates: Option<&Path>, payload: &str) -> Result<(usize, usize, usize, Vec<(String, usize)>)> {
    let mut child = ProcCommand::new(bin)
        .arg("mcp")
        .current_dir(cwd)
        .envs(global_plates.map(|dir| ("BOILER_GLOBAL_PLATES_DIR", dir)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(payload.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        bail!("boiler mcp exited {}: {}", out.status, String::from_utf8_lossy(&out.stderr));
    }
    let stdout = String::from_utf8(out.stdout)?;
    let lines: Vec<&str> = stdout.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.len() < 2 {
        bail!("expected 2 JSON-RPC response lines from boiler mcp, got {}", lines.len());
    }
    let init_bytes = lines[0].len();
    let tools_bytes = lines[1].len();
    let tools_resp: Value = serde_json::from_str(lines[1])?;
    let mut breakdown: Vec<(String, usize)> = Vec::new();
    if let Some(arr) = tools_resp.pointer("/result/tools").and_then(|v| v.as_array()) {
        for t in arr {
            let name = t.str_at("name").to_string();
            let sz = serde_json::to_string(t)?.len();
            breakdown.push((name, sz));
        }
    }
    Ok((init_bytes, tools_bytes, init_bytes + tools_bytes, breakdown))
}

let tmp_dir = std::env::temp_dir().join(format!("boiler_mcp_budget_{}", std::process::id()));
let _ = fs::remove_dir_all(&tmp_dir);
fs::create_dir_all(&tmp_dir)?;
// The plates of this user are no part of boiler.
let base_res = probe_mcp(&boiler_abs, &tmp_dir, Some(&tmp_dir), payload);
let _ = fs::remove_dir_all(&tmp_dir);
let (base_init, base_tools, base_total, base_breakdown) = base_res?;

let ws_cwd = env::current_dir()?;
let (ws_init, ws_tools, ws_total, ws_breakdown) = probe_mcp(&boiler_abs, &ws_cwd, None, payload)?;

const BUDGET_LIMIT: usize = 7500;
let summary = json!({
    "ok": base_total < BUDGET_LIMIT,
    "limit_bytes": BUDGET_LIMIT,
    "baseline": {
        "initialize_bytes": base_init,
        "tools_list_bytes": base_tools,
        "total_bytes": base_total,
        "tools": base_breakdown,
    },
    "workspace": {
        "initialize_bytes": ws_init,
        "tools_list_bytes": ws_tools,
        "total_bytes": ws_total,
        "tool_count": ws_breakdown.len(),
    }
});
println!("{}", serde_json::to_string_pretty(&summary)?);
if base_total >= BUDGET_LIMIT {
    bail!("baseline MCP initialize+tools/list ({base_total} B) exceeds < {BUDGET_LIMIT} B budget");
}
