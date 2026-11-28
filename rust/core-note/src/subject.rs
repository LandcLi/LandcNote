//! 带票视图：业务命令的唯一对外入口。
//!
//! 批 1（`strategy/06-p3-subject-migration.md`）的落地。
//! `NoteCore` 的业务方法已全部降为 `pub(crate)`，crate 外的宿主只有一个办法调到它们：
//! 先拿到 [`AuthContext`]，再经 [`NoteCore::read_as`] / [`NoteCore::write_as`]。
//! **忘记带票 = 编译错误（E0624）**，不是运行时错误 —— 这是选这个方案的全部理由。
//!
//! # 为什么是读写两个视图，不是一个
//!
//! 实测出来的：`NoteApp::with` 的闭包参数是 `&NoteCore`（不是 `&mut`），
//! 而 `with_mut` 每次调用都会 `guard.save()`（落盘）。
//! 若只做一个持 `&mut NoteCore` 的视图，`NoteApp` 里 32 处**读**调用就得全挪到
//! `with_mut` 里 —— 那等于让每次「看列表」都写一次磁盘。
//! 所以读视图借 `&`、写视图借 `&mut`，能力与借用一致。
//!
//! # 现在的 `AuthContext` 不是真的票
//!
//! [`AuthContext::new`] 目前是公开的、不做任何校验 —— 它只是**接口占位**。
//! 真正的票要按 `strategy/05-protocol-v1.md` 用 Ed25519 签名，
//! 届时构造函数会变成私有（只接受验签结果），这里会多一个 `verify` 入口。
//! **在那之前，这个类型提供的保证只有一条：调用必须显式承认「我是谁」。**
//! 挡的是「顺手写 `core.create_task(...)` 而不想调用者」，
//! 不是恶意攻击 —— 恶意攻击要靠票，不是靠类型。

use crate::{CoreResult, Document, Folder, NoteCore, Notebook, SearchHit, CoreStats, Task, TaskList};
use crate::TaskPriority;

/// 一次调用的主体身份。
///
/// 见模块文档：「现在不是真的票」。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthContext {
    subject_id: String,
}

impl AuthContext {
    /// 本地会话的临时构造。**票机制落地后这里要改成私有**（只接受验签结果）。
    pub fn new(subject_id: impl Into<String>) -> Self {
        Self { subject_id: subject_id.into() }
    }

    /// 本地单用户场景下的默认主体。
    pub fn local() -> Self {
        Self::new("local")
    }

    pub fn subject_id(&self) -> &str {
        &self.subject_id
    }
}

/// 只读带票视图。借 `&NoteCore`，与 `NoteApp::with` 的闭包参数同型。
///
/// `Copy` 是必需的，不是顺手：CLI 的 `print_tasks` / `count_open` 是递归函数，
/// 按值把视图传下去。不加 `Copy` 就得全部改成 `&ReadView`，且每个递归点都要解引用。
#[derive(Clone, Copy)]
pub struct ReadView<'a> {
    core: &'a NoteCore,
    ctx: &'a AuthContext,
}

/// 读写带票视图。借 `&mut NoteCore`，与 `NoteApp::with_mut` 的闭包参数同型。
///
/// 不实现 `Copy`：`&mut` 本来就不能复制。这是好事 —— 同一张票的写视图
/// 无法在两条分支里各留一份，借用检查器会替我们挡住「同时写两处」。
pub struct WriteView<'a> {
    core: &'a mut NoteCore,
    ctx: &'a AuthContext,
}

impl NoteCore {
    /// 业务入口（读）。
    pub fn read_as<'a>(&'a self, ctx: &'a AuthContext) -> ReadView<'a> {
        ReadView { core: self, ctx }
    }

    /// 业务入口（写）。
    pub fn write_as<'a>(&'a mut self, ctx: &'a AuthContext) -> WriteView<'a> {
        WriteView { core: self, ctx }
    }
}

