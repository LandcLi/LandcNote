"""R08-A 真机验证：A1 / A2 / A3 三条，全部按「UI 树属性原文」与「原始像素」判定。

为什么不手动点：真机窗口每天只有 30 分钟~2 小时，手点的结果没法复现，
也没法把「操作命令序列」作为证据交出去。这个脚本把每一步都落成一条 adb 命令，
运行完 evidence/ 下就是甲方要的三样：命令序列 + UI 树片段 + json 快照。

数据一律通过 UI 真实创建（禁止手写 JSON 塞 seed）。

用法：
    python r08_run.py --serial <serial> [--apk <path>] [--out <dir>] [--no-install] [--keep-data]

判据来源：R08-BRIEF.md §1.3 / 甲方 2026-12-05 派工单。
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

ADB = os.environ.get("ADB") or r"D:\java\android\sdk\platform-tools\adb.exe"
PKG = "forever.landc.landcnote"
FILES = "files/landc_note.json"

# 判据原文（逐字，全角括号）。18 个码点 = 18 个 Python 字符。
EXPECT_FOLDER = "参数错误：已达到最大层级限制（3层）"
EXPECT_TASK = "参数错误：已达到最大层级限制（4层）"

# 主题 token（浅色）。A3 要求图标像素是 primary，绝不能是 muted。
LIGHT_PRIMARY = "#3F4548"
LIGHT_MUTED = "#73756F"
DARK_PRIMARY = "#AEB6B8"
DARK_MUTED = "#94968F"


class Runner:
    def __init__(self, serial: str, out: Path, make_dirs: bool = True):
        self.serial = serial
        self.out = out
        self.ev = out / "evidence"
        self.js = out / "json"
        if make_dirs:
            self.ev.mkdir(parents=True, exist_ok=True)
            self.js.mkdir(parents=True, exist_ok=True)
        self.ops: list[str] = []
        self.results: list[dict] = []

    # ---------- adb ----------
    def sh(self, *args, binary=False, check=False, timeout=90):
        cmd = [ADB, "-s", self.serial, *args]
        p = subprocess.run(cmd, capture_output=True, timeout=timeout)
        line = "adb -s %s %s" % (self.serial, " ".join(str(a) for a in args))
        self.ops.append(line)
        print("  $ " + line)
        if check and p.returncode != 0:
            raise RuntimeError("%s -> %d\n%s" % (line, p.returncode,
                                                 p.stderr.decode("utf-8", "replace")))
        return p.stdout if binary else p.stdout.decode("utf-8", "replace")

    def dump(self):
        for _ in range(3):
            r = self.sh("shell", "uiautomator", "dump")
            if "dumped to" in r:
                break
            time.sleep(0.6)
        xml = self.sh("exec-out", "cat", "/sdcard/window_dump.xml")
        return xml

    @staticmethod
    def parse(xml: str):
        nodes = []
        for raw in re.findall(r"<node[^>]*>", xml):
            def attr(name):
                m = re.search(name + r'="([^"]*)"', raw)
                return m.group(1) if m else ""

            m = re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', raw)
            if not m:
                continue
            x1, y1, x2, y2 = map(int, m.groups())
            desc = attr("content-desc").replace("&#10;", "\n").replace("&amp;", "&")
            nodes.append({
                "desc": desc,
                "text": attr("text"),
                "label": desc or attr("text"),
                "cls": attr("class"),
                "clickable": attr("clickable") == "true",
                "bounds": (x1, y1, x2, y2),
                "cx": (x1 + x2) // 2,
                "cy": (y1 + y2) // 2,
            })
        return nodes

    def nodes(self):
        return self.parse(self.dump())

    # ---------- 定位（全部从 UI 树算，不写死坐标：真机 1220x2712，模拟器 1080x2400） ----------
    def appbar_buttons(self, nodes):
        """AppBar 内的可点按钮（不含标题与下方筛选 chip），按 x 升序。

        取 y 区间的方式：AppBar 底边约 283（占 2400 的 11.8%），而下方筛选 chip
        顶边是 304 —— 用固定像素会随分辨率漂，所以取「底边在屏高 13% 以内」。
        标题（如「待办」）也在这一条带里，所以调用方还要按 label 过滤。
        """
        h = self.screen_h(nodes)
        out = []
        for n in nodes:
            if not n["clickable"]:
                continue
            x1, y1, x2, y2 = n["bounds"]
            if y2 <= h * 0.13 and x1 >= 0:
                out.append(n)
        return sorted(out, key=lambda n: n["bounds"][0])

    def find(self, nodes, pat, clickable=None):
        hits = [n for n in nodes if pat in n["label"]]
        if clickable is not None:
            hits = [n for n in hits if n["clickable"] == clickable]
        return hits

    @staticmethod
    def screen_h(nodes) -> int:
        """整窗高度：取**根节点**（第一个节点就是 window 级 FrameLayout）的底边。

        不能取 max(bounds[3]) —— 底部导航条只到 2337，而整窗 2400；
        用 2337 当基准会把内容区下界压到 2033，结果行（y≈283）照样判在外面。
        """
        return nodes[0]["bounds"][3] if nodes else 2400

    @staticmethod
    def in_content(n, screen_h) -> bool:
        """是否落在页面内容区（排除 AppBar 与底部导航）。

        为什么要这一条：搜索框里的「AB」和结果行的「AB」是同一个字符串，
        按字符串取第一个会取到搜索框本身（bounds y≈136~283，在 AppBar 里，
        图标区就成了输入框里那个光标位置，取出来的 #24262A 是文字色）。
        真机 1220x2712 与模拟器 1080x2400 的 AppBar 高度不同，所以不写死 283：
        上界取「AppBar 底边 = 屏高的 12%」（实测 2400 高时 AppBar 到 283，占 11.8%），
        下界取屏高的 90%（底部导航条上沿）。夹在中间的就是内容区。

        注意：上界必须 < 结果行顶边（等于 283 时要算在内容区），所以用 0.12 而不是 0.14。
        """
        y1 = n["bounds"][1]
        return screen_h * 0.11 < y1 < screen_h * 0.90

    def need_content(self, pat, clickable=True):
        """只在内容区找（搜索框里的同名文字会被 AppBar 高度挡掉）。"""
        ns = self.nodes()
        h = self.screen_h(ns)
        hits = [n for n in ns
                if pat in n["label"] and self.in_content(n, h)
                and (clickable is None or n["clickable"] == clickable)]
        if not hits:
            raise RuntimeError("内容区找不到 %r" % pat)
        return hits[0]

    def need(self, nodes, pat, clickable=None):
        # 精确匹配优先：「新建分组」是「新建子分组」的子串，模糊命中会点到错的那个。
        exact = [n for n in nodes if n["label"].strip() == pat]
        hits = exact or self.find(nodes, pat, clickable)
        if not hits:
            raise RuntimeError("找不到 %r（当前界面含字节点：%s）"
                               % (pat, [n["label"][:20] for n in nodes if n["label"]][:15]))
        return hits[0]

    def tap(self, x, y, wait=1.0):
        self.sh("shell", "input", "tap", str(int(x)), str(int(y)))
        print("    tap -> (%d,%d)" % (int(x), int(y)))
        time.sleep(wait)

    def tap_node(self, n, wait=1.0):
        self.tap(n["cx"], n["cy"], wait)

    def tap_label(self, pat, wait=1.0, clickable=True, index=0):
        """按 label 点击。

        匹配顺序：完全相等 → 以 pat 开头 → 包含。
        **包含必须放最后**：菜单里「新建分组」是「新建子分组」的子串，
        一旦让包含优先，「新建子分组」会被拒之后重试的那次会点到「新建分组」上去。
        另外：菜单项在 Flutter 里不一定带 clickable，所以按钮类目标用 clickable=False。
        """
        ns = self.nodes()
        exact = [n for n in ns if n["label"].strip() == pat
                 and (not clickable or n["clickable"])]
        if exact:
            hits = exact
        else:
            pref = [n for n in ns if n["label"].startswith(pat)
                    and (not clickable or n["clickable"])]
            hits = pref or self.find(ns, pat, clickable)
        print("    tap_label(%r): 命中 %s，取第 %d 个 %s"
              % (pat, len(hits), index,
                 (hits[index]["bounds"] if len(hits) > index else "—")))
        if len(hits) <= index:
            raise RuntimeError("找不到第 %d 个 %r" % (index + 1, pat))
        self.tap_node(hits[index], wait)
        return hits[index]

    def row_menu(self, row_label):
        """点某一行的行尾菜单：取与该行 y 中心最近的「显示菜单」。"""
        ns = self.nodes()
        row = self.need(ns, row_label, True)
        yc = row["cy"]
        cands = [n for n in ns if "显示菜单" in n["label"] and n["clickable"]]
        best = min(cands, key=lambda n: abs(n["cy"] - yc)) if cands else None
        if not best:
            raise RuntimeError("行 %r 找不到行尾菜单" % row_label)
        print("    row_menu(%s): 行 y=%d，菜单按钮 %s" % (row_label, yc, best["bounds"]))
        self.tap_node(best, 1.0)
        self.ops.append("  ^ 行尾菜单落点：UI 树节点 %r bounds=%s"
                        % (best["label"], list(best["bounds"])))
        # 菜单确实弹出来了才算点到：没弹出就不再往下点（否则会点到 row_menu 自己）。
        ns = self.nodes()
        if not self.find(ns, "新建子分组") and not self.find(ns, "添加子任务"):
            print("    !! 行尾菜单没有弹出，当前字节点：%s"
                  % [n["label"][:12] for n in ns if n["label"]][:8])


    def open_menu_item(self, row_label, item, want, tries=4):
        """点某行行尾菜单 → 点菜单项 → 直到界面出现 want（如「新建任务」「新建分组」）。

        为什么要重试：dump 一次要 2.5s 左右（uiautomator + cat 两趟 adb），
        而点击与 dump 之间菜单可能已经弹好又被下一次点击关掉；也可能菜单压根没弹。
        所以不靠「点完立刻判断」，而是「没到达就重开菜单再点」，最多 tries 次。
        """
        for i in range(tries):
            self.row_menu(row_label)
            ns = self.nodes()
            if not self.find(ns, item, clickable=None):
                print("    %d) 菜单里没有 %r，当前：%s"
                      % (i + 1, item, [n["label"][:10] for n in ns if n["label"]][:8]))
                time.sleep(0.6)
                continue
            self.tap_label(item, 1.8, clickable=False)
            if self.find(self.nodes(), want):
                return True
            print("    %d) 点了 %r 但没出现 %r" % (i + 1, item, want))
            time.sleep(0.8)
        raise RuntimeError("行 %r 的菜单项 %r 点了 %d 次都没进 %r" % (row_label, item, tries, want))

    def type_text(self, text):
        self.sh("shell", "input", "text", text.replace(" ", "%s"))
        time.sleep(0.5)

    def key(self, code, wait=0.6):
        self.sh("shell", "input", "keyevent", str(code))
        time.sleep(wait)

    def shot(self, name):
        data = self.sh("exec-out", "screencap", "-p", binary=True)
        (self.ev / name).write_bytes(data)
        print("  -> evidence/%s (%d B)" % (name, len(data)))

    def pull_json(self, name):
        raw = self.sh("exec-out", "run-as", PKG, "cat", FILES)
        if "No such file" in raw or not raw.strip():
            raise RuntimeError("设备上没有库文件")
        (self.js / name).write_text(raw, encoding="utf-8", newline="")
        d = json.loads(raw)
        print("  -> json/%s (%d B, schema=%s folders=%d docs=%d tasks=%d)"
              % (name, len(raw), d.get("schema_version"), len(d.get("folders", [])),
                 len(d.get("documents", [])), len(d.get("tasks", []))))
        return d

    # ---------- SnackBar 抢抓 ----------
    def grab_snackbar(self, prefix="参数错误", timeout=8.0):
        """点完立刻反复 dump，直到抓到带 prefix 的那一帧。

        返回 (node, 该帧原始 XML)。**原始 XML 必须在这一帧里存**：
        SnackBar 大约 3 秒就消失，等分析完再补抓一次，拿到的树里根本没有这行文案
        （R08 第一次自测就是这样：detail 里字符串是对的，但落盘的 xml 里一个字都没有）。
        """
        deadline = time.time() + timeout
        best = None
        while time.time() < deadline:
            xml = self.dump()
            ns = self.parse(xml)
            hits = [n for n in ns if n["label"].startswith(prefix)]
            if hits:
                # SnackBar 的 text 承载在无 clickable 的节点上；同一帧里也可能有
                # 「未能保存」对话框正文（带后缀），取最短且无换行的那个才是原文出口。
                hits.sort(key=lambda n: (len(n["label"]), n["clickable"]))
                best = (hits[0], xml)
                if "\n" not in hits[0]["label"]:
                    return best
            time.sleep(0.15)
        return best or (None, "")

    # ---------- 通用导航 ----------
    def boot(self):
        self.sh("shell", "am", "force-stop", PKG)
        time.sleep(1)
        self.sh("shell", "am", "start", "-W", "-n", PKG + "/.MainActivity")
        time.sleep(3)
        self.sh("shell", "input", "keyevent", "224")          # 唤醒，真机放桌上会熄屏
        self.sh("shell", "wm", "dismiss-keyguard")
        time.sleep(1)
        for _ in range(10):
            if self.find(self.nodes(), "笔记"):
                return
            time.sleep(1)
        raise RuntimeError("App 未能启动到首页")

    def tab(self, name, wait=1.3):
        """切到底部导航。

        不能在首页盲按返回：那是退出 App，脚本会掉到桌面再也找不到导航。
        所以按「当前就有导航 → 直接点；没有才逐级返回；退到桌面就重新启动」来写。
        """
        def nav_hit():
            for n in self.nodes():
                if n["clickable"] and n["label"].startswith(name) and "标签" in n["label"]:
                    return n
            return None

        for _ in range(4):
            hit = nav_hit()
            if hit:
                self.tap_node(hit, wait)
                return
            ns = self.nodes()
            if self.find(ns, "放弃退出", True):
                self.tap_label("放弃退出", 1.2)
                continue
            self.key(4, 1.0)
        # 掉到桌面了：重新拉起
        self.sh("shell", "am", "start", "-W", "-n", PKG + "/.MainActivity")
        time.sleep(2.5)
        hit = nav_hit()
        if not hit:
            raise RuntimeError("底部导航找不到 %r" % name)
        self.tap_node(hit, wait)

    def open_notebook(self):
        self.tap_label("默认笔记本", 1.5)

    def appbar_search(self):
        """AppBar 内最左的空 label 按钮 = 搜索（无 content-desc，这是 Flutter 的固有表现）。"""
        btns = [n for n in self.appbar_buttons(self.nodes()) if not n["label"]]
        if not btns:
            raise RuntimeError("AppBar 里没有搜索按钮")
        self.tap_node(btns[0], 1.2)

    # ---------- A1：文件夹 4 层被拒 ----------
    def a1(self):
        print("\n== A1 文件夹超层（期望 %s）==" % EXPECT_FOLDER)
        self.tab("笔记")
        self.open_notebook()

        # 第 1 层：AppBar 菜单 → 新建分组
        self.tap_label("显示菜单", 1.0)
        self.tap_label("新建分组", 1.0, clickable=False)
        self._dialog_fill("F1")
        # 第 2、3 层：父行菜单 → 新建子分组。子项建完之后父行不一定是展开的，
        # 所以要等建完再 ensure（先展开再建的话，parent 自己还没子项，无从展开起）。
        for parent, child in (("F1", "F2"), ("F2", "F3")):
            self.open_menu_item(parent, "新建子分组", "新建分组")
            self._dialog_fill(child)
            # 坑（R08 实测）：在「已展开的父文件夹」下新建子分组后，界面不刷新 ——
            # 子项已入库（json 快照可证）但 UI 树查不到，要合→开一次才出来。
            # 这是 App 的真实现象，不是脚本毛病，已记进 RESULT 的观察项。
            self._ensure_expanded(parent, child, "folder")
        self._ensure_expanded("F2", "F3", "folder")
        self._ensure_expanded("F1", "F2", "folder")
        self.shot("A1-1-three-levels.png")
        self.pull_json("A1-before-reject.json")

        # 第 4 层：应被 core 拒绝
        self.open_menu_item("F3", "新建子分组", "新建分组")
        self._dialog_type("F4")
        self.sh("shell", "input", "tap",
                str(self.need(self.nodes(), "创建", True)["cx"]),
                str(self.need(self.nodes(), "创建", True)["cy"]))
        self.ops.append("adb -s %s shell input tap <创建>" % self.serial)
        sb, sb_xml = self.grab_snackbar()
        got = sb["label"] if sb else ""
        self.shot("A1-2-reject.png")
        (self.ev / "A1-snackbar.xml").write_text(sb_xml, encoding="utf-8", newline="")
        print("    SnackBar 帧已存 evidence/A1-snackbar.xml（%d B）" % len(sb_xml))
        after = self.pull_json("A1-after.json")

        ok_text = got == EXPECT_FOLDER
        f4 = [f for f in after.get("folders", []) if f.get("name") == "F4"]
        ok_db = not f4
        detail = ("UI 树原文 = %r（%d 码点，期望 %d 码点，逐字相等=%s）；落盘 folders=%d、F4 入库=%s"
                  % (got, len(got), len(EXPECT_FOLDER), ok_text,
                     len(after.get("folders", [])), bool(f4)))
        self.record("A1", "PASS" if (ok_text and ok_db) else "FAIL", detail,
                    "evidence/A1-1-three-levels.png, evidence/A1-2-reject.png, "
                    "evidence/A1-snackbar.xml, json/A1-before-reject.json, json/A1-after.json")

    # ---------- A2：任务 4 层被拒 ----------
    def a2(self):
        print("\n== A2 任务超层（期望 %s）==" % EXPECT_TASK)
        self.tab("待办")
        # 根任务：AppBar 最右的空 label 按钮 = ＋
        btns = [n for n in self.appbar_buttons(self.nodes()) if not n["label"]]
        if not btns:
            raise RuntimeError("待办页 AppBar 找不到 ＋")
        self.tap_node(btns[-1], 1.8)
        self._edit_title_save("T1")
        for parent, child in (("T1", "T2"), ("T2", "T3")):
            self.open_menu_item(parent, "添加子任务", "新建任务")
            self._edit_title_save(child)
            self._ensure_expanded(parent, child)
        self._ensure_expanded("T2", "T3")
        self._ensure_expanded("T1", "T2")
        self.shot("A2-1-three-levels.png")
        self.pull_json("A2-before-reject.json")

        # 第 4 层：应被 core 拒绝
        self.open_menu_item("T3", "添加子任务", "新建任务")
        # 子任务页标题框在「子任务: X」信息条之下（y 比新建页大），按输入框位置算
        self._edit_title("T4", save=False)
        btns = [n for n in self.appbar_buttons(self.nodes()) if not n["label"]]
        self.tap_node(btns[-1], 0.1)     # 保存：失败时留在页面
        sb, sb_xml = self.grab_snackbar()
        got = sb["label"] if sb else ""
        self.shot("A2-2-reject.png")
        (self.ev / "A2-snackbar.xml").write_text(sb_xml, encoding="utf-8", newline="")
        print("    SnackBar 帧已存 evidence/A2-snackbar.xml（%d B）" % len(sb_xml))
        after = self.pull_json("A2-after.json")

        ok_text = got == EXPECT_TASK
        t4 = [t for t in after.get("tasks", []) if t.get("title") == "T4"]
        ok_db = not t4
        detail = ("UI 树原文 = %r（%d 码点，期望 %d 码点，逐字相等=%s）；落盘 tasks=%d、T4 入库=%s"
                  % (got, len(got), len(EXPECT_TASK), ok_text,
                     len(after.get("tasks", [])), bool(t4)))
        self.record("A2", "PASS" if (ok_text and ok_db) else "FAIL", detail,
                    "evidence/A2-1-three-levels.png, evidence/A2-2-reject.png, "
                    "evidence/A2-snackbar.xml, json/A2-before-reject.json, json/A2-after.json")

    # ---------- A3：搜索结果图标像素 ----------
    def a3(self):
        print("\n== A3 搜索结果图标像素（期望 primary %s，不得 muted %s）=="
              % (LIGHT_PRIMARY, LIGHT_MUTED))
        # 造一条能被搜到的笔记（UI 创建，不注 seed）
        self.tab("笔记")
        self.open_notebook()
        self.tap_label("显示菜单", 1.0)
        self.tap_label("新建笔记", 2.0, clickable=False)
        self._note_title("AB")
        self.tab("笔记")           # 回笔记首页（顺带处理任何未保存提示）
        self.open_notebook()

        # 页面一：notebook_detail 内联搜索
        self.appbar_search()
        self.type_text("AB")
        time.sleep(2.0)
        print("    笔记本搜索态字节点：%s"
              % [n["label"][:16] for n in self.nodes() if n["label"]])
        row = self.need_content("AB", True)
        self._probe_icon("A3-1-notebook-detail-search", row, LIGHT_PRIMARY)

        # 页面二：notes_page（笔记首页）内联搜索
        self.tab("笔记")
        self.appbar_search()
        self.type_text("AB")
        time.sleep(2.2)
        print("    笔记首页搜索态字节点：%s"
              % [n["label"][:16] for n in self.nodes() if n["label"]])
        row = self.need_content("AB", True)
        self._probe_icon("A3-2-notes-page-search", row, LIGHT_PRIMARY)

    def _probe_icon(self, name, hint, want):
        """取结果行 leading 图标区域的原始像素主色。

        为什么不一拿 dump 的 bounds 就用：搜索框里的文字与结果行标题是同一个字符串，
        dump 里第一个命中往往是 AppBar 里的输入框（y≈136~283）——拿它的 bounds
        去取色，取到的是输入框里的文字色 #24262A，会误判成 FAIL。
        所以先按 hint 窄扫（行左端 ~ +130），取不到任何非背景像素再按「内容区是否
        出现过 primary 像素」宽扫一遍，并在 detail 里写明用了哪一种。
        """
        self.shot(name + ".png")
        raw = self.sh("exec-out", "screencap", binary=True, timeout=90)
        w = int.from_bytes(raw[:4], "little")
        h = int.from_bytes(raw[4:8], "little")
        expected = w * h * 4
        body = raw[16:] if len(raw) >= 16 + expected and int.from_bytes(raw[12:16], "little") == expected else raw[12:]
        from collections import Counter

        def scan(ix1, iy1, ix2, iy2):
            cnt = Counter()
            for y in range(iy1, iy2):
                base = y * w * 4
                for x in range(ix1, ix2):
                    i = base + x * 4
                    cnt[(body[i], body[i + 1], body[i + 2])] += 1
            bg, _ = cnt.most_common(1)[0]
            cand = [(c, n) for c, n in cnt.items()
                    if sum((c[k] - bg[k]) ** 2 for k in range(3)) > 900]
            cand.sort(key=lambda kv: -kv[1])
            return cand

        x1, y1, x2, y2 = hint["bounds"]
        iy1, iy2 = max(int(0.15 * h), y1 + 15), min(int(0.87 * h), y2 - 15)
        cand = scan(max(0, x1 + 10), iy1, min(w, x1 + 130), iy2)
        how = "窄扫（行 bounds %s 的左端 130px）" % (list(hint["bounds"]),)
        if not cand or cand[0][0] == (36, 38, 42):
            # 命中的是 AppBar 输入框里的文字色，换宽扫：内容区整列找 primary
            cand2 = scan(0, int(0.18 * h), min(w, 400), int(0.60 * h))
            if cand2:
                cand, how = cand2, "宽扫（AppBar 以下 400px 列）；dump 首个命中是搜索框，已排除"
        top = "#%02X%02X%02X" % cand[0][0] if cand else None
        ok_primary = top is not None and all(
            abs(int(top[i:i + 2], 16) - int(want[i:i + 2], 16)) <= 6 for i in (1, 3, 5))
        is_muted = top is not None and all(
            abs(int(top[i:i + 2], 16) - int(LIGHT_MUTED[i:i + 2], 16)) <= 6 for i in (1, 3, 5))
        detail = ("%s；图标区主色 %s（%d px）；期望 primary %s 命中=%s，"
                  "muted %s 命中=%s；该区非背景色 top3=%s"
                  % (how, top, cand[0][1] if cand else 0, want, ok_primary,
                     LIGHT_MUTED, is_muted,
                     [(("#%02X%02X%02X" % c), n) for c, n in cand[:3]]))
        self.record("A3-" + name.split("-")[1], "PASS" if (ok_primary and not is_muted) else "FAIL",
                    detail, "evidence/%s.png" % name)

    # ---------- 底层操作 ----------
    def _dialog_type(self, text):
        """新建分组对话框：点输入框 → 输入。输入框 = 对话框里最宽的 clickable 空节点。"""
        ns = self.nodes()
        cands = [n for n in ns if n["clickable"] and not n["label"]
                 and (n["bounds"][2] - n["bounds"][0]) > (ns[0]["bounds"][2] - ns[0]["bounds"][0]) * 0.3]
        if not cands:
            raise RuntimeError("对话框里找不到输入框")
        cands.sort(key=lambda n: n["bounds"][1])
        self.tap_node(cands[0], 0.4)
        self.type_text(text)

    def _dialog_fill(self, text):
        self._dialog_type(text)
        self.tap_label("创建", 1.5)

    def _edit_title(self, text, save=True):
        """任务编辑页标题框：页面内 y 最小的大宽度 clickable 空节点。"""
        ns = self.nodes()
        w = max(n["bounds"][2] for n in ns)
        cands = [n for n in ns if n["clickable"] and not n["label"]
                 and (n["bounds"][2] - n["bounds"][0]) > w * 0.5]
        if not cands:
            raise RuntimeError("编辑页找不到标题输入框")
        cands.sort(key=lambda n: n["bounds"][1])
        self.tap_node(cands[0], 0.4)
        self.type_text(text)

    def _edit_title_save(self, text):
        """填标题 → 点保存 → 确认保存真的发生了 → 回列表。

        坑（R07 踩过）：保存图标只在「有改动」时可点，禁用时 dump 里根本没有它。
        这里输入完是必然有改动的，但仍有伪失败（点到了别处），所以用「页面标题
        从『新建任务』变成『编辑任务』」作为保存成功的判据，没变就再点一次。
        """
        self._edit_title(text)
        for _ in range(3):
            ns = self.nodes()
            btns = [n for n in self.appbar_buttons(ns) if not n["label"]]
            if not btns:
                raise RuntimeError("编辑页 AppBar 没有保存按钮")
            self.tap_node(btns[-1], 1.6)
            ns = self.nodes()
            if self.find(ns, "编辑任务") or self.find(ns, "编辑笔记"):
                break
        # 保存成功后留在编辑页（设计如此），返回要靠左上角「返回」。
        # 按返回键在这台机器上不一定生效（软键盘/焦点问题），点按钮更稳。
        ns = self.nodes()
        back = self.find(ns, "返回", True)
        if back:
            self.tap_node(back[0], 1.4)
        else:
            self.key(4, 1.4)
        ns = self.nodes()
        if self.find(ns, "放弃退出", True):
            self.tap_label("放弃退出", 1.2)

    def _note_title(self, text):
        ns = self.nodes()
        w = max(n["bounds"][2] for n in ns)
        cands = [n for n in ns if n["clickable"] and not n["label"]
                 and (n["bounds"][2] - n["bounds"][0]) > w * 0.5 and n["bounds"][1] < 600]
        cands.sort(key=lambda n: n["bounds"][1])
        if not cands:
            raise RuntimeError("笔记编辑页找不到标题框")
        self.tap_node(cands[0], 0.4)
        self.type_text(text)
        btns = [n for n in self.appbar_buttons(self.nodes()) if not n["label"]]
        self.tap_node(btns[-1], 1.5)      # 保存

    def collapse(self, label, gone):
        """把 label 行收起，判据是 gone（它的子项）消失。

        为什么不能靠「点一下试试」：没子项时点一下是展开 —— 刚建好还没子项的那行
        点一下就成了空展开，接着找它父行会一头雾水。所以只在「子项确实显示着」时
        才点，且点完用子项消失来确认（连续点两次会开→合）。
        收起的目的：父行贴屏幕底部时，行尾菜单会往上跳，点「新建子分组」会打偏。
        """
        for _ in range(3):
            if not self.find(self.nodes(), gone):
                return True
            row = self.need_content(label, True)
            self.tap_node(row, 1.0)
        return not self.find(self.nodes(), gone)

    def _arrow_of(self, nodes, row):
        """行首那个折叠箭头（无 content-desc 的小 Button）。

        R08 实测（R07 也一样，但这里记清楚）：**任务行点整行是进详情页，不是折叠**；
        折叠只有行首那个箭头。文件夹行相反 —— 点整行就是折叠。两类控件必须分开处理。
        """
        y1, y2 = row["bounds"][1], row["bounds"][3]
        yc = (y1 + y2) // 2
        cands = []
        for n in nodes:
            if not n["clickable"] or n["label"]:
                continue
            x1, ny1, x2, ny2 = n["bounds"]
            if (x2 - x1) > (row["bounds"][2] - row["bounds"][0]) * 0.4:
                continue                      # 整行本身
            if abs((ny1 + ny2) // 2 - yc) < 40 and x1 < row["bounds"][0] + 260:
                cands.append(n)
        return sorted(cands, key=lambda n: n["bounds"][0])[0] if cands else None

    def _ensure_expanded(self, parent, child, kind="task"):
        """确保 parent 展开且能看到 child。

        kind="task"：折叠靠行首箭头；kind="folder"：折叠靠点整行。
        「已展开但没刷新」是真实现象（新建子项后列表不重建），所以：
        看不到 child → 点一次开合控件 → 还看不到 → 再点两次（合→开）→ 复查。
        """
        if self.find(self.nodes(), child):
            return
        for attempt, clicks in enumerate((1, 2, 2)):
            for _ in range(clicks):
                ns = self.nodes()
                row = self.need_content(parent, True)
                if kind == "folder":
                    self.tap_node(row, 1.1)
                else:
                    arrow = self._arrow_of(ns, row)
                    if not arrow:
                        raise RuntimeError("行 %r 没有折叠箭头" % parent)
                    self.tap_node(arrow, 1.1)
            if self.find(self.nodes(), child):
                return
        raise RuntimeError("开合 %r 三次都看不到 %r" % (parent, child))

    def record(self, cid, status, detail, evidence=""):
        self.results.append({"id": cid, "status": status, "detail": detail, "evidence": evidence})
        print("[%s] %s :: %s" % (status, cid, detail))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--serial", required=True)
    ap.add_argument("--apk", default=str(Path(__file__).resolve().parents[2] /
                                        "build/app/outputs/flutter-apk/app-debug.apk"))
    ap.add_argument("--out", default=str(Path(__file__).resolve().parent))
    ap.add_argument("--no-install", action="store_true")
    ap.add_argument("--keep-data", action="store_true")
    ap.add_argument("--from", dest="start", default="A1", choices=["A1", "A2", "A3"])
    # 仅用于在模拟器上自测脚本本身（选点、取色、抓字）。模拟器结论不得当交付证据，
    # 所以默认拒绝 qemu=1，必须显式打开。
    ap.add_argument("--allow-emulator", action="store_true")
    a = ap.parse_args()

    # 先只读探设备：被拒绝时不该在 evidence/ 下留空目录冒充"跑过"
    probe = Runner(a.serial, Path(a.out), make_dirs=False)
    dev = probe.sh("shell", "getprop", "ro.product.model").strip()
    qemu = probe.sh("shell", "getprop", "ro.kernel.qemu").strip()
    abi = probe.sh("shell", "getprop", "ro.product.cpu.abi").strip()
    print("设备：%s / abi=%s / ro.kernel.qemu=%r" % (dev, abi, qemu))
    if qemu == "1" and not a.allow_emulator:
        print("[拒绝] 这是模拟器。R08-A 必须是真机（check-real-device.sh 会给出四条判据）。",
              file=sys.stderr)
        return 3
    if qemu == "1":
        print("[自测模式] 结论不得作为交付证据。", file=sys.stderr)
    r = Runner(a.serial, Path(a.out))

    if not a.no_install:
        out = r.sh("install", "-r", "-t", a.apk, timeout=300)
        print(out.strip().splitlines()[-1] if out.strip() else "(install 无输出)")

    if not a.keep_data:
        r.sh("shell", "pm", "clear", PKG)
    r.sh("shell", "svc", "power", "stayon", "true")
    r.sh("shell", "settings", "put", "system", "screen_off_timeout", "1800000")
    r.boot()

    plan = [("A1", r.a1), ("A2", r.a2), ("A3", r.a3)]
    start_i = [p[0] for p in plan].index(a.start)
    try:
        for name, fn in plan[start_i:]:
            (r.ev / ("%s-ops.log" % name)).write_text("\n".join(r.ops) + "\n",
                                                     encoding="utf-8", newline="")
            r.ops.clear()
            try:
                fn()
            except Exception as e:
                r.record(name, "FAIL", "执行中断：%s" % e, "evidence/%s-ops.log" % name)
                print("  !! %s 中断：%s" % (name, e), file=sys.stderr)
            finally:
                (r.ev / ("%s-ops.log" % name)).write_text(
                    "\n".join(r.ops) + "\n", encoding="utf-8", newline="")
                r.ops.clear()
    finally:
        (Path(a.out) / "result.json").write_text(
            json.dumps({"serial": a.serial, "device": dev, "abi": abi,
                        "apk": a.apk, "results": r.results},
                       ensure_ascii=False, indent=2), encoding="utf-8", newline="")
        p = sum(1 for x in r.results if x["status"] == "PASS")
        f = sum(1 for x in r.results if x["status"] == "FAIL")
        print("\n===== 小计：%d PASS / %d FAIL =====" % (p, f))
        for x in r.results:
            print("  %-16s %-4s %s" % (x["id"], x["status"], x["detail"][:110]))
    return 0 if all(x["status"] == "PASS" for x in r.results) and r.results else 1


if __name__ == "__main__":
    sys.exit(main())
