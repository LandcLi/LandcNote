//! 边界与脏数据测试。
//!
//! 这些用例的共同点：**输入是人能造出来、但没有人和它较劲过的东西** ——
//! 一万字的正文、emoji 标题、只有标签没有文字的笔记、满屏特殊字符的搜索词、
//! 以及被外部工具改坏、可能带环的数据文件。
//!
//! 判据统一为「不 panic、不静默丢数据、给出可读错误」。

use crate::{persist, auto_title, strip_html, NoteCore, NoteStore, Task, TaskList, TaskPriority};
use std::path::PathBuf;

fn temp_path(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("landcnote_edge_{}_{}.json", name, std::process::id()));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("json.bak"));
    p
}

fn new_core(name: &str) -> NoteCore {
    NoteCore::open(temp_path(name)).unwrap()
}

fn default_notebook(core: &NoteCore) -> String {
    core.notebooks()[0].id.clone()
}

// ---------- 自动标题 ----------

#[test]
fn auto_title_truncates_long_cjk_body() {
    let body = "长".repeat(10_000);
    let title = auto_title(&body);
    assert_eq!(title.chars().count(), 40, "超长正文应截到 40 字而不是按字节切");
    assert!(title.chars().all(|c| c == '长'));
}

#[test]
fn auto_title_handles_emoji_and_zwj_sequences() {
    // 单个 emoji
    let t1 = auto_title(&"😀".repeat(100));
    assert_eq!(t1.chars().count(), 40);

    // ZWJ 组合（👨‍👩‍👧‍👦 由 4 个 emoji + 3 个 ZWJ 组成），按 char 截断不能 panic
    let t2 = auto_title(&"👨‍👩‍👧‍👦".repeat(20));
    assert!(!t2.is_empty());
    assert!(t2.chars().count() <= 40);

    // 组合重音（e + U+0301），同样只要求不 panic、不空
    let t3 = auto_title(&"e\u{0301}".repeat(100));
    assert!(!t3.is_empty());
    assert!(t3.chars().count() <= 40);
}

#[test]
fn auto_title_takes_first_non_empty_line() {
    let t = auto_title("<p>&nbsp;</p><p>第一行有效内容</p><p>第二行</p>");
    assert_eq!(t, "第一行有效内容");
}

#[test]
fn html_only_content_becomes_untitled() {
    assert_eq!(auto_title("<p></p><br><div> </div>"), "无标题");
    assert_eq!(auto_title(""), "无标题");
    assert_eq!(auto_title("   \n\t  "), "无标题");
}

// ---------- HTML 剥离 ----------

#[test]
fn strip_html_keeps_stray_angle_brackets() {
    // 正文里的小于号不能把后面整段吞掉——标题、摘要、搜索都依赖这个函数
    assert_eq!(strip_html("3 < 5 > 4"), "3 < 5 > 4");
    assert_eq!(strip_html("<3 你好"), "<3 你好");
    assert_eq!(strip_html("a < b"), "a < b");
    // 未闭合的标签按文本处理
    assert_eq!(strip_html("<p 未闭合"), "<p 未闭合");
    // 前一个是真的块级标签（断行），后一个没闭合（原样保留）
    assert_eq!(strip_html("比较 <p> 与 <span 的区别"), "比较\n与 <span 的区别");
}

#[test]
fn strip_html_handles_malformed_markup() {
    // 连续尖括号
    assert_eq!(strip_html("<<<>>>"), "<<<>>>");
    // 嵌套与块级标签断行
    assert_eq!(strip_html("<div><p>甲</p><p>乙</p></div>"), "甲\n乙");
    // 实体还原（开头的 &nbsp; 变成空格后被 trim 掉）
    assert_eq!(strip_html("&nbsp;&amp;&lt;"), "&<");
    assert_eq!(strip_html("甲&nbsp;&nbsp;乙"), "甲 乙");
    // 只有标签
    assert_eq!(strip_html("<p></p><p></p>"), "");
    // 属性里带引号和斜杠
    assert_eq!(
        strip_html(r#"<p style="text-align:left">正常文字</p>"#),
        "正常文字"
    );
}

// ---------- 搜索 ----------

#[test]
fn search_ignores_blank_and_survives_regex_metachars() {
    let mut core = new_core("search_edge");
    let nb = default_notebook(&core);
    let doc = core
        .create_document(&nb, "NOTE about Rust".into(), "body 内容".into(), None)
        .unwrap();

    assert!(core.search("".into(), None).is_empty());
    assert!(core.search("   ".into(), None).is_empty());
    assert!(core.search("\n\t".into(), None).is_empty());

    // 这些字符在正则里都是元字符，走 contains 不应 panic
    for q in [".*", "(", ")", "[", "\\", "$^", "?*+"] {
        let _ = core.search(q.into(), None);
    }

    // 大小写不敏感
    let hits = core.search("note".into(), None);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, doc.id);
}

