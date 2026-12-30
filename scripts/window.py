#!/usr/bin/env python3
"""Drives the release build in a hidden-away nested window and takes screenshots.

    scripts/window.py copy-of-a-map.osu 'key F4' 'wait 0.5' 'shot /tmp/a.png'

Steps: key NAME (with ctrl+, shift+ or alt+ in front), click X Y, dclick X Y, rclick X Y, move X Y,
wheel UP_OR_DOWN, wait SECONDS, shot FILE, link URL (as if it was clicked). Names of keys are those
of X11, such as Escape. Steps that start with 'set ' are settings, such as 'set skin = User', and
take effect before the editor starts.
Settings, recovery files and exports go to a temporary folder. The map is opened as it is, so
pass a copy and never a file in the real songs folder. If the copy is in SOMEWHERE/Songs/map-folder,
that Songs folder is shown in the explorer. The window is 1203x802, the size of the user's screen in
points. It draws without the graphics chip, so do not measure speed here.
Needs Xephyr and ImageMagick.
"""
import ctypes, os, subprocess, sys, tempfile, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DISPLAY = ":7"
MODIFIERS = {"ctrl": b"Control_L", "shift": b"Shift_L", "alt": b"Alt_L"}


class Screen:
    def __init__(self):
        self.x, self.t = ctypes.CDLL("libX11.so.6"), ctypes.CDLL("libXtst.so.6")
        self.x.XOpenDisplay.restype = ctypes.c_void_p
        self.x.XStringToKeysym.restype = ctypes.c_ulong
        self.x.XDefaultRootWindow.restype = ctypes.c_ulong
        self.d = ctypes.c_void_p(self.x.XOpenDisplay(DISPLAY.encode()))
        if not self.d:
            sys.exit("The nested window did not start.")

    def focus(self):
        """Without a window manager, nothing has the focus."""
        x, d, ul = self.x, self.d, ctypes.c_ulong
        root, parent, kids, n = ul(), ul(), ctypes.POINTER(ul)(), ctypes.c_uint()
        ref = ctypes.byref
        x.XQueryTree(d, ul(x.XDefaultRootWindow(d)), ref(root), ref(parent), ref(kids), ref(n))

        def width(window):
            a = (ctypes.c_int * 200)()
            x.XGetWindowAttributes(d, ul(window), a)
            return a[2]

        if not n.value:
            sys.exit("The editor has no window.")
        x.XSetInputFocus(d, ul(max((kids[i] for i in range(n.value)), key=width)), 1, ul(0))
        self.pause(0.3)

    def pause(self, seconds=0.1):
        self.x.XFlush(self.d)
        time.sleep(seconds)

    def press(self, name, down):
        code = self.x.XKeysymToKeycode(self.d, ctypes.c_ulong(self.x.XStringToKeysym(name)))
        if not code:
            sys.exit(f"Unknown key {name!r}")
        self.t.XTestFakeKeyEvent(self.d, code, down, 0)
        self.pause(0.06)

    def key(self, chord):
        *modifiers, name = chord.split("+")
        held = [MODIFIERS[m] for m in modifiers]
        for m in held:
            self.press(m, 1)
        self.press(name.encode(), 1)
        self.press(name.encode(), 0)
        for m in reversed(held):
            self.press(m, 0)

    def button(self, number):
        for down in (1, 0):
            self.t.XTestFakeButtonEvent(self.d, number, down, 0)
            self.pause()

    def move(self, x, y):
        self.t.XTestFakeMotionEvent(self.d, -1, int(x), int(y), 0)
        self.pause(0.2)

    def run(self, step):
        name, *args = step.split(maxsplit=1 if step.startswith("shot") else -1)
        if name == "key":
            self.key(*args)
        elif name == "move":
            self.move(*args)
        elif name in ("click", "dclick", "rclick"):
            self.move(*args)
            for _ in range(2 if name == "dclick" else 1):
                self.button(3 if name == "rclick" else 1)
        elif name == "wheel":
            self.button({"up": 4, "down": 5}[args[0]])
        elif name == "wait":
            time.sleep(float(args[0]))
        elif name == "shot":
            time.sleep(0.2)
            subprocess.run(["import", "-display", DISPLAY, "-window", "root", args[0]], check=True)
        else:
            sys.exit(f"Unknown step {step!r}")


def main():
    if len(sys.argv) < 2 or sys.argv[1] in ("-h", "--help"):
        sys.exit(__doc__)
    map_file, steps = os.path.abspath(sys.argv[1]), sys.argv[2:]
    if "/osu-wine/" in map_file:
        sys.exit("Pass a copy, not a real map.")
    quiet = {"stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
    with tempfile.TemporaryDirectory() as home:
        songs = os.path.dirname(os.path.dirname(map_file))
        if os.path.basename(songs) != "Songs":
            songs = home + "/Songs"
            os.mkdir(songs)
        env = dict(os.environ, DISPLAY=DISPLAY, WAYLAND_DISPLAY="", OSU_SONGS_DIR=songs)
        env.update(XDG_CONFIG_HOME=home + "/config", XDG_STATE_HOME=home + "/state")
        # The runtime folder is where a running editor listens for links.
        env.update(XDG_DATA_HOME=home + "/data", XDG_RUNTIME_DIR=home)
        settings = [s[4:] for s in steps if s.startswith("set ")]
        steps = [s for s in steps if not s.startswith("set ")]
        os.makedirs(home + "/config/osu-stable-editor")
        with open(home + "/config/osu-stable-editor/settings.conf", "w") as file:
            file.write("\n".join(settings))
        server = subprocess.Popen(["Xephyr", DISPLAY, "-screen", "1203x802"], **quiet)
        editor = None
        try:
            time.sleep(1)
            editor = subprocess.Popen([ROOT + "/target/release/osu-stable-editor", map_file], env=env)
            time.sleep(2)
            screen = Screen()
            screen.focus()
            for step in steps:
                if step.startswith("link "):
                    editor_file = ROOT + "/target/release/osu-stable-editor"
                    subprocess.run([editor_file, "--open-link", step[5:]], env=env, check=True)
                else:
                    screen.run(step)
        finally:
            for process in (editor, server):
                if process:
                    process.terminate()
                    process.wait()


main()
