//! 票据：要素一（认证）、要素三（能力）、要素四（拒绝）。
//!
//! **实现在 `LandcClientFrame/rust/kit-ticket`，这里只转发 + 声明本应用的资源名**（D064）。
//!
//! 迁移前的这份文件有 753 行，是 `LandcBookmark` 复制过来的第二份（D057 记的正是
//! 「第二个应用接进来只能复制整份文件」）。现在里边一行实现都不留 —— 判据是
//! 改 kit 的 `verify_ticket` 一处，本应用侧**零文件改动**，而行为跟着变。
//!
//! # 迁移带来的唯一语义变化：`Resource` 从闭合枚举变成开放名
//!
//! 以前是 `enum { Note, Notebook, Folder, Task, TaskList }`，现在是
//! `Resource::new("note")`。**线上格式没变**（`#[serde(transparent)]`，还是那个
//! JSON 字符串），旧票照样验得过。变的是「谁是合法资源名」这件事从**验签方**
//! 挪到了**签发方** —— 验签只需要判断「这个名字是不是我想要的那个」。
//!
//! 资源表在下面的 [`res`] 里，由本应用自己声明。kit 不认识 `note` / `notebook`
//! 这些词，这是 D064 的边界，不是遗漏。
//!
//! # 为什么资源名是函数而不是常量
//!
//! `Resource` 内部是 `String`（开放名要能装任意字符串），而 `const` 不能在
//! 编译期构造 `String`。写成 `Resource::new(res::NOTE)` 每个点都要重复一遍名字，
//! 所以这里给一组零参数函数，调用点是 `res::note()`。

pub use kit_ticket::ticket::*;

/// 本应用的资源表。**kit 不认识这些名字**，只有签发器与这里认。
pub mod res {
    use super::Resource;

    /// 单条笔记正文。`note-save` / `show` 用的就是这个。
    pub const NOTE: &str = "note";
    pub const NOTEBOOK: &str = "notebook";
    pub const FOLDER: &str = "folder";
    pub const TASK: &str = "task";
    pub const TASK_LIST: &str = "task_list";

    pub fn note() -> Resource {
        Resource::new(NOTE)
    }
    pub fn notebook() -> Resource {
        Resource::new(NOTEBOOK)
    }
    pub fn folder() -> Resource {
        Resource::new(FOLDER)
    }
    pub fn task() -> Resource {
        Resource::new(TASK)
    }
    pub fn task_list() -> Resource {
        Resource::new(TASK_LIST)
    }

    /// 全部资源。`read_bounds` 要这个表：kit 按名字逐个算范围，
    /// **表里没写的资源在 kit 那边是 `Denied`**（不是「全给」）。
    ///
    /// 顺序固定，只为了让 `--whoami` 这类输出逐字节稳定。
    pub fn all() -> [Resource; 5] {
        [note(), notebook(), folder(), task(), task_list()]
    }
}
