"""Generate the embedded Open Sans ASCII atlas. Run from the project root with Pillow."""
from PIL import ImageFont
with open("assets/phone.font", "wb") as out:
    for size in (22, 28, 38):
        face = ImageFont.truetype("/usr/share/fonts/TTF/OpenSans-Bold.ttf", size)
        for code in range(32, 127):
            mask, (left, top) = face.getmask2(chr(code), mode="L", anchor="ls")
            w, h = mask.size
            data = bytes(mask)
            cell = bytearray(48 * 56)
            for y in range(h):
                pos = (top + 42 + y) * 48 + left + 3
                assert 0 <= pos <= len(cell) - w
                cell[pos:pos+w] = data[y*w:(y+1)*w]
            out.write(bytes([round(face.getlength(chr(code)))]))
            out.write(cell)
