//! `note-mcp` —— LandcNote 的 MCP 薄封装。
//!
//! **每个 tool = 一次 `note-cli` 调用，返回值原样转发。** 这条不是口号，是三层保证：
//!
//! 1. **编译期**：本 crate 不依赖 `core-note`（见 `Cargo.toml` 的注），
//!    所以拿不到 `Resource`/`Action`/`Gate`，抄不了 CLI 的权限表。
//! 2. **代码结构**：`tools.rs` 只做「JSON 参数 → argv」，`cli.rs` 只做「spawn + 读 stdout」。
//!    没有任何一处对内容做判断。
//! 3. **可观测**：`tooling/mcp-contract.sh` 把每个 tool 的返回与直接跑 CLI 的结果 `cmp`。
//!
//! # 无状态
//!
//! 不维护 `initialize` 之后的会话状态机：任何一条请求都自足。
//! 这既让 `printf '…' | note-mcp` 这种单发调用成立（契约脚本就是这么测的），
//! 也让「客户端重连」不需要重放握手。真实客户端照常 initialize，我们照常回。
//!
//! # stdout 是协议通道
//!
//! 一个字节都不能多。所有日志、子进程的 stderr，全部走 stderr。

mod cli;
mod proto;
mod tools;

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use serde_json::{json, Value};

fn main() -> ExitCode {
    let cfg = match cli::Config::from_env().and_then(|c| c.check().map(|_| c)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("note-mcp 启动失败：{e}");
            return ExitCode::from(1);
        }
    };
    let allowed = tools::NAMES
        .iter()
        .filter(|n| cfg.mode.allows_name(n))
        .count();
    eprintln!(
        "note-mcp 就绪（{}/{} 个 tool，{}）",
        allowed,
        tools::NAMES.len(),
        cfg.describe()
    );

    let stdin = io::stdin();
    let mut out = io::stdout();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                eprintln!("读 stdin 失败：{e}");
                break;
            }
        };
        let reply = match proto::parse(&line) {
            // 通知不回响应（回了会让客户端把它当新请求的应答）。
            proto::Incoming::Notification { .. } => None,
            proto::Incoming::Ignored => None,
            proto::Incoming::Malformed { id, code, message } => {
                eprintln!("[note-mcp] 坏消息：{message}");
                Some(proto::err(id.unwrap_or(Value::Null), code, &message))
            }
            proto::Incoming::Request { id, method, params } => {
                Some(dispatch(&cfg, id, &method, &params))
            }
        };
        if let Some(text) = reply {
            if writeln!(out, "{text}").and_then(|_| out.flush()).is_err() {
                // 客户端关了 stdout，收工。不算错误。
                break;
            }
        }
    }
    ExitCode::SUCCESS
}

fn dispatch(cfg: &cli::Config, id: Value, method: &str, params: &Value) -> String {
    match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(|v| v.as_str());
            let version = proto::negotiate_version(asked);
            if let Some(a) = asked {
                if a != version {
                    // 不静默：客户端要的版本与我们实现的不同，写进 stderr。
                    // 客户端会因为「回的版本不在它的支持表里」自行断开，那是对的。
                    eprintln!("[note-mcp] 客户端要求协议 {a}，本服务实现 {version}；按 spec 回自己的版本");
                }
            }
            proto::ok(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": {
                        "name": "landc-note",
                        "version": env!("CARGO_PKG_VERSION"),
                    },
                    "instructions": instructions(cfg.mode),
                }),
            )
        }
        "ping" => proto::ok(id, json!({})),
        "tools/list" => proto::ok(id, tools::schemas(cfg.mode)),
        "tools/call" => call_tool(cfg, id, params),
        other => proto::err(
            id,
            proto::METHOD_NOT_FOUND,
            &format!("不支持的方法：{other}"),
        ),
    }
}

