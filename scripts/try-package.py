#!/usr/bin/env python3
"""Start a desktop package once, as a player would, and say whether it works.

    python3 scripts/try-package.py <package> <folder for pictures>

For the Windows zip and the Linux tarballs that release.yml builds. It doesn't
run this yet: do it by hand on a throwaway machine before a release. The
package is unpacked into a folder with a space and an umlaut in its name and
started from another one. The menu has to come up, a Quick Battle has to begin
and be drawn, and closing the window has to end the game. A picture of each
goes into the folder.

It needs Pillow, on Linux also a screen to draw on (Xvfb does), xdotool and a
Vulkan driver (mesa-vulkan-drivers draws without a graphics card). The game
gets no network, so it reports nothing to the game's server: on Linux through
a network namespace, on Windows through a firewall rule, which both need an
administrator. It writes the game's settings, so it runs on a throwaway
machine only (GitHub's set CI).
"""

import os
import pathlib
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import zipfile

from PIL import Image, ImageChops, ImageGrab, ImageStat

WINDOWS = sys.platform == "win32"
TITLE = "Rise of Empires"
# Nothing is asked of the network, and no question is in the way of the menu.
SETTINGS = "(share_usage: false, check_for_updates: false, match_history: false, tutorial_offered: true, show_tips: false)"
# A picture with fewer colours is an empty window. The menu and a match have
# tens of thousands.
FEWEST_COLOURS = 3000
# Without a graphics card everything takes longer than any player's PC does.
PATIENCE = 90
# Quick Battle's middle in the menu of a window of 1280 x 720 (Layout::button
# in client/src/ui/main_menu.rs).
QUICK_BATTLE = (170, 380)


def fail(why):
    print(f"FAILED: {why}", flush=True)
    sys.exit(1)


def wait_for(what, found, seconds=PATIENCE):
    """What `found` finds within `seconds`, asked over and over."""
    start = time.monotonic()
    while time.monotonic() - start < seconds:
        if result := found():
            print(f"{what} after {time.monotonic() - start:.1f} s", flush=True)
            return result
        time.sleep(0.25)
    return None


class Windows:
    """The game's window on Windows."""

    def __init__(self):
        import ctypes
        from ctypes import wintypes

        self.user32 = ctypes.WinDLL("user32")
        self.user32.SetProcessDPIAware()
        self.user32.FindWindowW.restype = wintypes.HWND
        self.user32.PostMessageW.argtypes = [
            wintypes.HWND, wintypes.UINT, wintypes.WPARAM, wintypes.LPARAM,
        ]
        for name in ("ClientToScreen", "GetClientRect", "SetForegroundWindow"):
            getattr(self.user32, name).argtypes = [wintypes.HWND, ctypes.c_void_p][
                : 1 if name == "SetForegroundWindow" else 2
            ]
        self.ctypes, self.types = ctypes, wintypes

    def find(self):
        return self.user32.FindWindowW(None, TITLE)

    def box(self, window):
        """The inside of the window on the screen."""
        corner, size = self.types.POINT(), self.types.RECT()
        self.user32.ClientToScreen(window, self.ctypes.byref(corner))
        self.user32.GetClientRect(window, self.ctypes.byref(size))
        return corner.x, corner.y, corner.x + size.right, corner.y + size.bottom

    def click(self, window, x, y):
        self.user32.SetForegroundWindow(window)
        left, top, _, _ = self.box(window)
        self.user32.SetCursorPos(left + x - 2, top + y)
        time.sleep(0.3)
        self.user32.SetCursorPos(left + x, top + y)
        time.sleep(0.3)
        for button in (0x02, 0x04):  # left down, left up
            self.user32.mouse_event(button, 0, 0, 0, 0)
            time.sleep(0.1)

    def close(self, window):
        self.user32.PostMessageW(window, 0x10, 0, 0)  # WM_CLOSE

    def start(self, program, folder, log):
        """Start the game once it is certain that it has no network."""
        run = lambda *words: subprocess.run(words, check=True, stdout=subprocess.DEVNULL)
        curl = pathlib.Path(os.environ["SystemRoot"], "System32", "curl.exe")
        probe = program.with_name("probe.exe")
        shutil.copy(curl, probe)
        run("netsh", "advfirewall", "set", "allprofiles", "state", "on")
        for path in (program, probe):
            run("netsh", "advfirewall", "firewall", "add", "rule", f"name=Try {path.name}",
                "dir=out", "action=block", f"program={path}")
        ask = [str(probe), "-s", "-m", "10", "-o", "NUL", "https://github.com"]
        if subprocess.run(ask).returncode == 0:
            fail("the firewall lets the game reach the network, so it isn't started")
        probe.unlink()
        settings = pathlib.Path(os.environ["APPDATA"], "rise-rts", "settings.ron")
        settings.parent.mkdir(parents=True, exist_ok=True)
        settings.write_text(SETTINGS, encoding="utf-8")
        return subprocess.Popen([str(program)], cwd=folder, stdout=log, stderr=log)


