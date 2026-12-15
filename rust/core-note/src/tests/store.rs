use crate::{persist, Document, NoteCore, NoteStore, TaskPriority};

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

/// 移动文档：同本文件夹可以、跨本文件夹必须拒（D136）。
///
/// 跨本原本能成功 —— 文档的 notebook_id 不变、folder_id 指到别本的文件夹，
/// 两个查询（documents_in_folder 要两列同时等）都不认它，列表里等于消失。
#[test]
fn move_document_rejects_foreign_folder_and_moves_within_notebook() {
    let mut core = NoteCore::open(temp_path("move")).unwrap();
    let a = core.create_notebook("A".into(), None).unwrap();
    let b = core.create_notebook("B".into(), None).unwrap();
    let fa = core.create_folder(&a.id, "A夹".into(), None).unwrap();
    let fb = core.create_folder(&b.id, "B夹".into(), None).unwrap();
    let doc = core
        .create_document(&a.id, "笔记".into(), "".into(), None)
        .unwrap();

    // 同本：进文件夹 → 夹里可见；回根 → 根可见
    let moved = core.move_document(&doc.id, Some(fa.id.clone())).unwrap();
    assert_eq!(moved.folder_id.as_deref(), Some(fa.id.as_str()));
    assert_eq!(
        core.documents_in_folder(&a.id, Some(fa.id.clone())).len(),
        1,
        "移进文件夹后在夹里可见"
    );
    let back = core.move_document(&doc.id, None).unwrap();
    assert_eq!(back.folder_id, None);
    assert_eq!(
        core.documents_in_folder(&a.id, None).len(),
        1,
        "移回根后在根列表可见"
    );

    // 跨本：拒，且不留下坏数据
    let err = core.move_document(&doc.id, Some(fb.id.clone())).unwrap_err();
    assert!(matches!(err, crate::CoreError::Invalid(_)), "跨本必须 Invalid：{err:?}");
    let still = core.document(&doc.id).unwrap();
    assert_eq!(still.folder_id, None, "被拒的移动不能改数据");
}

/// 跨本移动（D138）：改 notebook_id、**清 folder_id**（旧本的夹不能留）、目标本要存在。
#[test]
fn move_document_to_notebook_resets_folder_and_requires_target() {
    let mut core = NoteCore::open(temp_path("move_nb")).unwrap();
    let a = core.create_notebook("A".into(), None).unwrap();
    let b = core.create_notebook("B".into(), None).unwrap();
    let fa = core.create_folder(&a.id, "A夹".into(), None).unwrap();
    let doc = core
        .create_document(&a.id, "跨本".into(), "".into(), Some(fa.id.clone()))
        .unwrap();

    // 先在 A 的文件夹里 → 移到 B：进 B 的根、旧夹清掉
    let moved = core.move_document_to_notebook(&doc.id, &b.id).unwrap();
    assert_eq!(moved.notebook_id, b.id);
    assert_eq!(moved.folder_id, None, "跨本必须清 folder_id");
    assert_eq!(
        core.documents_in_folder(&b.id, None).len(),
        1,
        "在 B 根可见"
    );
    assert_eq!(
        core.documents_in_folder(&a.id, Some(fa.id.clone())).len(),
        0,
        "A 夹里不该有"
    );

    // 目标本不存在 → NotFound，且文档不动
    let err = core.move_document_to_notebook(&doc.id, "nope").unwrap_err();
    assert!(matches!(err, crate::CoreError::NotFound(_)), "目标本不存在：{err:?}");
    assert_eq!(core.document(&doc.id).unwrap().notebook_id, b.id);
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
    core.create_task(None, "写周报".into(), "".into(), TaskPriority::High, None, None, None)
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
        crate::SearchKind::Document
    ));
}

/// 造一个指定 updated_at 的文档，用来精确控制排序输入。
fn doc_with(id: &str, title: &str, updated_at: i64, is_favorite: bool) -> Document {
    Document {
        id: id.to_string(),
        notebook_id: "nb_default".to_string(),
        folder_id: None,
        title: title.to_string(),
        content: String::new(),
        is_favorite,
        sort_order: 0,
        created_at: 1,
        updated_at,
        owner_id: "u-1".into(),
    }
}