#[test]
fn search_snippet_does_not_split_multibyte() {
    let mut core = new_core("search_snippet");
    let nb = default_notebook(&core);
    let body = format!("{}{}{}", "前".repeat(200), "关键词", "后".repeat(200));
    core.create_document(&nb, "长文".into(), body, None).unwrap();

    let hits = core.search("关键词".into(), None);
    assert_eq!(hits.len(), 1);
    let s = &hits[0].snippet;
    assert!(s.contains("关键词"));
    // 命中词前后各 24 字 + 两个省略号
    assert!(s.chars().count() <= 24 + 3 + 24 + 2);
}

// ---------- 层级上限 ----------

#[test]
fn task_depth_limit_is_three_and_message_is_readable() {
    let mut core = new_core("task_depth");
    let t1 = core
        .create_task(None, "一".into(), String::new(), TaskPriority::Normal, None, None, None)
        .unwrap();
    let t2 = core
        .create_task(None, "二".into(), String::new(), TaskPriority::Normal, None, None, Some(t1.id.clone()))
        .unwrap();
    let t3 = core
        .create_task(None, "三".into(), String::new(), TaskPriority::Normal, None, None, Some(t2.id.clone()))
        .unwrap();
    assert_eq!(core.store().task_depth(&t3.id), 3);

    let err = core
        .create_task(None, "四".into(), String::new(), TaskPriority::Normal, None, None, Some(t3.id.clone()))
        .err()
        .expect("第 4 层必须被拒绝");
    // 判据 V09 要求显示「（4层）」：限制是 3 层父链，被拒的是第 4 层。
    // 这个 +1 在 store.rs 里是手写的，且与 folder 侧写法不同（那边不加），
    // 必须有断言把两边的差异钉住，否则改常量时文案会静默错位。
    assert_eq!(
        err.to_string(),
        "参数错误：已达到最大层级限制（4层）",
        "错误信息会被 UI 原样显示，层数不能与 folder 侧混同"
    );
}

#[test]
fn folder_depth_limit_is_three() {
    let mut core = new_core("folder_depth_edge");
    let nb = default_notebook(&core);
    let f1 = core.create_folder(&nb, "一".into(), None).unwrap();
    let f2 = core.create_folder(&nb, "二".into(), Some(f1.id.clone())).unwrap();
    let f3 = core.create_folder(&nb, "三".into(), Some(f2.id.clone())).unwrap();
    let err = core
        .create_folder(&nb, "四".into(), Some(f3.id.clone()))
        .err()
        .expect("第 4 层文件夹必须被拒绝");
    // 判据 V05 要求 UI **原样显示** core 的这句话，所以逐字锁住而不是 contains。
    // 此前只断言 contains("最大层级限制")，层数写错（3 写成 4）测试照样绿。
    assert_eq!(
        err.to_string(),
        "参数错误：已达到最大层级限制（3层）",
        "文案会被 UI 直接展示给用户"
    );
}

// ---------- 空标题 / 不存在的 id ----------

#[test]
fn empty_titles_are_rejected_but_empty_doc_title_gets_filled() {
    let mut core = new_core("empty_titles");
    let nb = default_notebook(&core);

    assert!(core
        .create_task(None, "   ".into(), String::new(), TaskPriority::Normal, None, None, None)
        .is_err());
    assert!(core.create_folder(&nb, " \t ".into(), None).is_err());
    assert!(core.create_task_list("  ".into(), None).is_err());

    // 文档允许先空标题（新建时为「未命名笔记」），有正文后自动补
    let doc = core.create_document(&nb, String::new(), String::new(), None).unwrap();
    assert_eq!(doc.title, "");
    let doc = core
        .update_document_content(&doc.id, "<p>正文首行</p>".into())
        .unwrap();
    assert_eq!(doc.title, "正文首行");
}

#[test]
fn unknown_ids_return_errors_instead_of_panicking() {
    let mut core = new_core("unknown_ids");
    assert!(core.update_document_content("nope", "x".into()).is_err());
    assert!(core.delete_document("nope").is_err());
    assert!(core.set_task_done("nope", true).is_err());
    assert!(core.delete_task("nope").is_err());
    assert!(core.delete_task_list("nope").is_err());
    assert!(core.rename_notebook("nope", "x".into()).is_err());
    assert!(core.document(&"x".repeat(10_000)).is_none());
    assert!(core.task_list(&"x".repeat(10_000)).is_none());
}

