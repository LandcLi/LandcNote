//! 数据平面归属（D054）的验收。
//!
//! 判据来自 D054：旧库载入后五类记录 owner 全为 `u-1` 且条数不变；
//! 带票 A 读不到 B 的记录；system 身份仍能读到全部（正向对照）；
//! 带票写入归属票所代表的人。
//!
//! # 为什么必须有「system 仍读得到全部」这条
//!
//! 只验「A 读不到 B」的话，把 `mine()` 写成恒返回空集合也能过 —— 那不是隔离，
//! 是「谁都不许读」。正向对照是这类断言的一半。
//!
//! # 票的主体为什么带 `on_behalf_of`
//!
//! agent 的票 `subject.id` 是 `agent-1`，它操作的是**那个人**的数据。
//! 归属取 `on_behalf_of.unwrap_or(subject.id)` —— 这一条是实现时撞出来的：
//! 先按 `subject.id` 写，结果所有 constraints 测试的读都成了空集，因为它们的数据
//! owner 是 `u-1` 而票的主体是 `agent-1`。**隔离生效得太彻底，把正常读取也挡了。**

use std::path::PathBuf;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use core_note::ticket::{
    Action, Capability, NoRevocations, Resource, SignatureVerifier, Subject, SubjectKind, Ticket,
};
use core_note::{now_ms, verify_ticket, AuthContext, NoteCore, TaskPriority};

struct ToySigner;

impl SignatureVerifier for ToySigner {
    fn verify(&self, message: &[u8], signature: &[u8]) -> bool {
        signature == b"toy-signature" && !message.is_empty()
    }
}

fn now_secs() -> i64 {
    now_ms() / 1000
}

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

/// 造一张「agent 代表 `user`」的票。
fn ctx_for(user: &str) -> AuthContext {
    let ticket = Ticket {
        subject: Subject {
            kind: SubjectKind::Agent,
            id: format!("agent-for-{user}"),
            on_behalf_of: Some(user.to_string()),
        },
        // 五种资源全给：只给 `Note` 的话 `bounds().notebooks` 是 `Denied`（D021：
        // 票没覆盖的资源就是看不见），`stats().notebooks` 会变成 0 ——
        // 那条不是归属隔离，是权限没给，混在一起会把测试结论带偏。
        capabilities: vec![
            Resource::Note,
            Resource::Notebook,
            Resource::Folder,
            Resource::Task,
            Resource::TaskList,
        ]
        .into_iter()
        .map(|resource| Capability {
            resource,
            actions: vec![Action::Read, Action::Write],
            constraints: None,
        })
        .collect(),
        issued_at: now_secs(),
        expires_at: None,
        nonce: format!("n-{user}-{}", now_secs()),
    };
    let payload = serde_json::to_vec(&ticket).expect("序列化票");
    let raw = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(&payload),
        URL_SAFE_NO_PAD.encode(b"toy-signature")
    );
    let verified = verify_ticket(&raw, &ToySigner, now_secs()).expect("票应当验过");
    AuthContext::from_ticket(verified, &NoRevocations).expect("票没被撤销")
}

/// 一份 **v2 格式**（没有 `owner_id`、`schema_version=2`）的库，五类记录各一条。
///
/// 手写而不是用 core 建：要验的正是「旧文件怎么被读进来」，用新 core 写出来的
/// 文件已经带 owner 了，那就没在验迁移。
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
fn a_的票读不到_b_的记录_system_仍读得到全部() {
    let path = tmp("isolation");
    let nb;
    {
        let mut core = NoteCore::open(&path).expect("建库");
        nb = core.read_as(&AuthContext::local()).notebooks()[0].id.clone();
        // 两篇：一篇属于 u-1（本地默认主体），一篇属于 u-2（用票写）
        core.write_as(&AuthContext::local())
            .create_document(&nb, "u1 的笔记".into(), "正文".into(), None)
            .expect("u-1 写");
        core.write_as(&ctx_for("u-2"))
            .create_document(&nb, "u2 的笔记".into(), "正文".into(), None)
            .expect("u-2 写");
    }

    let core = NoteCore::open(&path).expect("重开");

    // u-1 只看得到自己那篇
    let u1 = core.read_as(&ctx_for("u-1")).documents_in_notebook(&nb);
    assert_eq!(u1.len(), 1, "u-1 应只看到自己的 1 篇，实际 {}", u1.len());
    assert_eq!(u1[0].title, "u1 的笔记");

    // u-2 同上
    let u2 = core.read_as(&ctx_for("u-2")).documents_in_notebook(&nb);
    assert_eq!(u2.len(), 1);
    assert_eq!(u2[0].title, "u2 的笔记");

    // 正向对照：system 看得到两篇 —— 没有这条，`mine()` 恒空也能过
    let all = core.read_as(&AuthContext::local()).documents_in_notebook(&nb);
    assert_eq!(all.len(), 2, "system 身份应看到全部 2 篇");

    // 单条读同口径：拿 u-2 的 id 用 u-1 的票读，应当像「不存在」一样
    let u2_id = u2[0].id.clone();
    assert!(
        core.read_as(&ctx_for("u-1")).document(&u2_id).is_none(),
        "别人的单条读必须与不存在同形"
    );
    assert!(core.read_as(&AuthContext::local()).document(&u2_id).is_some());
}

