//! 7 个 tool 与「tool 参数 → note-cli argv」的机械映射。
//!
//! 这一层**不认识笔记、不认识票、不认识权限**。它只会把 JSON 参数搬成 argv 数组，
//! 然后由 `cli.rs` 原样交给 `note-cli`。判断全部发生在 CLI 里（`requirements()` +
//! `Gate` + 票据校验），MCP 没有第二份表可抄，也就没有第二份表会漂。
//!
//! # 两条硬规则
//!
//! 1. **位置参数一律放在 `--` 之后。** 笔记标题里出现 `--` 是常态
//!    （"重构 第二阶段 --body 字面量" 就是 `cli-contract.sh` 里的一条真用例）。
//!    若把标题直接塞进 argv，`--open` 会被 CLI 当开关。CLI 已支持 `--` 字面量分隔，
//!    所以这里统一：**选项在前、`--` 在后、位置参数垫底**——一条规则覆盖 7 个 tool。
//! 2. **不做任何默认值。** 必填项缺失就报 `Missing`，不替调用方猜。
//!    静默补一个空串的后果是「搜索全部」这种看着成功、其实答错的结果。

use serde_json::{json, Value};

/// tool 名字的闭集。`tools/list` 与 `build` 都从这里取，避免两处各写一份。
/// 05 定「第一阶段 5–8 个」，07 定 7 个（含 `note_delete`，理由见那边的注）。
pub const NAMES: &[&str] = &[
    "search",
    "tasks",
    "task_done",
    "note_create",
    "note_read",
    "lists",
    "note_delete",
];

/// 一次调用要执行什么。`stdin` 非空时写进子进程标准输入（`--body @-` 用）。
pub struct Invoke {
    pub argv: Vec<String>,
    pub stdin: Option<String>,
}

#[derive(Debug)]
pub enum BuildError {
    UnknownTool(String),
    /// 必填项缺失。**这是 MCP 自己唯一会造的错**，而且不走 `isError`，
    /// 走 JSON-RPC 的 `-32602`：CLI 永远不产这个码，所以不会与「CLI 的回答」混淆，
    /// 也不会污染逐字节比对（那条请求在 CLI 侧根本没有对应物）。
    Missing(&'static str, &'static str),
}

fn s(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(|v| v.as_str()).map(str::to_string)
}

/// 布尔宽松解析：模型经常把 `true` 写成 `"true"`。
/// 「输入宽松、输出严格」是 CLI 那边定的规矩，这里跟着来，但**只对布尔**——
/// 字符串参数一律原样透传，MCP 不在里面做语义解释。
fn flag(args: &Value, key: &str) -> bool {
    match args.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => matches!(s.as_str(), "true" | "1" | "yes"),
        _ => false,
    }
}

fn need(args: &Value, key: &'static str, tool: &'static str) -> Result<String, BuildError> {
    match s(args, key) {
        Some(v) if !v.is_empty() => Ok(v),
        _ => Err(BuildError::Missing(tool, key)),
    }
}

