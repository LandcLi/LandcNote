//! FFI 层测试：不经过 Dart，直接调 `NoteApp`，验证薄壳没有把 core 的语义搞坏。
//!
//! 这一层最容易出的错是「加锁顺序 / DTO 映射 / 错误串格式」，
//! 用 Rust 测试覆盖比在模拟器上点界面快得多。

use note_ffi::api::note::{NoteApp, PriorityDto, SearchKindDto};

fn temp_db(name: &str) -> String {
    let mut p = std::env::temp_dir();
    p.push(format!("landcnote_ffi_{}_{}.json", name, std::process::id()));
    // 一并清掉旁路文件：写盘是「写 .tmp 再 rename」，进程被中断会留下 `.tmp`，
    // 打开时可能被当成待恢复内容 —— 表现是「新库不是空的」。
    // 这一条是 2026-11-29 全量跑时三条 FFI 用例红过一次、单跑与重跑都不复现
    // 之后加的：pid 会被复用，上一轮的残留就可能落到这一轮头上。
    for suffix in ["", ".bak", ".tmp"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", p.display()));
    }
    p.display().to_string()
}

#[test]
fn open_creates_default_notebook() {
    let app = NoteApp::open(temp_db("open")).unwrap();
    let notebooks = app.notebooks();
    assert_eq!(notebooks.len(), 1);
    assert_eq!(notebooks[0].name, "默认笔记本");
}

#[test]
fn create_document_returns_dto_with_preview() {
    let app = NoteApp::open(temp_db("doc")).unwrap();
    let nb = app.create_notebook("工作".into(), None).unwrap();
    let doc = app
        .create_document(nb.id.clone(), "会议".into(), "<p>第一段</p><p>第二段</p>".into(), None)
        .unwrap();

    assert_eq!(doc.notebook_id, nb.id);
    assert_eq!(doc.preview, "第一段 第二段");
    assert!(!doc.is_favorite);
}

#[test]
fn folder_depth_limit_propagates_to_ffi_error() {
    let app = NoteApp::open(temp_db("depth")).unwrap();
    let nb = app.create_notebook("工作".into(), None).unwrap();
    let f1 = app.create_folder(nb.id.clone(), "一".into(), None).unwrap();
    let f2 = app.create_folder(nb.id.clone(), "二".into(), Some(f1.id.clone())).unwrap();
    let f3 = app.create_folder(nb.id.clone(), "三".into(), Some(f2.id.clone())).unwrap();
    assert_eq!(app.folder_depth(f3.id.clone()), 3);

    let err = app
        .create_folder(nb.id.clone(), "四".into(), Some(f3.id))
        .expect_err("第四层应被拒绝");
    assert!(err.contains("最大层级"), "错误串应可读，实际：{err}");
}

#[test]
fn snapshot_reflects_writes() {
    let app = NoteApp::open(temp_db("snapshot")).unwrap();
    let before = app.snapshot();
    assert_eq!(before.documents.len(), 0);

    let nb = app.notebooks()[0].clone();
    app.create_document(nb.id, "标题".into(), "正文".into(), None).unwrap();

    let after = app.snapshot();
    assert_eq!(after.documents.len(), 1);
    assert_eq!(after.notebooks.len(), 1);
}

#[test]
fn search_is_sync_and_filtered() {
    let app = NoteApp::open(temp_db("search")).unwrap();
    let nb = app.notebooks()[0].clone();
    app.create_document(nb.id.clone(), "周报".into(), "本周进度".into(), None).unwrap();
    app.create_task(None, "写周报".into(), String::new(), PriorityDto::High, None, None, None)
        .unwrap();

    let all = app.search("周报".into(), None);
    assert_eq!(all.len(), 2);
    assert!(all.iter().any(|h| h.kind == SearchKindDto::Task));

    let scoped = app.search("周报".into(), Some(nb.id));
    assert_eq!(scoped.len(), 1);
    assert_eq!(scoped[0].kind, SearchKindDto::Document);
}

#[test]
fn toggle_favorite_and_content_update() {
    let app = NoteApp::open(temp_db("toggle")).unwrap();
    let nb = app.notebooks()[0].clone();
    let doc = app.create_document(nb.id, String::new(), String::new(), None).unwrap();

    let fav = app.toggle_favorite(doc.id.clone()).unwrap();
    assert!(fav.is_favorite);

    let updated = app
        .update_document_content(doc.id.clone(), "<p>自动标题</p>".into())
        .unwrap();
    assert_eq!(updated.title, "自动标题");
}

#[test]
fn data_persists_across_reopen() {
    let path = temp_db("persist");
    let doc_id = {
        let app = NoteApp::open(path.clone()).unwrap();
        let nb = app.notebooks()[0].clone();
        app.create_document(nb.id, "留存".into(), "内容".into(), None).unwrap().id
    };

    let reopened = NoteApp::open(path).unwrap();
    assert_eq!(reopened.stats().documents, 1);
    assert!(reopened.document(doc_id).is_some());
}
