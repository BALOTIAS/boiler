#!/usr/bin/env python3
"""Run head-to-head benchmarks: python3 vs naive cargo vs Boiler (bin, dlopen, daemon)."""
import json
import os
import statistics
import subprocess
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BOILER_BIN = ROOT / "target" / "release" / "boiler"
NAIVE_DIR = ROOT / "naive_cargo"
CARGO_HOME = str(ROOT / ".cargo_home")

NAIVE_PREAMBLE = r"""#![allow(unused_imports, dead_code, unused_variables)]
use anyhow::{Context, Result};
use rayon::prelude::*;
use regex::Regex;
use serde_json::{self, json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

trait ValExt {
    fn str_at(&self, key: &str) -> &str;
    fn has_str_in(&self, key: &str, pred: impl Fn(&str) -> bool) -> bool;
}
impl ValExt for Value {
    fn str_at(&self, key: &str) -> &str {
        self.get(key).and_then(|v| v.as_str()).unwrap_or("")
    }
    fn has_str_in(&self, key: &str, pred: impl Fn(&str) -> bool) -> bool {
        self.get(key).and_then(|v| v.as_array()).map(|a| a.as_slice()).unwrap_or(&[])
            .iter().any(|v| v.as_str().map(&pred).unwrap_or(false))
    }
}
fn read(path: impl AsRef<Path>) -> Result<String> {
    let p = path.as_ref();
    fs::read_to_string(p).with_context(|| format!("failed to read {}", p.display()))
}
fn json_file(path: impl AsRef<Path>) -> Result<Value> {
    Ok(serde_json::from_str(&read(path)?)?)
}
fn write_lines(path: impl AsRef<Path>, lines: &[String]) -> Result<()> {
    let file = fs::File::create(path.as_ref())?;
    let mut writer = BufWriter::new(file);
    for line in lines {
        writer.write_all(line.as_bytes())?;
        writer.write_all(b"\n")?;
    }
    writer.flush()?;
    Ok(())
}
fn top_n<K: Ord + Clone>(map: HashMap<K, usize>, n: usize) -> Vec<(K, usize)> {
    let mut vec: Vec<(K, usize)> = map.into_iter().collect();
    vec.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if n > 0 && vec.len() > n { vec.truncate(n); }
    vec
}
fn walk_files(dir: impl AsRef<Path>, exts: &[&str]) -> Vec<PathBuf> {
    WalkDir::new(dir.as_ref())
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            exts.iter().any(|ext| name.ends_with(ext))
        })
        .collect()
}
fn fnv1a_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in s.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
"""

WORKLOADS = [
    ("A: Tiny Routes JSON (53 KB)", "a_routes", 3),
    ("B: Laravel Log Forensics (300 MB)", "b_logs", 2),
    ("C: Monorepo Audit (5,000 files)", "c_monorepo", 2),
    ("D: JSONL PII Anonymizer (500k rows)", "d_anonymize", 2),
]


def run_cmd(cmd, cwd=ROOT, env=None):
    t0 = time.perf_counter()
    res = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True)
    dt_ms = (time.perf_counter() - t0) * 1000.0
    if res.returncode != 0:
        raise RuntimeError(f"Command failed ({cmd}):\nSTDOUT:\n{res.stdout}\nSTDERR:\n{res.stderr}")
    return res.stdout, res.stderr, dt_ms


def run_boiler(snippet_path: Path, flags: list[str]):
    out, err, wall_ms = run_cmd([str(BOILER_BIN), "run", str(snippet_path), *flags, "--timing"])
    timing = None
    for line in reversed(err.strip().splitlines()):
        if line.startswith("{") and "total_ms" in line:
            timing = json.loads(line)
            break
    if timing is None:
        raise RuntimeError(f"Missing timing JSON in stderr: {err}")
    return out, timing, wall_ms


def run_naive_cargo(snippet_path: Path, release: bool, run_idx: int):
    body = snippet_path.read_text()
    src = f"{NAIVE_PREAMBLE}\n// bench_{run_idx}_{release}\nfn main() -> Result<()> {{\n{body}\nOk(())\n}}\n"
    (NAIVE_DIR / "src" / "main.rs").write_text(src)
    env = os.environ.copy()
    env["CARGO_HOME"] = CARGO_HOME
    cmd = ["cargo", "run", "--manifest-path", str(NAIVE_DIR / "Cargo.toml"), "--offline", "--quiet"]
    if release:
        cmd.append("--release")
    out, _, wall_ms = run_cmd(cmd, cwd=ROOT, env=env)
    return out, wall_ms


