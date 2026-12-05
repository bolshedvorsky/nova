#!/usr/bin/env python3
"""The Nova VM in UTM: create, start and stop it, move its disk in and out, and drive it (keys, mouse, screenshots)
without touching the Mac's own cursor. UTM is scripted through AppleScript; the VM is called "Nova" (NOVA_VM).

  utm.py start [--control]      start the VM; --control opens QEMU's control socket and a VNC server on localhost,
                                which the commands further down need. Neither asks for a password: any program on this
                                Mac can drive the VM until it is started again without --control
  utm.py stop | status
  utm.py pull FILE.raw          copy the VM's disk out (the VM must be stopped)
  utm.py push FILE.raw          give the VM this disk, creating the VM if there is none (stopped)

  utm.py type TEXT              type TEXT and press Enter
  utm.py key ctrl+c [...]       press key combinations (QEMU key names: ret, esc, f10, up, down ...)
  utm.py hold NAME SECONDS      hold one key down
  utm.py move|click|right|dclick X Y     guest pixels
  utm.py drag X1 Y1 X2 Y2
  utm.py wheel up|down [N]
  utm.py shot FILE.png
"""
import glob, json, os, shutil, socket, struct, subprocess, sys, time, zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VM = os.environ.get('NOVA_VM', 'Nova')
SERIAL = os.path.join(ROOT, 'disk', 'nova-serial')          # a link to the VM's serial terminal while it runs
CONTROL = ['-qmp', 'tcp:127.0.0.1:4444,server=on,wait=off', '-vnc', '127.0.0.1:7']

QMP = ('127.0.0.1', int(os.environ.get('NOVA_QMP_PORT', 4444)))
VNC = ('127.0.0.1', int(os.environ.get('NOVA_VNC_PORT', 5907)))

PLAIN = {' ': 'spc', '-': 'minus', '=': 'equal', '[': 'bracket_left', ']': 'bracket_right', '\\': 'backslash', ';': 'semicolon',
         "'": 'apostrophe', '`': 'grave_accent', ',': 'comma', '.': 'dot', '/': 'slash', '\n': 'ret', '\t': 'tab'}
SHIFTED = dict(zip('!@#$%^&*()', '1234567890'))
SHIFTED.update(dict(zip('_+{}|:"~<>?', ['-', '=', '[', ']', '\\', ';', "'", '`', ',', '.', '/'])))


def keys_for(c):
    """The QEMU key names that type character `c` on a US keyboard."""
    if c.isascii() and c.isalnum():
        return ['shift', c.lower()] if c.isupper() else [c]
    if c in PLAIN:
        return [PLAIN[c]]
    if c in SHIFTED:
        base = SHIFTED[c]
        return ['shift', PLAIN.get(base, base)]
    raise ValueError('cannot type %r' % c)


def script(body, *args):
    """Run AppleScript inside `tell application "UTM"`; `args` are its `argv`. Returns the printed result."""
    # a file has to be made outside the tell block: the second argument is also there as `theFile`
    text = ('on run argv\nif (count of argv) > 1 then set theFile to POSIX file (item 2 of argv)\n'
            'tell application "UTM"\n%s\nend tell\nend run' % body)
    r = subprocess.run(['osascript', '-e', text, *args], capture_output=True, text=True)
    if r.returncode:
        raise RuntimeError(r.stderr.strip())
    return r.stdout.strip()


def status():
    """'stopped', 'started', ... or None when UTM has no such VM."""
    return script('if exists virtual machine named (item 1 of argv) then return (status of virtual machine named (item 1 of argv)) as text', VM) or None


def stop():
    if status() in (None, 'stopped'):
        return
    script('stop virtual machine named (item 1 of argv) by force', VM)
    for _ in range(60):
        if status() == 'stopped':
            return
        time.sleep(0.5)
    raise RuntimeError('the VM did not stop')


def need_stopped():
    if status() not in (None, 'stopped'):
        raise RuntimeError('the VM "%s" is running: scripts/utm.py stop' % VM)


