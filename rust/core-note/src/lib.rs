//! # core-note
//!
//! LandcNote 的领域核心。**不依赖任何 UI / 框架**，Flutter（经 `note-ffi`）
//! 与 Tauri 桌面壳（直接 `use core_note`）共用同一份实现，保证两端的
//! 数据规则、层级限制、搜索语义完全一致。
//!
//! ```no_run
//! use core_note::NoteCore;
//! let mut core = NoteCore::open(std::path::Path::new("note.json")).unwrap();
//! let nb = core.create_notebook("工作".into(), None).unwrap();
//! ```

pub mod error;
pub mod model;
pub mod persist;
pub mod store;

use std::path::{Path, PathBuf};

pub use error::{CoreError, CoreResult};
pub use model::*;
pub use store::{auto_title, now_ms, NoteStore};

/// 对外的门面：一把锁 + 一个落盘路径。
///
/// 每次写操作自动落盘（数据量小，写 JSON 够快）；读操作走内存。
#[derive(Debug)]
pub struct NoteCore {
    store: NoteStore,
    path: PathBuf,
}

impl NoteCore {
    /// 打开资料库；文件不存在则初始化一个带「默认笔记本」的空库。
    pub fn open(path: impl AsRef<Path>) -> CoreResult<Self> {
        let path = path.as_ref().to_path_buf();
        let store = persist::load_or_bootstrap(&path)?;
        Ok(Self { store, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn store(&self) -> &NoteStore {
        &self.store
    }

    /// 显式落盘；`NoteCore` 的写方法已自动调用，一般不需要手动用。
    pub fn save(&self) -> CoreResult<()> {
        persist::save(&self.path, &self.store)
    }

    fn mutate<T>(&mut self, f: impl FnOnce(&mut NoteStore) -> CoreResult<T>) -> CoreResult<T> {
        let out = f(&mut self.store)?;
        persist::save(&self.path, &self.store)?;
        Ok(out)
    }

    // ---------- 笔记本 ----------
    pub fn create_notebook(&mut self, name: String, color: Option<String>) -> CoreResult<Notebook> {
        self.mutate(|s| s.create_notebook(name, color))
    }

    pub fn rename_notebook(&mut self, id: &str, name: String) -> CoreResult<Notebook> {
        self.mutate(|s| s.rename_notebook(id, name))
    }

    pub fn delete_notebook(&mut self, id: &str) -> CoreResult<()> {
        self.mutate(|s| s.delete_notebook(id))
    }

    pub fn notebooks(&self) -> Vec<Notebook> {
        self.store.notebooks_sorted()
    }

    pub fn notebook(&self, id: &str) -> Option<Notebook> {
        self.store.notebook(id)
    }

    // ---------- 文件夹 ----------
    pub fn create_folder(
        &mut self,
        notebook_id: &str,
        name: String,
        parent_id: Option<String>,
    ) -> CoreResult<Folder> {
        self.mutate(|s| s.create_folder(notebook_id, name, parent_id))
    }

    pub fn rename_folder(&mut self, id: &str, name: String) -> CoreResult<Folder> {
        self.mutate(|s| s.rename_folder(id, name))
    }

    pub fn delete_folder(&mut self, id: &str, recursive: bool) -> CoreResult<()> {
        self.mutate(|s| s.delete_folder(id, recursive))
    }

    pub fn child_folders(&self, notebook_id: &str, parent_id: Option<String>) -> Vec<Folder> {
        self.store.child_folders(notebook_id, parent_id.as_deref())
    }

    pub fn folder_depth(&self, folder_id: &str) -> u32 {
        self.store.folder_depth(folder_id) as u32
    }

    // ---------- 文档 ----------
    pub fn create_document(
        &mut self,
        notebook_id: &str,
        title: String,
        content: String,
        folder_id: Option<String>,
    ) -> CoreResult<Document> {
        self.mutate(|s| s.create_document(notebook_id, title, content, folder_id))
    }

    pub fn update_document_content(&mut self, id: &str, content: String) -> CoreResult<Document> {
        self.mutate(|s| s.update_document_content(id, content))
    }

    pub fn rename_document(&mut self, id: &str, title: String) -> CoreResult<Document> {
        self.mutate(|s| s.rename_document(id, title))
    }

    pub fn toggle_favorite(&mut self, id: &str) -> CoreResult<Document> {
        self.mutate(|s| s.toggle_favorite(id))
    }

    pub fn move_document(&mut self, id: &str, folder_id: Option<String>) -> CoreResult<Document> {
        self.mutate(|s| s.move_document(id, folder_id))
    }

    pub fn delete_document(&mut self, id: &str) -> CoreResult<()> {
        self.mutate(|s| s.delete_document(id))
    }

    pub fn document(&self, id: &str) -> Option<Document> {
        self.store.document(id)
    }

    pub fn documents_in_folder(&self, notebook_id: &str, folder_id: Option<String>) -> Vec<Document> {
        self.store.documents_in_folder(notebook_id, folder_id.as_deref())
    }

    pub fn favorites(&self) -> Vec<Document> {
        self.store.favorites()
    }

    pub fn recent_documents(&self, limit: u32) -> Vec<Document> {
        self.store.recent_documents(limit as usize)
    }

    // ---------- 待办 ----------
    pub fn create_task(
        &mut self,
        title: String,
        note: String,
        priority: TaskPriority,
        due_at: Option<i64>,
        parent_id: Option<String>,
    ) -> CoreResult<Task> {
        self.mutate(|s| s.create_task(title, note, priority, due_at, parent_id))
    }

    pub fn set_task_done(&mut self, id: &str, done: bool) -> CoreResult<Task> {
        self.mutate(|s| s.set_task_done(id, done))
    }

    pub fn update_task(
        &mut self,
        id: &str,
        title: Option<String>,
        note: Option<String>,
        priority: Option<TaskPriority>,
        due_at: Option<i64>,
        clear_due: bool,
    ) -> CoreResult<Task> {
        self.mutate(|s| s.update_task(id, title, note, priority, due_at, clear_due))
    }

    pub fn delete_task(&mut self, id: &str) -> CoreResult<()> {
        self.mutate(|s| s.delete_task(id))
    }

    pub fn tasks(&self, parent_id: Option<String>) -> Vec<Task> {
        self.store.tasks_for(parent_id.as_deref())
    }

    // ---------- 搜索 / 统计 ----------
    pub fn search(&self, query: String, notebook_id: Option<String>) -> Vec<SearchHit> {
        self.store.search(&query, notebook_id.as_deref())
    }

    pub fn stats(&self) -> CoreStats {
        self.store.stats(&self.path.display().to_string())
    }
}
