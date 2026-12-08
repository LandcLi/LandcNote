//! 多实例并发写的测试。
//!
//! 场景是真实会发生的：桌面端开着，用户在终端里用 `note-cli` 加了一条任务。
//! 改之前的行为是「后写的整份覆盖」，先写的那次修改直接消失（连报错都没有）。
//!
//! 这里分两层验：
//! - `merge_stores` 的语义（字段级、冲突裁决、删除优先、双方新增）
//! - 两个 `NoteCore` 交替写的端到端行为（含锁）

use crate::{persist, Document, NoteCore, NoteStore};
use serde_json::Value;
use std::path::PathBuf;

fn temp_path(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("landcnote_merge_{}_{}.json", name, std::process::id()));
    for suffix in ["json", "json.bak", "lock", "json.tmp"] {
        let _ = std::fs::remove_file(p.with_extension(suffix));
    }
    p
}

fn doc(id: &str, title: &str, content: &str, updated_at: i64) -> Document {
    Document {
        id: id.to_string(),
        notebook_id: "default".to_string(),
        folder_id: None,
        title: title.to_string(),
        content: content.to_string(),
        is_favorite: false,
        sort_order: 0,
        created_at: 1,
        updated_at,
        owner_id: "u-1".into(),
    }
}

fn store_with(docs: Vec<Document>) -> NoteStore {
    let mut store = NoteStore::bootstrap();
    store.documents = docs;
    store
}

fn as_value(store: &NoteStore) -> Value {
    serde_json::to_value(store).unwrap()
}

fn title_of(store: &NoteStore, id: &str) -> Option<String> {
    store
        .documents
        .iter()
        .find(|d| d.id == id)
        .map(|d| d.title.clone())
}

fn content_of(store: &NoteStore, id: &str) -> Option<String> {
    store
        .documents
        .iter()
        .find(|d| d.id == id)
        .map(|d| d.content.clone())
}

// ---------- 字段级合并 ----------

#[test]
fn field_level_merge_keeps_both_sides() {
    // 基准：标题 + 正文都是旧值
    let base = store_with(vec![doc("d1", "旧标题", "旧正文", 100)]);
    // 本地只改正文
    let local = store_with(vec![doc("d1", "旧标题", "本地新正文", 200)]);
    // 磁盘只改标题
    let disk = store_with(vec![doc("d1", "磁盘新标题", "旧正文", 150)]);

    let (merged, report): (NoteStore, crate::merge::MergeReport) =
        crate::merge::merge_stores(&as_value(&base), &as_value(&local), &as_value(&disk))
            .unwrap();

    assert_eq!(title_of(&merged, "d1").as_deref(), Some("磁盘新标题"));
    assert_eq!(content_of(&merged, "d1").as_deref(), Some("本地新正文"));
    assert!(report.conflicts.is_empty(), "两边改的是不同字段，不该有冲突");
}

// ---------- 冲突裁决 ----------

#[test]
fn conflicting_field_takes_later_updated_at() {
    let base = store_with(vec![doc("d1", "旧", "正文", 100)]);
    let local = store_with(vec![doc("d1", "本地改的", "正文", 200)]);
    let disk = store_with(vec![doc("d1", "磁盘改的", "正文", 300)]);

    let (merged, report): (NoteStore, crate::merge::MergeReport) =
        crate::merge::merge_stores(&as_value(&base), &as_value(&local), &as_value(&disk))
            .unwrap();

    assert_eq!(
        title_of(&merged, "d1").as_deref(),
        Some("磁盘改的"),
        "磁盘侧 updated_at 更晚，应取胜"
    );
    assert_eq!(report.conflicts.len(), 1);
    let c = &report.conflicts[0];
    assert_eq!(c.collection, "documents");
    assert_eq!(c.id, "d1");
    assert_eq!(c.field, "title");
}

#[test]
fn local_wins_when_local_is_newer() {
    let base = store_with(vec![doc("d1", "旧", "正文", 100)]);
    let local = store_with(vec![doc("d1", "本地改的", "正文", 900)]);
    let disk = store_with(vec![doc("d1", "磁盘改的", "正文", 300)]);

    let (merged, report): (NoteStore, crate::merge::MergeReport) =
        crate::merge::merge_stores(&as_value(&base), &as_value(&local), &as_value(&disk))
            .unwrap();

    assert_eq!(title_of(&merged, "d1").as_deref(), Some("本地改的"));
    assert_eq!(report.conflicts.len(), 1);
}

// ---------- 删除 ----------

