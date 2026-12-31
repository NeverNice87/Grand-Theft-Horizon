#!/usr/bin/env python3
"""Pack the large sprite masters into assets/hud.pak. Run in the source root.

Order follows GLYPHS in src/hud.rs, then ART in src/hud/racing.rs.
Layout: per sprite u16 width, u16 height, u32 offset, u32 length (little
endian), then run-length coded RGBA.
"""
import re, struct
from pathlib import Path
from PIL import Image

def names(source, const):
    text = Path(source).read_text()
    block = re.search(const + r'_NAMES: &\[&str\] = &\[(.*?)\];', text, re.S).group(1)
    return re.findall(r'"([^"]+)"', block)

def rle(pixels):
    out, i, n = bytearray(), 0, len(pixels)
    while i < n:
        run = 1
        while run < 128 and i + run < n and pixels[i + run] == pixels[i]:
            run += 1
        if run > 1:
            out.append(127 + run)
            out += pixels[i]
        else:
            while run < 128 and i + run < n and (i + run + 1 >= n or pixels[i + run] != pixels[i + run + 1]):
                run += 1
            out.append(run - 1)
            out += b''.join(pixels[i:i + run])
        i += run
    return bytes(out)

files = [f'assets/{n}.png' for n in names('src/hud.rs', 'GLYPH')]
files += [f'assets/race/{n}.png' for n in names('src/hud/racing.rs', 'ART')]
index, data = bytearray(), bytearray()
start = 12 * len(files)
for f in files:
    im = Image.open(f).convert('RGBA')
    raw = im.tobytes()
    px = [raw[i:i + 4] if raw[i + 3] else bytes(4) for i in range(0, len(raw), 4)]
    packed = rle(px)
    index += struct.pack('<HHII', *im.size, start + len(data), len(packed))
    data += packed
Path('assets/hud.pak').write_bytes(index + data)
print(len(files), 'sprites,', len(index) + len(data), 'bytes')
