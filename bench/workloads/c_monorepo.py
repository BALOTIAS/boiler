import json
import os
import re

keys = set(json.load(open("bench/fixtures/monorepo/lang/en.json")).keys())
pat = re.compile(r"(?:__|t)\('([^']+)'\)")
exts = (".php", ".blade.php", ".vue", ".ts")
used = set()

for root, _, files in os.walk("bench/fixtures/monorepo/src"):
    for name in files:
        if name.endswith(exts):
            text = open(os.path.join(root, name), "r", encoding="utf-8").read()
            used.update(pat.findall(text))

unused = sorted(keys - used)
print(f"unused_count: {len(unused)}")
for k in unused:
    print(k)
