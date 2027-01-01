"""hands.py: moru's window of 900x600 as somebody uses it with mouse and keyboard, on Windows itself and under Wine: the places are the same on both."""
import ctypes, io, os, subprocess, sys, time

from PIL import Image

WIDE, HIGH = 900, 600
IS_WINDOWS = sys.platform == "win32"
if IS_WINDOWS:
    from ctypes import wintypes

    user = ctypes.WinDLL("user32")
    user.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND] + [ctypes.c_int] * 4 + [wintypes.UINT]
    EACH = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)


def tell(*words):
    return subprocess.run(["timeout", "10", "xdotool", *map(str, words)], capture_output=True, text=True).stdout.split()


class Hands:
    def __init__(self, program, env, log):
        """Starts moru and makes its window as large as the smallest it is used in."""
        self.log = open(log, "ab")
        self.run = subprocess.Popen([program] if IS_WINDOWS else ["wine", program], cwd=os.path.dirname(program), env={**os.environ, **env}, stdout=self.log, stderr=self.log)
        until = time.monotonic() + 90
        while not (found := self._windows()):
            if time.monotonic() > until:
                raise SystemExit("moru has no window")
            time.sleep(0.25)
        self.window = found[0]
        time.sleep(4)
        if IS_WINDOWS:
            user.SetWindowPos(self.window, wintypes.HWND(-1), 0, 0, WIDE + 16, HIGH + 39, 0x10)
            user.SetForegroundWindow(self.window)
        else:
            tell("windowactivate", "--sync", self.window)
            tell("windowsize", "--sync", self.window, WIDE, HIGH)
            tell("windowmove", self.window, 0, 0)
        time.sleep(2)

    def _windows(self):
        if not IS_WINDOWS:
            return tell("search", "--onlyvisible", "--name", "^moru$")[-1:]
        found = []

        def each(window, _):
            of = wintypes.DWORD()
            user.GetWindowThreadProcessId(wintypes.HWND(window), ctypes.byref(of))
            if of.value == self.run.pid and user.IsWindowVisible(wintypes.HWND(window)) and user.GetWindowTextLengthW(wintypes.HWND(window)):
                found.append(wintypes.HWND(window))
            return True

        user.EnumWindows(EACH(each), 0)
        return found

    def front(self):
        """Over everything else, and back below it."""
        if IS_WINDOWS:
            user.SetWindowPos(self.window, wintypes.HWND(-1), 0, 0, 0, 0, 0x3)
            user.SetForegroundWindow(self.window)
        else:
            tell("windowactivate", "--sync", self.window)
        time.sleep(0.5)

    def back(self):
        if IS_WINDOWS:
            for place in (-2, 1):
                user.SetWindowPos(self.window, wintypes.HWND(place), 0, 0, 0, 0, 0x13)
            time.sleep(0.3)

    def at(self, x, y):
        if IS_WINDOWS:
            point = wintypes.POINT(int(x), int(y))
            user.ClientToScreen(self.window, ctypes.byref(point))
            user.SetCursorPos(point.x, point.y)
        else:
            tell("mousemove", "--window", self.window, int(x), int(y))
        time.sleep(0.25)

    def press(self, x, y, then=1.5):
        """A click, and the mouse goes where it is over nothing."""
        self.at(x, y)
        if IS_WINDOWS:
            user.mouse_event(2, 0, 0, 0, 0)
            time.sleep(0.08)
            user.mouse_event(4, 0, 0, 0, 0)
        else:
            tell("click", 1)
        time.sleep(0.15)
        self.at(12, HIGH - 8)
        time.sleep(then)

    def types(self, words):
        if IS_WINDOWS:
            for letter in words.upper():
                user.keybd_event(ord(letter), user.MapVirtualKeyW(ord(letter), 0), 0, 0)
                user.keybd_event(ord(letter), user.MapVirtualKeyW(ord(letter), 0), 2, 0)
                time.sleep(0.08)
        else:
            tell("type", "--delay", 80, words)
        time.sleep(1)

    def all_of_it(self):
        """Ctrl and A."""
        if IS_WINDOWS:
            user.keybd_event(0x11, 0, 0, 0)
            user.keybd_event(0x41, user.MapVirtualKeyW(0x41, 0), 0, 0)
            user.keybd_event(0x41, user.MapVirtualKeyW(0x41, 0), 2, 0)
            user.keybd_event(0x11, 0, 2, 0)
        else:
            tell("key", "ctrl+a")
        time.sleep(0.4)

    def look(self):
        """What the window shows."""
        if IS_WINDOWS:
            from PIL import ImageGrab

            point = wintypes.POINT(0, 0)
            user.ClientToScreen(self.window, ctypes.byref(point))
            return ImageGrab.grab((point.x, point.y, point.x + WIDE, point.y + HIGH)).convert("RGB")
        seen = subprocess.run(["timeout", "20", "import", "-window", str(self.window), "png:-"], capture_output=True).stdout
        return Image.open(io.BytesIO(seen)).convert("RGB")

    def green(self, seconds=10, left=0, top=50, right=WIDE, bottom=HIGH, widest=False):
        """The middle of a green button in this part of the window, as soon as there is one: the uppermost."""
        is_green = lambda r, g, b: 150 < r < 190 and 185 < g < 215 and 95 < b < 140
        until = time.monotonic() + seconds
        while True:
            seen = self.look()
            for y in range(top, bottom):
                run = 0
                for x in range(left, right):
                    run = run + 1 if is_green(*seen.getpixel((x, y))) else 0
                    if run == 40:
                        begin = x - 39
                        end = begin
                        while end < right and (is_green(*seen.getpixel((end, y))) or end - begin < 40):
                            end += 1
                        below = y
                        while below < bottom and is_green(*seen.getpixel((begin + 4, below))):
                            below += 1
                        if below - y > 18:
                            return (begin + end) // 2, (y + below) // 2
                        break
            if time.monotonic() > until:
                return None
            time.sleep(0.5)

    def close(self):
        if IS_WINDOWS:
            self.run.kill()
        else:
            subprocess.run(["wineserver", "-k"])
        self.run.wait()
        self.log.close()
