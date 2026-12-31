#!/usr/bin/env python3
"""read.py <frames.jsonl> [step…]: what the window's thread did in each step, without putting the picture on the screen (which is the graphics card's, or here a slow stand-in for it)."""
import collections, json, sys
lines = [json.loads(line) for line in open(sys.argv[1]) if line.strip()]
only = sys.argv[2:]
marks = sorted((l["t"], l["name"]) for l in lines if l["k"] == "mark")
def step(t):
    name = marks[0][1]
    for at, called in marks:
        if at <= t: name = called
        else: break
    return name
by = collections.OrderedDict((name, []) for _, name in marks)
for l in lines:
    if l["k"] in ("mark", "lost"): continue
    by[step(l["t"])].append(l)
print("lost", sum(l["n"] for l in lines if l["k"] == "lost"))
print(f'{"step":44} {"busy":>7} {"draws":>5} {"each":>6} {"most":>6} | blocks over 16/33/100 ms, longest | made: n, ms | present')
for name, all in by.items():
    if only and not any(o in name for o in only): continue
    work = sorted((l["t"], l["t"] + l["d"]) for l in all if l["k"] in ("task", "draw", "input", "action"))
    blocks = []
    for a, b in work:
        if blocks and a <= blocks[-1][1] + .3: blocks[-1][1] = max(blocks[-1][1], b)
        else: blocks.append([a, b])
    spans = [b - a for a, b in blocks]; small = sum(l["d"] for l in all if l["k"] == "small")
    draws = [l["d"] for l in all if l["k"] == "draw"]; made = [l for l in all if l["k"] == "made"]; presents = [l["d"] for l in all if l["k"] == "present"]
    over = "/".join(str(sum(s > x for s in spans)) for x in (16.7, 33.4, 100))
    print(f'{name[:44]:44} {sum(spans) + small:7.0f} {len(draws):5} {sum(draws) / max(1, len(draws)):6.1f} {max(draws, default=0):6.1f} | {over:>9} {max(spans, default=0):6.0f} | {len(made):4} {sum(l["d"] for l in made):6.0f} | {sum(presents) / max(1, len(presents)):5.1f}')
    if only:
        tops = collections.defaultdict(lambda: [0, 0., 0.])
        for l in all:
            key = {"task": lambda: "task " + l["at"], "made": lambda: "  made " + l["what"].replace("moru_", "") + " after " + l["of"], "view": lambda: f'    view {l["name"].replace("moru_", "")} {l["phase"]}', "draw": lambda: "draw", "input": lambda: "input " + l["name"], "action": lambda: "action " + l["name"]}.get(l["k"])
            if not key: continue
            d = l["own"] if l["k"] == "view" else l["d"]; t = tops[key()]; t[0] += 1; t[1] += d; t[2] = max(t[2], d)
        for key, (n, total, most) in sorted(tops.items(), key=lambda kv: -kv[1][1])[:26]: print(f'      {total:8.1f} ms  {n:4}×  most {most:6.1f}  {key}')
