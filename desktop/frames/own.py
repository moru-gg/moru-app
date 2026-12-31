#!/usr/bin/env python3
"""own.py <frames.jsonl> [step…]: per step, by the window's thread's own time on the processor: its longest draws, and what they went into."""
import collections, json, sys
lines = [json.loads(line) for line in open(sys.argv[1]) if line.strip()]; only = sys.argv[2:]
marks = sorted((l["t"], l["name"]) for l in lines if l["k"] == "mark")
by = collections.OrderedDict((name, []) for _, name in marks)
def step(t):
    name = marks[0][1]
    for at, called in marks:
        if at <= t: name = called
        else: break
    return name
for l in lines:
    if l["k"] in ("own", "owns"): by[step(l["t"])].append(l)
print(f'{"step":44} {"own ms":>7} {"draws":>5} {"longest draws":>24} | laid out, measured, cut, icons, pages made, put there (ms/times) | longest tasks')
for name, all in by.items():
    if only and not any(o in name for o in only): continue
    draws = sorted((l["d"] for l in all if l["what"] == "draw"), reverse=True); tasks = sorted(((l["d"], l.get("at") or "small ones") for l in all if l["what"] == "task"), reverse=True)
    total = sum(draws) + sum(l["d"] for l in all if l["what"] == "task")
    of = lambda what: (sum(l["d"] for l in all if l["what"] == what), sum(l.get("n", 1) for l in all if l["what"] == what))
    parts = "  ".join(f"{of(w)[0]:5.0f}/{of(w)[1]:<4}" for w in ("letters laid out", "letters measured", "letters cut", "icons cut", "pages made", "put on pages"))
    print(f'{name[:44]:44} {total:7.0f} {len(draws):5} {" ".join(f"{d:.0f}" for d in draws[:6]):>24} | {parts} | {" ".join(f"{d:.0f}@{(a or "").split("/")[-1]}" for d, a in tasks[:3])}')
