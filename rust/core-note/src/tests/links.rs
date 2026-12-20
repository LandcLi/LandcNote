use crate::links::{extract_links, ParsedLink};
use crate::{AuthContext, NoteCore};

fn temp_path(name: &str) -> std::path::PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("landcnote_links_{}_{}.json", name, std::process::id()));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("json.bak"));
    p
}

#[test]
fn extract_links_handles_aliases_html_and_noise() {
    let content = "<div>见 [[目标笔记]] 和 [[另一个|显示文字]]，以及 [[id:doc_42]]。</div>\
                   <div>跨行不算 [[不
行]]，空的 [[ ]] 和 [[|只有别名]] 也不算。</div>\
                   <div>重复 [[目标笔记|第二次]] 只保留第一次。</div>";
    let got = extract_links(content);
    let brief: Vec<(&str, Option<&str>)> =
        got.iter().map(|l| (l.target.as_str(), l.alias.as_deref())).collect();
    assert_eq!(
        brief,
        vec![
            ("目标笔记", None),
            ("另一个", Some("显示文字")),
            ("id:doc_42", None),
        ],
        "解析结果：{got:?}"
    );
    assert_eq!(got[0].raw, "[[目标笔记]]");
    assert_eq!(got[1].raw, "[[另一个|显示文字]]");
    assert_eq!(extract_links("普通文字没有链接"), Vec::<ParsedLink>::new());
    assert_eq!(extract_links("未闭合 [[目标"), Vec::<ParsedLink>::new());
}

#[test]
fn links_and_backlinks_resolve_title_id_and_dangling() {
    let path = temp_path("resolve");
    let mut core = NoteCore::open(&path).unwrap();
    let ctx = AuthContext::local();

    let target = core
        .write_as(&ctx)
        .create_document("default", "目标笔记".into(), "被链接的正文".into(), None)
        .unwrap();
    let src = core
        .write_as(&ctx)
        .create_document(
            "default",
            "引用来源".into(),
            format!(
                "<div>先看 [[目标笔记]]，再看 [[目标笔记|别名显示]] 与 [[id:{}]]。</div>\
                 <div>还引用了 [[查无此篇]]，并且 [[引用来源]] 引用自己。</div>",
                target.id
            ),
            None,
        )
        .unwrap();

    let links = core.read_as(&ctx).links(&src.id).expect("源文档存在");
    assert_eq!(links.len(), 4, "同目标去重后 4 条：{links:?}");
    assert_eq!(links[0].target, "目标笔记");
    assert_eq!(links[0].status, "ok");
    assert_eq!(links[0].doc_id.as_deref(), Some(target.id.as_str()));
    assert_eq!(links[1].target, format!("id:{}", target.id));
    assert_eq!(links[1].status, "ok");
    assert_eq!(links[1].doc_id.as_deref(), Some(target.id.as_str()));
    assert_eq!(links[2].target, "查无此篇");
    assert_eq!(links[2].status, "missing");
    assert_eq!(links[2].doc_id, None);
    assert_eq!(links[3].target, "引用来源");
    assert_eq!(links[3].status, "ok");
    assert_eq!(links[3].doc_id.as_deref(), Some(src.id.as_str()));

    // 反向链接：目标笔记 ← 引用来源；摘要包含原链接片段
    let backs = core.read_as(&ctx).backlinks(&target.id).expect("目标存在");
    assert_eq!(backs.len(), 1, "只有引用来源引用它：{backs:?}");
    assert_eq!(backs[0].id, src.id);
    assert_eq!(backs[0].title, "引用来源");
    assert!(backs[0].snippet.contains("[[目标笔记]]"), "摘要：{}", backs[0].snippet);

    // 自引用不算反链
    let self_backs = core.read_as(&ctx).backlinks(&src.id).unwrap();
    assert!(self_backs.is_empty(), "自引用不该出现在反链：{self_backs:?}");

    // 不存在的文档 → None
    assert!(core.read_as(&ctx).links("doc_missing").is_none());
    assert!(core.read_as(&ctx).backlinks("doc_missing").is_none());
}

