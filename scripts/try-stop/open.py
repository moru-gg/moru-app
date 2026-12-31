"""open.py <installer> <pictures> <case>: gets a large modpack from CurseForge in the installed moru, and when it isn't opened within three minutes, says what every thread
of moru is doing. Then another version of a modpack that is there; and the large one once more after moru was closed, when it hung.
`fresh`: there is one small modpack. `many`: there are 33 that nobody has counted yet. `browsed`: somebody has looked through 둘러보기 before that. `scrolled`: far down and fast.
`slow-pictures-scrolled`: the server of CurseForge's pictures doesn't answer, so that hundreds of them wait while somebody scrolls.
`linked`: the large one is the CurseForge app's, and moru has none of its files. What going to another version changes is looked at and given up, and then looked at to the end; the
modpack of its own with that version is given up as well, and then made.
`forge-slow`: Forge's server needs 20 seconds for a list and 40 for a file. `forge-odd`: it also says of files it has, once each, that there are none; and the modpack is given up
while moru waits for it, and then got.
`wheel`: with 33 modpacks, the wheel turned at a person's pace, 5 and 15 clicks a second, in the list of them, in 둘러보기 and in the mods of a large one; and a letter typed while
the list still glides. `still`: a modpack's page is opened, its tabs, back, and all of it once more: what the window shows in the first second after each press, every 50 ms.
`start`: the CurseForge app has 33 modpacks, and moru is started three times: what it and Windows Defender do in the first minute.
With `-defended` behind any of them Windows Defender looks at every file, as it does on a person's computer; the image of the runner has that switched off."""
import collections, ctypes, glob, json, os, pathlib, re, shutil, subprocess, sys, time
from ctypes import byref, wintypes

import psutil

SETUP, OUT = (pathlib.Path(word).resolve() for word in sys.argv[1:3])
CASE = sys.argv[3].removesuffix("-defended")
IS_DEFENDED = sys.argv[3].endswith("-defended")
INSTALLED = pathlib.Path(os.environ["LOCALAPPDATA"]) / "moru 2" / "moru2.exe"
ROOT = pathlib.Path(os.environ["USERPROFILE"]) / "moru"

user = ctypes.WinDLL("user32")
kernel = ctypes.WinDLL("kernel32")
kernel.OpenProcess.restype = wintypes.HANDLE
user.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND] + [ctypes.c_int] * 4 + [wintypes.UINT]
EACH = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
number = 0
wrong = []


def say(*words):
    print(time.strftime("%H:%M:%S"), *words, flush=True)


def bad(name, what):
    say(f"    {name}: {what}")
    wrong.append(f"{name}: {what}")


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


DEFEND = r"""
$ErrorActionPreference = 'Continue'
Set-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows Advanced Threat Protection' ForceDefenderPassiveMode 0 -ErrorAction SilentlyContinue
Remove-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows Defender' DisableAntiSpyware -ErrorAction SilentlyContinue
Start-Service WinDefend -ErrorAction SilentlyContinue
Set-MpPreference -DisableRealtimeMonitoring $false -DisableArchiveScanning $false -DisableBehaviorMonitoring $false -DisableIOAVProtection $false -DisableScriptScanning $false -ScanAvgCPULoadFactor 50
(Get-MpPreference).ExclusionPath | Where-Object { $_ } | ForEach-Object { Remove-MpPreference -ExclusionPath $_ }
(Get-MpPreference).ExclusionProcess | Where-Object { $_ } | ForEach-Object { Remove-MpPreference -ExclusionProcess $_ }
Update-MpSignature
Start-Sleep 15
Get-MpComputerStatus | Format-List AMRunningMode, RealTimeProtectionEnabled, OnAccessProtectionEnabled, IoavProtectionEnabled, AMServiceEnabled, AntivirusSignatureLastUpdated
"exclusions left: $((Get-MpPreference).ExclusionPath) $((Get-MpPreference).ExclusionProcess)"
"""


def defend():
    done = subprocess.run(["powershell", "-NoProfile", "-Command", DEFEND], capture_output=True, text=True, errors="replace", timeout=600)
    is_on = re.search(r"RealTimeProtectionEnabled *: *True", done.stdout) is not None
    say(f"    Windows Defender {'is ON' if is_on else 'could NOT be switched on'}")
    print(re.sub(r"\n\s*\n+", "\n", done.stdout.strip() + "\n" + done.stderr.strip()[:1500]), flush=True)


def defender():
    """How much of a processor it takes, since it was last asked."""
    global watched
    try:
        # It starts anew when it gets a new version of itself.
        if not watched or not watched.is_running():
            watched = next(one for one in psutil.process_iter(["name"]) if one.info["name"] == "MsMpEng.exe")
            watched.cpu_percent()
            time.sleep(1)
        return f"{watched.cpu_percent():.0f} %"
    except (StopIteration, psutil.Error) as error:
        return f"({type(error).__name__})"


watched = None


class Moru:
    def __init__(self):
        self.run = subprocess.Popen([INSTALLED], cwd=INSTALLED.parent)
        time.sleep(8)
        self.process = psutil.Process(self.run.pid)
        self.window = window(self.run.pid)
        front(self.window, (0, 0, 916, 639))
        time.sleep(2)

    def how(self):
        """Threads, processors and memory of it, and how much is in the folder."""
        files = [file.stat().st_size for file in ROOT.rglob("*") if file.is_file()]
        used = self.process.cpu_percent(1.0)
        return f"{self.process.num_threads()} threads, {used:.0f} % of a processor, {self.process.memory_info().rss >> 20} MB; Defender {defender()}; {len(files)} files, {sum(files) >> 20} MB"

    def close(self):
        self.run.kill()
        self.run.wait()
        shown.clear()


