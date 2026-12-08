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
//!
//! # 带票运行
//!
//! ```text
//! note-cli --db ./note.json --pubkey <64 hex[,64 hex...]|@文件> --revocations ./revocations.txt \
//!          --ticket <base64url.base64url> tasks --json
//! ```
//!
//! 不给 `--ticket` 时是本地系统身份（全权），这是产品语义：单机可离线用。
//! 给了票就只剩票里的能力，且每条命令开头查一次撤销表 —— 不缓存。
//!
//! # 票里的 `created_after` 会真的过滤结果
//!
//! 带 `note:read?created_after=-30d` 的票，读到的集合比不带票少 —— 越界的单条读
//! 返回「找不到」（与不存在同形，不告诉你「有但你不能看」），`search` 与 `stats`
//! 同口径。读命令的覆盖口径是「票覆盖其中任意一样就放行，没给的那部分显示为空」：
//! 否则一张只读笔记的票连 `stats` 都跑不了，票就成了废纸。
//! 写命令相反，缺一条就是不能写（拒得干脆）。见 `Gate`。

use std::process::ExitCode;

use core_note::ticket::ed25519::KeyRing;
use core_note::ticket::res;
use core_note::ticket::ReadScope;
use core_note::{
    verify_ticket, Action, AuthContext, CoreError, Denied, Document, FileRevocations, Folder,
    NoteCore, Notebook, ReadBounds, ReadView, Resource, SearchKind, Task, TaskList, TaskPriority,
};
use serde_json::{json, Value};

/// 退出码。这是对外契约（MCP 要据此分流），不要随手指改。
///
/// | 码 | 含义 |
/// |---|---|
/// | 0 | `ok: true` |
/// | 1 | `ok: false` + `error`，业务错误：找不到、参数非法、读写失败 |
/// | 2 | `ok: false` + `denied`，权限拒绝（票不覆盖 / 已撤销 / 不可达） |
/// | 3 | 用法错误：命令不认识、参数缺失、要 `--yes` 没给 |
const EXIT_OK: u8 = 0;
const EXIT_ERR: u8 = 1;
/// 只由 `Denied` 产生。**业务错误永远不会用这个码**（D015）。
const EXIT_DENIED: u8 = 2;
const EXIT_USAGE: u8 = 3;

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    // `--json` 是全局开关，允许出现在任意位置。
    let (json, raw) = take_switch(&raw, "--json");
    let (ticket, raw) = take_option(&raw, "--ticket");
    let (pubkey, raw) = take_option(&raw, "--pubkey");
    let (revocations, raw) = take_option(&raw, "--revocations");
    // 调用方指定的追踪 id。**协议上 `request_id` 是「两端日志对齐」用的，
    // 那它就该由请求方给**；数据平面自己造一个，对齐就只能靠时间戳猜。
    // 不给时仍自己生成（桌面端、手工命令走这条路，行为不变）。
    let (request_id, raw) = take_option(&raw, "--request-id");
    // 本次调用声称代表谁（05 要素二的 `on_behalf_of` 入口）。
    // 不给时以票声明的身份行事 —— 票本身就是真相，`--as` 是**额外的**声明，
    // 用来把「调用方以为代的是谁」与「票上写的是谁」对齐。
    let (act_as, raw) = take_option(&raw, "--as");

    let (db, rest) = match parse_db(&raw) {
        Some(v) => v,
        None => {
            eprintln!("{}", usage());
            return ExitCode::from(EXIT_USAGE);
        }
    };

    // 票先验，再开库。顺序有意：一张无效的票不该先碰一次磁盘。
    let ctx = match build_ctx(ticket, pubkey, revocations, act_as, &db) {
        Ok(c) => c,
        Err(Fail::Usage(m)) => return finish(Outcome::Usage(m), json, request_id.as_deref(), None),
        Err(Fail::Denied(d)) => {
            return finish(Outcome::Denied(d), json, request_id.as_deref(), None)
        }
    };

    let mut core = match NoteCore::open(&db) {
        Ok(c) => c,
        Err(e) => return fatal(json, "open_failed", &format!("打开资料库失败：{e}")),
    };

    let outcome = run(&mut core, &rest, json, &ctx);

    // 「这次能看见什么」必须在**跑完命令之后**求：`bounds` 的锚点是调用时刻，
    // 与 `run` 里那次求值同源（同一毫秒都不一定，但 `-Nd` 的粒度是天，无影响）。
    let meta = visible_meta(ctx.read_bounds(&res::all(), now_ms()));

    // 落盘时若发现磁盘被别人（桌面端、另一个终端）改过，把合并结果说清楚，
    // 免得用户看到「怎么突然多了几条」时以为是 bug。
    // --json 时必须闭嘴：stdout 只允许一个 JSON 对象，多一行提示就 diff 不过。
    let merge = core.last_merge_report();
    if !merge.is_clean() && !json {
        eprintln!("已与磁盘合并：{}", merge.summary());
    }

    finish(outcome, json, request_id.as_deref(), meta)
}

