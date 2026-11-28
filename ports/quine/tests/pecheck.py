#!/usr/bin/env python3
"""pecheck.py ours.efi [reference.efi]
Validates our PE32+ against the structural rules a UEFI loader relies on, and (if a reference
built by lld-link is given) that the header conventions equal lld's: machine, subsystem,
alignments, versions, DLL characteristics, stack/heap sizes, section flags."""
import struct, sys

def parse(path):
    d = open(path, 'rb').read()
    assert d[:2] == b'MZ', 'no MZ'
    pe = struct.unpack_from('<I', d, 60)[0]
    assert d[pe:pe+4] == b'PE\0\0', 'no PE signature'
    mach, nsec, ts, symp, nsym, optsz, chars = struct.unpack_from('<HHIIIHH', d, pe + 4)
    o = pe + 24
    f = {}
    (f['magic'], f['majlink'], f['minlink'], f['code'], f['init'], f['uninit'], f['entry'], f['bocode'],
     f['base'], f['secalign'], f['filealign'], f['os'], f['osm'], f['img'], f['imgm'], f['sub'], f['subm'],
     f['win32'], f['sizeimg'], f['sizehdr'], f['csum'], f['subsys'], f['dllchars'], f['stkres'], f['stkcom'],
     f['heapres'], f['heapcom'], f['loaderflags'], f['ndir']) = struct.unpack_from('<HBBIIIIIQIIHHHHHHIIIIHHQQQQII', d, o)
    f['machine'] = mach; f['coffchars'] = chars; f['optsz'] = optsz; f['nsec'] = nsec
    dirs = struct.unpack_from('<32I', d, o + 112)
    secs = []
    s = o + optsz
    for i in range(nsec):
        name = d[s:s+8].rstrip(b'\0').decode()
        vs, va, rs, ro, _, _, _, _, ch = struct.unpack_from('<IIIIIIHHI', d, s + 8)
        secs.append(dict(name=name, vs=vs, va=va, rs=rs, ro=ro, ch=ch))
        s += 40
    return d, f, secs, dirs

d, f, secs, dirs = parse(sys.argv[1])
errs = []
def chk(c, m):
    if not c: errs.append(m)
chk(f['machine'] == 0xAA64, 'machine')
chk(f['magic'] == 0x20B, 'PE32+ magic')
chk(f['subsys'] == 10, 'subsystem EFI application')
chk(f['secalign'] == 0x1000 and f['filealign'] == 0x200, 'alignments')
chk(f['sizehdr'] % f['filealign'] == 0 and f['sizehdr'] >= 384 + 40 * f['nsec'], 'SizeOfHeaders')
chk(f['sizeimg'] % f['secalign'] == 0, 'SizeOfImage alignment')
prev_end = 0x1000
text = secs[0]
chk(text['va'] <= f['entry'] < text['va'] + text['vs'], 'entry point inside .text')
chk(f['bocode'] == text['va'], 'BaseOfCode')
chk(f['csum'] == 0, 'checksum is 0')
last = 0
for s in secs:
    chk(s['va'] % 0x1000 == 0 and s['va'] >= prev_end, 'section %s RVA aligned/ordered' % s['name'])
    chk(s['rs'] % 0x200 == 0 and (s['rs'] == 0 or s['ro'] % 0x200 == 0), 'section %s raw alignment' % s['name'])
    chk(s['ro'] + s['rs'] <= len(d), 'section %s inside the file' % s['name'])
    prev_end = s['va'] + ((s['vs'] + 0xfff) & ~0xfff)
    last = prev_end
chk(f['sizeimg'] == last, 'SizeOfImage == end of last section (%#x vs %#x)' % (f['sizeimg'], last))
# base relocations: well-formed blocks, only DIR64, inside the image
rrva, rsz = dirs[10], dirs[11]
nrel = 0
if rsz:
    rs = [s for s in secs if s['va'] == rrva]
    chk(len(rs) == 1 and rs[0]['name'] == '.reloc', 'reloc directory points at .reloc')
    ro = rs[0]['ro']
    p = 0
    while p < rsz:
        page, blk = struct.unpack_from('<II', d, ro + p)
        chk(blk >= 8 and blk % 4 == 0, 'reloc block size')
        for e in range(8, blk, 2):
            ent = struct.unpack_from('<H', d, ro + p + e)[0]
            t, off = ent >> 12, ent & 0xfff
            if t == 0: continue
            chk(t == 10, 'reloc type %d' % t)
            chk(page + off + 8 <= f['sizeimg'], 'reloc inside image')
            nrel += 1
        p += blk
for s in secs:
    chk(not (s['ch'] & 0x20000000 and s['ch'] & 0x80000000), 'W^X violated in %s' % s['name'])
if len(sys.argv) > 2:
    _, r, rsecs, _ = parse(sys.argv[2])
    for k in ['machine', 'magic', 'majlink', 'base', 'secalign', 'filealign', 'os', 'osm', 'img', 'imgm', 'sub', 'subm',
              'win32', 'csum', 'subsys', 'dllchars', 'stkres', 'stkcom', 'heapres', 'heapcom', 'loaderflags', 'ndir',
              'coffchars', 'optsz']:
        chk(f[k] == r[k], 'field %s: ours %#x, lld %#x' % (k, f[k], r[k]))
    rf = {s['name']: s['ch'] for s in rsecs}
    for s in secs:
        if s['name'] in rf: chk(s['ch'] == rf[s['name']], 'section %s flags: ours %#x lld %#x' % (s['name'], s['ch'], rf[s['name']]))
for e in errs: print('PE MISMATCH:', e)
print('%s: PE ok=%s (%d sections, %d DIR64 relocs%s)' % (sys.argv[1], not errs, f['nsec'], nrel,
      ', header conventions compared with ' + sys.argv[2] if len(sys.argv) > 2 else ''))
sys.exit(1 if errs else 0)