def megabytes():
    total = 0
    for file in ROOT.rglob("*"):
        try:
            total += file.stat().st_size if file.is_file() else 0
        except OSError:
            pass
    return total >> 20


def packs():
    """Those that are there as a whole."""
    return {file.parent.name for file in (ROOT / "i").glob("*/instance.json") if not (file.parent / "coming.json").exists()}


def types(words):
    for letter in words.upper():
        user.keybd_event(ord(letter), user.MapVirtualKeyW(ord(letter), 0), 0, 0)
        user.keybd_event(ord(letter), user.MapVirtualKeyW(ord(letter), 0), 2, 0)
        time.sleep(0.08)


def key(code):
    user.keybd_event(code, user.MapVirtualKeyW(code, 0), 0, 0)
    user.keybd_event(code, user.MapVirtualKeyW(code, 0), 2, 0)
    time.sleep(0.5)


# Where the cards of what was found are. The most downloaded one is the first, which isn't always the one that was sought.
FIRST, SECOND = None, (416, 248)
ATM9 = "715572"


def which():
    """Every modpack of CurseForge's that moru has or is getting, by its number there."""
    said = []
    for file in [*(ROOT / "i").glob("*/coming.json"), *(ROOT / "i").glob("*/instance.json")]:
        kept = text(file)
        said.append(f"{file.parent.name}/{file.name}: project {', '.join(sorted(set(re.findall(r'\"project\": ?\"([0-9]+)\"', kept)))) or '-'}")
    return "; ".join(said[:4])


def folders():
    """Every modpack and every beginning of one."""
    return {one.name for one in (ROOT / "i").glob("*")}


