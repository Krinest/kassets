#!/usr/bin/env python3
"""Opens the real window in a compositor without a screen, moves the object with a false mouse and a
false keyboard, and closes it. On CI only: it never runs on a machine with a screen.

    tools/ci-window-smoke.py <binary> <folder of the pictures>
"""

import json
import os
import pathlib
import socket
import struct
import subprocess
import sys
import tempfile
import time

# The pixels of the screen. The interface has half of them on each side.
WIDTH, HEIGHT = 1280, 800
# The bar under the picture, in the same pixels.
BAR = 2 * 46
TICKS = os.sysconf("SC_CLK_TCK")


def fail(message):
    sys.exit(f"::error::{message}")


def until(what, seconds, ready):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        found = ready()
        if found:
            return found
        time.sleep(0.2)
    fail(f"{what}: not after {seconds} s")


class Mouse:
    """A mouse made with the protocol wlr-virtual-pointer, spoken as it is on the wire."""

    MANAGER = "zwlr_virtual_pointer_manager_v1"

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

    def closer(self, notches):
        for _ in range(notches):
            # From a wheel, one notch up. The length is counted in 1/256.
            self.send(self.pointer, 5, struct.pack("=I", 0))
            self.send(self.pointer, 7, struct.pack("=IIii", self.now(), 0, -15 * 256, -1))
            self.send(self.pointer, 4, b"")
            time.sleep(0.05)


def seat(pixels):
    """The share of the window that is the seat: of a warm wood, on a grey background."""
    warm = sum(pixels[at] > pixels[at + 2] + 30 for at in range(0, len(pixels), 3))
    return warm / (WIDTH * HEIGHT)


def main(binary, folder):
    if os.environ.get("CI") != "true":
        fail("this opens a window: on CI only")
    folder.mkdir(parents=True, exist_ok=True)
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
        "output * scale 2\n"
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
        turn(binary, folder, home, environment, sway)
    except BaseException:
        log.seek(0)
        print(log.read()[-4000:])
        raise
    finally:
        sway.terminate()


def turn(binary, folder, home, environment, sway):
    def socket_of(pattern):
        found = [path for path in pathlib.Path(home).glob(pattern) if path.is_socket()]
        return found[0] if found else None

    environment["SWAYSOCK"] = str(until("sway", 20, lambda: socket_of("sway-ipc.*.sock")))
    display = until("the screen", 20, lambda: socket_of("wayland-*"))
    environment["WAYLAND_DISPLAY"] = display.name

    def ask(*words):
        return subprocess.check_output(["swaymsg", *words], env=environment, text=True)

    def is_open(node):
        inside = node["nodes"] + node["floating_nodes"]
        return node.get("app_id") == "kassets" or any(is_open(child) for child in inside)

    # There before the window, as the mouse of a real machine.
    mouse = Mouse(str(display))
    start = time.monotonic()
    said = pathlib.Path(home, "window.log")
    with open(said, "w") as errors:
        timed = environment | {"KASSETS_TIMES": "1"}
        window = subprocess.Popen([binary], env=timed, stderr=errors)

    def ticks():
        if window.poll() is not None:
            fail(f"the window closed alone, with the code {window.returncode}")
        # After the name of the process, which may hold a space.
        fields = pathlib.Path(f"/proc/{window.pid}/stat").read_text().rpartition(")")[2].split()
        return int(fields[11]) + int(fields[12])

    def used(seconds):
        """The share of one processor the window takes."""
        before = ticks()
        time.sleep(seconds)
        return (ticks() - before) / TICKS / seconds

    def shot(name):
        until("the end of the drawing", 60, lambda: used(1) < 0.02)
        subprocess.check_call(["grim", folder / f"{name}.png"], env=environment)
        raw = subprocess.check_output(["grim", "-t", "ppm", "-"], env=environment)
        kind, size, _, pixels = raw.split(b"\n", 3)
        assert kind == b"P6", kind
        wide, high = map(int, size.split())
        assert (wide, high) == (WIDTH, HEIGHT) and len(pixels) == wide * high * 3
        return pixels

    try:
        until("the window", 30, lambda: ticks() and is_open(json.loads(ask("-t", "get_tree"))))
        print(f"the window is there after {time.monotonic() - start:.1f} s")
        still = shot("still")
        print(f"it is drawn after {time.monotonic() - start:.1f} s")

        warm = seat(still)
        print(f"{warm:.1%} of the window is the seat")
        if not 0.01 < warm < 0.5:
            fail("the object is not in the window")

        idle = used(5)
        print(f"nothing moves: {idle:.2%} of a processor")
        if idle > 0.01:
            fail("the processor works while nothing moves")

        mouse.move(500, 400)
        mouse.left(1)
        for step in range(1, 21):
            mouse.move(500 + step * 10, 400 + step * 5)
        mouse.left(0)
        turned = shot("turned")
        # The arrow of the mouse is in the pictures: alone, it changes far less.
        pairs = zip(still[::3], turned[::3])
        changed = sum(abs(one - other) > 8 for one, other in pairs) / (WIDTH * HEIGHT)
        print(f"turned: {changed:.1%} of the window changed")
        if changed < 0.05:
            fail("the mouse does not turn the object")
        # Away and back, for the arrow to be at the same place.
        mouse.move(300, 200)
        mouse.move(700, 500)
        if shot("released") != turned:
            fail("the object still turns once the mouse is released")

        # The keyboard is only there as long as this runs. The pause lets the window take it.
        keyboard = subprocess.Popen(["wtype", "-s", "500", "-k", "6", "-s", "60000"], env=environment)
        time.sleep(1)
        pixels = shot("above")
        keyboard.terminate()
        keyboard.wait()
        above = seat(pixels)
        print(f"from above, {above:.1%} of the window is the seat")
        if above < 1.5 * seat(turned):
            fail("the key does not show the object from above")
        if pixels[0] > 100:
            fail("no line around the picture says that it has the keyboard")
        mouse.closer(3)
        closer = seat(shot("closer"))
        print(f"from closer, {closer:.1%}")
        if closer < 1.2 * above:
            fail("the wheel does not come closer")

        # As many pixels as the screen has: with those of the interface, it would be blurred.
        drawn = [line for line in said.read_text().splitlines() if line.startswith("picture: ")]
        if not drawn or f" {WIDTH} x {HEIGHT - BAR} " not in drawn[-1]:
            fail(f"the model is not drawn in the pixels of the screen: {drawn[-1:]}")

        ask('[app_id="kassets"]', "kill")
        code = window.wait(timeout=20)
        if code != 0:
            fail(f"closing the window gives the code {code}")
        print("closed")
    finally:
        window.kill()
        print(said.read_text())


main(sys.argv[1], pathlib.Path(sys.argv[2]))
