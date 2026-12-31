#!/usr/bin/env bash
# The waits of tools/ci-window-smoke.py, with a clock and a window that are not real: no window is opened.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
python3 -I - "$here/ci-window-smoke.py" <<'END'
import importlib.util
import sys

sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("smoke", sys.argv[1])
smoke = importlib.util.module_from_spec(spec)
spec.loader.exec_module(smoke)


class Clock:
    now = 100.0

    def monotonic(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds


class Fake(smoke.Kassets):
    """It works at some moments, a tick each hundredth of a second, and shows a picture from each moment."""

    def __init__(self, works=(), shows=()):
        self.works, self.shows, self.rested = works, shows, None
        self.kept = []

    def ticks(self):
        done = sum(max(0, min(clock.now, end) - start) for start, end in self.works)
        return round(done * smoke.TICKS)

    def pixels(self):
        clock.now += 0.05
        return [picture for start, picture in self.shows if start <= clock.now][-1]

    def glance(self, name):
        self.kept.append(name)


def picture(*lines, caret=False):
    """Of ten pixels by a hundred, white but for some lines, and for a caret of 16."""
    rows = [bytes(30) if at in lines or caret and 80 <= at < 96 else b"\xff" * 30 for at in range(100)]
    return 10, b"".join(rows)


def lasts(act):
    start = clock.now
    act()
    return clock.now - start


def fails(words, act):
    try:
        act()
    except SystemExit as end:
        assert words in str(end), end
        return
    raise AssertionError("it passes")


def the_wait_ends_a_second_after_the_last_drawing():
    took = lasts(Fake([(0, 100.3)]).is_drawn)
    assert 1.2 < took < 1.5, took


def a_window_that_never_rests_fails_with_words():
    fails("the end of the drawing: not after 240 s", Fake([(0, 1000)]).is_drawn)


def a_short_rest_between_two_drawings_is_not_the_end():
    took = lasts(Fake([(100, 100.5), (101.3, 102)]).is_drawn)
    assert took > 2.9, took


def pause(window):
    said = []
    smoke.subprocess.check_call = lambda words, env: said.append(words[2])
    window.environment = {}
    window.key("Down")
    return said[0]


def a_key_only_waits_for_a_window_that_may_be_busy():
    window = Fake()
    assert pause(window) == "500", "nothing is known of it"
    window.is_drawn()
    assert pause(window) == "100", "it is at rest"
    assert pause(window) == "500", "a key was given"
    window.is_drawn()
    clock.sleep(0.1)
    smoke.Mouse.moved = clock.now
    assert pause(window) == "500", "the mouse did something"
    window.is_drawn()
    window.works = [(clock.now, clock.now + 0.5)]
    clock.sleep(0.5)
    assert pause(window) == "500", "it draws again by itself"


def the_picture_before_is_not_the_one_that_changed():
    window = Fake(shows=[(0, picture()), (104, picture(*range(50)))])
    found = []
    took = lasts(lambda: found.append(window.changed("late", picture(), 0, 0.1)))
    assert took > 4 and found == [picture(*range(50))], took
    fails("late: what changes the picture: not after 60 s", lambda: Fake(shows=[(0, picture())]).changed("late", picture(), 0))


def a_caret_that_blinks_is_neither_what_comes_nor_what_moves():
    blinks = [(100 + at / 2, picture(caret=at % 2 == 1)) for at in range(200)]
    fails("list: what is opened: not after 60 s", lambda: Fake(shows=[(0, picture()), *blinks]).comes("list", lambda: None))
    # Half of the list, then all of it, with a caret.
    clock.now = 100.0
    grows = [(0, picture()), (102, picture(*range(40)))]
    grows += [(103 + at / 2, picture(*range(75), caret=at % 2 == 1)) for at in range(200)]
    window = Fake(shows=grows)
    took = lasts(lambda: window.comes("list", lambda: None))
    assert 3.9 < took < 4.5 and window.kept == ["list"], took


failed = 0
for test in [
    the_wait_ends_a_second_after_the_last_drawing,
    a_window_that_never_rests_fails_with_words,
    a_short_rest_between_two_drawings_is_not_the_end,
    a_key_only_waits_for_a_window_that_may_be_busy,
    the_picture_before_is_not_the_one_that_changed,
    a_caret_that_blinks_is_neither_what_comes_nor_what_moves,
]:
    clock = smoke.time = Clock()
    smoke.Mouse.moved = 0.0
    try:
        test()
        print(f"ok   {test.__name__}")
    except (AssertionError, SystemExit) as error:
        print(f"FAIL {test.__name__}: {error}")
        failed = 1
sys.exit(failed)
END
