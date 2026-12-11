#!/usr/bin/env python3
"""生成 resources/app.ico（红底白对勾），与程序运行时托盘图标同款。

不依赖任何第三方库：手工拼 ICO + BMP（32bpp BGRA + 1bpp AND 掩码）。
用法：python3 tools/gen_icon.py
"""
import math
import os
import struct


def dist(px, py, ax, ay, bx, by):
    vx, vy = bx - ax, by - ay
    wx, wy = px - ax, py - ay
    l2 = vx * vx + vy * vy
    t = 0.0 if l2 <= 0 else max(0.0, min(1.0, (wx * vx + wy * vy) / l2))
    dx, dy = wx - vx * t, wy - vy * t
    return math.hypot(dx, dy)


RED = (0x3C, 0x4C, 0xE7)   # BGR of #E74C3C
WHITE = (0xFF, 0xFF, 0xFF)


def pixels(size):
    n = float(size)
    c = n / 2.0
    r = c - n * 0.02
    thick = max(n * 0.12, 1.6) / 2.0
    pts = [(0.24 * n, 0.52 * n), (0.43 * n, 0.71 * n), (0.77 * n, 0.31 * n)]
    rows = []
    for y in range(size):
        row = []
        for x in range(size):
            fx, fy = x + 0.5, y + 0.5
            dx, dy = fx - c, fy - c
            if dx * dx + dy * dy > r * r:
                row.append((0, 0, 0, 0))
                continue
            d = min(
                dist(fx, fy, pts[0][0], pts[0][1], pts[1][0], pts[1][1]),
                dist(fx, fy, pts[1][0], pts[1][1], pts[2][0], pts[2][1]),
            )
            col = WHITE if d <= thick else RED
            row.append((col[0], col[1], col[2], 255))
        rows.append(row)
    return rows


def dib(size):
    """BITMAPINFOHEADER + XOR(32bpp, 自底向上) + AND(1bpp)"""
    rows = pixels(size)
    hdr = struct.pack(
        "<IiiHHIIiiII",
        40, size, size * 2, 1, 32, 0, size * size * 4, 0, 0, 0, 0,
    )
    xor = bytearray()
    for y in range(size - 1, -1, -1):
        for (b, g, r, a) in rows[y]:
            xor += bytes((b, g, r, a))
    # AND 掩码：32bpp 图标按 alpha 处理，掩码全 0，行按 4 字节对齐
    stride = ((size + 31) // 32) * 4
    and_mask = bytes(stride * size)
    return hdr + bytes(xor) + and_mask


def main():
    sizes = [16, 24, 32, 48, 64, 128, 256]
    images = [dib(s) for s in sizes]
    header = struct.pack("<HHH", 0, 1, len(sizes))
    offset = 6 + 16 * len(sizes)
    entries = b""
    for s, data in zip(sizes, images):
        entries += struct.pack(
            "<BBBBHHII",
            0 if s >= 256 else s,
            0 if s >= 256 else s,
            0, 0, 1, 32, len(data), offset,
        )
        offset += len(data)
    out = os.path.join(os.path.dirname(__file__), "..", "resources", "app.ico")
    with open(out, "wb") as f:
        f.write(header + entries + b"".join(images))
    print("wrote", os.path.abspath(out), os.path.getsize(out), "bytes")


if __name__ == "__main__":
    main()
