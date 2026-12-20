//! 读写视图：业务命令的唯一对外入口（D064 / D140）。
//!
//! `NoteCore` 的业务方法都是 `pub(crate)`，crate 外的宿主只有一个办法调到它们：
//! 先拿 [`AuthContext`]，再经 [`NoteCore::read_as`] / [`NoteCore::write_as`]。
//!
//! # D140：票已清 —— 身份只剩「本地全权 + 归属」
//!
//! 个人工作台（一个人、一台机器、离线优先）没有跨信任域，授权票（控制平面签、
//! 数据平面验）不在这套产品里。`AuthContext` 只记两件事：
//! - `subject_id()`：本次调用是谁（本地身份固定 `local`）
//! - `owner()`：本地写入归谁（`DEFAULT_LOCAL_OWNER` = `u-1`，可由 `local_as` 改）
//!
//! 没有 `allows()` / `read_bounds()` / 撤销表 —— 也就没有「每命令重建」的要求。
//! 读写视图的签名保留（`read_as(&ctx)` / `write_as(&ctx)`），只是 `ctx` 不再带能力。

use crate::{BacklinkInfo, CoreResult, CoreStats, Document, Folder, LinkInfo, NoteCore, Notebook, SearchHit, Task, TaskList};
use crate::TaskPriority;

/// 不带身份写进去的数据归谁（D054）。值与共享层一致（`u-1`）；D140 票清后本应用自持。
pub const DEFAULT_LOCAL_OWNER: &str = "u-1";

/// 一次调用的主体身份（D140）：个人工作台里只有**本地全权身份**。
///
/// 票清掉后它不再是「一张票或系统身份」—— 只记两件事：本次调用是谁（`subject`）、
/// 本地写入归谁（`local_owner`）。**没有鉴权判断**：个人工作台的信任边界就是这台机器。
#[derive(Debug, Clone)]
pub struct AuthContext {
    subject: String,
    local_owner: String,
}

impl AuthContext {
    /// 本地宿主全权身份（D017 产品语义：单机可离线用）。
    pub fn system(id: impl Into<String>) -> Self {
        Self { subject: id.into(), local_owner: DEFAULT_LOCAL_OWNER.to_string() }
    }

    pub fn local() -> Self {
        Self::system("local")
    }

    /// 本地宿主，但把写入归属改成本机某个主体。
    pub fn local_as(owner: impl Into<String>) -> Self {
        let mut ctx = Self::local();
        ctx.local_owner = owner.into();
        ctx
    }

    pub fn subject_id(&self) -> &str {
        &self.subject
    }

