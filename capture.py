"""Renode capture sequence for the C64 emulator (not yet run).

Run from xous-dev-toolkit:
    python3 scripts/renode_capture.py --app c64 --script ../precursor-c64/capture.py

Contract: run(ctl, outdir) -> number of failed steps. The app is already launched.
"""
import os


def run(ctl, outdir) -> int:
    failures = 0

    def shot(name):
        nonlocal failures
        if not ctl.try_screenshot(os.path.join(outdir, name)):
            failures += 1

    shot("01_menu.png")
    ctl.inject_line("")                # Enter: Snake
    ctl.sleep(4.0)
    shot("02_snake.png")
    ctl.inject_string("d")             # any key starts it
    ctl.sleep(2.0)
    shot("03_snake_moving.png")
    ctl.timed_key("F4", after=1.0)     # back to the menu
    ctl.timed_key("Down", after=0.5)
    ctl.timed_key("Down", after=0.5)
    ctl.inject_line("")                # Plasma
    ctl.sleep(6.0)
    shot("04_plasma.png")
    ctl.timed_key("F4", after=1.0)     # back to the menu
    ctl.timed_key("F4", after=1.0)     # leave the app
    return failures
