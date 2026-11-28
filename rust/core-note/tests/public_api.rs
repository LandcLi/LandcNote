//! 公共 API 薄壳：从**外部 crate** 视角验证带票入口够用。
//!
//! 为什么需要这个文件：批 1 把业务方法降为 `pub(crate)` 后，原来 `tests/*.rs`
//! 里 151 处调用全部报 `E0624`，只能搬进 `src/tests/`。搬进去解决了编译问题，
//! 但**顺手弄丢了集成测试原本的价值** —— 它是唯一能证明「crate 外的人用这套 API
//! 能干活」的东西。crate 内部的测试看不见可见性，改坏了也不会有任何反馈。
//!
//! 所以这里只做一件事：用最少的断言走一遍完整流程，全程只用 `pub` 面。
//! 覆盖度故意做得很低（真正的规则由 `src/tests/` 那 64 项覆盖），
//! 它盯的是「入口还在不在、形状对不对」。

use core_note::{AuthContext, NoteCore, TaskPriority};

fn temp_path(name: &str) -> std::path::PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!(
        "landcnote_pubapi_{}_{}.json",
        name,
        std::process::id()
    ));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("json.bak"));
    p
}

/// 完整一遍：建库 → 笔记本 → 文档 → 读回 → 任务 → 标完成 → 统计。
///
/// 这条链就是阶跃 1 出口条件二要求的那条链，只是换成了 API 形态。
#[test]
fn full_flow_through_ticket_entry() {
    let mut core = NoteCore::open(temp_path("flow")).unwrap();
    let ctx = AuthContext::local();

    let nb = core
        .write_as(&ctx)
        .create_notebook("工作".into(), None)
        .unwrap();
    let doc = core
        .write_as(&ctx)
        .create_document(&nb.id, "会议".into(), "正文".into(), None)
        .unwrap();
    assert_eq!(core.read_as(&ctx).document(&doc.id).unwrap().title, "会议");

    let task = core
        .write_as(&ctx)
        .create_task(
            None,
            "写周报".into(),
            String::new(),
            TaskPriority::Normal,
            None,
            None,
            None,
        )
        .unwrap();

    // 未完成 → 标完成 → 未完成列表里少了它，但整张表里还在
    let before = core.read_as(&ctx).tasks(None, None).len();
    core.write_as(&ctx).set_task_done(&task.id, true).unwrap();
    let after_all = core.read_as(&ctx).tasks(None, None);
    let after_open = after_all.iter().filter(|t| !t.done).count();

    assert_eq!(after_all.len(), before, "完成不该让任务消失");
    assert_eq!(after_open, before - 1, "未完成的应当正好少一条");
    assert_eq!(core.read_as(&ctx).stats().documents, 1);
}

/// 写视图与读视图看的是同一份数据 —— 两个入口如果各自持一份，这里会露馅。
#[test]
fn write_view_and_read_view_share_one_store() {
    let mut core = NoteCore::open(temp_path("share")).unwrap();
    let ctx = AuthContext::local();

    let n0 = core.read_as(&ctx).notebooks().len();
    core.write_as(&ctx).create_notebook("新的".into(), None).unwrap();
    let n1 = core.read_as(&ctx).notebooks().len();

    assert_eq!(n1, n0 + 1);
}

/// 同一份库、两个独立句柄，第二个看到的应当是第一个写下的内容。
///
/// 这条盯的是「带票视图没有把落盘偷偷吞掉」：`WriteView` 的方法走的是
/// `NoteCore` 原方法的自动落盘路径，若哪天有人为了「性能」把 save 挪出写方法，
/// 这里会红。
#[test]
fn writes_are_visible_from_a_second_handle() {
    let path = temp_path("persist");
    let ctx = AuthContext::local();

    {
        let mut core = NoteCore::open(&path).unwrap();
        core.write_as(&ctx)
            .create_notebook("落盘验证".into(), None)
            .unwrap();
    } // 句柄销毁

    let core2 = NoteCore::open(&path).unwrap();
    let names: Vec<String> = core2
        .read_as(&ctx)
        .notebooks()
        .into_iter()
        .map(|n| n.name)
        .collect();
    assert!(names.contains(&"落盘验证".to_string()), "第二个句柄没读到：{names:?}");
}
