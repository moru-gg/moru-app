"""stop.py <installer> <java's folder> <pictures> [<another moru.exe>]: ends games with the installed moru, or with another program over the same packs.

No game is needed for it. StandIn.java's window lies in a pack's folder as a game does, writes its log, and takes as long to load and to save as it is told.
moru has to wait for it however long that is, and ends it only when somebody chooses 「강제로 끄기」."""
import ctypes, os, pathlib, shutil, subprocess, sys, time
from ctypes import byref, wintypes

SETUP, JAVA, OUT = (pathlib.Path(word).resolve() for word in sys.argv[1:4])
PROGRAM = pathlib.Path(sys.argv[4]).resolve() if len(sys.argv) > 4 else pathlib.Path(os.environ["LOCALAPPDATA"]) / "moru 2" / "moru2.exe"
INSTALLED = pathlib.Path(os.environ["LOCALAPPDATA"]) / "moru 2" / "moru2.exe"
ROOT = pathlib.Path(os.environ["USERPROFILE"]) / "moru"
HERE = pathlib.Path(__file__).resolve().parent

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
        self.run = subprocess.Popen([program], cwd=pathlib.Path(program).parent, stdout=self.said.open("wb"), stderr=subprocess.STDOUT)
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

    def close(self):
        self.run.kill()
        self.run.wait()
        shown.clear()


def get_pack(words):
    """By hand: 둘러보기, CurseForge, the search, and the green button of the first one."""
    moru = Moru(INSTALLED)
    for x, y in (368, 24), (269, 84), (280, 130):
        press(moru.window, x, y)
        time.sleep(6)
    for letter in words.upper():
        user.keybd_event(ord(letter), user.MapVirtualKeyW(ord(letter), 0), 0, 0)
        user.keybd_event(ord(letter), user.MapVirtualKeyW(ord(letter), 0), 2, 0)
        time.sleep(0.08)
    time.sleep(9)
    picture("found", moru.window)
    rows = [y for _, y in green(640, 480, 641, 598)]
    if not rows:
        raise SystemExit("nothing was found")
    press(moru.window, 640, (rows[0] + rows[-1]) // 2)
    began, seen, same = time.monotonic(), 0, 0
    while same < 5:
        time.sleep(3)
        if time.monotonic() - began > 600:
            raise SystemExit("the pack is not there after ten minutes")
        now = sum(1 for file in ROOT.rglob("*") if file.is_file())
        is_whole = any((ROOT / "i").glob("*/instance.json")) and not any((ROOT / "i").glob("*/coming.json"))
        same = same + 1 if is_whole and now == seen else 0
        seen = now
    picture("got", moru.window)
    moru.close()
    [file] = (ROOT / "i").glob("*/instance.json")
    return file.parent


class StandIn:
    """What moru takes for the pack's game."""

    def __init__(self, pack, loads, saves):
        self.log = pack / "game/logs/latest.log"
        self.log.unlink(missing_ok=True)
        (pack / "running.json").unlink(missing_ok=True)
        words = [JAVA / "bin/javaw.exe", "-cp", CLASSES, "StandIn", "--gameDir", pack / "game", str(loads), str(saves)]
        self.run = subprocess.Popen(words, cwd=pack / "game")
        self.window = window(self.run.pid)

    def runs(self):
        return self.run.poll() is None

    def said(self, words):
        return words in text(self.log)


def close(name, pack, loads, saves, is_forced):
    """Asks one to close, on the pack's page or, while it is loading, in the drawer. Returns what is wrong."""
    say(f"======== {name}")
    game, wrong = StandIn(pack, loads, saves), []
    moru = Moru(PROGRAM)
    # 「자세히 보기」, or 「켜는 과정 보기」 as long as it is loading.
    press(moru.window, 805, 85)
    time.sleep(2.5)
    picture(f"{name}-before", moru.window)
    if loads:
        press(moru.window, 500, drawer_button())
    else:
        moru.stop_game()
    began = time.monotonic()
    since = lambda: time.monotonic() - began
    for after in 3, 25:
        wait_for(lambda: not game.runs(), max(0.1, after - since()))
        if game.runs():
            picture(f"{name}-after-{after}", moru.window)
    if is_forced:
        if not game.runs():
            wrong.append("it was ended before anybody forced it")
        elif loads:
            press(moru.window, 500, drawer_button())
        else:
            press(moru.window, 820, 224)
        time.sleep(1.2)
        picture(f"{name}-asks-by-force")
        press(moru.window, 489, 344)
    is_over = wait_for(lambda: not game.runs(), 120)
    took, code, saved = since(), game.run.poll(), game.said("Saving worlds")
    say(f"    ended: {bool(is_over)}, {took:.1f} s after the button, code {code}, it had saved: {saved}")
    time.sleep(3)
    picture(f"{name}-over", moru.window)
    for line in moru.log().splitlines():
        if any(word in line for word in ("asked to close", "still there", "by force", "panicked")):
            say("    moru: " + line[:160])
    moru.close()
    if not is_over:
        wrong.append("it never ended")
        game.run.kill()
    elif is_forced == saved or (code == 0) == is_forced:
        wrong.append(f"it ended with {code}, and had {'' if saved else 'not '}saved")
    say(f"{name}: {'; '.join(wrong) or 'GOOD'}")
    return wrong


OUT.mkdir(parents=True, exist_ok=True)
CLASSES = OUT.parent / "classes"
subprocess.run([JAVA / "bin/javac.exe", "-d", CLASSES, HERE / "StandIn.java"], check=True)
subprocess.run([SETUP, "/S"], check=True, timeout=180)
ROOT.mkdir(parents=True, exist_ok=True)
(ROOT / "settings.json").write_text('{"language":"ko","side":"play","keepsWindow":true}')
wrong = []
try:
    pack = get_pack("fabulously optimized")
    for case in (
        # A name, how long it loads, how long it saves, and whether somebody forces it.
        ("saves", 0, 2, False),
        ("saves-for-40-s", 0, 40, False),
        ("never-saves", 0, -1, True),
        ("loads-for-60-s", 60, 2, False),
        ("never-loads", -1, 2, True),
    ):
        wrong += close(case[0], pack, *case[1:])
except (Exception, SystemExit) as error:
    picture("broke-off")
    say(f"BROKE OFF, {type(error).__name__}: {error}")
    wrong.append("broke off")
sys.exit(bool(wrong))
