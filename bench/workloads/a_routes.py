import json
from collections import Counter

routes = json.load(open("bench/fixtures/routes.json"))
counts = Counter(
    r["method"]
    for r in routes
    if r["uri"].startswith("/api/")
    and any(m == "auth" or m.startswith("auth:") for m in r["middleware"])
)
for method, cnt in sorted(counts.items()):
    print(f"{method}: {cnt}")
