//! Flutter 侧唯一入口。
//!
//! 这一层只做三件事：DTO 转换、加锁、把错误转成可读字符串。
//! **不放任何业务规则** —— 规则全在 `core-note`，Tauri 用的是同一份。
//!
//! 同步（`#[frb(sync)]`）是刻意的：本地 JSON 读写是微秒级，走同步可以
//! 让 Dart 侧代码保持简单；等换到 SQLite 或网络同步时再把重操作改异步。

use std::path::PathBuf;
use std::sync::Mutex;

use core_note as core;

#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
}

// ---------------- DTO ----------------

#[derive(Debug, Clone)]
pub struct NotebookDto {
    pub id: String,
    pub name: String,
    pub color: String,
    pub parent_id: Option<String>,
    pub sort_order: i32,
    pub is_expanded: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct FolderDto {
    pub id: String,
    pub notebook_id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub sort_order: i32,
    pub is_expanded: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct DocumentDto {
    pub id: String,
    pub notebook_id: String,
    pub folder_id: Option<String>,
    pub title: String,
    pub content: String,
    pub is_favorite: bool,
    pub sort_order: i32,
    pub created_at: i64,
    pub updated_at: i64,
    /// 已剥 HTML 的纯文本预览，列表页直接用，免得每帧重算。
    pub preview: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PriorityDto {
    None,
    Low,
    Normal,
    High,
    Urgent,
}

#[derive(Debug, Clone)]
pub struct TaskListDto {
    pub id: String,
    pub name: String,
    pub color: String,
    pub sort_order: i32,
    pub is_default: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct TaskDto {
    pub id: String,
    pub list_id: String,
    pub title: String,
    pub note: String,
    pub done: bool,
    pub completed_at: Option<i64>,
    pub reminder_at: Option<i64>,
    pub priority: PriorityDto,
    pub due_at: Option<i64>,
    pub parent_id: Option<String>,
    pub sort_order: i32,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchKindDto {
    Document,
    Task,
}

#[derive(Debug, Clone)]
pub struct SearchHitDto {
    pub kind: SearchKindDto,
    pub id: String,
    pub title: String,
    pub snippet: String,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct CoreStatsDto {
    pub notebooks: u32,
    pub folders: u32,
    pub documents: u32,
    pub tasks: u32,
    pub open_tasks: u32,
    pub storage_path: String,
}

/// 一次跨语言调用取全量数据，Dart 侧缓存后同步读，避免每次 rebuild 都跨 FFI。
#[derive(Debug, Clone)]
pub struct SnapshotDto {
    pub notebooks: Vec<NotebookDto>,
    pub folders: Vec<FolderDto>,
    pub documents: Vec<DocumentDto>,
    pub task_lists: Vec<TaskListDto>,
    pub tasks: Vec<TaskDto>,
}

impl From<core::Notebook> for NotebookDto {
    fn from(v: core::Notebook) -> Self {
        Self {
            id: v.id,
            name: v.name,
            color: v.color,
            parent_id: v.parent_id,
            sort_order: v.sort_order,
            is_expanded: v.is_expanded,
            created_at: v.created_at,
            updated_at: v.updated_at,
        }
    }
}

impl From<core::Folder> for FolderDto {
    fn from(v: core::Folder) -> Self {
        Self {
            id: v.id,
            notebook_id: v.notebook_id,
            name: v.name,
            parent_id: v.parent_id,
            sort_order: v.sort_order,
            is_expanded: v.is_expanded,
            created_at: v.created_at,
            updated_at: v.updated_at,
        }
    }
}

impl From<core::Document> for DocumentDto {
    fn from(v: core::Document) -> Self {
        let preview = v.preview(120);
        Self {
            id: v.id,
            notebook_id: v.notebook_id,
            folder_id: v.folder_id,
            title: v.title,
            content: v.content,
            is_favorite: v.is_favorite,
            sort_order: v.sort_order,
            created_at: v.created_at,
            updated_at: v.updated_at,
            preview,
        }
    }
}

impl From<core::TaskPriority> for PriorityDto {
    fn from(v: core::TaskPriority) -> Self {
        match v {
            core::TaskPriority::None => PriorityDto::None,
            core::TaskPriority::Low => PriorityDto::Low,
            core::TaskPriority::Normal => PriorityDto::Normal,
            core::TaskPriority::High => PriorityDto::High,
            core::TaskPriority::Urgent => PriorityDto::Urgent,
        }
    }
}

impl From<PriorityDto> for core::TaskPriority {
    fn from(v: PriorityDto) -> Self {
        match v {
            PriorityDto::None => core::TaskPriority::None,
            PriorityDto::Low => core::TaskPriority::Low,
            PriorityDto::Normal => core::TaskPriority::Normal,
            PriorityDto::High => core::TaskPriority::High,
            PriorityDto::Urgent => core::TaskPriority::Urgent,
        }
    }
}

impl From<core::TaskList> for TaskListDto {
    fn from(v: core::TaskList) -> Self {
        Self {
            id: v.id,
            name: v.name,
            color: v.color,
            sort_order: v.sort_order,
            is_default: v.is_default,
            created_at: v.created_at,
            updated_at: v.updated_at,
        }
    }
}

impl From<core::Task> for TaskDto {
    fn from(v: core::Task) -> Self {
        Self {
            id: v.id,
            list_id: v.list_id,
            title: v.title,
            note: v.note,
            done: v.done,
            completed_at: v.completed_at,
            reminder_at: v.reminder_at,
            priority: v.priority.into(),
            due_at: v.due_at,
            parent_id: v.parent_id,
            sort_order: v.sort_order,
            created_at: v.created_at,
            updated_at: v.updated_at,
        }
    }
}

impl From<core::SearchHit> for SearchHitDto {
    fn from(v: core::SearchHit) -> Self {
        Self {
            kind: match v.kind {
                core::SearchKind::Document => SearchKindDto::Document,
                core::SearchKind::Task => SearchKindDto::Task,
            },
            id: v.id,
            title: v.title,
            snippet: v.snippet,
            updated_at: v.updated_at,
        }
    }
}

impl From<core::CoreStats> for CoreStatsDto {
    fn from(v: core::CoreStats) -> Self {
        Self {
            notebooks: v.notebooks,
            folders: v.folders,
            documents: v.documents,
            tasks: v.tasks,
            open_tasks: v.open_tasks,
            storage_path: v.storage_path,
        }
    }
}

type Res<T> = Result<T, String>;

fn map<T>(r: core::CoreResult<T>) -> Res<T> {
    r.map_err(|e| e.to_string())
}

// ---------------- 入口对象 ----------------

/// Dart 侧的 `NoteApp`：持有整个资料库。
///
/// 一份资料库 = 一个文件，Flutter 与 Tauri 打开同一个文件即可看到同一份数据。
#[flutter_rust_bridge::frb(opaque)]
pub struct NoteApp {
    inner: Mutex<core::NoteCore>,
    /// 本端的主体身份。批 1 的接口占位：票机制落地后由 Dart 侧传入并验签。
    ///
    /// `NoteCore` 的业务方法已降 `pub(crate)`，只能经 `read_as` / `write_as` 调到，
    /// 所以「忘带票」在这里是编译错误，不是运行时错误。
    ctx: core::AuthContext,
}

impl NoteApp {
    /// 打开（或初始化）资料库。`path` 由各端自己决定：
    /// Flutter 用 AppSupport 目录，Tauri 用 app_data_dir。
    pub fn open(path: String) -> Res<NoteApp> {
        let core = map(core::NoteCore::open(PathBuf::from(path)))?;
        Ok(NoteApp {
            inner: Mutex::new(core),
            ctx: core::AuthContext::local(),
        })
    }

    fn with<T>(&self, f: impl FnOnce(&core::NoteCore) -> T) -> T {
        let guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        f(&guard)
    }

    fn with_mut<T>(&self, f: impl FnOnce(&mut core::NoteCore) -> core::CoreResult<T>) -> Res<T> {
        let mut guard = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let out = map(f(&mut guard))?;
        map(guard.save())?;
        Ok(out)
    }

    // ---- 笔记本 ----
    pub fn notebooks(&self) -> Vec<NotebookDto> {
        self.with(|c| c.read_as(&self.ctx).notebooks().into_iter().map(Into::into).collect())
    }

    pub fn notebook(&self, id: String) -> Option<NotebookDto> {
        self.with(|c| c.read_as(&self.ctx).notebook(id.as_str()).map(Into::into))
    }

    pub fn create_notebook(&self, name: String, color: Option<String>) -> Res<NotebookDto> {
        self.with_mut(|c| c.write_as(&self.ctx).create_notebook(name, color)).map(Into::into)
    }

    pub fn rename_notebook(&self, id: String, name: String) -> Res<NotebookDto> {
        self.with_mut(|c| c.write_as(&self.ctx).rename_notebook(&id, name)).map(Into::into)
    }

    pub fn delete_notebook(&self, id: String) -> Res<()> {
        self.with_mut(|c| c.write_as(&self.ctx).delete_notebook(&id))
    }

    // ---- 文件夹 ----
    pub fn child_folders(&self, notebook_id: String, parent_id: Option<String>) -> Vec<FolderDto> {
        self.with(|c| {
            let c = c.read_as(&self.ctx);
            c.child_folders(&notebook_id, parent_id)
                .into_iter()
                .map(Into::into)
                .collect()
        })
    }

    pub fn create_folder(
        &self,
        notebook_id: String,
        name: String,
        parent_id: Option<String>,
    ) -> Res<FolderDto> {
        self.with_mut(|c| c.write_as(&self.ctx).create_folder(&notebook_id, name, parent_id))
            .map(Into::into)
    }

    pub fn rename_folder(&self, id: String, name: String) -> Res<FolderDto> {
        self.with_mut(|c| c.write_as(&self.ctx).rename_folder(&id, name)).map(Into::into)
    }

    pub fn delete_folder(&self, id: String, recursive: bool) -> Res<()> {
        self.with_mut(|c| c.write_as(&self.ctx).delete_folder(&id, recursive))
    }

    pub fn folder_depth(&self, id: String) -> u32 {
        self.with(|c| c.read_as(&self.ctx).folder_depth(&id))
    }

    // ---- 文档 ----
    pub fn documents_in_folder(
        &self,
        notebook_id: String,
        folder_id: Option<String>,
    ) -> Vec<DocumentDto> {
        self.with(|c| {
            let c = c.read_as(&self.ctx);
            c.documents_in_folder(&notebook_id, folder_id)
                .into_iter()
                .map(Into::into)
                .collect()
        })
    }

    pub fn document(&self, id: String) -> Option<DocumentDto> {
        self.with(|c| c.read_as(&self.ctx).document(&id).map(Into::into))
    }

    pub fn create_document(
        &self,
        notebook_id: String,
        title: String,
        content: String,
        folder_id: Option<String>,
    ) -> Res<DocumentDto> {
        self.with_mut(|c| c.write_as(&self.ctx).create_document(&notebook_id, title, content, folder_id))
            .map(Into::into)
    }

    pub fn update_document_content(&self, id: String, content: String) -> Res<DocumentDto> {
        self.with_mut(|c| c.write_as(&self.ctx).update_document_content(&id, content))
            .map(Into::into)
    }

    pub fn rename_document(&self, id: String, title: String) -> Res<DocumentDto> {
        self.with_mut(|c| c.write_as(&self.ctx).rename_document(&id, title)).map(Into::into)
    }

    pub fn toggle_favorite(&self, id: String) -> Res<DocumentDto> {
        self.with_mut(|c| c.write_as(&self.ctx).toggle_favorite(&id)).map(Into::into)
    }

    pub fn move_document(&self, id: String, folder_id: Option<String>) -> Res<DocumentDto> {
        self.with_mut(|c| c.write_as(&self.ctx).move_document(&id, folder_id)).map(Into::into)
    }

    pub fn delete_document(&self, id: String) -> Res<()> {
        self.with_mut(|c| c.write_as(&self.ctx).delete_document(&id))
    }

    pub fn favorites(&self) -> Vec<DocumentDto> {
        self.with(|c| c.read_as(&self.ctx).favorites().into_iter().map(Into::into).collect())
    }

    pub fn recent_documents(&self, limit: u32) -> Vec<DocumentDto> {
        self.with(|c| c.read_as(&self.ctx).recent_documents(limit).into_iter().map(Into::into).collect())
    }

    // ---- 任务清单 ----
    pub fn task_lists(&self) -> Vec<TaskListDto> {
        self.with(|c| c.read_as(&self.ctx).task_lists().into_iter().map(Into::into).collect())
    }

    pub fn create_task_list(&self, name: String, color: Option<String>) -> Res<TaskListDto> {
        self.with_mut(|c| c.write_as(&self.ctx).create_task_list(name, color))
            .map(Into::into)
    }

    pub fn rename_task_list(&self, id: String, name: String) -> Res<TaskListDto> {
        self.with_mut(|c| c.write_as(&self.ctx).rename_task_list(&id, name))
            .map(Into::into)
    }

    pub fn delete_task_list(&self, id: String) -> Res<()> {
        self.with_mut(|c| c.write_as(&self.ctx).delete_task_list(&id))
    }

    // ---- 待办 ----
    pub fn tasks(&self, list_id: Option<String>, parent_id: Option<String>) -> Vec<TaskDto> {
        self.with(|c| {
            let c = c.read_as(&self.ctx);
            c.tasks(list_id, parent_id)
                .into_iter()
                .map(Into::into)
                .collect()
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn create_task(
        &self,
        list_id: Option<String>,
        title: String,
        note: String,
        priority: PriorityDto,
        due_at: Option<i64>,
        reminder_at: Option<i64>,
        parent_id: Option<String>,
    ) -> Res<TaskDto> {
        self.with_mut(|c| {
            let mut c = c.write_as(&self.ctx);
            c.create_task(list_id, title, note, priority.into(), due_at, reminder_at, parent_id)
        })
        .map(Into::into)
    }

    pub fn set_task_done(&self, id: String, done: bool) -> Res<TaskDto> {
        self.with_mut(|c| c.write_as(&self.ctx).set_task_done(&id, done)).map(Into::into)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_task(
        &self,
        id: String,
        list_id: Option<String>,
        title: Option<String>,
        note: Option<String>,
        priority: Option<PriorityDto>,
        due_at: Option<i64>,
        clear_due: bool,
        reminder_at: Option<i64>,
        clear_reminder: bool,
    ) -> Res<TaskDto> {
        self.with_mut(|c| {
            let mut c = c.write_as(&self.ctx);
            c.update_task(
                &id,
                list_id,
                title,
                note,
                priority.map(Into::into),
                due_at,
                clear_due,
                reminder_at,
                clear_reminder,
            )
        })
        .map(Into::into)
    }

    pub fn delete_task(&self, id: String) -> Res<()> {
        self.with_mut(|c| c.write_as(&self.ctx).delete_task(&id))
    }

    // ---- 搜索 / 统计 ----
    /// 同步返回：搜索是纯内存扫描，Dart 侧需要在 build 里直接过滤。
    #[flutter_rust_bridge::frb(sync)]
    pub fn search(&self, query: String, notebook_id: Option<String>) -> Vec<SearchHitDto> {
        self.with(|c| {
            let c = c.read_as(&self.ctx);
            c.search(query, notebook_id)
                .into_iter()
                .map(Into::into)
                .collect()
        })
    }

    pub fn stats(&self) -> CoreStatsDto {
        self.with(|c| c.read_as(&self.ctx).stats()).into()
    }

    /// 全量快照。Dart 侧只在写操作后调用一次，然后本地缓存。
    pub fn snapshot(&self) -> SnapshotDto {
        self.with(|c| {
            // 这里要同时用业务方法（须带票）和 `store()`（辅助方法，仍在 NoteCore 上），
            // 所以不能 shadow 掉 `c`，另起一个名字。
            let v = c.read_as(&self.ctx);
            SnapshotDto {
                notebooks: v.notebooks().into_iter().map(Into::into).collect(),
                folders: c.store().folders.clone().into_iter().map(Into::into).collect(),
                documents: c.store().documents.clone().into_iter().map(Into::into).collect(),
                task_lists: v.task_lists().into_iter().map(Into::into).collect(),
                tasks: c.store().tasks.clone().into_iter().map(Into::into).collect(),
            }
        })
    }
}
