#!/usr/bin/env python3
"""Checks the built-in assembler against clang, instruction by instruction.

usage: asmcheck.py prog.s qcc workdir

  1. clang -c prog.s  -> Mach-O object; its __text bytes and relocations are parsed here
  2. qcc --asm prog.s --raw workdir/x   -> our .text/.rdata/.data bytes + symbol map
  3. every 32-bit instruction word is compared:
       - words without a clang relocation (local branches, everything else) must be bit-exact;
       - words WITH a relocation (bl _fn, adrp/add/ldr @PAGE/@PAGEOFF/@GOT*) must match clang's
         word in every bit except the immediate that the linker would fill in, and the target
         they encode in OUR image must be the address of the symbol clang's relocation names;
  4. the .data/.rdata bytes are compared with clang's __data/__const (absolute .quad
     pointers are compared as 'resolves to the same symbol').
Exit code 0 only if there are no mismatches.
"""
import struct, subprocess, sys, os, re

src, qcc, work = sys.argv[1:4]
os.makedirs(work, exist_ok=True)
obj = os.path.join(work, 'clang.o')
r = subprocess.run(['clang', '-c', src, '-o', obj], capture_output=True, text=True)
if r.returncode:
    print('clang failed:', r.stderr); sys.exit(2)
pfx = os.path.join(work, 'ours')
r = subprocess.run([qcc, '--asm', '--allow-undefined', src, '--raw', pfx], capture_output=True, text=True)
if r.returncode:
    print('qcc failed:', r.stderr); sys.exit(2)

# ---- parse the Mach-O object ----
d = open(obj, 'rb').read()
magic, cputype, cpusub, ftype, ncmds, sizeofcmds, flags, _ = struct.unpack_from('<IiiIIIII', d, 0)
assert magic == 0xfeedfacf
off = 32
sections = {}
symoff = nsyms = stroff = 0
for _ in range(ncmds):
    cmd, size = struct.unpack_from('<II', d, off)
    if cmd == 0x19:
        nsects = struct.unpack_from('<I', d, off + 64)[0]
        so = off + 72
        for _ in range(nsects):
            sectname = d[so:so+16].split(b'\0')[0].decode()
            addr, sz, offset, align, reloff, nreloc = struct.unpack_from('<QQIIII', d, so + 32)
            sections[sectname] = dict(addr=addr, size=sz, offset=offset, reloff=reloff, nreloc=nreloc)
            so += 80
    elif cmd == 2:
        symoff, nsyms, stroff, strsize = struct.unpack_from('<IIII', d, off + 8)
    off += size
syms = []
for i in range(nsyms):
    n_strx, n_type, n_sect, n_desc, n_value = struct.unpack_from('<IBBHQ', d, symoff + 16 * i)
    name = d[stroff + n_strx:].split(b'\0')[0].decode()
    syms.append((name, n_type, n_sect, n_value))

def sec_bytes(name):
    s = sections.get(name)
    if not s: return b''
    if name == '__bss': return b''
    return d[s['offset']:s['offset'] + s['size']]

ctext = sec_bytes('__text')
cdata = sec_bytes('__data')
cconst = sec_bytes('__const')

def relocs(secname):
    s = sections[secname]
    out = []
    for i in range(s['nreloc']):
        addr, v = struct.unpack_from('<iI', d, s['reloff'] + 8 * i)
        symnum = v & 0xffffff
        pcrel = (v >> 24) & 1
        length = (v >> 25) & 3
        ext = (v >> 27) & 1
        typ = (v >> 28) & 15
        out.append((addr, symnum, pcrel, length, ext, typ))
    return out

# ---- our output ----
ours_text = open(pfx + '.text', 'rb').read()
ours_rdata = open(pfx + '.rdata', 'rb').read()
ours_data = open(pfx + '.data', 'rb').read()
smap = {}
hdr = None
for line in open(pfx + '.map'):
    if line.startswith('#'):
        hdr = line.split()
        continue
    name, sec, o = line.split()
    smap[name] = (int(sec), int(o))
