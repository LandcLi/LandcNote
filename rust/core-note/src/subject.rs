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
//! # 现在的 `AuthContext` 有两种来源，一种已经不骗人了
//!
//! - [`AuthContext::from_ticket`]：**必须**给一张 [`VerifiedTicket`]（只可能由
//!   [`crate::ticket::verify_ticket`] 产出），并当场查一次撤销表。票这条路是硬的。
//! - [`AuthContext::system`]：本地宿主的全权身份，不需要票。这是产品语义
//!   （单机可离线用），不是「票没做完所以先放行」—— 见 05 要素二
//!   `Subject.ticket` 对 System 内部调用可为空。
//!
//! 两者的区别在类型上看得见（`ctx.ticket()` 有没有值），在行为上看得见
//! （`ctx.allows()` 是恒 Ok 还是查表）。要挡的是跨进程 agent 调用方，
//! 那条路只能带票；本地进程挡不住，也不打算挡。
//!
//! # `ctx` 的生命周期是「一条命令」，不是「一个会话」
//!
//! 撤销检查落在 [`AuthContext::from_ticket`] 里，靠的就是「每命令重建一次」。
//! **宿主不要缓存带票的 `AuthContext`**：缓存会把「1 秒内失效」变成「重启才失效」，
//! 而这正是 05 要素三那条判据要防的事。CLI 的做法是每条命令在 `run()` 入口构造一次。

use crate::ticket::{res, ReadBounds, ReadScope};
use crate::{CoreResult, Document, Folder, NoteCore, Notebook, SearchHit, CoreStats, Task, TaskList};
use crate::TaskPriority;

