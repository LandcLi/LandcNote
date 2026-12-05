//! v1 库升级到 v2 的回归测试。
//!
//! 这条路径曾经是坏的，而且是「静默坏」：v1 文件**能读**，所以打开、浏览都正常，
//! 只有第一次写操作才炸，用户看到的是「数据解析失败：invalid type: null, expected a sequence」，
//! 这次写入直接丢失。根因在 `merge_object`：磁盘是旧格式、整个键不存在时被当成
//! 「值为 null」写进了合并结果，而 `#[serde(default)]` 只认「键缺失」，不认「键存在但为 null」。
//!
//! 这里把整条链走一遍：v1 文件 → 打开 → 迁移 → 写入 → 落盘必须是合法的 v2。

use crate::NoteCore;
use serde_json::Value;
use std::path::PathBuf;

fn temp_path(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("landcnote_v1_{}_{}.json", name, std::process::id()));
    for suffix in ["json", "json.bak", "lock", "json.tmp"] {
        let _ = std::fs::remove_file(p.with_extension(suffix));
    }
    p
}

/// 一份真正的 v1 文件：顶层没有 `task_lists`，任务没有 `list_id` / `completed_at` / `reminder_at`。
const V1_JSON: &str = r##"{
  "schema_version": 1,
  "notebooks": [
    { "id": "default", "name": "默认笔记本", "color": "#2196F3", "parent_id": null,
      "sort_order": 0, "is_expanded": true, "created_at": 1700000000000, "updated_at": 1700000000000 }
  ],
  "folders": [
    { "id": "fd_1", "notebook_id": "default", "name": "旧分组", "parent_id": null,
      "sort_order": 0, "is_expanded": true, "created_at": 1700000000000, "updated_at": 1700000000000 }
  ],
  "documents": [
    { "id": "doc_1", "notebook_id": "default", "folder_id": "fd_1", "title": "旧笔记",
      "content": "[{\"insert\":\"第一行\\n\"}]", "is_favorite": false, "sort_order": 0,
      "created_at": 1700000000000, "updated_at": 1700000000000 }
  ],
  "tasks": [
    { "id": "tk_1", "title": "旧任务", "note": "", "done": false, "priority": "Normal",
      "due_at": null, "parent_id": null, "sort_order": 0,
      "created_at": 1700000000000, "updated_at": 1700000000000 }
  ],
  "next_seq": 2
}"##;

fn write_v1(path: &PathBuf) {
    std::fs::write(path, V1_JSON).expect("写 v1 文件");
}

fn read_json(path: &PathBuf) -> Value {
    let raw = std::fs::read_to_string(path).expect("读文件");
    serde_json::from_str(&raw).expect("文件必须是合法 JSON")
}

/// v1 文件必须能打开，且内存里已经完成迁移（任务归入默认清单）。
#[test]
fn v1_file_opens_and_migrates_in_memory() {
    let path = temp_path("open");
    write_v1(&path);

    let core = NoteCore::open(&path).expect("v1 文件必须能打开");

    // 数据一条不少
    assert_eq!(core.notebooks().len(), 1);
    assert_eq!(core.store().documents.len(), 1);

    // 迁移生效：v1 没有清单表，normalize 补出默认清单，任务归入其中
    let root = core.tasks(Some("default".to_string()), None);
    assert_eq!(root.len(), 1, "旧任务应归入默认清单");
    assert_eq!(root[0].title, "旧任务");
    assert_eq!(root[0].list_id, "default");
}

/// 关键回归：v1 文件上的第一次写入必须成功，且落盘结果是合法的 v2。
#[test]
fn write_on_v1_file_succeeds_and_persists_v2() {
    let path = temp_path("write");
    write_v1(&path);

    let mut core = NoteCore::open(&path).expect("v1 文件必须能打开");
    core.create_document("default", "新笔记".to_string(), String::new(), None)
        .expect("往 v1 库里写入不能失败");
    core.save().expect("落盘不能失败");

    let disk = read_json(&path);
    assert_eq!(disk["schema_version"], crate::model::SCHEMA_VERSION, "落盘后应升到当前版本");
    assert!(
        disk["task_lists"].is_array(),
        "task_lists 必须是数组，不能是 null"
    );
    assert!(!disk["task_lists"].as_array().unwrap().is_empty());

    // 旧数据未丢
    assert_eq!(disk["documents"].as_array().unwrap().len(), 2);
    assert_eq!(disk["folders"].as_array().unwrap().len(), 1);
    let old_task = &disk["tasks"].as_array().unwrap()[0];
    assert_eq!(old_task["title"], "旧任务");
    assert_eq!(
        old_task["list_id"], "default",
        "旧任务必须补上合法的 list_id"
    );

    // 新写入的内容也在
    let titles: Vec<&str> = disk["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["title"].as_str().unwrap_or(""))
        .collect();
    assert!(titles.contains(&"新笔记"));
}

/// 升级后的库再打开一次不能又出问题（避免修一半、下一轮又回到 v1 语义）。
#[test]
fn migrated_file_reopens_and_writes_again() {
    let path = temp_path("reopen");
    write_v1(&path);

    {
        let mut core = NoteCore::open(&path).expect("首开");
        core.create_document("default", "第一次".to_string(), String::new(), None)
            .expect("首次写入");
        core.save().expect("首次落盘");
    }

    let mut core = NoteCore::open(&path).expect("升级后的文件必须能再次打开");
    core.create_document("default", "第二次".to_string(), String::new(), None)
        .expect("二次写入");
    core.save().expect("二次落盘");

    let disk = read_json(&path);
    assert_eq!(disk["schema_version"], crate::model::SCHEMA_VERSION);
    assert_eq!(disk["documents"].as_array().unwrap().len(), 3);
}
