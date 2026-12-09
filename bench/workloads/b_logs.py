import re
from collections import Counter

re_route = re.compile(r"route=(\S+)")
re_exc = re.compile(r"exception=(\S+)")
prefixes = ("[2026-12-03 14:0", "[2026-12-03 14:1", "[2026-12-03 14:2")

total = 0
routes = Counter()
excs = Counter()

with open("bench/fixtures/laravel.log", "r", encoding="utf-8") as f:
    for line in f:
        if line.startswith(prefixes) and "production.ERROR:" in line and ("status=500 " in line or "status=502 " in line):
            total += 1
            if m := re_route.search(line):
                routes[m.group(1)] += 1
            if m := re_exc.search(line):
                excs[m.group(1)] += 1

print(f"total_errors: {total}")
for r, c in sorted(routes.items(), key=lambda x: (-x[1], x[0]))[:5]:
    print(f"route {r}: {c}")
for e, c in sorted(excs.items(), key=lambda x: (-x[1], x[0])):
    print(f"exc {e}: {c}")