def compile_vs_link_probe():
    prelude_dir = ROOT / "target" / "prelude" / "release"
    sysroot_lib = Path(
        subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    ) / "lib/rustlib/aarch64-apple-darwin/lib"
    src_text = (ROOT / "bench" / "workloads" / "a_routes.boiler.rs").read_text()
    wrapped = (
        "#![allow(unused_imports, dead_code, unused_variables)]\n"
        "use boiler_prelude::*;\nfn main() -> Result<()> {\n"
        f"{src_text}\nOk(())\n}}\n"
    )
    probe_rs = ROOT / ".boiler_cache" / "probe_a.rs"
    probe_rs.parent.mkdir(parents=True, exist_ok=True)
    probe_rs.write_text(wrapped)

    base = [
        "rustc", "--edition=2021", "-C", "opt-level=0", "-C", "debuginfo=0", "-C", "prefer-dynamic",
        "--extern", f"boiler_prelude={prelude_dir / 'libboiler_prelude.dylib'}",
        "-L", f"dependency={prelude_dir / 'deps'}",
        "-L", f"native={sysroot_lib}",
        "-C", f"link-arg=-Wl,-rpath,{prelude_dir}",
        "-C", f"link-arg=-Wl,-rpath,{sysroot_lib}",
    ]

    def med(extra_args):
        times = []
        for _ in range(3):
            _, _, ms = run_cmd([*base, *extra_args, str(probe_rs)])
            times.append(ms)
        return statistics.median(times)

    obj_out = ROOT / ".boiler_cache" / "probe_a.o"
    bin_out = ROOT / ".boiler_cache" / "probe_a_bin"
    dylib_out = ROOT / ".boiler_cache" / "probe_a.dylib"

    obj_ms = med(["--emit=obj", "-o", str(obj_out)])
    bin_ms = med(["--crate-type", "bin", "-o", str(bin_out)])
    dylib_ms = med(["--crate-type", "cdylib", "-o", str(dylib_out)])

    for f in (probe_rs, obj_out, bin_out, dylib_out):
        if f.exists():
            f.unlink()

    return {
        "emit_obj_ms": round(obj_ms, 2),
        "bin_compile_link_ms": round(bin_ms, 2),
        "bin_link_est_ms": round(bin_ms - obj_ms, 2),
        "cdylib_compile_link_ms": round(dylib_ms, 2),
        "cdylib_link_est_ms": round(dylib_ms - obj_ms, 2),
    }


