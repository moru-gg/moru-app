"""back.py <installer> <installer of moru 2.2.0> <a job as 2.2.0 has written it> <pictures>: somebody has moru 2.2.0 with a translation in it, puts the new one over it by hand, goes back
to 2.2.0 by hand, and to the new one once more. Each time everything he had is there, and Windows lists one moru."""
import ctypes, hashlib, json, os, pathlib, shutil, subprocess, sys, time, winreg
from ctypes import byref, wintypes

NEW, OLD, JOB, OUT = (pathlib.Path(word).resolve() for word in sys.argv[1:5])
LOCAL = pathlib.Path(os.environ["LOCALAPPDATA"])
DATA, FOLDER = LOCAL / "gg.moru.workbench", LOCAL / "moru 2"
PROGRAM = FOLDER / "moru2.exe"
DESKTOP = pathlib.Path(os.environ["USERPROFILE"]) / "Desktop"
MENU = pathlib.Path(os.environ["APPDATA"]) / "Microsoft/Windows/Start Menu/Programs"

user = ctypes.WinDLL("user32")
kernel = ctypes.WinDLL("kernel32")
kernel.OpenProcess.restype = wintypes.HANDLE
user.GetDlgItem.restype = wintypes.HWND
user.GetDlgItem.argtypes = [wintypes.HWND, ctypes.c_int]
user.PostMessageW.argtypes = [wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM]
user.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND] + [ctypes.c_int] * 4 + [wintypes.UINT]
EACH = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
number, wrong = 0, []


def say(*words):
    print(time.strftime("%H:%M:%S"), *words, flush=True)


def check(what, is_so, but=""):
    say(f"    {'ok ' if is_so else 'NOT'} {what}" + ("" if is_so else f": {but}"))
    if not is_so:
        wrong.append(what)


def picture(name):
    from PIL import ImageGrab

    global number
    number += 1
    ImageGrab.grab().save(OUT / f"{number:02}-{name}.png")


def of(window):
    """The name of the program that a window belongs to."""
    pid = wintypes.DWORD()
    user.GetWindowThreadProcessId(window, byref(pid))
    process = kernel.OpenProcess(0x1000, False, pid.value)
    if not process:
        return ""
    name, size = ctypes.create_unicode_buffer(500), wintypes.DWORD(500)
    kernel.QueryFullProcessImageNameW(process, 0, name, byref(size))
    kernel.CloseHandle(process)
    return pathlib.PureWindowsPath(name.value).name


def windows(kind):
    """The windows on the screen that belong to a program whose name says so."""
    found = []

    def each(window, _):
        window = wintypes.HWND(window)
        if user.IsWindowVisible(window) and kind(of(window).lower()):
            found.append(window)
        return True

    user.EnumWindows(EACH(each), 0)
    return found


def words(window):
    text = ctypes.create_unicode_buffer(300)
    user.GetWindowTextW(window, text, 300)
    return text.value


def by_hand(setup, name):
    """Opens an installer as one does with the mouse, and presses in each of its windows what is meant to be pressed: Next, Uninstall, Close, Finish."""
    run = subprocess.Popen([setup])
    is_one = lambda program: program == setup.name.lower() or program.startswith(("un_", "au_", "uninst"))
    began, pressed, idle = time.monotonic(), [], 0
    while time.monotonic() - began < 300 and idle < 5:
        time.sleep(2)
        idle = idle + 1 if run.poll() is not None and not windows(is_one) else 0
        for window in windows(is_one):
            button = user.GetDlgItem(window, 1)
            if not button or not user.IsWindowVisible(wintypes.HWND(button)) or not user.IsWindowEnabled(wintypes.HWND(button)):
                continue
            user.SetWindowPos(window, wintypes.HWND(-1), 0, 0, 0, 0, 0x13)
            time.sleep(0.7)
            pressed.append(f"{of(window)}: {words(wintypes.HWND(button))}")
            picture(f"{name}-{len(pressed)}")
            user.PostMessageW(window, 0x0111, 1, button)
            time.sleep(1.5)
    say(f"    {setup.name}: ended with {run.poll()} after {time.monotonic() - began - 10:.0f} s, pressed: {'; '.join(pressed) or 'nothing'}")
    check(f"{name}: the installer ends", run.poll() == 0, run.poll())


def wait_for(done, seconds):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        if found := done():
            return found
        time.sleep(0.5)
    return None


def moru():
    return [window for window in windows(lambda name: name == "moru2.exe") if words(window)]


def runs(name):
    """moru has opened by itself, or is opened now. Its window, after a while."""
    if not wait_for(moru, 20):
        say(f"    {name}: it hasn't opened by itself")
        subprocess.Popen([PROGRAM], cwd=FOLDER)
    found = wait_for(moru, 60)
    check(f"{name}: moru runs", bool(found))
    time.sleep(15)
    for window in moru():
        user.SetWindowPos(window, wintypes.HWND(-1), 0, 0, 0, 0, 0x13)
    time.sleep(1)
    picture(f"{name}-runs")


def close():
    for window in moru():
        user.PostMessageW(window, 0x0010, 0, 0)
    if not wait_for(lambda: not moru(), 15):
        subprocess.run(["taskkill", "/F", "/IM", "moru2.exe"], capture_output=True)
    time.sleep(3)


