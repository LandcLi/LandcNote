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

/// 一个 tool 的「行为档位」（D140）。**这是 agent 行为边界，不是授权**：
/// 它回答的是「我自己的 agent 被允许做多大范围的事」，所以放在 MCP 这层
/// （模型够得着的只有 tool）。插件的能力声明（manifest requires）是另一件事，
/// 两者不共用权限表。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// 只读：search / tasks / note_read / lists
    Read,
    /// 写但不删：note_create / task_done
    Write,
    /// 不可逆的删除：note_delete
    Dangerous,
}

/// tool 名 → 档位。不认识的名字回 None（`build` 那边会按 UnknownTool 报）。
pub fn tier(name: &str) -> Option<Tier> {
    match name {
        "search" | "tasks" | "note_read" | "lists" => Some(Tier::Read),
        "note_create" | "task_done" => Some(Tier::Write),
        "note_delete" => Some(Tier::Dangerous),
        _ => None,
    }
}

/// agent 行为边界（D140，来自 `LANDCNOTE_MODE`）：
/// - `readonly`：只暴露读类 tool，写/删在 `tools/list` 里不出现、硬调也拒
/// - `write`（**默认**）：读 + 写；**不含删除**——模型最容易把「整理」顺手做成「删掉」
/// - `full`：含 `note_delete`，必须显式开
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    ReadOnly,
    Write,
    Full,
}

impl Mode {
    pub fn parse(s: &str) -> Result<Mode, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "write" => Ok(Mode::Write),
            "readonly" | "read-only" | "read_only" | "ro" => Ok(Mode::ReadOnly),
            "full" | "all" => Ok(Mode::Full),
            other => Err(format!(
                "LANDCNOTE_MODE 不认：{other}（只认 readonly / write / full）"
            )),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::ReadOnly => "readonly",
            Mode::Write => "write",
            Mode::Full => "full",
        }
    }

    pub fn allows(self, t: Tier) -> bool {
        match self {
            Mode::ReadOnly => t == Tier::Read,
            Mode::Write => matches!(t, Tier::Read | Tier::Write),
            Mode::Full => true,
        }
    }

    pub fn allows_name(self, name: &str) -> bool {
        tier(name).map(|t| self.allows(t)).unwrap_or(false)
    }
}

/// 一次调用要执行什么。`stdin` 非空时写进子进程标准输入（`--body @-` 用）。
#[derive(Debug)]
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
    /// 参数形状不对：多给了 schema 里没有的字段，或类型不符。
    ///
    /// 为什么要拒而不是忽略：真实客户端（官方 SDK）**不会**拿 `inputSchema` 去校验
    /// `arguments` —— schema 只是给模型看的文档。所以模型多塞一个 `limit: 10`、
    /// 把 `since` 写成数字，全都会原样到这里。忽略的后果是「模型以为过滤了，
    /// 实际拿到全部」，也就是**成功但答错** —— 与 D028 同一条判据：
    /// 写下来（或悄声接受）但永不生效的东西，比报错更坏。
    ///
    /// 只验形状（是不是字符串 / 是不是布尔），**不验语义**（kind 是不是 doc）
    /// 也不验必填：语义归 CLI，那是唯一一份判断表。
    BadArg { tool: String, detail: String },
}

/// 参数形状表。`Str` 只收 JSON 字符串；`Bool` 额外收模型常写的 `"true"` / `"1"` / `"yes"`
/// （与 `flag` 的宽松解析同一套，否则「宽松收下」和「严格拒绝」会各自为政）。
#[derive(Clone, Copy)]
enum Ty {
    Str,
    Bool,
}

/// 每个 tool 的**参数闭集**。少写一个字段 = 那个字段被拒，所以这张表与
/// `schemas()` 的 `properties` 必须同步；`spec_matches_schemas` 那条测试守着。
fn spec(name: &str) -> Option<&'static [(&'static str, Ty)]> {
    const SEARCH: &[(&str, Ty)] = &[("query", Ty::Str), ("kind", Ty::Str)];
    const TASKS: &[(&str, Ty)] = &[
        ("list", Ty::Str),
        ("open", Ty::Bool),
        ("since", Ty::Str),
        ("tree", Ty::Bool),
    ];
    const TASK_DONE: &[(&str, Ty)] = &[("id", Ty::Str), ("undo", Ty::Bool)];
    const NOTE_CREATE: &[(&str, Ty)] = &[("title", Ty::Str), ("body", Ty::Str)];
    const NOTE_BY_ID: &[(&str, Ty)] = &[("id", Ty::Str)];
    const NONE: &[(&str, Ty)] = &[];

    match name {
        "search" => Some(SEARCH),
        "tasks" => Some(TASKS),
        "task_done" => Some(TASK_DONE),
        "note_create" => Some(NOTE_CREATE),
        "note_read" | "note_delete" => Some(NOTE_BY_ID),
        "lists" => Some(NONE),
        _ => None,
    }
}

