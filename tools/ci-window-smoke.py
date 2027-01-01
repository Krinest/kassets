#!/usr/bin/env python3
"""Opens the real window in a compositor without a screen, on a folder of models, chooses another
one with a key, moves it with a false mouse and a false keyboard, shows its sizes and what it looks
like from eye level, and closes it. Opens a model in a tab, goes back to the library and closes the
tab. Closes the window on a turned camera, and starts it again on the same picture. Saves a texture
again while its model is looked at. Puts a model in the folder and takes it away. Shows the pictures
of a list and of a grid. Carries a model over a category, and drops one where a new category is made.
Shows models of the same name and favourites, in a list, a grid and a narrow grid, in both themes.
Looks at the panel that is there from the start, closes it by its button, starts again without it,
and has it back for a part that is chosen, in both themes. Chooses parts of a model by clicks, and
one that is hidden by a search, then changes some and hides them, in both themes. Looks at a model
glide beside the panel of the parts, and come back. Takes back what was tried, and shows the model
as it was opened. Points at a texture of the folder, leaves it, then chooses it and measures its
pattern, in both themes. Copies the look of a part, keeps it under a name and puts it on another
part, by the keys, from the page of the textures and by the menus, in both themes. Puts layers over a part, names them, says where they are, carries one under
the other and hides it, in both themes. Chooses the seat of a chair that is one mesh, takes some of it
away with the brush, gives it a colour and corrects it, in both themes. Kills the window while something is tried on a model, finds
it again, and closes its tab, in both themes. Opens the menu of a tab, closes all of them at once, throws away
what is tried there and takes that back. Keeps what is tried under a name, over it and as a new
one, points at a variant in the list, and takes one back, in both themes. Looks at the variants of a
folder, wears them, renames, copies and deletes one, and finds them, in both themes. Gives what a part
that is gone had to the one that has its place, and the variants of a model that is gone to the same one
where it was moved, and takes both back, in both themes. Clicks on what shows a
hidden part while the picture without it is drawn. Lets the scripts of a folder run, looks at the
model of one, saves it wrong then right, stops one that has no end, and reads why another gives no
model, in both themes. Reads a script that may not run, then looks at it beside its model, at one
that it uses, at a line that is wrong, and in a narrow window, in both themes. Types in a script,
kills the window and finds the text again, closes its tab, lets another tool write the file, keeps
the text and saves it, in both themes. Keeps three shapes of a script as variants, sees them in
their list, and closes its tab on a fourth, in both themes. Draws the pieces of a wall away from each other and back, in both themes. Points at
what holds a gate, goes near it, and sees the pieces that carry it, in both themes. Exports a script, keeps what is tried
for it, takes that back, and looks at forty exports of one script, in both themes. Types what is
wrong in a script, reads why, and goes to the line of another one, in both themes. Writes the
settings that are tried in the text of their script, but for one that is computed, and saves it, in
both themes. Goes from a line of a script to the parts it makes, and from parts to their lines, in
both themes. Starts a first script in an empty folder, lets it run, reads why a name is taken, starts
another one in a folder and takes it back, in both themes. Chooses the parts that are the same as
one, hides them and takes that back, in both themes. Looks at a model that is made of others: its list,
one of its occurrences, what it is made of, and a narrow window, in both themes. Chooses a part inside an occurrence,
which says it, in both themes. Drags a crate of a yard onto another one, turns it, saves it and reads
the text of its place, in both themes. Drags a pile beside another crate, with which it lines up, puts a box
down beside them and repeats it, in both themes. Drags a crate in a shed, which says it, then in front of a
gate, which opens up to it, in both themes. Looks at the models that place others, in the list, the grid, their entry
and the panel of what they place, and in a narrow list, in both themes. Reads what there is to know about a model, goes to
several parts from one line and to the line of a script, in both themes. Types a limit of the project,
saves it, reads which model goes over it, and looks at the page of a category and at a file that is not
understood, in both themes. Checks a project, stops it, goes on, and goes to what it found, with
scripts that are not run and with nothing wrong, in both themes. Asks for a model for an engine, reads
what is made with it and writes the build, in both themes. Compares a model with another one
beside it, then under a curtain that is dragged, with one of its variants and with itself as it is now, in
both themes. Pastes a picture of
reference beside a model, lays it over, moves it by the key that is held, keeps it with its camera,
finds that camera again, changes it and saves that, in both themes. Stands in a closed room, and lights
the inside of it, in both themes. Tries sharp textures on a model,
keeps them for the project, takes that back and follows what another tool writes, in both themes.
Reads the texts of three scripts that are gone, makes one again, gives another up and takes that back, in both
themes. Kills the window a second after a key and finds it as it was. Fills the disk under what is tried,
then makes room on it. Puts another program in the place of the one a window runs, and fails a script there, in
both themes.
Then opens the window again on what it has to say without a folder. On CI only: it never runs on a
machine with a screen.

    tools/ci-window-smoke.py <binary> <folder of the pictures> [<group, scene or share>...]
    tools/ci-window-smoke.py --list [<group, scene or share>...]

Each scene starts from a home and folders of its own, so that any of them can be asked for. CI shares
them out between its jobs after a merge, whatever their groups, as tools/deal.sh does; a pull request
runs `smoke` alone. A group is what `try` runs together: a new scene goes in one of GROUPS, at the end of this file.
"""

import base64
import hashlib
import json
import math
import os
import pathlib
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import zlib
from contextlib import contextmanager

WIDTH, HEIGHT = 1280, 800
# The column of the categories, then with it that of the models and its line, at the left of the
# picture, the bar under it, the line over it that says what is chosen, and the row of the tabs over
# all, with its line.
CATEGORIES = 168
COLUMN = CATEGORIES + 321
BAR = 46
LINE = 46
TABS = 35
# The panel of the parts, over the right of the picture, and its first line.
PANEL = 300
# From the right of the window to the middle of the button of the panel, on the line over it.
TURNS = 23
# The same with the script: its share of the window.
SCRIPT = round(WIDTH * 0.42)
HEAD = 46
FOOT = 47
# The line under that one that says what there is to know about a model, and the height of a line of its
# list.
KNOW = (WIDTH - PANEL + 100, TABS + LINE + HEAD + 18)
KNOWN = 40
DEAL = pathlib.Path(__file__).resolve().parent / "deal.sh"
ASSETS = pathlib.Path(__file__).resolve().parent.parent / "assets"
# The same without its scripts, which come first in a list and ask before they run: `scripts` has them.
MODELS = pathlib.Path(tempfile.mkdtemp()) / "assets"
OS_RELEASE = "/etc/os-release"
# A light theme of the desktop, which the window follows.
LIGHT = """\
background = "#fbfbfa"
foreground = "#171717"
accent = "#1c1c1c"
"""
TICKS = os.sysconf("SC_CLK_TCK")
# As many lines of pixels as the caret of a field takes, or more.
CARET = 24
SCENES = []
# What WAYLAND_DEBUG writes, and in it what is about the mouse and the keyboard.
WIRE = re.compile(r"\[ *\d+\.\d+\]")
SEAT = re.compile(r"wl_(seat|pointer|keyboard)\b")
SHARE = re.compile(r"([1-9]\d*)-of-([1-9]\d*)")


def scene(function):
    """A part of the run, which starts from nothing that another has left."""
    SCENES.append(function)
    return function


def fail(message):
    sys.exit(f"::error::{message}")


def until(what, seconds, ready):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        found = ready()
        if found:
            return found
        time.sleep(0.05)
    fail(f"{what}: not after {seconds} s")


class Mouse:
    """A mouse made with the protocol wlr-virtual-pointer, spoken as it is on the wire."""

    MANAGER = "zwlr_virtual_pointer_manager_v1"
    # When one of them last did something: a window that was at rest may not be any more.
    moved = 0.0

    def __init__(self, path):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(10)
        self.socket.connect(path)
        registry, done, manager, self.pointer = 2, 3, 4, 5
        self.send(1, 1, struct.pack("=I", registry))
        self.send(1, 0, struct.pack("=I", done))
        name = None
        while True:
            sender, event, body = self.receive()
            if sender == registry and event == 0:
                number, length = struct.unpack_from("=II", body)
                if body[8 : 8 + length - 1].decode() == self.MANAGER:
                    name = number
            elif sender == done:
                break
        if name is None:
            fail("the compositor takes no false mouse")
        text = self.MANAGER.encode() + b"\0"
        text += b"\0" * (-len(text) % 4)
        length = len(self.MANAGER) + 1
        body = struct.pack("=II", name, length) + text + struct.pack("=II", 1, manager)
        self.send(registry, 0, body)
        self.send(manager, 0, struct.pack("=II", 0, self.pointer))

    def send(self, target, request, body):
        Mouse.moved = time.monotonic()
        header = struct.pack("=II", target, (8 + len(body)) << 16 | request)
        self.socket.sendall(header + body)

    def receive(self):
        def exactly(count):
            data = b""
            while len(data) < count:
                more = self.socket.recv(count - len(data))
                if not more:
                    fail("the compositor hung up")
                data += more
            return data

        sender, word = struct.unpack("=II", exactly(8))
        return sender, word & 0xFFFF, exactly((word >> 16) - 8)

    def now(self):
        return int(time.monotonic() * 1000) & 0xFFFFFFFF

    def move(self, x, y):
        self.send(self.pointer, 1, struct.pack("=IIIII", self.now(), x, y, WIDTH, HEIGHT))
        self.send(self.pointer, 4, b"")
        time.sleep(0.05)

    def left(self, pressed):
        self.send(self.pointer, 2, struct.pack("=III", self.now(), 0x110, pressed))
        self.send(self.pointer, 4, b"")
        time.sleep(0.05)

    def right(self):
        for pressed in (1, 0):
            self.send(self.pointer, 2, struct.pack("=III", self.now(), 0x111, pressed))
            self.send(self.pointer, 4, b"")
            time.sleep(0.05)

    def closer(self, notches):
        for _ in range(notches):
            # From a wheel, one notch up. The length is counted in 1/256.
            self.send(self.pointer, 5, struct.pack("=I", 0))
            self.send(self.pointer, 7, struct.pack("=IIii", self.now(), 0, -15 * 256, -1))
            self.send(self.pointer, 4, b"")
            time.sleep(0.05)

    def further(self, notches):
        for _ in range(notches):
            # One notch down.
            self.send(self.pointer, 5, struct.pack("=I", 0))
            self.send(self.pointer, 7, struct.pack("=IIii", self.now(), 0, 15 * 256, 1))
            self.send(self.pointer, 4, b"")
            time.sleep(0.05)


def seat(pixels):
    """The share of the window that is the seat: orange, on a grey background."""
    warm = sum(pixels[at] > pixels[at + 2] + 30 for at in range(0, len(pixels), 3))
    return warm / (WIDTH * HEIGHT)


def main(binary, folder, chosen):
    if os.environ.get("CI") != "true":
        fail("this opens a window: on CI only")
    folder.mkdir(parents=True, exist_ok=True)
    shutil.copytree(ASSETS, MODELS, ignore=shutil.ignore_patterns("*.luau", "*.kasset"))
    home = tempfile.mkdtemp()
    environment = {"PATH": os.environ["PATH"], "HOME": home, "XDG_RUNTIME_DIR": home}
    for name in ["CONFIG", "CACHE", "STATE", "DATA"]:
        environment[f"XDG_{name}_HOME"] = home
    width = os.environ.get("LP_NATIVE_VECTOR_WIDTH")
    if width:
        environment["LP_NATIVE_VECTOR_WIDTH"] = width

    config = pathlib.Path(home, "sway")
    config.write_text(
        "xwayland disable\n"
        f"output * mode --custom {WIDTH}x{HEIGHT}@60Hz\n"
        "default_border none\n"
    )
    no_screen = {
        "WLR_BACKENDS": "headless",
        "WLR_RENDERER": "pixman",
        "WLR_LIBINPUT_NO_DEVICES": "1",
    }
    log = open(pathlib.Path(home, "sway.log"), "w+")
    sway = subprocess.Popen(
        ["sway", "--config", config], env=environment | no_screen, stdout=log, stderr=log
    )
    try:
        turn(binary, folder, home, environment, sway, chosen)
    except BaseException:
        log.seek(0)
        print(log.read()[-4000:])
        raise
    finally:
        sway.terminate()


def turn(binary, folder, run, environment, sway, chosen):
    def socket_of(pattern):
        found = [path for path in pathlib.Path(run).glob(pattern) if path.is_socket()]
        return found[0] if found else None

    environment["SWAYSOCK"] = str(until("sway", 20, lambda: socket_of("sway-ipc.*.sock")))
    display = until("the screen", 20, lambda: socket_of("wayland-*"))
    environment["WAYLAND_DISPLAY"] = display.name

    # There before the window, as the mouse of a real machine.
    mouse = Mouse(str(display))
    times = []
    for play in chosen:
        print(f"--- {play.__name__}")
        # The pictures of the list are kept from a scene to the next: they cost time to draw.
        home = tempfile.mkdtemp(dir=run)
        own = {f"XDG_{name}_HOME": home for name in ["CONFIG", "STATE", "DATA"]}
        screen(environment, WIDTH, HEIGHT, 1)
        # Out of the way: a row under it would be lit.
        mouse.move(WIDTH - 1, HEIGHT - 1)
        start = time.monotonic()
        own |= {"HOME": home, "SCENE": play.__name__}
        play(binary, folder, home, environment | own, mouse)
        times.append((time.monotonic() - start, play.__name__))
    for seconds, name in sorted(times, reverse=True):
        print(f"{seconds:6.1f} s  {name}")
    print(f"{sum(seconds for seconds, _ in times):6.1f} s  in all, {len(times)} scenes")


@scene
def no_folder(binary, folder, home, environment, mouse):
    state = pathlib.Path(home, "kassets/state.toml")
    with Kassets(binary, folder, environment) as window:
        window.shot("no-folder")
        window.is_idle()
    if state.exists():
        fail("something is kept before a folder is opened")


@scene
def views(binary, folder, home, environment, mouse):
    with Kassets(binary, folder, environment, MODELS) as window:
        first = window.model("library")
        window.is_idle()

        # The last one is the other chair, close to the first: what the window says it draws tells
        # that it is another picture.
        drawn = len(window.drawn())
        window.key("Down")
        window.key("End")
        subprocess.check_call(["grim", folder / "loading.png"], env=environment)
        until("another picture", 60, lambda: len(window.drawn()) > drawn)
        second = window.model("next")
        changed = difference(first, second, COLUMN + 1)
        print(f"another model: {changed:.1%} of the picture changed")
        if changed == 0:
            fail("the key does not show another model")

        mouse.move(700, 400)
        mouse.left(1)
        for step in range(1, 21):
            mouse.move(700 + step * 10, 400 + step * 5)
        mouse.left(0)
        turned = window.shot("turned")
        # The arrow of the mouse is in the pictures: alone, it changes far less.
        changed = difference(second, turned, COLUMN + 1)
        print(f"turned: {changed:.1%} of the picture changed")
        if changed < 0.05:
            fail("the mouse does not turn the model")
        # Away and back, for the arrow to be at the same place.
        mouse.move(520, 200)
        mouse.move(900, 500)
        if window.shot("released") != turned:
            fail("the model still turns once the mouse is released")

        # The keyboard is only there as long as this runs. The pause lets the window take it.
        words = ["wtype", "-s", "500", "-k", "6", "-s", "60000"]
        keyboard = subprocess.Popen(words, env=environment)
        time.sleep(1)
        above = window.shot("above")
        keyboard.terminate()
        keyboard.wait()
        changed = difference(turned, above, COLUMN + 1)
        print(f"from above: {changed:.1%} of the picture changed")
        if changed < 0.05:
            fail("the key does not show the model from above")
        if above[1][((TABS + LINE) * WIDTH + COLUMN) * 3] > 100:
            fail("no line around the picture says that it has the keyboard")
        mouse.closer(3)
        far, near = seat(above[1]), seat(window.shot("closer")[1])
        print(f"the seat: {far:.1%} of the window, then {near:.1%} from closer")
        if near < 1.2 * far:
            fail("the wheel does not come closer")

        window.key("1")
        alone = window.shot("three-quarters")
        window.key("s")
        sizes = window.shot("sizes")
        window.is_idle()
        changed = difference(alone, sizes, COLUMN + 1)
        print(f"with the sizes: {changed:.1%} of the picture changed")
        if changed < 0.05:
            fail("the key does not show the sizes")
        window.key("e")
        window.shot("eye-level")
        # The three fields take the height of a bar from the picture.
        size = f" {WIDTH - COLUMN} x {HEIGHT - TABS - LINE - 2 * BAR} "
        if size not in window.drawn()[-1]:
            fail(f"the fields of the eye level are not there: {window.drawn()[-1]}")


@scene
def search(binary, folder, home, environment, mouse):
    with Kassets(binary, folder, environment, MODELS) as window:
        window.model("search")
        window.find("simple")
        window.glance("search")
        window.find("chair velvet")
        window.glance("nothing-found")