/// 判据 V06：收藏要生效、最近文档要出现该笔记。
///
/// 此前 `recent_documents` 与 `favorites` **零覆盖** —— 它们只有「按 updated_at
/// 倒序 + take(limit)」两行，看着不会错，但排序方向反了、limit 没截断，
/// 都只会表现为「最近文档列表看着怪」，不会报错。
#[test]
fn recent_documents_and_favorites_order_by_updated_at_desc() {
    let path = temp_path("recent_order");
    let mut store = NoteStore::bootstrap();
    // 故意不按时间顺序放入，证明排序真的在看 updated_at 而不是插入序
    store.documents = vec![
        doc_with("d_old", "旧", 1_000, true),
        doc_with("d_new", "新", 3_000, true),
        doc_with("d_mid", "中", 2_000, false),
    ];
    persist::save(&path, &store).unwrap();

    let core = NoteCore::open(&path).unwrap();
    let recent = core.recent_documents(10);
    let ids: Vec<&str> = recent.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(ids, vec!["d_new", "d_mid", "d_old"], "按 updated_at 倒序");

    // limit 必须真的截断：判据里 UI 只取前 5 条
    let top1 = core.recent_documents(1);
    assert_eq!(top1.len(), 1, "limit 要生效");
    assert_eq!(top1[0].id, "d_new");

    let favorite_docs = core.favorites();
    let favs: Vec<&str> = favorite_docs.iter().map(|d| d.id.as_str()).collect();
    assert_eq!(favs, vec!["d_new", "d_old"], "只含收藏项，且同样倒序");

    let _ = std::fs::remove_file(&path);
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
    assert!(core
        .create_task(None, "  ".into(), "".into(), TaskPriority::Normal, None, None, None)
        .is_err());
}

#[test]
fn save_roundtrip_via_persist_layer() {
    let path = temp_path("roundtrip");
    let mut store = NoteStore::bootstrap();
    store.create_notebook("额外".into(), None).unwrap();
    persist::save(&path, &store).unwrap();
    let loaded = persist::load_or_bootstrap::<NoteStore>(&path).unwrap();
    assert_eq!(loaded.notebooks.len(), 2);
}

// ---------- 数据不丢失：截断/缺失 时的恢复 ----------

fn store_with_extra(name: &str) -> NoteStore {
    let mut store = NoteStore::bootstrap();
    store.create_notebook(name.into(), None).unwrap();
    store
}

/// 与 persist 内部的 backup_path 保持一致的命名规则（`<文件名>.bak`）
fn backup_of(path: &std::path::Path) -> std::path::PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bak");
    path.with_file_name(name)
}

#[test]
fn empty_main_file_recovers_from_backup() {
    let path = temp_path("empty_recover");
    let store = store_with_extra("工作");
    persist::save(&path, &store).unwrap();
    persist::save(&path, &store).unwrap(); // 第二次落盘才产生 .bak

    // 模拟写入中断：主文件被截成 0 字节
    std::fs::write(&path, b"").unwrap();

    let loaded = persist::load_or_bootstrap::<NoteStore>(&path).unwrap();
    assert_eq!(
        loaded.notebooks.len(),
        2,
        "空主文件应从 .bak 恢复，绝不能返回空库"
    );
    assert!(
        std::fs::metadata(&path).unwrap().len() > 0,
        "恢复后主文件应被重新写出"
    );
}

#[test]
fn empty_main_file_without_backup_errors_instead_of_wiping() {
    let path = temp_path("empty_nobak");
    std::fs::write(&path, b"").unwrap();

    let err = persist::load_or_bootstrap::<NoteStore>(&path).expect_err("空文件且无备份时应报错");
    assert!(err.to_string().contains("为空"), "实际：{err}");

    let corrupt = path.with_extension("corrupt");
    assert!(corrupt.exists(), "空文件应另存为 .corrupt 供排查");
    let _ = std::fs::remove_file(corrupt);
}