def start(control=False):
    need_stopped()
    args = ', '.join('{argument string:"%s"}' % a for a in (CONTROL if control else []))
    script("""set vm to virtual machine named (item 1 of argv)
set c to configuration of vm
set qemu additional arguments of c to {%s}
update configuration of vm with c
start vm""" % args, VM)
    for _ in range(40):
        tty = script("""repeat with p in serial ports of virtual machine named (item 1 of argv)
return address of p
end repeat""", VM)
        if tty.startswith('/dev/') and os.path.exists(tty):
            break
        time.sleep(0.25)
    else:
        raise RuntimeError('the VM has no serial port')
    if os.path.lexists(SERIAL):
        os.remove(SERIAL)
    os.symlink(tty, SERIAL)


def pull(raw):
    """The VM's disk as a raw file: UTM exports a copy of the whole VM, from which the disk is read."""
    need_stopped()
    bundle = os.path.join(ROOT, 'build', 'utm-export', 'export.utm')
    shutil.rmtree(os.path.dirname(bundle), ignore_errors=True)
    os.makedirs(os.path.dirname(bundle))
    script('export virtual machine named (item 1 of argv) to theFile', VM, bundle)
    disks = [f for f in glob.glob(os.path.join(bundle, 'Data', '*')) if os.path.basename(f) != 'efi_vars.fd']
    if len(disks) != 1:
        raise RuntimeError('expected one disk in the VM, found %s' % disks)
    with open(disks[0], 'rb') as f:
        qcow = f.read(4) == b'QFI\xfb'
    if qcow:
        sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
        import qcow2raw
        qcow2raw.convert(disks[0], raw)
    else:
        shutil.copyfile(disks[0], raw)
    shutil.rmtree(os.path.dirname(bundle))


def push(raw):
    """Give the VM a copy of `raw` as its disk (UTM imports it), creating the VM when needed."""
    need_stopped()
    # a new name every time, so that UTM never takes it for the disk it already has
    work = os.path.join(ROOT, 'build', 'nova-%d.raw' % int(time.time()))
    os.makedirs(os.path.dirname(work), exist_ok=True)
    shutil.copyfile(raw, work)
    try:
        if status() is None:
            script("""set d to theFile
make new virtual machine with properties {backend:qemu, configuration:{name:(item 1 of argv), architecture:"aarch64", memory:1024, cpu cores:2, hypervisor:true, uefi:true, drives:{{interface:VirtIO, source:d}}}}
set vm to virtual machine named (item 1 of argv)
set c to configuration of vm
set displays of c to {{hardware:"virtio-gpu-pci"}}
update configuration of vm with c""", VM, work)
        else:
            script("""set d to theFile
set vm to virtual machine named (item 1 of argv)
set c to configuration of vm
set x to item 1 of drives of c
set source of x to d
set drives of c to {x}
set cpu cores of c to 2
set displays of c to {{hardware:"virtio-gpu-pci"}}
update configuration of vm with c""", VM, work)
    finally:
        os.remove(work)


