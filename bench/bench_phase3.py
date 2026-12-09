#!/usr/bin/env python3
"""Phase 3 benchmark: measure cold -O0 compile+link latency across rustc/linker flags."""
import json
import os
import statistics
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BOILER_BIN = ROOT / "target" / "release" / "boiler"
SYSROOT = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
RUST_LLD = SYSROOT / "lib/rustlib/aarch64-apple-darwin/bin/rust-lld"

VARIANTS = [
    ("cgu16 (Rust default)", "-C codegen-units=16"),
    ("cgu1 (Phase 2 default)", ""),
    ("cgu1 + embed-bitcode=no", "-C embed-bitcode=no"),
    ("cgu1 + no_deduplicate", "-C link-arg=-Wl,-no_deduplicate"),
    ("cgu1 + bitcode=no + no_dedup", "-C embed-bitcode=no -C link-arg=-Wl,-no_deduplicate"),
]


def bench_variant(snippet: Path, extra_flags: str, reps: int = 3):
    env = os.environ.copy()
    if extra_flags:
        env["BOILER_EXTRA_RUSTCFLAGS"] = extra_flags
    else:
        env.pop("BOILER_EXTRA_RUSTCFLAGS", None)

    compiles, execs, totals = [], [], []
    for _ in range(reps):
        res = subprocess.run(
            [str(BOILER_BIN), "run", str(snippet), "--no-cache", "--timing"],
            cwd=ROOT,
            env=env,
            capture_output=True,
            text=True,
        )
        if res.returncode != 0:
            return {"error": res.stderr.strip()}
        timing = None
        for line in reversed(res.stderr.strip().splitlines()):
            if line.startswith("{") and "compile_ms" in line:
                timing = json.loads(line)
                break
        compiles.append(timing["compile_ms"])
        execs.append(timing["exec_ms"])
        totals.append(timing["total_ms"])
    return {
        "compile_ms": round(statistics.median(compiles), 2),
        "exec_ms": round(statistics.median(execs), 2),
        "total_ms": round(statistics.median(totals), 2),
    }


def main():
    a_path = ROOT / "bench/workloads/a_routes.boiler.rs"
    b_path = ROOT / "bench/workloads/b_logs.boiler.rs"

    results = {"workload_a": {}, "workload_b": {}, "rust_lld_probe": None}
    print("=== Phase 3: Workload A (53 KB routes, -O0 cold) ===")
    for name, flags in VARIANTS:
        r = bench_variant(a_path, flags, reps=3)
        results["workload_a"][name] = r
        print(f"  {name:32s}: {r}")

    print("\n=== Phase 3: Workload B (300 MB log, -O0 cold) ===")
    for name, flags in VARIANTS:
        r = bench_variant(b_path, flags, reps=2)
        results["workload_b"][name] = r
        print(f"  {name:32s}: {r}")

    # Probe rust-lld on macOS arm64
    if RUST_LLD.exists():
        r_lld = bench_variant(a_path, f"-C linker={RUST_LLD}", reps=1)
        results["rust_lld_probe"] = r_lld
        print(f"\n=== rust-lld probe on macOS ===\n  {r_lld}")

    # Probe Cranelift availability on installed rustc
    cranelift_res = subprocess.run(
        [str(BOILER_BIN), "run", str(a_path), "--backend", "cranelift", "--no-cache", "--timing"],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    results["cranelift_probe"] = (
        "available" if cranelift_res.returncode == 0 else cranelift_res.stderr.strip().splitlines()[0]
    )
    print(f"\n=== Cranelift probe on stable rustc ===\n  {results['cranelift_probe']}")

    (ROOT / "bench/phase3_results.json").write_text(json.dumps(results, indent=2))
    print("\nSaved bench/phase3_results.json")


if __name__ == "__main__":
    main()
