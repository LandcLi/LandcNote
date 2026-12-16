"""生成移动端实测 seed：CLI 造任务/笔记，再 patch 补 CLI 没有的文件夹与完成态。

补测用途（报告 §7 原「未覆盖」项）：
  - 完成态任务 → 验证 muted + 删除线
  - 两级文件夹 + 文件夹内笔记 → 验证文件夹图标 tertiary、文件夹树引导线
跑法：python ui-refresh-test/gen_seed.py
"""
from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
CLI = str(HERE.parent / "rust/target/debug/examples/note-ctl.exe")
SEED = HERE / "seed.json"


def run(db: str, *args: str) -> dict:
    r = subprocess.run([CLI, "--json", "--db", db, *args], capture_output=True, text=True, encoding="utf-8")
    try:
        out = json.loads(r.stdout or "{}")
    except json.JSONDecodeError:
        sys.exit(f"CLI 输出非 JSON（{args}）：{r.stdout[:200]} / {r.stderr[:200]}")
    if not out.get("ok"):
        sys.exit(f"CLI 失败（{args}）：{out.get('error')}")
    return out["data"]


def main() -> int:
    tmp = Path(tempfile.mkdtemp()) / "seed.json"
    db = str(tmp)

    run(db, "list-add", "UI刷新清单")
    lists = run(db, "lists")["lists"]
    lid = [x["id"] for x in lists if not x["is_default"]][0]

    def task(title, *extra):
        return run(db, "task-add", title, "--list", lid, *extra)["id"]

    task("UI-高", "--priority", "high")
    task("UI-中", "--priority", "normal")
    task("UI-低", "--priority", "low")
    task("UI-无", "--priority", "none")
    task("UI-逾期", "--priority", "normal", "--due", "2026-01-01")
    # 完成态：完成后应在列表里以删除线 + 辅助灰呈现
    done_id = task("UI-已完成", "--priority", "none")
    run(db, "task-done", done_id)

    root = task("UI-根任务", "--priority", "none")
    c1 = task("UI-子任务一", "--parent", root)
    task("UI-子任务二", "--parent", c1)

    run(db, "add", "UI笔记A", "--body", "水墨丹青 正文A")
    run(db, "add", "UI笔记B", "--body", "水墨丹青 正文B")

    store = json.loads(Path(db).read_text(encoding="utf-8"))
    now = 1796400000000

    # 文件夹：父 + 子两层，用于文件夹树引导线与图标取色
    store["folders"] = [
        {"id": "fold_ui_a", "notebook_id": "default", "name": "UI分组A", "parent_id": None,
         "created_at": now, "updated_at": now, "sort_order": 0, "is_expanded": True},
        {"id": "fold_ui_a1", "notebook_id": "default", "name": "UI子分组", "parent_id": "fold_ui_a",
         "created_at": now + 1, "updated_at": now + 1, "sort_order": 0, "is_expanded": True},
    ]
    store["documents"].append({
        "id": "doc_ui_folder_1", "notebook_id": "default", "folder_id": "fold_ui_a1",
        "title": "UI文件夹笔记", "content": "水墨丹青 文件夹内正文", "is_favorite": False,
        "sort_order": 0, "created_at": now + 2, "updated_at": now + 2,
    })
    SEED.write_text(json.dumps(store, ensure_ascii=False, indent=2), encoding="utf-8")

    ts = store["tasks"]
    print(f"seed 写入 {SEED}")
    print(f"  任务 {len(ts)}：{[t['title'] for t in ts]}")
    print(f"  完成态：{[t['title'] for t in ts if t['done']]}（completed_at={[t['completed_at'] for t in ts if t['done']]}）")
    print(f"  文件夹 {len(store['folders'])}：{[(f['name'], f['parent_id']) for f in store['folders']]}")
    print(f"  文档 {len(store['documents'])}：{[(d['title'], d['folder_id']) for d in store['documents']]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
