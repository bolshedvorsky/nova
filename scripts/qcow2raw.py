#!/usr/bin/env python3
"""qcow2raw.py IN OUT: write the disk inside a qcow2 image (as UTM keeps it) to a sparse raw file.

Reads what UTM produces: no backing file, no encryption; plain, zero and deflate-compressed clusters."""
import struct, sys, zlib

OFFSET = 0x00fffffffffffe00


def convert(src, dst):
    with open(src, 'rb') as f, open(dst, 'wb') as out:
        head = f.read(104)
        if head[:4] != b'QFI\xfb':
            raise ValueError('%s is not a qcow2 image' % src)
        version, backing = struct.unpack_from('>IQ', head, 4)
        bits = struct.unpack_from('>I', head, 20)[0]
        size, crypt, l1_size, l1_at = struct.unpack_from('>QIIQ', head, 24)
        features = struct.unpack_from('>Q', head, 72)[0] if version >= 3 else 0
        if version not in (2, 3) or backing or crypt or features & ~1:      # bit 0 = not closed cleanly
            raise ValueError('unsupported qcow2 image (version %d, features 0x%x)' % (version, features))
        cluster = 1 << bits
        per_table = cluster // 8
        shift = 62 - (bits - 8)                                             # layout of a compressed entry
        f.seek(l1_at)
        l1 = struct.unpack('>%dQ' % l1_size, f.read(8 * l1_size))
        for i, entry in enumerate(l1):
            if not entry & OFFSET:
                continue
            f.seek(entry & OFFSET)
            for j, e in enumerate(struct.unpack('>%dQ' % per_table, f.read(cluster))):
                at = (i * per_table + j) * cluster
                if at >= size:
                    break
                if e & (1 << 62):
                    start = e & ((1 << shift) - 1)
                    sectors = ((e >> shift) & ((1 << (62 - shift)) - 1)) + 1
                    f.seek(start)
                    data = zlib.decompressobj(-12).decompress(f.read(sectors * 512 - start % 512), cluster)
                elif e & 1 or not e & OFFSET:
                    continue                                                # reads as zeros
                else:
                    f.seek(e & OFFSET)
                    data = f.read(cluster)
                if data.count(0) != len(data):
                    out.seek(at)
                    out.write(data[:size - at])
        out.truncate(size)


if __name__ == '__main__':
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    convert(sys.argv[1], sys.argv[2])