#[test]
fn missing_main_file_recovers_from_backup() {
    let path = temp_path("missing_main");
    let store = store_with_extra("工作");
    persist::save(&path, &store).unwrap();
    persist::save(&path, &store).unwrap();

    // 模拟「旧文件已改名成 .bak，新文件还没就位」时进程被杀
    std::fs::remove_file(&path).unwrap();

    let loaded = persist::load_or_bootstrap::<NoteStore>(&path).unwrap();
    assert_eq!(loaded.notebooks.len(), 2, "主文件缺失时应从 .bak 恢复");
    assert!(path.exists(), "恢复后主文件应重新出现");
}

#[test]
fn empty_main_file_does_not_poison_backup() {
    let path = temp_path("poison");
    let store = store_with_extra("工作");
    persist::save(&path, &store).unwrap();
    persist::save(&path, &store).unwrap();
    let backup = backup_of(&path);
    let valid_backup_len = std::fs::metadata(&backup).map(|m| m.len()).unwrap_or(0);

    // 主文件被截空后仍有代码路径会调 save（例如用户强行新建）
    std::fs::write(&path, b"").unwrap();
    let fresh = NoteStore::bootstrap();
    persist::save(&path, &fresh).unwrap();

    let after = std::fs::metadata(&backup).map(|m| m.len()).unwrap_or(0);
    assert_eq!(
        after, valid_backup_len,
        "空的主文件不能覆盖掉还有效的备份"
    );
    assert_eq!(persist::load_or_bootstrap::<NoteStore>(&backup).unwrap().notebooks.len(), 2);
}

// ---------- 断电的四种真实形态 ----------
//
// 上面三条覆盖的是「空文件」「非法字符串」「主文件缺失」。真实断电最常见的形态
// 是**半截 JSON** 与**残留临时文件**，这两种此前没有断言 —— 都是靠读代码推断
// 「应该会走 .corrupt 分支」，而推断不是验证。

#[test]
fn truncated_main_file_recovers_from_backup() {
    let path = temp_path("truncated");
    let store = store_with_extra("工作");
    persist::save(&path, &store).unwrap();
    persist::save(&path, &store).unwrap(); // 第二次才产生 .bak

    // 断电在写到一半：不是 0 字节，是「前一半」
    let full = std::fs::read_to_string(&path).unwrap();
    assert!(full.len() > 40, "前提：完整文件得长到可以截半");
    std::fs::write(&path, &full[..full.len() / 2]).unwrap();

    let loaded = persist::load_or_bootstrap::<NoteStore>(&path).unwrap();
    assert_eq!(loaded.notebooks.len(), 2, "半截文件应从 .bak 恢复，不能当空库");
}

#[test]
fn leftover_tmp_does_not_break_open_nor_next_save() {
    let path = temp_path("leftover_tmp");
    let store = store_with_extra("工作");
    persist::save(&path, &store).unwrap();

    // 断电在「写完 tmp、还没 rename」之间，磁盘上就留着一个半成品
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, "{\"half\": tru").unwrap();

    let mut loaded = persist::load_or_bootstrap::<NoteStore>(&path).unwrap();
    assert_eq!(loaded.notebooks.len(), 2, "残留 .tmp 不参与加载 —— 它是未完成品");

    // 下一次写入要能覆盖它，而不是被它挡住（create 会截断同名文件）
    loaded.create_notebook("之后".into(), None).unwrap();
    persist::save(&path, &loaded).unwrap();
    assert!(!tmp.exists(), "成功写入后不应留下 .tmp");
}

#[test]
fn successful_save_leaves_no_temp_file() {
    let path = temp_path("no_tmp");
    persist::save(&path, &store_with_extra("工作")).unwrap();
    assert!(path.exists(), "写完主文件应在");
    assert!(
        !path.with_extension("json.tmp").exists(),
        "写完还留着 .tmp，说明 rename 没执行 —— 下次读会看到一个比主文件新的半成品"
    );
}