def ask_for(moru, words, name, card=FIRST, project=None):
    """둘러보기, CurseForge, the search, the green button of the first one, or of that on `card`. Which there were before, and how much was in the folder."""
    key(0x1B)
    for x, y in (368, 24), (269, 84), (280, 130):
        press(moru.window, x, y)
        time.sleep(5)
    # What stood there from the last time.
    user.keybd_event(0x11, 0, 0, 0)
    key(ord("A"))
    user.keybd_event(0x11, 0, 2, 0)
    types(words)
    time.sleep(9)
    if card:
        press(moru.window, *card)
        time.sleep(5)
    picture(f"{name}-found", moru.window)
    rows = [y for _, y in green(640, 420, 641, 598)]
    if not rows:
        raise SystemExit("nothing was found")
    had, before = folders(), megabytes()
    press(moru.window, 640, (rows[0] + rows[-1]) // 2)
    if project:
        is_it = wait_for(lambda: any(f'"{project}"' in text(file) for file in (ROOT / "i").glob("*/*.json")), 30)
        say(f"    {name}: {'the right modpack' if is_it else 'NOT THE MODPACK THAT WAS SOUGHT'}: {which()}")
        if not is_it:
            picture(f"{name}-wrong", moru.window)
            raise SystemExit("another modpack was taken")
    return had, before


def gives_up(moru, name):
    """The cross beside 「잠시 멈추기」, and 「받기 그만두기」 in the question it asks: left of the green one."""
    try:
        row = drawer_button()
    except SystemExit:
        # moru has gone to another page, which closes the drawer. 「받는 중 1개」 opens it.
        press(moru.window, 720, 24)
        time.sleep(1.5)
        row = drawer_button()
    picture(f"{name}-drawer", moru.window)
    press(moru.window, 594, row)
    time.sleep(1.2)
    picture(f"{name}-asks")
    stays = green(300, 240, 700, 420)
    if not stays:
        raise SystemExit("the question before the end did not come")
    rows = [y for _, y in stays]
    press(moru.window, min(x for x, _ in stays) - 50, (min(rows) + max(rows)) // 2)


def given_up(moru, name, had, before):
    """Gives up the one that comes, and says how long it takes until nothing of it is among the modpacks."""
    gives_up(moru, name)
    began = time.monotonic()
    is_gone = wait_for(lambda: folders() == had, 60)
    say(f"    {name}, 받기 그만두기: {time.monotonic() - began:.1f} s; {megabytes() - before} MB more in the folder than before")
    time.sleep(1)
    picture(f"{name}-no-more", moru.window)
    if not is_gone:
        bad(name, f"NOT GIVEN UP, still there: {folders() - had}")
        stacks(moru, name)


def get(moru, words, name, seconds, most, card=FIRST, project=None, is_looked=False):
    """How long until it is there, or None when nothing more than `most` MB came in `seconds`."""
    failed = lambda: [line for line in text(INSTALLED.parent / "moru2.log").splitlines() if "WARN  moru_engine::jobs]" in line]
    known = len(failed())
    had, before = ask_for(moru, words, name, card, project)
    began, moved, last, seen = time.monotonic(), None, 0, 0
    since = lambda: time.monotonic() - began
    while since() < 1200:
        time.sleep(2)
        now = megabytes() - before
        if now > most and not moved:
            moved = since()
            say(f"    {name}: it goes on, {now} MB after {moved:.0f} s")
            picture(f"{name}-goes-on", moru.window)
        if packs() - had:
            say(f"    {name}: THERE after {since():.0f} s, {now} MB; {moru.how()}")
            picture(f"{name}-there", moru.window)
            return since()
        if len(failed()) > known:
            picture(f"{name}-failed", moru.window)
            return bad(name, f"NOT GOT after {since():.0f} s, {now} MB: {failed()[-1].partition('] ')[2]}")
        if since() - last > 20:
            last = since()
            say(f"    {name}: {last:.0f} s, {now} MB, {moru.how()}")
            if seen < 9:
                seen += 1
                picture(f"{name}-after-{last:.0f}", moru.window)
        if not moved and 180 < since() < seconds and not is_looked:
            is_looked = True
            stacks(moru, f"{name}-180-s")
        if not moved and since() > seconds:
            bad(name, f"HANGS, {now} MB after {since():.0f} s")
            picture(f"{name}-hangs", moru.window)
            return None
    raise SystemExit(f"{name}: not there after 20 minutes")


def debugger():
    found = glob.glob(r"C:\Program Files*\Windows Kits\10\Debuggers\x64\cdb.exe")
    if not found:
        setup = pathlib.Path(os.environ["RUNNER_TEMP"]) / "winsdksetup.exe"
        subprocess.run(["curl.exe", "-fsSLo", setup, "https://go.microsoft.com/fwlink/?linkid=2272610"], check=True)
        subprocess.run([setup, "/features", "OptionId.WindowsDesktopDebuggers", "/quiet", "/norestart"], timeout=600)
        found = glob.glob(r"C:\Program Files*\Windows Kits\10\Debuggers\x64\cdb.exe")
    return found[0]


def stacks(moru, name):
    """What every thread is doing; threads that do the same are said once."""
    say(f"    {moru.how()}; over 10 s: {moru.process.cpu_percent(10.0):.0f} % of one processor, of {psutil.cpu_count()}")
    found = moru.process.net_connections()
    say("    connections:", ", ".join(sorted(f"{one.raddr.ip}:{one.raddr.port} {one.status}" for one in found if one.raddr)) or "none")
    asks = os.environ | {"_NT_SYMBOL_PATH": r"srv*C:\symbols*https://msdl.microsoft.com/download/symbols"}
    done = subprocess.run([debugger(), "-pv", "-p", str(moru.run.pid), "-c", "lm m moru2; ~*k 60; q"], capture_output=True, text=True, errors="replace", env=asks, timeout=600)
    (OUT / f"stacks-{name}.txt").write_text(done.stdout, encoding="utf-8")
    threads, frames, title = collections.defaultdict(list), None, ""
    for line in done.stdout.splitlines() + ["   999  Id: end"]:
        if re.match(r"^[.# ]*\d+ +Id: ", line):
            if frames:
                threads[tuple(frames)].append(title)
            title = (re.findall(r'"(.*)"', line) or [line.split()[0]])[0]
            frames = []
        elif frames is not None and (place := re.match(r"^[0-9a-f`]+ [0-9a-f`]+ +(\S.*)$", line)):
            frames.append(place[1])
    say(f"    {sum(map(len, threads.values()))} threads, {len(threads)} different ones:")
    for frames, who in sorted(threads.items(), key=lambda one: -len(one[1])):
        print(f"      == {len(who)} times: {', '.join(sorted(set(who)))[:160]}")
        for frame in frames[:45]:
            print(f"           {frame}")
    sys.stdout.flush()


def green_button(moru, seconds):
    """Waits for one at the right, below the head of a page. Its place, and how long it took."""
    began = time.monotonic()
    while time.monotonic() - began < seconds:
        points = green(560, 220, 890, 598)
        if len(points) > 300:
            xs, ys = [x for x, _ in points], [y for _, y in points]
            return ((min(xs) + max(xs)) // 2, max(ys) - 12), time.monotonic() - began
        time.sleep(0.5)
    return None, seconds


def for_the_app(folder, name):
    """One of moru's becomes a pack of the CurseForge app: its folder, and what the app writes down of it. Where it is then."""
    kept, base = (json.loads((folder / one).read_text(encoding="utf-8")) for one in ("instance.json", "base.json"))
    there = pathlib.Path(os.environ["USERPROFILE"]) / "curseforge/minecraft/Instances" / name
    there.parent.mkdir(parents=True, exist_ok=True)
    shutil.move(folder / "game", there)
    addons = []
    for place, piece in base["pieces"].items():
        item = piece.get("item") or {}
        if item.get("site") != "curseforge" or not place.startswith("mods/"):
            continue
        jar = place.rpartition("/")[2]
        file = {"id": int(item["version"]), "fileName": jar, "fileNameOnDisk": jar, "fileLength": piece["size"], "projectId": int(item["project"]),
                "releaseType": 1, "fileStatus": 4, "hashes": [{"type": 1, "value": piece["sha1"]}]}
        addons.append({"modSource": 0, "addonID": int(item["project"]), "gameID": 432, "categoryClassID": 6, "name": jar, "fileNameOnDisk": jar, "status": 4,
                       "isEnabled": True, "installedFile": file})
    source, loader = kept["source"], kept["loader"]
    pack = f"{source['versionName']}.zip"
    files = [{"projectID": one["addonID"], "fileID": one["installedFile"]["id"], "required": True} for one in addons]
    called = f"{loader['kind']}-{loader['version']}" + (f"-{kept['game']}" if loader["kind"] == "fabric" else "")
    record = {
        "baseModLoader": {"forgeVersion": loader["version"], "name": called, "type": 1, "minecraftVersion": kept["game"]},
        "manifest": {"manifestType": "minecraftModpack", "manifestVersion": 1, "name": source["name"], "version": source["versionName"], "files": files, "overrides": "overrides"},
        "installedModpack": {"modSource": 0, "addonID": int(source["project"]), "gameID": 432, "categoryClassID": 4471, "name": source["name"], "fileNameOnDisk": pack, "status": 4,
                             "isEnabled": True, "installedFile": {"id": int(source["version"]), "fileName": pack, "fileNameOnDisk": pack, "projectId": int(source["project"]),
                                                                  "releaseType": 1, "fileStatus": 4, "hashes": [{"type": 1, "value": base["archive"]}]}},
        "projectID": int(source["project"]), "fileID": int(source["version"]), "isVanilla": False, "gameTypeID": 432, "name": name, "isValid": True,
        "isEnabled": True, "gameVersion": kept["game"], "installDate": "2026-12-26T04:37:03.9515567Z", "installedAddons": addons}
    (there / "minecraftinstance.json").write_text(json.dumps(record, indent=1), encoding="utf-8")
    shutil.rmtree(folder)
    size = sum(file.stat().st_size for file in there.rglob("*") if file.is_file()) >> 20
    say(f"    the app has {name}, {source['versionName']}: {len(addons)} mods on its list, {size} MB")
    return size, there


def give_to_the_app():
    """The large one becomes a pack of the CurseForge app. Nothing of it stays in moru's folder."""
    [folder] = [file.parent for file in (ROOT / "i").glob("*/instance.json")]
    for_the_app(folder, "All the Mods 9 - ATM9")
    shutil.rmtree(ROOT / "store/files", ignore_errors=True)
    say(f"    moru has {megabytes()} MB")


def app_with_33():
    """The CurseForge app has 33 modpacks, as somebody who plays much: three large ones, ten in the middle, twenty small ones, each with its own files. moru has none."""
    own = [(folder, json.loads(text(folder / "instance.json"))["name"]) for folder in (ROOT / "i").iterdir() if (folder / "instance.json").exists()]
    made = sorted((for_the_app(*one) for one in own), reverse=True)
    for (size, first), count in zip(made, (3, 10, 20)):
        for number in range(2, count + 1):
            there = first.with_name(f"{first.name} {number}")
            shutil.copytree(first, there)
            record = json.loads(text(there / "minecraftinstance.json"))
            record["name"] = there.name
            (there / "minecraftinstance.json").write_text(json.dumps(record, indent=1), encoding="utf-8")
    shutil.rmtree(ROOT / "store/files", ignore_errors=True)
    every = list(first.parent.iterdir())
    size = sum(file.stat().st_size for file in first.parent.rglob("*") if file.is_file()) >> 20
    say(f"    the app has {len(every)} modpacks, {sum(1 for _ in first.parent.glob('*/mods/*.jar'))} mods, {size} MB; moru has {megabytes()} MB")


def starts():
    """What moru does from its start on, while nobody presses anything: the first minute, and how long until it is calm. Three times; the first time it has never seen these packs."""
    def defender_seconds():
        try:
            one = next(one for one in psutil.process_iter(["name"]) if one.info["name"] == "MsMpEng.exe")
            times = one.cpu_times()
            return times.user + times.system
        except (StopIteration, psutil.Error):
            return float("nan")

    for which in "first", "second", "third":
        since = defender_seconds()
        run = subprocess.Popen([INSTALLED], cwd=INSTALLED.parent)
        process, began = psutil.Process(run.pid), time.monotonic()

        def used():
            times, io, memory = process.cpu_times(), process.io_counters(), process.memory_info()
            return (f"{times.user + times.system:.1f} s of a processor, {io.read_count:,} reads, {io.read_bytes / 2**20:,.0f} MB read, {memory.rss >> 20} MB in memory (at most {memory.peak_wset >> 20}), "
                    f"{memory.private >> 20} MB its own (at most {memory.peak_pagefile >> 20}), {process.num_threads()} threads; Defender {defender_seconds() - since:.1f} s")

        pane = window(run.pid)
        say(f"    the {which} start: its window after {time.monotonic() - began:.1f} s")
        time.sleep(1)
        front(pane, (0, 0, 916, 639))
        for at in 5, 10, 20, 30, 60:
            time.sleep(max(0, began + at - time.monotonic()))
            say(f"    the {which} start, {at} s: {used()}")
        picture(f"start-{which}", pane)
        calm = 0
        while calm < 3 and time.monotonic() - began < 420:
            calm = calm + 1 if process.cpu_percent(5) < 4 else 0
        say(f"    the {which} start, {'calm' if calm == 3 else 'STILL AT IT'} after {time.monotonic() - began - 15 * (calm == 3):.0f} s: {used()}")
        # As somebody closes it.
        user.PostMessageW(pane, 0x0010, 0, 0)
        try:
            run.wait(20)
        except subprocess.TimeoutExpired:
            bad(f"the {which} start", "it didn't close")
            run.kill()
            run.wait()
        shown.clear()
        time.sleep(5)


def older(moru, name, is_linked):
    """An older version of the modpack whose page is open, chosen from the list of them. The place of the green button."""
    # Beside a longer number of mods.
    press(moru.window, 288 if is_linked else 274, 161)
    time.sleep(12)
    picture(f"{name}-versions", moru.window)
    press(moru.window, 200, 345)
    time.sleep(4)
    picture(f"{name}-older", moru.window)
    place, _ = green_button(moru, 20)
    if not place:
        bad(name, "no older version could be chosen")
    return place


def looks(moru, name, place, seconds):
    """바꾸기 전에 살펴보기 from that button on, to the end. The place of the green button there."""
    before, began = megabytes(), time.monotonic()
    press(moru.window, *place)
    if seconds > 200:
        series(moru, f"{name}-looks-from-the-start", 6)
    else:
        time.sleep(1.5)
    place = None
    for turn in range(seconds // 4):
        picture(f"{name}-looks-{turn}", moru.window) if turn < 5 else None
        place, _ = green_button(moru, 4)
        if place:
            break
    say(f"    {name}, 바꾸기 전에 살펴보기: {time.monotonic() - began:.0f} s, {megabytes() - before} MB came; {moru.how()}")
    picture(f"{name}-looked", moru.window)
    if not place:
        bad(name, f"바꾸기 전에 살펴보기: NOT in {seconds} s")
        stacks(moru, f"{name}-looks")
    return place


def another_version(moru, name, is_linked=False):
    """바꾸기 전에 살펴보기 for an older version of the small one, or of the only one there is, and the green button there. For the only one both are given up on the way first."""
    key(0x1B)
    if is_linked:
        time.sleep(20)
        picture(f"{name}-home", moru.window)
        press(moru.window, 55, 220)
    else:
        subprocess.run([INSTALLED, "--open", "moru://pack/curseforge/396246"], timeout=60)
    time.sleep(6)
    picture(f"{name}-page", moru.window)
    place = older(moru, name, is_linked)
    if not place:
        return
    if is_linked:
        before = megabytes()
        press(moru.window, *place)
        time.sleep(3)
        picture(f"{name}-looks-on", moru.window)
        # 「그만두기」 is at the right, in the row with the name.
        press(moru.window, 835, 145)
        place, took = green_button(moru, 20)
        picture(f"{name}-looks-no-more", moru.window)
        if not place:
            bad(name, "그만두기 while it looks: NOTHING in 20 s")
            return stacks(moru, f"{name}-looks-no-more")
        say(f"    {name}, 그만두기 while it looks: the versions are there again after {took:.1f} s, {megabytes() - before} MB came")
    place = looks(moru, name, place, 600 if is_linked else 120)
    if not place:
        return
    versions = lambda: sorted(str((json.loads(text(file) or "{}").get("source") or {}).get("version")) for file in (ROOT / "i").glob("*/instance.json"))
    had, all_of, before = versions(), folders(), megabytes()
    if is_linked:
        press(moru.window, *place)
        for turn in range(3):
            picture(f"{name}-beside-{turn}", moru.window)
            time.sleep(0.4)
        say(f"    {name}, 모드팩 따로 만들기, after 3 s: {folders() - all_of}, {megabytes() - before} MB")
        given_up(moru, f"{name}-beside", all_of, before)
        time.sleep(6)
        picture(f"{name}-beside-no-more-after-7-s", moru.window)
        # Once more from the start: its own page is gone with it.
        press(moru.window, 285, 24)
        time.sleep(4)
        press(moru.window, 55, 220)
        time.sleep(6)
        place = older(moru, f"{name}-again", True)
        place = place and looks(moru, f"{name}-again", place, 600)
        if not place:
            return
        before = megabytes()
    press(moru.window, *place)
    began = time.monotonic()
    is_there = lambda: versions() != had and len(packs()) == len(versions())
    is_through = None
    for turn in range(90 if is_linked else 30):
        if turn < 6:
            time.sleep(2)
            picture(f"{name}-made-{turn}", moru.window)
        is_through = wait_for(is_there, 8, 1)
        if is_through:
            break
    say(f"    {name}, the other version: {time.monotonic() - began:.0f} s, {megabytes() - before} MB came; {moru.how()}")
    if not is_through:
        bad(name, "the other version: NOT THERE")
        stacks(moru, f"{name}-changes")
    time.sleep(3)
    picture(f"{name}-made", moru.window)


class Mode(ctypes.Structure):
    _fields_ = [("name", wintypes.WCHAR * 32), ("a", wintypes.WORD * 2), ("size", wintypes.WORD), ("extra", wintypes.WORD), ("fields", wintypes.DWORD), ("b", ctypes.c_byte * 16),
                ("c", ctypes.c_short * 5), ("form", wintypes.WCHAR * 32), ("log", wintypes.WORD), ("bits", wintypes.DWORD), ("width", wintypes.DWORD), ("height", wintypes.DWORD),
                ("d", wintypes.DWORD * 10)]


def copies():
    """Until there are 33 modpacks. Two of three come from CurseForge, and moru has counted nothing in them."""
    own = [folder for folder in (ROOT / "i").iterdir() if (folder / "instance.json").exists()]
    counted = shutil.ignore_patterns("speech-*", "look", "log.txt", "runs.jsonl", "lock", "running.json")
    for number in range(33 - len(own)):
        # The larger one is there seven times.
        of = own[0] if len(own) == 1 else sorted(own, key=lambda one: "rlcraft" not in one.name)[0 if number % 5 == 0 else 1]
        there = ROOT / "i" / f"copy-{number:02}"
        shutil.copytree(of, there, ignore=counted)
        kept = json.loads((there / "instance.json").read_text(encoding="utf-8"))
        kept.update(id=there.name, name=f"{kept['name']} {number + 2}")
        if number % 5 in (1, 3):
            kept["source"] = None
        (there / "instance.json").write_text(json.dumps(kept, ensure_ascii=False), encoding="utf-8")
    for folder in own:
        for name in counted(str(folder), [one.name for one in folder.iterdir()]):
            one = folder / name
            shutil.rmtree(one) if one.is_dir() else one.unlink()
    say(f"    {len(packs())} modpacks, {megabytes()} MB")


def browse(moru, is_fast):
    """A minute through what CurseForge has, in a window as large as the screen can be, and three modpacks looked at. When it `is_fast`: only down."""
    modes, mode = [], Mode(size=ctypes.sizeof(Mode))
    while user.EnumDisplaySettingsW(None, len(modes), byref(mode)):
        modes.append((mode.width * mode.height, mode.width, mode.height))
    _, wide, high = max((one for one in modes if one[1] <= 1920), default=(0, 1024, 768))
    mode.width, mode.height, mode.fields = wide, high, 0x180000
    say(f"    the screen: {wide}x{high}, {user.ChangeDisplaySettingsW(byref(mode), 0)}")
    # The drawer would take the wheel.
    key(0x1B)
    press(moru.window, 368, 24)
    time.sleep(5)
    press(moru.window, 269, 84)
    time.sleep(6)
    wide, high = user.GetSystemMetrics(0), user.GetSystemMetrics(1)
    front(moru.window, (0, 0, wide, high - 48))
    time.sleep(3)
    picture("browse-large", moru.window)
    user.SetCursorPos(wide // 3, high // 2)
    began = last = time.monotonic()
    turn = 0
    while time.monotonic() - began < (90 if is_fast else 60):
        turn += 1
        user.mouse_event(0x0800, 0, 0, ctypes.c_uint32(-2400 if is_fast else -240 if turn % 60 < 50 else 480).value, 0)
        time.sleep(0.05 if is_fast else 0.25)
        if time.monotonic() - last > 8:
            last = time.monotonic()
            say(f"    scrolling, {last - began:.0f} s: {moru.how()}")
    picture("browse-scrolled", moru.window)
    if is_fast:
        front(moru.window, (0, 0, 916, 639))
        return
    front(moru.window, (0, 0, 916, 639))
    time.sleep(2)
    for number, (x, y) in enumerate(((110, 260), (320, 260), (110, 430))):
        press(moru.window, x, y)
        time.sleep(6)
        picture(f"browse-pack-{number}", moru.window)
    say(f"    looked around: {moru.how()}")


def animates():
    """Windows' 「애니메이션 효과」, which nearly everybody has on. moru asks for it when it starts."""
    before, now, lines = wintypes.BOOL(), wintypes.BOOL(), wintypes.UINT()
    user.SystemParametersInfoW(0x1042, 0, byref(before), 0)
    user.SystemParametersInfoW(0x1043, 0, ctypes.c_void_p(1), 3)
    user.SystemParametersInfoW(0x1042, 0, byref(now), 0)
    user.SystemParametersInfoW(0x0068, 0, byref(lines), 0)
    say(f"    animations of Windows: {'on' if before.value else 'off'} before, {'on' if now.value else 'OFF'} now; a click of the wheel is {lines.value} lines")


def points_at(moru, x, y):
    front(moru.window)
    point = wintypes.POINT(x, y)
    user.ClientToScreen(moru.window, byref(point))
    user.SetCursorPos(point.x, point.y)
    time.sleep(0.8)


def clicks(count, pace, by=-120, start=0.2):
    turn = lambda: user.mouse_event(0x0800, 0, 0, ctypes.c_uint32(by).value, 0)
    return [(start + one / pace, turn) for one in range(count)]


def glides(name, eye, look, seconds, acts):
    """Films the list while the wheel is turned, and says how it went."""
    seen, looks, done = eye.film(look, seconds, acts)
    steps = eye.went(seen)
    total = sum(far for _, far in steps)
    (OUT / f"wheel-{name}.txt").write_text("clicks " + " ".join(f"{one * 1000:.0f}" for one in done) + "\n" + "\n".join(f"{when * 1000:.0f} {far}" for when, far in steps), encoding="utf-8")
    if not steps:
        return bad(name, "NOTHING moved")
    back = [far for _, far in steps if far * total < 0]
    one = [f"{(when - done[0]) * 1000:.0f} ms {far}" for when, far in steps if when - done[0] < 0.2]
    say(f"    {name}: {len(acts)} clicks, {total} points in {len(steps)} steps, the longest {max((far for _, far in steps), key=abs)}; the first after {(steps[0][0] - done[0]) * 1000:.0f} ms, "
        f"at rest {(steps[-1][0] - done[-1]) * 1000:.0f} ms after the last click; {len(back)} steps back; looked every {seconds * 1000 / looks:.0f} ms. In the first 0.2 s: {', '.join(one)}")
    if back:
        bad(name, f"it went back: {back}")


def clears(moru, x, y):
    """Nothing is searched any more in the field there."""
    press(moru.window, x, y)
    user.keybd_event(0x11, 0, 0, 0)
    key(ord("A"))
    user.keybd_event(0x11, 0, 2, 0)
    key(0x08)


def wheel(moru):
    import eye

    key(0x1B)
    # The way there, its search, the part of the list that is looked at, where the pointer is (what lies under it looks different), how many clicks the list is long enough for, and how
    # long it takes to find something.
    for name, way, (x, y), (left, top, width, height), middle, count, settles in (
        ("home", [(285, 24), (606, 131)], (110, 131), (24, 190, 240, 390), (700, 400), 6, 2.5),
        ("browse", [(368, 24), (269, 84)], (280, 130), (20, 200, 200, 380), (360, 400), 12, 8),
        ("mods", [(285, 24), (55, 220), (125, 161)], (150, 259), (60, 350, 240, 240), (700, 470), 12, 2.5),
    ):
        for place in way:
            press(moru.window, *place)
            time.sleep(4)
        clears(moru, x, y)
        time.sleep(settles)
        picture(f"wheel-{name}", moru.window)
        look = eye.Eye(left + 8, top + 31, width, height)
        points_at(moru, *middle)
        for pace in 5, 15:
            glides(f"{name}, {pace} a second", eye, look, count / pace + 1, clicks(count, pace))
            if pace == 5:
                picture(f"wheel-{name}-down", moru.window)
            glides(f"{name}, back up, {pace} a second", eye, look, count / pace + 1, clicks(count, pace, 120))
            eye.film(look, 2, clicks(20, 20, 120))
        found = []
        for is_gliding in False, True:
            # At the top, with nothing in the field.
            clears(moru, x, y)
            time.sleep(settles)
            press(moru.window, x, y)
            points_at(moru, *middle)
            last = 0.2 + 4 / 15
            letter = last + (0.04 if is_gliding else 1)
            seen, _, done = eye.film(look, letter + 1, clicks(5, 15) + [(letter, lambda: types("a"))])
            steps = [(round((when - done[-1]) * 1000), far) for when, far in eye.went(seen)]
            say(f"    {name}, a letter {(letter - last) * 1000:.0f} ms after the last of 5 clicks: before it {sum(far for when, far in steps if when < 0)} points, after it {[one for one in steps if one[0] >= 0]}")
            time.sleep(settles)
            found.append(look.look())
            picture(f"wheel-{name}-letter-{'gliding' if is_gliding else 'at-rest'}", moru.window)
            points_at(moru, *middle)
            eye.film(look, 2, clicks(30, 20, 120))
        far, wrong, other = eye.shift(*(eye.grey(one) for one in found))
        say(f"    {name}, the list after a letter typed while it glides, and after one typed at rest: {'the same' if other < 1 else f'{far} points apart' if wrong < other * 0.6 else 'another one'}")
        clears(moru, x, y)


def sheet(seen, times, name):
    """What was seen at these times, in milliseconds, on one picture."""
    from PIL import Image, ImageDraw

    global number
    rows = -(-len(times) // 6)
    whole = Image.new("RGB", (6 * 454, rows * 324), (90, 90, 90))
    draw = ImageDraw.Draw(whole)
    for place, ms in enumerate(times):
        column, row = place % 6, place // 6
        shown = [one for when, one in seen if when <= ms][-1]
        whole.paste(Image.fromarray(shown).resize((450, 300)), (column * 454 + 2, row * 324 + 20))
        draw.text((column * 454 + 6, row * 324 + 3), f"{ms} ms", fill=(255, 255, 255))
    number += 1
    whole.save(OUT / f"{number:02}-{name.replace(' ', '-')}.jpg", quality=88)


def series(moru, name, seconds):
    """Every half second of the window from now on, on one picture."""
    import eye

    front(moru.window)
    seen, _, _ = eye.film(eye.Eye(8, 31, 900, 600), seconds)
    sheet([(when * 1000, one) for when, one in seen], range(0, int(seconds * 1000), 500), name)


def presses(moru, eye, look, name, x, y):
    """What the window shows from a press there on: every 50 ms on one sheet, and in words when what changed, and what was there already and has moved."""
    points_at(moru, x, y)

    def pressed():
        user.mouse_event(2, 0, 0, 0, 0)
        user.mouse_event(4, 0, 0, 0, 0)

    seen, looks, [at] = eye.film(look, 1.2, [(0.1, pressed)])
    seen = [((when - at) * 1000, one) for when, one in seen]
    sheet(seen, [0, *range(50, 1001, 50), 1090], f"still-{name}")
    said, moved = [], []
    for (_, before), (when, after) in zip(seen, seen[1:]):
        box, share = eye.changed(before, after)
        if when > 0 and box and share > 0.0005:
            said.append(f"{when:.0f} ms {share:.1%} {box}")
            if len(said) > 1:
                moved += [f"{when:.0f} ms: {what}" for what in eye.pushed(before, after)]
    say(f"    {name}: {len(said)} pictures: {'; '.join(said) or 'NOTHING changed'}{' | MOVED ' + ', '.join(moved) if moved else ''} | looked every {1200 / looks:.0f} ms")
    if not said:
        bad(name, "nothing changed after the press")


def lived_in():
    """The large one has been played: two worlds, two servers, three screenshots."""
    import struct

    from PIL import Image

    [game] = [file.parent / "game" for file in (ROOT / "i").glob("*/instance.json") if f'"{ATM9}"' in text(file)]
    word = lambda one: struct.pack(">H", len(one.encode())) + one.encode()
    tag = lambda kind, name: bytes([kind]) + word(name)
    now = int(time.time() * 1000)
    for number, name in enumerate(("새로운 세계", "친구들이랑")):
        world = game / "saves" / f"World {number + 1}"
        (world / "region").mkdir(parents=True)
        data = tag(8, "LevelName") + word(name) + tag(4, "LastPlayed") + struct.pack(">q", now - (number * 30 + 1) * 3_600_000) + tag(3, "GameType") + struct.pack(">i", number)
        (world / "level.dat").write_bytes(tag(10, "") + tag(10, "Data") + data + b"\0\0")
        (world / "region/r.0.0.mca").write_bytes(os.urandom(3 << 20))
    # Names that nobody has.
    rows = b"".join(tag(8, "name") + word(name) + tag(8, "ip") + word(ip) + b"\0" for name, ip in (("우리 서버", "mc.example.net"), ("모드 서버", "play.example.net")))
    (game / "servers.dat").write_bytes(tag(10, "") + tag(9, "servers") + b"\x0a" + struct.pack(">i", 2) + rows + b"\0")
    (game / "screenshots").mkdir(exist_ok=True)
    for number in range(3):
        shot = Image.linear_gradient("L").resize((1280, 720)).convert("RGB").point([value * (number + 2) // 5 for value in range(256)] * 3)
        shot.save(game / "screenshots" / f"2026-12-30_21.1{number}.05.png")


def still(moru):
    import eye

    look = eye.Eye(8, 31, 900, 600)
    key(0x1B)
    for x, y in (285, 24), (606, 131):
        press(moru.window, x, y)
        time.sleep(3)
    for when in "", " again":
        for name, x, y in (("pack", 55, 220), ("mods", 125, 161), ("translation", 246, 161), ("settings", 326, 161), ("worlds", 48, 161), ("versions", 285, 161),
                           ("an older version", 200, 345), ("back to the pack", 31, 79), ("back home", 30, 93)):
            presses(moru, eye, look, name + when, x, y)
            time.sleep(2.5)
        # Somebody goes elsewhere before that pack is opened again.
        presses(moru, eye, look, "browse" + when, 368, 24)
        time.sleep(4)
        presses(moru, eye, look, "home" + when, 285, 24)
        time.sleep(3)


def main():
    moru = Moru()
    if CASE == "linked":
        get(moru, "all the mods 9", "atm9", 600, 90, SECOND, ATM9)
        moru.close()
        give_to_the_app()
        if IS_DEFENDED:
            defend()
        moru = Moru()
        return another_version(moru, "linked", True)
    if CASE.startswith("forge"):
        import forge

        slow = forge.Slow(OUT.parent / "forge", 40, is_odd=CASE == "forge-odd")
        say(f"    Forge's server is this one now: {slow.stands_in()}")
        if CASE == "forge-odd":
            had, before = ask_for(moru, "all the mods 9", "given-up", SECOND, ATM9)
            wait_for(lambda: megabytes() - before > 45, 90)
            time.sleep(12)
            picture("given-up-waits", moru.window)
            given_up(moru, "given-up", had, before)
        get(moru, "all the mods 9", "atm9", 900 if CASE == "forge-odd" else 300, 90, SECOND, ATM9, is_looked=True)
        return say(f"    Forge's server: {slow.heard()}")
    get(moru, "fabulously optimized", "small", 120, 60)
    if CASE.startswith("slow-pictures"):
        moru.close()
        with open(r"C:\Windows\System32\drivers\etc\hosts", "a") as hosts:
            hosts.write("\n192.0.2.1 media.forgecdn.net\n")
        subprocess.run(["ipconfig", "/flushdns"], capture_output=True)
        moru = Moru()
    if CASE == "start":
        get(moru, "rlcraft", "large", 180, 90)
        get(moru, "all the mods 9", "atm9", 600, 90, SECOND, ATM9)
        moru.close()
        app_with_33()
        if IS_DEFENDED:
            defend()
        return starts()
    if CASE in ("many", "wheel", "still"):
        get(moru, "rlcraft", "large", 180, 90)
        moru.close()
        copies()
        if IS_DEFENDED:
            defend()
        moru = Moru()
    elif IS_DEFENDED:
        defend()
    if CASE.endswith(("browsed", "scrolled")):
        browse(moru, CASE.endswith("scrolled"))
    came = get(moru, "all the mods 9", "atm9", 600, 90, SECOND, ATM9)
    if came is None:
        stacks(moru, "1")
        time.sleep(20)
        stacks(moru, "2")
    if CASE in ("wheel", "still"):
        moru.close()
        lived_in()
        moru = Moru()
        time.sleep(30)
        return {"wheel": wheel, "still": still}[CASE](moru)
    another_version(moru, "older")
    if came is None:
        say("    moru is closed and opened again")
        moru.close()
        moru = Moru()
        picture("again", moru.window)
        get(moru, "all the mods 9", "atm9-again", 600, 90, SECOND, ATM9)


OUT.mkdir(parents=True, exist_ok=True)
subprocess.run([SETUP, "/S"], check=True, timeout=180)
ROOT.mkdir(parents=True, exist_ok=True)
(ROOT / "settings.json").write_text('{"language":"ko","side":"play","keepsWindow":true}')
animates()
try:
    main()
except (Exception, SystemExit) as error:
    picture("broke-off")
    bad("BROKE OFF", f"{type(error).__name__}: {error}")
log = text(INSTALLED.parent / "moru2.log")
print(log[-6000:])
(OUT / "moru2.log").write_text(log, encoding="utf-8")
if "panicked at" in log:
    bad("moru", "it panicked")
say(f"{sys.argv[3]}: {'; '.join(wrong) or 'GOOD'}")
sys.exit(bool(wrong))
