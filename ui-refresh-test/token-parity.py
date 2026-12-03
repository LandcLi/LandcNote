"""P0 2.5「两端 token 同名同值」：直接解析两端源文件逐项比对。

桌面 desktop/ui/index.html 的 :root（含 @media 深色）vs 移动 lib/app/theme/app_tokens.dart。
不依赖运行环境，纯静态证据；运行期实测另由 desktop-ui-check.mjs / mobile-ui-check.py 覆盖。
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HTML = ROOT / "desktop/ui/index.html"
DART = ROOT / "lib/app/theme/app_tokens.dart"

# token 名 -> Dart 常量名
DART_MAP = {
    "bg": "lightBg",
    "panel": "lightPanel",
    "line": "lightLine",
    "text": "lightText",
    "muted": "lightMuted",
    "accent": "lightAccent",
    "accent-soft": "lightAccentSoft",
    "danger": "lightDanger",
    "favorite": "lightFavorite",
    "success": "lightSuccess",
    "warn": "lightWarn",
}
DART_DARK = {
    "bg": "darkBg",
    "panel": "darkPanel",
    "line": "darkLine",
    "text": "darkText",
    "muted": "darkMuted",
    "accent": "darkAccent",
    "accent-soft": "darkAccentSoft",
    "danger": "darkDanger",
    "favorite": "darkFavorite",
    "success": "darkSuccess",
    "warn": "darkWarn",
}


def parse_html():
    src = HTML.read_text(encoding="utf-8")
    # 浅色：第一个 :root 块
    light_block = src.split(":root {", 1)[1].split("}", 1)[0]
    dark_start = src.index("@media (prefers-color-scheme: dark)")
    dark_block = src[dark_start:].split(":root {", 1)[1].split("}", 1)[0]

    def grab(block):
        return {
            m.group(1): m.group(2).upper()
            for m in re.finditer(r"--([a-z-]+):\s*(#[0-9A-Fa-f]{6})", block)
        }

    return grab(light_block), grab(dark_block)


def parse_dart():
    src = DART.read_text(encoding="utf-8")
    consts = {m.group(1): "#" + m.group(2).upper()
              for m in re.finditer(r"static const (\w+) = Color\(0x(?:FF)?([0-9A-Fa-f]{6})\)", src)}
    return consts


def main():
    light, dark = parse_html()
    consts = parse_dart()
    results = []
    for name, key in DART_MAP.items():
        got_html = light.get(name)
        got_dart = consts.get(key)
        ok = got_html is not None and got_html == got_dart
        results.append({"id": f"PARITY-LIGHT-{name}", "status": "PASS" if ok else "FAIL",
                        "detail": f"桌面 {got_html} / 移动 {got_dart}"})
    for name, key in DART_DARK.items():
        got_html = dark.get(name)
        got_dart = consts.get(key)
        ok = got_html is not None and got_html == got_dart
        results.append({"id": f"PARITY-DARK-{name}", "status": "PASS" if ok else "FAIL",
                        "detail": f"桌面 {got_html} / 移动 {got_dart}"})

    for r in results:
        print(f"[{r['status']}] {r['id']} :: {r['detail']}")
    bad = [r for r in results if r["status"] == "FAIL"]
    out = ROOT / "ui-refresh-test/evidence/token-parity.json"
    out.write_text(json.dumps(results, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"\n两端 token：{len(results)-len(bad)} PASS / {len(bad)} FAIL（共 {len(results)} 项）")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
