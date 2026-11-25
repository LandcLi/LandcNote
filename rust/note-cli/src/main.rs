//! 命令行壳：证明 `core-note` 不依赖 Flutter，任何宿主都能直接嵌入。
//!
//! 用法：
//! ```text
//! note-cli --db ./note.json list
//! note-cli --db ./note.json add 会议纪要          # 标题来自参数
//! note-cli --db ./note.json search rust
//! note-cli --db ./note.json stats
//! ```
//!
//! Flutter 端写入的文件，用同一条命令即可读到——这就是「一套 core 两端共用」。

use std::process::ExitCode;

use core_note::{NoteCore, TaskPriority};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (db, rest) = match parse_db(&args) {
        Some(v) => v,
        None => {
            eprintln!("{}", usage());
            return ExitCode::from(2);
        }
    };

    let mut core = match NoteCore::open(&db) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("打开资料库失败：{e}");
            return ExitCode::FAILURE;
        }
    };

    let Some(command) = rest.first().map(|s| s.as_str()) else {
        print_all(&core);
        return ExitCode::SUCCESS;
    };

    let result = match command {
        "list" => {
            print_all(&core);
            Ok(())
        }
        "add" => {
            let title = rest[1..].join(" ");
            if title.trim().is_empty() {
                Err("add 需要标题".to_string())
            } else {
                let notebook = core.notebooks().first().map(|n| n.id.clone()).unwrap_or_else(|| "default".into());
                core.create_document(&notebook, title, String::new(), None)
                    .map(|d| println!("已创建：{}  {}", d.id, d.title))
                    .map_err(|e| e.to_string())
            }
        }
        "show" => match rest.get(1) {
            None => Err("show 需要文档 id".to_string()),
            Some(id) => core
                .document(id)
                .map(|d| {
                    println!("标题：{}", d.title);
                    println!("更新：{}", d.updated_at);
                    println!("---");
                    println!("{}", d.preview(10_000));
                })
                .ok_or_else(|| format!("文档不存在：{id}")),
        },
        "search" => {
            let query = rest[1..].join(" ");
            let hits = core.search(query, None);
            if hits.is_empty() {
                println!("无匹配");
            }
            for hit in hits {
                println!("[{}] {} — {}", kind_label(hit.kind), hit.title, hit.snippet);
            }
            Ok(())
        }
        "task" => {
            let title = rest[1..].join(" ");
            core.create_task(None, title, String::new(), TaskPriority::Normal, None, None, None)
                .map(|t| println!("已创建任务：{}  {}", t.id, t.title))
                .map_err(|e| e.to_string())
        }
        "stats" => {
            let s = core.stats();
            println!("笔记本 {}｜文件夹 {}｜文档 {}｜任务 {}（未完成 {}）", s.notebooks, s.folders, s.documents, s.tasks, s.open_tasks);
            println!("资料库：{}", s.storage_path);
            Ok(())
        }
        "-h" | "--help" | "help" => {
            println!("{}", usage());
            Ok(())
        }
        other => Err(format!("未知命令：{other}")),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}

fn kind_label(kind: core_note::SearchKind) -> &'static str {
    match kind {
        core_note::SearchKind::Document => "笔记",
        core_note::SearchKind::Task => "任务",
    }
}

fn print_all(core: &NoteCore) {
    for notebook in core.notebooks() {
        println!("📓 {}", notebook.name);
        for folder in core.child_folders(&notebook.id, None) {
            println!("  📁 {}", folder.name);
        }
        for doc in core.documents_in_folder(&notebook.id, None) {
            println!("  📄 {}  [{}]", doc.title, doc.id);
        }
    }
}

fn parse_db(args: &[String]) -> Option<(String, Vec<String>)> {
    let mut db = std::env::var("LANDCNOTE_DB").unwrap_or_else(|_| "landc_note.json".to_string());
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--db" {
            db = args.get(i + 1)?.clone();
            i += 2;
        } else {
            rest.push(args[i].clone());
            i += 1;
        }
    }
    Some((db, rest))
}

fn usage() -> String {
    "用法: note-cli [--db <路径>] <命令>\n\
     命令:\n\
     \x20 list            列出笔记本与笔记\n\
     \x20 add <标题>      新建笔记\n\
     \x20 show <id>       查看笔记正文\n\
     \x20 search <关键词> 全局搜索\n\
     \x20 task <标题>     新建待办\n\
     \x20 stats           资料库统计\n\
     环境变量 LANDCNOTE_DB 可指定默认资料库路径。"
        .to_string()
}