@scene
def several(binary, folder, home, environment, mouse):
    with Kassets(binary, folder, environment, MODELS) as window:
        window.model("several")
        window.key("End", "shift")
        # The window answers no click while the last of them comes.
        window.model("several")
        # Their category, with those there are.
        mouse.move(WIDTH - 150, TABS + LINE // 2)
        mouse.left(1)
        mouse.left(0)
        time.sleep(1)
        window.glance("several")


@scene
def tabs(binary, folder, home, environment, mouse):
    with Kassets(binary, folder, environment, MODELS) as window:
        library = window.model("tab-before")
        window.key("Return")
        alone = window.shot("tab")
        # The list has left its place to the picture.
        size = f" {WIDTH} x {HEIGHT - TABS - LINE - BAR} "
        if size not in window.drawn()[-1]:
            fail(f"the model is not alone in its tab: {window.drawn()[-1]}")
        window.is_idle()
        window.key("Tab", "ctrl")
        back = window.shot("tab-behind")
        window.key("Tab", "ctrl")
        again = window.shot("tab-again")
        window.key("w", "ctrl")
        closed = window.shot("tab-closed")
        # The row of the tabs is not the same, but is little of it.
        for name, one, other, left, most in [
            ("the library behind the tab", library, back, COLUMN + 1, 0.02),
            ("the tab shown again", alone, again, 0, 0.02),
            ("the library once it is closed", library, closed, COLUMN + 1, 0),
        ]:
            changed = difference(one, other, left)
            print(f"{name}: {changed:.1%} of the picture changed")
            if changed > most:
                fail(f"{name} is not as it was")


@scene
def back(binary, folder, home, environment, mouse):
    comes_back(binary, folder, environment)


@scene
def saved(binary, folder, home, environment, mouse):
    saved_again(binary, folder, home, environment)


@scene
def follows(binary, folder, home, environment, mouse):
    followed(binary, folder, home, environment)


@scene
def panel_dark(binary, folder, home, environment, mouse):
    panel(binary, folder, home, environment, mouse)


@scene
def parts_dark(binary, folder, home, environment, mouse):
    parts(binary, folder, home, environment, mouse)


@scene
def glides_dark(binary, folder, home, environment, mouse):
    glides(binary, folder, home, environment, mouse)


@scene
def changes_dark(binary, folder, home, environment, mouse):
    changes(binary, folder, home, environment, mouse)


@scene
def history_dark(binary, folder, home, environment, mouse):
    history(binary, folder, home, environment, mouse)


@scene
def kept_dark(binary, folder, home, environment, mouse):
    kept(binary, folder, home, environment, mouse)


@scene
def several_tabs_ask_once(binary, folder, home, environment, mouse):
    """The menu of a tab by a right click, then the question of all the tabs, which Escape leaves."""
    opened = models_with_parts(home)
    with Kassets(binary, folder, environment, opened) as window:
        before = with_a_trial_in_its_tab(window, mouse, home, "closing")
        mouse.move(90, TABS // 2)
        mouse.right()
        time.sleep(1)
        window.glance("closing-menu")
        # It has the keyboard: the tab under it is not closed by this.
        window.key("Escape")
        mouse.move(WIDTH - 1, HEIGHT - 1)
        if difference(before, window.shot("closing-menu-away"), 0) > 0.02:
            fail("the right button did something else than to open a menu")
        window.closes_all()
        asked = window.shot("closing-question")
        share = difference(before, asked, 0)
        print(f"the question of all the tabs: {share:.1%} of the window changed")
        if share < 0.1:
            fail("nothing is asked")
        window.key("Escape")
        if difference(before, window.shot("closing-cancelled"), 0) > 0.02:
            fail("the tab is not as it was once nothing is closed")
        window.is_idle()


@scene
def several_tabs_come_back(binary, folder, home, environment, mouse):
    """All the tabs are closed, what is tried is thrown away, and one key brings back both."""
    opened = models_with_parts(home)
    trials = pathlib.Path(home, "kassets/trials")
    with light(home), Kassets(binary, folder, environment, opened) as window:
        before = with_a_trial_in_its_tab(window, mouse, home, "closed")
        window.closes_all()
        time.sleep(3)
        window.glance("closed-question-light")
        # After Cancel comes what throws the trials away.
        steps = ["-k", "Tab", "-s", "200"] * 2
        command = ["wtype", "-s", "500", *steps, "-k", "Return", "-s", "500"]
        subprocess.check_call(command, env=environment)
        time.sleep(1)
        window.glance("closed-said-light")
        until("the end of the trial", 20, lambda: not list(trials.glob("*.toml")))
        window.key("z", "ctrl")
        until("the trial again", 20, lambda: list(trials.glob("*.toml")))
        share = difference(before, window.model("closed-undone-light"), 0)
        print(f"once the tabs are back: {share:.1%} of the window changed")
        if share > 0.02:
            fail("the tab did not come back as it was")
        window.is_idle()


@scene
def variants_dark(binary, folder, home, environment, mouse):
    variants(binary, folder, home, environment, mouse)


@scene
def both_sides_dark(binary, folder, home, environment, mouse):
    both_sides(binary, folder, home, environment, mouse)


@scene
def library_of_variants_dark(binary, folder, home, environment, mouse):
    library_of_variants(binary, folder, home, environment, mouse)


@scene
def given_dark(binary, folder, home, environment, mouse):
    given(binary, folder, home, environment, mouse)


@scene
def a_click_during_a_new_picture_is_not_lost(binary, folder, home, environment, mouse):
    """Hides a part, then clicks to show it while the picture without it is still drawn."""
    # On the line of the name, under the list, which gives way to the look of a part.
    eye = WIDTH - 24, 399
    with Kassets(binary, folder, environment, models_with_parts(home)) as window:

        def is_hidden():
            """Whether what counts the hidden parts is there, darker than the studio."""
            wide, pixels = window.shot("click-now")
            row = wide * (HEIGHT - BAR - 30)
            return sum(pixels[3 * (row + x)] < 90 for x in range(20, 90)) > 30

        def hide_by_key():
            # Its keyboard leaves at once.
            subprocess.check_call(["wtype", "-s", "300", "-k", "h"], env=environment)

        window.model("click-closed")
        window.key("Return")
        window.shot("click-tab")
        click(mouse, WIDTH // 2, 420)
        window.shot("click-chosen")
        window.key("h")
        if not is_hidden():
            fail("the key does not hide the part")
        window.key("h")
        for hide in (hide_by_key, lambda: click(mouse, *eye)):
            for later in (0, 0.2, 0.4, 0.6):
                mouse.move(WIDTH // 2, 120)
                hide()
                time.sleep(later)
                click(mouse, *eye)
                if is_hidden():
                    fail(f"a click is lost, {later} s after what changed the picture")
    mouse.move(WIDTH - 1, HEIGHT - 1)


@scene
def textures_dark(binary, folder, home, environment, mouse):
    textures(binary, folder, home, environment, mouse)


@scene
def scripts_dark(binary, folder, home, environment, mouse):
    scripts(binary, folder, home, environment, mouse)


@scene
def scripts_light(binary, folder, home, environment, mouse):
    with light(home):
        scripts(binary, folder, home, environment, mouse, "-light")


@scene
def behind_dark(binary, folder, home, environment, mouse):
    behind(binary, folder, home, environment, mouse)


@scene
def behind_light(binary, folder, home, environment, mouse):
    with light(home):
        behind(binary, folder, home, environment, mouse, "-light")


@scene
def files_dark(binary, folder, home, environment, mouse):
    files(binary, folder, home, environment, mouse)


@scene
def files_light(binary, folder, home, environment, mouse):
    with light(home):
        files(binary, folder, home, environment, mouse, "-light")


@scene
def exports_dark(binary, folder, home, environment, mouse):
    exports(binary, folder, home, environment, mouse)


@scene
def exports_light(binary, folder, home, environment, mouse):
    with light(home):
        exports(binary, folder, home, environment, mouse, "-light")


@scene
def settings_dark(binary, folder, home, environment, mouse):
    settings(binary, folder, home, environment, mouse)


@scene
def settings_light(binary, folder, home, environment, mouse):
    with light(home):
        settings(binary, folder, home, environment, mouse, "-light")


@scene
def play_dark(binary, folder, home, environment, mouse):
    play(binary, folder, home, environment, mouse)


@scene
def play_light(binary, folder, home, environment, mouse):
    with light(home):
        play(binary, folder, home, environment, mouse, "-light")


@scene
def movements_dark(binary, folder, home, environment, mouse):
    movements(binary, folder, home, environment, mouse)


@scene
def movements_light(binary, folder, home, environment, mouse):
    with light(home):
        movements(binary, folder, home, environment, mouse, "-light")


@scene
def pieces_dark(binary, folder, home, environment, mouse):
    pieces(binary, folder, home, environment, mouse)


@scene
def pieces_light(binary, folder, home, environment, mouse):
    with light(home):
        pieces(binary, folder, home, environment, mouse, "-light")


@scene
def fixings_dark(binary, folder, home, environment, mouse):
    fixings(binary, folder, home, environment, mouse)


@scene
def fixings_light(binary, folder, home, environment, mouse):
    with light(home):
        fixings(binary, folder, home, environment, mouse, "-light")


@scene
def shapes_dark(binary, folder, home, environment, mouse):
    shapes(binary, folder, home, environment, mouse)


@scene
def shapes_light(binary, folder, home, environment, mouse):
    with light(home):
        shapes(binary, folder, home, environment, mouse, "-light")


@scene
def inscribed_dark(binary, folder, home, environment, mouse):
    inscribed(binary, folder, home, environment, mouse)


@scene
def inscribed_light(binary, folder, home, environment, mouse):
    with light(home):
        inscribed(binary, folder, home, environment, mouse, "-light")


@scene
def compared_dark(binary, folder, home, environment, mouse):
    compared(binary, folder, home, environment, mouse)


@scene
def compared_light(binary, folder, home, environment, mouse):
    with light(home):
        compared(binary, folder, home, environment, mouse, "-light")


@scene
def references_dark(binary, folder, home, environment, mouse):
    references(binary, folder, home, environment, mouse)


@scene
def references_light(binary, folder, home, environment, mouse):
    with light(home):
        references(binary, folder, home, environment, mouse, "-light")


@scene
def inside_dark(binary, folder, home, environment, mouse):
    inside(binary, folder, home, environment, mouse)


@scene
def inside_light(binary, folder, home, environment, mouse):
    with light(home):
        inside(binary, folder, home, environment, mouse, "-light")


@scene
def pixels_dark(binary, folder, home, environment, mouse):
    pixels(binary, folder, home, environment, mouse)


@scene
def pixels_light(binary, folder, home, environment, mouse):
    with light(home):
        pixels(binary, folder, home, environment, mouse, "-light")


@scene
def sizing_dark(binary, folder, home, environment, mouse):
    sizing(binary, folder, home, environment, mouse)


@scene
def sizing_light(binary, folder, home, environment, mouse):
    with light(home):
        sizing(binary, folder, home, environment, mouse, "-light")


@scene
def sizes_at_once_dark(binary, folder, home, environment, mouse):
    sizes_at_once(binary, folder, home, environment, mouse)


@scene
def sizes_at_once_light(binary, folder, home, environment, mouse):
    with light(home):
        sizes_at_once(binary, folder, home, environment, mouse, "-light")


@scene
def eyes_dark(binary, folder, home, environment, mouse):
    eyes(binary, folder, home, environment, mouse)


@scene
def eyes_light(binary, folder, home, environment, mouse):
    with light(home):
        eyes(binary, folder, home, environment, mouse, "-light")


@scene
def script_side_dark(binary, folder, home, environment, mouse):
    script_side(binary, folder, home, environment, mouse)


@scene
def script_side_light(binary, folder, home, environment, mouse):
    with light(home):
        script_side(binary, folder, home, environment, mouse, "-light")


@scene
def typing_dark(binary, folder, home, environment, mouse):
    typing(binary, folder, home, environment, mouse)


@scene
def typing_light(binary, folder, home, environment, mouse):
    with light(home):
        typing(binary, folder, home, environment, mouse, "-light")


@scene
def wrong_dark(binary, folder, home, environment, mouse):
    wrong(binary, folder, home, environment, mouse)


@scene
def wrong_light(binary, folder, home, environment, mouse):
    with light(home):
        wrong(binary, folder, home, environment, mouse, "-light")


@scene
def lines_dark(binary, folder, home, environment, mouse):
    lines(binary, folder, home, environment, mouse)


@scene
def lines_light(binary, folder, home, environment, mouse):
    with light(home):
        lines(binary, folder, home, environment, mouse, "-light")


@scene
def new_script_dark(binary, folder, home, environment, mouse):
    new_script(binary, folder, home, environment, mouse)


@scene
def new_script_light(binary, folder, home, environment, mouse):
    with light(home):
        new_script(binary, folder, home, environment, mouse, "-light")


@scene
def same_dark(binary, folder, home, environment, mouse):
    same(binary, folder, home, environment, mouse)


@scene
def same_light(binary, folder, home, environment, mouse):
    with light(home):
        same(binary, folder, home, environment, mouse, "-light")


@scene
def made_of_dark(binary, folder, home, environment, mouse):
    made_of(binary, folder, home, environment, mouse)


@scene
def made_of_light(binary, folder, home, environment, mouse):
    with light(home):
        made_of(binary, folder, home, environment, mouse, "-light")


@scene
def occurrence_around_dark(binary, folder, home, environment, mouse):
    occurrence_around(binary, folder, home, environment, mouse)


@scene
def occurrence_around_light(binary, folder, home, environment, mouse):
    with light(home):
        occurrence_around(binary, folder, home, environment, mouse, "-light")


@scene
def placing_dark(binary, folder, home, environment, mouse):
    placing(binary, folder, home, environment, mouse)


@scene
def placing_light(binary, folder, home, environment, mouse):
    with light(home):
        placing(binary, folder, home, environment, mouse, "-light")


@scene
def piling_dark(binary, folder, home, environment, mouse):
    piling(binary, folder, home, environment, mouse)


@scene
def piling_light(binary, folder, home, environment, mouse):
    with light(home):
        piling(binary, folder, home, environment, mouse, "-light")


@scene
def met_dark(binary, folder, home, environment, mouse):
    met(binary, folder, home, environment, mouse)


@scene
def met_light(binary, folder, home, environment, mouse):
    with light(home):
        met(binary, folder, home, environment, mouse, "-light")


@scene
def objects_dark(binary, folder, home, environment, mouse):
    objects(binary, folder, home, environment, mouse)


@scene
def objects_light(binary, folder, home, environment, mouse):
    with light(home):
        objects(binary, folder, home, environment, mouse, "-light")


@scene
def points_dark(binary, folder, home, environment, mouse):
    points(binary, folder, home, environment, mouse)


@scene
def points_light(binary, folder, home, environment, mouse):
    with light(home):
        points(binary, folder, home, environment, mouse, "-light")


@scene
def volumes_dark(binary, folder, home, environment, mouse):
    volumes(binary, folder, home, environment, mouse)


@scene
def volumes_light(binary, folder, home, environment, mouse):
    with light(home):
        volumes(binary, folder, home, environment, mouse, "-light")


@scene
def alone_dark(binary, folder, home, environment, mouse):
    alone(binary, folder, home, environment, mouse)


@scene
def alone_light(binary, folder, home, environment, mouse):
    with light(home):
        alone(binary, folder, home, environment, mouse, "-light")


@scene
def findings_dark(binary, folder, home, environment, mouse):
    findings(binary, folder, home, environment, mouse)


@scene
def findings_light(binary, folder, home, environment, mouse):
    with light(home):
        findings(binary, folder, home, environment, mouse, "-light")


@scene
def checks_dark(binary, folder, home, environment, mouse):
    checks(binary, folder, home, environment, mouse)


@scene
def checks_light(binary, folder, home, environment, mouse):
    with light(home):
        checks(binary, folder, home, environment, mouse, "-light")


@scene
def engine_dark(binary, folder, home, environment, mouse):
    engine(binary, folder, home, environment, mouse)


@scene
def engine_light(binary, folder, home, environment, mouse):
    with light(home):
        engine(binary, folder, home, environment, mouse, "-light")


@scene
def limits_dark(binary, folder, home, environment, mouse):
    limits(binary, folder, home, environment, mouse)


@scene
def limits_light(binary, folder, home, environment, mouse):
    with light(home):
        limits(binary, folder, home, environment, mouse, "-light")


@scene
def lost_text_dark(binary, folder, home, environment, mouse):
    lost_text(binary, folder, home, environment, mouse)


@scene
def lost_text_light(binary, folder, home, environment, mouse):
    with light(home):
        lost_text(binary, folder, home, environment, mouse, "-light")


@scene
def thousands(binary, folder, home, environment, mouse):
    slow = pathlib.Path(home, "thousands")
    slow.mkdir()
    bookcase(slow / "bookcase.gltf", 30, 100)
    with Kassets(binary, folder, environment, slow) as window:
        window.model("thousands")
        click(mouse, COLUMN + (WIDTH - COLUMN) // 2, 420)
        print(f"a click among 3000 parts: {outlined(window):.1f} s")
        window.shot("thousands-part")
        window.is_idle()


@scene
def long_folders_dark(binary, folder, home, environment, mouse):
    long_folders(binary, folder, home, environment)


@scene
def sizes_can(binary, folder, home, environment, mouse):
    # A box under 50 cm, which stands beside a can.
    small = pathlib.Path(home, "small")
    small.mkdir()
    box(small / "box.gltf", 0.24, 0.16, 0.12)
    with Kassets(binary, folder, environment, small) as window:
        window.model("small")
        window.key("s")
        window.shot("sizes-can")


@scene
def list_and_grid(binary, folder, home, environment, mouse):
    # A list with its pictures, then the grid of the same models.
    many = pathlib.Path(home, "many")
    shelf(many)
    with Kassets(binary, folder, environment, many) as window:
        listed = window.shot("list-pictures")
        # The first model, held over the second category, then let go where nothing takes it.
        carry(mouse, (CATEGORIES + 100, 141), (80, 195))
        window.shot("carried")
        mouse.move(900, 500)
        mouse.left(0)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot("carried-back")
        if (many / "kassets.toml").exists():
            fail("a model let go over the picture is in another category")
        window.key("g")
        grid = window.shot("grid")
        window.is_idle()
        # Where the list stops, there are now other models.
        changed = difference(listed, grid, COLUMN + 1)
        print(f"the grid: {changed:.1%} of the rest changed")
        if changed < 0.2:
            fail("the key does not give a grid")
        window.key("Down", "shift")
        window.shot("grid-several")


@scene
def same_name_dark(binary, folder, home, environment, mouse):
    same = pathlib.Path(home, "same")
    twins(same)
    told_apart(binary, folder, environment, mouse, same, "")


@scene
def scale_2(binary, folder, home, environment, mouse):
    # Twice the pixels for each length, as on a dense screen.
    screen(environment, WIDTH * 2, HEIGHT * 2, 2)
    with Kassets(binary, folder, environment, MODELS) as window:
        window.model("scale-2", 2)
        # As many pixels as the screen has: with those of the interface, it would be blurred.
        drawn = window.drawn()
        size = f" {(WIDTH - COLUMN) * 2} x {(HEIGHT - TABS - LINE - BAR) * 2} "
        if not drawn or size not in drawn[-1]:
            fail(f"the model is not drawn in the pixels of the screen,{size}: {drawn[-1:]}")
    screen(environment, WIDTH, HEIGHT, 1)


@scene
def library_light(binary, folder, home, environment, mouse):
    with light(home):
        with Kassets(binary, folder, environment, MODELS, has_panel=True) as window:
            window.model("library-light")
            # Several chosen, in this theme too.
            window.key("End", "shift")
            screen(environment, 1100, 700, 1)
            mouse.move(WIDTH - 1, HEIGHT - 1)
            window.model("library-1100")


@scene
def grid_light(binary, folder, home, environment, mouse):
    many = pathlib.Path(home, "many")
    shelf(many)
    with light(home):
        screen(environment, 1100, 700, 1)
        # The picture has its least width: its views are in a menu.
        with Kassets(binary, folder, environment, many) as window:
            window.key("g")
            window.shot("grid-light-1100")
            named(window, mouse, many)


@scene
def same_name_light(binary, folder, home, environment, mouse):
    same = pathlib.Path(home, "same")
    twins(same)
    with light(home):
        told_apart(binary, folder, environment, mouse, same, "-light")


@scene
def panel_light(binary, folder, home, environment, mouse):
    with light(home):
        panel(binary, folder, home, environment, mouse, "-light")


@scene
def parts_light(binary, folder, home, environment, mouse):
    with light(home):
        parts(binary, folder, home, environment, mouse, "-light")


@scene
def glides_light(binary, folder, home, environment, mouse):
    with light(home):
        glides(binary, folder, home, environment, mouse, "-light")


@scene
def changes_light(binary, folder, home, environment, mouse):
    with light(home):
        changes(binary, folder, home, environment, mouse, "-light")


@scene
def history_light(binary, folder, home, environment, mouse):
    with light(home):
        history(binary, folder, home, environment, mouse, "-light")


@scene
def kept_light(binary, folder, home, environment, mouse):
    with light(home):
        kept(binary, folder, home, environment, mouse, "-light")


@scene
def variants_light(binary, folder, home, environment, mouse):
    with light(home):
        variants(binary, folder, home, environment, mouse, "-light")


@scene
def both_sides_light(binary, folder, home, environment, mouse):
    with light(home):
        both_sides(binary, folder, home, environment, mouse, "-light")


@scene
def library_of_variants_light(binary, folder, home, environment, mouse):
    with light(home):
        library_of_variants(binary, folder, home, environment, mouse, "-light")


@scene
def given_light(binary, folder, home, environment, mouse):
    with light(home):
        given(binary, folder, home, environment, mouse, "-light")


@scene
def textures_light(binary, folder, home, environment, mouse):
    with light(home):
        textures(binary, folder, home, environment, mouse, "-light")


@scene
def long_folders_light(binary, folder, home, environment, mouse):
    with light(home):
        long_folders(binary, folder, home, environment, "-light")


@scene
def broken(binary, folder, home, environment, mouse):
    # What is said of a model that is not whole, then of one that cannot be read.
    broken = pathlib.Path(home, "broken")
    incomplete(broken)
    whole = (MODELS / "demo/chair_simple.glb").read_bytes()
    (broken / "seats").mkdir()
    (broken / "seats/stool.glb").write_bytes(whole[: len(whole) // 2])
    mouse.move(WIDTH - 1, HEIGHT - 1)
    with Kassets(binary, folder, environment, broken) as window:
        until("the plate", 60, window.drawn)
        window.shot("missing")
        window.key("Down")
        window.shot("unreadable")
        window.is_idle()
        window.key("Up")
        # What there is to know about it, in the panel.
        window.key("p")
        window.shot("missing-panel")
        click(mouse, *KNOW)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot("missing-unfolded")


@scene
def gone(binary, folder, home, environment, mouse):
    """Lists the folders that were opened, and chooses one that goes away meanwhile."""
    state = pathlib.Path(home, "kassets/state.toml")
    (state.parent / "folders").mkdir(parents=True)
    opened = [pathlib.Path(home, name) for name in ["garden", "street", "workshop"]]
    for number, path in enumerate(opened):
        path.mkdir()
        kept = state.parent / f"folders/{number:016x}.toml"
        kept.write_text(f"folder = {json.dumps(str(path))}\n")
        os.utime(kept, (number, number))
    state.write_text(f"last_folder = {json.dumps(str(opened[-1]))}\n")
    mouse.move(WIDTH - 1, HEIGHT - 1)
    with Kassets(binary, folder, environment, is_again=True) as window:
        window.shot("recent")
        window.key("Down")
        window.shot("recent-second")
        opened[1].rmdir()
        window.key("Return")
        window.shot("gone")


@scene
def a_killed_window_comes_back_as_it_was(binary, folder, home, environment, mouse):
    """Turns a model in its tab, and kills the window a second after the last key."""
    opened = pathlib.Path(home, "killed")
    opened.mkdir()
    box(opened / "post.gltf", 0.3, 1.2, 0.3)
    box(opened / "stool.gltf", 1.0, 0.5, 0.3)
    with Kassets(binary, folder, environment, opened) as window:
        window.model("killed-first")
        window.key("Down")
        window.key("Return")
        window.key("Right")
        turned = window.model("killed-turned")
        # Half a second goes by after the key, for a slow machine to see it.
        window.key("Right")
        time.sleep(1)
        window.crash()
    with Kassets(binary, folder, environment, opened, is_again=True) as window:
        until("the model of the tab", 60, window.drawn)
        again = window.shot("killed-again")
        changed = difference(turned, again, 0)
        print(f"the last key: {changed:.1%} of the picture changed")
        if changed < 0.01:
            fail("what was done a second before is lost")
        window.key("Left")
        changed = difference(turned, window.shot("killed-back"), 0)
        print(f"taken back: {changed:.1%} of the picture changed")
        if changed > 0.01:
            fail("the window does not come back as it was")


@contextmanager
def small_disk(place):
    """A disk of its own, of 256 KB, for who runs this."""
    place.mkdir(exist_ok=True)
    options = f"size=256k,mode=0700,uid={os.getuid()},gid={os.getgid()}"
    mount = ["sudo", "mount", "-t", "tmpfs", "-o", options, "tmpfs", str(place)]
    subprocess.check_call(mount)
    try:
        yield
    finally:
        subprocess.check_call(["sudo", "umount", "-l", str(place)])


def fill(file):
    """Writes until there is no room left."""
    with open(file, "wb", buffering=0) as filler:
        try:
            while True:
                filler.write(bytes(4096))
        except OSError as error:
            print(f"the disk is full: {error}")


@scene
def a_full_disk_keeps_the_trial_and_the_file(binary, folder, home, environment, mouse):
    """Tries the metal of a part once more while the disk is full, then makes room."""
    opened = models_with_parts(home)
    metal = HEIGHT - BAR - FOOT - 27
    # What is kept for the user is there, and nothing else.
    disk = pathlib.Path(home, "kassets")

    def trial():
        files = {file.name: file.read_bytes() for file in (disk / "trials").glob("*.toml")}
        return files or None

    with small_disk(disk), Kassets(binary, folder, environment, opened) as window:
        window.model("full-first")
        # The chair, in the library.
        click(mouse, COLUMN - 150, 182)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.model("full-chair")
        window.key("p")
        window.shot("full-panel")
        click(mouse, (COLUMN + WIDTH - PANEL) // 2, 440)
        window.shot("full-part")
        click(mouse, WIDTH - PANEL + 160, metal)
        before = until("the trial on the disk", 20, trial)
        # The rest of what is kept has a moment to be written too.
        time.sleep(3)
        fill(disk / "filler")
        click(mouse, WIDTH - PANEL + 130, metal)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        time.sleep(3)
        window.glance("full-said")
        window.ticks()
        if trial() != before:
            fail("the file is not the one that was there")
        beside = [file.name for file in (disk / "trials").iterdir() if file.name != ".lock"]
        if len(beside) != 1:
            fail(f"something is left beside: {beside}")
        (disk / "filler").unlink()
        # No hand does anything: it is tried again by itself, a minute later at most.
        until("the trial, once there is room", 90, lambda: trial() != before)
        window.shot("full-after")


def long_folders(binary, folder, home, environment, theme=""):
    """Two models of the same name, in long folders that differ at their end only."""
    opened = pathlib.Path(home, "long-folders")
    if not opened.exists():
        for end in ["summer", "winter"]:
            path = opened / f"sets/furniture_of_the_old_workshop_by_the_river_{end}/chair.gltf"
            path.parent.mkdir(parents=True)
            box(path, 0.5, 0.8, 0.5)
    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"long-folders{theme}")
        window.find("chair river")
        window.glance(f"long-folders-search{theme}")


def carry(mouse, start, end, wide=WIDTH, high=HEIGHT):
    """Takes what is at a place of the screen, of this size, to another, and holds it there."""

    def move(x, y):
        mouse.move(round(x * WIDTH / wide), round(y * HEIGHT / high))

    move(*start)
    mouse.left(1)
    steps = 12
    for step in range(1, steps + 1):
        there = zip(start, end)
        move(*(at + (to - at) * step / steps for at, to in there))
    # What is under the pointer moves while the place for a new category comes.
    time.sleep(1)
    move(end[0] + 2, end[1])


def named(window, mouse, folder):
    """Drops a model where a new category is made, and types its name, at the smallest size."""
    # One keyboard for all: a window whose keyboard goes away leaves the field.
    words = ["wtype", "-s", "4000", "Boxes", "-s", "4000", "-k", "Return", "-s", "3000"]
    keyboard = subprocess.Popen(words, env=window.environment)
    time.sleep(1)
    # Under the last row of the column, what an engine gets.
    carry(mouse, (CATEGORIES + 80, 170), (80, 311), 1100, 700)
    mouse.left(0)
    time.sleep(3.5)
    window.glance("naming-light-1100")
    file = folder / "kassets.toml"
    until("the new category", 20, lambda: file.exists() and "Boxes" in file.read_text())
    time.sleep(1)
    window.glance("named-light-1100")
    keyboard.wait()
    mouse.move(WIDTH - 1, HEIGHT - 1)


def told_apart(binary, folder, environment, mouse, opened, theme):
    """Two favourites, one of them not whole, among models of which some have the same name. In the
    list, in the grid, then in the narrowest grid."""
    mouse.move(WIDTH - 1, HEIGHT - 1)
    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"same-first{theme}")
        # The first of the list, then the plate, three further: its textures are not there.
        window.key("f")
        for _ in range(3):
            window.key("Down")
            # A key is lost while the picture before is still drawn.
            window.model(f"same-first{theme}")
        window.key("f")
        window.shot(f"favourites-list{theme}")
        window.key("g")
        window.shot(f"same-name-grid{theme}")
        # The line between the grid and the picture, dragged to where the grid is at its narrowest.
        # A grid keeps a third of the window to the picture until it is moved.
        room = WIDTH - CATEGORIES
        line = CATEGORIES + int(room - 1 - room * 0.32)
        carry(mouse, (line, HEIGHT // 2), (CATEGORIES + 405, HEIGHT // 2))
        mouse.left(0)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"same-name-narrow{theme}")


def click(mouse, x, y):
    mouse.move(x, y)
    mouse.left(1)
    mouse.left(0)


def outlined(window):
    """How long the picture with the outline takes to come after a click."""
    drawn, start = len(window.drawn()), time.monotonic()
    until("the outline", 60, lambda: len(window.drawn()) > drawn)
    return time.monotonic() - start


def models_with_parts(home):
    opened = pathlib.Path(home, "parts")
    opened.mkdir()
    (opened / "chair.glb").write_bytes((MODELS / "demo/chair.glb").read_bytes())
    bookcase(opened / "bookcase_with_a_long_name_01.gltf", 5, 40)
    return opened


def panel(binary, folder, home, environment, mouse, theme=""):
    """The panel at the first start, closed by its button, at the next start, then for a part."""
    opened = models_with_parts(home)
    place = WIDTH - PANEL + 1
    mouse.move(WIDTH - 1, HEIGHT - 1)

    def turn(wide=WIDTH, high=HEIGHT):
        # The false mouse counts in shares of the screen.
        click(mouse, (wide - TURNS) * WIDTH // wide, (TABS + LINE // 2) * HEIGHT // high)
        mouse.move(WIDTH - 1, HEIGHT - 1)

    with Kassets(binary, folder, environment, opened, has_panel=True) as window:
        there = window.model(f"panel-start{theme}")
        window.is_idle()
        turn()
        closed = window.shot(f"panel-closed{theme}")
        changed = difference(there, closed, place)
        print(f"the panel that is closed: {changed:.1%} of its place changed")
        if changed < 0.5:
            fail("the panel is not there from the start, or its button does not close it")
        # It comes with a part, and goes with it.
        click(mouse, COLUMN + (WIDTH - COLUMN) // 2, 420)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        if difference(closed, window.shot(f"panel-part{theme}"), place) < 0.5:
            fail("a part that is chosen does not bring the panel")
        window.key("Escape")
        if difference(closed, window.shot(f"panel-part-left{theme}"), COLUMN + 1) > 0.01:
            fail("the panel does not go away with the part")
    with Kassets(binary, folder, environment, opened, is_again=True) as window:
        if difference(closed, window.model(f"panel-again{theme}"), COLUMN + 1) > 0.01:
            fail("the panel that was closed is there again at the next start")
        turn()
        window.shot(f"panel-open{theme}")
        # Not enough would be left to the model: it only comes when it is asked for.
        screen(environment, 1100, 700, 1)
        window.shot(f"panel-1100{theme}")
        turn(1100, 700)
        window.shot(f"panel-1100-open{theme}")
        window.key("Return")
        window.shot(f"panel-1100-tab{theme}")
        window.is_idle()
        screen(environment, WIDTH, HEIGHT, 1)


def parts(binary, folder, home, environment, mouse, theme=""):
    """Chooses parts by clicks, beside the list and in a tab, then a hidden one by a search."""
    opened = models_with_parts(home)
    mouse.move(WIDTH - 1, HEIGHT - 1)
    with Kassets(binary, folder, environment, opened) as window:
        # The bookcase comes first, then the chair.
        for name, words in [("many", "ledger"), ("part", "gas lift")]:
            if name == "part":
                # On its row, under the one of the bookcase.
                click(mouse, COLUMN - 150, 182)
                mouse.move(WIDTH - 1, HEIGHT - 1)
            window.model(f"{name}-closed{theme}")
            window.key("Return")
            before = window.shot(f"{name}-tab{theme}")
            click(mouse, WIDTH // 2, 420)
            print(f"a click on {name}: {outlined(window):.1f} s")
            after = window.shot(f"{name}{theme}")
            changed = difference(before, after, WIDTH - PANEL + 1)
            print(f"the panel: {changed:.1%} of its place changed")
            if changed < 0.5:
                fail("the click does not bring the panel of the parts")
            click(mouse, WIDTH // 2, 420)
            window.shot(f"{name}-holder{theme}")
            window.is_idle()

            def typed(*keys):
                subprocess.check_call(["wtype", "-s", "500", *keys, "-s", "500"], env=environment)

            # The arrow of the mouse is another picture too: only what is typed counts.
            click(mouse, WIDTH - PANEL + 200, TABS + LINE + HEAD // 2)
            window.is_drawn()
            window.comes(f"{name}-search{theme}", lambda: typed(words))
            typed("-k", "Down")
            window.shot(f"{name}-hidden{theme}")
            typed("zz")
            window.shot(f"{name}-nothing{theme}")
            click(mouse, WIDTH - TURNS, TABS + LINE // 2)
            mouse.move(WIDTH - 1, HEIGHT - 1)
            # A key is lost while a picture is still drawn.
            window.shot(f"{name}-away{theme}")
            # The keys are those of the picture again.
            window.key("p")
            window.shot(f"{name}-open{theme}")
            window.key("p")
            window.shot(f"{name}-away{theme}")
            window.key("w", "ctrl")
            window.shot(f"{name}-back{theme}")
        # Beside the list, then in the smallest window.
        click(mouse, COLUMN + (WIDTH - COLUMN) // 2, 420)
        window.shot(f"part-library{theme}")
        screen(environment, 1100, 700, 1)
        window.shot(f"part-1100{theme}")
        # As on a dense screen: the outline is as thick for the eye.
        screen(environment, WIDTH * 2, HEIGHT * 2, 2)
        window.shot(f"part-scale-2{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
    mouse.move(WIDTH - 1, HEIGHT - 1)


def glides(binary, folder, home, environment, mouse, theme=""):
    """The chair glides beside the panel when it would be cut, and comes back once it is closed."""
    opened = models_with_parts(home)
    mouse.move(WIDTH - 1, HEIGHT - 1)
    with Kassets(binary, folder, environment, opened) as window:

        def turn(name, wide, high, left):
            """Chooses a part in the middle of a picture that starts at `left`, then closes."""

            def point(x, y):
                # The false mouse counts in shares of the screen.
                click(mouse, x * WIDTH // wide, y * HEIGHT // high)
                mouse.move(WIDTH - 1, HEIGHT - 1)

            before = window.shot(f"glide-{name}-before{theme}")
            point(left + (wide - left) // 2, high // 2 + 20)
            window.shot(f"glide-{name}{theme}")
            window.is_idle()
            if difference(before, window.shot(f"glide-{name}{theme}"), wide - PANEL + 1) < 0.5:
                fail(f"{name}: the click does not bring the panel of the parts")
            point(wide - TURNS, TABS + LINE // 2)
            changed = difference(before, window.shot(f"glide-{name}-after{theme}"), left + 1)
            print(f"{name}, without the panel again: {changed:.2%} of the picture changed")
            # The ring of the keyboard may have been around it.
            if changed > 0.01:
                fail(f"{name}: the model does not come back to where it was")

        window.model(f"glide-closed{theme}")
        # The row of the chair, under the one of the bookcase.
        click(mouse, COLUMN - 150, 182)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.model(f"glide-chair{theme}")
        turn("library", WIDTH, HEIGHT, COLUMN)
        screen(environment, 1100, 700, 1)
        turn("library-1100", 1100, 700, COLUMN)
        # The panel gave the keys to the picture: the list has them again.
        click(mouse, (COLUMN - 150) * WIDTH // 1100, 182 * HEIGHT // 700)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.key("Return")
        turn("tab-1100", 1100, 700, 0)
        screen(environment, WIDTH, HEIGHT, 1)
        turn("tab", WIDTH, HEIGHT, 0)
        # The list from its top: the whole model, with no second row of its name.
        window.key("p")
        window.key("Home")
        window.shot(f"glide-whole{theme}")


def history(binary, folder, home, environment, mouse, theme=""):
    """Takes back what was tried: the arrows, the model as opened while B is held, undo, all of it."""
    _, roughness, tint = (HEIGHT - BAR - FOOT - 27 - 34 * row for row in range(3))
    line = WIDTH - PANEL + 160
    foot = HEIGHT - BAR - FOOT // 2
    with Kassets(binary, folder, environment, models_with_parts(home)) as window:

        def drawn_by(what, act):
            before = len(window.drawn())
            act()
            until(f"{what} in the picture", 60, lambda: len(window.drawn()) > before)

        # The chair: the bookcase comes first in the list. A click before the list is read is lost.
        window.model(f"undo-first{theme}")
        click(mouse, COLUMN - 150, 182)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.model(f"undo-closed{theme}")
        window.key("Return")
        window.shot(f"undo-tab{theme}")
        drawn_by("the outline", lambda: click(mouse, WIDTH // 2, 420))
        # A click is lost while the controls still come.
        window.shot(f"undo-chosen{theme}")
        click(mouse, line, tint)
        window.shot(f"undo-colour{theme}")
        drawn_by("the tint", lambda: click(mouse, WIDTH - 90, tint - 114))
        window.key("Escape")
        window.shot(f"undo-folded{theme}")
        drawn_by("the roughness", lambda: click(mouse, line, roughness))
        window.leave_line(mouse)
        changed = window.shot(f"undo-arrows{theme}")
        # What counts the changed parts lists them.
        mouse.move(WIDTH - 175, foot)
        window.shot(f"undo-unkept{theme}")
        mouse.move(WIDTH // 2, 120)
        # The key stays down while the picture is taken.
        words = ["wtype", "-s", "500", "-P", "b", "-s", "15000", "-p", "b", "-s", "500"]
        keyboard = subprocess.Popen(words, env=environment)
        time.sleep(3)
        before = window.shot(f"undo-before{theme}")
        keyboard.wait()
        share = difference(changed, before, COLUMN + 1)
        print(f"as opened: {share:.1%} of the picture changed")
        if share == 0:
            fail("the key does not show the model as it was opened")
        drawn_by("the step taken back", lambda: window.key("z", "ctrl"))
        window.shot(f"undo-undone{theme}")
        # The third button of the foot.
        drawn_by("all as opened", lambda: click(mouse, WIDTH - PANEL + 83, foot))
        mouse.move(WIDTH // 2, 120)
        window.shot(f"undo-all{theme}")
        # The first one.
        drawn_by("all of it back", lambda: click(mouse, WIDTH - PANEL + 23, foot))
        mouse.move(WIDTH // 2, 120)
        screen(environment, 1100, 700, 1)
        window.shot(f"undo-1100{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        # The seat, folded by its chevron, says that a part in it is changed.
        window.shot(f"undo-wide{theme}")
        click(mouse, WIDTH - PANEL + 41, 335)
        mouse.move(WIDTH // 2, 120)
        window.shot(f"undo-holding{theme}")
    mouse.move(WIDTH - 1, HEIGHT - 1)


def with_a_trial_in_its_tab(window, mouse, home, name):
    """Tries the metal of a part of the chair, which gives it a tab, and shows that tab."""
    window.model(f"{name}-first")
    click(mouse, COLUMN - 150, 182)
    mouse.move(WIDTH - 1, HEIGHT - 1)
    window.model(f"{name}-chair")
    window.key("p")
    window.shot(f"{name}-panel")
    click(mouse, (COLUMN + WIDTH - PANEL) // 2, 440)
    window.shot(f"{name}-part")
    click(mouse, WIDTH - PANEL + 160, HEIGHT - BAR - FOOT - 27)
    trials = pathlib.Path(home, "kassets/trials")
    until("the trial on the disk", 20, lambda: list(trials.glob("*.toml")))
    # On its name, after the tab of the library.
    click(mouse, 90, TABS // 2)
    mouse.move(WIDTH - 1, HEIGHT - 1)
    return window.model(f"{name}-tab")


def kept(binary, folder, home, environment, mouse, theme=""):
    """Tries the metal of a part, kills the window, finds it again, then closes its tab."""
    opened = models_with_parts(home)
    chair = opened / "chair.glb"
    metal = HEIGHT - BAR - FOOT - 27
    trials = pathlib.Path(home, "kassets/trials")
    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"kept-first{theme}")
        click(mouse, COLUMN - 150, 182)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        as_opened = window.model(f"kept-closed{theme}")
        # In the library: the model has no tab yet.
        window.key("p")
        # The model glides beside the panel.
        window.shot(f"kept-panel{theme}")
        click(mouse, (COLUMN + WIDTH - PANEL) // 2, 440)
        window.shot(f"kept-part{theme}")
        click(mouse, WIDTH - PANEL + 160, metal)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"kept-dot{theme}")
        until("the trial on the disk", 20, lambda: list(trials.glob("*.toml")))
        # What is said of the folder is written a moment after it.
        # The panel goes as it was, for the two pictures to be of the same thing.
        window.key("p")
        window.shot(f"kept-part-away{theme}")
        time.sleep(3)
        window.crash()
    with Kassets(binary, folder, environment, opened, is_again=True) as window:
        again = window.model(f"kept-back{theme}")
        share = difference(as_opened, again, COLUMN + 1)
        print(f"after a crash: {share:.1%} of the picture is not as opened")
        if share == 0:
            fail("what was tried is lost")
        window.key("Return")
        window.model(f"kept-tab{theme}")
        # The same chair under another name: none of its parts is there any more.
        whole = chair.read_bytes()
        before = len(window.drawn())
        chair.write_bytes(whole.replace(b'"chair"', b'"stool"'))
        until("the other chair", 60, lambda: len(window.drawn()) > before)
        click(mouse, 100, TABS + LINE + 30)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"kept-waits{theme}")
        before = len(window.drawn())
        chair.write_bytes(whole)
        until("the chair again", 60, lambda: len(window.drawn()) > before)
        window.key("w", "ctrl")
        time.sleep(5)
        window.glance(f"kept-question{theme}")
        screen(environment, 1100, 700, 1)
        time.sleep(3)
        window.glance(f"kept-question-1100{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        window.leaves()
        time.sleep(1)
        window.glance(f"kept-left-said{theme}")
        # The library as it was before the tab, once the message is gone too, after eight seconds: neither
        # the question nor the tab is there.
        until(
            "the library without the question nor the tab",
            60,
            lambda: difference(again, window.shot(f"kept-left{theme}"), COLUMN + 1) <= 0.02,
        )
        if not list(trials.glob("*.toml")):
            fail("the trial went away with its tab")


def variants(binary, folder, home, environment, mouse, theme=""):
    """Keeps what is tried on a chair as two variants, wears them from their list, takes one back. Its tab is
    closed with something else tried on it, and comes back."""
    opened = models_with_parts(home)
    files = opened / "kassets/variants"
    metal, roughness, tint = (HEIGHT - BAR - FOOT - 27 - 34 * row for row in range(3))
    line, foot = WIDTH - PANEL + 160, HEIGHT - BAR - FOOT // 2
    # The name over the view, at the left of the category, and the rows of its list.
    pill, over = WIDTH - 300, TABS + LINE // 2
    rows = [TABS + LINE + 22 + 46 * row for row in range(3)]
    until_kept = lambda count: until(
        f"{count} variants", 20, lambda: len(list(files.glob("*.toml"))) == count
    )

    with Kassets(binary, folder, environment, opened) as window:

        def drawn_by(what, act):
            before = len(window.drawn())
            act()
            until(f"{what} in the picture", 60, lambda: len(window.drawn()) > before)

        window.model(f"variant-first{theme}")
        click(mouse, COLUMN - 150, 182)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.model(f"variant-closed{theme}")
        window.key("Return")
        window.shot(f"variant-tab{theme}")
        drawn_by("the outline", lambda: click(mouse, WIDTH // 2, 420))
        window.shot(f"variant-nothing{theme}")
        click(mouse, line, tint)
        window.shot(f"variant-colour{theme}")
        drawn_by("the tint", lambda: click(mouse, WIDTH - 90, tint - 114))
        window.key("Escape")
        mouse.move(WIDTH // 2, 120)
        window.shot(f"variant-trying{theme}")
        if (opened / "kassets").exists():
            fail("something is in the project before it was asked for")

        names = lambda: window.names(["ctrl"], "Blue seat", "-s", "500").wait()
        window.comes(f"variant-naming{theme}", names)
        window.key("Return")
        until_kept(1)
        time.sleep(1)
        window.glance(f"variant-kept{theme}")
        # The message is over the sliders, for four seconds.
        time.sleep(5)

        drawn_by("the metal", lambda: click(mouse, line, metal))
        window.leave_line(mouse)
        window.shot(f"variant-changed{theme}")
        window.names(["ctrl", "shift"], "Metal seat", "-s", "500", "-k", "Return", "-s", "500").wait()
        until_kept(2)
        time.sleep(5)
        drawn_by("the roughness", lambda: click(mouse, line, roughness))
        window.leave_line(mouse)
        worn = window.shot(f"variant-second{theme}")

        click(mouse, pill, over)
        # The small pictures are made meanwhile, one after the other, and the processor draws them.
        window.shot(f"variant-list{theme}")
        drawn_by("the variant pointed at", lambda: mouse.move(pill - 100, rows[1]))
        time.sleep(2)
        window.glance(f"variant-pointed{theme}")
        drawn_by("the variant that is left", lambda: window.key("Escape"))
        mouse.move(WIDTH // 2, 120)
        again = window.shot(f"variant-left{theme}")
        share = difference(worn, again, COLUMN + 1)
        print(f"after the list: {share:.1%} of the picture changed")
        if share > 0:
            fail("what is only pointed at leaves something behind")

        # Over it, by the button, then taken back.
        before = {path: path.read_bytes() for path in files.glob("*.toml")}
        now = lambda: {path: path.read_bytes() for path in files.glob("*.toml")}
        click(mouse, WIDTH - 35, foot)
        until("the variant that is written over", 20, lambda: now() != before)
        time.sleep(1)
        window.key("z", "ctrl")
        until("the variant as it was", 20, lambda: now() == before)
        window.shot(f"variant-undone{theme}")
        window.is_idle()

        screen(environment, 1100, 700, 1)
        window.shot(f"variant-1100{theme}")
        # The false mouse counts in shares of the screen.
        click(mouse, (pill - WIDTH + 1100) * WIDTH // 1100, over * HEIGHT // 700)
        time.sleep(3)
        window.glance(f"variant-1100-list{theme}")
        window.key("Escape")
        # The list that is left may still be there.
        window.is_drawn()
        names = lambda: window.names(["ctrl", "shift"], "blue seat", "-s", "500").wait()
        window.comes(f"variant-1100-replace{theme}", names)
        window.key("Escape")
        screen(environment, WIDTH, HEIGHT, 1)
        window.shot(f"variant-wide{theme}")

        # Something is tried on the model too: its tab asks for both.
        click(mouse, pill, over)
        time.sleep(3)
        drawn_by("the model as it was opened", lambda: click(mouse, pill - 100, rows[0]))
        mouse.move(WIDTH // 2, 120)
        window.shot(f"closing-opened{theme}")
        drawn_by("the metal of the model", lambda: click(mouse, line, metal))
        window.leave_line(mouse)
        window.shot(f"closing-tried{theme}")
        window.key("w", "ctrl")
        # The pictures are made one after the other.
        window.shot(f"closing-question{theme}")
        screen(environment, 1100, 700, 1)
        time.sleep(3)
        window.glance(f"closing-question-1100{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        command = ["wtype", "-s", "500", "Red seat", "-s", "5000", "-k", "Return", "-s", "500"]
        keyboard = subprocess.Popen(command, env=environment)
        time.sleep(3)
        window.glance(f"closing-named{theme}")
        keyboard.wait()
        until_kept(3)
        time.sleep(1)
        window.glance(f"closing-kept{theme}")
        window.key("z", "ctrl")
        until_kept(2)
        window.model(f"closing-back{theme}")
    mouse.move(WIDTH - 1, HEIGHT - 1)


def both_sides(binary, folder, home, environment, mouse, theme=""):
    """Something else writes a variant on which something is tried, then takes it away."""
    opened = models_with_parts(home)
    files = opened / "kassets/variants"
    metal, tint = (HEIGHT - BAR - FOOT - 27 - 34 * row for row in (0, 2))
    line = WIDTH - PANEL + 160
    all_of_them = lambda: list(files.glob("*.toml"))

    def another_paints(file, colour):
        text = re.sub(r'tint = "#\w+"', f'tint = "{colour}"', file.read_text())
        file.write_text(text)

    with Kassets(binary, folder, environment, opened) as window:

        def drawn_by(what, act):
            before = len(window.drawn())
            act()
            until(f"{what} in the picture", 60, lambda: len(window.drawn()) > before)

        window.model(f"both-first{theme}")
        click(mouse, COLUMN - 150, 182)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.model(f"both-closed{theme}")
        window.key("Return")
        drawn_by("the outline", lambda: click(mouse, WIDTH // 2, 420))
        window.shot(f"both-part{theme}")
        click(mouse, line, tint)
        window.shot(f"both-colour{theme}")
        drawn_by("the tint", lambda: click(mouse, WIDTH - 90, tint - 114))
        window.key("Escape")
        mouse.move(WIDTH // 2, 120)
        window.names(["ctrl"], "Blue seat", "-s", "500", "-k", "Return", "-s", "500").wait()
        until("a variant", 20, all_of_them)
        # The message is over the sliders, for four seconds.
        time.sleep(5)
        [file] = all_of_them()

        # Nothing is tried on it: it is worn at once.
        drawn_by("the colour of another", lambda: another_paints(file, "#2f7a4c"))
        mouse.move(WIDTH // 2, 120)
        window.shot(f"both-worn{theme}")

        drawn_by("the metal", lambda: click(mouse, line, metal))
        window.leave_line(mouse)
        tried = window.shot(f"both-tried{theme}")
        another_paints(file, "#a03030")
        window.changed(f"both-asked{theme}", tried, 0)
        window.is_idle()
        screen(environment, 1100, 700, 1)
        window.shot(f"both-asked-1100{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        window.shot(f"both-wide{theme}")

        drawn_by("theirs", lambda: click(mouse, 310, TABS + LINE + 38))
        mouse.move(WIDTH // 2, 120)
        window.shot(f"both-taken{theme}")
        drawn_by("mine", lambda: window.key("z", "ctrl"))
        window.shot(f"both-back{theme}")

        file.unlink()
        time.sleep(2)
        window.glance(f"both-gone{theme}")
        # The model wears what was tried: nothing of the picture changes but what is said.
        time.sleep(4)
        window.shot(f"both-left{theme}")
    mouse.move(WIDTH - 1, HEIGHT - 1)


def library_of_variants(binary, folder, home, environment, mouse, theme=""):
    """The variants of a folder in the library: their pictures, what is done to them, and the search."""
    opened = models_with_parts(home)
    files = opened / "kassets/variants"
    files.mkdir(parents=True)
    of = {
        "Blue seat": ("chair.glb", "chair/frame/seat", 'tint = "#3f6a8c"'),
        "Metal back": ("chair.glb", "chair/frame/back", "metallic = 1.0\nroughness = 0.2"),
        "Without a seat": ("chair.glb", "chair/frame/seat", "hidden = true"),
    }
    for name, (model, part, is_now) in of.items():
        text = f'version = 1\nname = "{name}"\nmodel = "{model}"\n\n'
        text += f'[[change]]\non = {{ object = "{part}" }}\n{is_now}\n'
        (files / f"{name.lower().replace(' ', '-')}.toml").write_text(text)
    names = lambda: sorted(
        re.search('^name = "(.*)"$', path.read_text(), re.M)[1] for path in files.glob("*.toml")
    )
    # The rows under the name of their model, and the entry over the categories.
    rows = [TABS + 46 + 32 + 23 + 46 * row for row in range(3)]
    entry = TABS + 46 + 28 + 14

    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"library-counts{theme}")
        click(mouse, 80, entry)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        # Their pictures are made one after the other.
        window.shot(f"library-variants{theme}")
        click(mouse, CATEGORIES + 100, rows[0])
        mouse.move(WIDTH - 1, HEIGHT - 1)
        blue = window.shot(f"library-variant-worn{theme}")
        window.key("Down")
        metal = window.shot(f"library-variant-next{theme}")
        if difference(blue, metal, COLUMN + 1) == 0:
            fail("another variant is chosen and nothing changes in the picture")

        window.key("Menu")
        window.glance(f"library-variant-menu{theme}")
        window.key("Escape")
        window.type("F2", "Dark back", "Return")
        until("the new name", 20, lambda: names() == ["Blue seat", "Dark back", "Without a seat"])
        window.shot(f"library-variant-renamed{theme}")
        window.key("d", "ctrl")
        until("the copy", 20, lambda: "Dark back 2" in names())
        window.glance(f"library-variant-copied{theme}")
        window.key("Delete")
        until("the end of the copy", 20, lambda: "Dark back 2" not in names())
        time.sleep(1)
        window.glance(f"library-variant-deleted{theme}")
        window.key("z", "ctrl")
        until("the copy again", 20, lambda: "Dark back 2" in names())
        time.sleep(8)
        window.is_idle()

        window.key("g")
        window.shot(f"library-variants-grid{theme}")
        click(mouse, 80, entry - 28)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"library-counts-grid{theme}")
        window.key("g")
        window.find("back")
        time.sleep(5)
        window.glance(f"library-variants-found{theme}")
    mouse.move(WIDTH - 1, HEIGHT - 1)


def given(binary, folder, home, environment, mouse, theme=""):
    """A chair is exported again with another name for its seat, then is moved: what its variants say is
    given to the new part, then to the model where it is now, and both are taken back."""
    opened = models_with_parts(home)
    chair, moved = opened / "chair.glb", opened / "kitchen/chair_02.glb"
    whole = chair.read_bytes()
    # The same length, so that the file is still one.
    again = whole.replace(b'"seat"', b'"Seat"')
    files = opened / "kassets/variants"
    files.mkdir(parents=True)
    # They were kept on the chair as it is exported again: it is by its content that it is found.
    for name, tint in [("Blue seat", "#3f6a8c"), ("Tan seat", "#b08a5a")]:
        text = f'version = 1\nname = "{name}"\nmodel = "chair.glb"\n'
        text += f'content = "{hashlib.sha256(again).hexdigest()}"\nsize = {len(again)}\n\n'
        text += f'[[change]]\non = {{ object = "chair/frame/seat" }}\ntint = "{tint}"\n'
        (files / f"{name.lower().replace(' ', '-')}.toml").write_text(text)
    now = lambda: {path.name: path.read_text() for path in files.glob("*.toml")}
    before = now()
    row, entry = TABS + 46 + 32 + 23, TABS + 46 + 28 + 14
    # What is said over the picture: its title, then the first part and its two buttons.
    left, title = COLUMN + 12, TABS + LINE + 30
    line, give, aim = title + 38, left + 290, left + 352

    def gives(what, x, heights):
        """Clicks on the button that gives, a little lower each time."""
        for y in heights:
            click(mouse, x, y)
            time.sleep(1.5)
            if now() != before:
                return mouse.move(WIDTH - 1, HEIGHT - 1)
        fail(f"no button gives {what}")

    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"given-first{theme}")
        click(mouse, 80, entry)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.is_drawn()
        click(mouse, CATEGORIES + 100, row)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"given-worn{theme}")

        drawn = len(window.drawn())
        chair.write_bytes(again)
        until("the chair that is exported again", 60, lambda: len(window.drawn()) > drawn)
        window.shot(f"given-folded{theme}")
        click(mouse, left + 100, title)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        lost = window.shot(f"given-lost{theme}")
        screen(environment, 1000, 460, 1)
        window.shot(f"given-lost-low{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        window.shot(f"given-lost-again{theme}")
        click(mouse, aim, line)
        # Over the picture, for the shape of the pointer to be seen.
        mouse.move(COLUMN + 600, 420)
        taking = window.shot(f"given-target{theme}")
        if difference(lost, taking, COLUMN + 1) == 0:
            fail("nothing says that a part is waited for")
        window.key("Escape")
        window.shot(f"given-target-left{theme}")
        if now() != before:
            fail("something is given before it is asked for")

        gives("the part", give, range(line - 8, line + 17, 8))
        window.glance(f"given-part-said{theme}")
        if not all('"chair/frame/Seat"' in text for text in now().values()):
            fail("a variant has not the part that is given")
        time.sleep(8)
        window.shot(f"given-part{theme}")
        window.key("z", "ctrl")
        until("the variants as they were", 20, lambda: now() == before)
        time.sleep(8)
        window.shot(f"given-part-undone{theme}")
        window.is_idle()

        # Out of the project, then somewhere else in it. It is said to be gone after five seconds.
        away = pathlib.Path(home, "away.glb")
        chair.rename(away)
        time.sleep(15)
        window.shot(f"given-gone{theme}")
        moved.parent.mkdir()
        away.rename(moved)
        time.sleep(10)
        window.shot(f"given-found{theme}")
        if now() != before:
            fail("the variants are given to the model that is found before it is asked for")
        low = HEIGHT - BAR - 45
        gives("the model", (COLUMN + WIDTH) // 2 - 140, range(low + 8, low - 17, -8))
        window.glance(f"given-model-said{theme}")
        if not all('model = "kitchen/chair_02.glb"' in text for text in now().values()):
            fail("a variant is not of the model that was moved")
        time.sleep(10)
        window.shot(f"given-model{theme}")
        window.key("z", "ctrl")
        until("the variants of the model that is gone", 20, lambda: now() == before)
        time.sleep(8)
        window.shot(f"given-model-undone{theme}")
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


def changes(binary, folder, home, environment, mouse, theme=""):
    """Changes parts with the controls under the list, several at once, then hides them."""
    # From the bottom of the panel: the metal, the roughness, then the tint.
    metal, roughness, tint = (HEIGHT - BAR - FOOT - 27 - 34 * row for row in range(3))
    line = WIDTH - PANEL + 160
    with Kassets(binary, folder, environment, models_with_parts(home)) as window:

        def drawn_by(what, act):
            before = len(window.drawn())
            act()
            until(f"{what} in the picture", 60, lambda: len(window.drawn()) > before)

        # A material of plain colours, on many books.
        window.model(f"change-closed{theme}")
        window.key("Return")
        window.shot(f"change-tab{theme}")
        drawn_by("the outline", lambda: click(mouse, WIDTH // 2, 420))
        window.shot(f"change-plain{theme}")
        drawn_by("the material everywhere", lambda: window.key("m"))
        click(mouse, line, tint)
        window.shot(f"change-colour{theme}")
        # On the square, which unfolds under the line of the tint: the list gives it its place.
        drawn_by("the tint", lambda: click(mouse, WIDTH - 70, tint - 94))
        window.shot(f"change-everywhere{theme}")
        window.key("Escape")

        # The chair, whose materials have pictures.
        # Its tab asks what becomes of the tint, which stays.
        window.key("w", "ctrl")
        window.leaves()
        # The message goes after eight seconds.
        time.sleep(10)
        window.shot(f"change-library{theme}")
        click(mouse, COLUMN - 150, 182)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.model(f"change-chair{theme}")
        window.key("Return")
        window.shot(f"change-chair-tab{theme}")
        drawn_by("the outline", lambda: click(mouse, WIDTH // 2, 420))
        window.shot(f"change-pictures{theme}")
        click(mouse, line, tint)
        window.shot(f"change-pictures-colour{theme}")
        drawn_by("the tint", lambda: click(mouse, WIDTH - 90, tint - 114))
        window.shot(f"change-tint{theme}")
        window.key("Escape")
        window.shot(f"change-folded{theme}")
        drawn_by("the roughness", lambda: click(mouse, line, roughness))
        # The keys go on from there, on the line of the metal.
        window.key("Tab")
        drawn_by("the metal", lambda: window.key("Right"))
        window.shot(f"change-keys{theme}")
        # Escape goes to the list, where Shift takes one more.
        window.key("Escape")
        window.key("Down", "shift")
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"change-several{theme}")
        drawn_by("what is hidden", lambda: window.key("h"))
        window.shot(f"change-hidden{theme}")
        window.is_idle()
        screen(environment, 1100, 700, 1)
        window.shot(f"change-1100{theme}")
        # The false mouse counts in shares of the screen.
        across = (1100 - PANEL + 160) * WIDTH // 1100
        click(mouse, across, (700 - BAR - FOOT - 27 - 68) * HEIGHT // 700)
        window.shot(f"change-1100-colour{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        # A click is lost while the window still has the size before.
        window.shot(f"change-wide{theme}")
        # The count of what is hidden, over the picture.
        drawn_by("all that was hidden", lambda: click(mouse, 60, HEIGHT - BAR - 30))
        mouse.move(WIDTH // 2, 120)
        window.shot(f"change-shown{theme}")
    mouse.move(WIDTH - 1, HEIGHT - 1)


def textures(binary, folder, home, environment, mouse, theme=""):
    """Points at a texture, leaves it, then chooses it and says how long its pattern is."""
    opened = models_with_parts(home)
    (opened / "textures").mkdir()
    for picture in (MODELS / "demo/textures").glob("*.png"):
        shutil.copy(picture, opened / "textures")
    # The line over the three others, and the texture over it.
    pattern = HEIGHT - BAR - FOOT - 27 - 34 * 3
    middle = WIDTH - PANEL // 2
    # The first line of the page, then the middle tile of the first line of the folder.
    head = TABS + LINE + HEAD + HEAD // 2
    tile = head + 270
    with Kassets(binary, folder, environment, opened) as window:

        def drawn_by(what, act):
            before = len(window.drawn())
            act()
            until(f"{what} in the picture", 60, lambda: len(window.drawn()) > before)

        window.model(f"texture-first{theme}")
        click(mouse, COLUMN - 150, 182)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.model(f"texture-closed{theme}")
        window.key("Return")
        window.shot(f"texture-tab{theme}")
        drawn_by("the outline", lambda: click(mouse, WIDTH // 2, 420))
        before = window.shot(f"texture-line{theme}")
        window.key("t")
        # The small pictures are made meanwhile.
        window.shot(f"texture-page{theme}")
        drawn_by("the texture under the pointer", lambda: mouse.move(middle, tile))
        time.sleep(3)
        window.glance(f"texture-pointed{theme}")
        drawn_by("the texture that is left", lambda: mouse.move(WIDTH // 2, 120))
        drawn_by("the texture that is chosen", lambda: click(mouse, middle, tile))
        time.sleep(3)
        window.glance(f"texture-chosen{theme}")
        # The arrow goes back.
        click(mouse, WIDTH - PANEL + 23, head)
        mouse.move(WIDTH // 2, 120)
        after = window.shot(f"texture-worn{theme}")
        share = difference(before, after, COLUMN + 1)
        print(f"the texture: {share:.1%} of the picture changed")
        if share == 0:
            fail("the texture that is chosen is not worn")
        drawn_by("the pattern", lambda: click(mouse, WIDTH - PANEL + 130, pattern))
        window.leave_line(mouse)
        window.shot(f"texture-pattern{theme}")
        window.is_idle()
        screen(environment, 1100, 700, 1)
        window.shot(f"texture-1100{theme}")
        window.key("t")
        time.sleep(5)
        window.glance(f"texture-1100-page{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
    mouse.move(WIDTH - 1, HEIGHT - 1)


@scene
def looks_dark(binary, folder, home, environment, mouse):
    looks(binary, folder, home, environment, mouse)


@scene
def looks_light(binary, folder, home, environment, mouse):
    with light(home):
        looks(binary, folder, home, environment, mouse, "-light")


def looks(binary, folder, home, environment, mouse, theme=""):
    """Copies the look of a part, keeps it under a name, and puts it on another part."""
    opened = models_with_parts(home)
    # The first tile of the page, once a look is kept, and a row of the list.
    first = WIDTH - PANEL + 54, TABS + LINE + 2 * HEAD + 92
    row = WIDTH - 200, TABS + LINE + HEAD + 6 + 14 + 28 * 3
    with Kassets(binary, folder, environment, opened) as window:

        def drawn_by(what, act):
            before = len(window.drawn())
            act()
            until(f"{what} in the picture", 60, lambda: len(window.drawn()) > before)

        window.model(f"look-first{theme}")
        click(mouse, COLUMN - 150, 182)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.model(f"look-closed{theme}")
        window.key("Return")
        window.shot(f"look-tab{theme}")
        drawn_by("the outline", lambda: click(mouse, WIDTH // 2, 420))
        mouse.move(WIDTH // 2, 120)
        window.key("c", "ctrl")
        time.sleep(2)
        window.glance(f"look-copied{theme}")
        # Its page, where the tile before the one that is worn asks for a name. One keyboard for all: the field goes with it.
        typed = ["wtype", "-s", "500", "-k", "t", "-s", "3000", "-k", "Left", "-s", "500"]
        typed += ["-k", "Return", "-s", "1000", "Dark fabric", "-s", "4000", "-k", "Return"]
        keyboard = subprocess.Popen([*typed, "-s", "500"], env=environment)
        time.sleep(7.5)
        window.glance(f"look-name{theme}")
        keyboard.wait(timeout=30)
        kept = opened / "kassets/looks"
        until("the look in the project", 30, lambda: list(kept.glob("dark-fabric-*.toml")))
        time.sleep(2)
        window.glance(f"look-kept{theme}")
        window.key("Escape")

        # On another part, by the keys, then by its menu.
        drawn_by("the other part", lambda: click(mouse, *row))
        mouse.move(WIDTH // 2, 120)
        before = window.shot(f"look-other{theme}")
        drawn_by("the look that is put", lambda: window.key("v", "ctrl"))
        after = window.shot(f"look-put{theme}")
        share = difference(before, after, COLUMN + 1)
        print(f"the look: {share:.1%} of the picture changed")
        if share == 0:
            fail("the look is not put on the other part")
        drawn_by("the look that is taken back", lambda: window.key("z", "ctrl"))
        mouse.move(*row)
        mouse.right()
        time.sleep(1)
        window.glance(f"look-part-menu{theme}")
        window.key("Escape")

        # From the page: pointed at, then chosen.
        window.key("t")
        time.sleep(3)
        drawn_by("the look under the pointer", lambda: mouse.move(*first))
        time.sleep(2)
        window.glance(f"look-pointed{theme}")
        drawn_by("the look that is left", lambda: mouse.move(WIDTH // 2, 120))
        drawn_by("the look that is chosen", lambda: click(mouse, *first))
        mouse.right()
        time.sleep(1)
        window.glance(f"look-menu{theme}")
        window.key("Escape")
        window.key("Escape")
        mouse.move(WIDTH // 2, 120)
        window.shot(f"look-worn{theme}")
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


@scene
def layers_dark(binary, folder, home, environment, mouse):
    layers(binary, folder, home, environment, mouse)


@scene
def layers_light(binary, folder, home, environment, mouse):
    with light(home):
        layers(binary, folder, home, environment, mouse, "-light")


def layers(binary, folder, home, environment, mouse, theme=""):
    """Puts two layers over a part, with a name, a colour, a mask and a strength, and moves them."""
    tint = HEIGHT - BAR - FOOT - 27 - 34 * 2
    # Over the tint: the texture, the mask, the strength, the material, then the lowest layer.
    mask, strength, lowest = tint - 90, tint - 124, tint - 193
    line = WIDTH - PANEL + 160
    with Kassets(binary, folder, environment, models_with_parts(home)) as window:

        def drawn_by(what, act):
            before = len(window.drawn())
            act()
            until(f"{what} in the picture", 60, lambda: len(window.drawn()) > before)

        def add(name):
            window.type("n", name, "Return")

        def choose_mask(down):
            click(mouse, WIDTH - PANEL + 150, mask)
            window.shot(f"layer-masks-{down}{theme}")
            for _ in range(down):
                window.key("Down")
            drawn_by("the mask", lambda: window.key("Return"))

        window.model(f"layer-first{theme}")
        click(mouse, COLUMN - 150, 182)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.model(f"layer-closed{theme}")
        window.key("Return")
        window.shot(f"layer-tab{theme}")
        drawn_by("the outline", lambda: click(mouse, WIDTH // 2, 420))
        window.shot(f"layer-none{theme}")
        add("Old paint")
        window.shot(f"layer-named{theme}")
        # The square unfolds under the line, which goes up as far as the list leaves it room.
        click(mouse, line, tint)
        window.shot(f"layer-colour{theme}")
        drawn_by("the tint", lambda: click(mouse, WIDTH - 60, tint + 10))
        window.key("Escape")
        window.shot(f"layer-tint{theme}")
        choose_mask(1)
        window.shot(f"layer-edges{theme}")
        drawn_by("the strength", lambda: click(mouse, line, strength))
        add("Frost")
        window.shot(f"layer-second{theme}")
        click(mouse, line, tint)
        window.shot(f"layer-second-colour{theme}")
        drawn_by("the second tint", lambda: click(mouse, WIDTH - 220, tint + 20))
        window.key("Escape")
        window.shot(f"layer-second-tint{theme}")
        choose_mask(3)
        mouse.move(WIDTH // 2, 120)
        window.shot(f"layer-two{theme}")
        # The highest one goes under the other, by the pointer.
        mouse.move(WIDTH - PANEL + 90, lowest - 30)
        mouse.left(1)
        for down in (8, 20, 34):
            mouse.move(WIDTH - PANEL + 90, lowest - 30 + down)
            time.sleep(0.3)
        window.glance(f"layer-carried{theme}")
        drawn_by("the order", lambda: mouse.left(0))
        window.shot(f"layer-dropped{theme}")
        # Then it is back over it by the keys, and hidden.
        drawn_by("the order again", lambda: window.key("Up", "alt"))
        window.shot(f"layer-keys{theme}")
        drawn_by("the hidden layer", lambda: click(mouse, WIDTH - 26, lowest - 30))
        mouse.move(WIDTH // 2, 120)
        window.shot(f"layer-hidden{theme}")
        window.is_idle()
        screen(environment, 1100, 700, 1)
        window.shot(f"layer-1100{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
    mouse.move(WIDTH - 1, HEIGHT - 1)


@scene
def zone_dark(binary, folder, home, environment, mouse):
    zone(binary, folder, home, environment, mouse)


@scene
def zone_light(binary, folder, home, environment, mouse):
    with light(home):
        zone(binary, folder, home, environment, mouse, "-light")


def zone(binary, folder, home, environment, mouse, theme=""):
    """Chooses the seat of a chair that is one mesh, from above, then gives it a colour."""
    opened = pathlib.Path(home, "zone")
    opened.mkdir()
    name = "chair_simple.glb"
    (opened / name).write_bytes((MODELS / "demo" / name).read_bytes())
    side = WIDTH - PANEL + 1
    mouse.move(WIDTH - 1, HEIGHT - 1)
    with Kassets(binary, folder, environment, opened) as window:

        def drawn_by(what, act):
            before = len(window.drawn())
            act()
            until(f"{what} in the picture", 60, lambda: len(window.drawn()) > before)

        window.model(f"zone-closed{theme}")
        window.key("Return")
        window.shot(f"zone-tab{theme}")
        drawn_by("the view from above", lambda: window.key("6"))
        before = window.shot(f"zone-above{theme}")
        window.key("z")
        page = window.shot(f"zone-page{theme}")
        if difference(before, page, side) < 0.5:
            fail("the key does not bring the page of the zone")
        # The keyboard takes what is in the middle, which is the seat.
        drawn_by("the region", lambda: window.key("space"))
        region = window.shot(f"zone-region{theme}")
        changed = difference(page, region, 1)
        print(f"the region: {changed:.1%} of the window changed")
        if changed < 0.02:
            fail("nothing says what the region takes")
        for _ in range(3):
            window.key("bracketleft")
        window.shot(f"zone-reach{theme}")
        window.key("b")
        window.key("minus")
        # Where the seat is once the panel is there: its stripes are all that changed there.
        wide = region[0]
        there = (page[1][at : at + 3] != region[1][at : at + 3] for at in range(0, len(page[1]), 3))
        marked = [at for at, is_other in enumerate(there) if is_other and at % wide < side - 1]
        middle = marked[len(marked) // 2]
        x, y = sorted(at % wide for at in marked)[len(marked) // 2], middle // wide
        mouse.move(x - 40, y)
        window.shot(f"zone-brush{theme}")
        mouse.left(1)
        for step in range(1, 9):
            mouse.move(x - 40 + step * 10, y)
        mouse.left(0)
        painted = window.shot(f"zone-painted{theme}")
        if painted == region:
            fail("the brush takes nothing away")
        window.is_idle()
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.key("Return")
        window.shot(f"zone-taken{theme}")
        # The square unfolds under the line, as for any part, where the look has room for it: its right
        # side is red at its top.
        tint = HEIGHT - BAR - FOOT - 27 - 34 * 2
        click(mouse, WIDTH - PANEL + 160, tint)
        wide, pixels = window.shot(f"zone-colour{theme}")
        right = WIDTH - 60

        def is_red(y):
            red, green, blue = pixels[3 * (y * wide + right) : 3 * (y * wide + right) + 3]
            return red > 150 and green < 90 and blue < 90

        square = next((y for y in range(HEIGHT) if is_red(y)), None)
        if square is None:
            fail("the square of the colour does not unfold")
        drawn_by("the tint", lambda: click(mouse, right, square + 10))
        mouse.move(WIDTH // 2, 120)
        window.key("Escape")
        window.shot(f"zone-tint{theme}")
        window.is_idle()
        screen(environment, 1100, 700, 1)
        window.shot(f"zone-1100{theme}")
        window.key("z")
        window.shot(f"zone-corrected-1100{theme}")
        window.key("Escape")
        screen(environment, WIDTH, HEIGHT, 1)
        window.shot(f"zone-end{theme}")
    mouse.move(WIDTH - 1, HEIGHT - 1)


def comes_back(binary, folder, environment):
    """The window is closed on a tab and its camera, and is there again at the next start."""
    with Kassets(binary, folder, environment, MODELS) as window:
        window.model("back-library")
        window.key("Return")
        opened = window.shot("back-tab")
        window.key("l")
        # A key is lost while the picture before is still drawn.
        lit = window.shot("back-lit")
        window.key("Right")
        before = window.shot("back-before")
        window.key("Right")
        after = window.shot("back-turned")
        # Closed at once: it is written on the way out.
        window.key("Left")
    for name, one in [("the tab", opened), ("the light", lit), ("the next step", after)]:
        changed = difference(one, before, 0)
        print(f"turned from {name}: {changed:.1%} of the picture changed")
        if changed < 0.05:
            fail("the camera did not turn before the window was closed")
    with Kassets(binary, folder, environment, MODELS, is_again=True) as window:
        until("the model of the tab", 60, window.drawn)
        again = window.shot("back-again")
        window.is_idle()
        changed = difference(before, again, 0)
        print(f"started again: {changed:.1%} of the picture changed")
        if changed > 0.01:
            fail("the window does not come back as it was")
        print(f"drawn {len(window.drawn())} times")


def saved_again(binary, folder, home, environment):
    """Another tool saves a texture of the model that is looked at, then takes the model away."""
    demo = MODELS / "demo"
    opened = pathlib.Path(home, "saved")
    (opened / "textures").mkdir(parents=True)
    model = opened / "chair_simple.fbx"
    model.write_bytes((demo / model.name).read_bytes())
    for picture in (demo / "textures").glob("chair_simple_*.png"):
        (opened / "textures" / picture.name).write_bytes(picture.read_bytes())
    with Kassets(binary, folder, environment, opened) as window:
        window.model("saved-first")
        # Not one of the named views: the camera is held by the hand.
        window.key("Right")
        before = window.shot("saved-before")
        window.is_idle()
        drawn = len(window.drawn())

        # Written beside and renamed, as many tools do.
        paint = opened / "textures/chair_simple_basecolor.png"
        beside = paint.with_suffix(".tmp")
        beside.write_bytes(blue())
        beside.rename(paint)
        until("the texture saved again", 60, lambda: len(window.drawn()) > drawn)
        after = window.shot("saved-after")
        window.is_idle()
        changed = difference(before, after, COLUMN + 1)
        warm, cold = seat(before[1]), seat(after[1])
        print(f"a texture saved again: {changed:.1%} of the picture changed")
        print(f"the seat: {warm:.1%} of the window is orange, then {cold:.1%}")
        if warm < 0.01 or cold > warm / 10:
            fail("the texture saved again is not in the picture")
        # What was orange is blue, at the same place.
        pairs = zip(range(0, len(before[1]), 3), before[1][::3], before[1][2::3])
        orange = [at for at, red, blue_ in pairs if red > blue_ + 30]
        kept = sum(after[1][at + 2] > after[1][at] + 30 for at in orange) / len(orange)
        print(f"at the same place: {kept:.1%} of the seat")
        if kept < 0.9:
            fail("the camera has moved")
        # From the reading of the folder and of the first model to this one.
        times = [line for line in window.said() if line.startswith("interface: ")]
        if len(times) < 2:
            fail(f"the time the interface stopped is not said: {times}")

        model.unlink()
        # Said once it did not come back for a while.
        time.sleep(8)
        window.shot("saved-gone")
        window.is_idle()


def followed(binary, folder, home, environment):
    """Another tool puts a model in the opened folder, then takes it away."""

    def listed(picture):
        wide, pixels = picture
        rows = range(0, len(pixels), wide * 3)
        return b"".join(pixels[row : row + COLUMN * 3] for row in rows)

    opened = pathlib.Path(home, "followed")
    opened.mkdir()
    for at, name in enumerate(["desk", "crate", "table"]):
        box(opened / f"{name}.gltf", 0.4 + at * 0.3, 0.5, 0.4)
    with Kassets(binary, folder, environment, opened) as window:
        window.model("follow-before")
        # Its picture may have been the last thing to come.
        before = window.shot("follow-before")
        new = opened / "shelf.gltf"
        box(new, 0.3, 1.2, 0.3)
        # Seen as it comes, however long the machine takes to draw.
        until(
            "the model that comes in the list",
            60,
            lambda: listed(window.shot("follow-came")) != listed(before),
        )
        window.is_idle()
        new.unlink()
        # It leaves once it did not come back for a while.
        until(
            "the model that leaves the list",
            60,
            lambda: listed(window.shot("follow-left")) == listed(before),
        )
        window.is_idle()


def crate(path):
    """A box with more settings than a panel holds, and names that are too long for it."""
    woods = ["raw pine", "oiled oak", "smoked oak", "walnut", "black ash", "a wood nobody has heard of"]
    choices = ", ".join(f"'{wood}'" for wood in woods)
    long = "a_name_" + "that_goes_on_" * 7
    lines = [
        f"ka.choice('wood', 'walnut', {{ {choices} }})",
        f"ka.length('{long}', 0.4, {{ min = 0.2, max = 0.8 }})",
        "ka.number('seed', 7, { min = 0, max = 1000000 })",
        "ka.whole('slats', 5)",
    ]
    lines += [
        f"ka.length('slat_{at}', 0.02, {{ min = 0.01, max = 0.05, group = 'Slats {at // 6 + 1}' }})"
        for at in range(36)
    ]
    make = f"make = function(s)\nreturn ka.part('crate', {{ ka.box(s.{long}, 0.3, 0.3) }})\nend"
    settings = ",\n".join(lines)
    path.write_text(f"return ka.model({{ version = 1, settings = {{\n{settings} }},\n{make} }})\n")


def settings(binary, folder, home, environment, mouse, theme=""):
    """Drags a setting of the chair, takes its armrests away, chooses a part in a high window and a low one,
    then opens a choice of another script."""
    opened = pathlib.Path(home, "settings")
    shutil.copytree(ASSETS / "demo/textures", opened / "textures")
    for name in ["chair.kasset", "caster.kasset"]:
        shutil.copy(ASSETS / "demo" / name, opened / name)
    crate(opened / "crate.kasset")
    trusted = pathlib.Path(home, "kassets/trusted.toml")
    before = {path: path.read_bytes() for path in opened.glob("*.*") if path.is_file()}
    # The lines of the chair, under the list, the name of the whole model and the title of the settings:
    # a line is 31 high, the name of a group 26. The list of the chair keeps 36 % of the panel, which
    # the window, its tabs and its head leave.
    top = settings_top(HEIGHT, 1000)
    width = top + 26 + 15
    # Those of the armrests are in sight in a higher window, where the list is 36 % of a higher panel.
    high = 1200
    arms = settings_top(high, 1000) + 3 * 26 + 5 * 31 + 15
    line = WIDTH - PANEL + 100
    with Kassets(binary, folder, environment, opened, has_panel=True) as window:
        window.key("Down")
        for y in range(440, 600, 12):
            click(mouse, COLUMN + (WIDTH - COLUMN) // 2, y)
            time.sleep(0.5)
            if trusted.exists():
                break
        else:
            fail("no button lets the scripts run")
        mouse.move(WIDTH - 1, HEIGHT - 1)
        until("the chair", 60, window.drawn)
        window.model(f"settings-first{theme}")
        window.key("Return")
        written = window.shot(f"settings-written{theme}")
        window.is_idle()

        mouse.move(line + 30, width)
        mouse.left(1)
        for step in range(8):
            mouse.move(line + 30 + 6 * step, width)
            time.sleep(0.1)
        start, drawn = time.monotonic(), len(window.drawn())
        mouse.move(line + 85, width)
        until("the shape under the hand", 60, lambda: len(window.drawn()) > drawn)
        print(f"a setting that is dragged: {time.monotonic() - start:.1f} s to the next picture")
        window.shot(f"settings-held{theme}")
        mouse.left(0)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        wide = window.shot(f"settings-changed{theme}")
        window.is_idle()
        changed = difference(written, wide, 0)
        print(f"a wider chair: {changed:.1%} of the window changed")
        trials = [path.read_text() for path in pathlib.Path(home, "kassets/trials").glob("*.toml")]
        if changed < 0.01 or not any("width = " in trial for trial in trials):
            fail("the model does not follow the setting")
        if any(path.read_bytes() != text for path, text in before.items()):
            fail("a setting is written in the script")

        screen(environment, WIDTH, high, 1)
        window.shot(f"settings-high{theme}")
        # The false mouse counts in shares of the screen.
        click(mouse, line + 15, arms * HEIGHT // high)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"settings-grey{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        window.is_idle()
        # A part has its look alone. Each key waits for what the one before it changed.
        for key in ["Escape", "Down", "Down"]:
            window.key(key)
            window.shot(f"settings-part{theme}")
        window.is_idle()
        # Where the panel is low, the part keeps its look, and the whole model its settings.
        screen(environment, WIDTH, 620, 1)
        window.shot(f"settings-low{theme}")
        window.is_idle()
        window.key("Escape")
        window.shot(f"settings-low-whole{theme}")
        window.is_idle()
        screen(environment, WIDTH, HEIGHT, 1)
        window.shot(f"settings-whole-again{theme}")

        # Back in the library, the script with many settings.
        window.key("Prior", "ctrl")
        window.shot(f"settings-library{theme}")
        window.key("Down")
        window.shot(f"settings-library{theme}")
        window.key("Return")
        short = window.shot(f"settings-many{theme}")
        # Its list has the whole model and the surface that has no material.
        top = settings_top(HEIGHT, 2)
        click(mouse, line + 60, top + 15)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"settings-choice{theme}")
        window.key("Escape")
        window.shot(f"settings-many-again{theme}")
        click(mouse, line + 60, top + 15)
        time.sleep(1)
        # The last of the six.
        click(mouse, line + 60, top + 197)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        the_arrow_of_a_menu_is_at_the_right_of_its_field(short, window.shot(f"settings-long{theme}"), top + 15)
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


def play(binary, folder, home, environment, mouse, theme=""):
    """Plays the setting of the barrier of the documents: its line at rest, its menu, the arm on its way,
    then where it was once it is stopped."""
    opened = pathlib.Path(home, "play")
    opened.mkdir()
    shutil.copy(ASSETS.parent / "docs/scripts/barrier.kasset", opened / "barrier.kasset")
    before = (opened / "barrier.kasset").read_bytes()
    trusted = pathlib.Path(home, "kassets/trusted.toml")
    trials = pathlib.Path(home, "kassets/trials")
    # Its only line, under a list of five rows, and the square that stops it: before the arrow that gives a
    # setting back, each of them as wide as a button of an icon, between gaps of 8.
    button = (WIDTH - 14 - 28 - 8 - 14, settings_top(HEIGHT, 5) + 15)
    with Kassets(binary, folder, environment, opened, has_panel=True) as window:
        window.key("Down")
        for y in range(440, 600, 12):
            click(mouse, COLUMN + (WIDTH - COLUMN) // 2, y)
            time.sleep(0.5)
            if trusted.exists():
                break
        else:
            fail("no button lets the scripts run")
        mouse.move(WIDTH - 1, HEIGHT - 1)
        until("the barrier", 60, window.drawn)
        window.model(f"play-first{theme}")
        window.key("Return")
        rest = window.shot(f"play-rest{theme}")
        window.is_idle()

        # Nothing on the line offers it: its menu does, by the right button.
        name = WIDTH - PANEL + 40, button[1]
        mouse.move(*name)
        mouse.right()
        time.sleep(1)
        window.glance(f"play-menu{theme}")
        # Its only entry, right under the pointer.
        click(mouse, name[0] + 30, name[1] + 22)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        drawn = len(window.drawn())
        until("the arm on its way", 60, lambda: len(window.drawn()) > drawn + 2)
        time.sleep(0.5)
        played = window.now(f"play-on-its-way{theme}")
        changed = difference(rest, played, 0)
        print(f"a setting that is played: {changed:.1%} of the window changed")
        if changed < 0.005:
            fail("the model does not move")
        # Nothing over the picture changed: the tab has no dot.
        if tab_row(rest) != tab_row(played):
            fail("what is played is tried: the tab has its dot")
        if any(path.read_text().count("open") for path in trials.glob("*.toml")):
            fail("what is played is written as a trial")

        click(mouse, *button)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        time.sleep(1)
        stopped = window.shot(f"play-stopped{theme}")
        window.is_idle()
        changed = difference(rest, stopped, 0)
        print(f"once it is stopped: {changed:.2%} of the window is not as it was")
        # The exact light is made again: a few pixels of its shadows differ.
        if changed > 0.01:
            fail("the setting is not where it was once it is stopped")
        if (opened / "barrier.kasset").read_bytes() != before:
            fail("what is played is written in the script")
    mouse.move(WIDTH - 1, HEIGHT - 1)


# A gate of two leaves: one setting opens both, the second later, as its script says.
GATE = """\
return ka.model({ version = 1,
    settings = { ka.angle('open', 0, { min = 0, max = 90 }) },
    motions = { ka.motion('open', 'open', 0, 90, { seconds = 2 }) },
    make = function(s)
        local first = math.min(s.open * 2, 90)
        local second = math.max(s.open * 2 - 90, 0)
        return ka.part('gate', {
            ka.part('posts', { ka.box(0.1, 1.4, 0.1):move(-0.05, 0.7, 0), ka.box(0.1, 1.4, 0.1):move(2.05, 0.7, 0) }),
            ka.part('left', { ka.box(1, 1.2, 0.05):move(0.5, 0.6, 0) }):turn('y', -first),
            ka.part('right', { ka.box(1, 1.2, 0.05):move(-0.5, 0.6, 0) }):turn('y', second):move(2, 0, 0),
        })
    end })
"""


def movements(binary, folder, home, environment, mouse, theme=""):
    """Plays the movement of a gate of two leaves from `Animations`, sees it on its way and at its end,
    stops it on a moment by the slider of its time, then gives it back to rest with Escape."""
    opened = pathlib.Path(home, "movements")
    opened.mkdir()
    (opened / "gate.kasset").write_text(GATE)
    before = (opened / "gate.kasset").read_bytes()
    subprocess.check_call([binary, "trust", opened], env=environment, stdout=subprocess.DEVNULL)
    trials = pathlib.Path(home, "kassets/trials")
    # Under a list of four rows, the line of its only setting, the title of `Animations` and the line of
    # its movement, whose button is first; the slider of its time is under that line once it is played.
    line = settings_top(HEIGHT, 4) + 31 + 36 + 4 + 15
    play, slider = (WIDTH - PANEL + 14 + 14, line), (WIDTH - PANEL + 110, line + 31)
    with Kassets(binary, folder, environment, opened, has_panel=True) as window:
        window.key("Down")
        rest = window.model(f"movements-rest{theme}")
        window.is_idle()

        click(mouse, *play)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        drawn = len(window.drawn())
        until("the gate on its way", 60, lambda: len(window.drawn()) > drawn + 2)
        time.sleep(0.3)
        on_its_way = window.now(f"movements-on-its-way{theme}")
        changed = in_picture(rest, on_its_way)
        print(f"a movement that is played: {changed:.1%} of the window changed")
        if changed < 0.005:
            fail("the gate does not move")
        # It stays on its last moment, and nothing moves then.
        end = window.shot(f"movements-end{theme}")
        window.is_idle()
        if in_picture(on_its_way, end) < 0.005:
            fail("the gate is not at the end of its movement")
        if tab_row(rest) != tab_row(end):
            fail("what is played is tried: the tab has its dot")
        if any(path.read_text().count("open") for path in trials.glob("*.toml")):
            fail("what is played is written as a trial")

        # Stopped on a moment by the slider of its time.
        click(mouse, *slider)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        moment = window.shot(f"movements-moment{theme}")
        window.is_idle()
        if in_picture(end, moment) < 0.005 or in_picture(rest, moment) < 0.005:
            fail("the slider of its time does not stop the gate on a moment")

        # Escape: the gate is at rest again, without its script.
        window.key("Escape")
        again = window.shot(f"movements-again{theme}")
        changed = in_picture(rest, again)
        print(f"once it is stopped: {changed:.2%} of the window is not as it was")
        if changed > 0.01:
            fail("the gate is not at rest once it is stopped")
        if (opened / "gate.kasset").read_bytes() != before:
            fail("what is played is written in the script")
    mouse.move(WIDTH - 1, HEIGHT - 1)


# A wall that is red inside, its coping, and a lamp that nothing breaks.
BREAKABLE = """\
local raw = ka.material('raw', { tint = '#a03c28', roughness = 1 })
local plaster = ka.material('plaster', { tint = '#c2b8a6' })
local slate = ka.material('slate', { tint = '#5b6168' })
local iron = ka.material('iron', { tint = '#3b4046' })
local concrete = ka.matter('concrete', { pieces = 0.35, inside = raw })
return ka.model({ version = 1, make = function()
    return ka.part('yard', {
        ka.part('wall', { ka.box(2.4, 1.2, 0.2):move(0, 0.6, 0):paint(plaster) }, { matter = concrete }),
        ka.part('coping', { ka.box(2.5, 0.1, 0.3):move(0, 1.25, 0):paint(slate) }, { matter = concrete }),
        ka.part('lamp', { ka.box(0.08, 1.8, 0.08):move(1.6, 0.9, 0.3):paint(iron) }),
    })
end })
"""


def pieces(binary, folder, home, environment, mouse, theme=""):
    """Shows the pieces of a wall by the button of `Pieces`, draws them apart by its slider, tells them by their colours,
    chooses one, brings them back together, and has the whole model again with the key."""
    opened = pathlib.Path(home, "pieces")
    opened.mkdir()
    (opened / "yard.kasset").write_text(BREAKABLE)
    (opened / "kassets.toml").write_text("[modules]\ndestruction = true\n")
    before = {path.name: path.read_bytes() for path in opened.iterdir()}
    subprocess.check_call([binary, "trust", opened], env=environment, stdout=subprocess.DEVNULL)
    # Under a list of four rows, without a setting: the title of `Pieces`, its button, the line of `Apart`, then
    # that of `Show`.
    button = settings_top(HEIGHT, 4) + 19
    line = button + 38
    left = WIDTH - PANEL + 84
    with Kassets(binary, folder, environment, opened, has_panel=True) as window:
        window.key("Down")
        rest = window.model(f"pieces-rest{theme}")
        window.is_idle()

        def seen(what, name, one, least):
            """Once the picture is not that one any more."""

            def there():
                now = window.shot(f"{name}{theme}")
                return now if in_picture(one, now) > least else None

            now = until(what, 120, there)
            print(f"{what}: {in_picture(one, now):.1%} of the picture changed")
            window.is_idle()
            return now

        # The lines of the slider and of the colours are there once the pieces are, with their cracks.
        click(mouse, left + 60, button)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        seen("the pieces", "pieces-cracks", rest, 0)
        click(mouse, left + 45, line)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        apart = seen("the pieces apart", "pieces-apart", rest, 0.02)
        if tab_row(rest) != tab_row(apart):
            fail("what is looked at is tried: the tab has its dot")
        click(mouse, left + 107, line + 34)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        colours = seen("the colours of the pieces", "pieces-colours", apart, 0.01)

        # A click on one of them, which alone have a colour: it has its lines, and so do those that it touches.
        click(mouse, *amid_a_colour(colours))
        mouse.move(WIDTH - 1, HEIGHT - 1)
        seen("a piece chosen", "pieces-chosen", colours, 0.002)
        # The piece, then its part: the panel is of the whole model again.
        window.key("Escape")
        window.key("Escape")
        window.is_idle()

        # Side by side again: the colours and the cracks are still there. Then the model itself.
        click(mouse, left + 2, line)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        together = seen("the pieces together", "pieces-together", apart, 0.02)
        if in_picture(rest, together) == 0:
            fail("nothing shows that the model breaks once its pieces are together")
        window.key("b", "shift")
        again = window.shot(f"pieces-again{theme}")
        window.is_idle()
        changed = in_picture(rest, again)
        print(f"once they are let go of: {changed:.2%} of the picture is not as it was")
        if changed > 0.01:
            fail("the model is not whole once its pieces are let go of")
        if {path.name: path.read_bytes() for path in opened.iterdir()} != before:
            fail("something is written for what is looked at")
    mouse.move(WIDTH - 1, HEIGHT - 1)


# A gate on two hinges, whose latch is too far from its post, beside a crate that nothing holds.
HELD = """\
local oak = ka.material('oak', { tint = '#8a5a3c' })
local slate = ka.material('slate', { tint = '#5b6168' })
local timber = ka.matter('timber', { pieces = 0.25 })
return ka.model({ version = 1, make = function()
    local post = ka.part('post', { ka.box(0.12, 1.4, 0.12):paint(slate) }, { matter = timber })
    local leaf = ka.part('leaf', { ka.box(1, 1, 0.04):move(0.5, 0, 0):paint(oak) }, { matter = timber })
    local hinge = ka.point('hinge', { role = 'hinge' }):holds('post', 'leaf')
    return ka.part('gate', {
        post:move(0, 0.7, 0),
        leaf:move(0.065, 0.7, 0),
        hinge:move(0.0625, 1.1, 0):named('hinge_top'),
        hinge:move(0.0625, 0.3, 0):named('hinge_low'),
        ka.point('latch', { role = 'latch' }):holds('post', 'leaf'):move(1, 0.7, 0),
        ka.point('foot', { role = 'footing' }):anchors('post'),
        ka.part('crate', { ka.box(0.5, 0.5, 0.5):move(2.2, 0.25, 0):paint(oak) }),
    })
end })
"""


# Two masts on their ground, a stay, and a lamp in the middle of a slack cord whose other end is free.
ROPED = """\
local wood = ka.material('wood', { tint = '#8a5a3c' })
local dark = ka.material('dark', { tint = '#23272c' })
return ka.model({ version = 1, make = function()
    local left, right = ka.point('cord_left'):move(-1.85, 3, 0), ka.point('cord_right'):move(1.85, 3, 0)
    local middle = ka.point('cord_middle'):move(0, 2.4, 0)
    local top, foot = ka.point('stay_top'):move(-2.15, 3, 0), ka.point('stay_foot'):move(-3.4, 0, 0)
    local mast = ka.part('mast', { ka.box(0.3, 3.2, 0.3):move(0, 1.6, 0):paint(wood) })
    local cord = ka.rope({ left:xyz(), middle:xyz(), right:xyz() }, { width = 0.04, length = 4 })
    return ka.part('yard', {
        ka.part('ground', { ka.box(8, 0.2, 3):move(0, -0.1, 0):paint(wood) }),
        mast:move(-2, 0, 0):named('mast_left'),
        ka.part('cord', { cord:paint(dark) }),
        mast:move(2, 0, 0):named('mast_right'),
        ka.part('stay', { ka.rope({ top:xyz(), foot:xyz() }, { width = 0.03 }):paint(dark) }),
        ka.part('lamp', { ka.box(0.4, 0.5, 0.4):move(0, 2.15, 0):paint(dark) }),
        left:holds('mast_left', 'cord'),
        middle:holds('lamp', 'cord'),
        top:holds('mast_left', 'stay'),
        foot:holds('ground', 'stay'),
    })
end })
"""


def fixings(binary, folder, home, environment, mouse, theme=""):
    """Points at a line of `Fixings`, which lights the two parts it holds, goes near them, and has the
    pieces that carry it lit once they are broken. Then the same model where `destruction` is off, and what
    a rope says there."""
    projects = {}
    for name, says, script in [("true", "true", HELD), ("false", "false", HELD), ("rope", "false", ROPED)]:
        opened = projects[name] = pathlib.Path(home, f"fixings-{name}")
        opened.mkdir()
        (opened / "gate.kasset").write_text(script)
        (opened / "kassets.toml").write_text(f"[modules]\ndestruction = {says}\n")
        subprocess.check_call([binary, "trust", opened], env=environment, stdout=subprocess.DEVNULL)
    opened = projects["true"]
    before = {path.name: path.read_bytes() for path in opened.iterdir()}
    # Under a list of eight rows. `Pieces` is folded: then comes the title of `Fixings`, the latch with why it
    # holds nothing, and the hinge at the top.
    first = settings_top(HEIGHT, 8)
    hinge = (WIDTH - PANEL + 90, first + 36 + 114 + 22)
    with Kassets(binary, folder, environment, opened, has_panel=True) as window:
        window.key("Down")
        window.model(f"fixings-first{theme}")
        click(mouse, WIDTH - PANEL + 90, first - 18)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        rest = window.shot(f"fixings-list{theme}")
        window.is_idle()

        def seen(what, name, one, least):
            """Once the picture is not that one any more."""

            def there():
                now = window.shot(f"{name}{theme}")
                return now if in_picture(one, now) > least else None

            now = until(what, 120, there)
            print(f"{what}: {in_picture(one, now):.2%} of the picture changed")
            window.is_idle()
            return now

        mouse.move(*hinge)
        seen("the two parts of a hinge", "fixings-lit", rest, 0.0005)
        click(mouse, *hinge)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        near = seen("the camera near the hinge", "fixings-near", rest, 0.05)
        window.key("b", "shift")
        seen("the cracks of the gate", "fixings-cracks", near, 0.001)
        # The same model in its pieces, with the line that is chosen, then without. The mark alone changes less.
        carried = window.shot(f"fixings-broken{theme}")
        window.key("Escape")
        seen("the pieces that carry the hinge, let go of", "fixings-let-go", carried, 0.002)
        if {path.name: path.read_bytes() for path in opened.iterdir()} != before:
            fail("something is written for what is looked at")
    # What is in the panel is for the eye to judge.
    with Kassets(binary, folder, environment, projects["false"], has_panel=True) as window:
        window.key("Down")
        window.model(f"fixings-off{theme}")
        window.is_idle()
    with Kassets(binary, folder, environment, projects["rope"], has_panel=True) as window:
        window.key("Down")
        window.model(f"fixings-ropes{theme}")
        # The cord, in the fourth row of the list.
        click(mouse, WIDTH - PANEL + 120, TABS + LINE + HEAD + 6 + 3 * 28 + 14)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"fixings-rope{theme}")
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


def in_picture(one, other):
    """The share of the pixels of the picture, between the list and the panel, that are not the same."""
    wide, pixels = one
    _, others = other
    places = [(y * wide + x) * 3 for y in range(TABS + LINE, HEIGHT - BAR, 5) for x in range(COLUMN + 1, WIDTH - PANEL, 5)]
    return sum(abs(pixels[at] - others[at]) > 8 for at in places) / len(places)


def amid_a_colour(picture):
    """A place of the picture with the same colour all around, which is no grey: the nearest to the middle."""
    wide, pixels = picture
    middle = ((COLUMN + WIDTH - PANEL) // 2, (TABS + LINE + HEIGHT - BAR) // 2)

    def is_coloured(x, y):
        for near_y in range(y - 12, y + 13, 6):
            for near_x in range(x - 12, x + 13, 6):
                at = (near_y * wide + near_x) * 3
                if max(pixels[at : at + 3]) - min(pixels[at : at + 3]) < 24:
                    return False
        return True

    across = range(COLUMN + 20, WIDTH - PANEL - 20, 6)
    down = range(TABS + LINE + 20, HEIGHT - BAR - 20, 6)
    places = sorted(((x, y) for y in down for x in across), key=lambda at: math.dist(at, middle))
    found = next((at for at in places if is_coloured(*at)), None)
    return found or fail("no piece has a colour in the picture")


def settings_top(height, rows):
    """Where the first line of the settings is, in a window so high, for a model whose list has so many
    rows: under the list, which keeps 36 % of the panel or less, the name of the whole model and the
    title of the settings."""
    panel = height - TABS - LINE - BAR - HEAD - FOOT
    listed = min(rows * 28 + 12, 0.36 * panel)
    return round(TABS + LINE + HEAD + listed + 34 + 36)


def tab_row(picture):
    """The row of the tabs, over all."""
    wide, pixels = picture
    return pixels[: wide * TABS * 3]


def the_arrow_of_a_menu_is_at_the_right_of_its_field(short, long, middle):
    """The end of the field is the same with a short word and a long one, and holds the arrow."""

    def between(picture, left, right):
        wide, pixels = picture
        return [pixels[(y * wide + x) * 3] for y in range(middle - 6, middle + 7) for x in range(left, right)]

    # The field goes from 98 to 249 in the panel, and the arrow is 10 wide, 10 before its end.
    left = WIDTH - PANEL
    ends = [between(picture, left + 226, left + 242) for picture in (short, long)]
    print(f"at the end of the menu: {min(ends[0])} to {max(ends[0])}")
    if max(ends[0]) - min(ends[0]) < 20:
        fail("the arrow of the menu is not at the right of its field")
    if ends[0] != ends[1]:
        fail("the arrow of the menu goes with its word")
    # The word goes up to the arrow, or nearly.
    word = between(long, left + 200, left + 222)
    if max(word) - min(word) < 20:
        fail("a long word of a menu does not have the room of the line")


def shapes(binary, folder, home, environment, mouse, theme=""):
    """Keeps three shapes of a script as variants, sees them in their list, and is asked for a fourth."""
    opened = pathlib.Path(home, "shapes")
    shutil.copytree(ASSETS / "demo/textures", opened / "textures")
    for name in ["chair.kasset", "caster.kasset"]:
        shutil.copy(ASSETS / "demo" / name, opened / name)
    subprocess.check_call([binary, "trust", opened], env=environment, stdout=subprocess.DEVNULL)
    before = {path: path.read_bytes() for path in opened.glob("*.kasset")}
    files = opened / "kassets/variants"
    # The lines of the settings, as in `settings`: those of the armrests and the stand in a higher window.
    line, high = WIDTH - PANEL + 100, 1200
    width = settings_top(HEIGHT, 1000) + 26 + 15
    top = settings_top(high, 1000)
    arms, base = top + 3 * 26 + 5 * 31 + 15, top + 4 * 26 + 7 * 31 + 15
    pill, over = WIDTH - 435, TABS + LINE // 2
    rows = [TABS + LINE + 22 + 46 * row for row in range(4)]

    with Kassets(binary, folder, environment, opened) as window:

        def drawn_by(what, act):
            before = len(window.drawn())
            act()
            until(f"{what} in the picture", 60, lambda: len(window.drawn()) > before)

        def high_up(what, x, y):
            """A click on a setting that is only in sight in the higher window. The false mouse counts in
            shares of the screen."""
            screen(environment, WIDTH, high, 1)
            window.is_drawn()
            drawn_by(what, lambda: click(mouse, x, y * HEIGHT // high))
            screen(environment, WIDTH, HEIGHT, 1)
            window.is_drawn()

        def keep(held, name, count):
            window.names(held, name, "-s", "500", "-k", "Return", "-s", "500").wait()
            until(f"{count} variants", 20, lambda: len(list(files.glob("*.toml"))) == count)
            # The message is over the panel, for four seconds.
            time.sleep(6)

        window.model(f"shape-first{theme}")
        window.key("Down")
        window.model(f"shape-chair{theme}")
        window.key("Return")
        window.shot(f"shape-tab{theme}")
        window.key("p")
        window.shot(f"shape-written{theme}")
        drawn_by("a wider chair", lambda: click(mouse, line + 50, width))
        window.leave_line(mouse)
        window.shot(f"shape-wide{theme}")
        if (opened / "kassets").exists():
            fail("something is in the project before it was asked for")
        keep(["ctrl"], "Wide", 1)
        high_up("a chair without arms", line + 15, arms)
        mouse.move(WIDTH // 2, 120)
        window.shot(f"shape-changed{theme}")
        keep(["ctrl", "shift"], "Without arms", 2)
        high_up("a chair on legs", line + 60, base)
        keep(["ctrl", "shift"], "On legs", 3)
        mouse.move(WIDTH // 2, 120)
        window.shot(f"shape-kept{theme}")
        text = "".join(path.read_text() for path in files.glob("*.toml"))
        if any(said not in text for said in ["width = ", "arms = false", 'base = "legs"']):
            fail("a setting is not kept")
        if any(path.read_bytes() != bytes for path, bytes in before.items()):
            fail("a setting is written in the script")

        click(mouse, pill, over)
        # The small pictures are made meanwhile, each from a run of its own.
        window.shot(f"shape-list{theme}")
        drawn_by("the one pointed at", lambda: mouse.move(pill - 100, rows[2]))
        time.sleep(2)
        window.glance(f"shape-pointed{theme}")
        window.key("Escape")
        mouse.move(WIDTH // 2, 120)
        window.shot(f"shape-left{theme}")

        # Of the variant that is worn, one setting is not kept.
        high_up("the arms again", line + 15, arms)
        mouse.move(WIDTH // 2, 120)
        window.shot(f"shape-tried{theme}")
        window.key("w", "ctrl")
        window.shot(f"shape-question{theme}")
        screen(environment, 1100, 700, 1)
        window.shot(f"shape-question-1100{theme}")
        window.key("Escape")
        window.shot(f"shape-1100{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        window.shot(f"shape-1280{theme}")
        click(mouse, pill, over)
        time.sleep(1)
        drawn_by("the chair as written", lambda: click(mouse, pill - 100, rows[0]))
        mouse.move(WIDTH // 2, 120)
        window.shot(f"shape-as-written{theme}")
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


def compared(binary, folder, home, environment, mouse, theme=""):
    """Compares a chair with a bookcase, beside it then under a curtain, then with its variant and itself."""
    opened = pathlib.Path(home, "compared")
    shutil.copytree(ASSETS / "demo/textures", opened / "textures")
    for name in ["chair.kasset", "caster.kasset"]:
        shutil.copy(ASSETS / "demo" / name, opened / name)
    bookcase(opened / "bookcase.gltf", 5, 8)
    subprocess.check_call([binary, "trust", opened], env=environment, stdout=subprocess.DEVNULL)
    before = {path: path.read_bytes() for path in opened.glob("*.*") if path.is_file()}
    # The line of the comparison is over the bar.
    ways, middle = HEIGHT - BAR - 23, COLUMN + (WIDTH - COLUMN) // 2

    with Kassets(binary, folder, environment, opened) as window:

        def drawn_by(what, act):
            before = len(window.drawn())
            act()
            until(f"{what} in the picture", 60, lambda: len(window.drawn()) > before)

        def chosen_by(*keys):
            """Opens the list and chooses the line that keys go to, in one go as in a field."""
            command = ["wtype", "-s", "500", "-k", "x", "-s", "1500"]
            for key in keys:
                command += ["-k", key, "-s", "1000"]
            subprocess.check_call([*command, "-k", "Return", "-s", "500"], env=environment)

        window.model(f"compare-first{theme}")
        window.key("Down")
        alone = window.model(f"compare-alone{theme}")
        window.comes(f"compare-list{theme}", lambda: window.key("x"))
        window.key("Escape")
        drawn_by("the bookcase", lambda: chosen_by("End"))
        beside = window.shot(f"compare-beside{theme}")
        window.is_idle()
        changed = difference(alone, beside, COLUMN + 1)
        print(f"another model beside it: {changed:.1%} of the picture changed")
        if changed < 0.05:
            fail("the other model is not there")
        window.key("s")
        window.shot(f"compare-sizes{theme}")
        window.key("s")
        window.key("p")
        window.shot(f"compare-panel{theme}")
        window.key("p")

        window.shot(f"compare-beside-again{theme}")
        drawn_by("the curtain", lambda: click(mouse, COLUMN + 100, ways))
        mouse.move(WIDTH - 1, HEIGHT - 1)
        curtain = window.shot(f"compare-curtain{theme}")
        carry(mouse, (middle, 200), (middle - 150, 200))
        mouse.left(0)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        dragged = window.shot(f"compare-dragged{theme}")
        changed = difference(curtain, dragged, COLUMN + 1)
        print(f"a curtain that is dragged: {changed:.1%} of the picture changed")
        if changed < 0.01:
            fail("the line does not follow the hand")
        window.is_idle()

        # The list is walked: the bookcase stays.
        click(mouse, COLUMN + 40, ways)
        click(mouse, COLUMN - 150, 136)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"compare-walked{theme}")
        screen(environment, 1100, 700, 1)
        window.shot(f"compare-1100{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        window.key("Down")
        window.shot(f"compare-walked-back{theme}")
        window.key("x")
        left = window.shot(f"compare-left{theme}")
        changed = difference(alone, left, COLUMN + 1)
        print(f"without the other model again: {changed:.2%} of the picture changed")
        if changed > 0.01:
            fail("the model does not come back to where it was")

        # Without its arms, beside the chair as it is written.
        window.key("Return")
        window.key("p")
        window.shot(f"compare-tab{theme}")
        # Those of the armrests are in sight in a higher window, as in `settings`. The false mouse counts in
        # shares of the screen.
        high = 1200
        arms = settings_top(high, 1000) + 3 * 26 + 5 * 31 + 15
        screen(environment, WIDTH, high, 1)
        window.is_drawn()
        drawn_by("a chair without arms", lambda: click(mouse, WIDTH - PANEL + 115, arms * HEIGHT // high))
        screen(environment, WIDTH, HEIGHT, 1)
        window.is_drawn()
        mouse.move(WIDTH // 2, 120)
        window.names(["ctrl"], "Without arms", "-s", "500", "-k", "Return", "-s", "500").wait()
        # The message is over the panel, for four seconds.
        time.sleep(6)
        # The first line is the chair as it is now.
        drawn_by("the chair as written", lambda: chosen_by("Home", "Down"))
        window.shot(f"compare-variant{theme}")
        window.is_idle()
        window.key("x")
        drawn_by("the chair as it is now", lambda: chosen_by("Home"))
        window.shot(f"compare-now{theme}")
        window.is_idle()
        if any(path.read_bytes() != bytes for path, bytes in before.items()):
            fail("a comparison changes a file")
    mouse.move(WIDTH - 1, HEIGHT - 1)


def references(binary, folder, home, environment, mouse, theme=""):
    """Tries a picture beside a chair, then over it, keeps it with its camera, and changes it."""
    opened = pathlib.Path(home, "references")
    opened.mkdir()
    chair = shutil.copy(ASSETS / "demo/chair.glb", opened / "chair.glb")
    # As another tool would give it: from another side, and not in the folder.
    photo = pathlib.Path(home, "shop_window.png")
    render = [binary, "render", chair, "--driver", "software"]
    side = ["--camera", '{"target":[0,0.45,0],"yaw":60,"pitch":14,"distance":2.4,"field_of_view":40}']
    subprocess.check_call([*render, *side, "--size", "900x700", "--output", photo], env=environment)
    row, over, keep = HEIGHT - BAR - 23, 95, WIDTH - 34

    def files():
        return {path: path.read_bytes() for path in opened.glob("kassets/references/[!.]*")}

    def text():
        return next(iter(opened.glob("kassets/references/*.toml"))).read_text()

    with Kassets(binary, folder, environment, opened) as window:

        def held(*keys, glance=None):
            """What is pressed while R is held, in one go."""
            words = ["wtype", "-s", "500", "-P", "r", "-s", "500"]
            for key in keys:
                words += ["-k", key, "-s", "200"]
            keyboard = subprocess.Popen([*words, "-s", "3000", "-p", "r", "-s", "500"], env=environment)
            time.sleep(1.5 + 0.2 * len(keys))
            if glance:
                window.glance(glance)
            keyboard.wait()

        window.model(f"reference-none{theme}")
        # In its own tab, the line has the width of the window.
        window.key("Return")
        alone = window.shot(f"reference-alone{theme}")
        with open(photo, "rb") as picture:
            subprocess.run(["wl-copy", "--type", "image/png"], stdin=picture, env=environment, check=True)
        window.key("v", "ctrl")
        tried = window.shot(f"reference-tried{theme}")
        changed = difference(alone, tried, 0)
        if changed < 0.1:
            fail("the picture is not there")
        window.is_idle()
        if files():
            fail("a picture is in the project before it is asked for")

        click(mouse, over, row)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        laid = window.shot(f"reference-over{theme}")
        if difference(tried, laid, 0) < 0.1:
            fail("the picture is not laid over the model")
        held(*["Left"] * 6, "minus", "minus", glance=f"reference-held{theme}")
        moved = window.shot(f"reference-moved{theme}")
        if difference(laid, moved, 0) < 0.02:
            fail("the key does not move the picture")

        def names():
            click(mouse, keep, row)
            mouse.move(WIDTH - 1, HEIGHT - 1)
            words = ["wtype", "-s", "1500", "Shop window", "-s", "500"]
            subprocess.check_call(words, env=environment)

        window.comes(f"reference-name{theme}", names)
        window.key("Return")
        # The message is over the end of the line, for eight seconds.
        time.sleep(10)
        kept = window.shot(f"reference-kept{theme}")
        if len(files()) != 2 or 'name = "Shop window"' not in text():
            fail(f"the picture is not kept: {list(files())}")
        before = files()
        written = folder / f"reference-command{theme}.png"
        by = ["--reference", "Shop window", "--with-reference", "--size", "1280x650"]
        subprocess.check_call([*render, *by, "--output", written], env=environment)

        # The model is turned: the reference is as it was, and its camera is in the list.
        window.key("4")
        window.is_drawn()
        window.comes(f"reference-list{theme}", lambda: window.key("r", "shift"))
        window.key("Return")
        back = window.shot(f"reference-back{theme}")
        changed = difference(kept, back, 0)
        if changed > 0.01:
            fail("the camera of the reference does not come back")
        if files() != before:
            fail("turning the model writes the reference")

        held(*["Right"] * 4)
        window.shot(f"reference-changed{theme}")
        if files() != before:
            fail("a change of a reference is saved before it is asked for")
        screen(environment, 700, 700, 1)
        window.shot(f"reference-700{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        # The button is where it is clicked once the window has its size again.
        window.shot(f"reference-wide{theme}")
        click(mouse, keep, row)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        until("the change on the disk", 20, lambda: files() != before)
        window.key("z", "ctrl")
        until("the reference as it was", 20, lambda: files() == before)
    mouse.move(WIDTH - 1, HEIGHT - 1)


def inside(binary, folder, home, environment, mouse, theme=""):
    """Stands in a closed room, where the usual light does not come, and lights the inside of it."""
    opened = pathlib.Path(home, "rooms")
    opened.mkdir()
    room(opened / "room.gltf")

    def red(picture):
        seen = [red for _, red in reds(picture, COLUMN + 1)]
        return sum(seen) / len(seen)

    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"inside-room{theme}")
        # The eyes are 3 m from the middle, and the walls 4 m.
        window.key("e")
        before = window.shot(f"inside-before{theme}")
        window.key("i", "shift")
        after = window.shot(f"inside-after{theme}")
        window.is_idle()
        print(f"in the room: {red(before):.0f} of red in the usual light, then {red(after):.0f}")
        if red(after) < red(before) + 40:
            fail("the key does not light the inside of the room")
        # The names of the views have no room, then the button has none.
        for wide in [1100, 900]:
            screen(environment, wide, 700, 1)
            window.shot(f"inside-{wide}{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        window.key("Return")
        window.shot(f"inside-tab{theme}")
        window.key("i", "shift")
        window.shot(f"inside-tab-usual{theme}")
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


def pixels(binary, folder, home, environment, mouse, theme=""):
    """Tries sharp textures, keeps them for the project, takes that back, and follows another tool."""
    opened = pathlib.Path(home, "pixels")
    incomplete(opened)
    maps = opened / "maps"
    maps.mkdir()
    light_and_dark = [bytes([230, 200, 120]), bytes([40, 60, 110])]
    (maps / "plate_color.png").write_bytes(painted(8, lambda x, y: light_and_dark[(x + y) % 2]))
    (maps / "plate_normal.png").write_bytes(painted(8, lambda x, y: bytes([128, 128, 255])))
    shutil.copy(ASSETS / "demo/chair.glb", opened / "chair.glb")
    said = opened / "kassets.toml"
    # What keeps it, in the bar of a tab, which is as wide as the window.
    keep = WIDTH - 513, HEIGHT - BAR // 2

    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"pixels-first{theme}")
        # The chair comes first.
        window.key("Down")
        smooth = window.model(f"pixels-smooth{theme}")
        window.key("i")
        tried = window.shot(f"pixels-tried{theme}")
        window.is_idle()
        changed = difference(smooth, tried, COLUMN + 1)
        print(f"sharp textures: {changed:.1%} of the picture changed")
        if changed < 0.01:
            fail("the key does not show the pixels of the texture")
        # What keeps it has less and less room, then what says it has none.
        for wide in [1100, 900]:
            screen(environment, wide, 700, 1)
            window.shot(f"pixels-{wide}{theme}")
            window.key("e")
            window.shot(f"pixels-{wide}-eyes{theme}")
            window.key("e")
        screen(environment, WIDTH, HEIGHT, 1)
        window.key("Return")
        window.shot(f"pixels-tab{theme}")
        if said.exists():
            fail("a filter that is only tried is written")

        click(mouse, *keep)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        until("the line of the project", 20, said.exists)
        time.sleep(1)
        window.glance(f"pixels-kept{theme}")
        if said.read_text() != '[render]\ntextures = "sharp"\n':
            fail(f"the project does not say it: {said.read_text()}")
        # The message goes, and the small pictures are made again.
        time.sleep(6)
        window.key("w", "ctrl")
        window.shot(f"pixels-kept-library{theme}")
        window.is_idle()
        window.key("z", "ctrl")
        until("the project as it was", 20, lambda: not said.exists())
        time.sleep(6)
        window.shot(f"pixels-undone{theme}")

        # Smooth again, then another tool writes the line.
        window.key("i")
        before = window.shot(f"pixels-smooth-again{theme}")
        said.write_text('[render]\ntextures = "sharp"\n')
        drawn = len(window.drawn())
        until("what another tool says", 60, lambda: len(window.drawn()) > drawn)
        followed = window.shot(f"pixels-followed{theme}")
        window.is_idle()
        if difference(before, followed, COLUMN + 1) < 0.01:
            fail("what another tool writes is not followed")


def height_over(picture, is_light, top):
    """The middle of the number of the height, over the picture: the label that is the farthest to the
    right. A label is a flat block of the colour of a card, which nothing in the studio has."""
    wide, pixels = picture
    found = []
    for y in range(top, len(pixels) // 3 // wide - BAR * 2):
        start = None
        for x in range(wide):
            at = (y * wide + x) * 3
            red, green, blue = pixels[at : at + 3]
            is_card = max(red, green, blue) - min(red, green, blue) < 8
            is_card = is_card and (red > 225 if is_light else red < 45)
            if is_card and start is None:
                start = x
            if not is_card and start is not None:
                if 30 <= x - start <= 130:
                    found.append((x, start, y))
                start = None
    if not found:
        fail("no number is over the picture")
    last = max(end for end, _, _ in found)
    rows = [(start, y) for end, start, y in found if end > last - 12]
    left = min(start for start, _ in rows)
    return (left + last) // 2, sum(y for _, y in rows) // len(rows)


def sizing(binary, folder, home, environment, mouse, theme=""):
    """Types the height of a model on its picture, takes that back, and types what makes no sense."""
    opened = pathlib.Path(home, "sizing")
    opened.mkdir()
    box(opened / "stool.gltf", 0.45, 0.87, 0.4)
    said = opened / "kassets.toml"
    away = WIDTH - 1, HEIGHT - 1

    def types(*words):
        """In one go: a field is done with once the keyboard is gone."""
        command = ["wtype", "-s", "500", *words, "-s", "500"]
        return subprocess.Popen(command, env=environment)

    def height(picture):
        return height_over(picture, bool(theme), TABS + LINE + 4)

    def moved(one, other):
        """The share of the model's picture that changed."""
        inside = (without_edge(it, TABS + LINE + 4, HEIGHT - FOOT - 4) for it in (one, other))
        return difference(*inside, 0)

    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"size-library{theme}")
        # In its tab, which is as wide as the window.
        window.key("Return")
        window.key("s")
        mouse.move(*away)
        before = window.shot(f"size-numbers{theme}")
        window.is_idle()
        at = height(before)
        mouse.move(*at)
        # Longer than what a tooltip waits.
        time.sleep(1.5)
        window.glance(f"size-pointed{theme}")

        click(mouse, *at)
        typed = types("77", "-s", "3000", "-k", "Return")
        time.sleep(2)
        window.glance(f"size-typed{theme}")
        if said.exists():
            fail("a size is written before Enter")
        typed.wait()
        mouse.move(*away)
        until("the line of the project", 20, said.exists)
        time.sleep(1.5)
        window.glance(f"size-corrected{theme}")
        if said.read_text() != '[scale]\n"stool.gltf" = 0.885\n':
            fail(f"the project does not say it: {said.read_text()}")
        # The message goes: what is over the picture says that the model is corrected.
        time.sleep(6)
        corrected = window.shot(f"size-corrected-rest{theme}")
        window.is_idle()
        if moved(before, corrected) < 0.005:
            fail("the model has the size it had")

        window.key("z", "ctrl")
        until("the project as it was", 20, lambda: not said.exists())
        time.sleep(8)
        undone = window.shot(f"size-undone{theme}")
        if moved(before, undone) > 0.002:
            fail("the model is not as it was")

        click(mouse, *height(undone))
        typed = types("0", "-k", "Return", "-s", "3000", "-k", "Escape")
        time.sleep(2.5)
        window.glance(f"size-refused{theme}")
        typed.wait()
        if said.exists():
            fail("a length of nothing is written")

        # Another tool writes it while someone looks: the eyes stay where they are.
        window.key("e")
        mouse.move(*away)
        window.shot(f"size-eyes{theme}")
        drawn = len(window.drawn())
        said.write_text('[scale]\n"stool.gltf" = 2\n')
        until("what another tool says", 60, lambda: len(window.drawn()) > drawn)
        window.shot(f"size-eyes-corrected{theme}")

        # Little room: a field by the edge of the picture is whole.
        window.key("e")
        screen(environment, 700, 460, 1)
        low = window.shot(f"size-low{theme}")
        click(mouse, *height(low))
        typed = types("0 cm", "-k", "Return", "-s", "3000", "-k", "Escape")
        time.sleep(2.5)
        window.glance(f"size-low-field{theme}")
        typed.wait()
        screen(environment, WIDTH, HEIGHT, 1)


def files(binary, folder, home, environment, mouse, theme=""):
    """The files of a project apart from its scripts, then a folder of files that gets a script."""
    opened, alone = pathlib.Path(home, "workshop"), pathlib.Path(home, "shelves")
    for place in [opened / "shelves", alone]:
        place.mkdir(parents=True)
        bookcase(place / "bookcase.gltf", 5, 8)
        box(place / "low_box.gltf", 0.9, 0.4, 0.5)
    shutil.copytree(ASSETS / "demo/textures", opened / "textures")
    for name in ["chair.kasset", "caster.kasset", "chair.glb"]:
        shutil.copy(ASSETS / "demo" / name, opened / name)
    for place in [opened, alone]:
        subprocess.check_call([binary, "trust", place], env=environment, stdout=subprocess.DEVNULL)
    # In the column: the objects, every model, the checks, one category, then the files. The rows of the files
    # have no title.
    top = TABS + 46
    every, apart, first = top + 28 + 14, top + 3 * 28 + 12 + 28 + 12 + 14, top + 23

    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"files-models{theme}")
        window.key("Down")
        model = window.model(f"files-model{theme}")
        window.key("x")
        window.shot(f"files-compare{theme}")
        window.key("Escape")
        click(mouse, 80, apart)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"files-apart{theme}")
        click(mouse, CATEGORIES + 150, first)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        file = window.model(f"files-file{theme}")
        window.is_idle()
        if difference(model, file, COLUMN + 1) < 0.05:
            fail("a file is chosen among the files and is not in the picture")
        window.key("g")
        window.shot(f"files-grid{theme}")
        window.key("g")
        click(mouse, 80, every)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.find("bookcase")
        window.glance(f"files-elsewhere{theme}")

    with Kassets(binary, folder, environment, alone) as window:
        before = window.model(f"files-alone{theme}")
        script = "return ka.model({ version = 1, make = function()\n\t"
        script += "return ka.part('stool', { ka.box(0.4, 0.45, 0.4) })\nend })\n"
        (alone / "stool.kasset").write_text(script)
        time.sleep(5)
        after = window.shot(f"files-first-script{theme}")
        changed = difference(before, after, COLUMN + 1)
        print(f"the first script beside a file: {changed:.2%} of the picture changed")
        if changed > 0.01:
            fail("what is looked at does not stay when the first script comes")
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


def eyes(binary, folder, home, environment, mouse, theme=""):
    """Keeps an eye level under a name, looks from it at another model, renames it and deletes it."""
    opened = pathlib.Path(home, "eyes")
    opened.mkdir()
    shutil.copy(ASSETS / "demo/chair.glb", opened / "a.glb")
    shutil.copy(ASSETS / "demo/chair_simple.glb", opened / "b.glb")
    # The numbers are over the bar, and `Keep` is at their end.
    row, keep = HEIGHT - BAR - 23, COLUMN + 690

    def files():
        return {path: path.read_text() for path in opened.glob("kassets/views/*.toml")}

    with Kassets(binary, folder, environment, opened) as window:

        def typed(*words):
            subprocess.check_call(["wtype", "-s", "500", *words, "-s", "500"], env=environment)

        def named(name, glance, count):
            """What is typed once `Keep` is clicked, for the project to have so many views."""

            def names():
                click(mouse, keep, row)
                mouse.move(WIDTH - 1, HEIGHT - 1)
                typed("-s", "1000", name)

            window.comes(glance, names)
            window.key("Return")
            until(f"{count} views", 20, lambda: len(files()) == count)

        def listed(glance):
            window.is_drawn()
            window.comes(glance, lambda: window.key("e", "shift"))

        window.model(f"eyes-first{theme}")
        window.key("e")
        window.key("4")
        window.shot(f"eyes-tried{theme}")
        window.is_idle()
        if files():
            fail("a view is kept before it is asked for")
        named("Across the table", f"eyes-name{theme}", 1)
        # The message is over the bar, for four seconds.
        time.sleep(6)
        window.shot(f"eyes-kept{theme}")
        window.is_idle()
        if [text.count('name = "Across the table"') for text in files().values()] != [1]:
            fail(f"the view is not kept: {files()}")
        # The side with the longest name: the line of the list has room for it.
        window.key("1")
        window.is_drawn()
        named("From the counter", f"eyes-name-again{theme}", 2)
        # Its message too: one that goes would be taken for the list that comes.
        time.sleep(6)

        # Another model, from the view of the first one.
        window.key("Down")
        other = window.shot(f"eyes-other{theme}")
        listed(f"eyes-list{theme}")
        typed("-k", "Home", "-k", "Down", "-k", "Return")
        worn = window.shot(f"eyes-worn{theme}")
        changed = difference(other, worn, COLUMN + 1)
        print(f"the view of the other model: {changed:.1%} of the picture changed")
        if changed < 0.05:
            fail("the view that is chosen in the list is not taken")
        # The name has no room, then the numbers have none.
        for wide in [1100, 900]:
            screen(environment, wide, 700, 1)
            window.shot(f"eyes-{wide}{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        window.shot(f"eyes-1280{theme}")

        listed(f"eyes-list-worn{theme}")
        window.key("F2")
        time.sleep(1)
        window.glance(f"eyes-rename{theme}")
        typed("On a chair", "-k", "Return")
        is_renamed = lambda: any('name = "On a chair"' in text for text in files().values())
        until("the new name of the view", 20, is_renamed)
        window.key("Escape")
        listed(f"eyes-renamed{theme}")
        window.key("Delete")
        until("the end of the view", 20, lambda: len(files()) == 1)
        window.key("Escape")
        window.shot(f"eyes-deleted{theme}")
        window.key("z", "ctrl")
        time.sleep(10)
        window.shot(f"eyes-back{theme}")
        window.is_idle()
        if len(files()) != 2:
            fail(f"the view does not come back: {files()}")


def scripts(binary, folder, home, environment, mouse, theme=""):
    """The first model that a script makes, then what is wrong with some."""
    opened = pathlib.Path(home, "workshop")
    shutil.copytree(ASSETS / "demo/textures", opened / "textures")
    for name in ["chair.kasset", "caster.kasset"]:
        shutil.copy(ASSETS / "demo" / name, opened / name)
    (opened / "endless.kasset").write_text("while true do end\nreturn ka.model({})\n")
    (opened / "stool.kasset").write_text("local seat = nil\nlocal high = seat.high\nreturn ka.model({})\n")
    chair = opened / "chair.kasset"
    trusted = pathlib.Path(home, "kassets/trusted.toml")
    middle = COLUMN + (WIDTH - COLUMN) // 2

    with Kassets(binary, folder, environment, opened) as window:
        window.key("Down")
        window.shot(f"script-asks{theme}")
        window.is_idle()
        if window.drawn() or trusted.exists():
            fail("a script runs before it is asked")
        # The button is under the words, whose height is that of their lines.
        for y in range(440, 600, 12):
            click(mouse, middle, y)
            time.sleep(0.5)
            if trusted.exists():
                break
        else:
            fail("no button lets the scripts run")
        mouse.move(WIDTH - 1, HEIGHT - 1)
        until("the chair", 60, window.drawn)
        first = window.model(f"script-model{theme}")
        window.is_idle()

        # Written beside and renamed, as many editors do.
        def save(text):
            beside = opened / ".chair.tmp"
            beside.write_text(text)
            beside.rename(chair)

        text = chair.read_text()
        lines = text.splitlines(keepends=True)
        save("".join([*lines[:9], "local wide = = 2\n", *lines[9:]]))
        stale = window.changed(f"script-stale{theme}", first, COLUMN + 1)
        window.is_idle()
        changed = difference(first, stale, COLUMN + 1)
        print(f"a script saved wrong: {changed:.1%} of the picture changed")
        if changed >= 0.2:
            fail("the last model does not stay under what is wrong")
        save(text)
        until(
            "the chair as it was",
            60,
            lambda: difference(first, window.shot(f"script-right{theme}"), COLUMN + 1) < 0.005,
        )

        # It is stopped after five seconds: it is looked at before.
        window.key("Down")
        time.sleep(1)
        window.glance(f"script-runs{theme}")
        window.key("End")
        time.sleep(2)
        window.shot(f"script-wrong{theme}")
        window.is_idle()

    # The first model of a folder, which takes its time: what is on its way is said over nothing.
    opened = pathlib.Path(home, "awaited")
    opened.mkdir()
    (opened / "endless.kasset").write_text("while true do end\nreturn ka.model({})\n")
    crate(opened / "stool.kasset")
    subprocess.check_call([binary, "trust", opened], env=environment, stdout=subprocess.DEVNULL)
    with Kassets(binary, folder, environment, opened) as window:
        # It is stopped after five seconds: it is looked at before.
        time.sleep(1.5)
        window.glance(f"script-awaited{theme}")
        if window.drawn():
            fail("there is a picture before the first model")
        window.key("Down")
        window.model(f"script-first{theme}")
        # The other one, as a guest.
        words = ["-k", "x", "-s", "1500", "-k", "End", "-s", "1000", "-k", "Return", "-s", "500"]
        subprocess.check_call(["wtype", "-s", "500", *words], env=environment)
        # The list leaves first.
        time.sleep(1.5)
        window.glance(f"script-guest-awaited{theme}")


def behind(binary, folder, home, environment, mouse, theme=""):
    """A script that fails in a window that Kassets was updated under: it says it there, and in a notice."""
    opened = pathlib.Path(home, "updated")
    opened.mkdir()
    stool = opened / "stool.kasset"
    wrong = "local seat = nil\nlocal high = seat.high\nreturn ka.model({})\n"
    stool.write_text(wrong)
    subprocess.check_call([binary, "trust", opened], env=environment, stdout=subprocess.DEVNULL)
    # A copy of its own, whose place is taken: the binary of the run stays as it is.
    program = pathlib.Path(home, "bin/kassets")
    program.parent.mkdir()
    shutil.copy(binary, program)

    with Kassets(program, folder, environment, opened) as window:
        time.sleep(2)
        before = window.shot(f"behind-before{theme}")
        # What answers as a newer version would: it is asked nothing else.
        newer = program.with_name(".kassets.new")
        newer.write_text('#!/bin/sh\necho "kassets 9.9.9 (stable, 000000000000)"\n')
        newer.chmod(0o755)
        newer.rename(program)
        # Saved again, as editors do: the script fails again, and the file is looked at then.
        beside = opened / ".stool.tmp"
        beside.write_text(wrong + "\n")
        beside.rename(stool)
        # The window says that Kassets was updated.
        window.changed(f"behind{theme}", before, COLUMN + 1)


def exports(binary, folder, home, environment, mouse, theme=""):
    """The exports of a chair, one that is kept for it and undone, then forty of one script."""
    opened = pathlib.Path(home, "workshop")
    shutil.copytree(ASSETS / "demo/textures", opened / "textures")
    for name in ["chair.kasset", "caster.kasset"]:
        shutil.copy(ASSETS / "demo" / name, opened / name)
    chair, stool = opened / "chair.kasset", opened / "stool.kasset"
    made = "ka.part('stool', {{ ka.box({}, 0.45, 0.4) }})"
    top = "return ka.model({{ version = 1, make = function()\n\treturn " + made + "\nend }})\n"
    stool.write_text(top.format(0.4))
    said = lambda *words: subprocess.check_call([binary, *words], env=environment, stdout=subprocess.DEVNULL)
    said("trust", opened)
    for more in [[], ["--detail", "light"], ["--to", opened / "textures/chair_for_the_shop.fbx"]]:
        said("export", chair, *more)
    names = [f"stand_{number:02}" for number in range(39)] + ["a_stand_" + "of_the_long_table_" * 5 + "end"]
    for name in names:
        said("export", stool, "--to", opened / f"{name}.glb")
    pill, over = WIDTH - 100, TABS + LINE // 2
    metal = HEIGHT - BAR - FOOT - 27

    with Kassets(binary, folder, environment, opened) as window:
        # The row of the script, the first of the objects once the list is whole: a key is lost while the
        # window is busy. The exports are not in it.
        window.shot(f"export-opened{theme}")
        click(mouse, CATEGORIES + 150, TABS + HEAD + 23)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.model(f"export-none{theme}")
        window.is_idle()
        # Two are out of date, one of which is made again, and one is somebody else's from now on.
        chair.write_text(chair.read_text() + "-- another line\n")
        said("export", chair)
        (opened / "chair-light.glb").write_bytes(b"by hand")
        time.sleep(5)
        window.shot(f"export-late{theme}")
        window.key("Return")
        window.shot(f"export-tab{theme}")
        click(mouse, pill, over)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        time.sleep(1)
        window.glance(f"export-list{theme}")
        window.key("Escape")

        # What is tried is kept first, under a name that is asked.
        click(mouse, WIDTH // 2, 420)
        window.shot(f"export-part{theme}")
        click(mouse, WIDTH - PANEL + 160, metal)
        mouse.move(WIDTH // 2, 120)
        window.shot(f"export-tried{theme}")
        click(mouse, pill, over)
        time.sleep(4)
        window.glance(f"export-keep{theme}")
        kept = opened / "chair-metal-seat.glb"
        words = ["-s", "500", "-k", "Return", "-s", "1500", "Metal seat"]
        words += ["-s", "500", "-k", "Return", "-s", "500"]
        subprocess.check_call(["wtype", *words], env=environment)
        until("the export of what is kept", 60, kept.exists)
        time.sleep(1)
        window.glance(f"export-done{theme}")
        window.key("z", "ctrl")
        until("the export taken back", 20, lambda: not kept.exists())
        time.sleep(1)
        window.glance(f"export-undone{theme}")
        window.key("w", "ctrl")
        window.shot(f"export-closed{theme}")
        click(mouse, CATEGORIES + 150, TABS + HEAD + 23)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.key("End")
        time.sleep(2)
        stool.write_text(top.format(0.5))
        time.sleep(5)
        window.shot(f"export-forty{theme}")
        click(mouse, pill, over)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        time.sleep(1)
        window.glance(f"export-forty-list{theme}")
        window.key("Escape")
        screen(environment, 1100, 700, 1)
        window.shot(f"export-1100{theme}")
        # The false mouse counts in shares of the screen.
        click(mouse, (pill - WIDTH + 1100) * WIDTH // 1100, over * HEIGHT // 700)
        time.sleep(1)
        window.glance(f"export-1100-list{theme}")
        window.key("Escape")
        screen(environment, WIDTH, HEIGHT, 1)
        window.shot(f"export-wide{theme}")
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


def script_side(binary, folder, home, environment, mouse, theme=""):
    """The text of a script, in the place of the parts of its model."""
    opened = pathlib.Path(home, "drawings")
    shutil.copytree(ASSETS / "demo/textures", opened / "textures")
    for name in ["chair.kasset", "caster.kasset"]:
        shutil.copy(ASSETS / "demo" / name, opened / name)
    chair = opened / "chair.kasset"
    trusted = pathlib.Path(home, "kassets/trusted.toml")
    beside = WIDTH - SCRIPT

    with Kassets(binary, folder, environment, opened) as window:
        window.key("Down")
        # The model has its tab: there is no room for the three beside each other.
        window.key("e", "ctrl")
        window.glance(f"script-read{theme}")
        window.is_idle()
        if window.drawn() or trusted.exists():
            fail("a script runs when it is only read")
        for y in range(420, 600, 12):
            click(mouse, beside // 2, y)
            time.sleep(0.5)
            if trusted.exists():
                break
        else:
            fail("no button lets the scripts run beside the text")
        mouse.move(beside // 2, HEIGHT - 1)
        until("the chair", 60, window.drawn)
        first = window.shot(f"script-beside{theme}")
        window.is_idle()

        # The second tab.
        click(mouse, beside + 150, TABS + LINE + HEAD + 17)
        mouse.move(beside // 2, HEIGHT - 1)
        other = window.shot(f"script-used{theme}")
        changed = difference(first, other, beside)
        print(f"the script it uses: {changed:.1%} of the window changed")
        if changed < 0.02:
            fail("the script that is used is not shown")
        click(mouse, beside + 50, TABS + LINE + HEAD + 17)
        mouse.move(beside // 2, HEIGHT - 1)

        text = chair.read_text()
        lines = text.splitlines(keepends=True)
        chair.write_text("".join([*lines[:9], "\t-- Lit a moment.\n", *lines[9:]]))
        time.sleep(1)
        window.glance(f"script-lit{theme}")
        chair.write_text("".join([*lines[:9], "local wide = = 2\n", *lines[9:]]))
        time.sleep(3)
        window.shot(f"script-line{theme}")
        chair.write_text(text)
        time.sleep(3)

        screen(environment, 1100, HEIGHT, 1)
        window.shot(f"script-1100{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        back = window.shot(f"script-back{theme}")
        window.key("e", "ctrl")
        parts = window.shot(f"script-parts{theme}")
        window.is_idle()
        # Only what the panel leaves is not the same.
        changed = difference(back, parts, beside)
        print(f"from the script to the parts: {changed:.1%} of the window changed")
        if changed < 0.05:
            fail("the parts do not take the place of the script")


def inscribed(binary, folder, home, environment, mouse, theme=""):
    """Writes what is tried on a chair in its script, but for a lean that is computed there, saves it, then
    looks at the same menu with a variant."""
    opened = pathlib.Path(home, "inscribed")
    shutil.copytree(ASSETS / "demo/textures", opened / "textures")
    shutil.copy(ASSETS / "demo/caster.kasset", opened)
    text = (ASSETS / "demo/chair.kasset").read_text()
    text = text.replace("return ka.model({", "local LEAN = 9\n\nreturn ka.model({")
    text = text.replace('ka.angle("lean", 9,', 'ka.angle("lean", LEAN,')
    chair = opened / "chair.kasset"
    chair.write_text(text)
    subprocess.check_call([binary, "trust", opened], env=environment, stdout=subprocess.DEVNULL)
    # The lines of the settings, as in `settings`, in a window high enough for all of them, and the menu of
    # their title with its second entry. The false mouse counts in shares of the screen.
    high = 1200
    top, line = settings_top(high, 1000), WIDTH - PANEL + 100
    width, lean, arms = top + 26 + 15, top + 2 * 26 + 4 * 31 + 15, top + 3 * 26 + 5 * 31 + 15
    width, lean, arms = (y * HEIGHT // high for y in (width, lean, arms))
    menu, entry = (WIDTH - 23, (top - 18) * HEIGHT // high), (WIDTH - 80, (top + 49) * HEIGHT // high)
    beside = WIDTH - SCRIPT

    def typed():
        texts = pathlib.Path(home, "kassets/texts").glob("*.toml")
        return "".join(path.read_text() for path in texts)

    with Kassets(binary, folder, environment, opened) as window:

        def drawn_by(what, act):
            before = len(window.drawn())
            act()
            until(f"{what} in the picture", 60, lambda: len(window.drawn()) > before)

        window.model(f"inscribed-first{theme}")
        window.key("Down")
        window.model(f"inscribed-chair{theme}")
        window.key("Return")
        window.shot(f"inscribed-tab{theme}")
        window.key("p")
        window.shot(f"inscribed-written{theme}")
        screen(environment, WIDTH, high, 1)
        window.is_drawn()
        drawn_by("a wider chair", lambda: click(mouse, line + 50, width))
        drawn_by("a chair that leans", lambda: click(mouse, line + 60, lean))
        drawn_by("a chair without arms", lambda: click(mouse, line + 15, arms))
        mouse.move(WIDTH // 2, 120)
        window.shot(f"inscribed-tried{theme}")
        click(mouse, *menu)
        window.shot(f"inscribed-menu{theme}")
        click(mouse, *entry)
        screen(environment, WIDTH, HEIGHT, 1)
        mouse.move(beside // 2, HEIGHT - 1)
        until("the text that says them", 60, lambda: "LEAN" in typed())
        time.sleep(1.5)
        window.glance(f"inscribed-text{theme}")
        # Its quotes are written with a sign before them there.
        now = typed().replace("\\", "")
        if '"arms", false,' not in now or '"lean", LEAN,' not in now or '"width", 0.50,' in now:
            fail("the text does not say what was tried")
        if chair.read_text() != text:
            fail("a setting is written in the script before it is saved")
        # The message goes away by itself.
        time.sleep(10)
        window.shot(f"inscribed-after{theme}")
        window.is_idle()
        window.key("s", "ctrl")
        until("the script saved", 20, lambda: '"arms", false,' in chair.read_text())
        time.sleep(8)
        window.shot(f"inscribed-saved{theme}")

        # What is left is kept in a variant, whose settings are not for the script.
        window.key("e", "ctrl")
        window.names(["ctrl"], "Leaning", "-s", "500", "-k", "Return", "-s", "500").wait()
        until("a variant", 20, lambda: len(list(opened.glob("kassets/variants/*.toml"))) == 1)
        time.sleep(8)
        screen(environment, WIDTH, high, 1)
        window.is_drawn()
        click(mouse, *menu)
        window.shot(f"inscribed-variant{theme}")
        window.key("Escape")
        window.is_idle()
        screen(environment, WIDTH, HEIGHT, 1)
    mouse.move(WIDTH - 1, HEIGHT - 1)


STOOL = """\
local wide = 0.4
local deep = 0.3
local leg = require("./leg")

local wood = ka.material("wood", { tint = "#b98a5a", roughness = 0.6 })

return ka.model({
	version = 1,
	make = function()
		local things = { ka.box(wide, 0.03, deep, { round = 0.008 }):move(0, 0.42, 0):paint(wood) }
		for _, x in { -1, 1 } do
			for _, z in { -1, 1 } do
				table.insert(things, leg(0.41):move(x * (wide / 2 - 0.03), 0.205, z * (deep / 2 - 0.03)):paint(wood))
			end
		end
		return ka.part("stool", things)
	end,
})
"""
LEG = """\
return function(high)
	return ka.box(0.028, high, 0.028, { round = 0.004 })
end
"""


def new_script(binary, folder, home, environment, mouse, theme=""):
    """A script that is started from the window, in an empty folder and beside others."""
    opened = pathlib.Path(home, "workshop")
    (opened / "seats").mkdir(parents=True)
    trusted = pathlib.Path(home, "kassets/trusted.toml")
    beside = WIDTH - SCRIPT

    def ask(words, *ends):
        """The name of a script, typed in the popover that a key opens. In one go, as any field."""
        keys = ["-M", "ctrl", "-k", "n", "-m", "ctrl", "-s", "800", words]
        return subprocess.Popen(["wtype", "-s", "500", *keys, "-s", "3000", *ends], env=environment)

    with Kassets(binary, folder, environment, opened) as window:
        window.shot(f"new-empty{theme}")
        window.is_idle()
        keyboard = ask("chair", "-k", "Return", "-s", "1500")
        time.sleep(3)
        window.glance(f"new-first{theme}")
        if list(opened.glob("*.kasset")):
            fail("a script is written before it is asked for")
        keyboard.wait()
        chair = opened / "chair.kasset"
        until("the first script", 20, chair.exists)
        window.glance(f"new-read{theme}")
        if window.drawn() or trusted.exists():
            fail("a new script runs in a project that is not trusted")
        for y in range(420, 600, 12):
            click(mouse, beside // 2, y)
            time.sleep(0.5)
            if trusted.exists():
                break
        else:
            fail("no button lets the scripts run beside the text")
        mouse.move(beside // 2, HEIGHT - 1)
        until("the first model", 60, window.drawn)
        window.shot(f"new-made{theme}")
        window.is_idle()

        # From the tab of a model: the library is there first. The text would keep the key.
        window.key("Escape")
        keyboard = ask("chair", "-k", "Return", "-s", "500", "-k", "Escape", "-s", "500")
        time.sleep(3.5)
        window.glance(f"new-taken{theme}")
        keyboard.wait()

        keyboard = ask("seats/arm", "-k", "Return", "-s", "3000")
        keyboard.wait()
        until("the second script", 20, (opened / "seats/arm.kasset").exists)
        window.glance(f"new-beside{theme}")
        # The text has the keys of its own until it is left.
        window.key("Escape")
        window.key("z", "ctrl")
        until("the script taken away", 20, lambda: not (opened / "seats/arm.kasset").exists())
        time.sleep(1)
        window.glance(f"new-undone{theme}")
        if not chair.exists():
            fail("the other script went with it")


def lost_text(binary, folder, home, environment, mouse, theme=""):
    """Texts that were not saved, and whose scripts are gone."""
    opened = pathlib.Path(home, "lost")
    (opened / "seats").mkdir(parents=True)
    (opened / "leg.luau").write_text(LEG)
    (opened / "stool.kasset").write_text(STOOL)
    texts = pathlib.Path(home, "kassets/texts")
    texts.mkdir(parents=True, exist_ok=True, mode=0o700)
    texts.chmod(0o700)
    typed = STOOL.replace("wide = 0.4", "wide = 0.7")

    def keep(script):
        """What a window leaves of a text that is not saved: see `kassets_core::unsaved`."""
        path = os.path.realpath(opened / script)
        number = 0xCBF29CE484222325
        for byte in path.encode():
            number = (number ^ byte) * 0x100000001B3 % 2**64
        lines = {"script": path, "model": path, "base": "0", "text": typed}
        # A text of JSON is one of TOML.
        said = "".join(f"{key} = {json.dumps(value)}\n" for key, value in lines.items())
        with open(os.open(texts / f"{number:016x}.toml", os.O_CREAT | os.O_WRONLY, 0o600), "w") as file:
            file.write("version = 1\n" + said)

    for script in ["arm.kasset", "seats/chair.kasset", "tables/desk.kasset"]:
        keep(script)
    chair = opened / "seats/chair.kasset"
    # The two buttons at the head of what is over the window, from its right side.
    give_up, save = (WIDTH - 200, 66), (WIDTH - 118, 66)
    # The button of each message, in the middle of the top: under the line of the model, then at the very
    # top, once something is over the window.
    see, undo = (WIDTH // 2 + 140, 120), (WIDTH // 2 + 112, 36)

    with Kassets(binary, folder, environment, opened) as window:
        window.shot(f"lost-said{theme}")
        window.is_idle()
        click(mouse, *see)
        window.shot(f"lost-seen{theme}")
        window.is_idle()
        # The keyboard is on the list.
        window.key("Down")
        window.shot(f"lost-second{theme}")
        click(mouse, *save)
        until("the script made again", 20, chair.exists)
        if chair.read_text() != typed:
            fail("the script is not made again as it was typed")
        # The next text takes its place.
        time.sleep(1)
        window.glance(f"lost-saved{theme}")
        click(mouse, *give_up)
        time.sleep(1)
        window.glance(f"lost-given-up{theme}")
        if len(list(texts.glob("*.toml"))) != 1:
            fail("a text that is saved, or given up, is still kept")
        click(mouse, *undo)
        time.sleep(1)
        window.glance(f"lost-back{theme}")
        if len(list(texts.glob("*.toml"))) != 2:
            fail("the text that was given up does not come back")
        window.key("Escape")
        window.shot(f"lost-left{theme}")
        if (opened / "arm.kasset").exists() or (opened / "tables").exists():
            fail("a script is made that nobody saved")


def typing(binary, folder, home, environment, mouse, theme=""):
    """A script that is typed in, and what becomes of its text."""
    opened = pathlib.Path(home, "typed")
    opened.mkdir()
    stool = opened / "stool.kasset"
    stool.write_text(STOOL)
    (opened / "leg.luau").write_text(LEG)
    trusted = pathlib.Path(home, "kassets/trusted.toml")
    beside = WIDTH - SCRIPT

    def digit(figure):
        """Another last figure on the line of the caret."""
        keys = ["-k", "End", "-s", "100", "-k", "BackSpace", "-s", "100", figure, "-s", "500"]
        subprocess.check_call(["wtype", "-s", "500", *keys], env=environment)
        mouse.move(beside // 2, HEIGHT - 1)
        time.sleep(2)

    with Kassets(binary, folder, environment, opened) as window:
        window.key("Down")
        window.key("e", "ctrl")
        for y in range(420, 600, 12):
            click(mouse, beside // 2, y)
            time.sleep(0.5)
            if trusted.exists():
                break
        else:
            fail("no button lets the scripts run beside the text")
        mouse.move(beside // 2, HEIGHT - 1)
        until("the stool", 60, window.drawn)
        first = window.shot(f"typing-first{theme}")
        window.key("e", "ctrl")
        window.key("e", "ctrl")
        digit("7")
        typed = window.shot(f"typing-unsaved{theme}")
        window.is_idle()
        if stool.read_text() != STOOL:
            fail("what is typed is written")
        changed = difference(first, typed, 0)
        print(f"a line that is typed: {changed:.1%} of the window changed")
        if changed < 0.01:
            fail("what is typed is not seen")
        window.crash()

    with Kassets(binary, folder, environment, opened, is_again=True) as window:
        until("the stool", 60, window.drawn)
        window.key("e", "ctrl")
        time.sleep(1)
        window.shot(f"typing-again{theme}")
        # The button of the exports, on the line over the picture.
        click(mouse, WIDTH - 100, TABS + LINE // 2)
        mouse.move(beside // 2, HEIGHT - 1)
        window.shot(f"typing-export{theme}")
        window.key("Escape")
        window.key("w", "ctrl")
        window.shot(f"typing-closed{theme}")
        window.is_idle()
        window.key("Escape")
        # Another tool writes the same file.
        stool.write_text(STOOL.replace("deep = 0.3", "deep = 0.5"))
        time.sleep(3)
        window.shot(f"typing-both{theme}")
        if "0.7" in stool.read_text():
            fail("the text is written over another one")
        # The last of the two buttons, at the end of the line over the text.
        click(mouse, WIDTH - 50, TABS + LINE + HEAD + TABS + 22)
        window.key("s", "ctrl")
        time.sleep(1)
        window.glance(f"typing-saved{theme}")
        mouse.move(beside // 2, HEIGHT - 1)
        if stool.read_text() != STOOL.replace("wide = 0.4", "wide = 0.7"):
            fail("the text is not saved")
        window.shot(f"typing-after{theme}")
        # The message goes away by itself.
        time.sleep(10)
        window.is_idle()


def wrong(binary, folder, home, environment, mouse, theme=""):
    """What is said of a script that is wrong, beside its text and over its model."""
    opened = pathlib.Path(home, "wrong")
    opened.mkdir()
    stool, leg = opened / "stool.kasset", opened / "leg.luau"
    stool.write_text(STOOL)
    leg.write_text(LEG)
    trusted = pathlib.Path(home, "kassets/trusted.toml")
    beside = WIDTH - SCRIPT
    # The message, over the foot of the panel.
    message = HEIGHT - BAR - FOOT - 18

    def away():
        mouse.move(beside // 2, HEIGHT - 1)

    def last(letter):
        """Another last letter on the line of the caret."""
        keys = ["-k", "End", "-s", "100", "-k", "BackSpace", "-s", "100", letter, "-s", "500"]
        subprocess.check_call(["wtype", "-s", "500", *keys], env=environment)
        time.sleep(2)

    with Kassets(binary, folder, environment, opened) as window:
        window.key("Down")
        window.key("e", "ctrl")
        for y in range(420, 600, 12):
            click(mouse, beside // 2, y)
            time.sleep(0.5)
            if trusted.exists():
                break
        else:
            fail("no button lets the scripts run beside the text")
        away()
        until("the stool", 60, window.drawn)
        window.key("e", "ctrl")
        window.key("e", "ctrl")
        right = window.shot(f"wrong-before{theme}")

        last("x")
        typed = window.shot(f"wrong-typed{theme}")
        changed = difference(right, typed, beside)
        print(f"a text that is wrong: {changed:.1%} of the panel changed")
        if changed < 0.01:
            fail("what is wrong is not said beside the text")
        click(mouse, WIDTH - 23, message)
        away()
        window.shot(f"wrong-whole{theme}")
        window.key("e", "ctrl")
        window.shot(f"wrong-parts{theme}")
        window.key("e", "ctrl")
        last("4")
        window.shot(f"wrong-right{theme}")

        leg.write_text(LEG.replace("ka.box", "ka.bax"))
        time.sleep(3)
        other = window.shot(f"wrong-other{theme}")
        click(mouse, beside + 150, message)
        away()
        gone_to = window.shot(f"wrong-line{theme}")
        changed = difference(other, gone_to, beside)
        print(f"the line in the other script: {changed:.1%} of the panel changed")
        if changed < 0.02:
            fail("the message does not open the script that is wrong")
        leg.write_text(LEG)
        time.sleep(3)

        # It is stopped after five seconds: it is looked at before.
        stool.write_text("while true do end\n" + STOOL)
        time.sleep(2)
        window.glance(f"wrong-runs{theme}")
        time.sleep(6)
        window.shot(f"wrong-long{theme}")


# Three drawers of one line, as high together as the plinth under them, which another script makes: a
# click over the middle of the picture is on a drawer, and one under it on the plinth.
DRESSER = """\
local plinth = require("./plinth")

local wide = 0.6
local high = 0.14
local wood = ka.material("wood", { tint = "#b98a5a", roughness = 0.6 })
local dark = ka.material("dark", { tint = "#4a4642", roughness = 0.7 })

local function drawer(i)
	return ka.box(wide, high - 0.01, 0.4, { round = 0.01 }):move(0, 0.4 + high * (i - 0.5), 0)
end

return ka.model({
	version = 1,
	make = function()
		local things = { plinth(wide, dark) }
		for i = 1, 3 do
			table.insert(things, ka.part("drawer", { drawer(i):paint(wood) }))
		end
		return ka.part("dresser", things)
	end,
})
"""
PLINTH = """\
return function(wide, paint)
	return ka.part("plinth", { ka.box(wide, 0.4, 0.4, { round = 0.01 }):move(0, 0.2, 0):paint(paint) })
end
"""


def lines(binary, folder, home, environment, mouse, theme=""):
    """From a line of a script to the parts it makes, and from a part to its lines."""
    opened = pathlib.Path(home, "lines")
    opened.mkdir()
    (opened / "dresser.kasset").write_text(DRESSER)
    (opened / "plinth.luau").write_text(PLINTH)
    trusted = pathlib.Path(home, "kassets/trusted.toml")
    beside = WIDTH - SCRIPT

    def away():
        mouse.move(beside // 2, HEIGHT - 1)

    def pictured(one, other):
        """The share of the picture, without the panel, that is not the same."""
        pairs = zip(reds(one, 0), reds(other, 0))
        pairs = [(a[1], b[1]) for a, b in pairs if a[0] % WIDTH < beside]
        return sum(abs(a - b) > 8 for a, b in pairs) / len(pairs)

    with Kassets(binary, folder, environment, opened) as window:
        window.key("Down")
        window.key("e", "ctrl")
        for y in range(420, 600, 12):
            click(mouse, beside // 2, y)
            time.sleep(0.5)
            if trusted.exists():
                break
        else:
            fail("no button lets the scripts run beside the text")
        away()
        until("the dresser", 60, window.drawn)
        # Out of the text and in it again, for the keyboard.
        window.key("e", "ctrl")
        window.key("e", "ctrl")
        before = window.shot(f"lines-before{theme}")

        # The caret, on the line of the three drawers.
        down = DRESSER[: DRESSER.index("table.insert")].count("\n")
        keys = ["-k", "Down", "-s", "60"] * down
        subprocess.check_call(["wtype", "-s", "500", *keys, "-s", "500"], env=environment)
        caret = window.shot(f"lines-caret{theme}")
        changed = pictured(before, caret)
        print(f"the parts of a line: {changed:.2%} of the picture changed")
        if changed < 0.001:
            fail("the line of the caret does not outline its parts")
        window.is_idle()

        # A drawer, then the plinth, whose lines are in the other script.
        click(mouse, beside // 2, 340)
        away()
        drawer = window.shot(f"lines-part{theme}")
        changed = difference(caret, drawer, beside)
        print(f"the lines of a part: {changed:.2%} of the panel changed")
        if changed < 0.005:
            fail("the part that is chosen does not mark its lines")
        click(mouse, beside // 2, 500)
        away()
        plinth = window.shot(f"lines-other{theme}")
        changed = difference(drawer, plinth, beside)
        print(f"the lines in the other script: {changed:.2%} of the panel changed")
        if changed < 0.02:
            fail("the part of another script does not open its tab")
        window.key("e", "ctrl")
        window.shot(f"lines-button{theme}")
        window.is_idle()


def same(binary, folder, home, environment, mouse, theme=""):
    """Chooses the five casters of the chair from one of them, and hides them all at once."""
    opened = pathlib.Path(home, "same")
    opened.mkdir()
    (opened / "chair.glb").write_bytes((MODELS / "demo/chair.glb").read_bytes())
    mouse.move(WIDTH - 1, HEIGHT - 1)
    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"same-closed{theme}")
        window.key("Return")
        window.shot(f"same-tab{theme}")
        # A material of a caster, then the caster.
        click(mouse, 575, 641)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"same-material{theme}")
        window.key("u")
        one = window.shot(f"same-one{theme}")
        window.key("a")
        everyone = window.shot(f"same-all{theme}")
        changed = difference(one, everyone, 0)
        print(f"all that are the same: {changed:.2%} of the window changed")
        if changed < 0.002:
            fail("the key does not choose the parts that are the same")
        window.key("h")
        hidden = window.shot(f"same-hidden{theme}")
        if difference(everyone, hidden, 0) < 0.002:
            fail("the parts that are the same are not hidden")
        window.key("z", "ctrl")
        back = window.shot(f"same-back{theme}")
        left = difference(everyone, back, 0)
        print(f"after one step back: {left:.2%} of the window is not as before")
        if left > 0.002:
            fail("one step does not bring them all back")
        # An armrest, and what is said of the other one over the button.
        window.key("Escape")
        click(mouse, 540, 358)
        window.shot(f"same-armrest{theme}")
        window.key("u")
        mouse.move(WIDTH - 115, 434)
        window.shot(f"same-mirrored{theme}")
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"same-two{theme}")
        window.is_idle()


# A room with two rows of lamps, that it makes itself, and three stools of another script.
ROOM = """\
local stool = require("./stool_with_a_long_name.kasset")

local lamp = ka.model({
	version = 1,
	make = function()
		return ka.part("lamp", {
			ka.part("foot", { ka.box(0.06, 1.2, 0.06):move(0, 0.6, 0) }),
			ka.part("head", { ka.box(0.3, 0.2, 0.3):move(0, 1.3, 0) }),
		})
	end,
})

-- The first one is too long for the panel, and the last two have none.
local labels = {
	"The lamp that is seen first when the door opens, with the old shade that was mended twice",
	"Lamp by the door",
}

local function row(name, z)
	local all = {}
	for i = 1, 4 do
		table.insert(all, lamp:make():move(i - 2.5, 0, z):named("lamp_" .. i, { label = labels[i] }))
	end
	return ka.part(name, all)
end

return ka.model({
	version = 1,
	make = function()
		local low = stool:make({ height = 0.35, wide = true })
		return ka.part("room", {
			row("front", 1),
			row("back", -1),
			low:move(-0.6, 0, 0):named("stool_left"),
			low:move(0.6, 0, 0):named("stool_right"),
			stool:make():named("stool_in_the_middle"),
			ka.part("floor", { ka.box(5, 0.04, 3):move(0, -0.02, 0) }),
		})
	end,
})
"""
STOOL_OF_THE_ROOM = """\
return ka.model({
	version = 1,
	settings = {
		ka.length("height", 0.5, { min = 0.2, max = 1 }),
		ka.switch("wide", false),
	},
	make = function(s)
		local side = if s.wide then 0.5 else 0.3
		return ka.part("stool", {
			ka.part("seat", { ka.box(side, 0.06, side):move(0, s.height, 0) }),
			ka.part("leg", { ka.box(0.08, s.height, 0.08):move(0, s.height / 2, 0) }),
		})
	end,
})
"""


def made_of(binary, folder, home, environment, mouse, theme=""):
    """A model made of others: its list, what it is made of, one of its occurrences, and a narrow window."""
    opened = pathlib.Path(home, "made")
    opened.mkdir()
    (opened / "room.kasset").write_text(ROOM)
    (opened / "stool_with_a_long_name.kasset").write_text(STOOL_OF_THE_ROOM)
    trusted = pathlib.Path(home, "kassets/trusted.toml")
    with Kassets(binary, folder, environment, opened) as window:
        for y in range(420, 600, 12):
            click(mouse, COLUMN + (WIDTH - COLUMN) // 2, y)
            time.sleep(0.5)
            if trusted.exists():
                break
        else:
            fail("no button lets the scripts run")
        mouse.move(WIDTH - 1, HEIGHT - 1)
        until("the room", 60, window.drawn)
        window.key("Return")
        window.shot(f"made-of-tab{theme}")
        # The panel comes with the keyboard on its list, folded.
        window.key("p")
        listed = window.shot(f"made-of-list{theme}")
        window.is_idle()

        # The whole model, in a window where all that is said of it is in sight.
        window.key("Down")
        screen(environment, WIDTH, 1300, 1)
        both = window.shot(f"made-of-whole{theme}")
        window.is_idle()
        # Its unique triangles go over a limit, and those that are drawn have none.
        said = opened / "kassets.toml"
        said.write_text("[limits]\nunique_triangles = 60\n")
        over = window.changed(f"made-of-over{theme}", both, WIDTH - PANEL + 1, 0.003)
        said.unlink()
        window.changed(f"made-of-under{theme}", over, WIDTH - PANEL + 1, 0.003)
        screen(environment, WIDTH, HEIGHT, 1)
        whole = window.shot(f"made-of-low{theme}")

        # The first row, which is no occurrence, then its first lamp.
        window.key("Down")
        row = window.shot(f"made-of-row{theme}")
        window.key("Down")
        lamp = window.shot(f"made-of-lamp{theme}")
        for what, before, after in [("the whole model", listed, whole), ("a lamp", row, lamp)]:
            changed = difference(before, after, WIDTH - PANEL + 1)
            print(f"what is said of {what}: {changed:.2%} of the panel changed")
            if changed < 0.01:
                fail(f"nothing more is said of {what}")
        window.is_idle()
        screen(environment, 1100, 700, 1)
        window.shot(f"made-of-1100{theme}")
        window.is_idle()
        # Past the other lamps and the row behind, a stool has settings and a longer name.
        for _ in range(9):
            window.key("Down")
        window.shot(f"made-of-1100-stool{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        window.shot(f"made-of-stool{theme}")
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


def occurrence_around(binary, folder, home, environment, mouse, theme=""):
    """The foot of a lamp of the room, which says the occurrence it is in."""
    opened = pathlib.Path(home, "made")
    opened.mkdir()
    (opened / "room.kasset").write_text(ROOM)
    (opened / "stool_with_a_long_name.kasset").write_text(STOOL_OF_THE_ROOM)
    trusted = pathlib.Path(home, "kassets/trusted.toml")
    with Kassets(binary, folder, environment, opened) as window:
        for y in range(420, 600, 12):
            click(mouse, COLUMN + (WIDTH - COLUMN) // 2, y)
            time.sleep(0.5)
            if trusted.exists():
                break
        else:
            fail("no button lets the scripts run")
        mouse.move(WIDTH - 1, HEIGHT - 1)
        until("the room", 60, window.drawn)
        window.key("Return")
        window.key("p")
        # The whole model, the front row, then its third lamp, which has no label.
        for _ in range(5):
            window.key("Down")
        lamp = window.shot(f"around-lamp{theme}")
        # Unfolded, then its first part.
        window.key("Right")
        window.key("Right")
        foot = window.shot(f"around-foot{theme}")
        changed = difference(lamp, foot, WIDTH - PANEL + 1)
        print(f"a part of the lamp: {changed:.2%} of the panel changed")
        if changed < 0.01:
            fail("nothing is said of the part of the lamp")
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


# Three crates that one line places, the first one red and the last one blue.
CRATES = """\
local crate = require("./yard_crate.kasset")
local COLOURS = { "red", "grey", "blue" }

return ka.model({
	version = 1,
	make = function()
		local things = { ka.part("slab", { ka.box(6, 0.1, 4):move(0, -0.05, 0) }) }
		for i = 1, 3 do
			local one = crate:make({ colour = COLOURS[i] })
			table.insert(things, one:move(1.6 * i - 3.2, 0, 0):named("crate_" .. i))
		end
		return ka.part("yard", things)
	end,
})
"""
CRATE_OF_THREE = """\
local TINTS = { grey = "#8f8b84", red = "#d01818", blue = "#1830d0" }

return ka.model({
	version = 1,
	settings = { ka.choice("colour", "grey", { "grey", "red", "blue" }) },
	make = function(s)
		local paint = ka.material("paint_" .. s.colour, { tint = TINTS[s.colour] })
		return ka.part("crate", { ka.box(0.8, 0.8, 0.8):move(0, 0.4, 0):paint(paint) })
	end,
})
"""


def placing(binary, folder, home, environment, mouse, theme=""):
    """A crate of a loop that is dragged by its lid onto another one, turned by a key, and saved."""
    opened = pathlib.Path(home, "yard")
    opened.mkdir()
    script, places = opened / "yard.kasset", opened / "yard.placed.toml"
    script.write_text(CRATES)
    (opened / "yard_crate.kasset").write_text(CRATE_OF_THREE)
    trust = [binary, "trust", opened]
    subprocess.check_call(trust, env=environment, stdout=subprocess.DEVNULL)

    def lid(picture, colour):
        """The middle of what is red, or blue, in the picture of the model."""
        wide, pixels = picture
        found = []
        for y in range(TABS + LINE, HEIGHT - BAR):
            for x in range(1, WIDTH - PANEL):
                at = 3 * (y * wide + x)
                others = max(pixels[at + other] for other in range(3) if other != colour)
                if pixels[at + colour] > others + 50:
                    found.append((x, y))
        if len(found) < 400:
            fail(f"a crate is not seen: {len(found)} pixels of its colour")
        return tuple(round(sum(one) / len(found)) for one in zip(*found))

    mouse.move(WIDTH - 1, HEIGHT - 1)
    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"placing-none{theme}")
        window.key("Return")
        # From above, the lids are nearly all that is seen of the crates.
        window.key("6")
        window.key("g")
        before = window.shot(f"placing-mode{theme}")
        red, blue = lid(before, 0), lid(before, 2)
        print(f"the red crate is at {red}, the blue one at {blue}")
        # The keyboard comes for that key while the button is down: the pointer is then said again without it.
        carry(mouse, red, blue)
        window.key("Escape")
        mouse.left(0)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        given = lid(window.shot(f"placing-given-back{theme}"), 0)
        if max(abs(now - was) for now, was in zip(given, red)) > 3:
            fail(f"Escape does not give the crate back: it is at {given}")
        carry(mouse, red, blue)
        window.now(f"placing-held{theme}")
        mouse.left(0)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.key("r")
        turned = window.shot(f"placing-turned{theme}")
        changed = difference(before, turned, 1)
        print(f"a crate on another one: {changed:.2%} of the window changed")
        if places.exists() or script.read_text() != CRATES:
            fail("a piece that is moved is written before it is saved")
        window.key("1")
        window.shot(f"placing-on-another{theme}")
        window.is_idle()
        window.key("s", "ctrl")
        text = until("the places", 60, lambda: places.exists() and places.read_text())
        print(text)
        place = re.search(r'key = "yard/crate_1"\nat = \[(\S+), (\S+), (\S+)\]\n', text)
        if not place or "\nturn = 15\n" not in text or text.count("[[placed]]") != 1:
            fail("the text does not say where the crate is")
        x, y, z = map(float, place.groups())
        if abs(x - 1.6) > 0.35 or y != 0.8 or abs(z) > 0.35:
            fail(f"the crate is not on the blue one: {x}, {y}, {z}")
        until("the line", 60, lambda: 'placed = "./yard.placed.toml",' in script.read_text())
        window.shot(f"placing-saved{theme}")
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


# A red crate with a small box on it, and a blue one.
PILE = """\
local crate = require("./yard_crate.kasset")
local box = require("./yard_box.kasset")

return ka.model({
	version = 1,
	make = function()
		return ka.part("yard", {
			ka.part("slab", { ka.box(8, 0.1, 6):move(0, -0.05, 0) }),
			crate:make({ colour = "red" }):move(-1.6, 0, 0):named("crate_1"),
			crate:make({ colour = "blue" }):move(1.6, 0, 0):named("crate_2"),
			box:make():move(-1.6, 0.8, 0):named("box"),
		})
	end,
})
"""
SMALL_BOX = """\
return ka.model({
	version = 1,
	make = function()
		return ka.part("box", { ka.box(0.4, 0.4, 0.4):move(0, 0.2, 0) })
	end,
})
"""


def piling(binary, folder, home, environment, mouse, theme=""):
    """A crate that goes with what stands on it, in line with another one, then a box that is put down by
    the list and repeated."""
    opened = pathlib.Path(home, "pile")
    opened.mkdir()
    places = opened / "yard.placed.toml"
    (opened / "yard.kasset").write_text(PILE)
    (opened / "yard_crate.kasset").write_text(CRATE_OF_THREE)
    (opened / "yard_box.kasset").write_text(SMALL_BOX)
    trust = [binary, "trust", opened]
    subprocess.check_call(trust, env=environment, stdout=subprocess.DEVNULL)

    def middle(picture, colour):
        """The middle of what is red, or blue, in the picture of the model."""
        found = coloured(picture, colour)
        return tuple(round(sum(one) / len(found)) for one in zip(*found))

    def coloured(picture, colour):
        """The pixels that are red, or blue, in the picture of the model."""
        wide, pixels = picture
        found = []
        for y in range(TABS + LINE, HEIGHT - BAR):
            for x in range(1, WIDTH - PANEL):
                at = 3 * (y * wide + x)
                others = max(pixels[at + other] for other in range(3) if other != colour)
                if pixels[at + colour] > others + 50:
                    found.append((x, y))
        if len(found) < 400:
            fail(f"a crate is not seen: {len(found)} pixels of its colour")
        return found

    def bright(picture, x, rows):
        """How many pixels are nearly white in a narrow column: the label beside a line is white too."""
        wide, pixels = picture
        all_of = (pixels[3 * (y * wide + at) :][:3] for y in rows for at in range(x - 3, x + 4))
        return sum(min(one) > 225 for one in all_of)

    mouse.move(WIDTH - 1, HEIGHT - 1)
    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"piling-none{theme}")
        window.key("Return")
        window.key("6")
        out = window.shot(f"piling-out{theme}")
        window.key("g")
        before = window.shot(f"piling-mode{theme}")
        # `Place` is lit in the bar, and `Put down` comes at its right.
        wide = before[0]
        row = range(HEIGHT - BAR + 4, HEIGHT - 4)
        lit = [
            x
            for x in range(WIDTH)
            if any(
                abs(out[1][3 * (y * wide + x)] - before[1][3 * (y * wide + x)]) > 30 for y in row
            )
        ]
        if not lit:
            fail("nothing comes in the bar with the mode")
        put_down = (max(lit) - 12, HEIGHT - BAR // 2)

        red, blue = middle(before, 0), middle(before, 2)
        metre = (blue[0] - red[0]) / 3.2
        print(f"the red crate is at {red}, the blue one at {blue}, a metre is {metre:.0f} pixels")
        # By a corner, as the box that stands on it is nearer to the eye than it, to a place in front of
        # the blue one, some pixels aside.
        start = (red[0] - 0.3 * metre, red[1] + 0.32 * metre)
        end = (start[0] + blue[0] - red[0] + 1, start[1] + blue[1] - red[1] + 1.4 * metre)
        carry(mouse, start, end)
        between = range(round(blue[1] + 0.5 * metre), round(blue[1] + 0.9 * metre))

        def lined_up():
            held = window.now(f"piling-lined-up{theme}")
            # The two crates are as wide: their sides line up with their middles, and the line goes by one of them.
            across = [x for x, _ in coloured(held, 2)]
            columns = [min(across), blue[0], max(across)]
            lines = [bright(held, x, between) - bright(before, x, between) for x in columns]
            print(f"the line between the two crates, by the left, the middle and the right: {lines} pixels")
            return held if max(lines) >= 8 else None

        # The crate is there an image before its line.
        until("the line between the two crates", 30, lined_up)
        mouse.left(0)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        piled = window.shot(f"piling-piled{theme}")

        click(mouse, *put_down)
        window.shot(f"piling-list{theme}")
        window.key("Down")
        window.key("Return")
        window.shot(f"piling-new{theme}")
        # Behind the blue one, as far as the red one is before it.
        red, blue = middle(piled, 0), middle(piled, 2)
        free = (blue[0], 2 * blue[1] - red[1])
        mouse.move(*free)
        window.now(f"piling-under-the-pointer{theme}")
        click(mouse, *free)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        window.shot(f"piling-put-down{theme}")
        window.key("d", "ctrl")
        window.key("1")
        window.shot(f"piling-repeated{theme}")
        window.is_idle()
        if places.exists():
            fail("a piece is written before it is saved")
        window.key("s", "ctrl")
        text = until("the places", 60, lambda: places.exists() and places.read_text())
        print(text)
        if text.count('model = "./yard_box.kasset"') != 2 or text.count("[[placed]]") != 4:
            fail("the text has not the two that moved and the two that were put down")
        crate, box = (
            re.search(rf'key = "yard/{key}"\nat = \[(\S+), (\S+), (\S+)\]\n', text)
            for key in ("crate_1", "box")
        )
        if not crate or not box:
            fail("the box did not go with the crate")
        # In line with the blue one to the millimetre, which the hand was not.
        if crate[1] != "1.6" or box[1] != "1.6" or box[2] != "0.8" or crate[3] != box[3]:
            fail("the pile is not in line with the blue crate")
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


# A blue crate between a green shed and a gate whose leaf opens over the place beside it.
MET = """\
local crate = require("./yard_crate.kasset")
local gate = require("./yard_gate.kasset")
local shed = require("./yard_shed.kasset")

return ka.model({
	version = 1,
	make = function()
		return ka.part("yard", {
			ka.part("slab", { ka.box(7, 0.1, 4):move(0, -0.05, 0) }),
			gate:make():move(-2.6, 0, -0.9):named("gate"),
			crate:make({ colour = "blue" }):named("crate"),
			shed:make():move(2.4, 0, 0):named("shed"),
		})
	end,
})
"""
GATE_OF_MET = """\
return ka.model({
	version = 1,
	settings = { ka.angle("open", 0, { min = 0, max = 90 }) },
	motions = { ka.motion("open", "open", 0, 90, { seconds = 1 }) },
	make = function(s)
		local leaf = ka.part("leaf", { ka.box(1.2, 1, 0.06):move(0.6, 0.6, 0) })
		return ka.part("gate", {
			ka.part("post", { ka.box(0.1, 1.2, 0.1):move(-0.05, 0.6, 0) }),
			leaf:turn("y", -s.open),
		})
	end,
})
"""
SHED_OF_MET = """\
return ka.model({
	version = 1,
	make = function()
		local paint = ka.material("paint", { tint = "#18a030" })
		return ka.part("shed", { ka.box(1.2, 0.7, 1.2):move(0, 0.35, 0):paint(paint) })
	end,
})
"""


def met(binary, folder, home, environment, mouse, theme=""):
    """A crate that is dragged in a shed is red, and said. Dragged in front of a gate it is amber, and the gate
    opens up to it."""
    opened = pathlib.Path(home, "yard")
    opened.mkdir()
    for name, text in [
        ("yard", MET),
        ("yard_crate", CRATE_OF_THREE),
        ("yard_gate", GATE_OF_MET),
        ("yard_shed", SHED_OF_MET),
    ]:
        (opened / f"{name}.kasset").write_text(text)
    trust = [binary, "trust", opened]
    subprocess.check_call(trust, env=environment, stdout=subprocess.DEVNULL)

    def coloured(picture, colour):
        """The pixels of the picture of the model that have this colour."""
        wide, pixels = picture
        found = []
        for y in range(TABS + LINE + 80, HEIGHT - BAR):
            for x in range(1, WIDTH - PANEL):
                at = 3 * (y * wide + x)
                others = max(pixels[at + other] for other in range(3) if other != colour)
                if pixels[at + colour] > others + 50:
                    found.append((x, y))
        print(f"{len(found)} pixels of the colour {colour}")
        return found

    def middle(picture, colour):
        """The middle of what has this colour in the picture of the model. None when there is too little."""
        found = coloured(picture, colour)
        if len(found) < 400:
            return None
        return tuple(round(sum(one) / len(found)) for one in zip(*found))

    mouse.move(WIDTH - 1, HEIGHT - 1)
    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"met-none{theme}")
        window.key("Return")
        # From above: a metre is as long everywhere on the lids.
        window.key("6")
        window.key("g")
        before = window.shot(f"met-mode{theme}")
        crate, shed = middle(before, 2), coloured(before, 1)
        if not crate or len(shed) < 400:
            fail("the crate or the shed is not seen")
        # The shed goes past the place of the panel, where nothing is looked at: by its top, which is whole.
        metre = (max(y for _, y in shed) - min(y for _, y in shed)) / 1.2

        def alt():
            """Alt, held for a few seconds: the crate lines up with nothing, and goes where it is let go."""
            held = subprocess.Popen(["wtype", "-M", "alt", "-s", "8000", "-m", "alt"], env=window.environment)
            time.sleep(1)
            return held

        # Lined up, its side would stop at the side of the shed.
        held = alt()
        carry(mouse, crate, (round(crate[0] + 1.6 * metre), crate[1]))
        if middle(window.now(f"met-held{theme}"), 2) is None:
            fail("the crate has another colour while it is held")
        mouse.left(0)
        held.wait()
        mouse.move(WIDTH - 1, HEIGHT - 1)
        # It stands against the shed: the keys push it in.
        for _ in range(3):
            window.key("Right")

        def is_red():
            picture = window.now(f"met-through{theme}")
            return middle(picture, 0) and not middle(picture, 2)

        until("the crate that goes through the shed is red", 30, is_red)
        through = window.shot(f"met-through{theme}")
        red = middle(through, 0)

        # The panel of the crate came: the picture is narrower. A place in metres is found in it by the shed, whose
        # right side is at 3 m, and whose top goes from -0.6 m to 0.6 m.
        green = coloured(through, 1)
        right, top, bottom = max(x for x, _ in green), min(y for _, y in green), max(y for _, y in green)
        metre = (bottom - top) / 1.2

        def place(x, z):
            return (round(right + (x - 3) * metre), round((top + bottom) / 2 + z * metre))

        # The leaf of the gate goes from -2.6 m to -1.4 m, and turns toward the crate.
        beside = place(-1.9, 0)
        held = alt()
        carry(mouse, red, beside)
        mouse.left(0)
        held.wait()
        mouse.move(WIDTH - 1, HEIGHT - 1)

        def is_amber():
            wide, pixels = window.now(f"met-in-the-way{theme}")
            at = 3 * (beside[1] * wide + beside[0])
            colour = tuple(pixels[at : at + 3])
            print(f"the crate in front of the gate is {colour}")
            return colour[0] > colour[1] > colour[2] and colour[0] >= colour[2] + 60

        # The script of the gate runs alone for its movement.
        until("the crate in the way of the gate is amber", 60, is_amber)
        wide, pixels = window.shot(f"met-in-the-way{theme}")

        def moved(picture):
            """How many pixels around the gate are not as when it is closed."""
            count = 0
            (west, north), (east, south) = place(-2.6, -1), place(-1.3, 1)
            for y in range(north, south):
                for x in range(west, east):
                    at = 3 * (y * wide + x)
                    count += abs(picture[1][at] - pixels[at]) > 40
            print(f"around the gate: {count} pixels changed")
            return count

        def middle_of_line():
            """The middle of the line, by what it has at the left of its words: one colour from top to bottom."""
            x, top = (WIDTH - PANEL) // 2 - 272, TABS + LINE + 30
            of = [pixels[3 * (y * wide + x) :][:3] for y in range(HEIGHT // 2)]
            first = next(y for y in range(top, 0, -1) if of[y - 1] != of[top])
            last = next(y for y in range(top, HEIGHT // 2 - 1) if of[y + 1] != of[top])
            print(f"the line is from {first} to {last}")
            return (first + last) // 2

        def opens():
            """Whether the gate opens, in the second that its movement takes. Once it began, it is waited for:
            one image may take a second, and another click would close it."""
            start = time.monotonic()
            end = start + 1.5
            while time.monotonic() < end:
                count = moved(window.now(f"met-seen{theme}"))
                if count > 200:
                    return True
                if count:
                    end = start + 15
            return False

        # `See it` is the first button at the right of the words. Its colours are those of the theme, so it is
        # looked for by what it does.
        high = middle_of_line()
        for x in range(550, 880, 14):
            click(mouse, x, high)
            if opens():
                break
        else:
            fail("the gate does not open")
        mouse.move(WIDTH - 1, HEIGHT - 1)
        # It stays there.
        if moved(window.shot(f"met-seen{theme}")) < 200:
            fail("the gate does not stay where it meets the crate")
        window.is_idle()
        window.key("Escape")
        if moved(window.shot(f"met-closed{theme}")) > 200:
            fail("the gate does not close")
    mouse.move(WIDTH - 1, HEIGHT - 1)


# Four wheels, one of them wide, a handle that stays in its script, and a pallet.
TROLLEY = """\
local wheel = require("./parts/wheel.kasset")
local pallet = require("./pallet.kasset")
local handle = ka.model({ version = 1, make = function()
	return ka.part("handle", { ka.box(0.05, 0.6, 0.05) })
end })
return ka.model({
	version = 1,
	make = function()
		local one = wheel:make()
		return ka.part("trolley", {
			ka.part("deck", { ka.box(1, 0.05, 0.6):move(0, 0.2, 0) }),
			one:move(-0.4, 0, -0.25):named("wheel_1"),
			one:move(0.4, 0, -0.25):named("wheel_2"),
			one:move(-0.4, 0, 0.25):named("wheel_3"),
			wheel:make({ wide = true }):move(0.4, 0, 0.25):named("wheel_4"),
			handle:make():move(0.5, 0.5, 0),
			pallet:make():move(0, 0.25, 0),
		})
	end,
})
"""
WHEEL = """\
local hub = require("./hub.kasset")
return ka.model({
	version = 1,
	settings = { ka.switch("wide", false) },
	make = function(s)
		local tyre = ka.part("tyre", { ka.box(s.wide and 0.2 or 0.1, 0.3, 0.3) })
		return ka.part("wheel", { tyre, hub:make():named("hub") })
	end,
})
"""
HUB = """\
return ka.model({ version = 1, make = function()
	return ka.part("hub", { ka.box(0.12, 0.1, 0.1) })
end })
"""
PALLET = """\
return ka.model({ version = 1, make = function()
	return ka.part("pallet", { ka.box(0.9, 0.12, 0.5) })
end })
"""


def objects(binary, folder, home, environment, mouse, theme=""):
    """The objects of a yard: a trolley with its pieces folded under it, then unfolded in the list and in
    the grid, what uses a wheel in the panel, and the list at its narrowest."""
    opened = pathlib.Path(home, "yard")
    (opened / "carts/parts").mkdir(parents=True)
    (opened / "old").mkdir()
    (opened / "carts/trolley.kasset").write_text(TROLLEY)
    (opened / "carts/parts/wheel.kasset").write_text(WHEEL)
    (opened / "carts/parts/hub.kasset").write_text(HUB)
    (opened / "carts/pallet.kasset").write_text(PALLET)
    # Another one of the same name: the folder of the first stays beside what it places.
    (opened / "old/trolley.kasset").write_text(PALLET)
    trusted = pathlib.Path(home, "kassets/trusted.toml")
    with Kassets(binary, folder, environment, opened) as window:
        for y in range(420, 600, 12):
            click(mouse, COLUMN + (WIDTH - COLUMN) // 2, y)
            time.sleep(0.5)
            if trusted.exists():
                break
        else:
            fail("no button lets the scripts run")
        mouse.move(WIDTH - 1, HEIGHT - 1)
        until("a model", 60, window.drawn)
        # The pictures of the list, and with them what the scripts place.
        window.is_drawn()
        # The first row, for the list to have the keyboard: there are two objects, and no title over them.
        click(mouse, CATEGORIES + 150, TABS + HEAD + 23)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        listed = window.shot(f"objects-list{theme}")
        window.key("Right")
        unfolded = window.shot(f"objects-unfolded{theme}")
        changed = difference(listed, unfolded, CATEGORIES + 1)
        print(f"the pieces of the trolley: {changed:.2%} of the list and the picture changed")
        if changed < 0.005:
            fail("the trolley does not unfold")
        window.key("Right")
        window.shot(f"objects-piece{theme}")
        window.is_idle()
        window.key("g")
        window.shot(f"objects-grid{theme}")
        window.key("space")
        window.shot(f"objects-grid-folded{theme}")
        window.key("g")
        window.is_idle()

        # What uses the wheel, in the panel of its tab. It is found before the trolley, which is chosen.
        window.find("wheel")
        window.key("Up")
        window.shot(f"objects-found{theme}")
        window.key("Return")
        # The panel comes with the keyboard on its list: the whole model is its first line.
        window.key("p")
        window.key("Down")
        # High enough for all that is said of it to be in sight.
        screen(environment, WIDTH, 1300, 1)
        used = window.shot(f"objects-used-by{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        changed = difference(listed, used, WIDTH - PANEL + 1)
        print(f"the panel of the wheel: {changed:.2%} of it changed")
        window.is_idle()

        # The list at its narrowest, in the lowest window it is made for.
        click(mouse, 29, TABS // 2)
        mouse.move(WIDTH - 1, HEIGHT - 1)
        screen(environment, 900, 420, 1)
        window.shot(f"objects-narrow{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        window.is_idle()
    mouse.move(WIDTH - 1, HEIGHT - 1)


# A lamp and a table that have a point each, and a hook in the wall.
CORNER = """\
local lamp = require("./lamp.kasset")
local side_table = require("./side_table.kasset")

return ka.model({
	version = 1,
	make = function()
		return ka.part("corner", {
			side_table:make():move(0.5, 0, 0.3),
			lamp:make():named("lamp"),
			ka.part("wall", { ka.box(1.4, 1.8, 0.05) }):move(0.2, 0.9, -0.3),
			ka.point("hook"):move(0.6, 1.4, -0.27),
		})
	end,
})
"""
# A wall of hooks: their names would hide it.
HOOKS = """\
return ka.model({
	version = 1,
	make = function()
		local things: { Thing } = { ka.box(4, 2.4, 0.1) }
		for row = 1, 10 do
			for column = 1, 20 do
				table.insert(things, ka.point(`hook_{row}_{column}`):move(column * 0.19 - 2, row * 0.22 - 1.2, 0.05))
			end
		end
		return ka.part("hooks", things)
	end,
})
"""


def points(binary, folder, home, environment, mouse, theme=""):
    """The points of a model over its picture, the pivot of a part, and two hundred points."""
    opened = pathlib.Path(home, "points")
    opened.mkdir()
    (opened / "a_corner.kasset").write_text(CORNER)
    for name in ["lamp.kasset", "side_table.kasset"]:
        shutil.copy(ASSETS / "demo/corner" / name, opened / name)
    hooks = pathlib.Path(home, "hooks")
    hooks.mkdir()
    (hooks / "hooks.kasset").write_text(HOOKS)
    for folder_of_scripts in [opened, hooks]:
        trust = [binary, "trust", folder_of_scripts]
        subprocess.check_call(trust, env=environment, stdout=subprocess.DEVNULL)

    def shows(what, before, after, least):
        changed = difference(before, after, COLUMN + 1)
        print(f"{what}: {changed:.2%} of the picture changed")
        if changed < least:
            fail(f"{what}: nothing is seen of it")

    mouse.move(WIDTH - 1, HEIGHT - 1)
    with Kassets(binary, folder, environment, opened) as window:
        plain = window.model(f"points-none{theme}")
        window.key("p", "shift")
        shows("the points", plain, window.shot(f"points-named{theme}"), 0.001)
        window.is_idle()
        window.key("Return")
        window.key("p")
        whole = window.shot(f"points-tab{theme}")
        # The whole, the table, then the lamp, whose pivot is under its foot.
        for _ in range(3):
            window.key("Down")
        shows("a pivot", whole, window.shot(f"points-pivot{theme}"), 0.001)
        window.is_idle()
        # The bar has less and less room.
        for wide in [1100, 900]:
            screen(environment, wide, 700, 1)
            window.shot(f"points-{wide}{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        # The way each faces: seen from the front it comes at the eye, and from behind it goes away.
        for key, view in [("2", "front"), ("4", "back"), ("1", "three-quarters")]:
            window.key(key)
            window.shot(f"points-{view}{theme}")
        window.key("p", "shift")
        window.shot(f"points-gone{theme}")

    # More of them than there is room for names.
    with Kassets(binary, folder, environment, hooks) as window:
        plain = window.model(f"points-hooks-none{theme}")
        window.key("p", "shift")
        shows("two hundred points", plain, window.shot(f"points-hooks{theme}"), 0.005)
        window.is_idle()


# A shelf with the room that it carries above it, and the reach of whoever takes from it.
SHELF = """\
return ka.model({
	version = 1,
	make = function()
		return ka.part("shelf", {
			ka.part("board", { ka.box(1.2, 0.04, 0.35):move(0, 1, 0) }),
			ka.volume("room", 1.1, 0.3, 0.3):move(0, 1.17, 0),
			ka.volume("reach", 0.6, 1.2, 0.5):move(0, 0.6, 0.45),
		})
	end,
})
"""
SHELF_OF_POINTS = SHELF.replace('ka.volume("room", 1.1, 0.3, 0.3)', 'ka.point("room")').replace(
    'ka.volume("reach", 0.6, 1.2, 0.5)', 'ka.point("reach")'
)


def volumes(binary, folder, home, environment, mouse, theme=""):
    """The outlines of the volumes of a model, with its points."""
    pictures = {}
    # The same model with points: its marks and names are the same, only the outlines are not.
    for kind, text in [("volumes", SHELF), ("volumes-as-points", SHELF_OF_POINTS)]:
        # Folders of the same name: what the window says of them is the same.
        opened = pathlib.Path(home, kind, "storage")
        opened.mkdir(parents=True)
        (opened / "shelf.kasset").write_text(text)
        trust = [binary, "trust", opened]
        subprocess.check_call(trust, env=environment, stdout=subprocess.DEVNULL)

        mouse.move(WIDTH - 1, HEIGHT - 1)
        with Kassets(binary, folder, environment, opened) as window:
            window.model(f"{kind}-none{theme}")
            window.key("p", "shift")
            pictures[kind] = window.shot(f"{kind}-marked{theme}")
            window.is_idle()
            if kind == "volumes":
                window.key("p", "shift")
                window.shot(f"volumes-gone{theme}")
    outlined = pixels_apart(pictures["volumes-as-points"], pictures["volumes"], COLUMN + 1)
    print(f"the volumes: {outlined} pixels of outline")
    if outlined < 500:
        fail("the volumes: their outlines are not seen")


# A desk with two lamps, which it makes wider than their script does.
DESK = """\
local lamp = require("./lamp.kasset")

return ka.model({
	version = 1,
	make = function()
		local wide = lamp:make({ width = 0.5 })
		return ka.part("desk", {
			ka.part("top", { ka.box(2, 0.08, 0.7):move(0, 0.86, 0) }),
			ka.part("legs", {
				ka.box(0.08, 0.86, 0.08):move(-0.9, 0.43, -0.3),
				ka.box(0.08, 0.86, 0.08):move(0.9, 0.43, -0.3),
				ka.box(0.08, 0.86, 0.08):move(-0.9, 0.43, 0.3),
				ka.box(0.08, 0.86, 0.08):move(0.9, 0.43, 0.3),
			}),
			wide:move(-0.6, 0.9, 0):named("lamp_1"),
			wide:move(0.6, 0.9, 0):named("lamp_2"),
		})
	end,
})
"""
LAMP = """\
return ka.model({
	version = 1,
	settings = { ka.length("width", 0.3, { min = 0.1, max = 1 }) },
	make = function(s)
		return ka.part("lamp", {
			ka.part("body", { ka.box(s.width, 0.12, 0.2):move(0, 0.06, 0) }),
			ka.part("shade", { ka.box(0.06, 0.1, 0.18):move(s.width / 2 - 0.03, 0.17, 0) }),
			ka.point("bulb"):move(0, 0.12, 0.12),
		})
	end,
})
"""


def alone(binary, folder, home, environment, mouse, theme=""):
    """An occurrence of a small assembly seen alone, then the whole model again."""
    # A folder of another name: its category is said beside the model.
    opened = pathlib.Path(home, "workshop")
    opened.mkdir()
    (opened / "desk.kasset").write_text(DESK)
    (opened / "lamp.kasset").write_text(LAMP)
    trust = [binary, "trust", opened]
    subprocess.check_call(trust, env=environment, stdout=subprocess.DEVNULL)

    mouse.move(WIDTH - 1, HEIGHT - 1)
    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"alone-none{theme}")
        window.key("Return")
        # The panel comes with the keyboard on its list: the whole model, the top, the legs, then the lamps.
        window.key("p")
        for _ in range(5):
            window.key("Down")
        whole = window.shot(f"alone-chosen{theme}")
        window.is_idle()
        window.key("o")
        seen = window.shot(f"alone-lamp{theme}")
        changed = difference(whole, seen, 1)
        print(f"the lamp alone: {changed:.2%} of the window changed")
        if changed < 0.02:
            fail("the lamp is not seen alone")
        window.is_idle()
        # The points of what is alone, and nothing else.
        window.key("p", "shift")
        window.shot(f"alone-points{theme}")
        window.key("p", "shift")
        window.key("Escape")
        back = window.shot(f"alone-back{theme}")
        changed = difference(whole, back, 1)
        print(f"back to the whole model: {changed:.2%} of the window is not as before")
        if changed > 0.01:
            fail("the whole model is not seen as before")
        window.is_idle()


# Its two legs have one name.
TWO_LEGS = """\
local function leg(x)
	return ka.part("leg", { ka.box(0.06, 0.8, 0.06):move(x, 0.4, 0) })
end

return ka.model({
	version = 1,
	make = function()
		return ka.part("stool", {
			ka.part("top", { ka.box(0.9, 0.06, 0.4):move(0, 0.83, 0) }),
			leg(-0.4),
			leg(0.4),
		})
	end,
})
"""


def findings(binary, folder, home, environment, mouse, theme=""):
    """What there is to know: nothing of a chair, several crates inside out, and two legs of one name."""
    opened = pathlib.Path(home, "findings")
    opened.mkdir()
    (opened / "a_chair.glb").write_bytes((MODELS / "demo/chair.glb").read_bytes())
    inside_out(opened / "b_crates.gltf")
    made = pathlib.Path(home, "made")
    made.mkdir()
    (made / "stool.kasset").write_text(TWO_LEGS)
    subprocess.check_call([binary, "trust", made], env=environment, stdout=subprocess.DEVNULL)
    place = WIDTH - PANEL + 1

    def away():
        mouse.move(WIDTH - 1, HEIGHT - 1)

    def panel_changed(what, before, after, least):
        changed = difference(before, after, place)
        print(f"{what}: {changed:.1%} of the panel changed")
        if changed < least:
            fail(f"{what}: nothing is seen of it")

    away()
    with Kassets(binary, folder, environment, opened, has_panel=True) as window:
        window.model(f"findings-none{theme}")
        window.key("Down")
        closed = window.model(f"findings-sign{theme}")
        window.is_idle()
        click(mouse, *KNOW)
        away()
        unfolded = window.shot(f"findings-open{theme}")
        panel_changed("the list", closed, unfolded, 0.02)
        # The second line is the one of the four crates.
        click(mouse, KNOW[0], KNOW[1] + 18 + KNOWN + KNOWN // 2)
        away()
        several = window.shot(f"findings-several{theme}")
        panel_changed("the four crates", unfolded, several, 0.05)
        moved = difference(unfolded, several, COLUMN + 1)
        print(f"near the crates: {moved:.1%} of the picture and of the panel changed")
        window.key("Down")
        window.shot(f"findings-one-of-them{theme}")
        # Nothing is chosen any more, and the list is folded: the signs of the tree are left.
        window.key("Escape")
        click(mouse, *KNOW)
        away()
        window.shot(f"findings-tree{theme}")
        window.is_idle()
    with Kassets(binary, folder, environment, made, has_panel=True) as window:
        window.model(f"findings-script{theme}")
        window.key("Return")
        window.shot(f"findings-script-tab{theme}")
        click(mouse, *KNOW)
        away()
        before = window.shot(f"findings-script-open{theme}")
        click(mouse, KNOW[0], KNOW[1] + 18 + KNOWN // 2)
        away()
        line = window.shot(f"findings-line{theme}")
        panel_changed("the line of the script", before, line, 0.05)
        window.is_idle()
    away()


def checks(binary, folder, home, environment, mouse, theme=""):
    """The check of a project: stopped while a script has no end, then to its end, and what it leads to.
    Then of scripts that nobody allowed, and of a project where nothing is wrong."""
    mixed = pathlib.Path(home, "mixed")
    mixed.mkdir()
    inside_out(mixed / "a_crates.gltf")
    (mixed / "b_chair.glb").write_bytes((MODELS / "demo/chair.glb").read_bytes())
    (mixed / "c_stool.kasset").write_text(TWO_LEGS)
    (mixed / "d_table.kasset").write_text("local top = nil\nlocal high = top.high\nreturn ka.model({})\n")
    (mixed / "kassets.toml").write_text("[limits]\ntriangles = 60\n")
    endless = [mixed / f"z_endless_{at}.kasset" for at in range(4)]
    for script in endless:
        script.write_text("while true do end\nreturn ka.model({})\n")
    subprocess.check_call([binary, "trust", mixed], env=environment, stdout=subprocess.DEVNULL)
    locked = pathlib.Path(home, "locked")
    locked.mkdir()
    (locked / "a_crates.gltf").write_bytes((mixed / "a_crates.gltf").read_bytes())
    (locked / "b_stool.kasset").write_text(TWO_LEGS)
    (locked / "c_stool.kasset").write_text(TWO_LEGS)
    right = pathlib.Path(home, "right")
    right.mkdir()
    (right / "chair.glb").write_bytes((MODELS / "demo/chair.glb").read_bytes())
    # The row under `All`, with `Objects` over it as long as a script is not read, the button at the end of
    # the first line of the list, and where the list starts under it, with the height of its lines.
    entry = TABS + 46 + 2 * 28 + 14
    act = (COLUMN - 38, TABS + 46 + 26)
    top, line = TABS + 46 + 53, 46

    def away():
        mouse.move(WIDTH - 1, HEIGHT - 1)

    def begin(window, entry=entry):
        click(mouse, 80, entry)
        away()
        # From the column to the search, then to the only button.
        steps = ["-k", "Tab", "-s", "200"] * 2
        command = ["wtype", "-s", "500", *steps, "-k", "Return", "-s", "500"]
        subprocess.check_call(command, env=window.environment)

    away()
    with Kassets(binary, folder, environment, mixed, has_panel=True) as window:
        window.model(f"checks-opened{theme}")
        click(mouse, 80, entry)
        away()
        never = window.shot(f"checks-never{theme}")
        window.is_idle()
        begin(window)
        time.sleep(3)
        window.glance(f"checks-running{theme}")
        click(mouse, *act)
        away()
        stopped = window.shot(f"checks-stopped{theme}")
        if difference(never, stopped, CATEGORIES + 1) < 0.01:
            fail("the check says nothing")
        window.is_idle()
        for script in endless:
            script.unlink()
        time.sleep(2)
        click(mouse, *act)
        away()
        time.sleep(3)
        over = window.shot(f"checks-over{theme}")
        window.is_idle()
        # What is worst is one model with its reason. Then come the crates, over the limit and inside out.
        click(mouse, CATEGORIES + 150, top + 6 * line + line // 2)
        away()
        # The finding leads to its part.
        window.changed(f"checks-finding{theme}", over, COLUMN + 1, 0.02)
        click(mouse, CATEGORIES + 150, top + 2 * line + line // 2)
        away()
        time.sleep(3)
        window.shot(f"checks-line{theme}")
        window.is_idle()
    with Kassets(binary, folder, environment, locked, has_panel=True) as window:
        # Nothing is drawn: a script is the first of the list, and asks.
        time.sleep(3)
        window.shot(f"checks-locked-opened{theme}")
        begin(window)
        time.sleep(3)
        window.shot(f"checks-not-run{theme}")
        window.is_idle()
    with Kassets(binary, folder, environment, right, has_panel=True) as window:
        window.model(f"checks-right-opened{theme}")
        # No script, no `Objects`.
        begin(window, entry - 28)
        time.sleep(3)
        window.shot(f"checks-nothing{theme}")
        # The lowest and narrowest one that the list is made for.
        screen(environment, 900, 420, 1)
        window.shot(f"checks-low{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        # The model is drawn again at that size first.
        window.shot(f"checks-wide{theme}")
        window.is_idle()
    away()


YARD_LAMP = """\
return ka.model({ version = 1, make = function()
	return ka.part("lamp", { ka.box(0.2, 3, 0.2):move(0, 1.5, 0) })
end })
"""
YARD = """\
local lamp = require("./parts/lamp.kasset")
return ka.model({ version = 1, make = function()
	return ka.part("yard", {
		ka.part("slab", { ka.box(8, 0.2, 4):move(0, 0.1, 0) }),
		lamp:make():move(-3, 0.2, 0):named("lamp_west"),
		lamp:make():move(3, 0.2, 0):named("lamp_east"),
	})
end })
"""


def engine(binary, folder, home, environment, mouse, theme=""):
    """What a project gives an engine: nobody asks for a model, then the yard is, with what it places, and
    the build is written."""
    opened = pathlib.Path(home, "works")
    (opened / "parts").mkdir(parents=True)
    (opened / "yard.kasset").write_text(YARD)
    (opened / "parts/lamp.kasset").write_text(YARD_LAMP)
    subprocess.check_call([binary, "trust", opened], env=environment, stdout=subprocess.DEVNULL)
    rules = opened / "kassets.toml"
    index = opened / "kassets/build/index.json"

    def away():
        mouse.move(WIDTH - 1, HEIGHT - 1)

    away()
    with Kassets(binary, folder, environment, opened, has_panel=True) as window:
        window.model(f"engine-opened{theme}")
        # The pictures of the list, and with them what the scripts place: the yard is offered then.
        time.sleep(5)
        # The keys are in the column after a click there. The page is its last row.
        click(mouse, 80, TABS + HEAD + 14)
        away()
        window.key("End")
        time.sleep(3)
        nobody = window.shot(f"engine-nobody{theme}")
        window.is_idle()
        if rules.exists() or index.exists():
            fail("the plan writes something")
        # The button that is offered is in the middle of the page, under what it says.
        for y in range(400, 600, 12):
            click(mouse, CATEGORIES + (WIDTH - CATEGORIES) // 2, y)
            time.sleep(0.5)
            if rules.exists():
                break
        else:
            fail("no button asks for the yard")
        away()
        window.changed(f"engine-plan{theme}", nobody, CATEGORIES + 1, 0.01)
        window.is_idle()
        if index.exists():
            fail("the build is written before it is asked for")
        # The first line, under the head of the page and the heading of its group.
        click(mouse, CATEGORIES + 150, TABS + 66 + 46 + 23)
        away()
        window.shot(f"engine-chosen{theme}")
        # The end of the head of the page.
        click(mouse, WIDTH - 50, TABS + 33)
        until("the build", 60, index.exists)
        away()
        window.shot(f"engine-written{theme}")
        # The narrowest one that the page of the mockup is drawn for.
        screen(environment, 1100, 700, 1)
        window.shot(f"engine-small{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        window.shot(f"engine-wide{theme}")
    away()


def sizes_at_once(binary, folder, home, environment, mouse, theme=""):
    """Corrects a folder from the row of the bar, is refused a length for it, gives two models one, and
    lists what is corrected."""
    opened = pathlib.Path(home, "made-at-once")
    (opened / "kit/seats").mkdir(parents=True)
    box(opened / "kit/box.gltf", 0.008, 0.006, 0.007)
    box(opened / "kit/seats/chair.gltf", 0.0045, 0.009, 0.005)
    box(opened / "kit/seats/stool.gltf", 0.0045, 0.0075, 0.004)
    box(opened / "table.gltf", 1.6, 0.74, 0.8)
    said = opened / "kassets.toml"
    first = '[scale]\n"kit/" = 100\n'
    away = WIDTH - 1, HEIGHT - 1

    def types(*words):
        """In the row, whose field has the keyboard with what it holds selected."""
        subprocess.check_call(["wtype", "-s", "500", *words, "-s", "500"], env=environment)

    mouse.move(*away)
    with Kassets(binary, folder, environment, opened) as window:
        # A notice over the picture says that the unit may be wrong.
        window.model(f"scale-library{theme}")
        window.is_idle()
        window.key("s", "shift")
        time.sleep(2)
        window.glance(f"scale-folder{theme}")
        if said.exists():
            fail("a size is written before Enter")
        types("-k", "Return")
        until("the line of the folder", 20, said.exists)
        if said.read_text() != first:
            fail(f"the project does not say it: {said.read_text()}")
        # The message goes.
        time.sleep(8)
        window.shot(f"scale-folder-corrected{theme}")
        window.is_idle()

        window.key("s", "shift")
        types("-M", "ctrl", "-k", "a", "-m", "ctrl", "-s", "200", "90 cm", "-k", "Return")
        time.sleep(1)
        window.glance(f"scale-refused{theme}")
        window.key("Escape")
        if said.read_text() != first:
            fail("a folder has a length")

        # The two of the last category.
        window.key("End")
        window.key("Up", "shift")
        window.model(f"scale-two{theme}")
        window.key("s", "shift")
        # The folder comes first, for it is what corrects them.
        types("-k", "Up", "-s", "200", "-k", "Up", "-s", "200", "-M", "ctrl", "-k", "a", "-m", "ctrl")
        types("90 cm")
        time.sleep(1)
        window.glance(f"scale-several{theme}")
        types("-k", "Return")
        until("a line for each", 20, lambda: said.read_text().count("kit/seats/") == 1)
        time.sleep(8)

        # In the column, under `All`.
        click(mouse, 60, TABS + HEAD + 28 + 14)
        mouse.move(*away)
        window.shot(f"scale-list{theme}")
        window.is_idle()

        # Little room: the row takes several lines.
        screen(environment, 900, 700, 1)
        window.shot(f"scale-narrow-list{theme}")
        window.key("s", "shift")
        time.sleep(2)
        window.glance(f"scale-narrow{theme}")
        window.key("Escape")
        screen(environment, WIDTH, HEIGHT, 1)
        window.shot(f"scale-again{theme}")
        window.is_idle()


def limits(binary, folder, home, environment, mouse, theme=""):
    """The limits of a project: none, one that is typed, then saved with a chair over it, those of a
    category, and a file that is not understood."""
    opened = pathlib.Path(home, "limits")
    for name in ["boxes", "seats"]:
        (opened / name).mkdir(parents=True)
    box(opened / "boxes/low.gltf", 0.8, 0.3, 0.4)
    box(opened / "boxes/tall.gltf", 0.3, 0.9, 0.3)
    (opened / "seats/chair.glb").write_bytes((MODELS / "demo/chair.glb").read_bytes())
    said = opened / "kassets.toml"
    place = WIDTH - PANEL + 1
    # In the column: `All`, `Checks`, then after a gap the two categories.
    every, seats = TABS + HEAD + 14, TABS + HEAD + 2 * 28 + 12 + 28 + 14
    # On the page: the field of the triangles, and the line that counts the models, last once the page is
    # rolled to its end, over its foot.
    field, triangles = WIDTH - PANEL + 110, TABS + LINE + HEAD + 4 + 29 + 16
    count = HEIGHT - BAR - FOOT - 12 - 6 - 9

    def away():
        mouse.move(WIDTH - 1, HEIGHT - 1)

    def page_changed(what, before, after, least):
        changed = difference(before, after, place)
        print(f"{what}: {changed:.1%} of the panel changed")
        if changed < least:
            fail(f"{what}: nothing is seen of it")

    def asks(row, entry):
        """An entry of the menu of a row of the column."""
        mouse.move(60, row)
        mouse.right()
        time.sleep(1)
        window.glance(f"limits-menu{theme}")
        click(mouse, 100, row + 22 + 30 * entry)
        away()

    away()
    with Kassets(binary, folder, environment, opened) as window:
        window.model(f"limits-model{theme}")
        for _ in range(2):
            window.key("Down")
            chair = window.model(f"limits-model{theme}")
        asks(every, 0)
        none = window.shot(f"limits-none{theme}")
        page_changed("the page of the limits", chair, none, 0.3)
        window.is_idle()

        click(mouse, field, triangles)
        away()
        subprocess.check_call(["wtype", "-s", "500", "1000", "-s", "500"], env=environment)
        time.sleep(2)
        window.glance(f"limits-typed{theme}")
        if said.exists():
            fail("a limit is written before it is saved")
        window.key("s", "ctrl")
        until("the limit in the file", 20, lambda: said.exists() and "triangles = 1000" in said.read_text())
        # The caret of a field never lets the window be still.
        click(mouse, WIDTH - PANEL + 70, TABS + LINE + HEAD // 2)
        away()
        saved = window.shot(f"limits-saved{theme}")
        # A number and its cross: the message is over the picture.
        page_changed("the limit that is saved", none, saved, 0.001)
        # It goes away by itself.
        time.sleep(10)
        # The lines of the limits are more than the page holds.
        mouse.move(WIDTH - 40, HEIGHT // 2)
        mouse.further(10)
        away()
        time.sleep(1)
        saved = window.shot(f"limits-judged{theme}")
        click(mouse, field, count)
        away()
        page_changed("the models over it", saved, window.shot(f"limits-over{theme}"), 0.003)
        window.is_idle()
        mouse.move(WIDTH - 40, HEIGHT // 2)
        mouse.closer(30)
        away()

        # What is said of the chair, then its numbers.
        window.key("Escape")
        click(mouse, WIDTH - TURNS, TABS + LINE // 2)
        click(mouse, *KNOW)
        away()
        listed = window.shot(f"limits-finding{theme}")
        click(mouse, KNOW[0], KNOW[1] + 18 + KNOWN // 2)
        away()
        page_changed("the limit in the list", listed, window.shot(f"limits-its{theme}"), 0.01)
        window.key("Escape")
        click(mouse, *KNOW)
        # The first row of the parts, under the line that is folded again.
        click(mouse, KNOW[0], KNOW[1] + 18 + 6 + 14)
        away()
        window.shot(f"limits-numbers{theme}")

        asks(seats, 1)
        category = window.shot(f"limits-category{theme}")
        said.write_text("[limits]\ntriangles = -1\n")
        window.changed(f"limits-refused{theme}", category, place, 0.03)
        said.write_text("[limits]\ntriangles = 1000\n")
        time.sleep(3)
        for name, wide, high in [("low", WIDTH, 520), ("narrow", 900, 700)]:
            screen(environment, wide, high, 1)
            window.shot(f"limits-{name}{theme}")
        screen(environment, WIDTH, HEIGHT, 1)
        window.shot(f"limits-again{theme}")
        window.is_idle()
    away()


def inside_out(path):
    """Writes six crates in a frame, four of which show the back of their sides."""
    box(path, 0.5, 0.5, 0.5)
    model = json.loads(path.read_text())
    prefix, content = model["buffers"][0]["uri"].split(",")
    data = base64.b64decode(content)
    points = model["bufferViews"][0]["byteLength"]
    faces = struct.unpack("<36H", data[points:])
    turned = [faces[at + corner] for at in range(0, 36, 3) for corner in (0, 2, 1)]
    model["bufferViews"].append({"buffer": 0, "byteOffset": len(data), "byteLength": 72})
    data += struct.pack("<36H", *turned)
    model["buffers"] = [
        {"byteLength": len(data), "uri": f"{prefix},{base64.b64encode(data).decode()}"}
    ]
    model["accessors"].append(model["accessors"][1] | {"bufferView": 2})
    right = model["meshes"][0]["primitives"][0]
    model["meshes"].append({"primitives": [right | {"indices": 2}]})
    crates = [
        {"name": f"Crate_{at + 1}", "mesh": int(at < 4), "translation": [at % 3 * 0.7, at // 3 * 0.6, 0]}
        for at in range(6)
    ]
    model["nodes"] = [{"name": "Crates", "children": list(range(1, 7))}, *crates]
    path.write_text(json.dumps(model))


def blue():
    """A picture of one colour."""
    return painted(64, lambda x, y: bytes([30, 70, 200]))


def painted(side, colour):
    """A square picture, with the colour of each of its pixels."""

    def chunk(kind, data):
        whole = kind + data
        return struct.pack(">I", len(data)) + whole + struct.pack(">I", zlib.crc32(whole))

    lines = [b"".join(colour(x, y) for x in range(side)) for y in range(side)]
    rows = b"".join(b"\0" + line for line in lines)
    header = struct.pack(">IIBBBBB", side, side, 8, 2, 0, 0, 0)
    chunks = chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")
    return b"\x89PNG\r\n\x1a\n" + chunks


def incomplete(folder):
    """Writes a model made for this: a plate whose two pictures are not there."""
    folder.mkdir()
    corners = [(-1, 0, 1), (1, 0, 1), (1, 1, -1), (-1, 1, -1)]
    data = b"".join(struct.pack("<3f", *corner) for corner in corners)
    data += struct.pack("<8f", 0, 1, 1, 1, 1, 0, 0, 0)
    data += struct.pack("<6H", 0, 1, 2, 0, 2, 3)
    (folder / "plate.bin").write_bytes(data)
    surface = {"attributes": {"POSITION": 0, "TEXCOORD_0": 1}, "indices": 2, "material": 0}
    material = {
        "pbrMetallicRoughness": {"baseColorTexture": {"index": 0}},
        "normalTexture": {"index": 1},
    }
    document = {
        "asset": {"version": "2.0"},
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [surface]}],
        "materials": [material],
        "textures": [{"source": 0}, {"source": 1}],
        "images": [{"uri": "maps/plate_color.png"}, {"uri": "maps/plate_normal.png"}],
        "accessors": [
            {
                "bufferView": 0,
                "componentType": 5126,
                "count": 4,
                "type": "VEC3",
                "min": [-1, 0, -1],
                "max": [1, 1, 1],
            },
            {"bufferView": 1, "componentType": 5126, "count": 4, "type": "VEC2"},
            {"bufferView": 2, "componentType": 5123, "count": 6, "type": "SCALAR"},
        ],
        "bufferViews": [
            {"buffer": 0, "byteLength": 48},
            {"buffer": 0, "byteOffset": 48, "byteLength": 32},
            {"buffer": 0, "byteOffset": 80, "byteLength": 12},
        ],
        "buffers": [{"byteLength": len(data), "uri": "plate.bin"}],
    }
    (folder / "plate.gltf").write_text(json.dumps(document))


def shelf(folder):
    """Writes models to fill a grid: boxes of all sizes, one without a shape, and one cut short."""
    names = ["box", "crate_wide", "shelf_low_with_a_long_name_01", "shelf_low_with_a_long_name_02"]
    names += [f"pillar_{size}" for size in ["short", "tall", "very_tall"]]
    names += [f"storage/plank_{size:02}" for size in range(1, 12)]
    for at, name in enumerate(names):
        path = folder / f"{name}.gltf"
        path.parent.mkdir(parents=True, exist_ok=True)
        box(path, 0.3 + at % 4 * 0.4, 0.2 + at % 3 * 0.6, 0.3 + at % 5 * 0.2)
    empty = {"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{}]}
    (folder / "null_anchor.gltf").write_text(json.dumps(empty))
    (folder / "damaged.glb").write_bytes(b"glTF")


def twins(folder):
    """Writes models of which some have the same name, in two formats and in folders of which two
    are long, and two whose name is long: one alone, one shared. All in one category, for their
    tiles to be side by side."""
    incomplete(folder)
    names = ["interior/door.glb", "interior/door.gltf", "exterior/door.glb"]
    names += ["roof_panel_corner_piece_for_the_left_side.gltf"]
    names += [
        f"the_north_wing_of_the_ground_floor_{when}/wall_panel_with_a_very_long_name.gltf"
        for when in ["as_first_drawn", "as_built"]
    ]
    for at, name in enumerate(names):
        path = folder / name
        path.parent.mkdir(parents=True, exist_ok=True)
        box(path, 0.5 + at % 3 * 0.3, 0.4 + at % 2 * 0.6, 0.3)
    places = {"./"} | {name.rpartition("/")[0] + "/" for name in names if "/" in name}
    rules = "".join(f'"{place}" = "Props"\n' for place in sorted(places))
    (folder / "kassets.toml").write_text("[categories]\n" + rules)


def box(path, width, height, depth):
    """Writes a blue box that stands on the ground, as a glTF of text or, for `.glb`, binary."""
    corners = [
        (x * width / 2, y * height, z * depth / 2) for x in (-1, 1) for y in (0, 1) for z in (-1, 1)
    ]
    # Each side, its corners in turn as seen from outside.
    sides = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]
    points = b"".join(struct.pack("<3f", *corners[at]) for side in sides for at in side)
    faces = b"".join(
        struct.pack("<3H", *(first + at for at in face))
        for first in range(0, 24, 4)
        for face in [(0, 1, 2), (0, 2, 3)]
    )
    content = base64.b64encode(points + faces).decode()
    model = {
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0}]}],
        "materials": [{"pbrMetallicRoughness": {"baseColorFactor": [0.05, 0.15, 0.4, 1]}}],
        "accessors": [
            {
                "bufferView": 0,
                "componentType": 5126,
                "count": 24,
                "type": "VEC3",
                "min": [-width / 2, 0, -depth / 2],
                "max": [width / 2, height, depth / 2],
            },
            {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"},
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": len(points)},
            {"buffer": 0, "byteOffset": len(points), "byteLength": len(faces)},
        ],
        "buffers": [
            {
                "byteLength": len(points) + len(faces),
                "uri": f"data:application/octet-stream;base64,{content}",
            }
        ],
    }
    if path.suffix != ".glb":
        path.write_text(json.dumps(model))
        return
    del model["buffers"][0]["uri"]
    text = json.dumps(model).encode()
    text += b" " * (-len(text) % 4)
    data = points + faces
    data += b"\0" * (-len(data) % 4)
    chunks = struct.pack("<II", len(text), 0x4E4F534A) + text
    chunks += struct.pack("<II", len(data), 0x004E4942) + data
    path.write_bytes(struct.pack("<4sII", b"glTF", 2, 12 + len(chunks)) + chunks)


def room(path):
    """Writes a room of six boxes, 8 m wide, with a table in its middle."""
    box(path, 1, 1, 1)
    model = json.loads(path.read_text())
    paint = {"baseColorFactor": [0.75, 0.55, 0.35, 1], "metallicFactor": 0}
    model["materials"] = [{"name": "Plaster", "pbrMetallicRoughness": paint}]
    solids = [("Floor", [0, -0.1, 0], [8.2, 0.1, 8.2]), ("Roof", [0, 2.6, 0], [8.2, 0.1, 8.2])]
    for side, at in [("left", -4.05), ("right", 4.05)]:
        solids.append((f"Wall_{side}", [at, 0, 0], [0.1, 2.6, 8.2]))
    for side, at in [("back", -4.05), ("front", 4.05)]:
        solids.append((f"Wall_{side}", [0, 0, at], [8, 2.6, 0.1]))
    solids.append(("Table_top", [0, 0.7, 0], [1.6, 0.06, 0.9]))
    for leg, (x, z) in enumerate([(-0.7, -0.35), (0.7, -0.35), (-0.7, 0.35), (0.7, 0.35)]):
        solids.append((f"Table_leg_{leg + 1}", [x, 0, z], [0.06, 0.7, 0.06]))
    parts = [{"name": name, "translation": at, "scale": size, "mesh": 0} for name, at, size in solids]
    model["nodes"] = [{"name": "Room", "children": list(range(1, len(parts) + 1))}, *parts]
    path.write_text(json.dumps(model))


def bookcase(path, shelves, books):
    """Writes shelves full of books, some names of which are long, and one book behind the others."""
    box(path, 1, 1, 1)
    model = json.loads(path.read_text())
    colors = [("Oak", [0.3, 0.16, 0.07]), ("Cloth_red", [0.4, 0.06, 0.05])]
    colors += [("Cloth_green", [0.08, 0.2, 0.1]), ("Paper_with_a_very_long_name", [0.6, 0.55, 0.4])]
    model["materials"] = [
        {"name": name, "pbrMetallicRoughness": {"baseColorFactor": [*color, 1]}}
        for name, color in colors
    ]
    surface = model["meshes"][0]["primitives"][0]
    model["meshes"] = [{"primitives": [surface | {"material": at}]} for at in range(len(colors))]
    nodes = [{"name": "Bookcase", "children": []}]

    def put(up, name, at=None, size=None, material=0):
        nodes[up].setdefault("children", []).append(len(nodes))
        solid = {"translation": at, "scale": size, "mesh": material} if size else {}
        nodes.append({"name": name} | solid)
        return len(nodes) - 1

    put(0, "Back", [0, 0, -0.16], [1.24, shelves * 0.35, 0.02])
    for side, x in [("left", -0.61), ("right", 0.61)]:
        put(0, f"Side_{side}", [x, 0, 0], [0.02, shelves * 0.35, 0.3])
    for shelf in range(shelves):
        up = put(0, f"Shelf_{shelf + 1:02}")
        put(up, "Board", [0, shelf * 0.35, 0], [1.2, 0.02, 0.3])
        for book in range(books):
            x = (book + 0.5) / books * 1.18 - 0.59
            size = [1.1 / books, 0.2 + book % 4 * 0.02, 0.12]
            name = f"Book_{shelf * books + book + 1:03}"
            if book % 7 == 3:
                name += "_bound_in_cloth_with_a_ribbon"
            put(up, name, [x, shelf * 0.35 + 0.02, 0.05], size, 1 + book % 3)
    held = put(put(put(0, "Hidden"), "Behind_the_books"), "In_a_box_nobody_opens")
    place = [0, shelves // 2 * 0.35 + 0.02, -0.08]
    put(held, "Ledger_of_the_workshop_from_the_first_year_on", place, [0.3, 0.2, 0.1], 3)
    model["nodes"] = nodes
    path.write_text(json.dumps(model))


@contextmanager
def light(home):
    """The light theme of a desktop, which the window follows."""
    colors = pathlib.Path(home, "omarchy/current/theme/colors.toml")
    colors.parent.mkdir(parents=True)
    colors.write_text(LIGHT)
    system = pathlib.Path(OS_RELEASE).read_bytes()
    write(b"ID=omarchy\n", "-a")
    try:
        yield
    finally:
        write(system)


def write(system, *options):
    """Says to the machine of the CI which desktop it has."""
    command = ["sudo", "tee", *options, OS_RELEASE]
    subprocess.run(command, input=system, check=True, stdout=subprocess.DEVNULL)


def ask(environment, *words):
    return subprocess.check_output(["swaymsg", *words], env=environment, text=True)


def stays(environment):
    """A keyboard that types nothing and stays, once it is on the seat."""

    def count():
        return ask(environment, "-t", "get_inputs").count('"type": "keyboard"')

    # The one of the window before may still be on the seat, a moment after its end.
    until("no keyboard", 20, lambda: count() == 0)
    keyboard = subprocess.Popen(["wtype", "-s", "3600000", "-k", "Shift_L"], env=environment)
    until("the keyboard", 20, count)
    return keyboard


def screen(environment, width, height, scale):
    # In one word: swaymsg would take --custom for itself.
    ask(environment, f"output * mode --custom {width}x{height}@60Hz")
    ask(environment, f"output * scale {scale}")
    # The window takes its new size, as after a move of the mouse.
    Mouse.moved = time.monotonic()


class Kassets:
    """The window, from its start to the end of its process."""

    def __init__(
        self, binary, folder, environment, *arguments, is_again=False, has_panel=False
    ):
        # Each part starts as the first time, but for the last folder.
        kept = pathlib.Path(environment["HOME"], "kassets")
        if not is_again:
            shutil.rmtree(kept / "folders", ignore_errors=True)
        # Most scenes look at a whole picture, or at the panel that a part brings: they start as after
        # the hand has closed it. `panel` starts as the first time.
        if arguments and not is_again and not has_panel:
            kept.mkdir(exist_ok=True)
            (kept / "state.toml").write_text("[window]\npanel = false\n")
        self.folder = folder
        self.environment = environment
        self.command = [binary, *arguments]
        self.is_killed = False
        # When the window was last seen at rest, and its ticks then.
        self.rested = None

    def __enter__(self):
        # As on a real machine, the keyboard stays. The one of `wtype` leaves after each key, and when
        # it is the last of the seat GPUI takes another pointer: what the mouse does until the window has
        # drawn its next image is then lost. It is a new one for each window: when the last keyboard used
        # is gone, sway tells a new window which keys are held but not the layout, and GPUI panics.
        self.keyboard = stays(self.environment)
        try:
            return self.start()
        except BaseException:
            self.keyboard.kill()
            raise

    def start(self):
        start = time.monotonic()
        environment = self.environment | {"KASSETS_TIMES": "1"}
        # Every message to and from the compositor, for who looks for what is lost on the way.
        if "WAYLAND_DEBUG" in os.environ:
            environment["WAYLAND_DEBUG"] = os.environ["WAYLAND_DEBUG"]
        self.log = pathlib.Path(self.environment["HOME"], "window.log")
        with open(self.log, "w") as errors:
            self.process = subprocess.Popen(self.command, env=environment, stderr=errors)
        try:
            until("the window", 30, lambda: self.ticks() and self.is_open())
        except BaseException:
            self.process.kill()
            print("\n".join(self.said()))
            raise
        print(f"the window is there after {time.monotonic() - start:.1f} s")
        return self

    def __exit__(self, kind, *_):
        try:
            if kind is None and not self.is_killed:
                self.ask('[app_id="kassets"]', "kill")
                code = self.process.wait(timeout=20)
                if code != 0:
                    fail(f"closing the window gives the code {code}")
                print("closed")
            elif self.process.poll() is None:
                self.glance(f"failed-{self.environment['SCENE']}")
        finally:
            self.process.kill()
            self.keyboard.kill()
            said = self.said()
            print("\n".join(line for line in said if not WIRE.match(line)))
            if kind is not None:
                heard = [line for line in said if WIRE.match(line) and SEAT.search(line)]
                print("\n".join(heard[-150:]))

    def crash(self):
        """Ends the process at once: nothing of it runs any more, as when it fails."""
        self.process.kill()
        self.process.wait(timeout=20)
        self.is_killed = True
        print("killed")

    def said(self):
        return self.log.read_text().splitlines()

    def drawn(self):
        """The pictures of models, each with its size."""
        return [line for line in self.said() if line.startswith("picture: ")]

    def ask(self, *words):
        return ask(self.environment, *words)

    def is_open(self):
        def is_in(node):
            inside = node["nodes"] + node["floating_nodes"]
            return node.get("app_id") == "kassets" or any(is_in(child) for child in inside)

        return is_in(json.loads(self.ask("-t", "get_tree")))

    def ticks(self):
        if self.process.poll() is not None:
            fail(f"the window closed alone, with the code {self.process.returncode}")
        # After the name of the process, which may hold a space.
        stat = pathlib.Path(f"/proc/{self.process.pid}/stat").read_text()
        fields = stat.rpartition(")")[2].split()
        return int(fields[11]) + int(fields[12])

    def used(self, seconds):
        """The share of one processor the window takes."""
        before = self.ticks()
        time.sleep(seconds)
        return (self.ticks() - before) / TICKS / seconds

    def is_idle(self):
        # What was just done may still have an image to draw. What moves for ever is there twice.
        self.is_drawn()
        for _ in range(2):
            idle = self.used(5)
            print(f"nothing moves: {idle:.2%} of a processor")
            if idle <= 0.01:
                return
        fail("the processor works while nothing moves")

    def is_still_at_rest(self):
        """Whether nothing was done to the window since it was seen at rest, by the mouse, by its size or
        by a key, which it would have drawn something for."""
        if self.rested is None:
            return False
        at, ticks = self.rested
        return at > Mouse.moved and self.ticks() - ticks < 0.02 * TICKS

    def key(self, name, held=None):
        # The first pause lets the window be done with what came before, or it would lose the key: one that
        # is known to be at rest has nothing to be done with. Its seat has a keyboard already: see `stays`.
        # The second one lets it take the key before the keyboard goes.
        before = "100" if self.is_still_at_rest() else "500"
        self.rested = None
        press, release = (["-M", held], ["-m", held]) if held else ([], [])
        words = ["wtype", "-s", before, *press, "-k", name, *release, "-s", "500"]
        subprocess.check_call(words, env=self.environment)

    def closes_all(self):
        """The keys of `Close all`."""
        keys = ["-M", "ctrl", "-M", "shift", "-k", "w", "-m", "shift", "-m", "ctrl"]
        subprocess.check_call(["wtype", "-s", "500", *keys, "-s", "500"], env=self.environment)

    def leaves(self):
        """In the question of a tab, what leaves all as it is: after what throws it away and Cancel."""
        steps = ["-k", "Tab", "-s", "200"] * 3
        command = ["wtype", "-s", "500", *steps, "-k", "Return", "-s", "500"]
        subprocess.check_call(command, env=self.environment)

    def type(self, opens, words, ends):
        """A field that comes with a key, what is typed in it, and the key that keeps it. In one go: a
        field is done with once the keyboard is gone."""
        command = ["wtype", "-s", "500", "-k", opens, "-s", "500", words]
        command += ["-s", "500", "-k", ends, "-s", "500"]
        subprocess.check_call(command, env=self.environment)

    def names(self, held, *words):
        """What asks for a name, then what is typed there, in one go as well."""
        keys = [word for key in held for word in ("-M", key)]
        keys += ["-k", "s"] + [word for key in held for word in ("-m", key)]
        command = ["wtype", "-s", "500", *keys, "-s", "800", *words]
        return subprocess.Popen(command, env=self.environment)

    def find(self, words):
        """Types in the field, in place of what it holds."""
        keys = ["-M", "ctrl", "-k", "f", "-m", "ctrl"]
        command = ["wtype", "-s", "500", *keys, "-s", "500", words, "-s", "500"]
        subprocess.check_call(command, env=self.environment)

    def glance(self, name):
        """What the screen shows now: the caret of a field only lets the window be still five seconds
        after what is typed."""
        subprocess.check_call(["grim", self.folder / f"{name}.png"], env=self.environment)

    def is_drawn(self):
        # The small pictures of the list are drawn by the processor. Any second in a row will do: counted
        # from the last thing that was drawn, it is over sooner than one that starts at a fixed time.
        seen = []

        def rests():
            now = time.monotonic()
            seen.append((now, self.ticks()))
            # The last moment that is a second away, or more.
            while len(seen) > 1 and seen[1][0] <= now - 1:
                seen.pop(0)
            start, before = seen[0]
            return now - start >= 1 and seen[-1][1] - before < 0.02 * TICKS

        until("the end of the drawing", 240, rests)
        self.rested = seen[-1]

    def leave_line(self, mouse):
        """Takes the mouse from the line of a setting to the view, once the line is let go. A line that is
        held covers the window: what moves before the next image is not heard by the view, which gives its
        outline back only when the mouse moves in it."""
        self.is_drawn()
        mouse.move(WIDTH // 2, 120)

    def shot(self, name):
        """What the screen shows once nothing moves: its width, and its pixels."""
        self.is_drawn()
        return self.now(name)

    def now(self, name):
        """The same at once, while something moves."""
        self.glance(name)
        return self.pixels()

    def pixels(self):
        """The same, which no file keeps."""
        raw = subprocess.check_output(["grim", "-t", "ppm", "-"], env=self.environment)
        kind, size, _, pixels = raw.split(b"\n", 3)
        assert kind == b"P6", kind
        wide, high = map(int, size.split())
        assert len(pixels) == wide * high * 3
        return wide, pixels

    def changed(self, name, before, left, least=0):
        """The same, once it is not as it was before: more than this share of what is at the right of a
        column has changed. For what comes by itself a while later, and that the scene checks after."""

        def other():
            picture = self.shot(name)
            return picture if difference(before, picture, left) > least else None

        return until(f"{name}: what changes the picture", 60, other)

    def comes(self, name, act):
        """What an act on a window at rest opens, a list or what asks for a name, once it is there and stays
        the same for a second. The caret of its field may blink meanwhile: [`shot`] would wait until it
        does not any more. The picture before tells that something came."""
        before = self.pixels()
        act()
        last = [time.monotonic(), self.pixels()]

        def stays_there():
            picture = self.pixels()
            if rows_apart(last[1], picture) > CARET:
                last[:] = time.monotonic(), picture
            return time.monotonic() - last[0] >= 1 and rows_apart(before, picture) > CARET

        until(f"{name}: what is opened", 60, stays_there)
        self.glance(name)

    def model(self, name, scale=1):
        """The same, once a model is in the picture: it is far from the grey of the studio."""

        def there():
            picture = self.shot(name)
            seen = [red for _, red in reds(picture, COLUMN * scale + 1)]
            usual = max(set(seen), key=seen.count)
            share = sum(abs(red - usual) > 40 for red in seen) / len(seen)
            print(f"{name}: {share:.1%} of the picture is not its background")
            return picture if share > 0.03 else None

        return until(f"the model of {name}", 60, there)


def rows_apart(one, other):
    """How many lines of pixels are not the same."""
    (wide, pixels), (_, others) = one, other
    lines = range(0, len(pixels), wide * 3)
    return sum(pixels[at : at + wide * 3] != others[at : at + wide * 3] for at in lines)


def reds(picture, left):
    """The red of the pixels at the right of a column, one of them out of five."""
    wide, pixels = picture
    for at in range(0, len(pixels) // 3, 5):
        if at % wide >= left:
            yield at, pixels[at * 3]


def without_edge(picture, top, bottom):
    """A picture between two lines, without what is at its sides: the mark of the keyboard is there."""
    wide, pixels = picture
    rows = (pixels[(y * wide + 4) * 3 : ((y + 1) * wide - 4) * 3] for y in range(top, bottom))
    return wide - 8, b"".join(rows)


def pixels_apart(one, other, left):
    """How many pixels at the right of a column are not the same, each of them: a line of one pixel
    may fall between those that [`difference`] looks at."""
    (wide, pixels), (_, others) = one, other
    count = len(pixels) // 3
    return sum(
        at % wide >= left and abs(pixels[at * 3] - others[at * 3]) > 8 for at in range(count)
    )


def difference(one, other, left):
    """The share of the pixels that are not the same, at the right of a column."""
    pairs = list(zip(reds(one, left), reds(other, left)))
    return sum(abs(a[1] - b[1]) > 8 for a, b in pairs) / len(pairs)


# What runs side by side on CI, each group in a job of its own: tools/ci-window-test.sh holds the
# jobs of ci.yml to these names.
GROUPS = {
    "dark": [
        no_folder,
        views,
        search,
        several,
        tabs,
        back,
        saved,
        follows,
        sizes_can,
        scale_2,
        broken,
        gone,
        kept_dark,
        several_tabs_ask_once,
        several_tabs_come_back,
        variants_dark,
        both_sides_dark,
        library_of_variants_dark,
        given_dark,
        textures_dark,
        textures_light,
        looks_dark,
        looks_light,
        layers_dark,
        layers_light,
        scripts_dark,
        scripts_light,
        behind_dark,
        behind_light,
        a_killed_window_comes_back_as_it_was,
    ],
    "parts": [
        panel_dark,
        parts_dark,
        glides_dark,
        changes_dark,
        history_dark,
        exports_dark,
        settings_dark,
        play_dark,
        movements_dark,
        pieces_dark,
        fixings_dark,
        shapes_dark,
        inscribed_dark,
        compared_dark,
        references_dark,
        inside_dark,
        pixels_dark,
        sizing_dark,
        sizing_light,
        sizes_at_once_dark,
        sizes_at_once_light,
        files_dark,
        eyes_dark,
        thousands,
        long_folders_dark,
        list_and_grid,
        same_name_dark,
        a_full_disk_keeps_the_trial_and_the_file,
    ],
    "light": [
        library_light,
        grid_light,
        same_name_light,
        panel_light,
        parts_light,
        glides_light,
        changes_light,
        a_click_during_a_new_picture_is_not_lost,
        history_light,
        settings_light,
        play_light,
        movements_light,
        pieces_light,
        fixings_light,
        shapes_light,
        inscribed_light,
        compared_light,
        references_light,
        inside_light,
        pixels_light,
        files_light,
        eyes_light,
        kept_light,
        variants_light,
        both_sides_light,
        library_of_variants_light,
        given_light,
        exports_light,
        long_folders_light,
    ],
    "scripts": [
        script_side_dark,
        typing_dark,
        wrong_dark,
        lines_dark,
        new_script_dark,
        same_dark,
        made_of_dark,
        occurrence_around_dark,
        placing_dark,
        piling_dark,
        met_dark,
        objects_dark,
        points_dark,
        volumes_dark,
        alone_dark,
        findings_dark,
        checks_dark,
        engine_dark,
        limits_dark,
        lost_text_dark,
        script_side_light,
        typing_light,
        wrong_light,
        lines_light,
        new_script_light,
        same_light,
        made_of_light,
        occurrence_around_light,
        placing_light,
        piling_light,
        met_light,
        objects_light,
        points_light,
        volumes_light,
        alone_light,
        findings_light,
        checks_light,
        engine_light,
        limits_light,
        lost_text_light,
        zone_dark,
        zone_light,
    ],
}


# What a pull request runs: the scene that goes through the most of the window, in a minute or so.
SMOKE = [views]


def asked(names):
    """The scenes of these groups, scenes and shares, or all of them, each once."""
    grouped = [play for group in GROUPS.values() for play in group]
    for play in SCENES:
        if grouped.count(play) != 1:
            fail(f"the scene {play.__name__} is in {grouped.count(play)} groups, not in one")
    known = {play.__name__: [play] for play in SCENES} | GROUPS | {"smoke": SMOKE}
    every = "".join(f"{play.__name__}\n" for play in SCENES)
    for name in names:
        if SHARE.fullmatch(name):
            dealt = subprocess.check_output([DEAL, name], input=every, text=True).split()
            known[name] = [play for play in SCENES if play.__name__ in dealt]
            if not known[name]:
                fail(f"the share {name} has no scene")
        if name not in known:
            fail(f"no group and no scene is named {name}")
    return list(dict.fromkeys(play for name in names or GROUPS for play in known[name]))


if __name__ == "__main__":
    if sys.argv[1:2] == ["--list"]:
        for name in sys.argv[2:] or GROUPS:
            print("\n".join(f"{name} {play.__name__}" for play in asked([name])))
    else:
        # What is said comes as it is done, for a run that stops to show where.
        sys.stdout.reconfigure(line_buffering=True)
        main(sys.argv[1], pathlib.Path(sys.argv[2]), asked(sys.argv[3:]))