#[test]
fn backup_holds_the_previous_version_not_an_older_one() {
    // 备份轮换若退化成「第一次写了之后就再也不更新」，恢复出来的会是过期数据 ——
    // 这比没有备份更危险：它看起来像恢复成功了。
    //
    // **必须存三次**才验得出来：只存两次的话，「每次都轮换」与「只备份第一次」
    // 得到的 .bak 是同一份内容，测试会绿。这个断言是变异验证改出来的。
    let path = temp_path("bak_rotation");
    let mut store = NoteStore::bootstrap();
    for name in ["第一版", "第二版", "第三版"] {
        store.create_notebook(name.into(), None).unwrap();
        persist::save(&path, &store).unwrap();
    }

    let bak = persist::load_or_bootstrap::<NoteStore>(&backup_of(&path)).unwrap();
    let bak_names: Vec<&str> = bak.notebooks.iter().map(|n| n.name.as_str()).collect();
    assert!(bak_names.contains(&"第二版"), ".bak 应恰好是上一版，实际：{bak_names:?}");
    assert!(
        !bak_names.contains(&"第三版"),
        ".bak 里出现了最新版，说明主文件没换过去、备份被写成了新内容：{bak_names:?}"
    );
    // 注意不能断言「不含第一版」：store 是累积的，第二次的主文件本来就含第一版。

    let main = persist::load_or_bootstrap::<NoteStore>(&path).unwrap();
    let main_names: Vec<&str> = main.notebooks.iter().map(|n| n.name.as_str()).collect();
    assert!(main_names.contains(&"第三版"), "主文件应是最新版，实际：{main_names:?}");
}