fn check_args(name: &str, args: &Value) -> Result<(), BuildError> {
    let spec = spec(name).ok_or_else(|| BuildError::UnknownTool(name.to_string()))?;
    let Some(obj) = args.as_object() else {
        return Err(BuildError::BadArg {
            tool: name.to_string(),
            detail: "arguments 必须是 JSON 对象".into(),
        });
    };
    for (k, v) in obj {
        let Some((_, ty)) = spec.iter().find(|(sk, _)| sk == k) else {
            let known: Vec<&str> = spec.iter().map(|(sk, _)| *sk).collect();
            return Err(BuildError::BadArg {
                tool: name.to_string(),
                detail: format!(
                    "不认识的参数 {k}；{} 只接受 [{}]",
                    name,
                    if known.is_empty() { "无参数".to_string() } else { known.join(", ") }
                ),
            });
        };
        let ok = match ty {
            Ty::Str => v.is_string(),
            Ty::Bool => match v {
                Value::Bool(_) => true,
                Value::String(s) => matches!(s.as_str(), "true" | "false" | "1" | "0" | "yes" | "no"),
                _ => false,
            },
        };
        if !ok {
            let want = match ty {
                Ty::Str => "字符串",
                Ty::Bool => "布尔（或 \"true\"/\"false\"）",
            };
            return Err(BuildError::BadArg {
                tool: name.to_string(),
                detail: format!("{k} 应该是{want}，收到 {}", kind_of(v)),
            });
        }
    }
    Ok(())
}

