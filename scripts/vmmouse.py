#!/usr/bin/env python3
"""vmmouse.py - send mouse events straight into the running Nova VM through VirtualBox's own API.

Nothing touches the Mac's real cursor, so the owner can keep using the Mac while a script drives the guest.
Coordinates are GUEST pixels (e.g. 1920x1200 at the default mode). The VM must run with the USB tablet
(scripts/run-vbox.sh sets it), which takes absolute positions.

  vmmouse.py move X Y                 glide the pointer to X,Y
  vmmouse.py click X Y [right]        move, then press and release (left by default)
  vmmouse.py dclick X Y               double click
  vmmouse.py drag X1 Y1 X2 Y2         press at X1,Y1, glide to X2,Y2, release
  vmmouse.py wheel N                  scroll N notches (negative = up)

Environment: VM (default "Nova"), VMMOUSE_FROM="x,y" to start a glide from a known point (default: the last position this
script used, stored in /tmp/vmmouse.pos).
"""
import os
import sys
import time

VBOX_HOME = "/Applications/VirtualBox.app/Contents/MacOS"
os.environ.setdefault("VBOX_APP_HOME", VBOX_HOME)
sys.path.insert(0, VBOX_HOME + "/sdk/installer/python")
from vboxapi import VirtualBoxManager  # noqa: E402

POS_FILE = "/tmp/vmmouse.pos"
LEFT, RIGHT, MIDDLE = 1, 2, 4


def last_pos():
    try:
        x, y = open(POS_FILE).read().split(",")
        return int(x), int(y)
    except Exception:
        return 960, 600


class Mouse:
    def __init__(self, vm):
        self.mgr = VirtualBoxManager(None, None)
        vb = self.mgr.getVirtualBox()
        self.session = self.mgr.getSessionObject(vb)
        machine = vb.findMachine(vm)
        machine.lockMachine(self.session, self.mgr.constants.LockType_Shared)
        self.mouse = self.session.console.mouse
        self.x, self.y = last_pos()
        self.buttons = 0

    def close(self):
        try:
            self.session.unlockMachine()
        except Exception:
            pass

    def put(self, x, y, dz=0, buttons=None):
        if buttons is not None:
            self.buttons = buttons
        self.x, self.y = int(x), int(y)
        self.mouse.putMouseEventAbsolute(self.x, self.y, dz, 0, self.buttons)
        open(POS_FILE, "w").write("%d,%d" % (self.x, self.y))

    def glide(self, x, y, steps=24, pause=0.015):
        x0, y0 = self.x, self.y
        if (x0, y0) == (int(x), int(y)):
            return                                   # already there: no glide (keeps double clicks fast)
        for i in range(1, steps + 1):
            self.put(x0 + (x - x0) * i / steps, y0 + (y - y0) * i / steps)
            time.sleep(pause)

    def click(self, x, y, button=LEFT, settle=0.05):
        self.glide(x, y)
        time.sleep(settle)
        self.put(x, y, buttons=button)
        time.sleep(0.05)
        self.put(x, y, buttons=0)
        time.sleep(0.05)


def main(argv):
    if len(argv) < 2:
        print(__doc__)
        return 2
    cmd = argv[1]
    m = Mouse(os.environ.get("VM", "Nova"))
    try:
        if cmd == "move":
            m.glide(int(argv[2]), int(argv[3]))
        elif cmd == "click":
            m.click(int(argv[2]), int(argv[3]), RIGHT if len(argv) > 4 and argv[4] == "right" else LEFT)
        elif cmd == "dclick":
            m.click(int(argv[2]), int(argv[3]))
            m.click(int(argv[2]), int(argv[3]), settle=0)      # second click right after the first: inside the double-click time
        elif cmd == "drag":
            x1, y1, x2, y2 = (int(a) for a in argv[2:6])
            m.glide(x1, y1)
            time.sleep(0.05)
            m.put(x1, y1, buttons=LEFT)
            time.sleep(0.08)
            m.glide(x2, y2, steps=30)
            time.sleep(0.05)
            m.put(x2, y2, buttons=0)
        elif cmd == "wheel":
            m.put(m.x, m.y, dz=int(argv[2]))
        else:
            print(__doc__)
            return 2
    finally:
        m.close()
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
