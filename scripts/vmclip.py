#!/usr/bin/env python3
"""Clipboard bridge between the Mac and the Nova VM (protocol: libs/nova-wm/src/bridge.rs).

  scripts/vmclip.py push [file]   send the Mac clipboard (or a file) to Nova's clipboard; then Ctrl-V in Nova
  scripts/vmclip.py pull          copy Nova's clipboard to the Mac clipboard
  scripts/vmclip.py watch         keep both clipboards in sync: Cmd-C on the Mac, Ctrl-V in Nova, and Ctrl-C in Nova, Cmd-V on the Mac

It talks to the VM's serial port, which scripts/run-vbox.sh connects to the unix socket disk/nova-serial.sock. Only one program
can hold that socket, so stop `watch` before using push or pull. Needs the Nova desktop to be running (the bridge lives in
the GUI session), and the VM started with scripts/run-vbox.sh.
"""
import os, sys, time, socket, select, base64, subprocess, binascii

SOCK = os.environ.get("NOVA_SERIAL", os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "disk", "nova-serial.sock"))
CHUNK = 192
MAX_CLIP = 64 * 1024

def crc16(data: bytes) -> int:
    return binascii.crc_hqx(data, 0xFFFF)          # CRC-16/CCITT-FALSE

def chunk_lines(data: bytes):
    n = max(1, -(-len(data) // CHUNK))
    for i in range(n):
        part = data[i * CHUNK:(i + 1) * CHUNK]
        yield i, n, ("NCB1 S %d/%d %s %04x\n" % (i, n, base64.b64encode(part).decode() or "-", crc16(part))).encode()

class Link:
    def __init__(self):
        self.s = socket.socket(socket.AF_UNIX)
        self.s.settimeout(10)                      # a stuck VM must not hang us forever
        try:
            self.s.connect(SOCK)
        except OSError as e:
            sys.exit("vmclip: cannot connect to %s (%s). Start the VM with scripts/run-vbox.sh; another vmclip may hold the socket." % (os.path.normpath(SOCK), e))
        self.buf = b""

    def send(self, b: bytes):
        self.s.sendall(b)

    def lines(self, timeout):
        """Yield complete lines that arrive within `timeout` seconds (stops early when the caller stops iterating)."""
        end = time.time() + timeout
        while True:
            while b"\n" in self.buf:
                line, self.buf = self.buf.split(b"\n", 1)
                yield line.decode("utf-8", "replace").rstrip("\r")
            left = end - time.time()
            if left <= 0:
                return
            r, _, _ = select.select([self.s], [], [], left)
            if r:
                d = self.s.recv(65536)
                if not d:
                    sys.exit("vmclip: the VM closed the serial port")
                self.buf += d

    def expect(self, pred, timeout):
        for l in self.lines(timeout):
            i = l.find("NCB1 ")
            if i >= 0:
                f = l[i + 5:].split(" ")
                r = pred(f)
                if r is not None:
                    return r
        return None

    def ping(self, tries=3):
        for _ in range(tries):
            self.send(b"NCB1 P\n")
            if self.expect(lambda f: True if f[0] == "R" else None, 1.0):
                return True
        return False

    def push(self, data: bytes):
        if len(data) > MAX_CLIP:
            print("vmclip: clipboard is %d bytes, only the first %d are sent" % (len(data), MAX_CLIP), file=sys.stderr)
            data = data[:MAX_CLIP]
        for i, n, line in chunk_lines(data):
            for attempt in range(8):
                self.send(line)
                r = self.expect(lambda f, i=i: f[0] if f[0] in ("A", "N") and f[1] == str(i) else None, 1.0)
                if r == "A":
                    break
            else:
                raise RuntimeError("chunk %d/%d was not acknowledged" % (i, n))
        return len(data)

    def pull(self):
        """Ask for the guest clipboard; returns bytes, or None when it could not be read reliably."""
        for attempt in range(4):
            self.send(b"NCB1 G\n")
            parts, total = {}, None
            def f(fields):
                nonlocal total
                if fields[0] == "D" and len(fields) >= 4:
                    i, n = map(int, fields[1].split("/"))
                    try:
                        d = b"" if fields[2] == "-" else base64.b64decode(fields[2], validate=True)
                    except Exception:
                        return None
                    if int(fields[3], 16) == crc16(d):
                        parts[i], total = d, n
                        if len(parts) == n:
                            return True
                return None
            if self.expect(f, 2.0 + 0.01 * (total or 0)) and total is not None and all(i in parts for i in range(total)):
                return b"".join(parts[i] for i in range(total))
        return None

def pbpaste() -> bytes:
    return subprocess.run(["pbpaste"], capture_output=True).stdout

def pbcopy(data: bytes):
    subprocess.run(["pbcopy"], input=data)

def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else ""
    if cmd not in ("push", "pull", "watch"):
        sys.exit(__doc__)
    link = Link()
    if not link.ping():
        sys.exit("vmclip: no answer from Nova. Is the desktop running (the bridge starts with the GUI session)?")
    if cmd == "push":
        data = open(sys.argv[2], "rb").read() if len(sys.argv) > 2 else pbpaste()
        n = link.push(data)
        print("vmclip: sent %d bytes to Nova's clipboard (Ctrl-V in Nova pastes it)" % n)
    elif cmd == "pull":
        d = link.pull()
        if d is None:
            sys.exit("vmclip: could not read Nova's clipboard")
        pbcopy(d)
        print("vmclip: copied %d bytes from Nova to the Mac clipboard" % len(d))
    else:
        print("vmclip: watching (Ctrl-C to stop)")
        last = pbpaste()                           # what both sides are known to hold; do not echo it back
        while True:
            for l in link.lines(0.4):
                if "NCB1 C " in l:
                    d = link.pull()
                    if d is not None and d != last:
                        last = d
                        pbcopy(d)
                        print("vmclip: Nova -> Mac, %d bytes" % len(d))
            cur = pbpaste()
            if cur != last and cur:
                try:
                    n = link.push(cur)
                    last = cur
                    print("vmclip: Mac -> Nova, %d bytes" % n)
                except RuntimeError as e:
                    print("vmclip: %s" % e, file=sys.stderr)

if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        pass
