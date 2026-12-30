"""stop.py <play.exe> <installer> <mesa> <pictures> <hold.jar> <case> [<another moru.exe>]: somebody is in a world and ends the game with moru's button.
Was the world saved? A case is named <program>-<version of the game>[-early | -slow-<seconds> | -force | -giveup].

The world is world.py's: its clock places a block every second and says the number, which stands in the game's log. The game is opened again afterwards, and
the first number it says then tells what was lost. A slow one waits for that long before it saves, as a large pack may (Hold.java). With `force` it never
saves, and is ended by force. `early` is the button before 1.12.2 saves by itself, which it does every 45 seconds. <program>-rlcraft gets that pack from CurseForge with the
installed moru, and ends it once in its menu and once while it is loading.

The program `own` is a moru built with the feature `test-player`, which starts the games itself. `giveup` starts one, opens the drawer while it is
loading, and gives it up there: first a game that does nothing any more, so that it has to be ended by force, then one that closes by itself when it is there.
Several cases with the same program and version go behind each other, with commas between them."""
import ctypes, json, os, pathlib, re, shutil, subprocess, sys, time
from ctypes import byref, wintypes

import world

PLAY, SETUP, MESA, OUT, HOLD = (pathlib.Path(word).resolve() for word in sys.argv[1:6])
CASES = sys.argv[6].split(",")
ANOTHER = pathlib.Path(sys.argv[7]).resolve() if len(sys.argv) > 7 else None
HOME = pathlib.Path(os.environ["USERPROFILE"])
ROOT = HOME / "moru"
COUNT = re.compile(r"\[CHAT\] count (\d+)")
LONGEST = 100

IS_OWN = CASES[0].startswith("own-")

user = ctypes.WinDLL("user32")
kernel = ctypes.WinDLL("kernel32")
kernel.OpenProcess.restype = wintypes.HANDLE
user.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND] + [ctypes.c_int] * 4 + [wintypes.UINT]
EACH = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
number = 0


def say(*words):
    print(time.strftime("%H:%M:%S"), *words, flush=True)


def windows(pid):
    found = []

    def each(window, _):
        of = wintypes.DWORD()
        user.GetWindowThreadProcessId(wintypes.HWND(window), byref(of))
        if of.value == pid and user.IsWindowVisible(wintypes.HWND(window)) and user.GetWindowTextLengthW(wintypes.HWND(window)):
            found.append(wintypes.HWND(window))
        return True

    user.EnumWindows(EACH(each), 0)
    return found


def window(pid, seconds=60):
    for _ in range(seconds * 4):
        if found := windows(pid):
            return found[0]
        time.sleep(0.25)
    raise SystemExit(f"no window of process {pid}")


def front(which, place=None):
    """Over all others, where the mouse reaches it. A window that does nothing for a while isn't waited for."""
    for other in shown:
        user.SetWindowPos(other, wintypes.HWND(-2), 0, 0, 0, 0, 0x4013)
    x, y, width, height = place or (0, 0, 0, 0)
    user.SetWindowPos(which, wintypes.HWND(-1), x, y, width, height, 0x10 if place else 0x4013)
    shown.append(which)
    user.SetForegroundWindow(which)
    time.sleep(0.4)


shown = []


def press(which, x, y):
    front(which)
    point = wintypes.POINT(x, y)
    user.ClientToScreen(which, byref(point))
    user.SetCursorPos(point.x, point.y)
    time.sleep(0.3)
    user.mouse_event(2, 0, 0, 0, 0)
    time.sleep(0.08)
    user.mouse_event(4, 0, 0, 0, 0)
    time.sleep(0.3)


def picture(name, which=None):
    from PIL import ImageGrab

    global number
    if which:
        front(which)
    number += 1
    ImageGrab.grab().save(OUT / f"{number:02}-{name}.png")


