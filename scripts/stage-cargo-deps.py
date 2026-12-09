#!/usr/bin/env python3
"""Stage .rlib and shared library artifacts from Cargo JSON compiler-artifact messages into deps/."""
import argparse
import errno
import json
import os
import shutil
import sys

ARTIFACT_EXTS = (".rlib", ".dylib", ".so", ".dll", ".lib")


def stage_file(src: str, dst: str) -> bool:
    if not os.path.isfile(src):
        return False
    if os.path.exists(dst) and os.path.samefile(src, dst):
        return True
    if os.path.lexists(dst):
        os.unlink(dst)
    try:
        os.link(src, dst)
    except OSError as exc:
        if exc.errno in (errno.EXDEV, errno.EPERM, errno.EACCES, errno.ENOTSUP):
            shutil.copy2(src, dst)
        else:
            shutil.copy2(src, dst)
    return True


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("deps_dir", help="Destination deps directory")
    ap.add_argument("--root-pkg", default="", help="Optional root package/target name")
    ap.add_argument("--root-dylib", default="", help="Optional destination path for root dylib")
    args = ap.parse_args()

    os.makedirs(args.deps_dir, exist_ok=True)
    if args.root_dylib:
        parent = os.path.dirname(args.root_dylib)
        if parent:
            os.makedirs(parent, exist_ok=True)

    rlibs = 0
    shared = 0
    staged_paths = set()

    for line in sys.stdin:
        line = line.strip()
        if not line or not line.startswith("{"):
            continue
        try:
            msg = json.loads(line)
        except json.JSONDecodeError:
            continue
        if msg.get("reason") != "compiler-artifact":
            continue

        target = msg.get("target") or {}
        t_name = target.get("name", "")
        t_kinds = target.get("kind") or []

        for src in msg.get("filenames") or []:
            if not isinstance(src, str) or not src.endswith(ARTIFACT_EXTS):
                continue
            dst = os.path.join(args.deps_dir, os.path.basename(src))
            if stage_file(src, dst) and dst not in staged_paths:
                staged_paths.add(dst)
                if src.endswith(".rlib"):
                    rlibs += 1
                elif not src.endswith(".lib"):
                    shared += 1

            if (
                args.root_pkg
                and args.root_dylib
                and t_name == args.root_pkg
                and "dylib" in t_kinds
                and src.endswith((".dylib", ".so", ".dll"))
            ):
                stage_file(src, args.root_dylib)
                if src.endswith(".dll"):
                    imp_src = src + ".lib"
                    if os.path.isfile(imp_src):
                        stage_file(imp_src, args.root_dylib + ".lib")

    print(f"staged {rlibs + shared} artifacts ({rlibs} rlibs, {shared} shared libs) into {args.deps_dir}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