#[test]
fn failed_write_keeps_existing_data_intact() {
    // 磁盘满走的就是这条路径：临时文件写不进去。
    // 真造 ENOSPC 需要 root 挂一个 1MB 的 tmpfs（只能在 CI 的 Linux 上做），
    // 但「写临时文件失败」这个**后果**在本机能造得很干净：
    // 把 tmp 的位置占成一个目录，File::create 必然失败。
    //
    // 要验的不是错误码，是**失败之后已有数据还在不在**。磁盘满最坏的后果
    // 不是「这次没存上」，是「把上一次的也弄丢了」。
    let path = temp_path("write_fail");
    let store = store_with_extra("工作");
    persist::save(&path, &store).unwrap();
    persist::save(&path, &store).unwrap(); // 产生 .bak

    // 断言用**字节**而不是「能不能加载出 2 个 notebook」：
    // 后者太松 —— 主文件被截断后还能从 .bak 恢复，一样是 2 个，
    // 测试会绿。而要防的正是「失败的写动到了已有文件」。
    let main_before = std::fs::read(&path).unwrap();
    let bak_before = std::fs::read(backup_of(&path)).unwrap();

    let tmp = path.with_extension("json.tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let err = persist::save(&path, &NoteStore::bootstrap());
    assert!(err.is_err(), "临时文件写不进去必须报错，不能悄悄成功");

    assert_eq!(std::fs::read(&path).unwrap(), main_before, "写失败后主文件不该被改动一个字节");
    assert_eq!(
        std::fs::read(backup_of(&path)).unwrap(),
        bak_before,
        "写失败后备份不该被改动"
    );

    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn failed_backup_rotation_keeps_the_old_backup() {
    // 防的是「删得掉、建不出来」这个组合：旧备份被删掉，新备份没建成，
    // 于是那次保存之后 `.bak` 直接消失 —— 正好是磁盘满的时候最需要它。
    //
    // 真 ENOSPC 本机造不了（要管理员挂小 VHD），但「新备份建不出来」这个
    // **后果**造得很干净：把轮换中转位 `<文件名>.bak.tmp` 占成一个目录，
    // 硬链接与复制都会失败。造出来的失败与磁盘满同后果。
    //
    // 旧写法（先 remove 再建）在这条测试下会红：它删得掉旧备份，然后把
    // 新主文件硬链接成 `.bak`，于是 `.bak` 从「第 1 版」变成「第 2 版」。
    //
    // **每一版的内容必须不同**，否则 `.bak` 变了也看不出来 —— 这条是变异
    // 验证逼出来的：第一版测试三次保存的都是同一个 store 对象，内容一样，
    // 把实现换回旧语义照样绿。
    let path = temp_path("bak_rotation_fail");
    let mut store = store_with_extra("工作");
    persist::save(&path, &store).unwrap(); // 主文件 = 第 1 版

    store.create_notebook("第二版".into(), None).unwrap();
    persist::save(&path, &store).unwrap(); // 主文件 = 第 2 版，`.bak` = 第 1 版

    let bak = backup_of(&path);
    let bak_before = std::fs::read(&bak).unwrap();

    let mut staging_name = bak.file_name().unwrap_or_default().to_os_string();
    staging_name.push(".tmp");
    let staging = bak.with_file_name(staging_name);
    std::fs::create_dir_all(&staging).unwrap();

    // 备份是尽力而为：建不出来也不能连累这次写入
    store.create_notebook("第三版".into(), None).unwrap();
    persist::save(&path, &store).unwrap();
    let main_after = persist::load_or_bootstrap::<NoteStore>(&path).unwrap();
    assert_eq!(
        main_after.notebooks.len(),
        4,
        "备份失败不该影响主文件写入（底层 1 + 工作 + 第二版 + 第三版）"
    );

    assert_eq!(
        std::fs::read(&bak).unwrap(),
        bak_before,
        "新备份建不出来时旧 .bak 必须原样留着；这里变了说明是先删旧的再建新的"
    );

    std::fs::remove_dir_all(&staging).unwrap();
}

// ---------- v2：任务清单 ----------

#[test]
fn bootstrap_creates_default_task_list() {
    let store = NoteStore::bootstrap();
    assert_eq!(store.task_lists.len(), 1);
    assert!(store.task_lists[0].is_default);
    assert_eq!(store.task_lists[0].id, "default");
}

#[test]
fn task_without_list_falls_into_default() {
    let mut core = NoteCore::open(temp_path("task_default_list")).unwrap();
    let t = core
        .create_task(None, "买菜".into(), "".into(), TaskPriority::None, None, None, None)
        .unwrap();
    assert_eq!(t.list_id, "default");
    assert_eq!(core.tasks(Some("default".into()), None).len(), 1);
    assert_eq!(core.tasks(None, None).len(), 1, "不限定清单时应看到全部任务");
}

#[test]
fn unknown_list_id_is_rejected() {
    let mut core = NoteCore::open(temp_path("task_bad_list")).unwrap();
    let err = core
        .create_task(
            Some("不存在的清单".into()),
            "任务".into(),
            "".into(),
            TaskPriority::None,
            None,
            None,
            None,
        )
        .unwrap_err();
    assert!(err.to_string().contains("任务清单"));
}

#[test]
fn delete_task_list_cascades_tasks() {
    let mut core = NoteCore::open(temp_path("list_cascade")).unwrap();
    let list = core.create_task_list("工作".into(), None).unwrap();
    let parent = core
        .create_task(Some(list.id.clone()), "父".into(), "".into(), TaskPriority::None, None, None, None)
        .unwrap();
    core.create_task(
        Some(list.id.clone()),
        "子".into(),
        "".into(),
        TaskPriority::None,
        None,
        None,
        Some(parent.id.clone()),
    )
    .unwrap();

    core.delete_task_list(&list.id).unwrap();
    assert!(core.tasks(None, None).is_empty(), "清单下的父子任务应一并删除");
    assert!(core.task_list(&list.id).is_none());
    assert_eq!(core.task_lists().len(), 1, "删光后应重建默认清单");
}

#[test]
fn task_depth_is_limited() {
    let mut core = NoteCore::open(temp_path("task_depth")).unwrap();
    let mut parent = core
        .create_task(None, "第1层".into(), "".into(), TaskPriority::None, None, None, None)
        .unwrap();
    for level in 2..=3 {
        parent = core
            .create_task(
                None,
                format!("第{level}层"),
                "".into(),
                TaskPriority::None,
                None,
                None,
                Some(parent.id.clone()),
            )
            .unwrap();
    }
    let too_deep = core.create_task(
        None,
        "第4层".into(),
        "".into(),
        TaskPriority::None,
        None,
        None,
        Some(parent.id.clone()),
    );
    assert!(too_deep.is_err(), "超过 3 层应被拒绝");
}

#[test]
fn completing_task_records_timestamp() {
    let mut core = NoteCore::open(temp_path("task_done_at")).unwrap();
    let t = core
        .create_task(None, "任务".into(), "".into(), TaskPriority::None, None, None, None)
        .unwrap();
    assert!(t.completed_at.is_none());
    let done = core.set_task_done(&t.id, true).unwrap();
    assert!(done.completed_at.is_some(), "完成时应写入完成时间");
    let undone = core.set_task_done(&t.id, false).unwrap();
    assert!(undone.completed_at.is_none(), "取消完成时应清空完成时间");
}

/// 关键回归：v1 文件没有 task_lists、任务没有 list_id，
/// 加载后必须自动补齐并保留全部数据，不能丢任务。
#[test]
fn legacy_v1_data_is_migrated() {
    let path = temp_path("legacy_v1");
    let raw = r##"{
  "schema_version": 1,
  "notebooks": [{"id":"default","name":"默认笔记本","color":"#2196F3","parent_id":null,"sort_order":0,"is_expanded":true,"created_at":1,"updated_at":1}],
  "folders": [],
  "documents": [],
  "tasks": [{"id":"tk_1","title":"旧任务","note":"","done":false,"priority":"Normal","due_at":null,"parent_id":null,"sort_order":0,"created_at":1,"updated_at":1}]
}"##;
    std::fs::write(&path, raw).unwrap();

    let core = NoteCore::open(&path).unwrap();
    assert_eq!(core.task_lists().len(), 1, "应自动补出默认清单");
    let tasks = core.tasks(None, None);
    assert_eq!(tasks.len(), 1, "旧任务不能丢失");
    assert_eq!(tasks[0].list_id, "default", "旧任务应迁入默认清单");
    assert!(tasks[0].completed_at.is_none());
    // 断言「升到当前版本」而不是写死 2：写死的话每次升版都要改此处，
    // 而漏改的表现是「升级逻辑坏了」与「断言过期了」分不开。
    assert_eq!(core.store().schema_version, crate::model::SCHEMA_VERSION, "版本号应升到当前版本");
}

/// 取消子任务完成态时，祖先链必须一并回到未完成，
/// 否则任务树会出现「子未完成、父已完成」的矛盾状态。
#[test]
fn uncompleting_child_clears_ancestors() {
    let mut core = NoteCore::open(temp_path("task_uncomplete")).unwrap();
    let parent = core
        .create_task(None, "父".into(), "".into(), TaskPriority::None, None, None, None)
        .unwrap();
    let child = core
        .create_task(
            None,
            "子".into(),
            "".into(),
            TaskPriority::None,
            None,
            None,
            Some(parent.id.clone()),
        )
        .unwrap();

    core.set_task_done(&child.id, true).unwrap();
    core.set_task_done(&parent.id, true).unwrap();
    assert!(core.tasks(None, None).iter().find(|t| t.id == parent.id).unwrap().done);

    core.set_task_done(&child.id, false).unwrap();
    let after = core.tasks(None, None);
    let p = after.iter().find(|t| t.id == parent.id).unwrap();
    assert!(!p.done, "取消子任务后父任务应回到未完成");
    assert!(p.completed_at.is_none(), "完成时间也应清空");
}

/// sort_order 必须唯一，且在删除后仍能保持单调递增。
///
/// 旧实现用 `len()` 当序号：建了 A/B/C（0/1/2）之后删掉 B，len 变 2，
/// 再建 D 就拿到 2 —— 与 C 撞号。依赖 sort_order 的排序结果随之不可预期。
#[test]
fn task_list_sort_order_stays_unique_after_delete() {
    let mut core = NoteCore::open(temp_path("tl_sort")).unwrap();

    let a = core.create_task_list("A".into(), None).unwrap();
    let b = core.create_task_list("B".into(), None).unwrap();
    let c = core.create_task_list("C".into(), None).unwrap();
    assert_eq!((a.sort_order, b.sort_order, c.sort_order), (1, 2, 3));

    core.delete_task_list(&b.id).unwrap();
    let d = core.create_task_list("D".into(), None).unwrap();

    assert_eq!(d.sort_order, 4, "删除后新建应接在最大序号之后");
    let orders: Vec<i32> = core.task_lists().iter().map(|l| l.sort_order).collect();
    let mut uniq = orders.clone();
    uniq.sort_unstable();
    uniq.dedup();
    assert_eq!(uniq.len(), orders.len(), "sort_order 重复：{orders:?}");
}

/// 文件夹的排序与清单同源，同样不能因为删过就撞号。
#[test]
fn folder_sort_order_stays_unique_after_delete() {
    let mut core = NoteCore::open(temp_path("fd_sort")).unwrap();
    let nb = core.create_notebook("工作".into(), None).unwrap();

    let f1 = core.create_folder(&nb.id, "一".into(), None).unwrap();
    let f2 = core.create_folder(&nb.id, "二".into(), None).unwrap();
    let f3 = core.create_folder(&nb.id, "三".into(), None).unwrap();
    assert_eq!((f1.sort_order, f2.sort_order, f3.sort_order), (0, 1, 2));

    core.delete_folder(&f2.id, false).unwrap();
    let f4 = core.create_folder(&nb.id, "四".into(), None).unwrap();
    assert_eq!(f4.sort_order, 3, "删除中间一个后新建不应复用序号");

    let orders: Vec<i32> = core
        .child_folders(&nb.id, None)
        .iter()
        .map(|f| f.sort_order)
        .collect();
    let mut uniq = orders.clone();
    uniq.sort_unstable();
    uniq.dedup();
    assert_eq!(uniq.len(), orders.len(), "sort_order 重复：{orders:?}");
}

/// 不同父目录下的文件夹各自独立编号，不该被对方的存在推高。
#[test]
fn folder_sort_order_is_scoped_to_sibling() {
    let mut core = NoteCore::open(temp_path("fd_scope")).unwrap();
    let nb = core.create_notebook("工作".into(), None).unwrap();
    let parent = core.create_folder(&nb.id, "父".into(), None).unwrap();
    let _root_sibling = core.create_folder(&nb.id, "根下兄弟".into(), None).unwrap();

    let child = core
        .create_folder(&nb.id, "子".into(), Some(parent.id.clone()))
        .unwrap();
    assert_eq!(child.sort_order, 0, "子层第一个应当是 0，而不是被根层兄弟推高");
}

/// 冷启动（首次 open）就必须在磁盘上建出库文件。
///
/// 旧实现里 `load_or_bootstrap` 在文件不存在时只返回内存空库、不落盘，
/// 于是「已初始化」只存在于内存：装完 App 打开一次、什么都不做，
/// App 私有目录里 `find . -name '*.json'` 一条都没有（R04 的 V03 / N7）。
/// 首次写操作确实会把文件补出来，但那是写入契约，不是初始化契约 ——
/// 任何以「文件存在与否」判断库可用性的调用方（CLI 首次只读、备份、迁移、
/// 安装后自检）都会把这种状态当成「从没建过库」。
#[test]
fn open_creates_file_on_first_launch() {
    let path = temp_path("bootstrap_persist");
    assert!(!path.exists(), "前置条件：临时库文件应已被清理");

    let core = NoteCore::open(&path).unwrap();

    assert!(path.exists(), "首次 open 后库文件必须已经存在");
    let raw = std::fs::read_to_string(&path).unwrap();
    let store: NoteStore = serde_json::from_str(&raw).expect("落盘的必须是可解析的库");
    assert_eq!(store.notebooks[0].id, "default");
    assert_eq!(store.task_lists[0].id, "default");
    // 内存视图与落盘内容一致，不该出现「内存有、盘上没有」的错位。
    assert_eq!(
        core.store().notebooks.len(),
        store.notebooks.len(),
        "内存与落盘的笔记本数量应一致"
    );
}

/// 文件已存在时，open 不能拿 bootstrap 覆盖用户数据。
///
/// 这是上一条的对偶：修「首次建库」时最容易顺手写成「每次 open 都写一次」，
/// 那会在文件已存在时用空库覆盖真实数据。
#[test]
fn open_existing_file_keeps_user_data() {
    let path = temp_path("bootstrap_keep");
    let _ = std::fs::remove_file(&path);

    {
        let mut core = NoteCore::open(&path).unwrap();
        core.create_notebook("用户数据".into(), None).unwrap();
        core.create_task_list("我的清单".into(), None).unwrap();
    }
    let before = std::fs::read_to_string(&path).unwrap();

    let core = NoteCore::open(&path).unwrap();
    let after = std::fs::read_to_string(&path).unwrap();

    assert_eq!(before, after, "已有库文件时 open 不应改写内容");
    assert!(core.store().notebooks.iter().any(|n| n.name == "用户数据"));
}