pub fn build(name: &str, args: &Value) -> Result<Invoke, BuildError> {
    // 返回 (CLI 命令, 该命令的参数, stdin)。命令名与 tool 名**故意不同**：
    // CLI 用「资源-动作」连字符（`task-done`、`note-rm`），MCP 用下划线。
    // 这层对照就是 07 第五节那张表，只此一处。
    let (cmd, argv, stdin): (&str, Vec<String>, Option<String>) = match name {
        "search" => {
            // `--since` 刻意不暴露：CLI 的 search 明确拒绝它（`SearchHit` 只有
            // `updated_at`，与 tasks 的 `--since` 不是同一个语义）。MCP 若自己加一个，
            // 就出现「MCP 能做、CLI 做不了」——正是薄封装要防的那类分裂。
            let mut v = Vec::new();
            if let Some(k) = s(args, "kind") {
                v.push("--kind".into());
                v.push(k);
            }
            let q = need(args, "query", "search")?;
            v.push("--".into());
            v.push(q);
            ("search", v, None)
        }
        "tasks" => {
            let mut v = Vec::new();
            if let Some(id) = s(args, "list") {
                v.push("--list".into());
                v.push(id);
            }
            if flag(args, "open") {
                v.push("--open".into());
            }
            if let Some(since) = s(args, "since") {
                v.push("--since".into());
                v.push(since);
            }
            if flag(args, "tree") {
                v.push("--tree".into());
            }
            ("tasks", v, None)
        }
        "task_done" => {
            let mut v = Vec::new();
            if flag(args, "undo") {
                v.push("--undo".into());
            }
            let id = need(args, "id", "task_done")?;
            v.push("--".into());
            v.push(id);
            ("task-done", v, None)
        }
        "note_create" => {
            let title = need(args, "title", "note_create")?;
            let mut v = Vec::new();
            // 正文走 stdin（`@-`）：正文里带换行和引号是常态，
            // 走 argv 会被 CLI 的参数解析再解释一次。
            let body = s(args, "body");
            if body.is_some() {
                v.push("--body".into());
                v.push("@-".into());
            }
            v.push("--".into());
            v.push(title);
            ("add", v, body)
        }
        "note_read" => {
            let id = need(args, "id", "note_read")?;
            ("show", vec!["--".into(), id], None)
        }
        "lists" => ("lists", Vec::new(), None),
        "note_delete" => {
            let id = need(args, "id", "note_delete")?;
            // `--yes` 由 MCP 补上，是这里唯一带「判断」色彩的一行，必须说清楚：
            // CLI 的 `--yes` 防的是**人手滑**（多敲四个字符的成本极低）。tool 调用本身
            // 就是一次显式意图（模型专门选了删除工具），没有「滑」这个动作。
            // 代价是：模型误判时没有这道闸；所以 note_delete 的 description 写明不可逆。
            // 权限那一半不受影响 —— 删不掉必须由票回答，而不是由这条 `--yes` 回答。
            ("note-rm", vec!["--yes".into(), "--".into(), id], None)
        }
        other => return Err(BuildError::UnknownTool(other.to_string())),
    };

    let mut full = Vec::with_capacity(argv.len() + 1);
    full.push(cmd.to_string());
    full.extend(argv);
    Ok(Invoke { argv: full, stdin })
}