#[test]
fn rename_and_delete_keep_relations_consistent() {
    let path = temp_path("rename");
    let mut core = NoteCore::open(&path).unwrap();
    let ctx = AuthContext::local();
    let target = core
        .write_as(&ctx)
        .create_document("default", "旧标题".into(), "".into(), None)
        .unwrap();
    let src = core
        .write_as(&ctx)
        .create_document(
            "default",
            "来源".into(),
            "[[旧标题]] 和 [[id:IT_TARGET]]".into(),
            None,
        )
        .unwrap();
    // 把占位 id 换成真实 id（只能改正文）
    let body = format!("[[旧标题]] 和 [[id:{}]]", target.id);
    core.write_as(&ctx).update_document_content(&src.id, body).unwrap();

    // 改标题：按标题的链接悬空，按 id 的仍然解析到目标
    core.write_as(&ctx).rename_document(&target.id, "新标题".into()).unwrap();
    let links = core.read_as(&ctx).links(&src.id).unwrap();
    assert_eq!(links[0].status, "missing", "旧标题应悬空：{links:?}");
    assert_eq!(links[1].status, "ok");
    assert_eq!(links[1].doc_id.as_deref(), Some(target.id.as_str()));
    // 反向链接仍有一条（靠 id: 链接）
    assert_eq!(core.read_as(&ctx).backlinks(&target.id).unwrap().len(), 1);

    // 把标题链接改成新标题后，反链仍只算一篇（同一来源不重复）
    let body = format!("[[新标题]] 和 [[id:{}]]", target.id);
    core.write_as(&ctx).update_document_content(&src.id, body).unwrap();
    let backs = core.read_as(&ctx).backlinks(&target.id).unwrap();
    assert_eq!(backs.len(), 1);
    assert_eq!(backs[0].id, src.id);

    // 删除来源 → 反链消失
    core.write_as(&ctx).delete_document(&src.id).unwrap();
    assert!(core.read_as(&ctx).backlinks(&target.id).unwrap().is_empty());
}

#[test]
fn duplicate_titles_are_ambiguous_not_guessed() {
    let path = temp_path("ambiguous");
    let mut core = NoteCore::open(&path).unwrap();
    let ctx = AuthContext::local();
    let a = core.write_as(&ctx).create_document("default", "同名".into(), "".into(), None).unwrap();
    let b = core.write_as(&ctx).create_document("default", "同名".into(), "".into(), None).unwrap();
    let c = core
        .write_as(&ctx)
        .create_document("default", "引用者".into(), "见 [[同名]]".into(), None)
        .unwrap();

    let links = core.read_as(&ctx).links(&c.id).unwrap();
    assert_eq!(links[0].status, "ambiguous", "同名不能猜：{links:?}");
    assert_eq!(links[0].doc_id, None);
    // 两篇同名都算被引用（标题链接对两篇都成立）
    assert_eq!(core.read_as(&ctx).backlinks(&a.id).unwrap().len(), 1);
    assert_eq!(core.read_as(&ctx).backlinks(&b.id).unwrap().len(), 1);
    // id: 链接能唯一解析
    core.write_as(&ctx)
        .update_document_content(&c.id, format!("见 [[id:{}]]", a.id))
        .unwrap();
    let links = core.read_as(&ctx).links(&c.id).unwrap();
    assert_eq!(links[0].status, "ok");
    assert_eq!(links[0].doc_id.as_deref(), Some(a.id.as_str()));
}

#[test]
fn links_survive_reopen_from_disk() {
    let path = temp_path("reopen");
    let ctx = AuthContext::local();
    let (target_id, src_id) = {
        let mut core = NoteCore::open(&path).unwrap();
        let t = core.write_as(&ctx).create_document("default", "落盘目标".into(), "".into(), None).unwrap();
        let s = core
            .write_as(&ctx)
            .create_document("default", "落盘来源".into(), "看 [[落盘目标|别名]]".into(), None)
            .unwrap();
        (t.id, s.id)
    };
    let core2 = NoteCore::open(&path).unwrap();
    let links = core2.read_as(&ctx).links(&src_id).unwrap();
    assert_eq!(links[0].status, "ok");
    assert_eq!(links[0].doc_id.as_deref(), Some(target_id.as_str()));
    let backs = core2.read_as(&ctx).backlinks(&target_id).unwrap();
    assert_eq!(backs.len(), 1);
    assert_eq!(backs[0].id, src_id);
    assert!(backs[0].snippet.contains("[[落盘目标|别名]]"), "摘要：{}", backs[0].snippet);
}
