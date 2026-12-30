"""world.py <game> <java> <folder>: a small flat world with a clock in it, made with Mojang's own server. While somebody is in the world, a block is placed
every second, one on the other, and the chat says how many there are. The chat stands in the game's log. So when the world is opened again, its first number
tells how many seconds of it were saved, and it says itself whether the last block is there."""
import json, pathlib, shutil, subprocess, sys, time, urllib.request

OLD = {
    "loop": "execute @a ~ ~ ~ function clock:step",
    "step": "scoreboard players add @e[tag=T] t 1\nexecute @e[tag=T,score_t_min=20] ~ ~ ~ function clock:second",
    "second": """scoreboard players set @s t 0
execute @s ~ ~ ~ detect ~ ~-1 ~ stone 0 tellraw @a {"text":"the last block is there"}
setblock ~ ~ ~ stone
tp @s ~ ~1 ~
scoreboard players add @s n 1
tellraw @a ["",{"text":"count "},{"score":{"name":"@e[tag=T]","objective":"n"}}]""",
}
NEW = {
    "loop": "execute if entity @a run function clock:step",
    "step": "scoreboard players add @e[tag=T] t 1\nexecute as @e[tag=T,scores={t=20..}] at @s run function clock:second",
    "second": """scoreboard players set @s t 0
execute if block ~ ~-1 ~ minecraft:stone run tellraw @a {"text":"the last block is there"}
setblock ~ ~ ~ minecraft:stone
tp @s ~ ~1 ~
scoreboard players add @s n 1
tellraw @a ["",{"text":"count "},{"score":{"name":"@s","objective":"n"}}]""",
}
STAND = '{Tags:["T"],NoGravity:1b,Invisible:1b,Marker:1b}'


def fetch(url):
    with urllib.request.urlopen(url, timeout=60) as answer:
        return answer.read()


def make(game, java, folder):
    folder = pathlib.Path(folder)
    shutil.rmtree(folder, ignore_errors=True)
    world = folder / "Test"
    is_old = game.startswith("1.12")
    manifest = json.loads(fetch("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json"))
    version = json.loads(fetch(next(one["url"] for one in manifest["versions"] if one["id"] == game)))
    folder.mkdir(parents=True)
    (folder / "server.jar").write_bytes(fetch(version["downloads"]["server"]["url"]))
    (folder / "eula.txt").write_text("eula=true\n")
    kind, mode = ("FLAT", "1") if is_old else ("minecraft\\:flat", "creative")
    (folder / "server.properties").write_text(
        f"level-name=Test\nlevel-type={kind}\ngamemode={mode}\nonline-mode=false\nserver-port=25599\ngenerate-structures=false\n"
        "spawn-monsters=false\nspawn-animals=false\nspawn-npcs=false\nspawn-protection=0\nmax-tick-time=-1\nallow-nether=false\n")
    functions = world / "data/functions/clock" if is_old else world / "datapacks/clock/data/clock/functions"
    functions.mkdir(parents=True)
    for name, lines in (OLD if is_old else NEW).items():
        (functions / f"{name}.mcfunction").write_text(lines + "\n")
    if not is_old:
        pack = world / "datapacks/clock"
        (pack / "pack.mcmeta").write_text('{"pack":{"pack_format":15,"description":"t"}}')
        tags = pack / "data/minecraft/tags/functions"
        tags.mkdir(parents=True)
        (tags / "tick.json").write_text('{"values":["clock:loop"]}')
    y = 4 if is_old else -60
    rules = ["doDaylightCycle false", "doMobSpawning false", "doWeatherCycle false", "spawnRadius 0", "sendCommandFeedback false"]
    first = [f"setworldspawn 0 {y} 0"] + [f"gamerule {rule}" for rule in rules]
    if is_old:
        then = ["gamerule gameLoopFunction clock:loop"]
    else:
        then = ["forceload add 0 0 15 15"]
    then += ["time set 6000", "scoreboard objectives add n dummy", "scoreboard objectives add t dummy",
             f"summon armor_stand 0.5 {y} 12.5 {STAND}", "scoreboard players set @e[tag=T] n 0", "scoreboard players set @e[tag=T] t 0"]
    said = ""
    for lines in (first, then):
        # The second time the ground around the new spawn is loaded.
        run = subprocess.Popen([java, "-Xmx1g", "-jar", "server.jar", "nogui"], cwd=folder, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                               stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
        for line in run.stdout:
            said += line
            if "Done (" in line:
                break
        for line in lines + ["save-all", "stop"]:
            run.stdin.write(line + "\n")
            run.stdin.flush()
            time.sleep(0.4)
        said += run.stdout.read()
        run.wait(60)
    (folder / "said.txt").write_text(said, encoding="utf-8")
    bad = [line for line in said.splitlines() if any(word in line for word in ("Unknown", "Cannot", "Couldn't", "Failed", "Incorrect", "No entity", "Exception", "error"))]
    print(f"a world for {game}: {'fine' if not bad else bad[:6]}")
    (world / "session.lock").unlink(missing_ok=True)
    return world


if __name__ == "__main__":
    make(*sys.argv[1:])
