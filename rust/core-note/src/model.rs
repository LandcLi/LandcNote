//! 领域模型定义。
//!
//! 所有跨端（Flutter / Tauri）概念都只在这里出现；时间统一用「Unix 毫秒」的 i64，
//! 避免 DateTime / SystemTime 在 FFI 边界上的序列化差异。

use serde::{Deserialize, Serialize};

/// 文件夹最大嵌套层数（根目录下第一层算第 1 层）。
pub const MAX_FOLDER_DEPTH: usize = 3;

/// 当前数据结构版本，用于以后写迁移逻辑。
pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Notebook {
    pub id: String,
    pub name: String,
    pub color: String,
    pub parent_id: Option<String>,
    pub sort_order: i32,
    pub is_expanded: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Folder {
    pub id: String,
    pub notebook_id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub sort_order: i32,
    pub is_expanded: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Document {
    pub id: String,
    pub notebook_id: String,
    pub folder_id: Option<String>,
    pub title: String,
    pub content: String,
    pub is_favorite: bool,
    pub sort_order: i32,
    pub created_at: i64,
    pub updated_at: i64,
}

impl Document {
    /// 纯文本预览：剥掉 flutter_quill 的 HTML 标签与 `&nbsp;`，段落压成单行。
    pub fn preview(&self, max_chars: usize) -> String {
        let clean = strip_html(&self.content).replace('\n', " ");
        if clean.chars().count() > max_chars {
            let mut out: String = clean.chars().take(max_chars).collect();
            out.push_str("...");
            out
        } else {
            clean
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaskPriority {
    Low,
    Normal,
    High,
    Urgent,
}

impl Default for TaskPriority {
    fn default() -> Self {
        TaskPriority::Normal
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub note: String,
    pub done: bool,
    pub priority: TaskPriority,
    /// 截止时间（Unix 毫秒），None 表示不设。
    pub due_at: Option<i64>,
    pub parent_id: Option<String>,
    pub sort_order: i32,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 搜索结果统一表示，前端据 kind 决定图标与跳转。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum SearchKind {
    Document,
    Task,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchHit {
    pub kind: SearchKind,
    pub id: String,
    pub title: String,
    /// 命中的上下文片段（已剥 HTML 并截断）。
    pub snippet: String,
    pub updated_at: i64,
}

/// 整体快照统计，UI 侧只读展示。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CoreStats {
    pub notebooks: u32,
    pub folders: u32,
    pub documents: u32,
    pub tasks: u32,
    pub open_tasks: u32,
    pub storage_path: String,
}

/// 把 flutter_quill 的 HTML 片段转成纯文本：块级标签断行，实体还原，空白折叠。
pub fn strip_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut tag = String::new();
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => {
                in_tag = true;
                tag.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                if is_block_tag(&tag) {
                    out.push('\n');
                }
            }
            _ if in_tag => tag.push(ch),
            _ => out.push(ch),
        }
    }
    // flutter_quill 常见的实体替换 + 折叠连续空白（保留段落换行）
    let out = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    let mut collapsed = String::with_capacity(out.len());
    let mut prev_space = false;
    let mut prev_newline = false;
    for ch in out.chars() {
        if ch == '\n' {
            // 连续的块级边界（</p><p>）只保留一个换行，且换行前不留空格
            while collapsed.ends_with(' ') {
                collapsed.pop();
            }
            if !prev_newline && !collapsed.is_empty() {
                collapsed.push('\n');
            }
            prev_newline = true;
            prev_space = true;
        } else if ch.is_whitespace() {
            if !prev_space && !prev_newline {
                collapsed.push(' ');
            }
            prev_space = true;
        } else {
            collapsed.push(ch);
            prev_space = false;
            prev_newline = false;
        }
    }
    collapsed.trim().to_string()
}

fn is_block_tag(tag: &str) -> bool {
    let name = tag
        .trim()
        .trim_start_matches('/')
        .split(|c: char| c.is_whitespace() || c == '/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        name.as_str(),
        "p" | "div"
            | "br"
            | "li"
            | "ul"
            | "ol"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "blockquote"
            | "pre"
            | "tr"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_doc(content: &str) -> Document {
        Document {
            id: "d1".into(),
            notebook_id: "n1".into(),
            folder_id: None,
            title: "t".into(),
            content: content.into(),
            is_favorite: false,
            sort_order: 0,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn preview_strips_quill_html() {
        let doc = sample_doc("<p>你好&nbsp;<strong>世界</strong></p><p>第二段</p>");
        assert_eq!(doc.preview(100), "你好 世界 第二段");
    }

    #[test]
    fn preview_truncates_on_char_boundary() {
        let doc = sample_doc("一二三四五六七八九十");
        assert_eq!(doc.preview(4), "一二三四...");
    }
}
