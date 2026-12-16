//! 数据归属（D054）的验收 —— D140 票清后只剩本地身份/归属这一面。
//!
//! 保留：旧库载入后五类记录 owner 全为 `u-1` 且条数不变；空 owner 兜底；
//! 迁移幂等；`local_as` 指定写入归属（system 身份仍能读到全部）。
//!
//! 删去（D140）：票隔离那组（带票 A 读不到 B、搜索统计同口径、带票写入归属、
//! 任务隔离）—— 票已清，隔离语义不在了；个人工作台没有跨主体的读限制。

use std::path::PathBuf;

use core_note::{AuthContext, NoteCore};

fn tmp(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    p.push(format!("landc-owner-{name}-{}-{nanos}.json", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

const LEGACY_V2: &str = r##"{
  "schema_version": 2,
  "notebooks": [
    {"id":"nb1","name":"旧笔记本","color":"#000000","parent_id":null,
     "sort_order":0,"is_expanded":true,"created_at":1,"updated_at":1}
  ],
  "folders": [
    {"id":"fd1","notebook_id":"nb1","name":"旧文件夹","parent_id":null,
     "sort_order":0,"is_expanded":true,"created_at":1,"updated_at":1}
  ],
  "documents": [
    {"id":"d1","notebook_id":"nb1","folder_id":"fd1","title":"旧笔记",
     "content":"正文","is_favorite":false,"sort_order":0,"created_at":1,"updated_at":1}
  ],
  "task_lists": [
    {"id":"default","name":"默认列表","color":"#4CAF50","sort_order":0,
     "is_default":true,"created_at":1,"updated_at":1}
  ],
  "tasks": [
    {"id":"t1","list_id":"default","title":"旧任务","note":"","done":false,
     "completed_at":null,"reminder_at":null,"priority":"None","due_at":null,
     "parent_id":null,"sort_order":0,"created_at":1,"updated_at":1}
  ]
}"##;

#[test]
fn 旧库没有_owner_字段也能读_五类记录全迁到默认主体() {
    let path = tmp("legacy");
    std::fs::write(&path, LEGACY_V2).expect("写旧库");

    let core = NoteCore::open(&path).expect("旧库应当能打开");
    assert_eq!(
        core.store().schema_version,
        core_note::model::SCHEMA_VERSION,
        "载入后应升到当前版本"
    );

    // 条数一条不丢 —— 迁移不能顺手清掉读不懂的东西
    assert_eq!(core.store().notebooks.len(), 1);
    assert_eq!(core.store().folders.len(), 1);
    assert_eq!(core.store().documents.len(), 1);
    assert_eq!(core.store().task_lists.len(), 1);
    assert_eq!(core.store().tasks.len(), 1);

    // 五类记录的 owner 全是默认主体
    let want = core_note::model::DEFAULT_LOCAL_OWNER;
    assert_eq!(core.store().notebooks[0].owner_id, want, "笔记本");
    assert_eq!(core.store().folders[0].owner_id, want, "文件夹");
    assert_eq!(core.store().documents[0].owner_id, want, "文档");
    assert_eq!(core.store().task_lists[0].owner_id, want, "清单");
    assert_eq!(core.store().tasks[0].owner_id, want, "任务");
}

#[test]
fn 迁移是幂等的_存回去再打开还是同一个归属() {
    let path = tmp("idempotent");
    std::fs::write(&path, LEGACY_V2).expect("写旧库");

    {
        let mut core = NoteCore::open(&path).expect("打开");
        core.save().expect("存回");
    }
    let core = NoteCore::open(&path).expect("重开");
    let want = core_note::model::DEFAULT_LOCAL_OWNER;
    assert_eq!(core.store().documents.len(), 1);
    assert_eq!(core.store().documents[0].owner_id, want, "二次载入不应改归属");
    assert_eq!(core.store().schema_version, core_note::model::SCHEMA_VERSION);
}

#[test]
fn 空_owner_被兜底成默认主体() {
    // 手改坏的库（owner_id 是空串）不能变成「谁都读不到的孤儿记录」。
    let path = tmp("empty-owner");
    let broken = LEGACY_V2.replace(
        "\"created_at\":1,\"updated_at\":1}\n  ]\n}",
        "\"created_at\":1,\"updated_at\":1,\"owner_id\":\"\"}\n  ]\n}",
    );
    std::fs::write(&path, broken).expect("写库");
    let core = NoteCore::open(&path).expect("打开");
    assert_eq!(
        core.store().tasks[0].owner_id,
        core_note::model::DEFAULT_LOCAL_OWNER,
        "空 owner 应兜底，否则这条记录不属于任何人"
    );
}

#[test]
fn 本地宿主可以用_local_as_指定写入归属() {
    let path = tmp("local-as");
    let nb;
    let id;
    {
        let mut core = NoteCore::open(&path).expect("建库");
        nb = core.read_as(&AuthContext::local()).notebooks()[0].id.clone();
        let doc = core
            .write_as(&AuthContext::local_as("u-9"))
            .create_document(&nb, "归属 u-9".into(), String::new(), None)
            .expect("写");
        id = doc.id;
        assert_eq!(doc.owner_id, "u-9");
    }
    let core = NoteCore::open(&path).expect("重开");
    // system 全权：u-9 的记录也读得到（D017 不变）
    assert!(core.read_as(&AuthContext::local()).document(&id).is_some());
}
