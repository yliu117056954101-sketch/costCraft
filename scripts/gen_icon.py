#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""costCraft 应用图标生成器（纯 Python，无第三方库）。

设计（1024 画布、矢量 SDF 渲染、每尺寸超采样抗锯齿）：
  深蓝渐变圆角方底 + 白色日历页（琥珀色页眉、两枚装订环、6 点日期格）
  + 右下角琥珀圆形勾选徽章（到期核对/记账感）。

输出：
  assets/icon.ico        多尺寸图标（16/24/32/48/64/128/256，32 位 BMP 条目）
  assets/icon_64.rgba    64×64 RGBA 原始像素（eframe 窗口图标 include_bytes 用）
  assets/icon_256.png    256×256 PNG 预览图

复现：python scripts/gen_icon.py
"""
import math
import os
import struct
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "assets")
SIZES = [16, 24, 32, 48, 64, 128, 256]
CANVAS = 1024.0


# ---------- 颜色 ----------
def hexc(h):
    h = h.lstrip("#")
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16))


BG_TOP = hexc("#3B63E8")
BG_BOTTOM = hexc("#16246B")
PAGE = hexc("#FCFCFA")
PAGE_EDGE = hexc("#DDE3F2")
LINE = hexc("#9AA8C8")
RIBBON = hexc("#F5A623")
RIBBON_DARK = hexc("#D9870F")
SHADOW = (8, 14, 46)


def clamp(v, a=0.0, b=1.0):
    return a if v < a else (b if v > b else v)


def mix(a, b, t):
    t = clamp(t)
    return tuple(a[i] + (b[i] - a[i]) * t for i in range(3))


# ---------- SDF 基元（坐标：原点左上，y 向下；负值=内部） ----------
def sd_round_box(px, py, cx, cy, hw, hh, r):
    qx = abs(px - cx) - (hw - r)
    qy = abs(py - cy) - (hh - r)
    ax = max(qx, 0.0)
    ay = max(qy, 0.0)
    return math.hypot(ax, ay) + min(max(qx, qy), 0.0) - r


def sd_convex_poly(px, py, pts, r=0.0):
    """凸多边形 SDF（顶点按顺序）；r>0 时圆角化。"""
    d = -1e9
    n = len(pts)
    for i in range(n):
        x1, y1 = pts[i]
        x2, y2 = pts[(i + 1) % n]
        ex, ey = x2 - x1, y2 - y1
        # 屏幕坐标下按顺序给顶点：外法线取 (-ey, ex) 的反方向，用符号测试保证外为正
        nx, ny = -ey, ex
        ln = math.hypot(nx, ny) or 1.0
        nx /= ln
        ny /= ln
        # 选择指向远离多边形内部的方向
        mx, my = (x1 + x2) / 2 + nx, (y1 + y2) / 2 + ny
        # 内部点用质心判断
        cx = sum(p[0] for p in pts) / n
        cy = sum(p[1] for p in pts) / n
        if (mx - cx) * nx + (my - cy) * ny < 0:
            nx, ny = -nx, -ny
        d = max(d, (px - x1) * nx + (py - y1) * ny)
    return d - r


def sd_segment(px, py, ax, ay, bx, by):
    bax, bay = bx - ax, by - ay
    pax, pay = px - ax, py - ay
    den = bax * bax + bay * bay or 1.0
    h = clamp((pax * bax + pay * bay) / den)
    return math.hypot(pax - bax * h, pay - bay * h)


def sd_triangle(px, py, a, b, c):
    # 任意三角形：点是否在内部 + 到边距离
    def cross(ox, oy, ax, ay, bx, by):
        return (ax - ox) * (by - oy) - (ay - oy) * (bx - ox)

    d1 = cross(px, py, a[0], a[1], b[0], b[1])
    d2 = cross(px, py, b[0], b[1], c[0], c[1])
    d3 = cross(px, py, c[0], c[1], a[0], a[1])
    inside = (d1 >= 0 and d2 >= 0 and d3 >= 0) or (d1 <= 0 and d2 <= 0 and d3 <= 0)
    dist = min(
        sd_segment(px, py, *a, *b),
        sd_segment(px, py, *b, *c),
        sd_segment(px, py, *c, *a),
    )
    return -dist if inside else dist



# ---------- 图形定义（costCraft：日历 + 勾选徽章） ----------
def render_pixel(px, py):
    """返回 (r,g,b,a) 0..255。"""
    d_bg = sd_round_box(px, py, 512, 512, 452, 452, 210)
    if d_bg > 2.0:
        return (0, 0, 0, 0)
    # 底色：纵向深蓝渐变 + 左上柔光
    t = clamp((py - 60.0) / (1024.0 - 120.0))
    col = mix(BG_TOP, BG_BOTTOM, t)
    glow = math.exp(-(((px - 320.0) ** 2 + (py - 260.0) ** 2) / (2 * 320.0 * 320.0)))
    col = mix(col, (255, 255, 255), 0.13 * glow)
    dark = clamp((py - 720.0) / 300.0)
    col = mix(col, (4, 10, 40), 0.22 * dark)

    # 日历投影
    d_sh = sd_round_box(px, py, 486, 560, 300, 300, 54) - 8.0
    if d_sh < 70.0:
        sh = clamp(1.0 - d_sh / 70.0) ** 2
        col = mix(col, SHADOW, 0.40 * sh)

    # 日历页主体：白色圆角矩形
    d_page = sd_round_box(px, py, 486, 520, 290, 300, 52)
    # 页眉色带（琥珀）：仅覆盖页面上方并保留顶部圆角
    d_head = sd_round_box(px, py, 486, 300, 290, 88, 52)
    if d_page < 1.5:
        col = mix(col, PAGE, clamp(0.5 - d_page / 1.5))
    if d_head < 1.5 and d_page < 0:
        col = mix(col, RIBBON, clamp(0.5 - d_head / 1.5))

    # 装订环（两枚）：深蓝小圆环在页眉上方
    for cx in (392.0, 580.0):
        d_ring = sd_round_box(px, py, cx, 262, 26, 84, 26)
        if d_ring < 1.5:
            col = mix(col, (250, 250, 252), clamp(0.5 - d_ring / 1.5))
            d_hole = math.hypot(px - cx, py - 262) - 15.0
            if d_hole < 1.5:
                col = mix(col, BG_BOTTOM, clamp(0.5 - d_hole / 1.5))

    # 日期格：2 行 × 3 列，浅蓝灰圆角块
    d_dots = 1e9
    for cy in (470.0, 610.0):
        for cx in (348.0, 486.0, 624.0):
            d_dots = min(d_dots, sd_round_box(px, py, cx, cy, 44, 44, 16))
    if d_dots < 1.5 and d_page < -20.0:
        col = mix(col, LINE, clamp(0.5 - d_dots / 1.5))

    # 右下角琥珀圆形徽章（带轻微白边，压住日历右下角）
    bx, by, br = 690.0, 742.0, 122.0
    d_badge = math.hypot(px - bx, py - by) - br
    if d_badge < 2.0:
        col = mix(col, BG_BOTTOM, 0.35 * clamp(1.0 - abs(d_badge - 12.0) / 14.0))
        col = mix(col, RIBBON, clamp(0.5 - (d_badge - 10.0) / 1.5))
    # 白勾：两段粗线
    d_c1 = sd_segment(px, py, bx - 52.0, by + 4.0, bx - 14.0, by + 42.0) - 15.0
    d_c2 = sd_segment(px, py, bx - 14.0, by + 42.0, bx + 56.0, by - 38.0) - 15.0
    d_check = min(d_c1, d_c2)
    if d_check < 1.5:
        col = mix(col, (255, 255, 255), clamp(0.5 - d_check / 1.5))

    alpha = clamp(0.5 - d_bg)
    return (int(round(col[0])), int(round(col[1])), int(round(col[2])), int(round(alpha * 255)))


def render(size):
    ss = 4 if size <= 64 else 2  # 超采样倍数
    out = bytearray(size * size * 4)
    step = CANVAS / size
    inv = 1.0 / (ss * ss)
    for y in range(size):
        for x in range(size):
            r = g = b = a = 0.0
            for sy in range(ss):
                py = (y + (sy + 0.5) / ss) * step
                for sx in range(ss):
                    px = (x + (sx + 0.5) / ss) * step
                    cr, cg, cb, ca = render_pixel(px, py)
                    if ca:
                        w = ca / 255.0
                        r += cr * w
                        g += cg * w
                        b += cb * w
                        a += w
            idx = (y * size + x) * 4
            if a > 0:
                out[idx] = int(round(r / a))
                out[idx + 1] = int(round(g / a))
                out[idx + 2] = int(round(b / a))
                out[idx + 3] = int(round(a * inv * 255))
            else:
                out[idx:idx + 4] = b"\x00\x00\x00\x00"
    return bytes(out)


def write_png(path, size, rgba):
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    raw = bytearray()
    for y in range(size):
        raw.append(0)
        raw += rgba[y * size * 4:(y + 1) * size * 4]
    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(png)


def ico_entry_bmp(size, rgba):
    """ICO 内嵌 32 位 BMP：BITMAPINFOHEADER + 自底向上 BGRA + AND 掩码。"""
    hdr = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, size * size * 4, 0, 0, 0, 0)
    rows = bytearray()
    for y in range(size - 1, -1, -1):
        for x in range(size):
            r = rgba[(y * size + x) * 4]
            g = rgba[(y * size + x) * 4 + 1]
            b = rgba[(y * size + x) * 4 + 2]
            a = rgba[(y * size + x) * 4 + 3]
            rows += bytes((b, g, r, a))
    mask_row = ((size + 31) // 32) * 4
    mask = b"\x00" * (mask_row * size)
    return hdr + bytes(rows) + mask


def write_ico(path, images):
    """images: [(size, rgba)]"""
    n = len(images)
    dir_size = 6 + 16 * n
    entries = []
    blobs = []
    off = dir_size
    for size, rgba in images:
        data = ico_entry_bmp(size, rgba)
        entries.append(struct.pack("<BBBBHHII", size if size < 256 else 0, size if size < 256 else 0, 0, 0, 1, 32, len(data), off))
        blobs.append(data)
        off += len(data)
    with open(path, "wb") as f:
        f.write(struct.pack("<HHH", 0, 1, n))
        for e in entries:
            f.write(e)
        for b in blobs:
            f.write(b)


def main():
    os.makedirs(OUT, exist_ok=True)
    images = []
    for s in SIZES:
        rgba = render(s)
        images.append((s, rgba))
        print(f"rendered {s}x{s}")
        if s == 64:
            with open(os.path.join(OUT, "icon_64.rgba"), "wb") as f:
                f.write(rgba)
        if s == 256:
            write_png(os.path.join(OUT, "icon_256.png"), 256, rgba)
    write_ico(os.path.join(OUT, "icon.ico"), images)
    print("wrote", os.path.join(OUT, "icon.ico"), os.path.getsize(os.path.join(OUT, "icon.ico")), "bytes")
    print("wrote", os.path.join(OUT, "icon_256.png"))
    print("wrote", os.path.join(OUT, "icon_64.rgba"), 64 * 64 * 4, "bytes")


if __name__ == "__main__":
    main()