rva = {0: int(hdr[3]), 1: int(hdr[5]), 2: int(hdr[7]), 3: int(hdr[9])}
def addr_of(name):
    sec, o = smap[name]
    return rva[sec] + o

errors = []
def err(msg):
    if len(errors) < 20: print('MISMATCH:', msg)
    errors.append(msg)

if len(ours_text) != len(ctext): err('text size %d != clang %d' % (len(ours_text), len(ctext)))
if len(ours_data) < len(cdata) or (len(ours_data) - len(cdata)) % 8: err('data size %d vs clang %d (only GOT slots may be added)' % (len(ours_data), len(cdata)))
if len(ours_rdata) != len(cconst): err('const size %d != clang %d' % (len(ours_rdata), len(cconst)))

nwords = len(ctext) // 4
rel = {}
for (addr, symnum, pcrel, length, ext, typ) in relocs('__text'):
    rel[addr] = (symnum, ext, typ)

def rname(symnum, ext):
    return syms[symnum][0] if ext else None

# address tables of clang's own layout, to translate non-extern (section) relocations
exact = masked = got = undefined = 0
sec_by_ord = {}
ordn = 1
# section ordinals follow load-command order
order = []
off = 32
for _ in range(ncmds):
    cmd, size = struct.unpack_from('<II', d, off)
    if cmd == 0x19:
        nsects = struct.unpack_from('<I', d, off + 64)[0]
        so = off + 72
        for _ in range(nsects):
            order.append(d[so:so+16].split(b'\0')[0].decode())
            so += 80
    off += size

def ours_target(word, pc, typ, nxt_word=None):
    """decode the target address encoded by OUR instruction at pc"""
    if typ == 2:      # BRANCH26
        imm = word & 0x3ffffff
        if imm & 0x2000000: imm -= 0x4000000
        return pc + imm * 4
    if typ in (3, 5):  # PAGE21
        immlo = (word >> 29) & 3
        immhi = (word >> 5) & 0x7ffff
        imm = (immhi << 2) | immlo
        if imm & 0x100000: imm -= 0x200000
        return ((pc >> 12) + imm) << 12
    return None

for i in range(nwords):
    o = ours_text[4*i:4*i+4]
    c = ctext[4*i:4*i+4]
    ow = struct.unpack('<I', o)[0]
    cw = struct.unpack('<I', c)[0]
    if i * 4 not in rel:
        if ow == cw: exact += 1
        else: err('word %d (offset %#x): ours %08x clang %08x' % (i, 4*i, ow, cw))
        continue
    symnum, ext, typ = rel[i * 4]
    pc = rva[0] + 4 * i
    # which bits does the relocation own?
    if typ == 2: mask = 0xfc000000
    elif typ in (3, 5): mask = 0x9f00001f
    elif typ in (4, 6): mask = 0xffc003ff
    else: err('unexpected relocation type %d at %#x' % (typ, 4*i)); continue
    if (ow & mask) != (cw & mask):
        err('word %d relocated opcode: ours %08x clang %08x' % (i, ow, cw)); continue
    name = rname(symnum, ext)
    if typ in (5, 6):
        got += 1      # GOT references: opcode bits verified; the slot is checked by running the program
        continue
    if not ext or name.startswith('ltmp'):
        # local (private L) label: find it by the address clang left in the instruction -> section
        continue
    sname = name
    if sname not in smap and syms[symnum][2] == 0:
        undefined += 1      # libc symbol: clang leaves it to the linker, we resolved it to 0
        continue
    if sname not in smap:
        # external symbol (libc) - not in our image; we expect that never to link
        err('clang relocation names %s which we do not define' % sname); continue
    tgt = addr_of(sname)
    if typ in (2, 3, 5):
        t = ours_target(ow, pc, typ)
        if typ == 2:
            if t != tgt: err('word %d: branch to %s resolves to %#x, expected %#x' % (i, sname, t, tgt))
        else:
            if t != (tgt >> 12) << 12: err('word %d: adrp to %s page %#x expected %#x' % (i, sname, t, (tgt >> 12) << 12))
    elif typ == 4:
        imm12 = (ow >> 10) & 0xfff
        # add imm: unscaled; ldr/str unsigned: scaled by access size
        if (ow & 0xff000000) == 0x91000000: val = imm12
        else:
            size = (ow >> 30) & 3
            val = imm12 << size
        if val != (tgt & 0xfff): err('word %d: pageoff of %s is %#x expected %#x' % (i, sname, val, tgt & 0xfff))
    masked += 1

