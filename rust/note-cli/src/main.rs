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
//!
//! `--db` 是「打开或创建」：路径不存在会先建一个空库（只读命令也一样），
//! 所以不要拿它探测文件在不在。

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
        "tasks" => {
            print_tasks(&core, rest.get(1).map(|s| s.as_str()));
            Ok(())
        }
        "lists" => {
            for list in core.task_lists() {
                let total = core.tasks(Some(list.id.clone()), None).len();
                let marker = if list.is_default { "*" } else { " " };
                println!("{marker} {}（顶层 {total} 项）", list.name);
            }
            Ok(())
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

    // 落盘时若发现磁盘被别人（桌面端、另一个终端）改过，把合并结果说清楚，
    // 免得用户看到「怎么突然多了几条」时以为是 bug。
    let merge = core.last_merge_report();
    if !merge.is_clean() {
        eprintln!("已与磁盘合并：{}", merge.summary());
    }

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

/// 按清单分组打印任务树；`only` 为清单 id 时只看该清单。
fn print_tasks(core: &NoteCore, only: Option<&str>) {
    let lists: Vec<_> = core
        .task_lists()
        .into_iter()
        .filter(|l| only.map_or(true, |id| l.id == id))
        .collect();

    if lists.is_empty() {
        match only {
            Some(id) => println!("清单不存在：{id}"),
            None => println!("（无清单）"),
        }
        return;
    }

    for list in lists {
        let open = count_open(core, &list.id, None);
        let suffix = if list.is_default { "（默认）" } else { "" };
        println!("{}{}", list.name, suffix);
        println!("  未完成 {open} 项");
        if open == 0 && core.tasks(Some(list.id.clone()), None).is_empty() {
            println!("  （空）");
        } else {
            print_task_tree(core, &list.id, None, 1);
        }
        println!();
    }
}

fn print_task_tree(core: &NoteCore, list_id: &str, parent: Option<&str>, depth: usize) {
    let children = core.tasks(Some(list_id.to_string()), parent.map(|s| s.to_string()));
    for task in children {
        let mark = if task.done { "[x]" } else { "[ ]" };
        let due = match task.due_at {
            Some(ts) => {
                let late = !task.done && ts < now_ms();
                format!("  截止 {}{}", fmt_local(ts), if late { "（已逾期）" } else { "" })
            }
            None => String::new(),
        };
        println!(
            "{}{} {}{}{}",
            "  ".repeat(depth),
            mark,
            task.title,
            priority_label(task.priority),
            due
        );
        print_task_tree(core, list_id, Some(&task.id), depth + 1);
    }
}

fn count_open(core: &NoteCore, list_id: &str, parent: Option<&str>) -> usize {
    core.tasks(Some(list_id.to_string()), parent.map(|s| s.to_string()))
        .iter()
        .map(|t| usize::from(!t.done) + count_open(core, list_id, Some(&t.id)))
        .sum()
}

fn priority_label(p: TaskPriority) -> &'static str {
    match p {
        TaskPriority::None => "",
        TaskPriority::Low => "  ·低",
        TaskPriority::Normal => "",
        TaskPriority::High => "  !高",
        TaskPriority::Urgent => "  !!紧急",
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 把 Unix 毫秒按 UTC+8 折成「年-月-日 时:分」。
///
/// 标准库没有本地时区支持，加依赖只为格式化不值当；这个 CLI 面向中文环境，
/// 固定按东八区显示比显示原始时间戳有用得多。
fn fmt_local(ms: i64) -> String {
    let secs = ms.div_euclid(1000) + 8 * 3600;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60
    )
}

/// Howard Hinnant 的 days-to-civil 算法（无依赖实现公历换算）。
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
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
     \x20 task <标题>     新建待办（进默认清单）\n\
     \x20 tasks [清单id] 按清单分组列出任务树\n\
     \x20 lists           列出任务清单\n\
     \x20 stats           资料库统计\n\
     环境变量 LANDCNOTE_DB 可指定默认资料库路径。\n\
     \x20注意：--db 指向不存在的路径会先建一个空库（打开或创建），\n\
     \x20只读命令（list/search/stats）也一样，别用它探测文件在不在。"
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::fmt_local;

    #[test]
    fn fmt_local_matches_utc8() {
        assert_eq!(fmt_local(0), "1970-01-01 08:00");
        assert_eq!(fmt_local(1_700_000_000_000), "2023-11-15 06:13");
        assert_eq!(fmt_local(1_764_000_000_000), "2025-11-25 00:00");
        // 跨年边界：2025-12-31 16:00 UTC = 2026-01-01 00:00 +08
        assert_eq!(fmt_local(1_767_196_800_000), "2026-01-01 00:00");
    }
}
