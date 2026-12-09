#!/usr/bin/env python3
"""Generate realistic Laravel + JS web-dev benchmark fixtures."""
import json
import os
import random
from pathlib import Path

BASE = Path(__file__).resolve().parent / "fixtures"


def gen_routes():
    rng = random.Random(42)
    methods = ["GET", "POST", "PUT", "PATCH", "DELETE"]
    prefixes = ["/api/v1/orders", "/api/v1/users", "/api/v1/cart", "/api/v1/checkout",
                "/api/v1/webhooks", "/api/v2/invoices", "/web/dashboard", "/web/profile", "/admin/reports"]
    middlewares_pool = [
        ["api", "auth:sanctum"],
        ["api", "auth", "throttle:api"],
        ["api", "throttle:public"],
        ["web", "auth", "verified"],
        ["web"],
        ["api", "auth:sanctum", "can:manage"],
    ]
    routes = []
    for i in range(250):
        prefix = prefixes[i % len(prefixes)]
        routes.append({
            "method": methods[rng.randrange(len(methods))],
            "uri": f"{prefix}/{i}",
            "name": f"route.{i}",
            "action": f"App\\Http\\Controllers\\ApiController@handle{i}",
            "middleware": middlewares_pool[rng.randrange(len(middlewares_pool))],
        })
    out = BASE / "routes.json"
    out.write_text(json.dumps(routes, indent=2))
    print(f"Generated {out} ({out.stat().st_size / 1024:.1f} KB)")