    /// 新记录归属谁。
    pub fn owner(&self) -> &str {
        &self.local_owner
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
    /// 本次调用的主体 id。
    pub fn subject_id(&self) -> &str {
        self.ctx.subject_id()
    }

    // ---- 以下为转发（D140：无票 = 无范围过滤） ----

    pub fn notebooks(&self) -> Vec<Notebook> {
        self.core.notebooks()
    }

    pub fn notebook(&self, id: &str) -> Option<Notebook> {
        self.core.notebook(id)
    }

    pub fn child_folders(&self, notebook_id: &str, parent_id: Option<String>) -> Vec<Folder> {
        self.core.child_folders(notebook_id, parent_id)
    }

    /// **不参与约束求值**：返回值只是个层数，不含任何记录内容。
    /// 代价是它会泄露「某处存在一个 N 层深的文件夹」。已知、可接受，见 `03-now` 的洞清单。
    pub fn folder_depth(&self, folder_id: &str) -> u32 {
        self.core.folder_depth(folder_id)
    }

    pub fn document(&self, id: &str) -> Option<Document> {
        self.core.document(id)
    }

    pub fn documents_in_folder(&self, notebook_id: &str, folder_id: Option<String>) -> Vec<Document> {
        self.core.documents_in_folder(notebook_id, folder_id)
    }

    /// 一本笔记本里的全部文档，不分文件夹层级。导出用。
    ///
    /// 与 [`Self::documents_in_folder`] 的区别是「按什么枚举」：那个按文件夹，
    /// 遇到 `folder:read` 被限住的文件夹就取不到里面的文档，而文档本身是可读的。
    /// 过滤口径与其它读方法一致 —— 只按 `documents` 的 `created_at` 判。
    pub fn documents_in_notebook(&self, notebook_id: &str) -> Vec<Document> {
        self.core.documents_in_notebook(notebook_id)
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

    /// 搜索结果里的 `SearchHit` **不含 `created_at`**，所以在视图层无从判断 ——
    /// 过滤必须在生成 hit 的循环里做。core 因此多一个带范围的入口。
    /// 这不是「取回后再筛」，恰好是唯一可能下推的位置。
    pub fn search(&self, query: String, notebook_id: Option<String>) -> Vec<SearchHit> {
        self.core.search(query, notebook_id)
    }

    /// 统计与可见集合同口径 —— 否则「列表被限住了，但 `stats` 报总数」，
    /// 约束就等于空话（agent 能算出边界外还有多少条）。见 05 规则 1 的补充。
    pub fn stats(&self) -> CoreStats {
        self.core.stats()
    }

    /// 双链（D157）：这条笔记正文里的 `[[...]]` 出链及解析状态；文档不存在 → None。
    pub fn links(&self, id: &str) -> Option<Vec<LinkInfo>> {
        self.core.links_of(id)
    }

    /// 双链（D157）：其它笔记里链接到这条的反向链接；文档不存在 → None。
    pub fn backlinks(&self, id: &str) -> Option<Vec<BacklinkInfo>> {
        self.core.backlinks_of(id)
    }
}

impl WriteView<'_> {
    /// 本次调用的主体 id。
    pub fn subject_id(&self) -> &str {
        self.ctx.subject_id()
    }

    // ---- 以下为机械转发，签名与 `NoteCore` 上的原方法逐字相同 ----

    pub fn create_notebook(&mut self, name: String, color: Option<String>) -> CoreResult<Notebook> {
        self.core.create_notebook_owned(name, color, self.ctx.owner())
    }

    pub fn rename_notebook(&mut self, id: &str, name: String) -> CoreResult<Notebook> {
        self.core.rename_notebook(id, name)
    }

    pub fn delete_notebook(&mut self, id: &str) -> CoreResult<()> {
        self.core.delete_notebook(id)
    }

    pub fn create_folder(&mut self, notebook_id: &str, name: String, parent_id: Option<String>) -> CoreResult<Folder> {
        self.core.create_folder_owned(notebook_id, name, parent_id, self.ctx.owner())
    }

    pub fn rename_folder(&mut self, id: &str, name: String) -> CoreResult<Folder> {
        self.core.rename_folder(id, name)
    }

    pub fn delete_folder(&mut self, id: &str, recursive: bool) -> CoreResult<()> {
        self.core.delete_folder(id, recursive)
    }

    pub fn create_document(&mut self, notebook_id: &str, title: String, content: String, folder_id: Option<String>) -> CoreResult<Document> {
        self.core.create_document_owned(notebook_id, title, content, folder_id, self.ctx.owner())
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

    pub fn move_document_to_notebook(&mut self, id: &str, notebook_id: &str) -> CoreResult<Document> {
        self.core.move_document_to_notebook(id, notebook_id)
    }

    pub fn delete_document(&mut self, id: &str) -> CoreResult<()> {
        self.core.delete_document(id)
    }

    pub fn create_task_list(&mut self, name: String, color: Option<String>) -> CoreResult<TaskList> {
        self.core.create_task_list_owned(name, color, self.ctx.owner())
    }

    pub fn rename_task_list(&mut self, id: &str, name: String) -> CoreResult<TaskList> {
        self.core.rename_task_list(id, name)
    }

    pub fn delete_task_list(&mut self, id: &str) -> CoreResult<()> {
        self.core.delete_task_list(id)
    }

    pub fn create_task(&mut self, list_id: Option<String>, title: String, note: String, priority: TaskPriority, due_at: Option<i64>, reminder_at: Option<i64>, parent_id: Option<String>) -> CoreResult<Task> {
        self.core.create_task_owned(list_id, title, note, priority, due_at, reminder_at, parent_id, self.ctx.owner())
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
