#!/usr/bin/env python3
"""Clipboard bridge between the Mac and the Nova VM (protocol: libs/nova-wm/src/bridge.rs).

  scripts/vmclip.py push [file]   send the Mac clipboard (or a file) to Nova's clipboard; then Ctrl-V in Nova
  scripts/vmclip.py pull          copy Nova's clipboard to the Mac clipboard
  scripts/vmclip.py watch         keep both clipboards in sync: Cmd-C on the Mac, Ctrl-V in Nova, and Ctrl-C in Nova, Cmd-V on the Mac
  scripts/vmclip.py daemon        the same, in the background; scripts/run-vbox.sh starts it with the VM (disk/vmclip.log)
  scripts/vmclip.py stop          stop the background daemon

It talks to the VM's serial port, which scripts/run-vbox.sh connects to the unix socket disk/nova-serial.sock. Only one program
can hold that socket. Something MUST be connected from the moment the VM starts: the firmware prints its console to that port
and stalls while nobody reads it (a boot takes minutes instead of seconds), which is why run-vbox.sh starts the daemon.
push and pull pause the daemon, do their job and start it again. The bridge itself lives in the GUI session (the Nova
desktop must be running).
"""
import os, sys, time, socket, select, signal, base64, subprocess, binascii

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

PIDFILE = os.path.join(os.path.dirname(SOCK), "vmclip.pid")
LOGFILE = os.path.join(os.path.dirname(SOCK), "vmclip.log")
CMDFILE = os.path.join(os.path.dirname(SOCK), "nova-trace.cmd")
TRACEFILE = os.path.join(os.path.dirname(SOCK), "nova-trace.log")

class Link:
    def __init__(self, wait=0):
        """Connect to the VM's serial socket, retrying for `wait` seconds (the VM creates it while it starts)."""
        end = time.time() + wait
        while True:
            self.s = socket.socket(socket.AF_UNIX)
            self.s.settimeout(10)                  # a stuck VM must not hang us forever
            try:
                self.s.connect(SOCK)
                break
            except OSError as e:
                self.s.close()
                if time.time() >= end:
                    sys.exit("vmclip: cannot connect to %s (%s). Start the VM with scripts/run-vbox.sh; another vmclip may hold the socket." % (os.path.normpath(SOCK), e))
                time.sleep(0.2)
        self.buf = b""

    def close(self):
        """Ask Nova to stop writing, read what is still on the way, then disconnect: VirtualBox refuses every later
        connection if the guest writes while the client goes away."""
        try:
            self.s.sendall(b"\nNTR? quiet\n")
            end = time.time() + 0.6
            while time.time() < end:
                if select.select([self.s], [], [], 0.1)[0] and not self.s.recv(65536):
                    break
            self.s.close()
        except OSError:
            pass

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

def daemon_pid():
    try:
        pid = int(open(PIDFILE).read().strip())
        os.kill(pid, 0)
        return pid
    except (OSError, ValueError):
        return None

def stop_daemon():
    pid = daemon_pid()
    if pid:
        try:
            os.kill(pid, 15)
        except OSError:
            pass
        for _ in range(50):
            if daemon_pid() is None:
                break
            time.sleep(0.1)
    return pid is not None

def start_daemon():
    log = open(LOGFILE, "a")
    subprocess.Popen([sys.executable, os.path.abspath(__file__), "daemon"], stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)

def sync_loop(link, quiet_until_up):
    """Drain the port; once the guest answers, keep both clipboards in sync. Returns when the VM goes away."""
    last = pbpaste()                               # what both sides are known to hold; do not echo it back
    up, next_ping = False, 0.0
    while True:
        try:                                       # scripts/trace.py leaves its request here: no reconnect needed
            with open(CMDFILE) as f:
                request = f.read().strip()
            os.remove(CMDFILE)
            link.send(("\nNTR? %s\n" % request).encode())
        except OSError:
            pass
        for l in link.lines(0.4):
            if "NTR " in l:                          # the system trace (scripts/trace.py reads this file)
                with open(TRACEFILE, "a") as f:
                    f.write(l[l.index("NTR "):] + "\n")
            if "NCB1 " in l:
                if not up:
                    up = True
                    print("vmclip: bridge up", flush=True)
                if "NCB1 C " in l:
                    d = link.pull()
                    if d is not None and d != last:
                        last = d
                        pbcopy(d)
                        print("vmclip: Nova -> Mac, %d bytes" % len(d), flush=True)
        if not up:
            if time.time() >= next_ping:             # the desktop starts about a minute after the firmware
                link.send(b"NCB1 P\n")
                next_ping = time.time() + 2.0
            continue
        cur = pbpaste()
        if cur != last and cur:
            try:
                n = link.push(cur)
                last = cur
                print("vmclip: Mac -> Nova, %d bytes" % n, flush=True)
            except RuntimeError as e:
                print("vmclip: %s" % e, file=sys.stderr, flush=True)

def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else ""
    if cmd not in ("push", "pull", "watch", "daemon", "stop"):
        sys.exit(__doc__)
    if cmd == "stop":
        print("vmclip: daemon stopped" if stop_daemon() else "vmclip: no daemon was running")
        return
    if cmd == "daemon":
        if daemon_pid() not in (None, os.getpid()):
            sys.exit("vmclip: a daemon is already running (pid %d)" % daemon_pid())
        open(PIDFILE, "w").write(str(os.getpid()))
        signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))      # `stop`: leave through the finally below
        link = None
        try:
            link = Link(wait=60)
            print("vmclip: daemon connected", flush=True)
            sync_loop(link, True)
        finally:
            if link:
                link.close()
            try:
                if int(open(PIDFILE).read().strip()) == os.getpid():
                    os.remove(PIDFILE)
            except (OSError, ValueError):
                pass
        return
    paused = stop_daemon() if cmd != "watch" else False
    if cmd == "watch":
        if daemon_pid():
            sys.exit("vmclip: the background daemon already syncs the clipboards (stop it with `vmclip.py stop` to run watch here)")
    link = None
    try:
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
            sync_loop(link, False)
    finally:
        if link:
            link.close()
        if paused:
            start_daemon()

if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        pass