def listed():
    """What Windows lists of moru: name and version."""
    found, place = [], r"Software\Microsoft\Windows\CurrentVersion\Uninstall"
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, place) as all_of:
        for at in range(winreg.QueryInfoKey(all_of)[0]):
            with winreg.OpenKey(all_of, winreg.EnumKey(all_of, at)) as one:
                kept = dict(winreg.EnumValue(one, number)[:2] for number in range(winreg.QueryInfoKey(one)[1]))
                if "moru" in str(kept.get("DisplayName", "")):
                    found.append(f"{kept['DisplayName']} {kept.get('DisplayVersion')}")
    return found


def opens_links():
    try:
        return winreg.QueryValue(winreg.HKEY_CURRENT_USER, r"Software\Classes\moru\shell\open\command")
    except OSError:
        return ""


def files():
    """Everything he has made, and what is in it. Not the browser of 2.2.0, its log, and the settings, which are looked at one by one."""
    kept = (file for file in DATA.rglob("*") if file.is_file())
    kept = ((file.relative_to(DATA).as_posix(), file) for file in kept)
    return {name: hashlib.sha256(file.read_bytes()).hexdigest() for name, file in kept if not name.startswith(("EBWebView/", "logs/", "workbench.json", "memory.sqlite3"))}


def settings():
    """What 2.2.0 reads in them."""
    kept = json.loads((DATA / "workbench.json").read_text("utf-8"))
    mine = ("theme", "target", "notify", "ai", "claude_path", "pictures_model", "preset", "review", "auto_apply", "translation.skip_mods", "translation.auto_resume")
    return {"settings": kept["settings"], "later": {name: kept.get("later", {}).get(name) for name in mine}, "installation": kept["installation_id"]}


def is_all_there(name, before):
    now, was = files(), before[0]
    lost = [file for file in was if now.get(file) != was[file]]
    check(f"{name}: each of his {len(was)} files is as it was", not lost, lost[:5])
    ours, his = settings(), before[1]
    other = [f"{part}.{key}: {his[part].get(key)!r} is {ours[part].get(key)!r}" for part in ("settings", "later") for key in his[part] if ours[part].get(key) != his[part][key]]
    check(f"{name}: his settings are as they were", not other and ours["installation"] == his["installation"], other[:5])


def is_installed(name, program, called, version, shortcut):
    check(f"{name}: Windows lists {called} {version}, and nothing else of moru", listed() == [f"{called} {version}"], listed())
    for place in DESKTOP, MENU:
        there = sorted(file.name for file in place.glob("moru*.lnk"))
        check(f"{name}: {place.name} has {shortcut}", there == [shortcut], there)
    if program:
        check(f"{name}: the program is the one of before", hashlib.sha256(PROGRAM.read_bytes()).hexdigest() == program)


OUT.mkdir(parents=True, exist_ok=True)
try:
    say("======== 2.2.0, with a translation")
    subprocess.run([OLD, "/S"], check=True, timeout=180)
    runs("2.2.0")
    close()
    job = DATA / "jobs" / json.loads((JOB / "job.json").read_text("utf-8"))["id"]
    # The modpack it is of, where the file says.
    pack = pathlib.Path(os.environ["USERPROFILE"]) / "packs/pack"
    shutil.copytree(JOB.parent / "pack", pack)
    shutil.copytree(JOB, job)
    for file in job.iterdir():
        file.write_bytes(file.read_bytes().replace(b"PACK", str(pack).replace("\\", "\\\\").encode()))
    kept = json.loads((DATA / "workbench.json").read_text("utf-8"))
    kept["settings"].update(ui_locale="ko", auto_upload=False)
    (DATA / "workbench.json").write_text(json.dumps(kept, ensure_ascii=False), "utf-8")
    runs("2.2.0-with-a-job")
    close()
    old, before = hashlib.sha256(PROGRAM.read_bytes()).hexdigest(), (files(), settings())
    say(f"    {listed()}, {len(before[0])} files")

    say("======== the new one over it")
    by_hand(NEW, "over")
    runs("over")
    close()
    is_installed("over", None, "moru", "3.0.0-beta.1", "moru.lnk")
    check("over: it is another program", hashlib.sha256(PROGRAM.read_bytes()).hexdigest() != old)
    check("over: links open it", "moru2.exe" in opens_links(), opens_links())
    is_all_there("over", before)
    log = (FOLDER / "moru2.log").read_text("utf-8", "replace")
    (OUT / "moru2.log").write_text(log, "utf-8")
    check("over: nothing has panicked", "panicked at" not in log)

    say("======== back to 2.2.0")
    by_hand(OLD, "back")
    runs("back")
    close()
    is_installed("back", old, "moru 2", "2.2.0", "moru 2.lnk")
    check("back: links open nothing any more", not opens_links(), opens_links())
    is_all_there("back", before)
    log = (DATA / "logs/moru.log").read_text("utf-8", "replace")
    check("back: 2.2.0 has started", "moru 2.2.0 on windows started" in log[-6000:], log[-300:])

    say("======== and to the new one once more")
    by_hand(NEW, "again")
    runs("again")
    close()
    is_installed("again", None, "moru", "3.0.0-beta.1", "moru.lnk")
    is_all_there("again", before)
except (Exception, SystemExit) as error:
    picture("broke-off")
    say(f"BROKE OFF, {type(error).__name__}: {error}")
    wrong.append("broke off")
say(f"back: {'; '.join(wrong) or 'GOOD'}")
sys.exit(bool(wrong))