/// 一条命令的结果。
///
/// 老命令的人类可读输出原样保留在 `Done` 分支里 —— `g1-runs/` 的验证记录和
/// `g1.sh` 都引用过那些输出（含 `head -1` 取首行），不能因为加了 `--json` 就变样。
enum Outcome {
    /// 已经用 `println!` 打印完毕
    Done,
    /// 同一份结果的两种形态：`--json` 用 `data`，否则逐行打印 `text`
    Data { text: Vec<String>, data: Value },
    /// 业务错误
    Err { kind: &'static str, msg: String },
    /// 权限拒绝（退出码 2）。只由票这一条链路产生，业务错误永远不会落在这里。
    Denied(Denied),
    /// 用法错误（退出码 3，与「权限拒绝」严格分开）
    Usage(String),
}

fn finish(out: Outcome, json: bool, request_id: Option<&str>, meta: Option<Value>) -> ExitCode {
    match out {
        Outcome::Done => ExitCode::from(EXIT_OK),
        Outcome::Data { text, data } => {
            if json {
                // `meta` 只在**票真的缩小了可见范围**时出现（见 `visible_meta`）。
                // 不加票时它恒为 `None`，所以无票输出与改造前逐字节相同 ——
                // CLI/MCP 契约脚本的逐字节基线不用改。
                let mut v = json!({"ok": true, "data": data});
                if let Some(m) = meta {
                    v["meta"] = m;
                }
                print_json(&v);
            } else {
                for line in text {
                    println!("{line}");
                }
            }
            ExitCode::from(EXIT_OK)
        }
        Outcome::Err { kind, msg } => {
            if json {
                // 错误也写 stdout：让 MCP 只读一个流，`cmp` 才能逐字节比对。
                //
                // 错误也带 `meta`：一张只覆盖 `task:read` 的票跑 `tasks` 会以
                // 「（无清单）」失败 —— 真正的因是 `task_lists` 不可见。
                // 不带 meta 的话，「看不到清单」和「真的没有清单」是同一句话。
                let mut v = json!({"ok": false, "error": {"kind": kind, "message": msg}});
                if let Some(m) = meta {
                    v["meta"] = m;
                }
                print_json(&v);
            } else {
                eprintln!("{msg}");
            }
            ExitCode::from(EXIT_ERR)
        }
        Outcome::Denied(d) => {
            let d = with_request_id(d, request_id);
            let msg = d.to_string();
            if json {
                // `denied` 是协议层形状（05 要素四），由 CLI 原样透出；
                // MCP 将来逐字节转发它，不重新包装。
                print_json(&json!({
                    "ok": false,
                    "error": { "kind": "denied", "denied": d, "message": msg }
                }));
            } else {
                eprintln!("拒绝：{msg}");
            }
            ExitCode::from(EXIT_DENIED)
        }
        Outcome::Usage(msg) => {
            if json {
                print_json(&json!({"ok": false, "error": {"kind": "usage", "message": msg}}));
            } else {
                eprintln!("{msg}");
                eprintln!("{}", usage());
            }
            ExitCode::from(EXIT_USAGE)
        }
    }
}

/// 把调用方指定的 `request_id` 盖到拒绝回执上。
///
/// **只动这一个字段**：`reason` / `retryable` 一个字都不改，所以
/// 「MCP 与 CLI 对同一请求返回逐字节相同」不再是「除 request_id 外相同」——
/// 两边给同一个 id，就是真的逐字节。
///
/// 这也是把 `request_id` 从「数据平面的自增标记」纠正成「请求方给的追踪号」：
/// 05 要素四写它是「便于两端日志对齐」，那两端就该是**同一个值**，
/// 各自生成一个根本对不齐，只能靠时间戳猜。
fn with_request_id(mut d: Denied, rid: Option<&str>) -> Denied {
    if let Some(id) = rid {
        d.request_id = id.to_string();
    }
    d
}

/// 打开资料库就失败时的出口。此时还没有 core，走不了 `Outcome`。
fn fatal(json: bool, kind: &'static str, msg: &str) -> ExitCode {
    if json {
        print_json(&json!({"ok": false, "error": {"kind": kind, "message": msg}}));
    } else {
        eprintln!("{msg}");
    }
    ExitCode::from(EXIT_ERR)
}

/// 紧凑 JSON + 换行。不 pretty：MCP 要 `cmp` 逐字节相同，多一个空白就是一个差异。
fn print_json(v: &Value) {
    println!("{v}");
}

/// 把「这次调用能看见什么」写进输出的 `meta`。
///
/// # 它修的是什么
///
/// 2026-11-30 的真实对话里，一张带 `created_after=-30d` 的票挡掉了 10 月那两条，
/// 模型看到 3 条就答「你的待办有 3 条」。**数据没错，对世界的描述不完整** ——
/// 模型不知道自己视野被缩小，于是把「我能看到 3 条」说成「一共 3 条」。
/// 这是「成功但答错」的温和版：退出码 0、JSON 合法、只是答案错。
///
/// 判据因此不是「多给一个字段」，而是**模型有没有可能知道**。所以给两样东西：
/// 结构化的 `visible_range`（可被脚本逐项断言）+ 一句 `note`（模型会照抄进回答）。
///
/// # 为什么无票时整个 `meta` 都不出现
///
/// `is_unbounded()` 为真 = 与不带票看到的完全一致，此时 `meta` 只是噪声，
/// 而且会让「CLI 与 MCP 逐字节相同」的既有基线全部要重写。
/// 只在**约束真的生效**时加，无票输出与改造前逐字节相同。
/// # 为什么写相对窗口（`-30d`）而不是绝对时间戳
///
/// 第一版写的是绝对时间（`since 2026-11-01 09:17`），结果 `mcp-contract.sh`
/// 偶发假红：`floor = now - 30d` 随调用时刻漂移，两次 CLI 调用跨过一次整分钟，
/// 格式化出来的字节就不同 —— 而「MCP 与 CLI 逐字节相同」正是这条契约的核心。
///
/// **这不是测试不够宽容，是字段选错了。** 一个「每次调用都在变」的值放在
/// 被逐字节比对的输出里，等于把时钟写进了契约。相对形式既稳定，又更接近
/// 用户能听懂的说法（「我只能看到最近 30 天」）。
fn visible_meta(bounds: ReadBounds) -> Option<Value> {
    if bounds.is_unbounded() {
        return None;
    }
    let mut range = serde_json::Map::new();
    // 按天数归并：一张票里五个资源通常共用同一个 `-Nd`，逐项写五遍是噪声。
    let mut since: Vec<(u32, Vec<&str>)> = Vec::new();
    let mut denied: Vec<&str> = Vec::new();
    for (key, scope) in [
        // 键名是**对外契约**（`--json` 的 `visible_range`、MCP 的逐字节比对），
        // 迁移时一个字都没改；改的只是怎么从 bounds 里取 —— kit 的 ReadBounds
        // 按资源名存，所以这里显式传名字。
        ("notebooks", bounds.scope(res::notebook())),
        ("folders", bounds.scope(res::folder())),
        ("documents", bounds.scope(res::note())),
        ("tasks", bounds.scope(res::task())),
        ("task_lists", bounds.scope(res::task_list())),
    ] {
        let text = match scope {
            ReadScope::All => "all".to_string(),
            ReadScope::Denied => {
                denied.push(key);
                "denied".to_string()
            }
            ReadScope::Since { days, .. } => {
                match since.iter_mut().find(|(d, _)| *d == days) {
                    Some((_, keys)) => keys.push(key),
                    None => since.push((days, vec![key])),
                }
                format!("-{days}d")
            }
        };
        range.insert(key.to_string(), Value::String(text));
    }

    let mut parts: Vec<String> = Vec::new();
    for (days, keys) in &since {
        parts.push(format!("{} 只覆盖最近 {} 天", keys.join("/"), days));
    }
    if !denied.is_empty() {
        parts.push(format!(
            "{} 完全不可见（票里没有这项读权限）",
            denied.join("/")
        ));
    }
    let note = format!(
        "本票缩小了可见范围（窗口按调用时刻往前算）：{}。范围外的记录不会出现在结果里，\
         也不代表不存在 —— 回答时请说「我能看到 N 条」，而不是「一共 N 条」。",
        parts.join("；")
    );

    Some(json!({ "visible_range": Value::Object(range), "note": note }))
}

fn run(core: &mut NoteCore, rest: &[String], json: bool, ctx: &AuthContext) -> Outcome {
    let Some(cmd) = rest.first().map(|s| s.as_str()) else {
        print_all(core.read_as(ctx));
        return Outcome::Done;
    };
    let tail = &rest[1..];

    // 覆盖检查在命令入口做**一次**（不是每条记录一次）。05 要素三定的粒度。
    // 位置在 match 之前，所以新增命令时只要在 `requirements` 里写一行就不会漏 ——
    // 漏写的后果由 `cli-contract.sh` 里那条「未知命令映射」断言兜住。
    if let Some(gate) = requirements(cmd) {
        match gate {
            Gate::All(reqs) => {
                for (resource, action) in reqs {
                    if let Err(d) = ctx.allows(Resource::new(*resource), *action) {
                        return Outcome::Denied(d);
                    }
                }
            }
            // 读命令：票覆盖其中**任意一样**就放行，没给的那部分由视图层返回空。
            // 一条都不覆盖才拒 —— 否则「只有 note:read 的票」连搜索都用不了，
            // 而票的本意是「限定范围」，不是「要么全有要么全无」。
            Gate::Any(reqs) => {
                if reqs.iter().all(|(r, a)| ctx.allows(Resource::new(*r), *a).is_err()) {
                    let (r, a) = reqs[0];
                    return Outcome::Denied(ctx.allows(Resource::new(r), a).unwrap_err());
                }
            }
        }
    }

    match cmd {
        // ---------- 读 ----------
        "list" => {
            if json {
                // 07 把 list 标为待弃用且「保持现状」；它打印的是三层嵌套的人类可读树，
                // 没有对应的数据形状。与其临时发明一个，不如明确指路。
                return Outcome::Usage(
                    "list 是待弃用命令，不产结构化输出；请改用 lists / tasks / show / search".into(),
                );
            }
            print_all(core.read_as(ctx));
            Outcome::Done
        }
        "show" => {
            let p = match parse_cmd(tail, &[]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let Some(id) = p.pos.first().map(|s| s.as_str()) else {
                return Outcome::Usage("show 需要文档 id".into());
            };
            match core.read_as(ctx).document(id) {
                None => Outcome::Err {
                    kind: "not_found",
                    msg: format!("文档不存在：{id}"),
                },
                Some(d) => {
                    if json {
                        // data 给完整的 Document，不做字段裁剪：
                        // 裁剪会多一层映射，下次模型加字段时 CLI 就悄悄漏掉。
                        return Outcome::Data {
                            text: vec![],
                            data: json!(d),
                        };
                    }
                    println!("标题：{}", d.title);
                    println!("更新：{}", d.updated_at);
                    println!("---");
                    println!("{}", d.preview(10_000));
                    Outcome::Done
                }
            }
        }
        "search" => {
            let p = match parse_cmd(tail, &[]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            // 刻意不支持 --since：SearchHit 只有 updated_at，而 tasks 的 --since 对齐票据的
            // created_after。同名不同义比少一个开关危险得多，宁可不给。
            if p.value("--since").is_some() {
                return Outcome::Usage(
                    "search 暂不支持 --since（SearchHit 只有 updated_at，与 --since 的 created_at 语义不同）；请用 tasks --since".into(),
                );
            }
            let kind = match p.value("--kind") {
                None => None,
                Some(k) => match k.to_ascii_lowercase().as_str() {
                    "doc" | "document" | "笔记" => Some(SearchKind::Document),
                    "task" | "任务" => Some(SearchKind::Task),
                    other => {
                        return Outcome::Usage(format!(
                            "--kind 只接受 doc|task，收到 {other}"
                        ))
                    }
                },
            };
            let query = p.pos.join(" ");
            let hits: Vec<_> = core.read_as(ctx)
                .search(query, None)
                .into_iter()
                .filter(|h| kind.map_or(true, |k| h.kind == k))
                .collect();

            if json {
                return Outcome::Data {
                    text: vec![],
                    data: json!({"hits": hits}),
                };
            }
            if hits.is_empty() {
                println!("无匹配");
            }
            for hit in hits {
                println!("[{}] {} — {}", kind_label(hit.kind), hit.title, hit.snippet);
            }
            Outcome::Done
        }
        "tasks" => {
            let p = match parse_cmd(tail, &["--open", "--tree"]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let filter = match task_filter(&p) {
                Ok(f) => f,
                Err(m) => return Outcome::Usage(m),
            };
            // `--list` 与位置参数等价（老用法 `tasks <清单id>` 不动）
            let only = p
                .value("--list")
                .map(|s| s.to_string())
                .or_else(|| p.pos.first().cloned());

            if !json {
                print_tasks(core.read_as(ctx), only.as_deref(), &filter);
                return Outcome::Done;
            }

            let lists: Vec<_> = core.read_as(ctx)
                .task_lists()
                .into_iter()
                .filter(|l| only.as_deref().map_or(true, |id| l.id == id))
                .collect();
            if lists.is_empty() {
                return match only {
                    Some(id) => Outcome::Err {
                        kind: "not_found",
                        msg: format!("清单不存在：{id}"),
                    },
                    None => Outcome::Err {
                        kind: "not_found",
                        msg: "（无清单）".into(),
                    },
                };
            }
            let tree = p.flag("--tree");
            let mut out = Vec::new();
            for list in lists {
                if tree {
                    let tasks = task_subtree(core.read_as(ctx), &list.id, None, &filter);
                    out.push(json!({
                        "id": list.id, "name": list.name, "is_default": list.is_default,
                        "open_count": count_open(core.read_as(ctx), &list.id, None, &filter),
                        "tasks": tasks,
                    }));
                } else {
                    for t in flat_tasks(core.read_as(ctx), &list.id, &filter) {
                        out.push(json!(t));
                    }
                }
            }
            Outcome::Data {
                text: vec![],
                data: if tree {
                    json!({"lists": out})
                } else {
                    json!({"tasks": out})
                },
            }
        }
        "lists" => {
            let p = match parse_cmd(tail, &[]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let _ = p;
            let all = TaskFilter::default();
            if json {
                let lists: Vec<_> = core.read_as(ctx)
                    .task_lists()
                    .into_iter()
                    .map(|l| {
                        let open = count_open(core.read_as(ctx), &l.id, None, &all);
                        // 这里用显式字段而不是 json!(l)：open_count 是派生值，
                        // 直接序列化 TaskList 会漏掉它。
                        json!({
                            "id": l.id, "name": l.name, "color": l.color,
                            "is_default": l.is_default, "sort_order": l.sort_order,
                            "open_count": open,
                            "created_at": l.created_at, "updated_at": l.updated_at,
                        })
                    })
                    .collect();
                return Outcome::Data {
                    text: vec![],
                    data: json!({"lists": lists}),
                };
            }
            for list in core.read_as(ctx).task_lists() {
                let total = core.read_as(ctx).tasks(Some(list.id.clone()), None).len();
                let marker = if list.is_default { "*" } else { " " };
                println!("{marker} {}（顶层 {total} 项）", list.name);
            }
            Outcome::Done
        }
        "stats" => {
            let p = match parse_cmd(tail, &[]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let _ = p;
            let s = core.read_as(ctx).stats();
            if json {
                return Outcome::Data {
                    text: vec![],
                    data: json!(s),
                };
            }
            println!("笔记本 {}｜文件夹 {}｜文档 {}｜任务 {}（未完成 {}）", s.notebooks, s.folders, s.documents, s.tasks, s.open_tasks);
            println!("资料库：{}", s.storage_path);
            Outcome::Done
        }

        "export" => {
            let p = match parse_cmd(tail, &[]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let format = match p.value("--format").map(|s| s.to_ascii_lowercase()) {
                None => ExportFormat::Json,
                Some(f) => match f.as_str() {
                    "json" => ExportFormat::Json,
                    "md" | "markdown" => ExportFormat::Markdown,
                    other => {
                        return Outcome::Usage(format!("--format 只接受 json|md，收到 {other}"))
                    }
                },
            };
            let out = p.value("--out").map(|s| s.to_string());
            // markdown 只有一种形态（文本），塞进 `{ok,data}` 就不是 markdown 了。
            // 与其悄悄把正文塞进 JSON 字符串（调用方还得再解一层），不如直接拒。
            if format == ExportFormat::Markdown && json {
                return Outcome::Usage(
                    "--json 与 --format md 不能同用（markdown 是文本，不是 data）".into(),
                );
            }

            let view = core.read_as(ctx);
            let snap = collect_export(view);

            if format == ExportFormat::Markdown {
                let md = export_markdown(&snap);
                if let Some(path) = out {
                    if let Err(e) = std::fs::write(&path, md.as_bytes()) {
                        return Outcome::Err {
                            kind: "io",
                            msg: format!("写入 {path} 失败：{e}"),
                        };
                    }
                    println!("已导出 {}（{} 字节）", path, md.len());
                } else {
                    print!("{md}");
                }
                return Outcome::Done;
            }

            let body = json!({
                "schema": "landc-note/1",
                "notebooks": snap.notebooks,
                "folders": snap.folders,
                "documents": snap.documents,
                "task_lists": snap.task_lists,
                "tasks": snap.tasks,
            });

            match out {
                None => Outcome::Data {
                    text: vec![],
                    data: body,
                },
                Some(path) => {
                    // 落盘的是一份**能再读回来**的快照，不套 `{ok,data}` 信封 ——
                    // 它是数据，不是一次调用的响应。
                    let text = match serde_json::to_string_pretty(&body) {
                        Ok(t) => t,
                        Err(e) => {
                            return Outcome::Err {
                                kind: "io",
                                msg: format!("序列化失败：{e}"),
                            }
                        }
                    };
                    if let Err(e) = std::fs::write(&path, text.as_bytes()) {
                        return Outcome::Err {
                            kind: "io",
                            msg: format!("写入 {path} 失败：{e}"),
                        };
                    }
                    Outcome::Data {
                        text: vec![format!("已导出 {}（{} 字节）", path, text.len())],
                        data: json!({
                            "path": path,
                            "bytes": text.len(),
                            "notebooks": body["notebooks"].as_array().map_or(0, |a| a.len()),
                            "documents": body["documents"].as_array().map_or(0, |a| a.len()),
                            "task_lists": body["task_lists"].as_array().map_or(0, |a| a.len()),
                            "tasks": body["tasks"].as_array().map_or(0, |a| a.len()),
                        }),
                    }
                }
            }
        }

        // ---------- 写：笔记 ----------
        "add" => {
            let p = match parse_cmd(tail, &[]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let title = p.pos.join(" ");
            if title.trim().is_empty() {
                return Outcome::Usage("add 需要标题".into());
            }
            let body = match body_arg(p.value("--body")) {
                Ok(b) => b,
                Err(m) => return Outcome::Usage(m),
            };
            let notebook = core.read_as(ctx)
                .notebooks()
                .first()
                .map(|n| n.id.clone())
                .unwrap_or_else(|| "default".into());
            match core.write_as(ctx).create_document(&notebook, title, body, None) {
                Ok(d) => Outcome::Data {
                    text: vec![format!("已创建：{}  {}", d.id, d.title)],
                    data: json!(d),
                },
                Err(e) => Outcome::Err {
                    kind: err_kind(&e),
                    msg: e.to_string(),
                },
            }
        }
        "note-edit" => {
            let p = match parse_cmd(tail, &[]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let Some(id) = p.pos.first().map(|s| s.to_string()) else {
                return Outcome::Usage("note-edit 需要文档 id".into());
            };
            if p.value("--body").is_none() {
                return Outcome::Usage("note-edit 需要 --body <文本|@文件|@->".into());
            }
            let body = match body_arg(p.value("--body")) {
                Ok(b) => b,
                Err(m) => return Outcome::Usage(m),
            };
            match core.write_as(ctx).update_document_content(&id, body) {
                Ok(d) => Outcome::Data {
                    text: vec![format!("已更新正文：{}  {}", d.id, d.title)],
                    data: json!(d),
                },
                Err(e) => Outcome::Err {
                    kind: err_kind(&e),
                    msg: e.to_string(),
                },
            }
        }
        "note-rename" => {
            let p = match parse_cmd(tail, &[]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            if p.pos.len() < 2 {
                return Outcome::Usage("note-rename 需要 <id> <新标题>".into());
            }
            let (id, title) = (p.pos[0].clone(), p.pos[1..].join(" "));
            match core.write_as(ctx).rename_document(&id, title) {
                Ok(d) => Outcome::Data {
                    text: vec![format!("已重命名：{}  {}", d.id, d.title)],
                    data: json!(d),
                },
                Err(e) => Outcome::Err {
                    kind: err_kind(&e),
                    msg: e.to_string(),
                },
            }
        }
        "note-rm" => {
            let p = match parse_cmd(tail, &["--yes"]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let Some(id) = p.pos.first().map(|s| s.to_string()) else {
                return Outcome::Usage("note-rm 需要文档 id".into());
            };
            // 少了 --yes 属于「命令没构成完整意图」→ 用法错误（3）。
            // 不归 2：2 要留给票据的 Denied，否则将来验「删不掉」时分不清
            // 「权限拦住了」和「人忘了加 --yes」。
            if !p.flag("--yes") {
                return Outcome::Usage(format!("note-rm 会不可逆地删除 {id}；确认请加 --yes"));
            }
            match core.write_as(ctx).delete_document(&id) {
                Ok(()) => Outcome::Data {
                    text: vec![format!("已删除：{id}")],
                    data: json!({"deleted": id}),
                },
                Err(e) => Outcome::Err {
                    kind: err_kind(&e),
                    msg: e.to_string(),
                },
            }
        }

        // ---------- 写：任务 ----------
        "task" => {
            let p = match parse_cmd(tail, &[]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let title = p.pos.join(" ");
            let list = p.value("--list").map(|s| s.to_string());
            match core.write_as(ctx).create_task(list, title, String::new(), TaskPriority::Normal, None, None, None) {
                Ok(t) => Outcome::Data {
                    text: vec![format!("已创建任务：{}  {}", t.id, t.title)],
                    data: json!(t),
                },
                Err(e) => Outcome::Err {
                    kind: err_kind(&e),
                    msg: e.to_string(),
                },
            }
        }
        "task-add" => {
            let p = match parse_cmd(tail, &[]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let title = p.pos.join(" ");
            let priority = match parse_priority(p.value("--priority")) {
                Ok(v) => v,
                Err(m) => return Outcome::Usage(m),
            };
            let due = match p.value("--due").map(parse_due).transpose() {
                Ok(v) => v,
                Err(m) => return Outcome::Usage(m),
            };
            let list = p.value("--list").map(|s| s.to_string());
            let parent = p.value("--parent").map(|s| s.to_string());
            // 未指定优先级时用 Normal，与老 `task` 命令保持一致
            let priority = priority.unwrap_or(TaskPriority::Normal);
            match core.write_as(ctx).create_task(list, title, String::new(), priority, due, None, parent) {
                Ok(t) => Outcome::Data {
                    text: vec![format!("已创建任务：{}  {}", t.id, t.title)],
                    data: json!(t),
                },
                Err(e) => Outcome::Err {
                    kind: err_kind(&e),
                    msg: e.to_string(),
                },
            }
        }
        "task-done" => {
            let p = match parse_cmd(tail, &["--undo"]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let Some(id) = p.pos.first().map(|s| s.to_string()) else {
                return Outcome::Usage("task-done 需要任务 id".into());
            };
            let done = !p.flag("--undo");
            match core.write_as(ctx).set_task_done(&id, done) {
                Ok(t) => Outcome::Data {
                    text: vec![format!(
                        "已{}：{}  {}",
                        if done { "完成" } else { "恢复" },
                        t.id,
                        t.title
                    )],
                    data: json!(t),
                },
                Err(e) => Outcome::Err {
                    kind: err_kind(&e),
                    msg: e.to_string(),
                },
            }
        }
        "task-update" => {
            let p = match parse_cmd(tail, &["--clear-due"]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let Some(id) = p.pos.first().map(|s| s.to_string()) else {
                return Outcome::Usage("task-update 需要任务 id".into());
            };
            let priority = match parse_priority(p.value("--priority")) {
                Ok(v) => v,
                Err(m) => return Outcome::Usage(m),
            };
            let due = match p.value("--due").map(parse_due).transpose() {
                Ok(v) => v,
                Err(m) => return Outcome::Usage(m),
            };
            let title = p.value("--title").map(|s| s.to_string());
            if title.is_none() && priority.is_none() && due.is_none() && !p.flag("--clear-due") {
                return Outcome::Usage(
                    "task-update 至少要改一项：--title / --priority / --due / --clear-due".into(),
                );
            }
            match core.write_as(ctx).update_task(
                &id,
                None,
                title,
                None,
                priority,
                due,
                p.flag("--clear-due"),
                None,
                false,
            ) {
                Ok(t) => Outcome::Data {
                    text: vec![format!("已更新任务：{}  {}", t.id, t.title)],
                    data: json!(t),
                },
                Err(e) => Outcome::Err {
                    kind: err_kind(&e),
                    msg: e.to_string(),
                },
            }
        }
        "task-rm" => {
            let p = match parse_cmd(tail, &["--yes"]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let Some(id) = p.pos.first().map(|s| s.to_string()) else {
                return Outcome::Usage("task-rm 需要任务 id".into());
            };
            if !p.flag("--yes") {
                return Outcome::Usage(format!(
                    "task-rm 会连同子任务一起不可逆删除（{id}）；确认请加 --yes"
                ));
            }
            match core.write_as(ctx).delete_task(&id) {
                Ok(()) => Outcome::Data {
                    text: vec![format!("已删除任务：{id}")],
                    data: json!({"deleted": id}),
                },
                Err(e) => Outcome::Err {
                    kind: err_kind(&e),
                    msg: e.to_string(),
                },
            }
        }

        // ---------- 写：清单 ----------
        "list-add" => {
            let p = match parse_cmd(tail, &[]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let name = p.pos.join(" ");
            if name.trim().is_empty() {
                return Outcome::Usage("list-add 需要清单名".into());
            }
            match core.write_as(ctx).create_task_list(name, None) {
                Ok(l) => Outcome::Data {
                    text: vec![format!("已创建清单：{}  {}", l.id, l.name)],
                    data: json!(l),
                },
                Err(e) => Outcome::Err {
                    kind: err_kind(&e),
                    msg: e.to_string(),
                },
            }
        }
        "list-rename" => {
            let p = match parse_cmd(tail, &[]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            if p.pos.len() < 2 {
                return Outcome::Usage("list-rename 需要 <id> <新名字>".into());
            }
            let (id, name) = (p.pos[0].clone(), p.pos[1..].join(" "));
            match core.write_as(ctx).rename_task_list(&id, name) {
                Ok(l) => Outcome::Data {
                    text: vec![format!("已重命名清单：{}  {}", l.id, l.name)],
                    data: json!(l),
                },
                Err(e) => Outcome::Err {
                    kind: err_kind(&e),
                    msg: e.to_string(),
                },
            }
        }
        "list-rm" => {
            let p = match parse_cmd(tail, &["--yes"]) {
                Ok(p) => p,
                Err(m) => return Outcome::Usage(m),
            };
            let Some(id) = p.pos.first().map(|s| s.to_string()) else {
                return Outcome::Usage("list-rm 需要清单 id".into());
            };
            if !p.flag("--yes") {
                return Outcome::Usage(format!("list-rm 会删除清单内的任务；确认请加 --yes"));
            }
            match core.write_as(ctx).delete_task_list(&id) {
                Ok(()) => Outcome::Data {
                    text: vec![format!("已删除清单：{id}")],
                    data: json!({"deleted": id}),
                },
                Err(e) => Outcome::Err {
                    kind: err_kind(&e),
                    msg: e.to_string(),
                },
            }
        }

        "-h" | "--help" | "help" => {
            if json {
                return Outcome::Data {
                    text: vec![],
                    data: json!({"usage": usage()}),
                };
            }
            println!("{}", usage());
            Outcome::Done
        }
        other => Outcome::Usage(format!("未知命令：{other}")),
    }
}

/// 全局开关里**带值**的那三个（`--ticket` / `--pubkey` / `--revocations`）。
///
/// 与 `take_switch` 分开写，因为它们的值可能很长、也可能以 `-` 开头，
/// 「出现即摘走」那套只适用于 `--json` 这种不带值的开关。
fn take_option(args: &[String], name: &str) -> (Option<String>, Vec<String>) {
    let mut found = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == name {
            if let Some(v) = args.get(i + 1) {
                found = Some(v.clone());
                i += 2;
                continue;
            }
            // 缺值不在这里报：留给后面的用法检查，错因才具体。
            rest.push(args[i].clone());
            i += 1;
            continue;
        }
        if let Some(v) = args[i].strip_prefix(&format!("{name}=")) {
            found = Some(v.to_string());
            i += 1;
            continue;
        }
        rest.push(args[i].clone());
        i += 1;
    }
    (found, rest)
}

/// 票链路上的两种失败。D015：用法错误（3）与权限拒绝（2）不能混。
///
/// `Debug` 是为了让测试能 `expect_err` 并打印 —— 这不是给用户看的输出
/// （用户看到的是 `fatal()` 拼出来的 JSON/text），两边不共用格式。
#[derive(Debug)]
enum Fail {
    Usage(String),
    Denied(Denied),
}

/// `@文件` 间接值。票是一百多个字符，shell 里贴容易掉字符，
/// 而掉一个字符的表现是「签名验证失败」，很容易被误判成密钥问题。
fn indirect(v: &str) -> Result<String, String> {
    match v.strip_prefix('@') {
        None => Ok(v.to_string()),
        Some(path) => std::fs::read_to_string(path)
            .map(|s| s.trim().to_string())
            .map_err(|e| format!("读 {path} 失败：{e}")),
    }
}

/// 本地系统身份：归属主体可以经 `LANDCNOTE_LOCAL_OWNER` 改。
///
/// 抽成纯函数是为了能测：环境变量是**进程级**的，测试并行跑时 `set_var` 会互相串，
/// 所以这里只接受「读到的值」，由调用方去 `env::var`。
///
/// 空值按**用法错误**处理，不静默退回 `u-1`：`LANDCNOTE_LOCAL_OWNER=` 这种写法多半是
/// 脚本里少填了一个变量，静默退回会让数据悄悄归到另一个人名下 —— 而那种错只有在
/// 「某张票看不到自己的数据」时才会被发现，排查方向还会先被引到权限上。
fn local_ctx(owner_env: Option<String>) -> Result<AuthContext, Fail> {
    match owner_env {
        None => Ok(AuthContext::local()),
        Some(raw) => {
            let who = raw.trim();
            if who.is_empty() {
                return Err(Fail::Usage(
                    "LANDCNOTE_LOCAL_OWNER 设了但为空：不给就按 u-1，给就要给一个主体 id".into(),
                ));
            }
            Ok(AuthContext::local_as(who))
        }
    }
}

/// 把三个开关变成本次调用的身份。
///
/// 「每命令一次」的撤销查询就发生在 `AuthContext::from_ticket` 里 ——
/// 只要造 ctx 就得查，宿主没有「忘记查」的余地。
fn build_ctx(
    ticket: Option<String>,
    pubkey: Option<String>,
    revocations: Option<String>,
    act_as: Option<String>,
    db: &str,
) -> Result<AuthContext, Fail> {
    let Some(raw) = ticket else {
        // 没带票 = 本地系统身份（全权）。这不是「票没做完先放行」，是 05 要素二
        // `Subject.ticket` 对 System 内部调用可为空；见 `ticket.rs` 模块文档。
        //
        // `--as` 只能配 `--ticket`：系统身份没有「别人」可代，接受它等于让
        // `--as` 变成「随便改名字」。这是**参数用法**错误（3），不是权限拒绝（2）。
        if let Some(who) = act_as {
            return Err(Fail::Usage(format!(
                "--as {who} 只能配 --ticket 用：不带票时是本地系统身份，没有「代谁」这回事"
            )));
        }
        // 本地宿主写进去的记录归谁（D054）。默认 `u-1`；设了 `LANDCNOTE_LOCAL_OWNER`
        // 就改成那个主体 —— 这是 `AuthContext::local_as` 的 CLI 入口。
        //
        // **它只改归属，不改可见性**：没有票时仍是系统身份（`is_system()` 为真），
        // 读过滤不过滤，`--json` 看到的条数与之前一样。所以一个设置项不会变成
        // 隐形的读权限开关。
        //
        // 为什么需要它：归属隔离之后，「agent 代 u-42 干活」的票**只该看到 u-42 的
        // 数据**。若本地写的一律归 u-1，那张票在这台机器上一条也读不到 —— 这不是
        // 隔离的缺陷，是「这台机器上的本地身份是谁」没被表达出来。
        return local_ctx(std::env::var("LANDCNOTE_LOCAL_OWNER").ok());
    };

    let raw = indirect(&raw).map_err(Fail::Usage)?;
    if raw.trim().is_empty() {
        return Err(Fail::Usage("--ticket 是空的".into()));
    }

    let pubkey = pubkey
        .ok_or_else(|| Fail::Usage("带 --ticket 必须同时给 --pubkey（数据平面只持公钥）".into()))?;
    let pubkey = indirect(&pubkey).map_err(Fail::Usage)?;
    let verifier = KeyRing::from_text(&pubkey)
        .map_err(|e| Fail::Usage(format!("--pubkey 不合法：{e}")))?;

    let verified =
        verify_ticket(raw.trim(), &verifier, core_note::ticket::now_secs()).map_err(Fail::Denied)?;

    // 撤销表：命令行优先，其次环境变量。**不去猜默认路径** —— 猜错就等于放行。
    let path = revocations
        .or_else(|| std::env::var("LANDC_REVOCATIONS").ok())
        .ok_or_else(|| {
            Fail::Usage(format!(
                "带 --ticket 必须能查撤销表：给 --revocations <文件> 或设 LANDC_REVOCATIONS\
                 （不会自动猜 {db} 旁边的文件）"
            ))
        })?;

    let ctx = AuthContext::from_ticket(verified, &FileRevocations::new(path)).map_err(Fail::Denied)?;

    // 主体对齐**放在撤销检查之后**：票都废了就不必再谈「代谁」，
    // 先报 Revoked 比先报 SubjectMismatch 对调用方有用（前者让它别再试，后者让它改参数）。
    if let Some(who) = act_as {
        let who = indirect(&who).map_err(Fail::Usage)?;
        let who = who.trim();
        if who.is_empty() {
            return Err(Fail::Usage("--as 是空的".into()));
        }
        ctx.assert_acting_as(who).map_err(Fail::Denied)?;
    }
    Ok(ctx)
}

/// 命令 → 需要的能力。**命令粒度**，不是记录粒度（05 明确不做按记录授权）。
///
/// 返回多条时全部都要满足。`None` 只表示「不做检查」（帮助、以及认不出的命令 ——
/// 后者交给 `match` 报「未知命令」的 3，不能在这里被拒成 2）。
///
/// 新增命令时这里必须同步加一行；`tooling/cli-contract.sh` 有一条断言专门盯这个漏。
/// 命令入口的覆盖检查口径。
///
/// 这里的分野是本轮才看清的：**读命令与写命令的「没覆盖」语义不同**。
/// 写命令缺一条就是不能写（拒得干脆）；读命令缺一样只意味着「那部分你看不到」，
/// 整条命令拒掉反而让票变成废纸（`note:read` 的票连搜都搜不了）。
/// 一条「资源名 : 动作」要求。
///
/// 资源用**名字**而不是 `Resource`：`Resource` 迁移后是开放名（内部 `String`），
/// 构造不出 `const`；而这张表必须能在编译期定下来（漏写一条命令就编译不过，
/// 靠的就是它是 `const` + `match` 的穷尽性）。名字在用到时再包成 `Resource`。
type Req = (&'static str, Action);

#[derive(Clone, Copy)]
enum Gate {
    /// 每一条都必须覆盖。写/删用。
    All(&'static [Req]),
    /// 覆盖任意一条即可，未覆盖的资源由视图层返回空。读用。
    Any(&'static [Req]),
}

fn requirements(cmd: &str) -> Option<Gate> {
    use Action::{Delete, Read, Write};
    use core_note::ticket::res::{FOLDER, NOTE, NOTEBOOK, TASK, TASK_LIST};

    const READ_ALL: &[Req] = &[
        (NOTEBOOK, Read),
        (FOLDER, Read),
        (NOTE, Read),
        (TASK_LIST, Read),
        (TASK, Read),
    ];

    Some(match cmd {
        // 打印整棵树 / 全库统计 / 不带 --kind 的搜索：票给到哪几样就显示哪几样。
        // 一条都不给才拒（`Gate::Any` 的语义）。
        "list" | "stats" => Gate::Any(READ_ALL),
        // 导出与 list/stats 同口径：票给到哪几样就导出哪几样。要求「全给」的话，
        // 只读笔记的票就永远导不出数据 —— 而「注销前把自己的数据带走」恰恰是
        // 只读场景。缺的那几样由 `meta.visible_range` 说明，不静默。
        "export" => Gate::Any(READ_ALL),
        "show" => Gate::All(&[(NOTE, Read)]),
        "search" => Gate::Any(&[(NOTE, Read), (TASK, Read)]),
        "tasks" => Gate::All(&[(TASK, Read)]),
        "lists" => Gate::All(&[(TASK_LIST, Read)]),

        "add" | "note-edit" | "note-rename" => Gate::All(&[(NOTE, Write)]),
        "note-rm" => Gate::All(&[(NOTE, Delete)]),

        // `task` 是待弃用的「新建任务」，是写不是读。
        "task" | "task-add" | "task-done" | "task-update" => Gate::All(&[(TASK, Write)]),
        "task-rm" => Gate::All(&[(TASK, Delete)]),

        "list-add" | "list-rename" => Gate::All(&[(TASK_LIST, Write)]),
        "list-rm" => Gate::All(&[(TASK_LIST, Delete)]),

        _ => return None,
    })
}

/// `--json` 等全局开关：出现即摘走（不论位置）。
fn take_switch(args: &[String], name: &str) -> (bool, Vec<String>) {
    let mut found = false;
    let rest = args
        .iter()
        .filter(|a| {
            if a.as_str() == name {
                found = true;
                false
            } else {
                true
            }
        })
        .cloned()
        .collect();
    (found, rest)
}

/// 单条命令的解析结果：位置参数 + 选项（带值 / 不带值）。
struct Parsed {
    pos: Vec<String>,
    opts: Vec<(String, Option<String>)>,
}

impl Parsed {
    fn flag(&self, name: &str) -> bool {
        self.opts.iter().any(|(k, _)| k == name)
    }
    fn value(&self, name: &str) -> Option<&str> {
        self.opts
            .iter()
            .find(|(k, _)| k == name)
            .and_then(|(_, v)| v.as_deref())
    }
}

/// `valueless` 列出本命令里不带值的开关（如 `--open`、`--yes`），其余 `--x` 必须带值。
///
/// 传 `valueless` 而不是「猜下一个是不是值」，是因为 `--since -30d` 的值本身以 `-` 开头；
/// 只看前缀会把合法值当成开关名。
///
/// 单独的 `--` 之后一律当位置参数（POSIX 惯例）。没有这条，标题里带 `--` 就没法表达：
/// 老版把所有词都拼成标题，`add 重构 -- 第二阶段` 能存下来，新版会报「-- 需要值」之类。
/// 表达能力不能因为加了开关反而变窄。
fn parse_cmd(raw: &[String], valueless: &[&str]) -> Result<Parsed, String> {
    let mut pos = Vec::new();
    let mut opts: Vec<(String, Option<String>)> = Vec::new();
    let mut i = 0;
    let mut literal = false; // 见过 `--` 之后，不再解析开关
    while i < raw.len() {
        let a = &raw[i];
        if literal {
            pos.push(a.clone());
            i += 1;
            continue;
        }
        if a == "--" {
            literal = true;
            i += 1;
            continue;
        }
        if let Some(name) = a.strip_prefix("--") {
            let key = format!("--{name}");
            if valueless.contains(&key.as_str()) {
                opts.push((key, None));
                i += 1;
            } else {
                let Some(v) = raw.get(i + 1) else {
                    return Err(format!("{key} 需要一个值"));
                };
                // 值写成另一个开关，几乎一定是漏了值。宁可报错，也别把 `--open` 当值吞掉。
                // 真要把 `--open` 当值，用 `--` 分隔：`--body -- --open`。
                if v.starts_with("--") {
                    return Err(format!("{key} 需要一个值，却遇到了 {v}"));
                }
                opts.push((key, Some(v.clone())));
                i += 2;
            }
        } else {
            pos.push(a.clone());
            i += 1;
        }
    }
    Ok(Parsed { pos, opts })
}

/// `--body` 的取值：字面量 / `@文件` / `@-`（读 stdin）。
///
/// 加 `@-` 是为了 MCP：正文里带换行和引号是常态，走命令行参数会被 shell 再解释一次。
fn body_arg(raw: Option<&str>) -> Result<String, String> {
    match raw {
        None => Ok(String::new()),
        Some("@-") => {
            let mut s = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut s)
                .map_err(|e| format!("读 stdin 失败：{e}"))?;
            Ok(s)
        }
        Some(v) if v.starts_with('@') => {
            let path = &v[1..];
            std::fs::read_to_string(path).map_err(|e| format!("读文件 {path} 失败：{e}"))
        }
        Some(v) => Ok(v.to_string()),
    }
}

fn parse_priority(raw: Option<&str>) -> Result<Option<TaskPriority>, String> {
    let Some(v) = raw else { return Ok(None) };
    let p = match v.to_ascii_lowercase().as_str() {
        "none" | "无" => TaskPriority::None,
        "low" | "低" => TaskPriority::Low,
        // Dart 侧叫 medium、core 叫 Normal；两种叫法都收，免得调用方记两套名字
        "normal" | "medium" | "中" => TaskPriority::Normal,
        "high" | "高" => TaskPriority::High,
        "urgent" | "紧急" => TaskPriority::Urgent,
        other => {
            return Err(format!(
                "--priority 只接受 none|low|normal|medium|high|urgent，收到 {other}"
            ))
        }
    };
    Ok(Some(p))
}

fn err_kind(e: &CoreError) -> &'static str {
    match e {
        CoreError::NotFound(_) => "not_found",
        CoreError::Invalid(_) => "invalid",
        CoreError::Io(_) => "io",
        CoreError::Decode(_) => "decode",
    }
}

/// 任务筛选。默认全放行 —— 老命令不传任何开关时，行为必须与加 `--json` 之前逐字一致。
#[derive(Default, Clone, Copy)]
struct TaskFilter {
    open_only: bool,
    /// 只保留 `created_at >= since` 的任务。对齐票据里的 `created_after`。
    since: Option<i64>,
}

impl TaskFilter {
    fn keep(&self, t: &Task) -> bool {
        if self.open_only && t.done {
            return false;
        }
        if let Some(s) = self.since {
            if t.created_at < s {
                return false;
            }
        }
        true
    }
}

fn task_filter(p: &Parsed) -> Result<TaskFilter, String> {
    let since = p.value("--since").map(parse_since).transpose()?;
    Ok(TaskFilter {
        open_only: p.flag("--open"),
        since,
    })
}

/// 把 `--since` 解析成毫秒阈值。
///
/// - `-30d` / `-24h` / `-90m`：相对现在（负数，和「多久以前」同向）
/// - `2026-11-01`：按 UTC+8 当天 00:00
fn parse_since(v: &str) -> Result<i64, String> {
    if let Some(rest) = v.strip_prefix('-') {
        let n: i64 = rest[..rest.len().saturating_sub(1)]
            .parse()
            .map_err(|_| format!("--since 格式不对：{v}（例：-30d / -24h / 2026-11-01）"))?;
        let unit = rest.chars().last().unwrap_or('d');
        let per = match unit {
            'd' => 86_400_000,
            'h' => 3_600_000,
            'm' => 60_000,
            _ => return Err(format!("--since 的单位只支持 d/h/m，收到 {unit}")),
        };
        return Ok(now_ms() - n * per);
    }
    // 绝对日期：只有当天的日粒度可用，取 UTC+8 当天 00:00。
    let days = parse_ymd(v)?;
    Ok(days * 86_400_000 - 8 * 3_600_000)
}

/// 把 `--due` 解析成毫秒时间点。
///
/// - `+3d`：3 天后（**必须带 `+`**：`--due -3d` 是「3 天前」，那是笔误，直接拒）
/// - `2026-12-01`：按 UTC+8 当天 00:00，与 `showDatePicker` 给的值同构
fn parse_due(v: &str) -> Result<i64, String> {
    if let Some(rest) = v.strip_prefix('+') {
        if rest.is_empty() {
            return Err(format!("--due 格式不对：{v}（例：+3d / 2026-12-01）"));
        }
        let n: i64 = rest[..rest.len().saturating_sub(1)]
            .parse()
            .map_err(|_| format!("--due 格式不对：{v}（例：+3d / 2026-12-01）"))?;
        let unit = rest.chars().last().unwrap_or('d');
        let per = match unit {
            'd' => 86_400_000,
            'h' => 3_600_000,
            _ => return Err(format!("--due 的单位只支持 d/h，收到 {unit}")),
        };
        return Ok(now_ms() + n * per);
    }
    if v.starts_with('-') {
        return Err(format!(
            "--due 不接受 {v}：向前的时间点必是笔误，3 天后请写 +3d"
        ));
    }
    let days = parse_ymd(v)?;
    Ok(days * 86_400_000 - 8 * 3_600_000)
}

/// `YYYY-MM-DD` → 自 1970-01-01 起的天数。
fn parse_ymd(v: &str) -> Result<i64, String> {
    let bad = || format!("日期格式不对：{v}（应为 YYYY-MM-DD）");
    let mut it = v.split('-');
    let y: i64 = it.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
    let m: i64 = it.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
    let d: i64 = it.next().ok_or_else(bad)?.parse().map_err(|_| bad())?;
    if it.next().is_some() || !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return Err(bad());
    }
    Ok(days_from_civil(y, m as u32, d as u32))
}

/// Howard Hinnant 的 civil-to-days（`civil_from_days` 的逆），无依赖实现。
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn kind_label(kind: core_note::SearchKind) -> &'static str {
    match kind {
        core_note::SearchKind::Document => "笔记",
        core_note::SearchKind::Task => "任务",
    }
}

fn print_all(core: ReadView<'_>) {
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
///
/// `filter` 默认全放行 —— 不加任何开关时，输出与加 `--json` 之前逐字一致。
fn print_tasks(core: ReadView<'_>, only: Option<&str>, filter: &TaskFilter) {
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
        let open = count_open(core, &list.id, None, filter);
        let suffix = if list.is_default { "（默认）" } else { "" };
        println!("{}{}", list.name, suffix);
        println!("  未完成 {open} 项");
        if count_matching(core, &list.id, None, filter) == 0 {
            println!("  （空）");
        } else {
            print_task_tree(core, &list.id, None, 1, filter);
        }
        println!();
    }
}

fn print_task_tree(
    core: ReadView<'_>,
    list_id: &str,
    parent: Option<&str>,
    depth: usize,
    filter: &TaskFilter,
) {
    let children: Vec<Task> = core
        .tasks(Some(list_id.to_string()), parent.map(|s| s.to_string()))
        .into_iter()
        .filter(|t| filter.keep(t))
        .collect();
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
        print_task_tree(core, list_id, Some(&task.id), depth + 1, filter);
    }
}

fn count_open(core: ReadView<'_>, list_id: &str, parent: Option<&str>, filter: &TaskFilter) -> usize {
    core.tasks(Some(list_id.to_string()), parent.map(|s| s.to_string()))
        .into_iter()
        .filter(|t| filter.keep(t))
        .map(|t| usize::from(!t.done) + count_open(core, list_id, Some(&t.id), filter))
        .sum()
}

/// 过滤后该清单下还剩多少条（含子孙）。用来判断「（空）」。
fn count_matching(core: ReadView<'_>, list_id: &str, parent: Option<&str>, filter: &TaskFilter) -> usize {
    core.tasks(Some(list_id.to_string()), parent.map(|s| s.to_string()))
        .into_iter()
        .filter(|t| filter.keep(t))
        .map(|t| 1 + count_matching(core, list_id, Some(&t.id), filter))
        .sum()
}

/// `--json` 的扁平输出：整棵树按先序摊平，父子关系靠 `parent_id` 表达。
///
/// 不给嵌套结构，是因为 agent 处理扁平数组不用递归；给了 `parent_id` 就够它自己还原层级。
fn flat_tasks(core: ReadView<'_>, list_id: &str, filter: &TaskFilter) -> Vec<Task> {
    fn walk(core: ReadView<'_>, list_id: &str, parent: Option<&str>, filter: &TaskFilter, out: &mut Vec<Task>) {
        for t in core.tasks(Some(list_id.to_string()), parent.map(|s| s.to_string())) {
            if !filter.keep(&t) {
                continue;
            }
            let id = t.id.clone();
            out.push(t);
            walk(core, list_id, Some(&id), filter, out);
        }
    }
    let mut out = Vec::new();
    walk(core, list_id, None, filter, &mut out);
    out
}

/// `--json --tree` 的嵌套输出。
fn task_subtree(core: ReadView<'_>, list_id: &str, parent: Option<&str>, filter: &TaskFilter) -> Vec<Value> {
    core.tasks(Some(list_id.to_string()), parent.map(|s| s.to_string()))
        .into_iter()
        .filter(|t| filter.keep(t))
        .map(|t| {
            let mut v = json!(t);
            let children = task_subtree(core, list_id, Some(&t.id), filter);
            if !children.is_empty() {
                v["children"] = Value::Array(children);
            }
            v
        })
        .collect()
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
/// 导出格式。`json` 给机器（能再读回来、能两两 `cmp`），`md` 给人（走的时候带走一份能读的）。
#[derive(Clone, Copy, PartialEq)]
enum ExportFormat {
    Json,
    Markdown,
}

/// 一份导出快照：**扁平**五个集合，关系用 id 表达。
///
/// 不做嵌套是有意的。嵌套会把「文档在哪个分支」变成位置的函数，而可见性按
/// `created_at` 判 —— 同一个库在两张不同票下会导出不同的树形，逐条比对差集
/// 就变成比对结构。扁平结构 + `folder_id`/`parent_id`/`list_id` 已经能无歧义
/// 重建整棵树，且顺序由排序键固定（见下）。
struct ExportSnapshot {
    notebooks: Vec<Notebook>,
    folders: Vec<Folder>,
    documents: Vec<Document>,
    task_lists: Vec<TaskList>,
    tasks: Vec<Task>,
}

/// 收集导出内容。**只经 [`ReadView`]** —— 这是「导出不能绕过票」的唯一保证：
/// 视图层的每个方法都已按 `ReadBounds` 过滤，这里不做任何补充判断。
fn collect_export(view: ReadView<'_>) -> ExportSnapshot {
    let mut notebooks = view.notebooks();
    notebooks.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));

    let mut folders = Vec::new();
    for nb in &notebooks {
        walk_folders(view, &nb.id, None, &mut folders);
    }
    folders.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));

    // 按**笔记本**枚举文档，不按文件夹：`folder:read` 被限住时，文件夹看不见，
    // 但里面的文档本身是可读的 —— 顺着文件夹走会把它们整片漏掉。
    let mut documents = Vec::new();
    for nb in &notebooks {
        documents.extend(view.documents_in_notebook(&nb.id));
    }
    documents.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));

    let mut task_lists = view.task_lists();
    task_lists.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));

    let mut tasks = Vec::new();
    for l in &task_lists {
        walk_tasks(view, &l.id, None, &mut tasks);
    }
    tasks.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));

    ExportSnapshot { notebooks, folders, documents, task_lists, tasks }
}

fn walk_folders(
    view: ReadView<'_>,
    notebook_id: &str,
    parent: Option<&str>,
    out: &mut Vec<Folder>,
) {
    for f in view.child_folders(notebook_id, parent.map(|s| s.to_string())) {
        let id = f.id.clone();
        out.push(f);
        walk_folders(view, notebook_id, Some(&id), out);
    }
}

fn walk_tasks(view: ReadView<'_>, list_id: &str, parent: Option<&str>, out: &mut Vec<Task>) {
    for t in view.tasks(Some(list_id.to_string()), parent.map(|s| s.to_string())) {
        let id = t.id.clone();
        out.push(t);
        walk_tasks(view, list_id, Some(&id), out);
    }
}

/// 人被导出时的可读形态。**不截断正文**：`show` 打印的是 `preview()`（压成一行），
/// 那是给人看的摘要；导出是数据，截断就等于丢。
fn export_markdown(s: &ExportSnapshot) -> String {
    let mut out = String::new();
    out.push_str("# LandcNote 导出\n\n");
    out.push_str(&format!(
        "笔记本 {}｜文件夹 {}｜文档 {}｜清单 {}｜任务 {}\n",
        s.notebooks.len(),
        s.folders.len(),
        s.documents.len(),
        s.task_lists.len(),
        s.tasks.len()
    ));

    for nb in &s.notebooks {
        out.push_str(&format!("\n## 笔记本：{}\n", nb.name));
        // 文件夹用路径形式列一行，让「文档在哪个分支」在扁平结构里也读得出来。
        let mut folders: Vec<&Folder> =
            s.folders.iter().filter(|f| f.notebook_id == nb.id).collect();
        folders.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
        for f in folders {
            let path = folder_path(&s.folders, f);
            out.push_str(&format!("\n- 文件夹：{path}\n"));
        }
        let docs: Vec<&Document> = s.documents.iter().filter(|d| d.notebook_id == nb.id).collect();
        if docs.is_empty() {
            out.push_str("\n（无文档）\n");
        }
        for d in docs {
            out.push_str(&format!(
                "\n### {}\n\n- id: `{}`\n- 创建：{}\n- 更新：{}",
                d.title,
                d.id,
                fmt_local(d.created_at),
                fmt_local(d.updated_at)
            ));
            if let Some(fid) = &d.folder_id {
                if let Some(f) = s.folders.iter().find(|f| &f.id == fid) {
                    out.push_str(&format!("\n- 文件夹：{}", folder_path(&s.folders, f)));
                }
            }
            if d.is_favorite {
                out.push_str("\n- 收藏：是");
            }
            if !d.content.trim().is_empty() {
                out.push_str("\n\n");
                out.push_str(&d.content);
                out.push('\n');
            } else {
                out.push('\n');
            }
        }
    }

    for l in &s.task_lists {
        out.push_str(&format!("\n## 任务清单：{}\n\n", l.name));
        let mut any = false;
        write_tasks_md(&mut out, s, &l.id, None, 0, &mut any);
        if !any {
            out.push_str("（无任务）\n");
        }
    }
    out
}

fn write_tasks_md(
    out: &mut String,
    s: &ExportSnapshot,
    list_id: &str,
    parent: Option<&str>,
    depth: usize,
    any: &mut bool,
) {
    for t in s
        .tasks
        .iter()
        .filter(|t| t.list_id == list_id && t.parent_id.as_deref() == parent)
    {
        *any = true;
        let indent = "  ".repeat(depth);
        let mark = if t.done { "[x]" } else { "[ ]" };
        out.push_str(&format!("{indent}- {mark} {}", t.title));
        if let Some(due) = t.due_at {
            out.push_str(&format!("（截止 {}）", fmt_local(due).split(' ').next().unwrap_or("")));
        }
        out.push('\n');
        let id = t.id.clone();
        write_tasks_md(out, s, list_id, Some(&id), depth + 1, any);
    }
}

/// 文件夹的完整路径（`父/子`）。数据里的 `parent_id` 是 id，人读不懂。
fn folder_path(all: &[Folder], f: &Folder) -> String {
    let mut parts = vec![f.name.clone()];
    let mut cur = f.parent_id.clone();
    // 上限防环：脏数据里若出现 A→B→A，宁可截断也不挂死。
    for _ in 0..64 {
        let Some(pid) = cur else { break };
        let Some(p) = all.iter().find(|x| x.id == pid) else { break };
        parts.push(p.name.clone());
        cur = p.parent_id.clone();
    }
    parts.reverse();
    parts.join("/")
}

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
    "用法: note-cli [--db <路径>] [--json] <命令> [参数]
     \n\
     \x20读:\n\
     \x20 list                    待弃用，列出笔记本与笔记（不支持 --json）\n\
     \x20 show <id>               查看笔记正文\n\
     \x20 search <关键词>         全局搜索        [--kind doc|task]\n\
     \x20 tasks [清单id]          按清单分组列出任务树\n\
     \x20                           [--list <id>] [--open] [--since <-30d|2026-11-01>] [--tree]\n\
     \x20 lists                   列出任务清单\n\
     \x20 stats                   资料库统计\n\
     \n\
     \x20写 · 笔记:\n\
     \x20 add <标题>              新建笔记        [--body <文本|@文件|@->]\n\
     \x20 note-edit <id>          改正文          --body <文本|@文件|@->\n\
     \x20 note-rename <id> <标题> 改标题\n\
     \x20 note-rm <id>            删除笔记        --yes\n\
     \n\
     \x20写 · 任务:\n\
     \x20 task <标题>             待弃用，新建任务（进默认清单）[--list <id>]\n\
     \x20 task-add <标题>         新建任务        [--list <id>] [--parent <id>]\n\
     \x20                           [--priority none|low|normal|high|urgent] [--due <+3d|2026-12-01>]\n\
     \x20 task-done <id>          标完成          [--undo]\n\
     \x20 task-update <id>        改任务          [--title] [--priority] [--due] [--clear-due]\n\
     \x20 task-rm <id>            删除任务（含子任务）--yes\n\
     \n\
     \x20写 · 清单:\n\
     \x20 list-add <名字> / list-rename <id> <名字> / list-rm <id> --yes\n\
     \n\
     \x20全局:\n\
     \x20 --json                  只输出一个 JSON 对象 {ok, data|error}，别的什么都不输出\n\
     \x20 --ticket <票|@文件>     带票运行：能力受票约束，每条命令查一次撤销表\n\
     \x20                        票里的 created_after 会过滤读结果（越界 = 看不见）\n\
     \x20 --pubkey <hex[,hex...]|@文件> 验签公钥。带 --ticket 时必须给\n\
     \x20   轮换期给多把（逗号或换行分隔），任一把验通即可 —— 旧票不必等过期\n\
     \x20 --revocations <文件>    撤销表（一行一个 nonce）。也可用 LANDC_REVOCATIONS\n\
     \x20 --request-id <串>       指定拒绝回执里的 request_id（默认自己生成）\n\
     \x20 --as <主体 id|@文件>    声称本次代表谁（只能配 --ticket 用）。\n\
     \x20                        票里 id 或 on_behalf_of 之一必须等于它，否则拒（2）。\n\
     \x20                        它不扩权：要代别的身份，得去控制平面签一张新票\n\
     \x20 -h, --help              本说明\n\
     \n\
     \x20不带 --ticket 时是本地系统身份（全权）：单机可离线用，这是产品语义。\n\
     \x20退出码: 0 成功 | 1 业务错误 | 2 权限拒绝 | 3 用法错误\n\
     \x20环境变量 LANDCNOTE_DB 可指定默认资料库路径。\n\
     \x20注意：--db 指向不存在的路径会先建一个空库（打开或创建），\n\
     \x20只读命令（list/search/stats）也一样，别用它探测文件在不在。"
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LANDCNOTE_LOCAL_OWNER` 只该挪「写进去归谁」，不该动「能看见什么」。
    ///
    /// 这条断言的意义在**边界**：一个环境变量如果同时改了读过滤，它就成了隐形的
    /// 提权开关。三个分支都要钉住（不给 / 给了 / 给了空）。
    #[test]
    fn local_owner_env_only_moves_write_attribution() {
        let def = local_ctx(None).expect("不设就是默认身份");
        assert_eq!(def.owner(), core_note::DEFAULT_LOCAL_OWNER);
        assert!(def.is_system(), "不设时必须还是系统身份");
        assert!(def.owner_filter().is_none(), "系统身份读过滤必须仍是「不过滤」");

        let moved = local_ctx(Some("u-42".into())).expect("给了主体就用它");
        assert_eq!(moved.owner(), "u-42");
        assert!(moved.is_system(), "改了归属也**不是**带票身份");
        assert!(
            moved.owner_filter().is_none(),
            "设了归属若同时开始过滤读，这个变量就成了提权开关"
        );

        // 空值是用法错误：静默退回 u-1 会让数据悄悄归到别人名下。
        let err = local_ctx(Some("   ".into())).expect_err("空值必须报错");
        assert!(matches!(err, Fail::Usage(_)), "空值属于参数用法问题，不是权限拒绝");
    }

    #[test]
    fn fmt_local_matches_utc8() {
        assert_eq!(fmt_local(0), "1970-01-01 08:00");
        assert_eq!(fmt_local(1_700_000_000_000), "2023-11-15 06:13");
        assert_eq!(fmt_local(1_764_000_000_000), "2025-11-25 00:00");
        // 跨年边界：2025-12-31 16:00 UTC = 2026-01-01 00:00 +08
        assert_eq!(fmt_local(1_767_196_800_000), "2026-01-01 00:00");
    }

    /// `days_from_civil` 是手写的公历换算，靠往返验证比逐个写期望值可靠：
    /// 只要一对反函数在闰年、世纪边界上还对得上，就不太可能双方同时错。
    #[test]
    fn civil_days_roundtrip() {
        let cases = [
            (1970, 1, 1),
            (1970, 1, 2),
            (1999, 12, 31),
            (2000, 2, 29), // 世纪闰年
            (2000, 3, 1),
            (2024, 2, 29), // 普通闰年
            (2024, 3, 1),
            (2026, 11, 28),
            (2026, 12, 31),
            (2100, 3, 1), // 2100 不是闰年
        ];
        for (y, m, d) in cases {
            let days = days_from_civil(y, m, d);
            assert_eq!(civil_from_days(days), (y, m, d), "{y}-{m}-{d} 往返不一致");
        }
    }

    /// 用手算的期望值钉住几个点，防止两个反函数一起漂。
    #[test]
    fn civil_days_known_values() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(1970, 1, 2), 1);
        assert_eq!(days_from_civil(1969, 12, 31), -1);
        // 2026-12-01 距 1970-01-01 的天数。这个值由 Python 的 datetime 独立算得，
        // 并与端到端跑出来的 due_at=1796054400000 交叉验证过 —— 手算的 20_795 是错的。
        assert_eq!(days_from_civil(2026, 12, 1), 20_788);
    }

    #[test]
    fn parse_ymd_rejects_garbage() {
        assert!(parse_ymd("2026-11-28").is_ok());
        for bad in ["2026-13-01", "2026-11-32", "2026-11", "2026-11-28-01", "abc", ""] {
            assert!(parse_ymd(bad).is_err(), "{bad} 应被拒");
        }
    }

    #[test]
    fn parse_since_relative_and_absolute() {
        // 相对：必须是「多久以前」，所以阈值落在现在之前
        let s = parse_since("-30d").unwrap();
        assert!(s < now_ms());
        assert!((now_ms() - s - 30 * 86_400_000).abs() < 5_000);

        // 绝对：按 UTC+8 当天 00:00
        assert_eq!(
            parse_since("2026-12-01").unwrap(),
            20_788 * 86_400_000 - 8 * 3_600_000
        );

        // 单位不认识 / 不是数字，都必须报错而不是静默当成 0
        assert!(parse_since("-30x").is_err());
        assert!(parse_since("-abcd").is_err());
    }

    /// `--due -3d` 是笔误（想写「3 天后」），必须拒 —— 静默往前设一个已逾期的时间
    /// 比报错危险得多，而且用户很难发现。
    #[test]
    fn parse_due_rejects_past_shorthand() {
        assert!(parse_due("-3d").is_err());
        assert!(parse_due("+3d").unwrap() > now_ms());
        assert!(parse_due("").is_err());
        assert_eq!(
            parse_due("2026-12-01").unwrap(),
            20_788 * 86_400_000 - 8 * 3_600_000
        );
    }

    #[test]
    fn parse_cmd_handles_flags_and_literal_separator() {
        let raw: Vec<String> = ["--open", "--since", "-30d", "清单A"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let p = parse_cmd(&raw, &["--open"]).unwrap();
        assert!(p.flag("--open"));
        assert_eq!(p.value("--since"), Some("-30d")); // 值以 - 开头也要能取到
        assert_eq!(p.pos, vec!["清单A".to_string()]);

        // `--` 之后全是位置参数：标题里带 -- 才表达得出来
        let raw: Vec<String> = ["重构", "--", "第二阶段", "--body", "字面量"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let p = parse_cmd(&raw, &[]).unwrap();
        assert_eq!(p.pos.join(" "), "重构 第二阶段 --body 字面量");
        assert!(p.value("--body").is_none());

        // 缺值 / 值写成另一个开关，都报错，不静默吞掉
        let raw: Vec<String> = ["--since"].iter().map(|s| s.to_string()).collect();
        assert!(parse_cmd(&raw, &[]).is_err());
        let raw: Vec<String> = ["--body", "--open"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(parse_cmd(&raw, &[]).is_err());
    }

    #[test]
    fn priority_accepts_both_dart_and_core_names() {
        // Dart 侧叫 medium、core 叫 Normal —— 两种都收，免得调用方记两套名字
        assert_eq!(parse_priority(Some("medium")).unwrap(), Some(TaskPriority::Normal));
        assert_eq!(parse_priority(Some("NORMAL")).unwrap(), Some(TaskPriority::Normal));
        assert_eq!(parse_priority(None).unwrap(), None);
        assert!(parse_priority(Some("超高")).is_err());
    }

    /// `meta.visible_range` 是「模型知不知道自己的视野被缩小」的唯一出口，
    /// 两条边界都要钉住：
    /// - 无约束时**一个字段都不加**（否则 CLI/MCP 的逐字节基线全废）；
    /// - 有约束时**五个资源都点名**（只写受限的那几个，模型会以为其余的不可见）；
    /// - 窗口写**相对形式**（`-30d`）而不是绝对时间：后者随调用时刻漂移，
    ///   会把「逐字节相同」变成一条随时可能假红的契约。
    #[test]
    fn visible_meta_only_when_constrained() {
        assert!(visible_meta(ReadBounds::default()).is_none(), "无票不该出现 meta");

        // kit 的 `ReadBounds` 字段是私有的（按资源名存），要手写就得走 `manual`；
        // 而 `manual` 与 `from_caps` 同一条规矩：**没列出来的资源算 `Denied`**，
        // 不是「全给」。所以这里五个名字全列 —— 这不只是语法要求，它把
        // 「漏写一个名字会怎样」摆在测试里：漏了就是「那条通道完全不可见」，
        // 一个很显眼的错，而不是静默漏权。
        let bounds = ReadBounds::manual([
            (res::note(), ReadScope::Denied),
            (res::task(), ReadScope::Since { floor: 1_764_000_000_000, days: 30 }),
            (res::notebook(), ReadScope::All),
            (res::folder(), ReadScope::All),
            (res::task_list(), ReadScope::All),
        ]);
        let m = visible_meta(bounds).expect("有约束就必须给 meta");
        assert_eq!(m["visible_range"]["tasks"], json!("-30d"));
        assert_eq!(m["visible_range"]["documents"], json!("denied"));
        assert_eq!(m["visible_range"]["notebooks"], json!("all"));
        assert_eq!(m["visible_range"]["folders"], json!("all"));
        assert_eq!(m["visible_range"]["task_lists"], json!("all"));

        let note = m["note"].as_str().unwrap();
        assert!(note.contains("tasks 只覆盖最近 30 天"), "note={note}");
        assert!(note.contains("documents 完全不可见"), "note={note}");
        // 这句话是给模型照抄的：只给窗口、不给口径，等于还是让它自己猜
        assert!(note.contains("我能看到"), "note={note}");
    }
}