/// 一次调用的主体身份 —— **实现在 `LandcClientFrame/rust/kit-ticket/auth.rs`，这里只转发**（D064）。
///
/// 迁移前这 190 行与 `ReadView` / `WriteView` 混在同一个文件里，看起来像业务的一部分。
/// 它不是：`subject_id()`（谁在调）、`owner()`（数据归谁）、`read_bounds()`（能看多大）
/// 这三件事三个应用必须一致，所以它在共享库里。
///
/// 留下的仍是业务：`ReadView` / `WriteView` / `mine()` / `within()` —— 那些是
/// 「笔记这类实体怎么按范围过滤」，kit 不认识任何实体。
pub use kit_ticket::AuthContext;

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

    /// 本次调用的读边界。**按调用时刻求**：`-Nd` 的粒度是天，毫秒级抖动无影响。
    ///
    /// 系统身份下全部是 [`ReadScope::All`]，下面每个方法都走零成本路径，
    /// 结果与不加票逐字节相同。
    pub fn bounds(&self) -> ReadBounds {
        // 资源表由本应用声明（`ticket::res::all()`）；kit 按名字算范围，
        // 表外的资源是 `Denied` —— 少写一个名字的表现是「那条通道全空」，不会静默漏权。
        self.ctx.read_bounds(&res::all(), crate::now_ms())
    }

    /// 归属过滤（D054）。system 身份下原样返回，带票时只留自己的。
    ///
    /// 与 `within`（`created_after` 约束）是两道独立的闸，顺序无关：
    /// 一个答「这条记录什么时候建的」，一个答「这条记录归谁」。
    fn mine<T>(&self, items: Vec<T>, owner: impl Fn(&T) -> &str) -> Vec<T> {
        match self.ctx.owner_filter() {
            None => items,
            Some(me) => items.into_iter().filter(|x| owner(x) == me).collect(),
        }
    }

    fn mine_one<T>(&self, item: Option<T>, owner: impl Fn(&T) -> &str) -> Option<T> {
        match self.ctx.owner_filter() {
            None => item,
            // 别人的单条读返回 `None`，与「不存在」同形 —— 不告诉调用方「有，但不是你的」。
            Some(me) => item.filter(|x| owner(x) == me),
        }
    }

    // ---- 以下为转发 + 可见范围过滤（系统身份下过滤恒不触发） ----

    pub fn notebooks(&self) -> Vec<Notebook> {
        let items = self.mine(self.core.notebooks(), |n| &n.owner_id);
        within(items, self.bounds().scope(res::notebook()), |n| n.created_at)
    }

    pub fn notebook(&self, id: &str) -> Option<Notebook> {
        let item = self.mine_one(self.core.notebook(id), |n| &n.owner_id);
        within_one(item, self.bounds().scope(res::notebook()), |n| n.created_at)
    }

    pub fn child_folders(&self, notebook_id: &str, parent_id: Option<String>) -> Vec<Folder> {
        let items = self.mine(self.core.child_folders(notebook_id, parent_id), |f| &f.owner_id);
        within(items, self.bounds().scope(res::folder()), |f| f.created_at)
    }

    /// **不参与约束求值**：返回值只是个层数，不含任何记录内容。
    /// 代价是它会泄露「某处存在一个 N 层深的文件夹」。已知、可接受，见 `03-now` 的洞清单。
    pub fn folder_depth(&self, folder_id: &str) -> u32 {
        self.core.folder_depth(folder_id)
    }

    pub fn document(&self, id: &str) -> Option<Document> {
        let item = self.mine_one(self.core.document(id), |d| &d.owner_id);
        within_one(item, self.bounds().scope(res::note()), |d| d.created_at)
    }

    pub fn documents_in_folder(&self, notebook_id: &str, folder_id: Option<String>) -> Vec<Document> {
        let items = self.mine(self.core.documents_in_folder(notebook_id, folder_id), |d| &d.owner_id);
        within(items, self.bounds().scope(res::note()), |d| d.created_at)
    }

    /// 一本笔记本里的全部文档，不分文件夹层级。导出用。
    ///
    /// 与 [`Self::documents_in_folder`] 的区别是「按什么枚举」：那个按文件夹，
    /// 遇到 `folder:read` 被限住的文件夹就取不到里面的文档，而文档本身是可读的。
    /// 过滤口径与其它读方法一致 —— 只按 `documents` 的 `created_at` 判。
    pub fn documents_in_notebook(&self, notebook_id: &str) -> Vec<Document> {
        let items = self.mine(self.core.documents_in_notebook(notebook_id), |d| &d.owner_id);
        within(items, self.bounds().scope(res::note()), |d| d.created_at)
    }

    pub fn favorites(&self) -> Vec<Document> {
        let items = self.mine(self.core.favorites(), |d| &d.owner_id);
        within(items, self.bounds().scope(res::note()), |d| d.created_at)
    }

    pub fn recent_documents(&self, limit: u32) -> Vec<Document> {
        let items = self.mine(self.core.recent_documents(limit), |d| &d.owner_id);
        within(items, self.bounds().scope(res::note()), |d| d.created_at)
    }

    pub fn task_lists(&self) -> Vec<TaskList> {
        let items = self.mine(self.core.task_lists(), |l| &l.owner_id);
        within(items, self.bounds().scope(res::task_list()), |l| l.created_at)
    }

    pub fn task_list(&self, id: &str) -> Option<TaskList> {
        let item = self.mine_one(self.core.task_list(id), |l| &l.owner_id);
        within_one(item, self.bounds().scope(res::task_list()), |l| l.created_at)
    }

    pub fn tasks(&self, list_id: Option<String>, parent_id: Option<String>) -> Vec<Task> {
        let items = self.mine(self.core.tasks(list_id, parent_id), |t| &t.owner_id);
        within(items, self.bounds().scope(res::task()), |t| t.created_at)
    }

    /// 搜索结果里的 `SearchHit` **不含 `created_at`**，所以在视图层无从判断 ——
    /// 过滤必须在生成 hit 的循环里做。core 因此多一个带范围的入口。
    /// 这不是「取回后再筛」，恰好是唯一可能下推的位置。
    pub fn search(&self, query: String, notebook_id: Option<String>) -> Vec<SearchHit> {
        let b = self.bounds();
        self.core.search_within(query, notebook_id, &b, self.ctx.owner_filter())
    }

    /// 统计与可见集合同口径 —— 否则「列表被限住了，但 `stats` 报总数」，
    /// 约束就等于空话（agent 能算出边界外还有多少条）。见 05 规则 1 的补充。
    pub fn stats(&self) -> CoreStats {
        let b = self.bounds();
        self.core.stats_within(&b, self.ctx.owner_filter())
    }
}

/// 集合级过滤：`All` 时原样返回（零成本路径），`Denied` 时全空。
fn within<T>(items: Vec<T>, scope: ReadScope, created_at: impl Fn(&T) -> i64) -> Vec<T> {
    match scope {
        ReadScope::All => items,
        s => items.into_iter().filter(|x| s.permits(created_at(x))).collect(),
    }
}

fn within_one<T>(item: Option<T>, scope: ReadScope, created_at: impl Fn(&T) -> i64) -> Option<T> {
    match scope {
        ReadScope::All => item,
        // 越界的单条读返回 `None`，与「不存在」同形 —— 不告诉持有者「有，但你不能看」。
        s => item.filter(|x| s.permits(created_at(x))),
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
