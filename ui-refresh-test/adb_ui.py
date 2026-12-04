"""Local adb UI helper for UI-REFRESH mobile checks (emulator only)."""
from __future__ import annotations

import os
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET
from pathlib import Path

def _find_adb() -> str:
    """按 环境变量 -> PATH -> ANDROID_HOME/ANDROID_SDK_ROOT 的顺序找 adb。

    不写死盘符：这份脚本要跟着仓库走，写死某台机器的 SDK 路径在别处必然跑不了。
    """
    env = os.environ.get("ADB")
    if env and Path(env).is_file():
        return env
    from shutil import which

    hit = which("adb")
    if hit:
        return hit
    for key in ("ANDROID_HOME", "ANDROID_SDK_ROOT"):
        root = os.environ.get(key)
        if root:
            cand = Path(root) / "platform-tools"
            exe = cand / ("adb.exe" if os.name == "nt" else "adb")
            if exe.is_file():
                return str(exe)
    raise SystemExit(
        "找不到 adb：设 ADB=<adb 完整路径>，或把 platform-tools 加进 PATH，"
        "或设 ANDROID_HOME 指向 SDK 根目录。"
    )


ADB = _find_adb()
PKG = "forever.landc.landcnote"
OUT = Path(__file__).resolve().parent / "evidence"
OUT.mkdir(parents=True, exist_ok=True)
SERIAL = os.environ.get("ANDROID_SERIAL", "emulator-5554")


def adb(*args, check=True, timeout=60):
    cmd = [ADB, "-s", SERIAL, *args]
    p = subprocess.run(cmd, capture_output=True, timeout=timeout)
    if check and p.returncode != 0:
        raise RuntimeError(f"adb {' '.join(args)} -> {p.returncode}: {p.stderr.decode('utf-8', 'replace')}")
    return p.stdout


def dump():
    adb("shell", "uiautomator", "dump", "/sdcard/window.xml", timeout=30)
    raw = adb("exec-out", "cat", "/sdcard/window.xml", timeout=30)
    return ET.fromstring(raw.decode("utf-8", "replace"))


def nodes(root=None):
    root = root if root is not None else dump()
    items = []
    for n in root.iter("node"):
        items.append({
            "desc": n.get("content-desc", ""),
            "text": n.get("text", ""),
            "cls": n.get("class", ""),
            "clickable": n.get("clickable") == "true",
            "enabled": n.get("enabled") == "true",
            "checkable": n.get("checkable") == "true",
            "bounds": n.get("bounds", ""),
        })
    return items


def show(filter_text=""):
    for i, n in enumerate(nodes()):
        label = n["desc"] or n["text"]
        if filter_text and filter_text not in label:
            continue
        print(f"{i:3d} desc={n['desc']!r} text={n['text']!r} cls={n['cls'].split('.')[-1]} "
              f"click={n['clickable']} enabled={n['enabled']} bounds={n['bounds']}")


def center(bounds):
    m = re.match(r"\[(\d+),(\d+)\]\[(\d+),(\d+)\]", bounds)
    if not m:
        raise ValueError(bounds)
    x1, y1, x2, y2 = map(int, m.groups())
    return (x1 + x2) // 2, (y1 + y2) // 2


def tap_desc(desc, exact=False, index=0, timeout=12):
    deadline = time.time() + timeout
    while time.time() < deadline:
        hits = [n for n in nodes() if (n["desc"] == desc if exact else desc in n["desc"]) and n["clickable"]]
        if len(hits) > index:
            x, y = center(hits[index]["bounds"])
            adb("shell", "input", "tap", str(x), str(y))
            time.sleep(0.35)
            return True
        time.sleep(0.25)
    return False


def tap_text(text, exact=False, index=0, timeout=12):
    deadline = time.time() + timeout
    while time.time() < deadline:
        hits = [n for n in nodes() if (n["text"] == text if exact else text in n["text"]) and n["clickable"]]
        if len(hits) > index:
            x, y = center(hits[index]["bounds"])
            adb("shell", "input", "tap", str(x), str(y))
            time.sleep(0.35)
            return True
        time.sleep(0.25)
    return False


def tap_xy(x, y, pause=0.35):
    adb("shell", "input", "tap", str(x), str(y))
    time.sleep(pause)


def type_text(text):
    # ASCII only for adb input text; Chinese titles are entered via clipboard paste below.
    adb("shell", "input", "text", text.replace(" ", "%s"))


def paste_chinese(text):
    # Put UTF-8 text on device clipboard via base64, then long-press -> paste is unreliable;
    # use `am broadcast` only if app registers a receiver. Fallback: `input text` with ascii title.
    b64 = subprocess.run(["base64"], input=text.encode("utf-8"), capture_output=True).stdout.strip().decode()
    adb("shell", f"echo {b64} | base64 -d > /sdcard/ui_text.txt")


def shot(name):
    path = OUT / name
    path.write_bytes(adb("exec-out", "screencap", "-p", timeout=30))
    return str(path)


def wait_for_text(text, timeout=12):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if any(text in (n["desc"] or n["text"]) for n in nodes()):
            return True
        time.sleep(0.25)
    return False


def all_text():
    return "\n".join(f"{n['desc']}|{n['text']}" for n in nodes())


if __name__ == "__main__":
    cmd = sys.argv[1] if len(sys.argv) > 1 else "show"
    if cmd == "show":
        show(sys.argv[2] if len(sys.argv) > 2 else "")
    elif cmd == "devices":
        print(adb("devices", "-l", check=False).decode("utf-8", "replace"))
    elif cmd == "shot":
        print(shot(sys.argv[2]))
    else:
        raise SystemExit(f"unknown command: {cmd}")