#[test]
fn task_list_resolution_falls_back_or_errors() {
    let mut core = new_core("task_list_resolve");
    // 空字符串视为「未指定」→ 落到默认清单
    let t = core
        .create_task(Some(String::new()), "空清单id".into(), String::new(), TaskPriority::Normal, None, None, None)
        .unwrap();
    assert_eq!(t.list_id, core.task_lists()[0].id);

    // 指定了不存在的清单 → 明确报错，不静默塞进默认清单
    let err = core
        .create_task(Some("tl_不存在".into()), "x".into(), String::new(), TaskPriority::Normal, None, None, None)
        .err()
        .expect("不存在的清单应报错");
    assert!(err.to_string().contains("任务清单"));
}

// ---------- 极端数据 ----------

#[test]
fn huge_document_roundtrips_and_is_searchable() {
    let path = temp_path("huge_doc");
    let mut core = NoteCore::open(&path).unwrap();
    let nb = default_notebook(&core);

    let body = format!("{}{}{}", "甲".repeat(400_000), "需要被搜到的词", "乙".repeat(400_000));
    assert!(body.len() > 1_200_000, "正文应超过 1 MB");
    let expected_chars = body.chars().count();
    let doc = core.create_document(&nb, "大文档".into(), body, None).unwrap();
    assert_eq!(doc.preview(120).chars().count(), 123, "120 字 + 省略号");

    drop(core);
    let core = NoteCore::open(&path).unwrap();
    let loaded = core.document(&doc.id).expect("大文档应能读回");
    assert_eq!(loaded.content.chars().count(), expected_chars);
    assert_eq!(core.search("需要被搜到的词".into(), None).len(), 1);
}

#[test]
fn extreme_due_dates_do_not_overflow_sorting() {
    let mut core = new_core("due_extremes");
    core.create_task(None, "无截止".into(), String::new(), TaskPriority::Normal, None, None, None)
        .unwrap();
    core.create_task(None, "最早".into(), String::new(), TaskPriority::Normal, Some(i64::MIN), None, None)
        .unwrap();
    core.create_task(None, "最晚".into(), String::new(), TaskPriority::Normal, Some(i64::MAX), None, None)
        .unwrap();

    let tasks = core.tasks(None, None);
    assert_eq!(tasks.len(), 3);
    assert_eq!(tasks[0].title, "最早");
    // 这条曾经是**侥幸绿**：早先截止键写成 `due_at.unwrap_or(i64::MAX)`，
    // 「无截止」与「截止在 i64::MAX」打平，靠 updated_at 决胜；本机每条都写一次
    // 盘、时间戳差 1 ms 所以顺序碰巧对，CI（Linux/tmpfs，同一毫秒建完）就翻了。
    // 现在截止键是 `(is_none, 值)`，「无截止」严格在最后，与时钟无关。
    // 同时间戳的确定性复现见 no_due_sorts_last_even_when_timestamps_collide。
    assert_eq!(tasks[2].title, "无截止", "无截止排在所有有截止的任务之后");
}

#[test]
fn no_due_sorts_last_even_when_timestamps_collide() {
    // CI（Linux，tmpfs）上连续 create_task 三条会在同一毫秒内写完，三条的
    // updated_at 完全相同。此时若 due 键把「无截止」当成 i64::MAX，它就和真把
    // 截止设在 i64::MAX 的任务在这个键上打平；往下唯一能决胜的 updated_at 也打平
    // —— 顺序退回稳定排序的落盘顺序，「无截止」于是排到最后。
    // 本机 Windows 每条都写一次盘、时间戳刚好差 1 ms，所以那条极端截止的用例
    // 一直是**侥幸**绿的（CI 2026-11-28 实测：left "最晚" / right "无截止"）。
    // 这里直接捏出三条同时间戳的任务复现 CI 的输入，不再依赖时钟粒度。
    let mut store = NoteStore::bootstrap();
    let now = 1_764_000_000_000i64;
    let mk = |id: &str, title: &str, due: Option<i64>| Task {
        id: id.into(),
        list_id: "default".into(),
        title: title.into(),
        note: String::new(),
        done: false,
        completed_at: None,
        reminder_at: None,
        priority: TaskPriority::Normal,
        due_at: due,
        parent_id: None,
        sort_order: 0,
        created_at: now,
        updated_at: now,
        owner_id: "u-1".into(),
    };
    store.tasks.push(mk("t1", "无截止", None));
    store.tasks.push(mk("t2", "最早", Some(i64::MIN)));
    store.tasks.push(mk("t3", "最晚", Some(i64::MAX)));

    let sorted = store.tasks_for(None);
    let titles: Vec<&str> = sorted.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, vec!["最早", "最晚", "无截止"], "时间戳全打平时顺序也必须确定");
}

#[test]
fn long_task_title_persists() {
    let path = temp_path("long_task_title");
    let mut core = NoteCore::open(&path).unwrap();
    let title = "超长任务标题".repeat(1_000); // 6000 字
    let t = core
        .create_task(None, title.clone(), String::new(), TaskPriority::High, None, None, None)
        .unwrap();
    drop(core);

    let core = NoteCore::open(&path).unwrap();
    assert_eq!(core.store().tasks[0].id, t.id);
    assert_eq!(core.store().tasks[0].title, title);
}

