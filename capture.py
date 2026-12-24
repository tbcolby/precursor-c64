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
    ctl.timed_key("Down", after=0.5)   # past The wild wood
    ctl.inject_line("")                # Enter: Rooftops
    ctl.sleep(4.0)
    ctl.inject_string(" ")             # Space starts it
    ctl.sleep(2.0)
    shot("02_rooftops.png")
    ctl.timed_key("F4", after=2.0)     # pause menu
    shot("03_pause.png")
    ctl.timed_key("Up", after=0.5)     # stays on the first line
    for _ in range(14):
        ctl.timed_key("Down", after=0.5)
    ctl.inject_line("")                # back to the programs
    ctl.sleep(3.0)
    ctl.timed_key("F4", after=1.0)     # leave the app
    return failures
