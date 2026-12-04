#!/usr/bin/env python3
"""Wait until the Nova desktop is on the VM's screen (instead of sleeping a fixed time after boot).

usage: scripts/vmwait.py [timeout-seconds]     exit 0 = ready, 1 = timed out
Ready = the light taskbar along the top and the blue desktop below it, read over VNC (the VM must be started with --control).
"""
import os, sys, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import utm


seen = 'nothing'                # what the last look found, for the message when it times out


def ready():
    global seen
    try:
        screen = utm.Vnc()
        rgb, (w, h) = screen.pixels(), screen.size
    except (OSError, RuntimeError) as e:
        seen = f'no screen ({e})'
        return False
    bar, desk = [rgb[(y * w + x) * 3:(y * w + x) * 3 + 3] for x, y in ((600, 20), (600, 400))]
    seen = f'{w}x{h}, bar {list(bar)}, desktop {list(desk)}'
    return len(desk) == 3 and min(bar) > 220 and desk[2] > desk[0] + 40


if __name__ == '__main__':
    limit = float(sys.argv[1]) if len(sys.argv) > 1 else 120
    start = time.time()
    while time.time() - start < limit:
        if ready():
            print(f'desktop ready after {time.time() - start:.0f} s')
            sys.exit(0)
        time.sleep(1)
    print(f'timed out waiting for the desktop; last seen: {seen}', file=sys.stderr)
    sys.exit(1)
