"""stop.py <play.exe> <installer> <mesa> <pictures> <hold.jar> [<a newer moru.exe>]: somebody is in a world and ends the game with moru's button. Was the world saved?

The world is world.py's: its clock places a block every second and says the number, which stands in the game's log. The game is opened again afterwards, and
the first number it says then tells what was lost. With a delay the game waits for that long before it saves, as a large pack may (Hold.java)."""
import ctypes, json, os, pathlib, re, shutil, subprocess, sys, time
from ctypes import byref, wintypes

import world

PLAY, SETUP, MESA, OUT, HOLD = (pathlib.Path(word).resolve() for word in sys.argv[1:6])
NEWER = pathlib.Path(sys.argv[6]).resolve() if len(sys.argv) > 6 else None
HOME = pathlib.Path(os.environ["USERPROFILE"])
ROOT = HOME / "moru"
COUNT = re.compile(r"\[CHAT\] count (\d+)")
LONGEST = 100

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
    """Over all others, where the mouse reaches it."""
    for other in shown:
        user.SetWindowPos(other, wintypes.HWND(-2), 0, 0, 0, 0, 0x13)
    x, y, width, height = place or (0, 0, 0, 0)
    user.SetWindowPos(which, wintypes.HWND(-1), x, y, width, height, 0x10 if place else 0x13)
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
        self.run = subprocess.Popen([program], cwd=pathlib.Path(program).parent)
        time.sleep(8)
        self.window = window(self.run.pid)
        front(self.window, (0, 0, 916, 639))
        time.sleep(2)

    def close(self):
        self.run.kill()
        self.run.wait()
        shown.clear()


class Game:
    """A pack with the world in it, started by the test player, since nobody is signed in here."""

    def __init__(self, pack):
        self.home = ROOT / "i" / pack
        self.is_old = json.loads(text(self.home / "instance.json"))["game"].startswith("1.12")
        self.log = self.home / "game/logs/latest.log"
        self.log.unlink(missing_ok=True)
        (self.home / "running.json").unlink(missing_ok=True)
        words = [PLAY, ROOT, "--pack", pack] + ([] if self.is_old else ["--world", "Test"])
        self.said = OUT / f"{pack}-{number}.txt"
        self.player = subprocess.Popen(words, stdout=self.said.open("wb"), stderr=subprocess.STDOUT)
        note = wait_for(lambda: text(self.home / "running.json"), 90) or sys.exit(f"{pack} did not start: {text(self.said)[-600:]}")
        self.pid = json.loads(note)["pid"]
        # May ask how it ended, hold it still and end it.
        self.process = wintypes.HANDLE(kernel.OpenProcess(0x0400 | 0x0800 | 0x0001 | 0x00100000, False, self.pid))
        self.window = window(self.pid, 180)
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
        self.player.wait(60)


def java_args(pack, arguments):
    file = ROOT / "i" / pack / "instance.json"
    kept = json.loads(text(file))
    kept["javaArgs"] = arguments
    file.write_text(json.dumps(kept))


def installed():
    return pathlib.Path(os.environ["LOCALAPPDATA"]) / "moru 2" / "moru2.exe"


def try_it(name, program, pack, held=0, replaces=False):
    """One game, ended by the button. Returns what is wrong."""
    say(f"======== {name}")
    java_args(pack, [f"-javaagent:{HOLD.as_posix()}={held}"] if held else [])
    saves = ROOT / "i" / pack / "game/saves"
    shutil.rmtree(saves, ignore_errors=True)
    shutil.copytree(WORLDS[pack], saves / "Test")
    game = Game(pack)
    wrong = []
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
    moru = Moru(program)
    wait_for(lambda: max(game.counts()) >= 35, 90)
    picture(f"{name}-in-the-world", game.window)
    press(moru.window, 805, 85)
    time.sleep(2)
    picture(f"{name}-page", moru.window)
    press(moru.window, 747, 97)
    began, last = time.monotonic(), max(game.counts())
    since = lambda: time.monotonic() - began
    for seconds in (6, 25) if held else (6,):
        wait_for(lambda: not game.is_alive(), max(0, seconds - since()))
        if game.is_alive():
            picture(f"{name}-after-{seconds}", moru.window)
    is_over = wait_for(lambda: not game.is_alive(), LONGEST)
    last = max(last, *game.counts())
    lines = text(game.log).splitlines()
    for line in text(game.home / "log.txt").splitlines():
        if line.startswith("[Hold]"):
            say("    " + line)
    for line in lines:
        if any(word in line for word in ("Stopping!", "Saving worlds", "All dimensions are saved")):
            say("    " + line[:110])
    says = [word for word in ("Stopping!", "Stopping server", "Saving players", "Saving worlds", "Saving chunks", "All dimensions are saved") if any(word in line for line in lines)]
    say(f"    ended: {bool(is_over)} {since():.1f} s after the button, code {game.code() if is_over else None}; its log: {', '.join(says) or 'nothing of an end'}")
    time.sleep(3)
    picture(f"{name}-over", moru.window)
    if not is_over:
        wrong.append("it never ended")
        game.kill()
    elif game.code() != 0:
        wrong.append(f"it ended with {game.code()}")
    shutil.copy(game.log, OUT / f"{name}-1.log")
    moru.close()
    for log in pathlib.Path(program).parent.glob("moru*.log"):
        shutil.copy(log, OUT / f"{name}-moru.log")
        for line in text(log).splitlines()[-60:]:
            if "asked to close" in line or "still there" in line or "by force" in line or "panicked" in line:
                say("    moru: " + line[:160])
    java_args(pack, [])

    game = Game(pack)
    wait_for(lambda: len(game.counts()) >= 4, 30)
    picture(f"{name}-opened-again", game.window)
    first = game.counts()[0]
    is_there = "the last block is there" in text(game.log)
    lost = last - (first - 1)
    say(f"    {last} s were played, {first - 1} s of them are saved: {lost} s LOST; the last saved block is there: {is_there}")
    if lost > 1:
        wrong.append(f"{lost} s are lost")
    shutil.copy(game.log, OUT / f"{name}-2.log")
    game.kill()
    say(f"    {name}: {'; '.join(wrong) or 'GOOD'}")
    return wrong


