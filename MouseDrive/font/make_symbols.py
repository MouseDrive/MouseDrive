"""Rebuild symbols.ttf: the characters in src/ that Ubuntu-Light lacks and Noto Emoji has.

Run it from any folder: python make_symbols.py
Needs Python 3 and cargo, nothing else. The source fonts come from the
epaint_default_fonts crate, in the version that Cargo.lock names.
"""

import json
import re
import struct
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
FAMILY = "MouseDrive Symbols"
NAMES = {
    0: "Copyright 2013 Google Inc. All Rights Reserved.",
    1: FAMILY,
    2: "Regular",
    3: "MouseDrive: " + FAMILY,
    4: FAMILY,
    5: "Version 1.05",
    6: FAMILY.replace(" ", ""),
    10: "Modified version of Noto Emoji: only the symbols that MouseDrive shows.",
    13: "This Font Software is licensed under the SIL Open Font License, Version 1.1.",
    14: "http://scripts.sil.org/OFL",
}
ESCAPE = re.compile(r"\\u\{([0-9a-fA-F_]+)\}")
CHECKSUM_MAGIC = 0xB1B0AFBA


def u16(data, at):
    return struct.unpack_from(">H", data, at)[0]


def u32(data, at):
    return struct.unpack_from(">I", data, at)[0]


def crate_fonts():
    command = ["cargo", "metadata", "--locked", "--format-version", "1"]
    packages = json.loads(subprocess.check_output(command, cwd=ROOT))["packages"]
    found = [p for p in packages if p["name"] == "epaint_default_fonts"]
    assert len(found) == 1, "expected exactly one epaint_default_fonts package"
    return Path(found[0]["manifest_path"]).parent / "fonts"


def shown_characters():
    texts = [p.read_text("utf-8") for p in sorted((ROOT / "src").rglob("*.rs"))]
    escaped = {int(code, 16) for text in texts for code in ESCAPE.findall(text)}
    return {ord(c) for text in texts for c in text if not c.isascii()} | escaped


def tables(font):
    entries = (12 + 16 * i for i in range(u16(font, 4)))
    return {
        font[e : e + 4].decode(): font[u32(font, e + 8) :][: u32(font, e + 12)]
        for e in entries
    }


def character_map(cmap):
    """Character -> glyph from the Windows subtables, in format 4 or 12."""
    glyphs = {}
    for i in range(u16(cmap, 2)):
        at = u32(cmap, 8 + 8 * i)
        if u16(cmap, at) == 12:
            for group in range(u32(cmap, at + 12)):
                first, last, glyph = struct.unpack_from(">III", cmap, at + 16 + 12 * group)
                glyphs.update((c, glyph + c - first) for c in range(first, last + 1))
        elif u16(cmap, at) == 4:
            glyphs.update(segments(cmap, at))
    return glyphs


def segments(cmap, at):
    size = u16(cmap, at + 6)
    ends, starts = at + 14, at + 16 + size
    for s in range(0, size, 2):
        first, last = u16(cmap, starts + s), u16(cmap, ends + s)
        delta, offset_at = u16(cmap, starts + size + s), starts + 2 * size + s
        offset = u16(cmap, offset_at)
        for c in range(first, min(last, 0xFFFE) + 1):
            glyph = u16(cmap, offset_at + offset + 2 * (c - first)) if offset else c
            if glyph and (glyph + delta) & 0xFFFF:
                yield c, (glyph + delta) & 0xFFFF


def outline(source, glyph):
    long_offsets = u16(source["head"], 50)
    read, step, unit = (u32, 4, 1) if long_offsets else (u16, 2, 2)
    begin, end = (read(source["loca"], step * g) * unit for g in (glyph, glyph + 1))
    data = source["glyf"][begin:end]
    assert not data or u16(data, 0) < 0x8000, f"glyph {glyph} is made of other glyphs"
    return data + bytes(-len(data) % 4)


def metrics(source, glyph):
    """Advance width and left side bearing; the last glyphs share one advance."""
    count, hmtx = u16(source["hhea"], 34), source["hmtx"]
    if glyph < count:
        return hmtx[4 * glyph :][:4]
    return hmtx[4 * (count - 1) :][:2] + hmtx[4 * count + 2 * (glyph - count) :][:2]


def name_table():
    texts = {number: text.encode("utf-16-be") for number, text in NAMES.items()}
    records, strings = b"", b""
    for number, text in texts.items():
        records += struct.pack(">6H", 3, 1, 0x409, number, len(text), len(strings))
        strings += text
    return struct.pack(">3H", 0, len(texts), 6 + len(records)) + records + strings


def cmap_table(characters):
    groups = b"".join(struct.pack(">III", c, c, i + 1) for i, c in enumerate(characters))
    subtable = struct.pack(">HHIII", 12, 0, 16 + len(groups), 0, len(characters)) + groups
    return struct.pack(">HHHHI", 0, 1, 3, 10, 12) + subtable


def patched(table, layout, at, value):
    data = bytearray(table)
    struct.pack_into(layout, data, at, value)
    return bytes(data)


def subset(source, characters):
    glyph_of = character_map(source["cmap"])
    glyphs = [0] + [glyph_of[c] for c in characters]
    outlines = [outline(source, g) for g in glyphs]
    offsets = [sum(map(len, outlines[:i])) for i in range(len(outlines) + 1)]
    head = patched(patched(source["head"], ">I", 8, 0), ">H", 50, 1)
    return {
        "OS/2": source["OS/2"],
        "cmap": cmap_table(characters),
        "glyf": b"".join(outlines),
        "head": head,
        "hhea": patched(source["hhea"], ">H", 34, len(glyphs)),
        "hmtx": b"".join(metrics(source, g) for g in glyphs),
        "loca": struct.pack(f">{len(offsets)}I", *offsets),
        "maxp": patched(source["maxp"], ">H", 4, len(glyphs)),
        "name": name_table(),
        "post": struct.pack(">I", 0x00030000) + source["post"][4:32],
    }


def checksum(data):
    padded = data + bytes(-len(data) % 4)
    return sum(struct.unpack(f">{len(padded) // 4}I", padded)) & 0xFFFFFFFF


def packed(font):
    power = len(font).bit_length() - 1
    search = 16 << power
    header = struct.pack(">IHHHH", 0x00010000, len(font), search, power, 16 * len(font) - search)
    start, body = 12 + 16 * len(font), b""
    for tag, data in sorted(font.items()):
        header += tag.encode() + struct.pack(">III", checksum(data), start + len(body), len(data))
        if tag == "head":
            head_at = start + len(body)
        body += data + bytes(-len(data) % 4)
    whole = header + body
    return patched(whole, ">I", head_at + 8, (CHECKSUM_MAGIC - checksum(whole)) & 0xFFFFFFFF)


def main():
    fonts = crate_fonts()
    noto = tables((fonts / "NotoEmoji-Regular.ttf").read_bytes())
    ubuntu = tables((fonts / "Ubuntu-Light.ttf").read_bytes())
    missing = shown_characters() - character_map(ubuntu["cmap"]).keys()
    characters = sorted(missing & character_map(noto["cmap"]).keys())
    font = packed(subset(noto, characters))
    (HERE / "symbols.ttf").write_bytes(font)
    print(f"symbols.ttf: {len(font)} bytes,", " ".join(f"U+{c:04X}" for c in characters))


main()