def gen_laravel_log():
    out = BASE / "laravel.log"
    rng = random.Random(123)
    routes = [
        "/api/v1/checkout",
        "/api/v1/webhooks/stripe",
        "/api/v1/orders/export",
        "/api/v1/cart/apply-coupon",
        "/api/v1/users/me",
        "/api/v1/invoices/pdf",
        "/api/v1/search",
        "/web/dashboard",
    ]
    exceptions = [
        "Illuminate\\Database\\QueryException",
        "App\\Exceptions\\PaymentGatewayTimeout",
        "RedisException",
        "Symfony\\Component\\HttpKernel\\Exception\\HttpException",
        "League\\OAuth2\\Server\\Exception\\OAuthServerException",
    ]

    # Build a pre-generated chunk of 5,000 log entries (~1.2 MB) and repeat/vary timestamps across hours
    # to hit ~300 MB (~1.5M+ lines) rapidly.
    chunk_entries = []
    hours = ["12", "13", "14", "15", "16"]
    for i in range(5000):
        hr = hours[i % len(hours)]
        mm = f"{(i * 7) % 60:02d}"
        ss = f"{(i * 13) % 60:02d}"
        ts = f"2026-12-03 {hr}:{mm}:{ss}"
        r = routes[rng.randrange(len(routes))]
        uid = 1000 + (i % 9000)
        roll = rng.random()
        if roll < 0.78:
            chunk_entries.append(
                f"[{ts}] production.INFO: Request completed status=200 route={r} user_id={uid} ms={12 + (i % 90)}\n"
            )
        elif roll < 0.88:
            chunk_entries.append(
                f"[{ts}] production.WARNING: Resource missing status=404 route={r} user_id={uid}\n"
            )
        else:
            status = 502 if (i % 3 == 0) else 500
            exc = exceptions[(i + status) % len(exceptions)]
            chunk_entries.append(
                f"[{ts}] production.ERROR: Unhandled failure status={status} route={r} user_id={uid} exception={exc}\n"
                f"#0 /var/www/app/vendor/laravel/framework/src/Illuminate/Pipeline/Pipeline.php(183): handle()\n"
                f"#1 /var/www/app/app/Http/Controllers/Controller.php({40 + (i % 80)}): process()\n"
                f"#2 /var/www/app/public/index.php(52): capture()\n"
            )

    block = "".join(chunk_entries).encode("utf-8")
    target_bytes = 300 * 1024 * 1024
    repeats = max(1, target_bytes // len(block))
    with open(out, "wb") as f:
        for _ in range(repeats):
            f.write(block)
    print(f"Generated {out} ({out.stat().st_size / (1024 * 1024):.1f} MB)")


def gen_monorepo():
    root = BASE / "monorepo"
    lang_file = root / "lang" / "en.json"
    lang_file.parent.mkdir(parents=True, exist_ok=True)
    keys = [f"msg.key_{i:03d}" for i in range(500)]
    lang_dict = {k: f"Translation text for {k}" for k in keys}
    lang_file.write_text(json.dumps(lang_dict, indent=2))

    used_keys = keys[:470]  # 470..499 (30 keys) intentionally unused
    exts = [".php", ".blade.php", ".vue", ".ts"]
    rng = random.Random(99)

    for idx in range(5000):
        bucket = f"mod_{idx % 50:02d}"
        ext = exts[idx % len(exts)]
        fpath = root / "src" / bucket / f"file_{idx:04d}{ext}"
        fpath.parent.mkdir(parents=True, exist_ok=True)
        k1 = used_keys[idx % len(used_keys)]
        k2 = used_keys[(idx * 7 + 3) % len(used_keys)]
        k3 = used_keys[rng.randrange(len(used_keys))]
        if ext == ".php":
            body = (
                f"<?php\nnamespace App\\Modules\\{bucket};\n"
                f"class Handler{idx} {{\n"
                f"  public function msg() {{ return __('{k1}') . ' ' . __('{k2}'); }}\n"
                f"  public function alt() {{ return __('{k3}'); }}\n"
                f"}}\n"
            )
        elif ext == ".blade.php":
            body = (
                f"<div class='card'>\n"
                f"  <h1>{{{{ __('{k1}') }}}}</h1>\n"
                f"  <p>{{{{ __('{k2}') }}}}</p>\n"
                f"  <span>{{{{ __('{k3}') }}}}</span>\n"
                f"</div>\n"
            )
        elif ext == ".vue":
            body = (
                f"<template><div>{{{{ t('{k1}') }}}} - {{{{ t('{k2}') }}}}</div></template>\n"
                f"<script setup lang='ts'>\nconst label = t('{k3}');\n</script>\n"
            )
        else:
            body = (
                f"export function label{idx}(t: (k: string) => string) {{\n"
                f"  return [t('{k1}'), t('{k2}'), t('{k3}')];\n"
                f"}}\n"
            )
        fpath.write_text(body)
    print(f"Generated monorepo with 5000 files at {root}")


def gen_users_jsonl():
    out = BASE / "users.jsonl"
    roles = ["customer", "admin", "editor", "support"]
    lines = []
    for i in range(10000):
        obj = {
            "id": i,
            "name": f"UserName_{i}",
            "email": f"user{i}@example-domain.test",
            "phone": f"+1-555-{i:04d}",
            "role": roles[i % len(roles)],
            "metadata": {"tier": "pro" if i % 3 == 0 else "free", "country": "US"},
        }
        lines.append(json.dumps(obj, separators=(",", ":")) + "\n")

    # Write 50 blocks of 10,000 rows = 500,000 rows (~80-85 MB) with distinct IDs
    with open(out, "w") as f:
        for block_idx in range(50):
            base_id = block_idx * 10000
            for j in range(10000):
                uid = base_id + j
                role = roles[uid % len(roles)]
                tier = "pro" if uid % 3 == 0 else "free"
                f.write(
                    f'{{"id":{uid},"name":"UserName_{uid}","email":"user{uid}@example.test",'
                    f'"phone":"+1-555-{uid % 10000:04d}","role":"{role}",'
                    f'"metadata":{{"tier":"{tier}","country":"US"}}}}\n'
                )
    print(f"Generated {out} ({out.stat().st_size / (1024 * 1024):.1f} MB)")


def main():
    BASE.mkdir(parents=True, exist_ok=True)
    gen_routes()
    gen_laravel_log()
    gen_monorepo()
    gen_users_jsonl()


if __name__ == "__main__":
    main()
