//! 双链（D157）：正文里的 `[[目标标题]]` / `[[目标标题|别名]]` / `[[id:文档id]]`。
//!
//! # 为什么不落盘引用表
//!
//! 库是单机 JSON（文档数量在个人规模内）。出链/反链在读时从正文解析并对照当前文档集合：
//! - 改正文、改标题、删除笔记之后关系自动一致，不存在索引与正文分叉；
//! - 不需要动 `schema_version`、合并规则或旧数据迁移。
//!
//! 语法解析基于 [`plain_text`]（与搜索/摘要同一份口径）：内容历史上可能是 HTML 或
//! flutter_quill Delta，两者都能提取；`[[...]]` 本身不被 HTML 转义，纯文本原样保留。
//!
//! 解析规则（刻意保守）：
//! - `[[` 到下一个同一行的 `]]` 之间是一个链接；跨行不算；
//! - `|` 前是目标（`trim` 后非空才成立），后是别名（为空则等同无别名）；
//! - 目标以 `id:` 开头按文档 id 精确匹配；否则按**标题**匹配（`trim` 后全等）；
//! - 同名目标多篇 → `ambiguous`（不猜）；找不到 → `missing`；
//! - 反向链接**排除自己引用自己**。

use serde::Serialize;

use crate::model::{plain_text, Document};

/// 正文里出现的一个双链（未解析目标）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedLink {
    /// 目标：标题或 `id:xxx`。
    pub target: String,
    /// `|` 后的显示文字（去空白；空则 None）。
    pub alias: Option<String>,
    /// 原文片段（含 `[[ ]]`），用于装饰与反链摘要定位。
    pub raw: String,
}

/// 一条出链的解析结果（给 UI / 插件 API）。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LinkInfo {
    pub target: String,
    pub alias: Option<String>,
    /// `ok` | `missing` | `ambiguous`
    pub status: String,
    /// 仅 `ok` 时给出唯一目标 id。
    pub doc_id: Option<String>,
}

/// 一条反向链接（哪篇笔记引用了当前笔记）。
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BacklinkInfo {
    pub id: String,
    pub title: String,
    /// 引用处前后文（纯文本、约 120 字）。
    pub snippet: String,
    pub updated_at: i64,
}

/// 从正文提取双链（按出现顺序；同一目标只保留第一次出现）。
pub fn extract_links(content: &str) -> Vec<ParsedLink> {
    let text = plain_text(content);
    let mut out: Vec<ParsedLink> = Vec::new();
    let mut seen_targets: Vec<String> = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        // 找下一个 "[["
        let Some(rel) = text[i..].find("[[") else { break };
        let start = i + rel;
        let after = start + 2;
        let Some(end_rel) = text[after..].find("]]") else { break };
        let end = after + end_rel;
        let inner = &text[after..end];
        let next = end + 2;
        if inner.contains('\n') || inner.contains('\r') {
            i = next;
            continue;
        }
        let (target_part, alias_part) = match inner.split_once('|') {
            Some((t, a)) => (t, Some(a)),
            None => (inner, None),
        };
        let target = target_part.trim();
        if !target.is_empty() && !seen_targets.iter().any(|t| t == target) {
            let alias = alias_part
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            seen_targets.push(target.to_string());
            out.push(ParsedLink {
                target: target.to_string(),
                alias,
                raw: text[start..end + 2].to_string(),
            });
        }
        i = next;
    }
    out
}

/// 在文档集合里解析一个目标：`id:xxx` 按 id，其余按标题全等（可返回多篇同名）。
pub fn resolve_target<'a>(target: &str, docs: &'a [Document]) -> Vec<&'a Document> {
    let target = target.trim();
    if let Some(id) = target.strip_prefix("id:") {
        let id = id.trim();
        if id.is_empty() {
            return Vec::new();
        }
        return docs.iter().filter(|d| d.id == id).collect();
    }
    docs.iter().filter(|d| d.title.trim() == target).collect()
}

/// 某篇文档的出链解析结果。
pub fn links_of_doc(doc: &Document, docs: &[Document]) -> Vec<LinkInfo> {
    extract_links(&doc.content)
        .into_iter()
        .map(|l| {
            let matches = resolve_target(&l.target, docs);
            let (status, doc_id) = match matches.as_slice() {
                [] => ("missing", None),
                [only] => ("ok", Some(only.id.clone())),
                _ => ("ambiguous", None),
            };
            LinkInfo {
                target: l.target,
                alias: l.alias,
                status: status.to_string(),
                doc_id,
            }
        })
        .collect()
}

/// 某篇文档的反向链接：其它文档中至少有一条链接解析到它。
pub fn backlinks_of_doc(target: &Document, docs: &[Document]) -> Vec<BacklinkInfo> {
    let mut out = Vec::new();
    for src in docs {
        if src.id == target.id {
            continue; // 自引用不算反链
        }
        let parsed = extract_links(&src.content);
        let Some(hit) = parsed.iter().find(|l| {
            resolve_target(&l.target, docs)
                .iter()
                .any(|d| d.id == target.id)
        }) else {
            continue;
        };
        let text = plain_text(&src.content);
        let snippet = snippet_around_raw(&text, &hit.raw, 120);
        out.push(BacklinkInfo {
            id: src.id.clone(),
            title: src.title.clone(),
            snippet,
            updated_at: src.updated_at,
        });
    }
    out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.id.cmp(&b.id)));
    out
}

/// 纯文本里定位 `raw` 所在位置，截取前后约 `max_chars` 字（按字符，不切断 UTF-8）。
fn snippet_around_raw(text: &str, raw: &str, max_chars: usize) -> String {
    let compact: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let pos = compact.find(raw);
    let chars: Vec<char> = compact.chars().collect();
    match pos {
        Some(byte_pos) => {
            let char_pos = compact[..byte_pos].chars().count();
            let raw_chars = raw.chars().count();
            let ctx = max_chars.saturating_sub(raw_chars) / 2;
            let start = char_pos.saturating_sub(ctx);
            let end = (char_pos + raw_chars + ctx).min(chars.len());
            let mut s: String = chars[start..end].iter().collect();
            if start > 0 {
                s.insert(0, '…');
            }
            if end < chars.len() {
                s.push('…');
            }
            s
        }
        None => {
            let mut s: String = chars.iter().take(max_chars).collect();
            if chars.len() > max_chars {
                s.push('…');
            }
            s
        }
    }
}