def light_block(left, top, right, bottom, side):
    """The first block of light points of this size in this part of moru's window: the filled mark on a button."""
    from PIL import ImageGrab

    screen = ImageGrab.grab().convert("RGB")
    is_light = lambda x, y: all(min(screen.getpixel((x + 8 + i, y + 31 + j))) > 200 for i in range(side) for j in range(side))
    return next(((x, y) for y in range(top, bottom) for x in range(left, right) if is_light(x, y)), None)


def green(left, top, right, bottom):
    """The points of a green button in this part of moru's window."""
    from PIL import ImageGrab

    screen = ImageGrab.grab().convert("RGB")
    is_green = lambda r, g, b: 150 < r < 190 and 185 < g < 215 and 95 < b < 140
    return [(x, y) for x in range(left, right, 2) for y in range(top, bottom, 2) if is_green(*screen.getpixel((x + 8, y + 31)))]


def drawer_button():
    """How far down the button at the left of the drawer is: its edge is the only long straight line there. It moves with what is said above it."""
    from PIL import ImageGrab

    screen = ImageGrab.grab().convert("RGB")
    edge = [max(screen.getpixel((466 + 8, y + 31))) for y in range(110, 420)]
    for y in range(len(edge) - 18):
        if edge[y] > 55 and len(set(edge[y:y + 18])) == 1:
            return 110 + y + 11
    raise SystemExit("the drawer has no button")


def text(file):
    try:
        return file.read_text("utf-8", "replace")
    except OSError:
        return ""


def wait_for(done, seconds, pause=0.25):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        if found := done():
            return found
        time.sleep(pause)
    return None