fn kind_of(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "布尔",
        Value::Number(_) => "数字",
        Value::String(_) => "字符串",
        Value::Array(_) => "数组",
        Value::Object(_) => "对象",
    }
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
    // 形状先过一遍：多给的字段、错的类型在这里就被拒，不会一路走到 CLI 再被
    // 静默丢掉（CLI 的解析器只认自己认识的开关，多给的一律无视）。
    check_args(name, args)?;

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
pub fn schemas(mode: Mode) -> Value {
    let all = json!({ "tools": [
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
            "description": "读一篇笔记的全文。search 只给片段，要引用原文、改正文、或删除前确认内容时用它。",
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
    ]});
    // 行为边界（D140）：不在当前模式允许范围的 tool 直接从 tools/list 消失 ——
    // 模型的 tool 清单就是它能看见的「边界」，而不是「列出来但调了被拒」。
    let mut tools = all["tools"].as_array().cloned().unwrap_or_default();
    tools.retain(|t| {
        t.get("name")
            .and_then(|n| n.as_str())
            .map(|n| mode.allows_name(n))
            .unwrap_or(false)
    });
    json!({ "tools": tools })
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
        let s = schemas(Mode::Full);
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
            // 按 spec 把**每个**声明过的参数都填上合法值：既验「最简调用能拼出 argv」，
            // 也验「schema 里写出来的每个参数，spec 都收」。
            let args = Value::Object(
                spec(name)
                    .unwrap()
                    .iter()
                    .map(|(k, ty)| {
                        let v = match ty {
                            Ty::Str => json!("x"),
                            Ty::Bool => json!(true),
                        };
                        (k.to_string(), v)
                    })
                    .collect(),
            );
            assert!(build(name, &args).is_ok(), "tool {name} 拼不出 argv");
        }
    }

    /// 参数表与 schema 必须逐字段相同。
    ///
    /// 不同步的两种表现都要堵：schema 里有、spec 里没有 → 模型照 schema 传却被拒；
    /// schema 里没有、spec 里有 → 一个模型永远看不见的暗门。
    #[test]
    fn spec_matches_schemas() {
        let s = schemas(Mode::Full);
        for t in s["tools"].as_array().unwrap() {
            let name = t["name"].as_str().unwrap();
            let mut declared: Vec<String> = t["inputSchema"]["properties"]
                .as_object()
                .map(|o| o.keys().cloned().collect())
                .unwrap_or_default();
            declared.sort();
            let mut listed: Vec<String> =
                spec(name).unwrap_or(&[]).iter().map(|(k, _)| k.to_string()).collect();
            listed.sort();
            assert_eq!(declared, listed, "tool {name} 的参数表与 schema 不同步");
        }
    }

    /// 多给的字段必须报错，不能忽略。
    ///
    /// 「忽略」的后果不是少一个功能，是**模型以为生效了**：`{"query":"x","since":"-7d"}`
    /// 里的 since 会被丢掉，模型照样汇报「我只查了最近 7 天」。
    #[test]
    fn unknown_arg_is_rejected_not_ignored() {
        match build("search", &json!({"query": "x", "limit": 10})) {
            Err(BuildError::BadArg { tool, detail }) => {
                assert_eq!(tool, "search");
                assert!(detail.contains("limit"), "报错要指名参数：{detail}");
            }
            other => panic!("应该拒绝未知参数，实际：{other:?}"),
        }
    }

    /// 类型不符必须报错。`since` 写成数字最危险：CLI 的 `--since 30` 会被当成
    /// 一个解析不了的日期而报错，但如果哪天它学会宽松解析，就变成「静默不过滤」。
    #[test]
    fn wrong_type_is_rejected() {
        assert!(matches!(
            build("tasks", &json!({"since": 30})),
            Err(BuildError::BadArg { .. })
        ));
        assert!(matches!(
            build("tasks", &json!({"open": "maybe"})),
            Err(BuildError::BadArg { .. })
        ));
        // arguments 整体不是对象（`"arguments": "x"` 已被 proto 层拦住，这里是第二道）
        assert!(matches!(build("lists", &json!([1, 2])), Err(BuildError::BadArg { .. })));
    }

    /// 布尔要收模型常写的几种字符串写法 —— 严格拒绝它们只会让模型反复重试。
    #[test]
    fn bool_accepts_model_spellings() {
        for v in ["true", "1", "yes"] {
            let inv = build("tasks", &json!({"open": v})).expect(v);
            assert_eq!(inv.argv, vec!["tasks", "--open"], "{v} 应当算 true");
        }
        for v in ["false", "0", "no"] {
            let inv = build("tasks", &json!({"open": v})).expect(v);
            assert_eq!(inv.argv, vec!["tasks"], "{v} 应当算 false");
        }
    }

    /// 身份不能从 tool 参数走。这条以前是「多给的 as 被忽略，结果仍按环境变量」，
    /// 现在更强：`as` 根本不在 spec 里，模型**无法表达**它。
    #[test]
    fn identity_cannot_come_from_tool_args() {
        assert!(matches!(
            build("note_read", &json!({"id": "x", "as": "u-other"})),
            Err(BuildError::BadArg { .. })
        ));
        assert!(matches!(
            build("note_delete", &json!({"id": "x", "ticket": "t"})),
            Err(BuildError::BadArg { .. })
        ));
    }


    /// D140：行为边界 —— 三个档位分别能看见几个 tool、note_delete 只在 full。
    #[test]
    fn mode_gates_tools_by_tier() {
        let count = |m: Mode| schemas(m)["tools"].as_array().unwrap().len();
        assert_eq!(count(Mode::ReadOnly), 4, "只读：search/tasks/note_read/lists");
        assert_eq!(count(Mode::Write), 6, "读写：再多 note_create/task_done");
        assert_eq!(count(Mode::Full), 7, "full 才含 note_delete");

        let names = |m: Mode| -> Vec<String> {
            schemas(m)["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["name"].as_str().unwrap().to_string())
                .collect()
        };
        let ro = names(Mode::ReadOnly);
        assert!(!ro.contains(&"note_create".to_string()), "只读不该有写工具：{ro:?}");
        assert!(!ro.contains(&"note_delete".to_string()));
        let w = names(Mode::Write);
        assert!(w.contains(&"note_create".to_string()) && w.contains(&"task_done".to_string()));
        assert!(!w.contains(&"note_delete".to_string()), "默认 write 不含删除：{w:?}");
        assert!(names(Mode::Full).contains(&"note_delete".to_string()));

        // 硬调也一样拒（call_tool 在 build 前查这个）
        assert!(!Mode::Write.allows_name("note_delete"));
        assert!(Mode::Full.allows_name("note_delete"));
        assert!(!Mode::ReadOnly.allows_name("note_create"));
        assert!(Mode::ReadOnly.allows_name("note_read"));

        // 不认识的名字：tier None → 不放行（真正的 UnknownTool 由 build 报）
        assert_eq!(tier("nope"), None);
        assert!(!Mode::Full.allows_name("nope"));
    }

    /// D140：LANDCNOTE_MODE 的解析；空串 = 默认 write；拼错要报错不静默。
    #[test]
    fn mode_parse_and_default() {
        assert_eq!(Mode::parse("").unwrap(), Mode::Write);
        assert_eq!(Mode::parse("readonly").unwrap(), Mode::ReadOnly);
        assert_eq!(Mode::parse("READ-ONLY").unwrap(), Mode::ReadOnly);
        assert_eq!(Mode::parse("ro").unwrap(), Mode::ReadOnly);
        assert_eq!(Mode::parse("full").unwrap(), Mode::Full);
        assert_eq!(Mode::parse(" write ").unwrap(), Mode::Write);
        let bad_mode = Mode::parse("readwrite");
        assert!(bad_mode.is_err(), "不认的值要报错：{bad_mode:?}");
    }
}