class Qmp:
    def __init__(self):
        self.s = socket.create_connection(QMP, 5)
        self.f = self.s.makefile('rw')
        self.f.readline()
        self.cmd('qmp_capabilities')

    def cmd(self, name, **args):
        self.f.write(json.dumps({'execute': name, 'arguments': args}) + '\n')
        self.f.flush()
        while True:
            r = json.loads(self.f.readline())
            if 'error' in r:
                raise RuntimeError(r['error']['desc'])
            if 'return' in r:
                return r['return']

    def events(self, *events):
        self.cmd('input-send-event', events=list(events))
        time.sleep(0.05)

    def key(self, names):
        # released before the next one is sent (the default hold of 100 ms overlaps it and loses characters)
        self.cmd('send-key', keys=[{'type': 'qcode', 'data': n} for n in names], **{'hold-time': 40})
        time.sleep(0.08)

    def type(self, text):
        for c in text:
            self.key(keys_for(c))

    def hold(self, name, seconds):
        for down in (True, False):
            self.events({'type': 'key', 'data': {'down': down, 'key': {'type': 'qcode', 'data': name}}})
            if down:
                time.sleep(seconds)

    def move(self, x, y, size):
        self.events(*[{'type': 'abs', 'data': {'axis': a, 'value': v * 32768 // n}} for a, v, n in (('x', x, size[0]), ('y', y, size[1]))])

    def button(self, name, down):
        self.events({'type': 'btn', 'data': {'button': name, 'down': down}})

    def click(self, name='left'):
        self.button(name, True)
        self.button(name, False)


class Vnc:
    """Just enough of the VNC protocol (RFB 3.8, no password, raw pixels) to read the screen."""
    def __init__(self):
        self.s = socket.create_connection(VNC, 10)
        self.get(12)
        self.s.sendall(b'RFB 003.008\n')
        if 1 not in self.get(self.get(1)[0]):
            raise RuntimeError('the VNC server wants a password')
        self.s.sendall(b'\x01')
        if self.get(4) != b'\0\0\0\0':
            raise RuntimeError('VNC refused')
        self.s.sendall(b'\x01')
        self.size = struct.unpack('>HH', self.get(4))
        self.get(16)
        self.get(struct.unpack('>I', self.get(4))[0])

    def get(self, n):
        b = bytearray()
        while len(b) < n:
            c = self.s.recv(n - len(b))
            if not c:
                raise RuntimeError('VNC closed')
            b += c
        return bytes(b)

    def pixels(self):
        """The whole screen as RGB bytes."""
        w, h = self.size
        self.s.sendall(struct.pack('>BxxxBBBBHHHBBBxxx', 0, 32, 24, 0, 1, 255, 255, 255, 16, 8, 0))
        self.s.sendall(struct.pack('>BxHi', 2, 1, 0))
        self.s.sendall(struct.pack('>BBHHHH', 3, 0, 0, 0, w, h))
        while self.get(1)[0] != 0:
            raise RuntimeError('unexpected VNC message')
        fb = bytearray(w * h * 3)
        self.get(1)
        for _ in range(struct.unpack('>H', self.get(2))[0]):
            x, y, rw, rh, _encoding = struct.unpack('>HHHHi', self.get(12))
            px = self.get(rw * rh * 4)
            for r in range(rh):
                row = px[r * rw * 4:(r + 1) * rw * 4]
                out = bytearray(rw * 3)
                out[0::3], out[1::3], out[2::3] = row[2::4], row[1::4], row[0::4]
                at = ((y + r) * w + x) * 3
                fb[at:at + rw * 3] = out
        return bytes(fb)


def png(rgb, w, h):
    def chunk(kind, data):
        return struct.pack('>I', len(data)) + kind + data + struct.pack('>I', zlib.crc32(kind + data))
    raw = b''.join(b'\0' + rgb[y * w * 3:(y + 1) * w * 3] for y in range(h))
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw)) + chunk(b'IEND', b'')


def main(argv):
    if not argv:
        print(__doc__)
        return 2
    verb, args = argv[0], argv[1:]
    if verb == 'start':
        start('--control' in args)
        return 0
    if verb == 'stop':
        stop()
        return 0
    if verb == 'status':
        print(status() or 'no such VM')
        return 0
    if verb in ('pull', 'push'):
        (pull if verb == 'pull' else push)(os.path.abspath(args[0]))
        return 0
    if verb == 'shot':
        v = Vnc()
        with open(args[0], 'wb') as f:
            f.write(png(v.pixels(), *v.size))
        return 0
    q = Qmp()
    if verb == 'type':
        q.type(' '.join(args) + '\n')
    elif verb == 'key':
        for combo in args:
            q.key(combo.split('+'))
    elif verb == 'hold':
        q.hold(args[0], float(args[1]))
    elif verb == 'wheel':
        for _ in range(int(args[1]) if len(args) > 1 else 1):
            q.click('wheel-' + args[0])
    elif verb in ('move', 'click', 'right', 'dclick', 'drag'):
        size = Vnc().size
        n = [int(a) for a in args]
        q.move(n[0], n[1], size)
        if verb in ('click', 'right'):
            q.click('right' if verb == 'right' else 'left')
        elif verb == 'dclick':
            q.click()
            q.click()
        elif verb == 'drag':
            q.button('left', True)
            for i in range(1, 9):
                q.move(n[0] + (n[2] - n[0]) * i // 8, n[1] + (n[3] - n[1]) * i // 8, size)
            q.button('left', False)
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == '__main__':
    try:
        sys.exit(main(sys.argv[1:]))
    except (RuntimeError, OSError) as e:
        sys.exit('utm: %s' % e)
