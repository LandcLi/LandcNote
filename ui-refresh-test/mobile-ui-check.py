"""UI-REFRESH 移动端实测 v2（对齐 UI-REFRESH-TEST-PLAN.md v2 的元素级色值）。

只允许模拟器 serial；用 `adb exec-out screencap` raw 直读像素取色，同帧存 PNG 留证。
数据用 CLI 生成的同构 seed 注入（debug 包可 run-as），不靠慢慢点 UI 造数据。
"""
from __future__ import annotations

import json
import subprocess
import sys
import time
from pathlib import Path

from adb_ui import ADB, OUT, PKG, SERIAL, adb, all_text, center, dump, nodes, wait_for_text
from png_probe import capture, near, save, snap

HERE = Path(__file__).resolve().parent
APK = str(HERE.parent / "build/app/outputs/flutter-apk/app-debug.apk")
SEED = HERE / "seed.json"
RESULTS = []

# 文档 §3.1 全量 token
LIGHT = {"bg": "#FAFAF7", "panel": "#FFFFFF", "line": "#E4E4DE", "text": "#24262A", "muted": "#73756F",
         "accent": "#3F4548", "accent-soft": "#E8E8E3", "danger": "#B04A4A", "favorite": "#B8933A",
         "success": "#4A7C66", "warn": "#B07D3A"}
DARK = {"bg": "#17191B", "panel": "#202326", "line": "#34383C", "text": "#E8E8E3", "muted": "#94968F",
        "accent": "#AEB6B8", "accent-soft": "#2A2F31", "danger": "#D97A7A", "favorite": "#D4B25A",
        "success": "#7FB39A", "warn": "#D4A25A"}


def record(cid, status, detail, evidence=""):
    RESULTS.append({"id": cid, "status": status, "detail": detail, "evidence": evidence})
    print(f"[{status}] {cid} :: {detail}", flush=True)