class Moru:
    def __init__(self, program):
        global number
        number += 1
        # An installed one writes its log beside itself, any other says it.
        self.beside = pathlib.Path(program).parent / "moru2.log"
        self.said = OUT / f"{number:02}-moru.txt"
        plays = os.environ | ({"MORU_PLAY_AS": "Moru"} if IS_OWN else {})
        self.run = subprocess.Popen([program], cwd=pathlib.Path(program).parent, env=plays, stdout=self.said.open("wb"), stderr=subprocess.STDOUT)
        time.sleep(8)
        self.window = window(self.run.pid)
        front(self.window, (0, 0, 916, 639))
        time.sleep(2)

    def log(self):
        return text(self.said) + text(self.beside)

    def stop_game(self):
        """The button on the pack's page, and the same in the question it asks: left of the green one."""
        # The square on it: no other light block of this size is in that row, and other buttons move it.
        square = light_block(390, 80, 880, 108, 7)
        if not square:
            raise SystemExit("the page of the pack has no button that ends the game")
        press(self.window, square[0] + 3, square[1] + 3)
        time.sleep(1.2)
        picture("asks")
        stays = green(300, 240, 700, 420)
        if not stays:
            raise SystemExit("the question before the end did not come")
        rows = [y for _, y in stays]
        press(self.window, min(x for x, _ in stays) - 50, (min(rows) + max(rows)) // 2)

    def open_page(self):
        """The only pack there is."""
        press(self.window, 55, 220)
        time.sleep(2.5)

    def close(self):
        self.run.kill()
        self.run.wait()
        shown.clear()


class Game:
    """A pack with the world in it, started by `moru` on its page, or by the test player."""

    def __init__(self, pack, enters=True, moru=None):
        self.home = ROOT / "i" / pack
        self.is_old = json.loads(text(self.home / "instance.json"))["game"].startswith("1.12")
        self.log = self.home / "game/logs/latest.log"
        self.log.unlink(missing_ok=True)
        (self.home / "running.json").unlink(missing_ok=True)
        self.said, self.player = OUT / f"{pack}-{number}.txt", None
        if moru:
            # Into the world right away, where the game can be told to.
            enter = light_block(726, 194, 767, 390, 6) if enters and not self.is_old else None
            press(moru.window, *((enter[0] + 20, enter[1] + 3) if enter else (756, 97)))
        else:
            words = [PLAY, ROOT, "--pack", pack] + ([] if self.is_old else ["--world", "Test"])
            self.player = subprocess.Popen(words, stdout=self.said.open("wb"), stderr=subprocess.STDOUT)
        note = wait_for(lambda: text(self.home / "running.json"), 90)
        if not note:
            if moru:
                picture("not-started", moru.window)
            raise SystemExit(f"{pack} did not start: {(text(self.said) or (moru.log() if moru else ''))[-600:]}")
        self.pid = json.loads(note)["pid"]
        # May ask how it ended, hold it still and end it.
        self.process = wintypes.HANDLE(kernel.OpenProcess(0x0400 | 0x0800 | 0x0001 | 0x00100000, False, self.pid))
        self.window = window(self.pid, 180)
        if not enters:
            return
        if self.is_old:
            self.enter()
        if not wait_for(lambda: self.counts(), 240):
            picture("not-in-the-world", self.window)
            raise SystemExit(f"{pack}: nobody is in the world: {text(self.log)[-900:]}")

    def enter(self):
        """1.12.2 cannot be told to open a world: 싱글플레이, the first world, and its button. With the interface at 2."""
        wait_for(lambda: "Forge Mod Loader has successfully loaded" in text(self.log), 240)
        time.sleep(14)
        for _ in range(4):
            box = wintypes.RECT()
            user.GetClientRect(self.window, byref(box))
            wide, high = box.right, box.bottom
            press(self.window, wide // 2, high // 4 + 116)
            time.sleep(3)
            press(self.window, wide // 2, 104)
            time.sleep(1)
            picture("the-world-is-chosen", self.window)
            press(self.window, wide // 2 - 158, high - 84)
            if wait_for(lambda: self.counts(), 45):
                return
            picture("not-yet-in-the-world", self.window)
            user.keybd_event(0x1B, 1, 0, 0)
            user.keybd_event(0x1B, 1, 2, 0)
            time.sleep(3)

    def counts(self):
        return [int(count) for count in COUNT.findall(text(self.log))]

    def is_alive(self):
        return kernel.WaitForSingleObject(self.process, 0) != 0

    def code(self):
        code = wintypes.DWORD()
        kernel.GetExitCodeProcess(self.process, byref(code))
        return ctypes.c_int32(code.value).value

    def kill(self):
        kernel.TerminateProcess(self.process, 9)
        if self.player:
            self.player.wait(60)


def java_args(pack, arguments):
    file = ROOT / "i" / pack / "instance.json"
    kept = json.loads(text(file))
    kept["javaArgs"] = arguments
    file.write_text(json.dumps(kept))


def installed():
    return pathlib.Path(os.environ["LOCALAPPDATA"]) / "moru 2" / "moru2.exe"


def prove(name, program, pack, seconds=0, forces=False, replaces=False, at=35):
    """One game, ended by the button. Returns what is wrong."""
    say(f"======== {name}")
    java_args(pack, [f"-javaagent:{HOLD.as_posix()}={3000 if forces else seconds}"] if seconds or forces else [])
    saves = ROOT / "i" / pack / "game/saves"
    shutil.rmtree(saves / "Test", ignore_errors=True)
    shutil.copytree(WORLD, saves / "Test")
    wrong = []
    if IS_OWN:
        moru = Moru(program)
        moru.open_page()
        picture("before", moru.window)
        game = Game(pack, moru=moru)
    else:
        game = Game(pack)
    if replaces:
        # The one who started the game goes, and moru is installed anew while it runs.
        moru = Moru(program)
        game.player.kill()
        time.sleep(2)
        say(f"    whoever started the game is killed; it runs: {game.is_alive()}")
        before = max(game.counts())
        done = subprocess.run([SETUP, "/S"], timeout=120).returncode
        time.sleep(3)
        after = max(game.counts())
        say(f"    installed over the running moru: {done}; the game runs: {game.is_alive()}, it counted {before} before and {after} after")
        if not game.is_alive() or after <= before:
            wrong.append("the game didn't go on")
        moru.close()
    if not IS_OWN:
        moru = Moru(program)
    wait_for(lambda: max(game.counts()) >= at, 90)
    picture("in-the-world", game.window)
    if not IS_OWN:
        press(moru.window, 805, 85)
        time.sleep(2)
    picture("page", moru.window)
    moru.stop_game()
    began, at_press = time.monotonic(), max(game.counts())
    since = lambda: time.monotonic() - began
    if ANOTHER and not wait_for(lambda: "asked to close" in moru.log(), 6):
        picture("not-heard", moru.window)
        raise SystemExit(f"moru has not heard the button: {moru.log()[-700:]}")
    for after in (3, 12, 27) if seconds or forces else (3, 12):
        wait_for(lambda: not game.is_alive(), max(0.1, after - since()))
        if game.is_alive():
            picture(f"after-{after}", moru.window)
    if forces:
        wait_for(lambda: not game.is_alive(), max(0.1, 45 - since()))
        if not game.is_alive():
            wrong.append("it was ended before anybody forced it")
        say(f"    it is there {since():.0f} s after the button: {game.is_alive()}")
        press(moru.window, 820, 224)
        time.sleep(1.2)
        picture("asks-by-force")
        press(moru.window, 489, 344)
    is_over = wait_for(lambda: not game.is_alive(), LONGEST)
    took, code = since(), game.code() if is_over else None
    last = max(at_press, *game.counts())
    for line in text(game.home / "log.txt").splitlines():
        if line.startswith("[Hold]"):
            say("    " + line)
    for line in text(game.log).splitlines():
        if any(word in line for word in ("Stopping!", "Stopping server", "Saving worlds", "All dimensions are saved")):
            say("    game: " + line[:130])
    say(f"    ended: {bool(is_over)}, {took:.1f} s after the button, code {code}")
    time.sleep(3)
    picture("over", moru.window)
    if not is_over:
        wrong.append("it never ended")
        game.kill()
    elif code != 0 and not forces:
        wrong.append(f"it ended with {code}")
    shutil.copy(game.log, OUT / f"{name}-1.log")
    for line in moru.log().splitlines():
        if any(word in line for word in ("asked to close", "still there", "by force", "panicked")):
            say("    moru: " + line[:160])
    moru.close()
    java_args(pack, [])

    game = Game(pack)
    wait_for(lambda: len(game.counts()) >= 4, 30)
    picture("opened-again", game.window)
    saved = game.counts()[0] - 1
    is_there = "the last block is there" in text(game.log)
    lost = max(0, at_press - saved)
    say(f"    {at_press} s in the world when the button was pressed, {last} at its end, {saved} are saved: {lost} s LOST; the last saved block is there: {is_there}")
    if lost > 1 and not forces:
        wrong.append(f"{lost} s are lost")
    shutil.copy(game.log, OUT / f"{name}-2.log")
    game.kill()
    say(f"{name}: {'; '.join(wrong) or 'GOOD'}")
    return wrong


def give_up(name, program, pack):
    """「그만두기」 in the drawer while the game is loading. Returns what is wrong."""
    say(f"======== {name}")
    ntdll = ctypes.WinDLL("ntdll")
    java_args(pack, [])
    wrong = []
    moru = Moru(program)
    moru.open_page()
    for answers in (False, True):
        # The page is free again once the drawer has nothing to show.
        if not wait_for(lambda: green(712, 80, 800, 114), 10):
            press(moru.window, 868, 72)
            if not wait_for(lambda: green(712, 80, 800, 114), 10):
                picture("no-play", moru.window)
                raise SystemExit("the page of the pack offers no start")
        game = Game(pack, enters=False, moru=moru)
        if not answers:
            ntdll.NtSuspendProcess(game.process)
        press(moru.window, 745, 25)
        time.sleep(1.2)
        picture("drawer", moru.window)
        press(moru.window, 500, drawer_button())
        began = time.monotonic()
        since = lambda: time.monotonic() - began
        for after in (2, 23):
            wait_for(lambda: not game.is_alive(), max(0.1, after - since()))
            if game.is_alive():
                picture(f"given-up-{after}", moru.window)
        if not answers:
            if not game.is_alive():
                wrong.append("a game that did nothing was ended before anybody forced it")
            press(moru.window, 500, drawer_button())
            time.sleep(1.2)
            picture("asks-by-force")
            press(moru.window, 489, 344)
        is_over = wait_for(lambda: not game.is_alive(), 200)
        took, code = since(), game.code() if is_over else None
        say(f"    {'loading' if answers else 'frozen'}: ended {bool(is_over)}, {took:.1f} s after it was given up, code {code}, said Stopping!: {'Stopping!' in text(game.log)}")
        time.sleep(3)
        picture("over", moru.window)
        if not is_over:
            wrong.append("it never ended")
            game.kill()
        elif answers and code != 0:
            wrong.append(f"it ended with {code}")
        shutil.copy(game.log, OUT / f"{name}-{'loading' if answers else 'frozen'}.log")
    for line in moru.log().splitlines():
        if any(word in line for word in ("asked to close", "still there", "by force", "panicked")):
            say("    moru: " + line[:160])
    moru.close()
    say(f"{name}: {'; '.join(wrong) or 'GOOD'}")
    return wrong


def get_rlcraft():
    """둘러보기, CurseForge, the search, and the green button of the first one."""
    from PIL import ImageGrab

    moru = Moru(installed())
    for x, y in (368, 24), (269, 84), (280, 130):
        press(moru.window, x, y)
        time.sleep(6)
    for letter in "RLCRAFT":
        user.keybd_event(ord(letter), user.MapVirtualKeyW(ord(letter), 0), 0, 0)
        user.keybd_event(ord(letter), user.MapVirtualKeyW(ord(letter), 0), 2, 0)
        time.sleep(0.08)
    time.sleep(9)
    picture("found", moru.window)
    screen = ImageGrab.grab().convert("RGB")
    rows = [y for y in range(480, 599) if (lambda r, g, b: 150 < r < 190 and 185 < g < 215 and 95 < b < 140)(*screen.getpixel((648, y + 31)))]
    press(moru.window, 640, (rows[0] + rows[-1]) // 2)
    began, seen, same = time.monotonic(), 0, 0
    while same < 5:
        time.sleep(3)
        if time.monotonic() - began > 600:
            raise SystemExit("RLCraft is not there after ten minutes")
        now = sum(1 for file in ROOT.rglob("*") if file.is_file())
        is_whole = any((ROOT / "i").glob("*/instance.json")) and not any((ROOT / "i").glob("*/coming.json"))
        same = same + 1 if is_whole and now == seen else 0
        seen = now
    picture("got", moru.window)
    moru.close()


def close_rlcraft(name, program, pack, loads):
    """The button in its menu, or while it is loading: then it can end only when that is done."""
    say(f"======== {name}")
    game = Game(pack, enters=False)
    moru = Moru(program)
    if loads:
        time.sleep(12)
    else:
        if not wait_for(lambda: "The game loaded in approximately" in text(game.log), 400):
            raise SystemExit(f"no menu: {text(game.log)[-500:]}")
        time.sleep(25)
    picture("before", game.window)
    press(moru.window, 805, 85)
    time.sleep(2)
    moru.stop_game()
    began = time.monotonic()
    wait_for(lambda: not game.is_alive(), 25)
    if game.is_alive():
        picture("after-25", moru.window)
    is_over = wait_for(lambda: not game.is_alive(), 400)
    took = time.monotonic() - began
    says = "Stopping!" in text(game.log)
    reports = [file.name for file in (game.home / "game/crash-reports").glob("*")] if (game.home / "game/crash-reports").exists() else []
    say(f"    ended: {bool(is_over)}, {took:.1f} s after the button, code {game.code() if is_over else None}, said Stopping!: {says}, crash reports: {reports}")
    time.sleep(3)
    picture("over", moru.window)
    shutil.copy(game.log, OUT / f"{name}.log")
    for line in moru.log().splitlines():
        if any(word in line for word in ("asked to close", "still there", "by force", "panicked")):
            say("    moru: " + line[:160])
    moru.close()
    is_good = is_over and game.code() == 0 and says and not reports
    if not is_over:
        game.kill()
    say(f"{name}: {'GOOD' if is_good else 'NOT GOOD'}")
    return not is_good


def add_driver():
    for runtime in (ROOT / "store/runtimes").glob("java-*/bin"):
        for name in "opengl32.dll", "libgallium_wgl.dll", "libglapi.dll", "dxil.dll":
            if (MESA / name).exists():
                shutil.copy(MESA / name, runtime)


OUT.mkdir(parents=True, exist_ok=True)
subprocess.run([SETUP, "/S"], check=True, timeout=180)
(ROOT / "i").mkdir(parents=True, exist_ok=True)
(ROOT / "settings.json").write_text('{"language":"ko","side":"play","keepsWindow":true}')
if CASES[0].endswith("-rlcraft"):
    try:
        get_rlcraft()
        add_driver()
        [file] = (ROOT / "i").glob("*/instance.json")
        kept = json.loads(text(file))
        kept.update(window={"size": {"width": 854, "height": 480}}, wantsMangchi=False)
        file.write_text(json.dumps(kept))
        wrong = [close_rlcraft(f"{CASES[0]}-{when}", ANOTHER or installed(), file.parent.name, when == "loading") for when in ("menu", "loading")]
    except (Exception, SystemExit) as error:
        picture("broke-off")
        say(f"{CASES[0]}: BROKE OFF, {type(error).__name__}: {error}")
        wrong = [True]
    sys.exit(any(wrong))
version = CASES[0].split("-")[1]
java = "JAVA_HOME_8_X64" if version == "1.12.2" else "JAVA_HOME_17_X64"
done = subprocess.run([PLAY, ROOT, version, "forge", "--no-start"], capture_output=True, text=True, encoding="utf-8", errors="replace")
if done.returncode:
    sys.exit(f"{version} could not be installed: {(done.stdout + done.stderr)[-900:]}")
[file] = (ROOT / "i").glob("*/instance.json")
kept = json.loads(text(file))
kept.update(memoryMb=2048, window={"size": {"width": 854, "height": 480}}, wantsMangchi=False)
file.write_text(json.dumps(kept))
options = "guiScale:2\nlang:en_us\npauseOnLostFocus:false\ntutorialStep:none\nrenderDistance:4\nmaxFps:60\nsoundCategory_master:0.0\n"
if version != "1.12.2":
    options += "onboardAccessibility:false\nskipMultiplayerWarning:true\nsimulationDistance:5\n"
(file.parent / "game").mkdir(exist_ok=True)
(file.parent / "game/options.txt").write_text(options)
WORLD = world.make(version, str(pathlib.Path(os.environ[java]) / "bin/java.exe"), pathlib.Path(os.environ["RUNNER_TEMP"]) / "world")
add_driver()
bad = []
for case in CASES:
    how = case.split("-")[2:]
    program, pack = ANOTHER or installed(), file.parent.name
    try:
        if how == ["giveup"]:
            wrong = give_up(case, program, pack)
        else:
            wrong = prove(case, program, pack, seconds=int(how[1]) if how[:1] == ["slow"] else 0, forces=how == ["force"],
                          replaces=case == "seventh-1.20.1", at=5 if how == ["early"] else 35)
    except (Exception, SystemExit) as error:
        picture("broke-off")
        say(f"{case}: BROKE OFF, {type(error).__name__}: {error}")
        wrong = [True]
        # What it left would be in the way of the next one.
        for name in "java.exe", "javaw.exe", "play.exe", pathlib.Path(program).name:
            subprocess.run(["taskkill", "/F", "/IM", name], capture_output=True)
        shown.clear()
    bad += wrong
sys.exit(bool(bad))