fn call_tool(cfg: &cli::Config, id: Value, params: &Value) -> String {
    let Some(name) = params.get("name").and_then(|v| v.as_str()) else {
        return proto::err(id, proto::INVALID_PARAMS, "tools/call 缺少 name");
    };
    let args = match params.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(v) if v.is_object() => v.clone(),
        Some(_) => return proto::err(id, proto::INVALID_PARAMS, "arguments 必须是对象"),
    };

    // 行为边界（D140）：不在当前模式的 tool 一律拒，**即便客户端直接硬调**。
    // 理由要说清「是模式限制、怎么放宽」，否则模型会以为是工具坏了去改参数。
    if !cfg.mode.allows_name(name) {
        return proto::err(
            id,
            proto::TOOL_NOT_ALLOWED,
            &format!(
                "工具 {name} 不在当前模式（{}）的允许范围；要放开需由宿主把 LANDCNOTE_MODE 调到更宽档位（readonly < write < full）",
                cfg.mode.label()
            ),
        );
    }

    let inv = match tools::build(name, &args) {
        Ok(i) => i,
        Err(tools::BuildError::UnknownTool(n)) => {
            return proto::err(id, proto::INVALID_PARAMS, &format!("不认识的 tool：{n}"))
        }
        Err(tools::BuildError::Missing(tool, field)) => {
            return proto::err(
                id,
                proto::INVALID_PARAMS,
                &format!("{tool} 缺少必填参数 {field}"),
            )
        }
        Err(tools::BuildError::BadArg { tool, detail }) => {
            // 消息里带 tool 与参数名：模型看到的是「哪个参数、错在哪」，改一次就能过。
            // 只报「参数错误」会让它去猜，猜错两次就开始换 tool —— 那是另一种失败模式。
            return proto::err(id, proto::INVALID_PARAMS, &format!("{tool}：{detail}"));
        }
    };

    let run = match cli::run(cfg, &inv) {
        Ok(r) => r,
        Err(e) => return proto::err(id, proto::INTERNAL_ERROR, &e),
    };

    // 子进程的 stderr 转到我自己的 stderr：那是诊断信息，绝不能进 content。
    if !run.stderr.trim().is_empty() {
        eprint!("{}", run.stderr);
    }
    eprintln!("[note-mcp] {name} exit={} request_id={}", run.code, run.request_id);

    let clipped = cli::clip_trailing_newline(&run.stdout);
    let text = if clipped.trim().is_empty() {
        // 只在 CLI 一声不吭时发生（正常路径下 `--json` 必定有一个对象）。
        // 不伪造一个 `{"ok":false}`：那会让「CLI 崩了」看起来像「CLI 说了不行」。
        format!("note-cli 没有输出（退出码 {}）", run.code)
    } else {
        clipped.to_string()
    };

    proto::ok(
        id,
        json!({
            "content": [{ "type": "text", "text": text }],
            // 非 0 一律算 tool 执行失败，但**内容照样给模型看**：
            // 那是 `Denied{reason,…}`，模型据此知道该申请权限（而不是改参数）。
            "isError": run.code != 0,
        }),
    )
}

/// 告诉模型「你现在能做什么」（D140）。这是逐字按模式说的 ——
/// 模型先读这里，再读 tools/list，两份得一致。
fn instructions(mode: tools::Mode) -> &'static str {
    match mode {
        tools::Mode::ReadOnly => "LandcNote 笔记库（只读模式）：只能搜索/查看，\
不能新建、勾任务或删除。任务按清单组织，不确定在哪个清单时先调 lists。",
        tools::Mode::Write => "LandcNote 笔记库（读写模式，不含删除）：\
可以搜索/查看/新建笔记/勾任务，但不能删除。任务按清单组织，不确定在哪个清单时先调 lists。",
        tools::Mode::Full => "LandcNote 笔记库（笔记 + 任务清单，完整模式）。\
删除不可撤销，删除前先 note_read 确认内容。\
任务按清单组织，不确定在哪个清单时先调 lists。",
    }
}