#[test]
fn remote_delete_wins_over_local_edit() {
    let base = store_with(vec![doc("d1", "标题", "正文", 100), doc("d2", "留着", "", 100)]);
    // 本地改了 d1
    let local = store_with(vec![
        doc("d1", "标题", "本地刚写的内容", 200),
        doc("d2", "留着", "", 100),
    ]);
    // 磁盘把 d1 删了
    let disk = store_with(vec![doc("d2", "留着", "", 100)]);

    let (merged, report): (NoteStore, crate::merge::MergeReport) =
        crate::merge::merge_stores(&as_value(&base), &as_value(&local), &as_value(&disk))
            .unwrap();

    assert!(
        title_of(&merged, "d1").is_none(),
        "删除优先：磁盘删掉的记录不该被本地的修改复活"
    );
    assert!(title_of(&merged, "d2").is_some());
    assert_eq!(report.removed, 1);
    assert_eq!(report.conflicts.len(), 1, "删除撞上修改，要记一条冲突");
    assert_eq!(report.conflicts[0].id, "d1");
}

#[test]
fn local_delete_wins_over_remote_edit() {
    let base = store_with(vec![doc("d1", "标题", "正文", 100)]);
    let local = store_with(vec![]);
    let disk = store_with(vec![doc("d1", "磁盘改了", "正文", 200)]);

    let (merged, report): (NoteStore, crate::merge::MergeReport) =
        crate::merge::merge_stores(&as_value(&base), &as_value(&local), &as_value(&disk))
            .unwrap();

    assert!(merged.documents.is_empty(), "本地删除优先，磁盘的修改不复活它");
    assert_eq!(report.conflicts.len(), 1);
}

// ---------- 新增 ----------

#[test]
fn both_sides_additions_survive() {
    let base = store_with(vec![]);
    let local = store_with(vec![doc("l1", "本地加的", "", 200)]);
    let disk = store_with(vec![doc("r1", "磁盘加的", "", 200)]);

    let (merged, report): (NoteStore, crate::merge::MergeReport) =
        crate::merge::merge_stores(&as_value(&base), &as_value(&local), &as_value(&disk))
            .unwrap();

    assert!(title_of(&merged, "l1").is_some());
    assert!(title_of(&merged, "r1").is_some(), "对方新增的记录必须并进来");
    assert_eq!(report.added, 1);
    assert!(report.conflicts.is_empty());
}

// ---------- 端到端：两个实例交替写 ----------

#[test]
fn two_instances_do_not_overwrite_each_other() {
    let path = temp_path("two_writers");

    // 两个实例都从「磁盘上还没有文件」的状态打开，各持一份独立内存快照。
    let mut a = NoteCore::open(&path).unwrap();
    let mut b = NoteCore::open(&path).unwrap();
    let nb = a.notebooks()[0].id.clone();

    a.create_document(&nb, "A 写的".into(), "正文".into(), None)
        .unwrap();
    // b 完全不知道 A 刚写过；这里如果直接覆盖，A 的笔记就没了。
    b.create_document(&nb, "B 写的".into(), "正文".into(), None)
        .unwrap();

    let report = b.last_merge_report();
    assert_eq!(report.added, 1, "B 落盘时应当把 A 的记录合并进来");

    let reloaded = NoteCore::open(&path).unwrap();
    let titles: Vec<String> = reloaded
        .documents_in_folder(&nb, None)
        .into_iter()
        .map(|d| d.title)
        .collect();
    assert_eq!(titles.len(), 2, "两条笔记都在：{titles:?}");
    assert!(titles.iter().any(|t| t.contains("A 写的")));
    assert!(titles.iter().any(|t| t.contains("B 写的")));

    // 合并结果也回写到了 B 的内存视图里
    assert_eq!(b.documents_in_folder(&nb, None).len(), 2);
    let _ = std::fs::remove_file(&path);
}

