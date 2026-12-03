#!/usr/bin/env python3
"""Wait until the Nova desktop is on the VM's screen (instead of sleeping a fixed time after boot).

usage: scripts/vmwait.py [timeout-seconds]     exit 0 = ready, 1 = timed out
Ready = the light taskbar along the top and the blue desktop below it, read from a screenshot.
"""
import os, struct, subprocess, sys, tempfile, time, zlib


def pixels(path, points):
    """The RGB values at `points` of an 8-bit RGB or RGBA PNG (what VirtualBox writes)."""
    d = open(path, 'rb').read()
    pos, idat = 8, b''
    while pos < len(d):
        n, kind = struct.unpack_from('>I4s', d, pos)
        body = d[pos + 8:pos + 8 + n]
        if kind == b'IHDR':
            w, h, _, colour = struct.unpack_from('>IIBB', body)
        elif kind == b'IDAT':
            idat += body
        pos += 12 + n
    bpp = 4 if colour == 6 else 3
    raw, stride = zlib.decompress(idat), w * bpp
    prev, rows, wanted = bytearray(stride), {}, {y for _, y in points}
    for y in range(min(h, max(wanted) + 1)):
        f, line = raw[y * (stride + 1)], bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b, c = prev[i], prev[i - bpp] if i >= bpp else 0
            if f == 1: line[i] = (line[i] + a) & 255
            elif f == 2: line[i] = (line[i] + b) & 255
            elif f == 3: line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        if y in wanted: rows[y] = bytes(line)
    return [tuple(rows[y][x * bpp:x * bpp + 3]) if y in rows and x < w else None for x, y in points]


def ready(path):
    if subprocess.run(['VBoxManage', 'controlvm', 'Nova', 'screenshotpng', path], capture_output=True).returncode:
        return False
    bar, desk = pixels(path, [(600, 20), (600, 400)])
    return bool(bar and desk) and min(bar) > 220 and desk[2] > desk[0] + 40


if __name__ == '__main__':
    limit = float(sys.argv[1]) if len(sys.argv) > 1 else 120
    start = time.time()
    with tempfile.TemporaryDirectory() as t:
        while time.time() - start < limit:
            if ready(os.path.join(t, 's.png')):
                print(f'desktop ready after {time.time() - start:.0f} s')
                sys.exit(0)
            time.sleep(1)
    print('timed out waiting for the desktop', file=sys.stderr)
    sys.exit(1)
