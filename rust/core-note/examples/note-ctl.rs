//! `note-ctl` —— core-note 的**测试夹具**（cargo example，不是产品入口）。
//!
//! 为什么不是 CLI crate（D143）：note 的产品入口只有两个 —— 插件 zip 与可执行应用
//! （宿主内嵌 / standalone），都由 `LandcClientFrame/tooling/build-artifacts.sh` 出。
//! 验收脚本（drill / g1 / seed）以前借 `note-cli` 做「无头读写同一份 note.json」；
//! `note-cli` / `note-mcp` 已删，这个 example 只补脚本用得到的那几个最小子命令：
//! `add` / `task-add` / `task` / `stats` / `tasks` / `lists`。
//!
//! 它只调 `core-note`，与插件、宿主无关；不是发布产物。

use std::process::ExitCode;

use core_note::{AuthContext, NoteCore, TaskPriority};
use serde_json::{json, Value};

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let mut json_out = false;
    let mut db: Option<String> = None;
    let mut i = 0;
    let mut pos: Vec<String> = Vec::new();
    while i < raw.len() {
        let a = &raw[i];
        if a == "--json" {
            json_out = true;
            i += 1;
        } else if a == "--db" {
            db = raw.get(i + 1).cloned();
            i += 2;
        } else {
            pos.push(a.clone());
            i += 1;
        }
    }
    let Some(db) = db else {
        eprintln!("缺 --db <路径>");
        return ExitCode::from(2);
    };
    let Some(cmd) = pos.first().cloned() else {
        eprintln!("缺命令（add / task-add / task / stats / tasks / lists）");
        return ExitCode::from(2);
    };
    let tail: &[String] = &pos[1..];

    let mut core = match NoteCore::open(&db) {
        Ok(c) => c,
        Err(e) => return fail(json_out, "open_failed", &format!("打开库失败：{e}")),
    };
    let ctx = AuthContext::local();

    match cmd.as_str() {
        "stats" => {
            let s = core.read_as(&ctx).stats();
            if json_out {
                done(json!(s));
            } else {
                println!(
                    "笔记本 {}｜文件夹 {}｜文档 {}｜任务 {}（未完成 {}）",
                    s.notebooks, s.folders, s.documents, s.tasks, s.open_tasks
                );
                println!("资料库：{}", s.storage_path);
            }
            ExitCode::SUCCESS
        }
        "lists" => {
            let lists = core.read_as(&ctx).task_lists();
            if json_out {
                done(json!(lists));
            } else {
                for l in &lists {
                    println!("{}  {}", l.id, l.name);
                }
            }
            ExitCode::SUCCESS
        }
        "tasks" => {
            let tasks = core.read_as(&ctx).tasks(None, None);
            if json_out {
                done(json!({ "tasks": tasks }));
            } else {
                for t in &tasks {
                    println!("{}  {}{}", t.id, t.title, if t.done { "（已完成）" } else { "" });
                }
            }
            ExitCode::SUCCESS
        }
        "search" => {
            let query = tail.join(" ");
            if query.trim().is_empty() {
                return usage_err(json_out, "search 需要关键词");
            }
            let hits = core.read_as(&ctx).search(query, None);
            if json_out {
                done(json!({ "hits": hits }));
            } else {
                for h in &hits {
                    println!("{}  {}  {}", h.id, h.title, h.snippet);
                }
            }
            ExitCode::SUCCESS
        }
        "add" => {
            let (title, body) = match parse_title_and_body(tail) {
                Ok(v) => v,
                Err(m) => return usage_err(json_out, &m),
            };
            if title.trim().is_empty() {
                return usage_err(json_out, "add 需要标题");
            }
            let notebook = core
                .read_as(&ctx)
                .notebooks()
                .first()
                .map(|n| n.id.clone())
                .unwrap_or_else(|| "default".into());
            match core.write_as(&ctx).create_document(&notebook, title, body, None) {
                Ok(d) => {
                    if json_out {
                        done(json!(d));
                    } else {
                        println!("已创建：{}  {}", d.id, d.title);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(json_out, "core_error", &e.to_string()),
            }
        }
        "task-add" | "task" => {
            let (title, list, parent, priority) = match parse_task_args(tail) {
                Ok(v) => v,
                Err(m) => return usage_err(json_out, &m),
            };
            if title.trim().is_empty() {
                return usage_err(json_out, "task-add 需要标题");
            }
            match core.write_as(&ctx).create_task(
                list,
                title,
                String::new(),
                priority,
                None,
                None,
                parent,
            ) {
                Ok(t) => {
                    if json_out {
                        done(json!(t));
                    } else {
                        println!("已创建任务：{}  {}", t.id, t.title);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(json_out, "core_error", &e.to_string()),
            }
        }
        other => usage_err(json_out, &format!("未知命令：{other}")),
    }
}

/// 拆 `add` 的参数：`<标题...> [--body <文本|@->]`；`--` 之后全部当标题。
///
/// `--body @-` 从 stdin 读正文（验收脚本 `window-verify.mjs` / `equiv-note-plugin.sh`
/// 用这个形状：12000 字进 argv 会撞 Windows 的 Argument list too long）。
fn parse_title_and_body(tail: &[String]) -> Result<(String, String), String> {
    let mut title: Vec<String> = Vec::new();
    let mut body = String::new();
    let mut i = 0;
    let mut literal = false;
    while i < tail.len() {
        if literal {
            title.push(tail[i].clone());
            i += 1;
            continue;
        }
        match tail[i].as_str() {
            "--" => {
                literal = true;
                i += 1;
            }
            "--body" => {
                let v = tail.get(i + 1).cloned().ok_or("--body 需要一个值")?;
                if v == "@-" {
                    use std::io::Read;
                    let mut buf = String::new();
                    std::io::stdin().read_to_string(&mut buf).map_err(|e| format!("读 stdin 失败：{e}"))?;
                    body = buf;
                } else {
                    body = v;
                }
                i += 2;
            }
            a if a.starts_with("--") => {
                return Err(format!("不认识的选项：{a}"));
            }
            a => {
                title.push(a.to_string());
                i += 1;
            }
        }
    }
    Ok((title.join(" "), body))
}

/// 拆 `task-add` 的参数：`<标题...> [--list <id>] [--parent <id>] [--priority <p>]`。
fn parse_task_args(tail: &[String]) -> Result<(String, Option<String>, Option<String>, TaskPriority), String> {
    let mut title: Vec<String> = Vec::new();
    let mut list: Option<String> = None;
    let mut parent: Option<String> = None;
    let mut priority = TaskPriority::Normal;
    let mut i = 0;
    while i < tail.len() {
        match tail[i].as_str() {
            "--list" => {
                list = Some(tail.get(i + 1).cloned().ok_or("--list 需要一个值")?);
                i += 2;
            }
            "--parent" => {
                parent = Some(tail.get(i + 1).cloned().ok_or("--parent 需要一个值")?);
                i += 2;
            }
            "--priority" => {
                let v = tail.get(i + 1).ok_or("--priority 需要一个值")?;
                priority = match v.to_lowercase().as_str() {
                    "none" => TaskPriority::None,
                    "low" => TaskPriority::Low,
                    "normal" | "medium" => TaskPriority::Normal,
                    "high" => TaskPriority::High,
                    "urgent" => TaskPriority::Urgent,
                    other => return Err(format!("不认识的优先级：{other}")),
                };
                i += 2;
            }
            a if a.starts_with("--") => return Err(format!("不认识的选项：{a}")),
            a => {
                title.push(a.to_string());
                i += 1;
            }
        }
    }
    Ok((title.join(" "), list, parent, priority))
}

fn done(data: Value) {
    println!("{}", json!({ "ok": true, "data": data }));
}

fn fail(json_out: bool, kind: &str, msg: &str) -> ExitCode {
    if json_out {
        println!("{}", json!({ "ok": false, "error": { "kind": kind, "message": msg } }));
    } else {
        eprintln!("{msg}");
    }
    ExitCode::from(1)
}

fn usage_err(json_out: bool, msg: &str) -> ExitCode {
    if json_out {
        println!("{}", json!({ "ok": false, "error": { "kind": "usage", "message": msg } }));
    } else {
        eprintln!("{msg}");
    }
    ExitCode::from(2)
}