// ---------- 脏数据 ----------

#[test]
fn cyclic_parent_chain_does_not_hang() {
    // 正常接口造不出环，但数据文件可能被外部工具改坏。
    // 这里直接构造一个 a→b→a 的环，要求深度计算能自行收敛而不是死循环。
    let mut store = NoteStore::bootstrap();
    let now = 1_764_000_000_000i64;
    store.task_lists.push(TaskList {
        id: "default".into(),
        name: "默认清单".into(),
        color: "#2196F3".into(),
        sort_order: 0,
        is_default: true,
        created_at: now,
        updated_at: now,
        owner_id: "u-1".into(),
    });
    for (id, parent) in [("a", "b"), ("b", "a")] {
        store.tasks.push(Task {
            id: id.into(),
            list_id: "default".into(),
            title: id.into(),
            note: String::new(),
            done: false,
            completed_at: None,
            reminder_at: None,
            priority: TaskPriority::Normal,
            due_at: None,
            parent_id: Some(parent.into()),
            sort_order: 0,
            created_at: now,
            updated_at: now,
            owner_id: "u-1".into(),
        });
    }

    let depth = store.task_depth("a");
    assert!(depth <= 5, "成环时应提前收敛，实际 {depth}");

    // 落盘再读回也不能挂
    let path = temp_path("cyclic");
    persist::save(&path, &store).unwrap();
    let loaded = persist::load_or_bootstrap::<NoteStore>(&path).unwrap();
    assert!(loaded.task_depth("a") <= 5);
}

#[test]
fn orphan_tasks_are_moved_to_default_list_on_load() {
    // 清单被外部删掉、任务还指着它 —— 加载时应归入默认清单而不是消失
    let path = temp_path("orphan");
    let raw = r##"{
  "schema_version": 2,
  "notebooks": [{"id":"default","name":"默认笔记本","color":"#2196F3","parent_id":null,"sort_order":0,"is_expanded":true,"created_at":1,"updated_at":1}],
  "folders": [], "documents": [],
  "task_lists": [{"id":"default","name":"默认清单","color":"#2196F3","sort_order":0,"is_default":true,"created_at":1,"updated_at":1}],
  "tasks": [{"id":"tk_1","list_id":"tl_ghost","title":"孤儿任务","note":"","done":false,"priority":"Normal","due_at":null,"parent_id":null,"sort_order":0,"created_at":1,"updated_at":1}]
}"##;
    std::fs::write(&path, raw).unwrap();
    let core = NoteCore::open(&path).unwrap();
    let tasks = core.store().tasks.clone();
    assert_eq!(tasks.len(), 1, "孤儿任务不能丢");
    assert_eq!(tasks[0].list_id, "default", "应归入默认清单");
}

// ---------- Delta 正文（当前版本的存储形态） ----------

/// 新建时就把正文一起提交（UI 的实际做法），标题留空必须自动取正文首行。
///
/// 早先 `create_document` 完全没有自动标题逻辑，只有 `update_document_content` 有，
/// 于是「先建空笔记再写正文」能命名、「新建页里一次写完」反而永远没标题。
#[test]
fn create_document_with_body_fills_title() {
    let mut core = new_core("create_doc_auto_title");
    let nb = default_notebook(&core);

    let doc = core
        .create_document(
            &nb,
            String::new(),
            r#"[{"insert":"第一行正文\n第二行正文\n"}]"#.into(),
            None,
        )
        .unwrap();
    assert_eq!(doc.title, "第一行正文", "标题应取正文首行，且已剥掉 Delta 外壳");
}

/// 搜索片段与预览不能把 Quill 的 Delta JSON 原样漏给用户。
#[test]
fn search_and_preview_strip_quill_delta() {
    let mut core = new_core("delta_snippet");
    let nb = default_notebook(&core);

    core.create_document(
        &nb,
        "有一篇笔记".into(),
        r#"[{"insert":"前面一段话，里面有 Gamma 这个词，后面还有内容。"}]"#.into(),
        None,
    )
    .unwrap();

    let hits = core.search("Gamma".into(), None);
    let hit = hits.first().expect("应能搜到 Gamma");
    assert!(
        hit.snippet.contains("Gamma"),
        "片段里必须保留命中词，实际：{}",
        hit.snippet
    );
    assert!(
        !hit.snippet.contains("insert"),
        "片段不能漏出 Delta 的原始 JSON，实际：{}",
        hit.snippet
    );

    let doc = core.store().documents.first().unwrap();
    let preview = doc.preview(120);
    assert!(preview.contains("Gamma"));
    assert!(!preview.contains("insert"), "预览同样不能漏原始 JSON");
}
