//! `constraints` 下推的验收：`strategy/05-protocol-v1.md` 落地第 4 步。
//!
//! 判据原文：「同一张票读到的集合 = 不加票读到的集合按 `created_at` 过滤后的结果，逐条相同」。
//! 这里把它拆成可执行的形式，并且**只走公开 API** —— 票从 `verify_ticket` 来，
//! 读从 `read_as` 来。任何一条私有的捷径都会让这组测试编译不过。
//!
//! 时间怎么造：`created_at` 全由 core 取当前时钟，测试没法直接指定。
//! 所以先建库，再把落盘 JSON 里的 `created_at` 改成「N 天前」，重开 —— 这同时
//! 证明了「约束求值对磁盘上已有的旧数据也生效」，而不只是对新写入的记录。

use std::path::PathBuf;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use core_note::ticket::{
    Action, Capability, Constraints, NoRevocations, RelativeTime, Resource, SignatureVerifier,
    Subject, SubjectKind, Ticket,
};
use core_note::{now_ms, verify_ticket, AuthContext, NoteCore};

/// 与 `tests/ticket.rs` 同一个玩具验签器：只为区分「过 / 不过」，不模拟密码学。
struct ToySigner;

impl SignatureVerifier for ToySigner {
    fn verify(&self, message: &[u8], signature: &[u8]) -> bool {
        signature == b"toy-signature" && !message.is_empty()
    }
}

fn cap(resource: Resource, actions: Vec<Action>, days: Option<u32>) -> Capability {
    Capability {
        resource,
        actions,
        constraints: days.map(|d| Constraints {
            created_after: Some(RelativeTime::days(d)),
        }),
    }
}

