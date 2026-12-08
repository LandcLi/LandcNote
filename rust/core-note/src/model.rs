//! 领域模型定义。
//!
//! 所有跨端（Flutter / Tauri）概念都只在这里出现；时间统一用「Unix 毫秒」的 i64，
//! 避免 DateTime / SystemTime 在 FFI 边界上的序列化差异。

use serde::{Deserialize, Serialize};

/// 文件夹最大嵌套层数（根目录下第一层算第 1 层）。
pub const MAX_FOLDER_DEPTH: usize = 3;

/// 任务最大嵌套层数（清单下第一层算第 1 层）。
///
/// 与 Dart 侧 `TodoService.maxTaskDepth` 保持一致：深度达到该值的任务
/// 不再允许添加子任务。
pub const MAX_TASK_DEPTH: usize = 3;

/// 当前数据结构版本，用于以后写迁移逻辑。
///
/// v2：新增 `TaskList` 与任务的 `list_id` / `completed_at` / `reminder_at`。
/// v3：五类记录加 `owner_id`（D054）。旧数据靠 `serde(default)` 迁移，不写一次性脚本。
pub const SCHEMA_VERSION: u32 = 3;

/// 默认归属主体：单机本地用户。
///
/// 两个地方用它：①旧库（v2，没有 `owner_id` 字段）反序列化时的默认值；
/// ②`system` 身份（本地宿主）写入新记录时的归属。选 `u-1` 而不是 `local`，
/// 是因为票里的 subject 是 `u-<id>` —— 本地写的记录必须能被「同一个人的票」读到，
/// 写成 `local` 会让桌面端建的笔记在带票 CLI 里消失。
///
/// **值不在这里定义**：它是共享库的常量（`kit-ticket/auth.rs`）。迁移前这里写着
/// 一份字面量 `"u-1"`，与 kit 的那份是两个定义 —— 一旦哪天 kit 改成别的值，
/// 本应用的新记录就会归到旧主体上，而两边都编译通过、都能跑。转发过来就只有一个来源。
pub use kit_ticket::DEFAULT_LOCAL_OWNER;

fn default_owner() -> String {
    DEFAULT_LOCAL_OWNER.to_string()
}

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
    /// 归属主体（D054）。缺失时按 `u-1` 迁移 —— 见 `DEFAULT_LOCAL_OWNER`。
    #[serde(default = "default_owner")]
    pub owner_id: String,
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
    /// 归属主体（D054）。缺失时按 `u-1` 迁移 —— 见 `DEFAULT_LOCAL_OWNER`。
    #[serde(default = "default_owner")]
    pub owner_id: String,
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
    /// 归属主体（D054）。缺失时按 `u-1` 迁移 —— 见 `DEFAULT_LOCAL_OWNER`。
    #[serde(default = "default_owner")]
    pub owner_id: String,
}

impl Document {
    /// 纯文本预览：剥离富文本外壳，段落压成单行。
    pub fn preview(&self, max_chars: usize) -> String {
        let clean = plain_text(&self.content).replace('\n', " ");
        if clean.chars().count() > max_chars {
            let mut out: String = clean.chars().take(max_chars).collect();
            out.push_str("...");
            out
        } else {
            clean
        }
    }
}

/// 优先级。`None` 表示「未设置」，对应 Dart 侧 `Priority.none`。
///
/// 注意 Dart 侧只有 none/low/medium/high 四档，映射关系见
/// `rust/src/api/note.rs` 的 `priority_to_dto`。
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TaskPriority {
    None,
    Low,
    Normal,
    High,
    Urgent,
}

impl Default for TaskPriority {
    fn default() -> Self {
        TaskPriority::None
    }
}

