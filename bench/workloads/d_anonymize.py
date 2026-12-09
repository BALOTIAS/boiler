import json


def fnv1a_hex(s: str) -> str:
    h = 0xCBF29CE484222325
    for b in s.encode("utf-8"):
        h ^= b
        h = (h * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


rows = 0
checksum = 0
with open("bench/fixtures/users.jsonl", "r", encoding="utf-8") as fin, \
     open("/tmp/boiler_bench_out.jsonl", "w", encoding="utf-8") as fout:
    for line in fin:
        obj = json.loads(line)
        eh = fnv1a_hex(obj["email"])
        obj["email"] = eh
        obj["phone"] = fnv1a_hex(obj["phone"])
        name = obj["name"]
        obj["name"] = (name[0] + "***") if name else "***"
        fout.write(json.dumps(obj, separators=(",", ":")) + "\n")
        rows += 1
        checksum ^= int(eh, 16)

print(f"rows: {rows}")
print(f"checksum: {checksum:016x}")
