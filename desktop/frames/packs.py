#!/usr/bin/env python3
"""packs.py <폴더> <모드팩 수>: 화면 전환 측정용 모드팩 생성. 모드는 Modrinth의 인기 모드, 모드팩끼리는 하드링크로 공유"""
import concurrent.futures, json, os, pathlib, random, sys, time, urllib.parse, urllib.request

from PIL import Image, ImageDraw

root, count = pathlib.Path(sys.argv[1]), int(sys.argv[2])
game, loader, most = "1.21.1", "neoforge", 420
agent = {"User-Agent": "moru-gg/moru-app (frame times)"}
pick = random.Random(7)


def ask(url):
    for wait in (1, 5, 20, 0):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=agent), timeout=60) as answer:
                return answer.read()
        except OSError as error:
            if not wait:
                raise
            print(url[:90], error)
            time.sleep(wait)


found = []
for offset in range(0, 600, 100):
    facets = json.dumps([["project_type:mod"], [f"versions:{game}"], [f"categories:{loader}"]])
    query = urllib.parse.urlencode({"facets": facets, "index": "downloads", "limit": 100, "offset": offset})
    found += [hit["project_id"] for hit in json.loads(ask(f"https://api.modrinth.com/v2/search?{query}"))["hits"]]
store = root.parent / "mods"
store.mkdir(parents=True, exist_ok=True)


def get(project):
    query = urllib.parse.urlencode({"game_versions": json.dumps([game]), "loaders": json.dumps([loader])})
    versions = json.loads(ask(f"https://api.modrinth.com/v2/project/{project}/version?{query}"))
    files = [file for file in versions[0]["files"] if file["primary"]] if versions else []
    if files and files[0]["size"] < 25 << 20:
        (store / files[0]["filename"]).write_bytes(ask(files[0]["url"]))


with concurrent.futures.ThreadPoolExecutor(8) as threads:
    list(threads.map(get, found[:most]))
jars = sorted(store.glob("*.jar"))
print(len(jars), "mods,", sum(jar.stat().st_size for jar in jars) >> 20, "MB")


def picture(seed):
    colors, image = random.Random(seed), Image.new("RGB", (1920, 1080))
    draw = ImageDraw.Draw(image)
    for _ in range(300):
        x, y, r = colors.randrange(1920), colors.randrange(1080), colors.randrange(8, 160)
        draw.ellipse([x - r, y - r, x + r, y + r], fill=tuple(colors.randrange(256) for _ in range(3)))
    return image


now = int(time.time() * 1000)
for at in range(count):
    pack = root / "i" / f"pack-{at:04x}"
    mods, shots = pack / "game" / "mods", pack / "game" / "screenshots"
    mods.mkdir(parents=True)
    shots.mkdir()
    for jar in jars if at < 3 else pick.sample(jars, min(len(jars), pick.randrange(90, 300))):
        os.link(jar, mods / jar.name)
    for shot in range(1 + at % 3):
        picture(f"{at} {shot}").save(shots / f"2026-12-{10 + shot}_20.00.00.png")
    (pack / "instance.json").write_text(json.dumps({
        "format": 1, "id": pack.name, "name": f"모드팩 {at + 1}", "game": game, "loader": {"kind": loader, "version": "21.1.268"},
        "source": None, "place": None, "group": None, "memoryMb": None, "advisedMemoryMb": None, "java": None, "javaArgs": [],
        "account": None, "language": "ko_kr", "translations": [], "choice": None, "mangchi": None, "wantsMangchi": False,
        "created": now - at * 3_600_000, "playedBefore": 0,
    }), encoding="utf-8")
(root / "settings.json").write_text(json.dumps({"side": "play", "language": "ko", "isLight": False, "folders": []}), encoding="utf-8")
print(count, "packs in", root)