/// 任务清单：任务的最外层容器（相当于笔记本之于文档）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskList {
    pub id: String,
    pub name: String,
    pub color: String,
    pub sort_order: i32,
    pub is_default: bool,
    pub created_at: i64,
    pub updated_at: i64,
    /// 归属主体（D054）。缺失时按 `u-1` 迁移 —— 见 `DEFAULT_LOCAL_OWNER`。
    #[serde(default = "default_owner")]
    pub owner_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Task {
    pub id: String,
    /// 所属清单。v1 数据没有该字段，加载时会被迁入默认清单。
    #[serde(default)]
    pub list_id: String,
    pub title: String,
    pub note: String,
    pub done: bool,
    /// 完成时间（Unix 毫秒）。未完成时为 None。
    #[serde(default)]
    pub completed_at: Option<i64>,
    /// 提醒时间（Unix 毫秒），仅作为数据保存，推送由宿主实现。
    #[serde(default)]
    pub reminder_at: Option<i64>,
    pub priority: TaskPriority,
    /// 截止时间（Unix 毫秒），None 表示不设。
    pub due_at: Option<i64>,
    pub parent_id: Option<String>,
    pub sort_order: i32,
    pub created_at: i64,
    pub updated_at: i64,
    /// 归属主体（D054）。缺失时按 `u-1` 迁移 —— 见 `DEFAULT_LOCAL_OWNER`。
    #[serde(default = "default_owner")]
    pub owner_id: String,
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

/// 把正文转成纯文本。正文在历史上有两种形态，必须都能处理：
///
/// 1. **当前版本**：flutter_quill 的 Delta JSON，形如 `[{"insert":"第一行\n"}]`；
/// 2. **更早的版本**：HTML 片段（`<p>…</p>`）。
///
/// 早先只做了 HTML 剥离，Delta 会原样漏进标题、列表摘要和搜索片段，
/// 用户看到的是 `[{"insert":"…` 这种原始 JSON 而不是内容本身。
/// 自动标题、预览、搜索片段都必须走这里，保证三处口径一致。
pub fn plain_text(content: &str) -> String {
    match delta_to_plain(content) {
        Some(text) => text,
        None => strip_html(content),
    }
}

/// 尝试按 flutter_quill 的 Delta JSON 解析；不像 Delta 就返回 `None`。
///
/// 判据是「能解析成数组，且至少有一项带 `insert` 字段」——只看是不是以 `[` 开头太松，
/// 正文里本来就可能有以方括号开头的纯文本。
fn delta_to_plain(content: &str) -> Option<String> {
    let trimmed = content.trim();
    if !trimmed.starts_with('[') {
        return None;
    }
    let ops: Vec<serde_json::Value> = serde_json::from_str(trimmed).ok()?;
    if ops.is_empty() {
        // 空数组确实是「空文档」，但更可能是历史遗留的空壳，交给 HTML 分支处理更好
        return None;
    }
    let mut out = String::new();
    let mut saw_insert = false;
    for op in &ops {
        match op.get("insert") {
            Some(serde_json::Value::String(s)) => {
                saw_insert = true;
                out.push_str(s);
            }
            // 内嵌对象（图片、视频等）用替换符占位，避免两段文字直接粘在一起
            Some(serde_json::Value::Object(_)) => {
                saw_insert = true;
                out.push('\u{fffc}');
            }
            _ => {}
        }
    }
    if saw_insert {
        Some(out)
    } else {
        None
    }
}

/// 把 flutter_quill 的 HTML 片段转成纯文本：块级标签断行，实体还原，空白折叠。
///
/// 只有「看起来像标签」的尖括号才当标签剥掉：`<` 后紧跟字母或 `/字母`，且能找到
/// 闭合的 `>`。这样 `3 < 5`、`<3 你好`、未闭合的 `<p` 都会原样保留 —— 否则正文里
/// 出现一个孤立的小于号，后面的内容会被静默吞掉（标题、摘要、搜索都用这个函数）。
///
/// 注意：新代码请用 [`plain_text`]，它会先尝试 Delta 再回落到这里。
pub fn strip_html(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '<' {
            if let Some(end) = tag_end(&chars, i) {
                let tag: String = chars[i + 1..end].iter().collect();
                if is_block_tag(&tag) {
                    out.push('\n');
                }
                i = end + 1;
                continue;
            }
            out.push('<');
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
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

/// 从 `chars[open]`（必为 `<`）判断这是不是一个真标签，返回闭合 `>` 的下标。
///
/// 判据刻意保守：`<` 之后要是 `字母` 或 `字母` 前面的 `/`，且中途不能再出现 `<`。
/// 只用保守判据就不会把 `a < b` 这类正文误当标签。
fn tag_end(chars: &[char], open: usize) -> Option<usize> {
    let mut j = open + 1;
    if j < chars.len() && chars[j] == '/' {
        j += 1;
    }
    // 标签名首字符必须是 ASCII 字母（`<?xml`、`<!--` 这类不是本应用会产生的，按文本处理）
    if j >= chars.len() || !chars[j].is_ascii_alphabetic() {
        return None;
    }
    while j < chars.len() {
        match chars[j] {
            '>' => return Some(j),
            '<' => return None,
            _ => j += 1,
        }
    }
    None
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
            owner_id: DEFAULT_LOCAL_OWNER.into(),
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
