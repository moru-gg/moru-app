"""keeps.py <installer, or moru2.exe where it is installed> <pictures> files|mangchi|over|live <folder for moru's packs> [<the installer before that one>]: a small modpack is translated as a whole, one
more mod comes into it, the rest is translated, taken out of the game with 「되돌리기」 and put in again. After each step: which mods the game shows in Korean. With `files` that is a resource pack, with
`mangchi` the mod shows it. Where one mod can be translated by itself, the others have to stay.
`over`: the translation is made with the installer before, the other one is laid over it, and moru is opened without anything being pressed."""
import os, pathlib, subprocess, sys, time, traceback

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import game, world
from hands import Hands

SETUP, OUT, WHAT, FOLDER = pathlib.Path(sys.argv[1]).resolve(), pathlib.Path(sys.argv[2]), sys.argv[3], sys.argv[4]
BEFORE = pathlib.Path(sys.argv[5]).resolve() if len(sys.argv) > 5 else None
PROGRAM = str(SETUP if SETUP.name == "moru2.exe" else pathlib.Path(os.environ["LOCALAPPDATA"]) / "moru 2/moru2.exe")
ENV = {"MORU_ROOT": FOLDER}
ROOT = game.here(FOLDER)
DATA = ROOT / "translations"
OUT.mkdir(parents=True, exist_ok=True)
number, wrong = 0, []


def say(*words):
    print(time.strftime("%H:%M:%S"), *words, flush=True)


def check(what, is_so, found=""):
    say(f"    {'ok ' if is_so else 'NOT'} {what}{'' if is_so else f': {found}'}")
    if not is_so:
        wrong.append(what)


def picture(name):
    global number
    number += 1
    hands.look().save(OUT / f"{number:02}-{name}.png")


def wait_for(done, seconds):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        if found := done():
            return found
        time.sleep(0.5)
    return None


def changed():
    """Every job with the time it was written last."""
    return {job[1]: (job[1] / "job.json").stat().st_mtime_ns for job in game.jobs(DATA)}


def through(before):
    """The newest job, once it is through and it is settled whether it is in the game. The rest of a pack goes on with the job that is there, so that one only has to be another than `before`."""
    settled = None

    def done():
        nonlocal settled
        jobs = game.jobs(DATA)
        is_new = jobs and changed().get(jobs[-1][1]) != before.get(jobs[-1][1])
        if not is_new or jobs[-1][2] not in ("completed", "failed", "cancelled") or jobs[-1][3] in (None, "todo"):
            settled = None
            return None
        # It may be written once more before it runs.
        settled = settled or time.monotonic()
        return jobs[-1] if time.monotonic() - settled > 4 else None

    began = time.monotonic()
    job = wait_for(done, 240)
    say(f"    {'job ' + job[1].name[:6] + ' is ' + job[2] + ', in the game: ' + job[3] if job else 'NO JOB CAME THROUGH: ' + str(game.jobs(DATA))}, after {time.monotonic() - began:.0f} s")
    if not job:
        picture("stuck")
        raise SystemExit("a translation didn't come through")
    return job


def shows(what, *wanted):
    """Whether the game shows these mods in Korean, each with all its lines, and no others."""
    shown = game.in_game(ROOT)
    is_so = {name: set(lines) for name, lines in shown.items()} == {name: keys[name] for name in wanted}
    check(f"{what}: the game has {', '.join(wanted)}", is_so, "it has " + (", ".join(f"{name} with {len(lines)} of {len(keys.get(name, lines))} lines" for name, lines in sorted(shown.items())) or "nothing"))


def begins(name):
    """The green button of the page before a translation, and the page after it."""
    place = hands.green(60)
    picture(f"{name}-start")
    if not place:
        raise SystemExit("nothing to begin with")
    before = changed()
    hands.press(*place)
    through(before)
    picture(f"{name}-done")


def page():
    """The pack's page, from wherever somebody is."""
    hands.press(278, 24, 2)
    hands.press(124, 200, 3)


def one(name, row):
    """One more mod comes into the pack, and is translated by itself, if that is offered. In its row: 「이 모드 번역하기」, whose words are lighter than a percentage."""
    keys[name] = game.add(ROOT, name)
    page()
    hands.press(113, 161, 4)
    picture(f"{name}-mods")
    seen = hands.look()
    is_offered = any(min(seen.getpixel((x, y))) > 225 for x in range(655, 742) for y in range(row - 7, row + 8))
    say(f"    {name}: 이 모드 번역하기 is {'offered' if is_offered else 'NOT OFFERED'}")
    if is_offered:
        hands.press(688, row, 4)
        begins(name)
    return is_offered