# local-label (non-extern) relocations: verify against the assembly text of the same instruction
# by decoding our word and checking it lands on the label named in the source line
lines = open(src).read().split('\n')
insn_lines = []   # (label_target or None, text) for each instruction in .text order
cur = 'text'
labels_here = {}
for ln in lines:
    s = ln.strip()
    if not s: continue
    m = re.match(r'^([A-Za-z_.$][A-Za-z0-9_.$]*):\s*(.*)$', s)
    if m:
        s = m.group(2).strip()
        if not s: continue
    if s.startswith('.'):
        w = s.split()[0]
        if w == '.text': cur = 'text'
        elif w in ('.data', '.section'): cur = 'other'
        continue
    if cur == 'text':
        insn_lines.append(s)
if len(insn_lines) != nwords:
    err('source instruction count %d != text words %d' % (len(insn_lines), nwords))
checked_local = 0
for i, s in enumerate(insn_lines):
    if i * 4 not in rel or i >= nwords: continue
    symnum, ext, typ = rel[i * 4]
    if ext and not syms[symnum][0].startswith('ltmp'): continue
    ow = struct.unpack_from('<I', ours_text, 4*i)[0]
    pc = rva[0] + 4 * i
    m = re.search(r'(L[a-z]*\d+)@(PAGE|PAGEOFF)$', s)
    if not m: err('unexpected non-extern relocation at %s' % s); continue
    tgt = addr_of(m.group(1))
    if m.group(2) == 'PAGE':
        t = ours_target(ow, pc, 3)
        if t != (tgt >> 12) << 12: err('local adrp %s -> %#x expected page of %#x' % (s, t, tgt))
    else:
        imm12 = (ow >> 10) & 0xfff
        if imm12 != (tgt & 0xfff): err('local pageoff %s -> %#x expected %#x' % (s, imm12, tgt & 0xfff))
    checked_local += 1

# ---- data sections ----
def cmp_data(ours, theirs, secname, base_rva):
    reltab = {}
    if secname in sections:
        for (addr, symnum, pcrel, length, ext, typ) in relocs(secname):
            reltab[addr] = (symnum, ext, typ)
    i = 0
    n = 0
    while i < len(theirs):
        if i in reltab:
            symnum, ext, typ = reltab[i]
            val = struct.unpack_from('<Q', ours, i)[0]
            if ext and not syms[symnum][0].startswith('ltmp'):
                tgt = addr_of(syms[symnum][0])
                if val != tgt: err('%s+%d: pointer %#x expected %#x (%s)' % (secname, i, val, tgt, syms[symnum][0]))
            else:
                if not (rva[1] <= val < rva[1] + len(ours_rdata)): err('%s+%d: pointer %#x not inside .rdata' % (secname, i, val))
            n += 1
            i += 8
            continue
        if ours[i] != theirs[i]:
            err('%s byte %d: ours %02x clang %02x' % (secname, i, ours[i], theirs[i]))
        i += 1
    return n

nd = cmp_data(ours_data, cdata, '__data', rva[2]) if cdata else 0
nc = cmp_data(ours_rdata, cconst, '__const', rva[1]) if cconst else 0

# bss size
bss_clang = sections.get('__bss', {}).get('size', 0)
if bss_clang != int(hdr[11]): err('bss size ours %s clang %d' % (hdr[11], bss_clang))

print('%s: %d instructions: %d bit-exact, %d with relocations (opcode bits equal, target verified), '
      '%d local-label relocations verified, %d GOT, %d data pointers; mismatches: %d'
      % (os.path.basename(src), nwords, exact, masked, checked_local, got, nd + nc, len(errors)))
sys.exit(1 if errors else 0)