OUT.mkdir(parents=True, exist_ok=True)
subprocess.run([SETUP, "/S"], check=True, timeout=180)
(ROOT / "i").mkdir(parents=True, exist_ok=True)
(ROOT / "settings.json").write_text('{"language":"ko","side":"play","keepsWindow":true}')
WORLDS, PACKS = {}, {}
for version, java in ("1.12.2", "JAVA_HOME_8_X64"), ("1.20.1", "JAVA_HOME_17_X64"):
    done = subprocess.run([PLAY, ROOT, version, "forge", "--no-start"], capture_output=True, text=True, encoding="utf-8", errors="replace")
    if done.returncode:
        sys.exit(f"{version} could not be installed: {(done.stdout + done.stderr)[-900:]}")
    for file in (ROOT / "i").glob("*/instance.json"):
        kept = json.loads(text(file))
        if kept["game"] == version:
            kept.update(memoryMb=2048, window={"size": {"width": 854, "height": 480}}, wantsMangchi=False)
            file.write_text(json.dumps(kept))
            PACKS[version] = file.parent.name
    pack = PACKS[version]
    options = "guiScale:2\nlang:en_us\npauseOnLostFocus:false\ntutorialStep:none\nrenderDistance:4\nmaxFps:60\nsoundCategory_master:0.0\n"
    if version != "1.12.2":
        options += "onboardAccessibility:false\nskipMultiplayerWarning:true\nsimulationDistance:5\n"
    (ROOT / "i" / pack / "game").mkdir(exist_ok=True)
    (ROOT / "i" / pack / "game/options.txt").write_text(options)
    WORLDS[pack] = world.make(version, str(pathlib.Path(os.environ[java]) / "bin/java.exe"), pathlib.Path(os.environ["RUNNER_TEMP"]) / f"world-{version}")
    say(f"{version} is installed as {pack}")
for java in (ROOT / "store/runtimes").glob("java-*/bin"):
    for file in "opengl32.dll", "libgallium_wgl.dll", "libglapi.dll", "dxil.dll":
        if (MESA / file).exists():
            shutil.copy(MESA / file, java)

old, new = PACKS["1.12.2"], PACKS["1.20.1"]
all_wrong = {}


def prove(name, *words, **more):
    """One that cannot be brought to its end doesn't keep the others from theirs."""
    try:
        return try_it(name, *words, **more)
    except (Exception, SystemExit) as error:
        picture(f"{name}-broke-off")
        say(f"    {name} BROKE OFF: {type(error).__name__} {error}")
        for program in "javaw.exe", "play.exe", "moru.exe", "moru2.exe":
            subprocess.run(["taskkill", "/F", "/IM", program], capture_output=True)
        shown.clear()
        return ["it broke off"]


if NEWER:
    all_wrong["mended-1.12.2"] = prove("mended-1.12.2", NEWER, old)
    all_wrong["mended-1.20.1"] = prove("mended-1.20.1", NEWER, new)
    all_wrong["mended-1.20.1-slow-40"] = prove("mended-1.20.1-slow-40", NEWER, new, held=40)
    all_wrong["mended-1.12.2-slow-40"] = prove("mended-1.12.2-slow-40", NEWER, old, held=40)
else:
    prove("seventh-1.12.2", installed(), old)
    prove("seventh-1.20.1", installed(), new, replaces=True)
    prove("seventh-1.20.1-slow-40", installed(), new, held=40)
for name, wrong in all_wrong.items():
    say(f"{name}: {'; '.join(wrong) or 'GOOD'}")
sys.exit(any(all_wrong.values()))