class Linux:
    """The game's window on an X11 screen."""

    def ask(self, *words):
        return subprocess.run(["xdotool", *words], capture_output=True, text=True).stdout

    def find(self):
        found = self.ask("search", "--onlyvisible", "--name", f"^{TITLE}$").split()
        return found[-1] if found else None

    def box(self, window):
        shape = dict(re.findall(r"(\w+)=(-?\d+)", self.ask("getwindowgeometry", "--shell", window)))
        x, y, width, height = (int(shape[key]) for key in ("X", "Y", "WIDTH", "HEIGHT"))
        return x, y, x + width, y + height

    def click(self, window, x, y):
        self.ask("mousemove", "--window", window, str(x - 2), str(y))
        time.sleep(0.3)
        self.ask("mousemove", "--window", window, str(x), str(y))
        time.sleep(0.3)
        self.ask("click", "1")

    def close(self, window):
        # What a window manager sends when its cross is clicked. xdotool can
        # do it only since 2021.
        import ctypes

        x11 = ctypes.CDLL("libX11.so.6")
        x11.XOpenDisplay.restype = ctypes.c_void_p
        x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
        x11.XInternAtom.restype = ctypes.c_ulong

        class Message(ctypes.Structure):
            _fields_ = [
                ("type", ctypes.c_int), ("serial", ctypes.c_ulong), ("sent", ctypes.c_int),
                ("display", ctypes.c_void_p), ("window", ctypes.c_ulong),
                ("kind", ctypes.c_ulong), ("format", ctypes.c_int), ("data", ctypes.c_long * 5),
                ("room", ctypes.c_long * 24),
            ]

        display = ctypes.c_void_p(x11.XOpenDisplay(None))
        atom = lambda name: x11.XInternAtom(display, name, 0)
        message = Message(type=33, window=int(window), kind=atom(b"WM_PROTOCOLS"), format=32)
        message.data[0] = atom(b"WM_DELETE_WINDOW")
        x11.XSendEvent.argtypes = [
            ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_long, ctypes.c_void_p,
        ]
        x11.XSendEvent(display, int(window), 0, 0, ctypes.byref(message))
        x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
        x11.XCloseDisplay(display)

    def start(self, program, folder, log):
        home = folder / "Jürgen"
        settings = home / ".config" / "rise-rts" / "settings.ron"
        settings.parent.mkdir(parents=True)
        settings.write_text(SETTINGS, encoding="utf-8")
        me = [f"--reuid={os.getuid()}", f"--regid={os.getgid()}", "--init-groups"]
        words = ["sudo", "unshare", "--net", "--", "setpriv", *me, "env", f"HOME={home}",
                 f"DISPLAY={os.environ['DISPLAY']}", str(program)]
        return subprocess.Popen(words, cwd=folder, stdout=log, stderr=log)


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    if "CI" not in os.environ:
        sys.exit("This writes the game's settings and firewall rules: set CI on a throwaway machine.")
    package, pictures = (pathlib.Path(path).resolve() for path in sys.argv[1:])
    pictures.mkdir(parents=True, exist_ok=True)
    folder = pathlib.Path(tempfile.mkdtemp(prefix="Spiele für alle "))
    if package.suffix == ".zip":
        with zipfile.ZipFile(package) as packed:
            packed.extractall(folder)
    else:
        with tarfile.open(package) as packed:
            packed.extractall(folder, filter="data")
    names = ("Rise of Empires/Rise of Empires.exe", "rise-of-empires/rise-of-empires")
    program = folder / names[0 if WINDOWS else 1]
    # The portable launcher exits as soon as it starts current/. Track and
    # firewall the actual process so an early crash is visible to the test.
    if WINDOWS and (folder / ".portable").is_file():
        if not (folder / "Rise of Empires.exe").is_file():
            fail("portable launcher missing")
        program = folder / "current" / "Rise of Empires.exe"
    if not os.access(program, os.X_OK):
        fail(f"{program.name} is not there, or not marked as a program")

    hands = Windows() if WINDOWS else Linux()
    log_path = pictures / "log.txt"
    with open(log_path, "wb") as log:
        game = hands.start(program, folder, log)

    def end(why):
        game.kill()
        print(log_path.read_text(encoding="utf-8", errors="replace")[-6000:])
        fail(why)

    def look():
        if game.poll() is not None:
            end(f"the game ended by itself, with code {game.returncode}")
        return ImageGrab.grab(bbox=hands.box(window)).convert("RGB")

    def drawn():
        """The picture in the window, once there is one."""
        picture = look()
        colours = picture.getcolors(maxcolors=1 << 24)
        return picture if len(colours) >= FEWEST_COLOURS else None

    window = wait_for("a window", lambda: game.poll() is None and hands.find())
    if not window:
        end("no window came up" if game.poll() is None else f"it ended at once, code {game.poll()}")
    menu = wait_for("the menu's painting", drawn)
    if not menu:
        look().save(pictures / "menu.png")
        end("the menu stayed empty")
    time.sleep(3)
    menu = look()
    menu.save(pictures / "menu.png")

    hands.click(window, *QUICK_BATTLE)

    def begun():
        """A match: another picture than the menu, over all the window."""
        picture = drawn()
        if picture is None:
            return None
        change = ImageStat.Stat(ImageChops.difference(picture, menu)).mean
        return picture if sum(change) / 3 > 20 else None

    if not wait_for("a match", begun):
        look().save(pictures / "match.png")
        end("Quick Battle began no match")
    # Long enough for the town, its people and a first sound.
    time.sleep(20)
    match = drawn()
    look().save(pictures / "match.png")
    if match is None:
        end("the match shows an empty window")

    hands.close(window)
    try:
        code = game.wait(timeout=30)
    except subprocess.TimeoutExpired:
        end("it went on after its window was closed")
    if code != 0:
        end(f"it ended with code {code} after its window was closed")
    log = re.sub(r"\x1b\[[0-9;]*m", "", log_path.read_text(encoding="utf-8", errors="replace"))
    errors = [line for line in log.splitlines() if re.search(r"\bERROR\b|panicked at", line)]
    if errors:
        end(f"the log has {len(errors)} errors, the first: {errors[0]}")
    print(f"{package.name} starts, draws and plays")
    shutil.rmtree(folder, ignore_errors=True)


if __name__ == "__main__":
    main()