def taken_out(*stays):
    """「되돌리기」, below the left end of the green button, and 「다시 게임에 넣기」, which is green then."""
    place = hands.green(10)
    hands.press(176, place[1] + 46)
    wait_for(lambda: game.jobs(DATA)[-1][3] == "off", 30)
    time.sleep(2)
    picture("taken-out")
    shown = game.in_game(ROOT)
    say(f"    되돌리기: the game has {', '.join(sorted(shown)) or 'nothing'} in Korean")
    if stays:
        shows("되돌리기", *stays)
    hands.press(*hands.green(10))
    wait_for(lambda: game.jobs(DATA)[-1][3] == "done", 30)
    time.sleep(2)
    picture("in-again")


def whole():
    page()
    picture("page")
    hands.press(743, 98, 4)
    begins("whole")


def walk():
    whole()
    shows("the whole pack", *game.MODS)
    had = list(game.MODS)
    # The rows are in the order of the names, each 54 high, and Mangchi is always the first.
    lower = 54 if WHAT == "mangchi" else 0
    for name, row in ("kites", 417 + lower), ("anvils", 363 + lower):
        if one(name, row):
            shows(f"then {name}", *had, name)
            had.append(name)
    if len(had) > len(game.MODS):
        taken_out(*had[:-1])
        shows("다시 게임에 넣기", *had)
    page()
    picture("page-before-the-rest")
    hands.press(743, 98, 4)
    begins("rest")
    shows("the rest", *game.MODS, *game.LATER)
    taken_out()
    shows("다시 게임에 넣기", *game.MODS, *game.LATER)
    page()
    hands.press(113, 161, 4)
    picture("mods-at-last")


def over():
    """What somebody has who translated with the one before. It opens with nothing pressed, and the game could be started by another launcher then."""
    global hands
    whole()
    shown = game.in_game(ROOT)
    say(f"    with {BEFORE.name} the game has {', '.join(sorted(shown)) or 'nothing'} in Korean")
    hands.close()
    install(SETUP)
    hands = Hands(PROGRAM, ENV, OUT / "log")
    wait_for(lambda: {name: set(lines) for name, lines in game.in_game(ROOT, is_quiet=True).items()} == {name: keys[name] for name in game.MODS}, 30)
    picture("over")
    shows(f"{SETUP.name} over it, nothing pressed", *game.MODS)
    page()
    picture("over-page")


def install(setup):
    began = time.monotonic()
    done = subprocess.run([setup, "/S"] if sys.platform == "win32" else ["wine", setup, "/S"], timeout=300)
    say(f"    {setup.name}: ended with {done.returncode} after {time.monotonic() - began:.0f} s")
    time.sleep(3)


if WHAT == "live":
    world.serve()
    keys = game.mods(game.make(ROOT, os.environ.get("MANGCHI") == "1") / "mods")
    hands = Hands(PROGRAM, ENV, OUT / "log")
    live = pathlib.Path(__file__).parent / "live"
    say("live")
    n = 1
    while not (live / "end").exists():
        step = live / f"{n}.py"
        if step.exists():
            time.sleep(0.1)
            import contextlib, io
            said = io.StringIO()
            with contextlib.redirect_stdout(said):
                try:
                    exec(step.read_text(), globals())
                except BaseException:
                    traceback.print_exc(file=said)
            (live / f"{n}.new").write_text(said.getvalue())
            (live / f"{n}.new").rename(live / f"{n}.out")
            n += 1
        time.sleep(0.2)
else:
    world.serve()
    keys = game.mods(game.make(ROOT, WHAT != "files") / "mods")
    if SETUP.name != "moru2.exe":
        install(BEFORE if WHAT == "over" else SETUP)
    hands = Hands(PROGRAM, ENV, OUT / "log")
    say(f"======== {WHAT}")
    try:
        over() if WHAT == "over" else walk()
    except SystemExit as error:
        check("it goes on to its end", False, error)
    except Exception:
        traceback.print_exc()
        check("it goes on to its end", False)
    hands.close()
    say(f"{WHAT}: {'GOOD' if not wrong else 'NOT GOOD: ' + '; '.join(wrong)}")
    sys.exit(bool(wrong))