/// `tools/list` 的返回。描述写给模型看：说清「什么时候该用」，
/// 而不是复述参数名——参数名在 schema 里已经有了。
pub fn schemas() -> Value {
    json!({ "tools": [
        {
            "name": "search",
            "description": "在当前笔记库里按关键词搜笔记与任务，返回命中列表（id、标题、片段）。只知道大概内容、不知道 id 时先用它。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "关键词" },
                    "kind": {
                        "type": "string",
                        "enum": ["doc", "task"],
                        "description": "只看笔记(doc)或只看任务(task)；不给则两者都搜"
                    }
                },
                "required": ["query"]
            }
        },
        {
            "name": "tasks",
            "description": "列出任务。按清单分组返回；加 tree 返回树形结构（含子任务嵌套），不加则扁平。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "list": { "type": "string", "description": "只看某个清单（清单 id，先用 lists 拿）" },
                    "open": { "type": "boolean", "description": "只看未完成的" },
                    "since": {
                        "type": "string",
                        "description": "按创建时间过滤，如 \"-30d\" 或 \"2026-11-01\"（后者按 UTC+8 当天 00:00）"
                    },
                    "tree": { "type": "boolean", "description": "返回树形结构而不是扁平列表" }
                }
            }
        },
        {
            "name": "task_done",
            "description": "把任务标记为已完成（或加 undo 撤销完成）。这是「把第 N 条标成完成」那条路径的唯一命令。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "任务 id" },
                    "undo": { "type": "boolean", "description": "true 表示撤销完成、改回未完成" }
                },
                "required": ["id"]
            }
        },
        {
            "name": "note_create",
            "description": "新建一篇笔记。正文可以带换行和引号。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "标题" },
                    "body": { "type": "string", "description": "正文；不给则建一篇空正文的笔记" }
                },
                "required": ["title"]
            }
        },
        {
            "name": "note_read",
            "description": "读一篇笔记的全文。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "笔记 id" }
                },
                "required": ["id"]
            }
        },
        {
            "name": "lists",
            "description": "列出所有任务清单（含各自未完成数量）。不确定任务在哪个清单时先调它。",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "note_delete",
            "description": "永久删除一篇笔记，不可撤销。当前票据若不含 note:delete，会返回拒绝（而不是静默失败）。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "string", "description": "笔记 id" }
                },
                "required": ["id"]
            }
        }
    ]})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positional_args_always_after_double_dash() {
        // 标题本身就是一条 CLI 用例里的真标题；直接塞 argv 会被当成开关
        let inv = build("note_create", &json!({"title": "重构 第二阶段 --body 字面量"})).unwrap();
        assert_eq!(
            inv.argv,
            vec!["add".to_string(), "--".into(), "重构 第二阶段 --body 字面量".into()]
        );
        assert!(inv.stdin.is_none());
    }

    #[test]
    fn body_goes_through_stdin_with_flags_first() {
        let inv = build(
            "note_create",
            &json!({"title": "带引号的标题", "body": "第一行\n第二行 \"引号\""}),
        )
        .unwrap();
        assert_eq!(
            inv.argv,
            vec![
                "add".to_string(),
                "--body".into(),
                "@-".into(),
                "--".into(),
                "带引号的标题".into()
            ]
        );
        assert_eq!(inv.stdin.as_deref(), Some("第一行\n第二行 \"引号\""));
    }

    #[test]
    fn delete_always_carries_yes() {
        let inv = build("note_delete", &json!({"id": "doc_1"})).unwrap();
        assert_eq!(inv.argv, vec!["note-rm", "--yes", "--", "doc_1"]);
    }

    #[test]
    fn search_puts_kind_before_separator() {
        let inv = build("search", &json!({"query": "rust", "kind": "doc"})).unwrap();
        assert_eq!(inv.argv, vec!["search", "--kind", "doc", "--", "rust"]);
        // 不带 kind 时不产生空开关
        let inv = build("search", &json!({"query": "rust"})).unwrap();
        assert_eq!(inv.argv, vec!["search", "--", "rust"]);
    }

    #[test]
    fn tasks_maps_flags_in_fixed_order() {
        let inv = build(
            "tasks",
            &json!({"list": "L1", "open": "true", "since": "-30d", "tree": true}),
        )
        .unwrap();
        assert_eq!(
            inv.argv,
            vec!["tasks", "--list", "L1", "--open", "--since", "-30d", "--tree"]
        );
    }

    #[test]
    fn required_fields_are_not_defaulted() {
        assert!(matches!(
            build("note_read", &json!({})),
            Err(BuildError::Missing("note_read", "id"))
        ));
        // 空 query 若不拦，CLI 会把它当「搜全部」——看着成功、其实答错
        assert!(matches!(
            build("search", &json!({"query": ""})),
            Err(BuildError::Missing("search", "query"))
        ));
        assert!(matches!(
            build("nope", &json!({})),
            Err(BuildError::UnknownTool(_))
        ));
    }

    #[test]
    fn every_listed_tool_builds() {
        // NAMES、schemas、build 三处必须同步；这条在少写一处时立刻红
        let s = schemas();
        let listed: Vec<String> = s["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(listed, NAMES.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        for t in s["tools"].as_array().unwrap() {
            assert_eq!(t["inputSchema"]["type"], json!("object"));
            let name = t["name"].as_str().unwrap();
            // 只补必填项，其余走默认分支——验「最简调用也能拼出 argv」
            let args = json!({"query": "x", "id": "x", "title": "x"});
            assert!(build(name, &args).is_ok(), "tool {name} 拼不出 argv");
        }
    }
}
