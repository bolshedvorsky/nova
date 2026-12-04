#!/usr/bin/env python3
"""The system trace of the running Nova VM (kernel/src/trace.rs).

  scripts/trace.py dump        ask for the recent events (works when Nova takes no keys, outside the desktop)
  scripts/trace.py on | off    stream events from now on; they collect in disk/nova-trace.log
  scripts/trace.py show [file] print disk/nova-trace.log with kernel addresses named

Addresses in the kernel are named from target/nova-kernel.map, so use the build that is running."""
import bisect, os, re, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import vmclip

MAP = os.path.join(HERE, '..', 'target', 'nova-kernel.map')


def symbols():
    """(rva, name) of the kernel, sorted."""
    found, base = [], 0x140000000
    try:
        for line in open(MAP, errors='replace'):
            m = re.match(r'\s*Preferred load address is ([0-9a-fA-F]+)', line)
            if m:
                base = int(m.group(1), 16)
            m = re.match(r'\s*[0-9a-f]{4}:[0-9a-f]{8}\s+(\S+)\s+([0-9a-f]{16})\s', line)
            if m and int(m.group(2), 16) >= base:
                found.append((int(m.group(2), 16) - base, readable(m.group(1))))
    except OSError:
        pass
    return sorted(found)


def readable(name):
    """The path inside a mangled Rust name, roughly."""
    if not name.startswith(('_ZN', '_R')):
        return name
    name = re.sub(r'Cs[0-9a-zA-Z]+?_', 'C', name)      # crate hashes contain digits
    parts, i = [], 0
    while i < len(name):
        m = re.compile(r'(\d+)_?').match(name, i)
        if m:
            n, i = int(m.group(1)), m.end()
            parts.append(name[i:i + n])
            i += n
        else:
            i += 1
    parts = [p for p in parts if not re.fullmatch(r'h[0-9a-f]{16}', p)]
    return '::'.join(parts) or name


def name_addresses(line, table):
    def one(m):
        rva = int(m.group(1), 16)
        i = bisect.bisect_right(table, (rva, '\x7f')) - 1
        return m.group(0) + (f' ({table[i][1]}+0x{rva - table[i][0]:x})' if i >= 0 else '')
    return re.sub(r'kernel\+0x([0-9a-f]+)', one, line)


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else ''
    if cmd not in ('dump', 'on', 'off', 'show'):
        sys.exit(__doc__)
    table = symbols()
    if cmd == 'show':
        for line in open(sys.argv[2] if len(sys.argv) > 2 else vmclip.TRACEFILE, errors='replace'):
            print(name_addresses(line.rstrip(), table))
        return 0
    if vmclip.daemon_pid():
        return through_daemon(cmd, table)
    link = vmclip.Link()
    try:
        link.send(f'\nNTR? {cmd}\n'.encode())
        if cmd != 'dump':
            time.sleep(0.5)
            return 0
        return report(link.lines(30), table)
    finally:
        link.close()


def through_daemon(cmd, table):
    """The clipboard daemon holds the line: leave it the request, and read the answer from the trace file."""
    start = os.path.getsize(vmclip.TRACEFILE) if os.path.exists(vmclip.TRACEFILE) else 0
    with open(vmclip.CMDFILE + '.new', 'w') as f:
        f.write(cmd)
    os.replace(vmclip.CMDFILE + '.new', vmclip.CMDFILE)

    def lines(seconds):
        end, seen = time.time() + seconds, start
        while time.time() < end:
            if os.path.exists(vmclip.TRACEFILE):
                with open(vmclip.TRACEFILE, 'rb') as f:
                    f.seek(seen)
                    data = f.read()
                whole = data[:data.rfind(b'\n') + 1]
                seen += len(whole)
                yield from whole.decode('utf-8', 'replace').splitlines()
            time.sleep(0.2)

    if cmd == 'dump':
        return report(lines(30), table)
    time.sleep(1)
    if os.path.exists(vmclip.CMDFILE):
        print('trace: the clipboard daemon did not take the request (see disk/vmclip.log)', file=sys.stderr)
        return 1
    return 0


def report(lines, table):
    """Print a dump's lines; 0 when it was complete."""
    started = False
    for line in lines:
        if 'NTR ' not in line:
            continue
        line = line[line.index('NTR ') + 4:]
        started = started or line.startswith('dump ')
        if started:
            print(name_addresses(line, table), flush=True)
            if line == 'end':
                return 0
    print('trace: no complete answer', file=sys.stderr)
    return 1


if __name__ == '__main__':
    sys.exit(main())
