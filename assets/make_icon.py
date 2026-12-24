"""Draws svitlo.ico and svitlo.png: a yellow disc with a darker rim. Needs only the standard library."""
import struct, zlib, pathlib

def png(n):
    rows = bytearray()
    c, r = n / 2, n * 0.44
    for y in range(n):
        rows.append(0)
        for x in range(n):
            hit = rim = 0
            for i in range(16):
                dx, dy = x + (i % 4 + .5) / 4 - c, y + (i // 4 + .5) / 4 - c
                d = (dx * dx + dy * dy) ** .5
                hit += d <= r
                rim += r * 0.86 < d <= r
            k = rim / hit if hit else 0
            mix = lambda a, b: round(a + (b - a) * k)
            rows += bytes((mix(247, 191), mix(181, 134), 0, hit * 255 // 16))
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b""))

sizes = [16, 20, 24, 32, 48, 64, 256]
images = [png(n) for n in sizes]
out, offset = struct.pack("<HHH", 0, 1, len(sizes)), 6 + 16 * len(sizes)
for n, d in zip(sizes, images):
    out += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(d), offset)
    offset += len(d)
pathlib.Path(__file__).with_name("svitlo.png").write_bytes(png(128))
pathlib.Path(__file__).with_name("svitlo.ico").write_bytes(out + b"".join(images))