impl ReadView<'_> {
    /// 本次调用的主体 id。将来 `constraints` 下推时按它过滤。
    pub fn subject_id(&self) -> &str {
        self.ctx.subject_id()
    }

    // ---- 以下为机械转发，签名与 `NoteCore` 上的原方法逐字相同 ----

    pub fn notebooks(&self) -> Vec<Notebook> {
        self.core.notebooks()
    }

    pub fn notebook(&self, id: &str) -> Option<Notebook> {
        self.core.notebook(id)
    }

    pub fn child_folders(&self, notebook_id: &str, parent_id: Option<String>) -> Vec<Folder> {
        self.core.child_folders(notebook_id, parent_id)
    }

    pub fn folder_depth(&self, folder_id: &str) -> u32 {
        self.core.folder_depth(folder_id)
    }

    pub fn document(&self, id: &str) -> Option<Document> {
        self.core.document(id)
    }

    pub fn documents_in_folder(&self, notebook_id: &str, folder_id: Option<String>) -> Vec<Document> {
        self.core.documents_in_folder(notebook_id, folder_id)
    }

    pub fn favorites(&self) -> Vec<Document> {
        self.core.favorites()
    }

    pub fn recent_documents(&self, limit: u32) -> Vec<Document> {
        self.core.recent_documents(limit)
    }

    pub fn task_lists(&self) -> Vec<TaskList> {
        self.core.task_lists()
    }

    pub fn task_list(&self, id: &str) -> Option<TaskList> {
        self.core.task_list(id)
    }

    pub fn tasks(&self, list_id: Option<String>, parent_id: Option<String>) -> Vec<Task> {
        self.core.tasks(list_id, parent_id)
    }

    pub fn search(&self, query: String, notebook_id: Option<String>) -> Vec<SearchHit> {
        self.core.search(query, notebook_id)
    }

    pub fn stats(&self) -> CoreStats {
        self.core.stats()
    }
}

impl WriteView<'_> {
    /// 本次调用的主体 id。
    pub fn subject_id(&self) -> &str {
        self.ctx.subject_id()
    }

    // ---- 以下为机械转发，签名与 `NoteCore` 上的原方法逐字相同 ----

    pub fn create_notebook(&mut self, name: String, color: Option<String>) -> CoreResult<Notebook> {
        self.core.create_notebook(name, color)
    }

    pub fn rename_notebook(&mut self, id: &str, name: String) -> CoreResult<Notebook> {
        self.core.rename_notebook(id, name)
    }

    pub fn delete_notebook(&mut self, id: &str) -> CoreResult<()> {
        self.core.delete_notebook(id)
    }

    pub fn create_folder(&mut self, notebook_id: &str, name: String, parent_id: Option<String>) -> CoreResult<Folder> {
        self.core.create_folder(notebook_id, name, parent_id)
    }

    pub fn rename_folder(&mut self, id: &str, name: String) -> CoreResult<Folder> {
        self.core.rename_folder(id, name)
    }

    pub fn delete_folder(&mut self, id: &str, recursive: bool) -> CoreResult<()> {
        self.core.delete_folder(id, recursive)
    }

    pub fn create_document(&mut self, notebook_id: &str, title: String, content: String, folder_id: Option<String>) -> CoreResult<Document> {
        self.core.create_document(notebook_id, title, content, folder_id)
    }

    pub fn update_document_content(&mut self, id: &str, content: String) -> CoreResult<Document> {
        self.core.update_document_content(id, content)
    }

    pub fn rename_document(&mut self, id: &str, title: String) -> CoreResult<Document> {
        self.core.rename_document(id, title)
    }

    pub fn toggle_favorite(&mut self, id: &str) -> CoreResult<Document> {
        self.core.toggle_favorite(id)
    }

    pub fn move_document(&mut self, id: &str, folder_id: Option<String>) -> CoreResult<Document> {
        self.core.move_document(id, folder_id)
    }

    pub fn delete_document(&mut self, id: &str) -> CoreResult<()> {
        self.core.delete_document(id)
    }

    pub fn create_task_list(&mut self, name: String, color: Option<String>) -> CoreResult<TaskList> {
        self.core.create_task_list(name, color)
    }

    pub fn rename_task_list(&mut self, id: &str, name: String) -> CoreResult<TaskList> {
        self.core.rename_task_list(id, name)
    }

    pub fn delete_task_list(&mut self, id: &str) -> CoreResult<()> {
        self.core.delete_task_list(id)
    }

    pub fn create_task(&mut self, list_id: Option<String>, title: String, note: String, priority: TaskPriority, due_at: Option<i64>, reminder_at: Option<i64>, parent_id: Option<String>) -> CoreResult<Task> {
        self.core.create_task(list_id, title, note, priority, due_at, reminder_at, parent_id)
    }

    pub fn set_task_done(&mut self, id: &str, done: bool) -> CoreResult<Task> {
        self.core.set_task_done(id, done)
    }

    pub fn update_task(&mut self, id: &str, list_id: Option<String>, title: Option<String>, note: Option<String>, priority: Option<TaskPriority>, due_at: Option<i64>, clear_due: bool, reminder_at: Option<i64>, clear_reminder: bool) -> CoreResult<Task> {
        self.core.update_task(id, list_id, title, note, priority, due_at, clear_due, reminder_at, clear_reminder)
    }

    pub fn delete_task(&mut self, id: &str) -> CoreResult<()> {
        self.core.delete_task(id)
    }
}
