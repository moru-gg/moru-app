"""game.py: a folder of moru's with one small modpack, whose mods are made here; and what of a translation is in its game."""
import builtins, gzip, json, os, pathlib, re, shutil, zipfile

# So that it is called as no real mod is: nobody has translated it, and moru.gg has nothing for it.
OWN = "try_"
KINDS = ["Copper", "Silver", "Oak", "Birch", "Painted", "Ancient", "Frozen"]
MODS = {"lanterns": ["Lantern", "Lamp", "Candle", "Torch Holder", "Chandelier"], "compasses": ["Compass", "Map Case", "Spyglass", "Sextant"],
        "orchards": ["Apple Tree", "Fruit Basket", "Garden Gate", "Beehive", "Cider Barrel", "Ladder"]}
LATER = {"kites": ["Kite", "Kite String", "Wind Vane"], "anvils": ["Anvil", "Forge Hammer"]}
# The folder of the game, when the pack is another launcher's.
PLACE = None


def jar(folder, name, things):
    """A mod of Fabric's that has names and nothing else."""
    words = {f"item.{OWN}{name}.{kind}_{thing}".lower().replace(" ", "_"): f"{kind} {thing}" for thing in things for kind in KINDS}
    with zipfile.ZipFile(folder / f"{name}-1.0.0.jar", "w", zipfile.ZIP_DEFLATED) as made:
        made.writestr("fabric.mod.json", json.dumps({"schemaVersion": 1, "id": OWN + name, "version": "1.0.0", "name": name.title(), "environment": "*", "depends": {"fabricloader": ">=0.15"}}))
        made.writestr(f"assets/{OWN}{name}/lang/en_us.json", json.dumps(words, indent=1))
    return set(words)


def make(root, has_mangchi, data=None, loader="0.20.1"):
    """The folder as it is for somebody who has answered what moru asks once. The translator has its model from MORU_MODEL, and keeps its own things in `data`."""
    shutil.rmtree(root, ignore_errors=True)
    data, pack = data or root / "translations", root / "i/small-pack"
    (pack / "game/mods").mkdir(parents=True)
    data.mkdir(parents=True, exist_ok=True)
    (pack / "game/options.txt").write_text('version:3955\nlang:ko_kr\nresourcePacks:["vanilla"]\n')
    kept = {"format": 1, "id": "small-pack", "name": "Small Pack", "game": "1.21.1", "loader": {"kind": "fabric", "version": loader}, "source": None, "place": None, "group": None, "memoryMb": None,
            "advisedMemoryMb": None, "java": None, "javaArgs": [], "account": None, "language": "ko_kr", "translations": [], "mangchi": None, "wantsMangchi": has_mangchi, "created": 1798253626999, "playedBefore": 0}
    (pack / "instance.json").write_text(json.dumps(kept))
    (root / "settings.json").write_text(json.dumps({"isLight": False, "keepsWindow": False, "folders": [], "side": "play", "language": "ko"}))
    shutil.copy(pathlib.Path(__file__).parent / "workbench.json", data)
    return pack / "game"


def mods(folder):
    """Three that have names and nothing else. All their lines."""
    return {name: jar(folder, name, things) for name, things in MODS.items()}


def add(root, name):
    """Somebody puts one more mod into the pack."""
    return jar(root / "i/small-pack/game/mods", name, LATER[name])


def here(path):
    """A path of Windows' as it is called on this computer, which may be Wine."""
    prefix, path = os.environ.get("WINEPREFIX"), re.sub(r"^[\\/]{2}\?[\\/]", "", path)
    return pathlib.Path(prefix, "drive_c", *re.split(r"[\\/]+", path)[1:]) if prefix and re.match("[A-Za-z]:", path) else pathlib.Path(path)


def read(file):
    try:
        return json.loads(file.read_text("utf-8"))
    except (OSError, ValueError):
        return None


def jobs(data):
    """Every job, the oldest first: when, where it lies, how it stands, and whether it is in the game."""
    found = []
    for folder in (data / "jobs").glob("*"):
        if job := read(folder / "job.json"):
            found.append((job["created_ms"], folder, job["state"], ((read(folder / "after.json") or {}).get("place") or {}).get("state")))
    return sorted(found, key=lambda one: one[0])


def in_game(root, is_quiet=False):
    """What the game shows in Korean: of each mod of ours, the key and the words. Of Mangchi's files the first that has a line says it; files of the game are the packs that are switched on."""
    game, shown = PLACE or root / "i/small-pack/game", {}
    print = (lambda *_: None) if is_quiet else builtins.print
    for name in (read(game / "mangchi/launcher.json") or {}).get("first", []):
        if name.startswith(("//", "\\\\")):
            print(f"    Mangchi leaves this one out, as if it were on another computer: {name}")
            continue
        try:
            told = json.loads(gzip.decompress(here(name).read_bytes()))
        except OSError as error:
            print(f"    Mangchi is told of a file that isn't there: {name}, {error}")
            continue
        for mod, kinds in told.get("mods", {}).items():
            for key, said in kinds.get("lang", {}).items():
                shown.setdefault(mod, {}).setdefault(key, said[0][0])
    options = (game / "options.txt").read_text("utf-8")
    on = re.search(r"(?m)^resourcePacks:(\[.*\])", options)
    for name in reversed([one[5:] for one in json.loads(on[1]) if one.startswith("file/")] if on else []):
        if not (game / "resourcepacks" / name).is_file():
            print(f"    the game is told of a pack that isn't there: {name}")
            continue
        with zipfile.ZipFile(game / "resourcepacks" / name) as made:
            for file in made.namelist():
                if hit := re.fullmatch(r"assets/([^/]+)/lang/ko_kr\.json", file):
                    for key, said in json.loads(made.read(file)).items():
                        shown.setdefault(hit[1], {}).setdefault(key, said)
    return {name.removeprefix(OWN): lines for name, lines in shown.items()}