def main():
    summary = []
    run_counter = 0

    for label, stem, reps in WORKLOADS:
        py_path = ROOT / "bench" / "workloads" / f"{stem}.py"
        boiler_path = ROOT / "bench" / "workloads" / f"{stem}.boiler.rs"

        py_text = py_path.read_text()
        boiler_text = boiler_path.read_text()

        print(f"\n=== {label} ===")

        # 1. Python
        py_times = []
        ref_out = None
        for _ in range(reps):
            out, _, ms = run_cmd(["python3", str(py_path)])
            if ref_out is None:
                ref_out = out
            else:
                assert out == ref_out
            py_times.append(ms)
        py_med = statistics.median(py_times)
        print(f"  python3:            {py_med:8.1f} ms")

        # 2. naive cargo dev & rel
        nc_dev_times, nc_rel_times = [], []
        for _ in range(reps):
            run_counter += 1
            out, ms = run_naive_cargo(boiler_path, False, run_counter)
            assert out == ref_out, f"Mismatch naive_cargo dev:\n{out}\nvs\n{ref_out}"
            nc_dev_times.append(ms)
        for _ in range(reps):
            run_counter += 1
            out, ms = run_naive_cargo(boiler_path, True, run_counter)
            assert out == ref_out, f"Mismatch naive_cargo rel:\n{out}\nvs\n{ref_out}"
            nc_rel_times.append(ms)
        nc_dev_med = statistics.median(nc_dev_times)
        nc_rel_med = statistics.median(nc_rel_times)
        print(f"  naive_cargo dev/rel:{nc_dev_med:8.1f} / {nc_rel_med:7.1f} ms")

        # 3. boiler bin fast (--no-cache)
        bin_fast_runs = []
        for _ in range(reps):
            out, t, _ = run_boiler(boiler_path, ["--no-cache"])
            assert out == ref_out, f"Mismatch boiler bin fast:\n{out}\nvs\n{ref_out}"
            bin_fast_runs.append((t["compile_ms"], t["exec_ms"], t["total_ms"]))
        bin_fast_compile = statistics.median(x[0] for x in bin_fast_runs)
        bin_fast_exec = statistics.median(x[1] for x in bin_fast_runs)
        bin_fast_total = statistics.median(x[2] for x in bin_fast_runs)
        print(f"  boiler bin fast:        compile={bin_fast_compile:6.1f} | exec={bin_fast_exec:6.1f} | total={bin_fast_total:7.1f} ms")

        # 4. boiler rel (--no-cache --release)
        bin_rel_runs = []
        for _ in range(reps):
            out, t, _ = run_boiler(boiler_path, ["--no-cache", "--release"])
            assert out == ref_out
            bin_rel_runs.append((t["compile_ms"], t["exec_ms"], t["total_ms"]))
        bin_rel_compile = statistics.median(x[0] for x in bin_rel_runs)
        bin_rel_exec = statistics.median(x[1] for x in bin_rel_runs)
        bin_rel_total = statistics.median(x[2] for x in bin_rel_runs)
        print(f"  boiler bin rel:         compile={bin_rel_compile:6.1f} | exec={bin_rel_exec:6.1f} | total={bin_rel_total:7.1f} ms")

        # 5. boiler cached (populate once, then measure cache hits)
        run_boiler(boiler_path, ["--release"])
        bin_cached_runs = []
        for _ in range(reps):
            out, t, _ = run_boiler(boiler_path, ["--release"])
            assert t["cache_hit"] is True and out == ref_out
            bin_cached_runs.append(t["total_ms"])
        bin_cached_total = statistics.median(bin_cached_runs)
        print(f"  boiler cached (rel):    total={bin_cached_total:6.1f} ms")

        summary.append({
            "label": label,
            "stem": stem,
            "py_lines": len(py_text.strip().splitlines()),
            "boiler_lines": len(boiler_text.strip().splitlines()),
            "py_chars": len(py_text.strip()),
            "boiler_chars": len(boiler_text.strip()),
            "py_ms": round(py_med, 2),
            "nc_dev_ms": round(nc_dev_med, 2),
            "nc_rel_ms": round(nc_rel_med, 2),
            "bin_fast_compile_ms": round(bin_fast_compile, 2),
            "bin_fast_exec_ms": round(bin_fast_exec, 2),
            "bin_fast_total_ms": round(bin_fast_total, 2),
            "bin_rel_compile_ms": round(bin_rel_compile, 2),
            "bin_rel_exec_ms": round(bin_rel_exec, 2),
            "bin_rel_total_ms": round(bin_rel_total, 2),
            "bin_cached_total_ms": round(bin_cached_total, 2),
        })

    # 6. Compile vs link probe on Workload A
    print("\n=== Compile vs Link Micro-Probe (Workload A, -O0) ===")
    probe = compile_vs_link_probe()
    print(f"  {probe}")

    # 7. Workload E: auto-heal
    print("\n=== E: Auto-Heal Test ===")
    heal_path = ROOT / "bench" / "workloads" / "e_autoheal.boiler.rs"
    out_eb, t_eb, _ = run_boiler(heal_path, ["--no-cache", "--auto-heal"])
    assert out_eb.strip() == "45" and t_eb["healed"] is True
    print(f"  bin:    {t_eb}")

    tmp_out = Path("/tmp/boiler_bench_out.jsonl")
    if tmp_out.exists():
        tmp_out.unlink()

    (ROOT / "bench" / "results.json").write_text(json.dumps({
        "workloads": summary,
        "compile_vs_link_a": probe,
        "autoheal_bin": t_eb,
    }, indent=2))
    print("\nSaved bench/results.json and verified all outputs identically.")


if __name__ == "__main__":
    main()
