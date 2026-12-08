#!/usr/bin/env python3
"""Regenerate the example vault's placeholder art (stdlib only, no deps).

Usage: python3 tools/gen-example-assets.py
Writes into examples/yarrow-hollow/assets/. The generated PNGs are
committed so the demo works out of the box; rerun after tweaking colors.
"""

import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "examples" / "yarrow-hollow" / "assets"

CELL = 70
COLS, ROWS = 16, 12
W, H = COLS * CELL, ROWS * CELL


def write_png(path: Path, w: int, h: int, px) -> None:
    raw = bytearray()
    for y in range(h):
        raw.append(0)  # filter: none
        for x in range(w):
            raw.extend(px(x, y))

    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    ihdr = struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)  # 8-bit RGBA
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )
    print(f"wrote {path} ({w}x{h})")


def hex_rgb(s: str) -> tuple[int, int, int]:
    return (int(s[1:3], 16), int(s[3:5], 16), int(s[5:7], 16))


def gen_map() -> None:
    grass_a = hex_rgb("#6a8f4f")
    grass_b = hex_rgb("#5d8046")
    stone = hex_rgb("#4a4438")
    stone_edge = hex_rgb("#35312a")
    dirt = hex_rgb("#8a7a58")

    def in_room(cx: int, cy: int) -> bool:
        return 2 <= cx <= 6 and 2 <= cy <= 6

    def in_room_border(cx: int, cy: int) -> bool:
        return (
            (cx in (1, 7) and 1 <= cy <= 7)
            or (cy in (1, 7) and 1 <= cx <= 7)
            or (cx == 7 and cy == 5)  # doorway gap handled by caller
        )

    def on_path(cx: int, cy: int) -> bool:
        return (cx in (7, 8) and 2 <= cy <= 10) or (2 <= cx <= 8 and cy == 10)

    def px(x: int, y: int) -> tuple[int, int, int, int]:
        cx, cy = x // CELL, y // CELL
        # subtle in-cell texture so pan/zoom reads as movement
        n = ((x * 7 + y * 13) % 23) - 11
        if in_room_border(cx, cy) and not (cx == 7 and 4 <= cy <= 6):
            return (*shift(stone_edge, n // 3), 255)
        if in_room(cx, cy):
            return (*shift(stone, n // 3), 255)
        if on_path(cx, cy):
            return (*shift(dirt, n // 2), 255)
        base = grass_a if (cx + cy) % 2 == 0 else grass_b
        return (*shift(base, n // 2), 255)

    def shift(c: tuple[int, int, int], d: int) -> tuple[int, int, int]:
        return tuple(max(0, min(255, v + d)) for v in c)  # type: ignore[return-value]

    write_png(ROOT / "maps" / "yarrow-hollow-map.png", W, H, px)


def gen_token(name: str, fill: str, ring: str) -> None:
    fill_rgb = hex_rgb(fill)
    ring_rgb = hex_rgb(ring)
    size = 128
    center = (size - 1) / 2

    def px(x: int, y: int) -> tuple[int, int, int, int]:
        d = ((x - center) ** 2 + (y - center) ** 2) ** 0.5
        if d > 62:
            return (0, 0, 0, 0)
        if d > 54:
            return (*ring_rgb, 255)
        if d > 50:
            return (*fill_rgb, 255)
        # flat disc with a slight top highlight
        shade = 1.0 - 0.25 * (y / size)
        return (int(fill_rgb[0] * shade), int(fill_rgb[1] * shade), int(fill_rgb[2] * shade), 255)

    write_png(ROOT / "tokens" / f"{name}.png", size, size, px)


if __name__ == "__main__":
    gen_map()
    gen_token("grimm", "#c9a227", "#2b2416")
    gen_token("goblin", "#5a8f3c", "#233318")