#[test]
fn 搜索与统计同口径_不能绕过隔离算出边界外还有多少条() {
    let path = tmp("search-stats");
    let nb;
    {
        let mut core = NoteCore::open(&path).expect("建库");
        nb = core.read_as(&AuthContext::local()).notebooks()[0].id.clone();
        core.write_as(&AuthContext::local())
            .create_document(&nb, "共同关键词 u1".into(), "正文".into(), None)
            .expect("写");
        core.write_as(&ctx_for("u-2"))
            .create_document(&nb, "共同关键词 u2".into(), "正文".into(), None)
            .expect("写");
    }
    let core = NoteCore::open(&path).expect("重开");

    let hits = core.read_as(&ctx_for("u-1")).search("共同关键词".into(), None);
    assert_eq!(hits.len(), 1, "搜索不能返回别人的命中");
    assert!(hits[0].title.contains("u1"));

    let st = core.read_as(&ctx_for("u-1")).stats();
    assert_eq!(st.documents, 1, "统计不能报出别人的条数");
    assert_eq!(st.notebooks, 1, "笔记本本身是 u-1 的");

    // 正向对照
    let all = core.read_as(&AuthContext::local()).search("共同关键词".into(), None);
    assert_eq!(all.len(), 2);
    assert_eq!(core.read_as(&AuthContext::local()).stats().documents, 2);
}

#[test]
fn 带票写入归属票所代表的人而不是调用方自己() {
    let path = tmp("write-owner");
    let nb;
    let id;
    {
        let mut core = NoteCore::open(&path).expect("建库");
        nb = core.read_as(&AuthContext::local()).notebooks()[0].id.clone();
        // 票的主体是 `agent-for-u-2`，代表 `u-2` —— 归属必须是 u-2
        let doc = core
            .write_as(&ctx_for("u-2"))
            .create_document(&nb, "agent 代写".into(), "正文".into(), None)
            .expect("写");
        id = doc.id;
        assert_eq!(doc.owner_id, "u-2", "返回值里的归属就要对");
    }
    let core = NoteCore::open(&path).expect("重开");
    let stored = core
        .store()
        .documents
        .iter()
        .find(|d| d.id == id)
        .expect("落盘里应有这条");
    assert_eq!(stored.owner_id, "u-2", "落盘归属 = 票代表的人");

    // 归属对了，别人看不到
    assert!(core.read_as(&ctx_for("u-1")).document(&id).is_none());
    assert!(core.read_as(&ctx_for("u-2")).document(&id).is_some());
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
    // 但 u-1 的票读不到
    assert!(core.read_as(&ctx_for("u-1")).document(&id).is_none());
}

#[test]
fn 任务列表与任务同样隔离() {
    let path = tmp("tasks");
    {
        let mut core = NoteCore::open(&path).expect("建库");
        core.write_as(&ctx_for("u-2"))
            .create_task_list("u2 的清单".into(), None)
            .expect("建清单");
        core.write_as(&ctx_for("u-2"))
            .create_task(
                None,
                "u2 的任务".into(),
                String::new(),
                TaskPriority::Normal,
                None,
                None,
                None,
            )
            .expect("建任务");
    }
    let core = NoteCore::open(&path).expect("重开");

    let u1_lists = core.read_as(&ctx_for("u-1")).task_lists();
    assert_eq!(u1_lists.len(), 1, "u-1 只应有 bootstrap 的默认清单");
    assert_eq!(u1_lists[0].name, "默认列表");

    assert!(core.read_as(&ctx_for("u-1")).tasks(None, None).is_empty());
    assert_eq!(core.read_as(&ctx_for("u-2")).tasks(None, None).len(), 1);
    assert_eq!(core.read_as(&AuthContext::local()).tasks(None, None).len(), 1);
}