def shot(name, tries=4):
    """截屏并落盘；启动动画/合成瞬间会出全黑帧，用多帧采样排除。"""
    s = None
    for _ in range(tries):
        s = snap()
        pts = [(s.w // 2, s.h // 2), (s.w // 2, 110), (s.w // 2, s.h - 120), (100, s.h // 2)]
        vals = [s.pixel(x, y) for x, y in pts]
        if len(set(vals)) > 1 or vals[0] not in ("#000000", "#FFFFFF"):
            save(s, OUT / name)
            return s
        time.sleep(0.7)
    save(s, OUT / name)
    return s


def tap(x, y, pause=0.6):
    adb("shell", "input", "tap", str(int(x)), str(int(y)))
    time.sleep(pause)


def tap_desc(desc, index=0, timeout=8):
    deadline = time.time() + timeout
    while time.time() < deadline:
        hits = [n for n in nodes() if desc in n["desc"] and n["clickable"]]
        if len(hits) > index:
            x, y = center(hits[index]["bounds"])
            tap(x, y)
            return True
        time.sleep(0.3)
    return False


def bounds_of(desc, index=0):
    hits = [n for n in nodes() if desc in n["desc"] and n["bounds"]]
    if len(hits) > index:
        return hits[index]["bounds"]
    return None


def parse_bounds(b):
    x1, y1, x2, y2 = b.replace("[", "").replace("]", ",").split(",")[:4]
    return int(x1), int(y1), int(x2), int(y2)


def tap_row_menu(desc):
    """点该行最右的「显示菜单」按钮；按 desc 精确匹配，避免按坐标猜偏。"""
    b = bounds_of(desc)
    if not b:
        return False
    x1, y1, x2, y2 = parse_bounds(b)
    yc = (y1 + y2) // 2
    for n in nodes():
        if "显示菜单" in n["desc"] and n["clickable"]:
            nb = parse_bounds(n["bounds"])
            if abs((nb[1] + nb[3]) // 2 - yc) < 40:
                tap((nb[0] + nb[2]) // 2, yc)
                return True
    tap(x2 - 90, yc)  # 兜底：菜单按钮落在 [891,1017]
    return True


def tap_expand(desc, tries=4):
    """点行首的展开箭头（有子节点时才存在）：取该行内最靠左、非 CheckBox 的可点节点。"""
    for _ in range(tries):
        b = bounds_of(desc)
        if b:
            x1, y1, x2, y2 = parse_bounds(b)
            yc = (y1 + y2) // 2
            cands = []
            for n in nodes():
                if not n["clickable"] or n["cls"].endswith("CheckBox"):
                    continue
                nb = parse_bounds(n["bounds"])
                if nb[2] - nb[0] > 500:  # 整行本身也是可点节点，排除
                    continue
                if abs((nb[1] + nb[3]) // 2 - yc) < 45 and nb[0] < 280:
                    cands.append((nb[0], nb))
            if cands:
                nb = sorted(cands)[0][1]
                tap((nb[0] + nb[2]) // 2, yc, 1.0)
                return True
        time.sleep(0.8)
    return False


def ensure_device():
    out = adb("devices", check=False).decode("utf-8", "replace")
    if SERIAL not in out or "device" not in out:
        print("模拟器未就绪：\n" + out)
        return False
    return True


def install_if_needed():
    path = adb("shell", "pm", "path", PKG, check=False).decode("utf-8", "replace")
    if "package:" in path:
        r = adb("install", "-r", "-t", APK, timeout=300).decode("utf-8", "replace")
    else:
        r = adb("install", "-t", APK, timeout=300).decode("utf-8", "replace")
    record("M-INSTALL", "PASS" if "Success" in r else "FAIL", r.strip()[-160:])
    return "Success" in r


def seed_data():
    adb("shell", "am", "force-stop", PKG)
    subprocess.run([ADB, "-s", SERIAL, "push", str(SEED), "/data/local/tmp/seed.json"], capture_output=True)
    adb("shell", "run-as", PKG, "cp", "/data/local/tmp/seed.json", "files/landc_note.json")
    size = adb("shell", "run-as", PKG, "ls", "-l", "files/landc_note.json").decode("utf-8", "replace")
    record("M-SEED", "PASS" if str(SEED.stat().st_size) in size else "FAIL", size.strip())


def launch():
    adb("shell", "am", "start", "-n", f"{PKG}/.MainActivity")
    time.sleep(5)
    ok = wait_for_text("笔记", 20)
    record("M-BOOT", "PASS" if ok else "FAIL", "启动并看到底部导航" if ok else "20s 内未看到导航")
    return ok


def go_tab(name):
    ensure_home()
    for n in nodes():
        if n["desc"].startswith(name) and "标签" in n["desc"]:
            x, y = center(n["bounds"])
            tap(x, y, 1.7)
            return True
    return False


def ensure_home(tries=6):
    """回到带底部导航的主界面；详情页退出时若弹「未能保存」则选放弃退出。"""
    for _ in range(tries):
        txt = all_text()
        if "标签，共 3 个" in txt:
            return True
        if "放弃退出" in txt:
            tap_desc("放弃退出")
            time.sleep(1.2)
            continue
        adb("shell", "input", "keyevent", "KEYCODE_BACK")
        time.sleep(1.1)
    return False


def step_notes_light():
    go_tab("笔记")
    s = shot("mobile-01-notes-light.png")
    record("M-LIGHT-PAGE-BG", "PASS" if near(s.region_mode(200, 1500, 900, 2000)[0], LIGHT["bg"], 2) else "FAIL",
           f"页面底 {s.region_mode(200,1500,900,2000)[0]}")
    record("M-LIGHT-APPBAR-PANEL", "PASS" if near(s.pixel(540, 110), LIGHT["panel"], 2) else "FAIL",
           f"顶栏 {s.pixel(540,110)}")
    record("M-LIGHT-NAVBAR-PANEL", "PASS" if near(s.pixel(540, 2300), LIGHT["panel"], 2) else "FAIL",
           f"底栏 {s.pixel(540,2300)}")
    recent = s.region_distinct(20, 310, 300, 380)
    record("M-RECENT-TITLE", "PASS" if near(recent, LIGHT["accent"], 4) else "FAIL", f"「最近文档」标题 {recent}")
    sub = s.region_distinct(130, 650, 600, 720)
    record("M-DOC-SUBTITLE", "PASS" if near(sub, LIGHT["muted"], 4) else "FAIL", f"文档副标题 {sub}")
    record("M-NOTEBOOK-ICON-USERDATA", "INFO",
           f"笔记本图标 {s.region_mode(45,790,95,850)[0]}（来自用户数据 core notebook.color，不作 token 判定）")


def step_todos_light():
    go_tab("待办")
    s = shot("mobile-02-todos-light.png")
    rows = {"UI-高": (427, 574), "UI-逾期": (574, 763), "UI-根任务": (763, 910),
            "UI-中": (910, 1057), "UI-低": (1057, 1204), "UI-无": (1204, 1351)}
    # 行位置随数据量浮动，从 dump 反查更稳
    for title in list(rows):
        b = bounds_of(title)
        if b:
            x1, y1, x2, y2 = parse_bounds(b)
            rows[title] = (y1, y2)

    def flag(title):
        y1, y2 = rows[title]
        return s.region_distinct(835, y1 + 12, 905, y2 - 12)

    got = {t: flag(t) for t in rows}
    record("M-PRIO-HIGH", "PASS" if near(got["UI-高"], LIGHT["danger"], 3) else "FAIL",
           f"高旗标 {got['UI-高']}（期望朱砂 {LIGHT['danger']}）")
    record("M-PRIO-MEDIUM", "PASS" if near(got["UI-中"], LIGHT["favorite"], 3) else "FAIL",
           f"中旗标 {got['UI-中']}（期望暗金 {LIGHT['favorite']}）")
    record("M-PRIO-LOW", "PASS" if near(got["UI-低"], LIGHT["accent"], 3) else "FAIL",
           f"低旗标 {got['UI-低']}（期望墨色 {LIGHT['accent']}）")
    record("M-PRIO-NONE", "PASS" if got["UI-无"] is None else "FAIL", f"无优先级不显示旗标：{got['UI-无']}")
    over = s.region_distinct(300, rows["UI-逾期"][0] + 100, 700, rows["UI-逾期"][0] + 160)
    record("M-OVERDUE", "PASS" if near(over, LIGHT["danger"], 6) else "FAIL", f"逾期文字 {over}")
    return s


def step_tree_and_detail():
    go_tab("待办")
    # 展开根任务 → 子任务 → 子任务二
    for desc in ("UI-根任务", "UI-子任务一"):
        if not tap_expand(desc):
            record("M-TREE-EXPAND", "FAIL", f"找不到 {desc} 的展开箭头")
            return
        time.sleep(0.5)
    s = shot("mobile-03-tree-light.png")
    record("M-TREE-EXPAND", "PASS" if ("UI-子任务二" in all_text()) else "FAIL", "三层任务全部展开可见")
    # 引导线：子任务二左缘竖线，取最接近 line 色的像素（缩进随层级加深，横扫黑到 320）
    y1, y2 = parse_bounds(bounds_of("UI-子任务二") or "[0,0][0,0]")[1::2]
    best = None
    for y in range(y1 + 20, y2 - 20, 4):
        for x in range(0, 320):
            px = s.pixel(x, y)
            if near(px, LIGHT["line"], 20):
                best = (x, y, px)
                break
        if best:
            break
    record("M-TREE-GUIDE", "PASS" if best else "FAIL",
           f"子层引导线 {best[2] if best else '未找到'}（期望 {LIGHT['line']}）")
    # 进入子任务二详情 → 父任务信息条
    tap(540, (y1 + y2) // 2, 1.5)
    s2 = shot("mobile-04-task-detail-light.png")
    b = bounds_of("子任务:")
    if b:
        x1, yy1, x2, yy2 = parse_bounds(b)
        mode = s2.region_mode(x1 + 20, yy1 + 8, x2 - 20, yy2 - 8)
        record("M-PARENT-BAR", "PASS" if near(mode[0], LIGHT["accent-soft"], 3) else "FAIL",
               f"父任务信息条底 {mode[0]}（期望 primaryContainer {LIGHT['accent-soft']}）")
    else:
        record("M-PARENT-BAR", "FAIL", "详情页没有「子任务:」信息条")
    ensure_home()


def step_error_snackbar():
    """在最后一层子任务上新建子任务 → core 拒绝 → SnackBar 原文 + 朱砂底。"""
    go_tab("待办")
    # 若刚才没折叠，树可能仍是展开的：只在缺目标行时才展开，避免「点一下反而收起」
    for desc in ("UI-根任务", "UI-子任务一"):
        if bounds_of("UI-子任务二"):
            break
        tap_expand(desc)
        time.sleep(0.6)
    if not bounds_of("UI-子任务二"):
        record("M-ERROR-RAW", "FAIL", "展开后找不到「UI-子任务二」")
        return
    ok = tap_row_menu("UI-子任务二")
    if not ok:
        record("M-ERROR-RAW", "FAIL", "找不到子任务二的菜单按钮")
        return
    time.sleep(0.8)
    if not tap_desc("添加子任务"):
        record("M-ERROR-RAW", "FAIL", "菜单里没有「添加子任务」")
        return
    time.sleep(1.2)
    # 点标题框并输入 ASCII 标题
    tap(540, 535, 0.5)
    adb("shell", "input", "text", "UI_T4")
    time.sleep(0.8)
    tap(1017, 210, 0)  # 右上保存
    time.sleep(0.9)
    s = snap()
    save(s, OUT / "mobile-05-error-snackbar.png")
    # 扫描朱砂色块
    xs, ys = [], []
    for y in range(0, s.h, 3):
        base = y * s.w
        for x in range(0, s.w, 3):
            i = (base + x) * 4
            if abs(s.px[i] - 176) <= 6 and abs(s.px[i + 1] - 74) <= 6 and abs(s.px[i + 2] - 74) <= 6:
                xs.append(x)
                ys.append(y)
    area = len(xs)
    record("M-ERROR-SNACKBAR-BG", "PASS" if area > 2000 and near(LIGHT["danger"], "#B04A4A", 2) else "FAIL",
           f"SnackBar 朱砂色像素 {area} 个，bbox={(min(xs),min(ys),max(xs),max(ys)) if xs else None}")
    if xs:
        y0, y1 = min(ys), max(ys)
        txt = s.region_distinct(min(xs) + 20, y0 + 5, max(xs) - 20, y1 - 5)
        record("M-ERROR-SNACKBAR-TEXT", "PASS" if near(txt, "#FFFFFF", 6) else "FAIL", f"SnackBar 文字色 {txt}")
    # 退出被拒的新建页
    adb("shell", "input", "keyevent", "KEYCODE_BACK")
    time.sleep(1.2)
    if tap_desc("放弃退出"):
        time.sleep(1.2)


def step_settings_light():
    go_tab("设置")
    s = shot("mobile-06-settings-light.png")
    b = bounds_of("数据管理")
    if b:
        x1, y1, x2, y2 = parse_bounds(b)
        sec = s.region_distinct(x1 + 10, y1 + 6, x2 - 200, y2 - 6)
    else:
        sec = s.region_distinct(30, 1290, 400, 1380)
    record("M-SETTINGS-SECTION", "PASS" if near(sec, LIGHT["accent"], 4) else "FAIL", f"分区标题 {sec}")
    b = bounds_of("清除所有数据")
    if b:
        x1, y1, x2, y2 = parse_bounds(b)
        icon = s.region_distinct(x1 + 20, y1 + 10, x1 + 105, y2 - 10)
    else:
        icon = s.region_distinct(40, 1420, 125, 1560)
    record("M-SETTINGS-DANGER", "PASS" if near(icon, LIGHT["danger"], 4) else "FAIL", f"清除数据图标 {icon}")


def step_delete_dialog():
    go_tab("笔记")
    if not tap_desc("默认笔记本"):
        record("M-DELETE-BTN-DANGER", "FAIL", "笔记首页找不到「默认笔记本」")
        return
    time.sleep(1.8)
    if not tap_row_menu("UI笔记B"):
        record("M-DELETE-BTN-DANGER", "FAIL", "笔记本内找不到「UI笔记B」")
        return
    if not tap_desc("删除"):
        record("M-DELETE-BTN-DANGER", "FAIL", "打不开删除菜单")
        return
    time.sleep(1.4)
    s = shot("mobile-07-delete-dialog-light.png")
    b = bounds_of("删除")
    hits = [n for n in nodes() if n["desc"] == "删除" and n["cls"].endswith("Button")]
    if hits:
        x1, y1, x2, y2 = parse_bounds(hits[0]["bounds"])
        got = s.region_distinct(x1 + 8, y1 + 8, x2 - 8, y2 - 8)
        record("M-DELETE-BTN-DANGER", "PASS" if near(got, LIGHT["danger"], 6) else "FAIL",
               f"删除确认按钮文字 {got}（期望 danger {LIGHT['danger']}；实测命中即文档 §3.1「纯红不通过」）")
    else:
        record("M-DELETE-BTN-DANGER", "FAIL", "对话框里找不到「删除」按钮")
    if not tap_desc("取消"):
        adb("shell", "input", "keyevent", "KEYCODE_BACK")
    time.sleep(0.8)


def step_search():
    go_tab("笔记")
    # 搜索入口无 content-desc，固定在 AppBar 右侧（894,210）
    tap(894, 210, 1.4)
    if "搜索" not in all_text() and "输入关键词" not in all_text():
        record("M-SEARCH-NOTE-ICON", "FAIL", "搜索页没打开")
        return
    adb("shell", "input", "text", "UI")
    time.sleep(2.0)
    s = shot("mobile-08-search-light.png")
    b = bounds_of("UI笔记")
    if b:
        x1, y1, x2, y2 = parse_bounds(b)
        icon = s.region_distinct(x1 + 20, y1 + 10, x1 + 110, y2 - 10)
    else:
        icon = s.region_distinct(20, 300, 200, 460)
    record("M-SEARCH-NOTE-ICON", "PASS" if near(icon, LIGHT["accent"], 4) else "FAIL",
           f"笔记结果图标 {icon}（文档要求 primary {LIGHT['accent']}）")
    adb("shell", "input", "keyevent", "KEYCODE_BACK")
    time.sleep(1.2)


def step_dark():
    adb("shell", "cmd", "uimode", "night", "yes")
    time.sleep(2)
    adb("shell", "am", "start", "-n", f"{PKG}/.MainActivity")
    time.sleep(2.5)
    go_tab("设置")
    s = shot("mobile-09-settings-dark.png")
    record("M-DARK-PAGE-BG", "PASS" if near(s.region_mode(200, 1700, 900, 2000)[0], DARK["bg"], 2) else "FAIL",
           f"深色页面底 {s.region_mode(200,1700,900,2000)[0]}")
    record("M-DARK-PANEL", "PASS" if near(s.pixel(540, 110), DARK["panel"], 2) else "FAIL", f"深色顶栏 {s.pixel(540,110)}")
    b = bounds_of("数据管理")
    if b:
        x1, y1, x2, y2 = parse_bounds(b)
        sec = s.region_distinct(x1 + 10, y1 + 6, x2 - 200, y2 - 6)
    else:
        sec = s.region_distinct(30, 1290, 400, 1380)
    record("M-DARK-ACCENT", "PASS" if near(sec, DARK["accent"], 4) else "FAIL", f"深色分区标题 {sec}")
    b = bounds_of("清除所有数据")
    if b:
        x1, y1, x2, y2 = parse_bounds(b)
        icon = s.region_distinct(x1 + 20, y1 + 10, x1 + 105, y2 - 10)
    else:
        icon = s.region_distinct(40, 1420, 125, 1560)
    record("M-DARK-DANGER", "PASS" if near(icon, DARK["danger"], 4) else "FAIL", f"深色清除图标 {icon}")

    go_tab("待办")
    s2 = shot("mobile-10-todos-dark.png")
    rows = {}
    for t in ("UI-高", "UI-中", "UI-低"):
        b = bounds_of(t)
        if b:
            x1, y1, x2, y2 = parse_bounds(b)
            rows[t] = s2.region_distinct(835, y1 + 12, 905, y2 - 12)
    record("M-DARK-PRIO-HIGH", "PASS" if near(rows.get("UI-高"), DARK["danger"], 3) else "FAIL", f"深色高旗标 {rows.get('UI-高')}")
    record("M-DARK-PRIO-MEDIUM", "PASS" if near(rows.get("UI-中"), DARK["favorite"], 3) else "FAIL", f"深色中旗标 {rows.get('UI-中')}")
    record("M-DARK-PRIO-LOW", "PASS" if near(rows.get("UI-低"), DARK["accent"], 3) else "FAIL", f"深色低旗标 {rows.get('UI-低')}")
    adb("shell", "cmd", "uimode", "night", "no")
    time.sleep(1.5)


def step_restart():
    adb("shell", "am", "force-stop", PKG)
    time.sleep(1)
    adb("shell", "am", "start", "-n", f"{PKG}/.MainActivity")
    time.sleep(5)
    go_tab("待办")
    ok = wait_for_text("UI-高", 12)
    record("M-RESTART-PERSIST", "PASS" if ok else "FAIL", "重启后任务数据仍在" if ok else "重启后数据消失")
    shot("mobile-11-restart.png")


def main():
    if not ensure_device():
        return 2
    if not install_if_needed():
        return 1
    # 不管设备上一轮停在哪，先固定为浅色并等主题动画稳定
    adb("shell", "cmd", "uimode", "night", "no")
    time.sleep(1.5)
    seed_data()
    if not launch():
        return 1
    step_notes_light()
    step_todos_light()
    step_tree_and_detail()
    step_error_snackbar()
    step_settings_light()
    step_delete_dialog()
    step_search()
    step_dark()
    step_restart()

    OUT.joinpath("mobile-results.json").write_text(
        json.dumps({"apk": APK, "results": RESULTS}, ensure_ascii=False, indent=2), encoding="utf-8")
    p = sum(1 for r in RESULTS if r["status"] == "PASS")
    f = sum(1 for r in RESULTS if r["status"] == "FAIL")
    i = sum(1 for r in RESULTS if r["status"] == "INFO")
    print(f"\n移动端：{p} PASS / {f} FAIL / {i} INFO（共 {len(RESULTS)} 项）")
    return 1 if f else 0


if __name__ == "__main__":
    sys.exit(main())
