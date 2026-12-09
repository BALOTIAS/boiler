#!/usr/bin/env python3
"""Linker wrapper for libboiler_prelude.so on Linux that exports bundled C symbols in rustc's version script."""
import os
import shlex
import sys

EXPORTED_PATTERNS = ["sqlite3_*", "ZSTD_*", "ring_core_*", "blake3_*"]


def patch_version_script(path: str) -> bool:
    if not path or not os.path.isfile(path):
        return False
    text = open(path, "r", encoding="utf-8").read()
    if "sqlite3_*;" in text:
        return True

    export_block = "".join(f"    {pat};\n" for pat in EXPORTED_PATTERNS)
    if "\n  local:" in text:
        updated = text.replace("\n  local:", f"\n{export_block}  local:", 1)
    elif "\nlocal:" in text:
        updated = text.replace("\nlocal:", f"\n{export_block}local:", 1)
    elif "local:" in text:
        updated = text.replace("local:", f"{export_block}  local:", 1)
    elif "global:" in text:
        updated = text.replace("global:", f"global:\n{export_block}", 1)
    else:
        return False

    with open(path, "w", encoding="utf-8") as f:
        f.write(updated)
    return True


def extract_version_scripts(tokens: list[str]) -> list[str]:
    paths: list[str] = []
    i = 0
    while i < len(tokens):
        tok = tokens[i]
        if tok.startswith("-Wl,--version-script="):
            paths.append(tok.split("=", 1)[1])
        elif tok.startswith("-Wl,--version-script,"):
            paths.append(tok.split(",", 1)[1])
        elif tok.startswith("--version-script="):
            paths.append(tok.split("=", 1)[1])
        elif tok in ("--version-script", "-version-script") and i + 1 < len(tokens):
            paths.append(tokens[i + 1])
            i += 1
        i += 1
    return paths


def main() -> int:
    args = list(sys.argv[1:])
    patched_paths: list[str] = []

    for vs in extract_version_scripts(args):
        if patch_version_script(vs):
            patched_paths.append(vs)

    for tok in args:
        if tok.startswith("@") and len(tok) > 1:
            rsp = tok[1:]
            if os.path.isfile(rsp):
                raw = open(rsp, "r", encoding="utf-8").read()
                try:
                    rsp_tokens = shlex.split(raw)
                except ValueError:
                    rsp_tokens = raw.split()
                for vs in extract_version_scripts(rsp_tokens):
                    if patch_version_script(vs):
                        patched_paths.append(vs)

    if patched_paths:
        print(
            f"[linux-prelude-linker] exported C symbols via version-script ({len(patched_paths)} file(s))",
            file=sys.stderr,
        )
    else:
        for pat in EXPORTED_PATTERNS:
            args.append(f"-Wl,--export-dynamic-symbol={pat}")
        print(
            "[linux-prelude-linker] no version-script found; added --export-dynamic-symbol fallback",
            file=sys.stderr,
        )

    cc = os.environ.get("CC", "cc")
    os.execvp(cc, [cc] + args)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
