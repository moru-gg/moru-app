"""Looks at a part of the screen as often as it can, and says what has moved in it."""
import ctypes, time
from ctypes import byref, wintypes

import numpy

user = ctypes.WinDLL("user32")
gdi = ctypes.WinDLL("gdi32")
user.GetDC.restype = wintypes.HDC
user.GetDC.argtypes = [wintypes.HWND]
gdi.CreateCompatibleDC.restype = wintypes.HDC
gdi.CreateCompatibleDC.argtypes = [wintypes.HDC]
gdi.CreateDIBSection.restype = wintypes.HBITMAP
gdi.CreateDIBSection.argtypes = [wintypes.HDC, ctypes.c_void_p, wintypes.UINT, ctypes.POINTER(ctypes.c_void_p), wintypes.HANDLE, wintypes.DWORD]
gdi.SelectObject.argtypes = [wintypes.HDC, wintypes.HGDIOBJ]
gdi.BitBlt.argtypes = [wintypes.HDC] + [ctypes.c_int] * 4 + [wintypes.HDC, ctypes.c_int, ctypes.c_int, wintypes.DWORD]


class Head(ctypes.Structure):
    _fields_ = [("size", wintypes.DWORD), ("width", wintypes.LONG), ("height", wintypes.LONG), ("planes", wintypes.WORD), ("bits", wintypes.WORD), ("rest", wintypes.DWORD * 6)]


class Eye:
    def __init__(self, left, top, width, height):
        self.place = left, top, width, height
        self.screen = user.GetDC(None)
        self.memory = gdi.CreateCompatibleDC(self.screen)
        head, self.points = Head(ctypes.sizeof(Head), width, -height, 1, 32), ctypes.c_void_p()
        self.bitmap = gdi.CreateDIBSection(self.memory, byref(head), 0, byref(self.points), None, 0)
        gdi.SelectObject(self.memory, self.bitmap)

    def look(self):
        left, top, width, height = self.place
        gdi.BitBlt(self.memory, 0, 0, width, height, self.screen, left, top, 0x00CC0020)
        seen = (ctypes.c_ubyte * (width * height * 4)).from_address(self.points.value)
        return numpy.frombuffer(seen, numpy.uint8).reshape(height, width, 4)[:, :, 2::-1].copy()


def film(eye, seconds, acts=()):
    """What is seen, each picture once, and when it came, in seconds. `acts`: when to do what meanwhile. Then how many times it was looked, and when the acts were done."""
    acts, seen, looks, done, began = list(acts), [(0.0, eye.look())], 0, [], time.perf_counter()
    while (now := time.perf_counter() - began) < seconds:
        while acts and acts[0][0] <= now:
            done.append(time.perf_counter() - began)
            acts.pop(0)[1]()
        one = eye.look()
        looks += 1
        if not numpy.array_equal(one, seen[-1][1]):
            seen.append((time.perf_counter() - began, one))
    return seen, looks, done


def grey(picture):
    return picture[:, ::3].astype(numpy.int16).sum(axis=2)


def shift(before, after, most=240):
    """How far down one has gone from the first picture to the second, in points: what was there stands that much higher. How well that fits, and how well it would without."""
    height = len(before)
    still = float(numpy.abs(before - after).mean())
    wrongs = {0: still}
    for by in range(1, min(most, height - 40)):
        wrongs[by] = float(numpy.abs(before[by:] - after[:height - by]).mean())
        wrongs[-by] = float(numpy.abs(before[:height - by] - after[by:]).mean())
    best = min(wrongs.values())
    # Where the same picture is there again and again, the nearest one that fits is meant.
    far = min((far for far, wrong in wrongs.items() if wrong <= best * 1.5 + 0.2), key=abs)
    return far, wrongs[far], still


def went(seen):
    """Each step of what scrolls: when, and how far."""
    steps, greys = [], [grey(one) for _, one in seen]
    for (when, _), before, after in zip(seen[1:], greys, greys[1:]):
        far, wrong, still = shift(before, after)
        if far and wrong < still * 0.6:
            steps.append((when, far))
    return steps


def changed(before, after):
    """Which part of it is another one now, and how much of the whole. (left, top, right, bottom)"""
    other = numpy.abs(before.astype(numpy.int16) - after).sum(axis=2) > 24
    rows, columns = numpy.flatnonzero(other.any(axis=1)), numpy.flatnonzero(other.any(axis=0))
    if not len(rows):
        return None, 0.0
    return (int(columns[0]), int(rows[0]), int(columns[-1]) + 1, int(rows[-1]) + 1), float(other.mean())


def pushed(before, after):
    """What was there already and stands somewhere else now: below the tabs higher or lower, in the head and among the tabs further left or right."""
    found = []
    for left in range(0, before.shape[1] - 140, 150):
        one, other = (grey(seen[180:, left:left + 150]) for seen in (before, after))
        far, wrong, still = shift(one, other, 200)
        if one.std() > 8 and abs(far) >= 2 and still > 3 and wrong < still * 0.35:
            found.append(f"{-far:+} down at {left}")
    for name, top, bottom in ("head", 72, 114), ("tabs", 148, 176):
        for left in range(0, before.shape[1] - 160, 80):
            one, other = (seen[top:bottom, left:left + 160].astype(numpy.int16).sum(axis=2).T for seen in (before, after))
            far, wrong, still = shift(one, other, 100)
            if one.std() > 8 and abs(far) >= 2 and still > 3 and wrong < still * 0.35:
                found.append(f"{name} {-far:+} right at {left}")
    return found
