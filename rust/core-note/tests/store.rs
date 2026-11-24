use core_note::{persist, NoteCore, NoteStore, TaskPriority};

fn temp_path(name: &str) -> std::path::PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("landcnote_test_{}_{}.json", name, std::process::id()));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("json.bak"));
    p
}

#[test]
fn bootstrap_creates_default_notebook() {
    let store = NoteStore::bootstrap();
    assert_eq!(store.notebooks.len(), 1);
    assert_eq!(store.notebooks[0].id, "default");
}

#[test]
fn folder_depth_is_limited() {
    let mut core = NoteCore::open(temp_path("depth")).unwrap();
    let nb = core.create_notebook("工作".into(), None).unwrap();

    let f1 = core.create_folder(&nb.id, "第一层".into(), None).unwrap();
    let f2 = core.create_folder(&nb.id, "第二层".into(), Some(f1.id.clone())).unwrap();
    let f3 = core
        .create_folder(&nb.id, "第三层".into(), Some(f2.id.clone()))
        .unwrap();

    assert_eq!(core.folder_depth(&f3.id), 3);

    // 第四层必须被拒绝，且错误信息可读
    let err = core
        .create_folder(&nb.id, "第四层".into(), Some(f3.id.clone()))
        .expect_err("超过层级上限应报错");
    assert!(err.to_string().contains("最大层级"), "实际错误：{err}");
}

#[test]
fn delete_notebook_cascades() {
    let mut core = NoteCore::open(temp_path("cascade")).unwrap();
    let nb = core.create_notebook("临时".into(), None).unwrap();
    let folder = core.create_folder(&nb.id, "夹子".into(), None).unwrap();
    core.create_document(&nb.id, "文档".into(), "内容".into(), Some(folder.id.clone()))
        .unwrap();

    core.delete_notebook(&nb.id).unwrap();
    let stats = core.stats();
    assert_eq!(stats.folders, 0, "文件夹应被级联清理");
    assert_eq!(stats.documents, 0, "文档应被级联清理");
}

#[test]
fn delete_folder_non_recursive_keeps_documents() {
    let mut core = NoteCore::open(temp_path("nonrec")).unwrap();
    let nb = core.create_notebook("工作".into(), None).unwrap();
    let parent = core.create_folder(&nb.id, "父".into(), None).unwrap();
    let child = core
        .create_folder(&nb.id, "子".into(), Some(parent.id.clone()))
        .unwrap();
    let doc = core
        .create_document(&nb.id, "笔记".into(), "正文".into(), Some(child.id.clone()))
        .unwrap();

    core.delete_folder(&parent.id, false).unwrap();

    // 子文件夹被上提到根、文档仍留在子文件夹里，数据不丢
    let roots = core.child_folders(&nb.id, None);
    assert_eq!(roots.len(), 1);
    assert_eq!(roots[0].id, child.id);
    let still_in_child = core.documents_in_folder(&nb.id, Some(child.id.clone()));
    assert_eq!(still_in_child.len(), 1);
    assert_eq!(still_in_child[0].id, doc.id);
}

#[test]
fn update_content_autofills_empty_title() {
    let mut core = NoteCore::open(temp_path("autotitle")).unwrap();
    let nb = core.create_notebook("工作".into(), None).unwrap();
    let doc = core.create_document(&nb.id, "".into(), "".into(), None).unwrap();
    let updated = core
        .update_document_content(&doc.id, "<p>会议纪要</p><p>细节</p>".into())
        .unwrap();
    assert_eq!(updated.title, "会议纪要");
    assert!(updated.preview(120).starts_with("会议纪要"));
}

#[test]
fn search_hits_title_and_body() {
    let mut core = NoteCore::open(temp_path("search")).unwrap();
    let nb = core.create_notebook("工作".into(), None).unwrap();
    core.create_document(&nb.id, "周报".into(), "<p>本周完成 Rust 核心</p>".into(), None)
        .unwrap();
    core.create_document(&nb.id, "购物".into(), "牛奶".into(), None).unwrap();
    core.create_task("写周报".into(), "".into(), TaskPriority::High, None, None)
        .unwrap();

    let hits = core.search("周报".into(), None);
    assert_eq!(hits.len(), 2, "文档标题 + 任务标题都应命中");
    let body_hits = core.search("rust".into(), None);
    assert_eq!(body_hits.len(), 1, "正文大小写不敏感命中");
    assert!(core.search("  ".into(), None).is_empty(), "空查询返回空");

    // 限定笔记本时，待办不计入
    let scoped = core.search("周报".into(), Some(nb.id.clone()));
    assert_eq!(scoped.len(), 1);
    assert!(matches!(
        scoped[0].kind,
        core_note::SearchKind::Document
    ));
}

#[test]
fn data_survives_reopen() {
    let path = temp_path("persist");
    let doc_id = {
        let mut core = NoteCore::open(&path).unwrap();
        let nb = core.create_notebook("工作".into(), None).unwrap();
        let doc = core
            .create_document(&nb.id, "标题".into(), "正文".into(), None)
            .unwrap();
        doc.id
    };
    assert!(path.exists(), "写操作后文件应已落盘");

    let reopened = NoteCore::open(&path).unwrap();
    let doc = reopened.document(&doc_id).expect("重新打开后文档应存在");
    assert_eq!(doc.title, "标题");
    assert_eq!(reopened.stats().documents, 1);
}

#[test]
fn broken_file_does_not_silently_wipe() {
    let path = temp_path("broken");
    std::fs::write(&path, "{ 这不是合法 JSON").unwrap();
    let err = NoteCore::open(&path).expect_err("坏文件应报错");
    assert!(err.to_string().contains("数据解析失败"), "实际：{err}");
    // 原始内容被另存为 .corrupt，供人工抢救
    let corrupt = path.with_extension("corrupt");
    assert!(corrupt.exists(), "坏文件应另存而非直接覆盖");
    let _ = std::fs::remove_file(corrupt);
}

#[test]
fn empty_parameter_is_rejected() {
    let mut core = NoteCore::open(temp_path("validate")).unwrap();
    assert!(core.create_notebook("   ".into(), None).is_err());
    let nb = core.create_notebook("工作".into(), None).unwrap();
    assert!(core.create_folder(&nb.id, "".into(), None).is_err());
    assert!(core.create_task("  ".into(), "".into(), TaskPriority::Normal, None, None).is_err());
}

#[test]
fn save_roundtrip_via_persist_layer() {
    let path = temp_path("roundtrip");
    let mut store = NoteStore::bootstrap();
    store.create_notebook("额外".into(), None).unwrap();
    persist::save(&path, &store).unwrap();
    let loaded = persist::load_or_bootstrap(&path).unwrap();
    assert_eq!(loaded.notebooks.len(), 2);
}