/// CI 第二次红的根因：两个实例在同一毫秒各建一条，**id 撞了**。
///
/// `next_id` 原来是 `{毫秒}_{本实例的 next_seq}`：两个实例从同一份文件读到同一个
/// `next_seq`，同一毫秒各建一条 → id 逐字相同 → 合并把它们当成**同一条记录**
/// （`lmap.contains_key(id)` 命中 → 磁盘那条被 `continue` 跳过，`report.added = 0`），
/// 于是一条静默覆盖另一条 —— 正是合并层要防的事故，却由 id 生成引入。
///
/// 本机两次写盘差 1 ms 所以这条路径从来没被走到。这里把时钟冻住，
/// 「同一毫秒」在任何机器上都成立，且不依赖跑得多快。
#[test]
fn two_instances_creating_in_the_same_millisecond_do_not_collide() {
    let path = temp_path("same_ms");
    let (id_a, id_b, added, titles) = crate::store::with_frozen_now(1_764_460_000_000, || {
        let mut a = NoteCore::open(&path).unwrap();
        let nb = a.notebooks()[0].id.clone();
        // b 在 A 写之前就打开了：它的内存快照里没有 A 那条
        let mut b = NoteCore::open(&path).unwrap();

        let da = a
            .create_document(&nb, "A 写的".into(), "正文".into(), None)
            .unwrap();
        let db = b
            .create_document(&nb, "B 写的".into(), "正文".into(), None)
            .unwrap();
        let added = b.last_merge_report().added;

        let reloaded = NoteCore::open(&path).unwrap();
        let titles: Vec<String> = reloaded
            .documents_in_folder(&nb, None)
            .into_iter()
            .map(|d| d.title)
            .collect();
        (da.id, db.id, added, titles)
    });

    assert_ne!(id_a, id_b, "同一毫秒建的两条不能拿到同一个 id");
    assert_eq!(added, 1, "B 落盘时应当把 A 的记录合并进来");
    assert_eq!(titles.len(), 2, "两条笔记都得在：{titles:?}");
    let _ = std::fs::remove_file(&path);
}

// ---------- 只读刷新 ----------

#[test]
fn refresh_picks_up_external_write() {
    let path = temp_path("refresh");
    let mut a = NoteCore::open(&path).unwrap();
    let nb = a.notebooks()[0].id.clone();

    // b 是「桌面端常驻进程」，打开之后一直没动
    let mut b = NoteCore::open(&path).unwrap();
    assert!(b.documents_in_folder(&nb, None).is_empty());

    a.create_document(&nb, "外面写的".into(), "正文".into(), None)
        .unwrap();
    a.create_document(&nb, "第二篇".into(), "正文".into(), None)
        .unwrap();

    assert!(b.refresh().unwrap(), "磁盘变了，refresh 应报告重载");
    assert_eq!(b.documents_in_folder(&nb, None).len(), 2);
    assert!(!b.refresh().unwrap(), "没有新改动时不该反复重载");

    let _ = std::fs::remove_file(&path);
}

#[test]
fn stale_instance_does_not_resurrect_deleted_document() {
    let path = temp_path("resurrect");

    let mut a = NoteCore::open(&path).unwrap();
    let nb = a.notebooks()[0].id.clone();
    let d = a
        .create_document(&nb, "会被删的".into(), "正文".into(), None)
        .unwrap();

    // b 在删除之前打开，手里还拿着这条记录
    let mut b = NoteCore::open(&path).unwrap();
    assert_eq!(b.documents_in_folder(&nb, None).len(), 1);

    a.delete_document(&d.id).unwrap();

    // b 随便写点别的东西，落盘时应当发现「这条已经被删了」，而不是把它写回去
    b.create_document(&nb, "B 新加的".into(), "正文".into(), None)
        .unwrap();

    let reloaded = NoteCore::open(&path).unwrap();
    let titles: Vec<String> = reloaded
        .documents_in_folder(&nb, None)
        .into_iter()
        .map(|d| d.title)
        .collect();
    assert_eq!(titles, vec!["B 新加的".to_string()]);
    assert_eq!(b.documents_in_folder(&nb, None).len(), 1, "B 的内存视图也要同步");
    let _ = std::fs::remove_file(&path);
}

// ---------- 锁 ----------

#[test]
fn lock_is_released_after_save() {
    let path = temp_path("lock_release");
    let mut core = NoteCore::open(&path).unwrap();
    core.save().unwrap();
    assert!(
        !path.with_extension("lock").exists(),
        "写完必须把锁删掉，否则下次写入会一直等"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn second_writer_times_out_instead_of_hanging() {
    let path = temp_path("lock_timeout");
    let core = NoteCore::open(&path).unwrap();
    let _held = persist::WriteLock::acquire(&path).unwrap();
    // 同一线程再抢一次：应当等到超时后报错，而不是死等
    let err = persist::WriteLock::acquire(&path).expect_err("锁被占用时应报错");
    let msg = err.to_string();
    assert!(msg.contains("正在写入"), "错误信息要能看懂：{msg}");
    drop(_held);
    let _ = std::fs::remove_file(&path);
    drop(core);
}