fn ctx_with(caps: Vec<Capability>) -> AuthContext {
    let ticket = Ticket {
        subject: Subject {
            kind: SubjectKind::Agent,
            id: "agent-1".into(),
            // 代表 `u-1` 操作：种子数据的 owner 就是 `u-1`（D054）。
            // 不写这一行，下面的读全是空集 —— 那不是约束在起作用，是归属隔离把
            // agent-1 自己的数据（零条）读出来了。
            on_behalf_of: Some("u-1".into()),
        },
        capabilities: caps,
        issued_at: now_secs(),
        expires_at: None,
        nonce: format!("n-{}", now_secs()),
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

fn now_secs() -> i64 {
    now_ms() / 1000
}

fn tmp(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    // 名字里只带 pid 不够：同一台机器连着跑几轮，pid 会被重用，上一轮的残留文件
    // 正好落在同一个名字上，`remove_file` 一旦没删掉（这台机器的删除会进回收站，
    // 失败也不报），下一轮 `NoteCore::open` 就把「3 篇旧文档」当已有的库，再建 3 篇，
    // 于是 `seeded()` 拿到 6 篇。2026-12-01 就这样红了 8 条，重跑又全绿 ——
    // 这种红比红本身更费时间，所以把纳秒也塞进名字里。
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    p.push(format!("landc-constraints-{name}-{}-{nanos}.json", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

/// 建一个库，三篇文档分别标成「40 天前 / 10 天前 / 现在」，一条 40 天前的任务。
///
/// 返回 `(路径, notebook_id, 各标题)`。
fn seeded(name: &str) -> (PathBuf, String, Vec<String>) {
    let path = tmp(name);
    let titles = vec!["很久以前".to_string(), "十天前".to_string(), "刚刚".to_string()];

    let nb_id;
    {
        let mut core = NoteCore::open(&path).expect("建库");
        nb_id = core.read_as(&AuthContext::local()).notebooks()[0].id.clone();
        for t in &titles {
            core.write_as(&AuthContext::local())
                .create_document(&nb_id, t.clone(), "正文".into(), None)
                .expect("建文档");
        }
        core.write_as(&AuthContext::local())
            .create_task(None, "很久以前的任务".into(), String::new(), core_note::TaskPriority::Normal, None, None, None)
            .expect("建任务");
    }

    // 直接改落盘 JSON 的 created_at：这是唯一能精确造「旧数据」的办法。
    let text = std::fs::read_to_string(&path).expect("读库");
    let mut v: serde_json::Value = serde_json::from_str(&text).expect("解析库");
    let now = now_ms();
    let day = 86_400_000i64;
    let ages = [40i64, 10, 0];
    if let Some(docs) = v.get_mut("documents").and_then(|d| d.as_array_mut()) {
        assert_eq!(docs.len(), 3, "应该有 3 篇文档");
        for (doc, days) in docs.iter_mut().zip(ages) {
            doc["created_at"] = serde_json::json!(now - days * day);
        }
    }
    if let Some(tasks) = v.get_mut("tasks").and_then(|t| t.as_array_mut()) {
        for task in tasks.iter_mut() {
            task["created_at"] = serde_json::json!(now - 40 * day);
        }
    }
    std::fs::write(&path, serde_json::to_string(&v).expect("序列化")).expect("写回库");

    (path, nb_id, titles)
}

fn titles_seen(core: &NoteCore, ctx: &AuthContext, nb: &str) -> Vec<String> {
    core.read_as(ctx)
        .documents_in_folder(nb, None)
        .into_iter()
        .map(|d| d.title)
        .collect()
}

// ---------------- 集合读 ----------------

#[test]
fn 带约束的票读集合_等于无票结果按created_at过滤() {
    let (path, nb, _) = seeded("set");
    let core = NoteCore::open(&path).expect("重开");

    let all = core.read_as(&AuthContext::local()).documents_in_folder(&nb, None);
    let cutoff = now_ms() - 30 * 86_400_000;

    let seen = titles_seen(&core, &ctx_with(vec![cap(Resource::Note, vec![Action::Read], Some(30))]), &nb);

    // 判据原话：与「不加票读到的集合按 created_at 过滤」逐条相同。
    let expected: Vec<String> = all
        .iter()
        .filter(|d| d.created_at >= cutoff)
        .map(|d| d.title.clone())
        .collect();
    assert_eq!(seen, expected, "集合结果必须与手动过滤逐条相同");
    assert_eq!(seen.len(), 2, "40 天前那篇应当被挡在外面：{seen:?}");
    assert!(!seen.contains(&"很久以前".to_string()));

    let _ = std::fs::remove_file(&path);
}

#[test]
fn 无边界票与系统身份看到的一样() {
    let (path, nb, _) = seeded("unbounded");
    let core = NoteCore::open(&path).expect("重开");

    let sys = titles_seen(&core, &AuthContext::local(), &nb);
    // 没有任何约束的 note:read
    let t = titles_seen(&core, &ctx_with(vec![cap(Resource::Note, vec![Action::Read], None)]), &nb);
    assert_eq!(sys, t, "无约束的票不该改变可见集合");
    assert_eq!(t.len(), 3);
    let _ = std::fs::remove_file(&path);
}

/// 并集语义：`note:read`（无约束）+ `note:read?-7d` → 无边界。
/// 取交集会让「多申请一条权限反而缩小范围」，没人会这么设计。
#[test]
fn 多条能力取并集不是取交集() {
    let (path, nb, _) = seeded("union");
    let core = NoteCore::open(&path).expect("重开");

    let ctx = ctx_with(vec![
        cap(Resource::Note, vec![Action::Read], None),
        cap(Resource::Note, vec![Action::Read], Some(7)),
    ]);
    assert_eq!(titles_seen(&core, &ctx, &nb).len(), 3, "有一条无约束就整条通道无边界");

    // 反过来：两条都有约束，取更宽的那条（30 天 > 7 天）
    let ctx2 = ctx_with(vec![
        cap(Resource::Note, vec![Action::Read], Some(7)),
        cap(Resource::Note, vec![Action::Read], Some(30)),
    ]);
    assert_eq!(titles_seen(&core, &ctx2, &nb).len(), 2, "两条都有限制时取最宽的 30 天");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn 不同资源的约束互相独立() {
    let (path, nb, _) = seeded("per-resource");
    let core = NoteCore::open(&path).expect("重开");

    // 文档无约束、任务限 30 天 → 三篇文档全见，任务看不见
    let ctx = ctx_with(vec![
        cap(Resource::Note, vec![Action::Read], None),
        cap(Resource::Task, vec![Action::Read], Some(30)),
    ]);
    assert_eq!(titles_seen(&core, &ctx, &nb).len(), 3, "note 没被限住");
    assert!(
        core.read_as(&ctx).tasks(None, None).is_empty(),
        "40 天前的任务应当被挡"
    );

    // 反过来
    let ctx2 = ctx_with(vec![
        cap(Resource::Note, vec![Action::Read], Some(30)),
        cap(Resource::Task, vec![Action::Read], None),
    ]);
    assert_eq!(titles_seen(&core, &ctx2, &nb).len(), 2);
    assert_eq!(core.read_as(&ctx2).tasks(None, None).len(), 1);
    let _ = std::fs::remove_file(&path);
}

// ---------------- 单条读 ----------------

#[test]
fn 单条读过界返回_none_与不存在同形() {
    let (path, nb, _) = seeded("single");
    let core = NoteCore::open(&path).expect("重开");

    let all = core.read_as(&AuthContext::local()).documents_in_folder(&nb, None);
    let old = all.iter().find(|d| d.title == "很久以前").expect("有这篇").id.clone();
    let recent = all.iter().find(|d| d.title == "十天前").expect("有这篇").id.clone();

    let ctx = ctx_with(vec![cap(Resource::Note, vec![Action::Read], Some(30))]);
    assert!(core.read_as(&ctx).document(&old).is_none(), "越界 = 看不见");
    assert!(core.read_as(&ctx).document(&recent).is_some(), "界内照常");
    // 但不该影响系统身份
    assert!(core.read_as(&AuthContext::local()).document(&old).is_some());
    let _ = std::fs::remove_file(&path);
}

// ---------------- 搜索 ----------------

#[test]
fn 搜索与约束是_and_不是覆盖() {
    let (path, nb, _) = seeded("search");

    // 三篇标题都含「以前」吗？只有第一篇含。给它一个三篇都命中的公共词。
    {
        let mut c = NoteCore::open(&path).expect("重开写");
        let all: Vec<_> = c.read_as(&AuthContext::local()).documents_in_folder(&nb, None);
        for d in all {
            c.write_as(&AuthContext::local())
                .update_document_content(&d.id, "共有词 alpha".into())
                .expect("改写正文");
        }
    }
    let core = NoteCore::open(&path).expect("再开");

    let sys = core.read_as(&AuthContext::local()).search("alpha".into(), None);
    assert_eq!(sys.len(), 3, "系统身份搜到三篇");

    let ctx = ctx_with(vec![cap(Resource::Note, vec![Action::Read], Some(30))]);
    let scoped = core.read_as(&ctx).search("alpha".into(), None);
    assert_eq!(scoped.len(), 2, "约束与 query 是 AND：40 天前那篇被挡");

    // 只命中越界那篇的词 → 空，不是「忽略约束」
    let only_old = core.read_as(&ctx).search("很久以前".into(), None);
    assert!(only_old.is_empty(), "命中被挡住的那篇时必须为空：{only_old:?}");
    let _ = std::fs::remove_file(&path);
}

// ---------------- 统计 ----------------

#[test]
fn 统计与可见集合同口径() {
    let (path, _nb, _) = seeded("stats");
    let core = NoteCore::open(&path).expect("重开");

    let ctx = ctx_with(vec![
        cap(Resource::Note, vec![Action::Read], Some(30)),
        cap(Resource::Task, vec![Action::Read], Some(30)),
        cap(Resource::Notebook, vec![Action::Read], None),
    ]);
    let s = core.read_as(&ctx).stats();
    assert_eq!(s.documents, 2, "40 天前那篇不该被计入");
    assert_eq!(s.tasks, 0, "40 天前的任务不该被计入");
    assert_eq!(s.notebooks, 1, "notebook 有 read 且无约束，照常计入");

    // 票里没有 notebook:read → 连计数都不给（fail-closed，不是「没约束就全给」）
    let no_nb = ctx_with(vec![cap(Resource::Note, vec![Action::Read], Some(30))]);
    assert_eq!(core.read_as(&no_nb).stats().notebooks, 0, "未授权与无约束必须可区分");

    assert_eq!(core.read_as(&AuthContext::local()).stats().documents, 3);
    let _ = std::fs::remove_file(&path);
}

// ---------------- fail-closed ----------------

/// 带票但票不覆盖该资源：**返回空集合**，不是「当作系统身份」。
/// CLI 在命令入口已经拒过一次；这里是对其他宿主（Flutter / 桌面）的兜底。
#[test]
fn 票不覆盖该资源时读到空而不是全量() {
    let (path, nb, _) = seeded("not-covered");
    let core = NoteCore::open(&path).expect("重开");

    let ctx = ctx_with(vec![cap(Resource::Task, vec![Action::Read], None)]);
    assert!(
        core.read_as(&ctx).documents_in_folder(&nb, None).is_empty(),
        "票里没有 note:read 就不能读到任何文档"
    );
    assert!(core.read_as(&ctx).notebooks().is_empty(), "notebook 同理");
    assert!(core.read_as(&ctx).search("alpha".into(), None).is_empty());
    assert_eq!(core.read_as(&ctx).stats().documents, 0);
    let _ = std::fs::remove_file(&path);
}
