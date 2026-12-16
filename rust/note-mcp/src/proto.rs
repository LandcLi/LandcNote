#![allow(dead_code)]
//! JSON-RPC 2.0 over stdio 的最小实现。
//!
//! 只做三件事：解析一行、造成功响应、造错误响应。不引 MCP SDK ——
//! 一个 tool 调用就是「拼 argv + 转 stdout」，SDK 的抽象会比实现本身更长，
//! 而且它会顺手把「tool 结果」包成自己的类型，那正是逐字节转发要避免的。
//!
//! MCP 的 stdio 传输是**一行一个 JSON**（不是 LSP 的 Content-Length 头），
//! 且消息内不得含裸换行 —— 所以 `serde_json::to_string` 的紧凑输出正好合规。

use serde_json::{json, Value};

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;
pub const INTERNAL_ERROR: i64 = -32603;
/// 服务器自定义错误（JSON-RPC 2.0 的 -32000..-32099 段）：tool 不在当前行为边界（D140）。
pub const TOOL_NOT_ALLOWED: i64 = -32001;

/// 本服务实现（并测过）的协议版本。
///
/// **不回声客户端要的版本。** 以前 `initialize` 把 `params.protocolVersion` 原样
/// 吐回去，于是「客户端要 2025-06-18」也会得到「2025-06-18」—— 一个我们没实现的
/// 版本号。客户端据此按新版本语义发请求，错了才发现，而且症状离根因很远。
/// spec 的做法是：服务器回**自己支持的**版本，客户端不支持就自己断开 —— 断开是
/// 可见的，假装支持不是。（与删掉 `NoTicket` 那条同一个判据：别声明没有的东西。）
pub const PROTOCOL: &str = "2024-11-05";

/// 协商结果。现在只有一个版本，所以是个常量函数；留着这个函数是为了让
/// 「服务器回的是自己的版本」这件事有一个可测的落点，而不是散在 dispatch 里。
pub fn negotiate_version(_asked: Option<&str>) -> &'static str {
    PROTOCOL
}

/// 一行读进来之后，它是什么。
///
/// `Malformed` 与 `Ignored` 分开：前者要回错误（客户端写错了），
/// 后者不吭声（客户端发来的是它自己的响应、或用例里的一行噪音）。
/// 把两者合成一种，调试时会出现「server 突然不出声」这种最难查的毛病。
pub enum Incoming {
    Request {
        id: Value,
        method: String,
        params: Value,
    },
    Notification {
        method: String,
    },
    Ignored,
    Malformed {
        id: Option<Value>,
        code: i64,
        message: String,
    },
}

pub fn parse(line: &str) -> Incoming {
    let line = line.trim();
    if line.is_empty() {
        return Incoming::Ignored;
    }
    let v: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => {
            return Incoming::Malformed {
                id: None,
                code: PARSE_ERROR,
                message: format!("JSON 解析失败：{e}"),
            }
        }
    };
    let obj = match v.as_object() {
        Some(o) => o,
        // 批量请求（数组）MCP 不用；标量更不合法。两者都当坏消息，但只在不致命时忽略。
        None => return Incoming::Ignored,
    };

    let id = obj.get("id").cloned();
    let method = match obj.get("method").and_then(|m| m.as_str()) {
        Some(m) => m.to_string(),
        None => {
            // 没有 method：这是客户端回给我们的响应（我们从不发请求），忽略。
            return Incoming::Ignored;
        }
    };
    let params = obj.get("params").cloned().unwrap_or(Value::Null);

    match id {
        // `"id": null` 按 JSON-RPC 属于坏请求：通知不得有 id，请求的 id 不得为 null。
        // 老实报错，而不是猜。
        Some(Value::Null) => Incoming::Malformed {
            id: Some(Value::Null),
            code: INVALID_REQUEST,
            message: "请求的 id 不得为 null".into(),
        },
        Some(id) => Incoming::Request { id, method, params },
        None => Incoming::Notification { method },
    }
}

pub fn ok(id: Value, result: Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string()
}

pub fn err(id: Value, code: i64, message: &str) -> String {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(id: &str, method: &str, params: &str) -> (Value, String, Value) {
        match parse(&format!(
            r#"{{"jsonrpc":"2.0","id":{id},"method":"{method}","params":{params}}}"#
        )) {
            Incoming::Request { id, method, params } => (id, method, params),
            _ => panic!("应当是 Request"),
        }
    }

    #[test]
    fn parses_request_and_notification() {
        let (id, method, params) = req("7", "tools/call", r#"{"name":"lists"}"#);
        assert_eq!(id, json!(7));
        assert_eq!(method, "tools/call");
        assert_eq!(params["name"], json!("lists"));

        // 通知没有 id，绝不能回响应（回了会让客户端把响应当新请求的应答，串味）
        assert!(matches!(
            parse(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
            Incoming::Notification { .. }
        ));
    }

    #[test]
    fn bad_input_is_reported_not_swallowed() {
        assert!(matches!(
            parse("{不是 json"),
            Incoming::Malformed { code: PARSE_ERROR, .. }
        ));
        // id 为 null：既不是请求也不是通知
        assert!(matches!(
            parse(r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#),
            Incoming::Malformed { code: INVALID_REQUEST, .. }
        ));
        // 客户端回给我们的响应 / 空行：不吭声
        assert!(matches!(parse(""), Incoming::Ignored));
        assert!(matches!(
            parse(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#),
            Incoming::Ignored
        ));
    }

    #[test]
    fn responses_are_single_line() {
        let s = ok(json!(1), json!({"a": "带\n换行"}));
        assert!(!s.contains('\n'), "响应里出现裸换行会切断消息帧：{s}");
        assert_eq!(serde_json::from_str::<Value>(&s).unwrap()["id"], json!(1));
    }

    /// 协商只回自己的版本，**不回声**客户端要的。
    ///
    /// 回归防线：回声那种写法看起来「更兼容」，实际是声明了一个没实现的版本号。
    #[test]
    fn version_is_not_echoed() {
        assert_eq!(negotiate_version(None), PROTOCOL);
        assert_eq!(negotiate_version(Some(PROTOCOL)), PROTOCOL);
        assert_eq!(negotiate_version(Some("2025-06-18")), PROTOCOL);
        assert_eq!(negotiate_version(Some("1999-01-01")), PROTOCOL);
    }
}
