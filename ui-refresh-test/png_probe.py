"""截屏 + 取色：用 `adb exec-out screencap` 的 raw RGBA 直读像素，同时编码成 PNG 留证。

避开 PIL 依赖；raw 直读比解 PNG 快一个数量级，且像素值就是设备真实输出。
"""
from __future__ import annotations

import struct
import zlib
from collections import Counter
from pathlib import Path

from adb_ui import adb

FORMAT_RGBA_8888 = 1


def _png_chunk(tag: bytes, payload: bytes) -> bytes:
    return (
        struct.pack(">I", len(payload))
        + tag
        + payload
        + struct.pack(">I", zlib.crc32(tag + payload) & 0xFFFFFFFF)
    )


def _write_png(path: Path, width: int, height: int, rgba: bytes) -> None:
    stride = width * 4
    raw = bytearray()
    for y in range(height):
        raw.append(0)  # filter: none
        raw += rgba[y * stride:(y + 1) * stride]
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    data = (
        b"\x89PNG\r\n\x1a\n"
        + _png_chunk(b"IHDR", ihdr)
        + _png_chunk(b"IDAT", zlib.compress(bytes(raw), 6))
        + _png_chunk(b"IEND", b"")
    )
    path.write_bytes(data)


class Screen:
    def __init__(self, width: int, height: int, rgba: bytes):
        self.w = width
        self.h = height
        self.px = rgba

    def pixel(self, x: int, y: int) -> str:
        x = max(0, min(self.w - 1, int(x)))
        y = max(0, min(self.h - 1, int(y)))
        i = (y * self.w + x) * 4
        return "#%02X%02X%02X" % (self.px[i], self.px[i + 1], self.px[i + 2])

    def rgb(self, x: int, y: int):
        i = (max(0, min(self.w - 1, int(y))) * self.w + max(0, min(self.w - 1, int(x)))) * 4
        return (self.px[i], self.px[i + 1], self.px[i + 2])

    def region_mode(self, x1: int, y1: int, x2: int, y2: int, step: int = 2):
        """区域内出现次数最多的颜色（用于大面积色块，如背景/面板/信息条）。"""
        cnt = Counter()
        for y in range(max(0, y1), min(self.h, y2), step):
            base = y * self.w
            for x in range(max(0, x1), min(self.w, x2), step):
                i = (base + x) * 4
                cnt[(self.px[i], self.px[i + 1], self.px[i + 2])] += 1
        if not cnt:
            return None, 0.0
        color, n = cnt.most_common(1)[0]
        total = sum(cnt.values())
        return "#%02X%02X%02X" % color, n / total

    def region_distinct(self, x1: int, y1: int, x2: int, y2: int, step: int = 1):
        """区域内与背景差异最大的颜色（用于小图标/文字，返回色相最近的主色簇）。"""
        cnt = Counter()
        for y in range(max(0, y1), min(self.h, y2), step):
            base = y * self.w
            for x in range(max(0, x1), min(self.w, x2), step):
                i = (base + x) * 4
                cnt[(self.px[i], self.px[i + 1], self.px[i + 2])] += 1
        if not cnt:
            return None
        bg, _ = cnt.most_common(1)[0]
        def dist(c):
            return sum((c[k] - bg[k]) ** 2 for k in range(3))
        # 取「够显著」的像素里出现最多的（过滤抗锯齿过渡色）
        cand = [(c, n) for c, n in cnt.items() if dist(c) > 900]
        if not cand:
            return None
        cand.sort(key=lambda kv: (-kv[1], -dist(kv[0])))
        return "#%02X%02X%02X" % cand[0][0]


def snap() -> Screen:
    """截一次屏，仅返回像素（不落盘）。取证与取色必须基于同一帧。"""
    raw = adb("exec-out", "screencap", timeout=60)
    if len(raw) < 16:
        raise RuntimeError(f"screencap 返回过短：{len(raw)}")
    width, height, fmt = struct.unpack("<III", raw[:12])
    expected = width * height * 4
    # screencap 头部有 12 字节与 16 字节两种（后者多一个 datalen），按总长判定
    if len(raw) >= 16 + expected and struct.unpack("<I", raw[12:16])[0] == expected:
        body = raw[16:]
    else:
        body = raw[12:]
    if len(body) < expected:
        raise RuntimeError(f"screencap 尺寸不符：{width}x{height} 需要 {expected}，实得 {len(body)}")
    return Screen(width, height, body[:expected])


def save(screen: Screen, path: Path) -> None:
    _write_png(path, screen.w, screen.h, screen.px)


def capture(out_dir: Path, name: str) -> Screen:
    s = snap()
    save(s, out_dir / name)
    return s


def near(got: str | None, want: str, tol: int = 2) -> bool:
    if not got:
        return False
    g = [int(got[i:i + 2], 16) for i in (1, 3, 5)]
    w = [int(want[i:i + 2], 16) for i in (1, 3, 5)]
    return all(abs(a - b) <= tol for a, b in zip(g, w))
