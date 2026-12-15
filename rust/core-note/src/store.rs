//! 内存态存储：所有增删改查的唯一真相源。
//!
//! 这一层不碰文件、不碰 UI，纯数据操作，方便在单元测试里直接跑，
//! 也方便以后换成 SQLite 实现而不影响上层接口。

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::model::*;
use crate::ticket::{res, ReadBounds, ReadScope};

pub fn now_ms() -> i64 {
    #[cfg(test)]
    if let Some(frozen) = frozen_now() {
        return frozen;
    }
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// 测试专用的时钟钩子。**只存在于 `cfg(test)`**，不进产物。
//
// 为什么需要它：这个项目已经两次栽在「本机绿、CI 红」上，两次的根因都是
// 「两次操作在本机差 1 ms、在 CI 上同一毫秒」（排序键、id 生成）。这类 bug
// 没法靠「多跑几次」证明修好了 —— 必须能把时钟按住，稳定复现同一个毫秒。
//
// 用 thread_local：`cargo test` 每个用例一个线程，互不干扰。
thread_local! {
    #[cfg(test)]
    static FROZEN_NOW: std::cell::Cell<Option<i64>> = std::cell::Cell::new(None);
}

/// 测试里「现在几点」。两级：
///
/// 1. `with_frozen_now(..)` 按线程冻（一个用例一个线程，互不干扰）；
/// 2. 环境变量 `LANDCNOTE_FREEZE_NOW_MS` 冻**整个进程**——用来模拟「所有操作
///    都落在同一毫秒」的极端时序，排查「本机绿、快机器红」那类 bug：
///
///    ```text
///    LANDCNOTE_FREEZE_NOW_MS=1764460000000 cargo test --workspace
///    ```
///
///    这是**诊断模式**，不是日常门禁：正常情况下它应该全绿，红了就说明代码
///    在某处默认「两次操作的时间戳一定不同」。
#[cfg(test)]
fn frozen_now() -> Option<i64> {
    use std::sync::OnceLock;
    static FROM_ENV: OnceLock<Option<i64>> = OnceLock::new();
    if let Some(v) = FROZEN_NOW.with(|c| c.get()) {
        return Some(v);
    }
    *FROM_ENV.get_or_init(|| {
        std::env::var("LANDCNOTE_FREEZE_NOW_MS")
            .ok()
            .and_then(|s| s.trim().parse::<i64>().ok())
    })
}

/// 测试专用：把 [`now_ms`] 冻在 `ms` 上执行 `f`，结束（含 panic）后自动恢复。
#[cfg(test)]
pub(crate) fn with_frozen_now<T>(ms: i64, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<i64>);
    impl Drop for Restore {
        fn drop(&mut self) {
            FROZEN_NOW.with(|c| c.set(self.0));
        }
    }
    let prev = FROZEN_NOW.with(|c| c.replace(Some(ms)));
    let _restore = Restore(prev);
    f()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteStore {
    pub schema_version: u32,
    pub notebooks: Vec<Notebook>,
    pub folders: Vec<Folder>,
    pub documents: Vec<Document>,
    /// v1 数据没有这一层，`serde(default)` 保证旧文件仍能直接反序列化。
    #[serde(default)]
    pub task_lists: Vec<TaskList>,
    pub tasks: Vec<Task>,
}

impl Default for NoteStore {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            notebooks: Vec::new(),
            folders: Vec::new(),
            documents: Vec::new(),
            task_lists: Vec::new(),
            tasks: Vec::new(),
        }
    }
}

/// 默认清单的固定 id，与旧的 Dart 实现（`TaskList(id: 'default')`）一致，
/// 这样迁移过来的旧任务不需要改写 id 引用。
pub const DEFAULT_TASK_LIST_ID: &str = "default";

impl NoteStore {
    /// 全新资料库：带一个「默认笔记本」和「默认列表」，与旧版 Dart 行为一致。
    pub fn bootstrap() -> Self {
        Self::initial()
    }

    /// 真正的初始化。与 `bootstrap()` 拆开是必须的：`PersistStore::bootstrap` 的实现
    /// 要调它，若在 trait impl 里写 `Self::bootstrap()` 会调到 trait 自己 -> 无限递归。
    fn initial() -> Self {
        let mut store = Self::default();
        let now = now_ms();
        store.notebooks.push(Notebook {
            id: "default".to_string(),
            name: "默认笔记本".to_string(),
            color: "#2196F3".to_string(),
            parent_id: None,
            sort_order: 0,
            is_expanded: true,
            created_at: now,
            updated_at: now,
            owner_id: DEFAULT_LOCAL_OWNER.to_string(),
        });
        store.task_lists.push(TaskList {
            id: DEFAULT_TASK_LIST_ID.to_string(),
            name: "默认列表".to_string(),
            color: "#4CAF50".to_string(),
            sort_order: 0,
            is_default: true,
            created_at: now,
            updated_at: now,
            owner_id: DEFAULT_LOCAL_OWNER.to_string(),
        });
        store
    }

    /// 加载后的数据修复，保证 v1 文件平滑升级到 v2：
    /// 1. 清单表为空时补一个默认清单；
    /// 2. `list_id` 为空或指向不存在的清单的任务，一律归入默认清单；
    /// 3. 修正 schema_version。
    ///
    /// 这个函数是幂等的，每次加载都可以无条件调用。
    pub fn normalize(&mut self) {
        if self.task_lists.is_empty() {
            let now = now_ms();
            self.task_lists.push(TaskList {
                id: DEFAULT_TASK_LIST_ID.to_string(),
                name: "默认列表".to_string(),
                color: "#4CAF50".to_string(),
                sort_order: 0,
                is_default: true,
                created_at: now,
                updated_at: now,
                owner_id: DEFAULT_LOCAL_OWNER.to_string(),
            });
        }
        // 保证恰好有一个默认清单，且 id 指向真实存在的清单。
        if !self.task_lists.iter().any(|l| l.is_default) {
            if let Some(first) = self.task_lists.first_mut() {
                first.is_default = true;
            }
        }
        let valid_ids: Vec<String> = self.task_lists.iter().map(|l| l.id.clone()).collect();
        for task in &mut self.tasks {
            if task.list_id.is_empty() || !valid_ids.iter().any(|id| id == &task.list_id) {
                task.list_id = DEFAULT_TASK_LIST_ID.to_string();
            }
        }
        // --- v3：归属主体（D054） ---
        //
        // 旧文件没有 `owner_id`，反序列化时 `serde(default)` 已经填成 `u-1`；
        // 这里再兜一次空串，是因为数据文件可能被外部工具改成 `"owner_id": ""` ——
        // 那样的记录**不属于任何人**，带票读永远看不见，看起来就是「数据丢了」。
        let fix = |o: &mut String| {
            if o.trim().is_empty() {
                *o = DEFAULT_LOCAL_OWNER.to_string();
            }
        };
        for n in &mut self.notebooks { fix(&mut n.owner_id); }
        for f in &mut self.folders { fix(&mut f.owner_id); }
        for d in &mut self.documents { fix(&mut d.owner_id); }
        for l in &mut self.task_lists { fix(&mut l.owner_id); }
        for t in &mut self.tasks { fix(&mut t.owner_id); }

        if self.schema_version < SCHEMA_VERSION {
            self.schema_version = SCHEMA_VERSION;
        }
    }

    /// 确保默认清单存在并返回其 id。
    pub fn default_task_list_id(&self) -> String {
        self.task_lists
            .iter()
            .find(|l| l.is_default)
            .or_else(|| self.task_lists.first())
            .map(|l| l.id.clone())
            .unwrap_or_else(|| DEFAULT_TASK_LIST_ID.to_string())
    }

    /// 生成记录 id：`{prefix}{毫秒}_{pid}_{进程内序号}`。
    ///
    /// **唯一性不能只靠「毫秒 + 本实例的计数器」。** 两个实例（桌面端 + CLI，
    /// 或者测试里的两个 `NoteCore`）从同一份文件读到同一个计数器，在同一毫秒
    /// 各建一条，就会拿到完全相同的 id；合并层按 id 认记录，于是后写的那条
    /// 静默覆盖先写的 —— 正是合并层要防的事故，却由 id 生成引入。
    /// 2026-11-28 CI 就是这么红的（`report.added = 0`，本机两次写盘差 1 ms 看不见）。
    ///
    /// 三个成分各管一件事：
    /// - 毫秒：id 大致按时间递增，排查时能看出先后；
    /// - `pid`：区分进程（CLI 与桌面端是两个进程）；
    /// - 进程内全局序号：区分**同一个进程里的多个实例**，pid 管不了这一层。
    fn next_id(&mut self, prefix: &str) -> String {
        use std::sync::atomic::{AtomicU64, Ordering};
        static PROCESS_SEQ: AtomicU64 = AtomicU64::new(0);
        let seq = PROCESS_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
        format!("{prefix}{}_{}_{}", now_ms(), std::process::id(), seq)
    }

    // ---------- 笔记本 ----------

    /// 归属默认本地主体 —— 带票写入走 `WriteView`，它调 `_owned` 变体传票的主体（D054）。
    pub fn create_notebook(&mut self, name: String, color: Option<String>) -> CoreResult<Notebook> {
        self.create_notebook_owned(name, color, DEFAULT_LOCAL_OWNER)
    }

    pub(crate) fn create_notebook_owned(
        &mut self,
        name: String,
        color: Option<String>,
        owner: &str,
    ) -> CoreResult<Notebook> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(CoreError::Invalid("笔记本名称不能为空".into()));
        }
        let now = now_ms();
        let id = self.next_id("nb_");
        let notebook = Notebook {
            id,
            name,
            color: color.unwrap_or_else(|| "#2196F3".to_string()),
            parent_id: None,
            sort_order: self.notebooks.len() as i32,
            is_expanded: true,
            created_at: now,
            updated_at: now,
            owner_id: owner.to_string(),
        };
        self.notebooks.push(notebook.clone());
        Ok(notebook)
    }

    pub fn rename_notebook(&mut self, id: &str, name: String) -> CoreResult<Notebook> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(CoreError::Invalid("笔记本名称不能为空".into()));
        }
        let nb = self
            .notebooks
            .iter_mut()
            .find(|n| n.id == id)
            .ok_or_else(|| CoreError::not_found("笔记本", id))?;
        nb.name = name;
        nb.updated_at = now_ms();
        Ok(nb.clone())
    }

    /// 删除笔记本并级联清理其下所有文件夹与文档。
    pub fn delete_notebook(&mut self, id: &str) -> CoreResult<()> {
        if !self.notebooks.iter().any(|n| n.id == id) {
            return Err(CoreError::not_found("笔记本", id));
        }
        self.notebooks.retain(|n| n.id != id);
        self.folders.retain(|f| f.notebook_id != id);
        self.documents.retain(|d| d.notebook_id != id);
        Ok(())
    }

    pub fn notebook(&self, id: &str) -> Option<Notebook> {
        self.notebooks.iter().find(|n| n.id == id).cloned()
    }

    pub fn notebooks_sorted(&self) -> Vec<Notebook> {
        let mut list = self.notebooks.clone();
        list.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then(a.name.cmp(&b.name)));
        list
    }

    // ---------- 文件夹 ----------

    /// 文件夹在树里的层级：根下第一层为 1。
    pub fn folder_depth(&self, folder_id: &str) -> usize {
        let mut depth = 0usize;
        let mut cursor = self.folders.iter().find(|f| f.id == folder_id);
        while let Some(folder) = cursor {
            depth += 1;
            if depth > 16 {
                break; // 防御脏数据成环
            }
            cursor = folder
                .parent_id
                .as_deref()
                .and_then(|pid| self.folders.iter().find(|f| f.id == pid));
        }
        depth
    }

    /// 归属默认本地主体 —— 带票写入走 `WriteView`，它调 `_owned` 变体传票的主体（D054）。
    pub fn create_folder(
        &mut self,
        notebook_id: &str,
        name: String,
        parent_id: Option<String>,
    ) -> CoreResult<Folder> {
        self.create_folder_owned(notebook_id, name, parent_id, DEFAULT_LOCAL_OWNER)
    }

    pub(crate) fn create_folder_owned(
        &mut self,
        notebook_id: &str,
        name: String,
        parent_id: Option<String>,
        owner: &str,
    ) -> CoreResult<Folder> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(CoreError::Invalid("文件夹名称不能为空".into()));
        }
        if !self.notebooks.iter().any(|n| n.id == notebook_id) {
            return Err(CoreError::not_found("笔记本", notebook_id));
        }
        if let Some(pid) = parent_id.as_deref() {
            let parent = self
                .folders
                .iter()
                .find(|f| f.id == pid)
                .ok_or_else(|| CoreError::not_found("父文件夹", pid))?;
            if parent.notebook_id != notebook_id {
                return Err(CoreError::Invalid("父文件夹不属于该笔记本".into()));
            }
            if self.folder_depth(pid) >= MAX_FOLDER_DEPTH {
                return Err(CoreError::Invalid(format!(
                    "已达到最大层级限制（{}层）",
                    MAX_FOLDER_DEPTH
                )));
            }
        }
        let now = now_ms();
        let id = self.next_id("fd_");
        let sort_order = self
            .folders
            .iter()
            .filter(|f| f.notebook_id == notebook_id && f.parent_id == parent_id)
            .map(|f| f.sort_order)
            .max()
            .map_or(0, |m| m + 1);
        let folder = Folder {
            id,
            notebook_id: notebook_id.to_string(),
            name,
            parent_id,
            sort_order,
            is_expanded: true,
            created_at: now,
            updated_at: now,
            owner_id: owner.to_string(),
        };
        self.folders.push(folder.clone());
        Ok(folder)
    }

    pub fn rename_folder(&mut self, id: &str, name: String) -> CoreResult<Folder> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(CoreError::Invalid("文件夹名称不能为空".into()));
        }
        let folder = self
            .folders
            .iter_mut()
            .find(|f| f.id == id)
            .ok_or_else(|| CoreError::not_found("文件夹", id))?;
        folder.name = name;
        folder.updated_at = now_ms();
        Ok(folder.clone())
    }

    /// recursive=true 时连子文件夹一起删；否则子文件夹与文档上提为「未归档」。
    pub fn delete_folder(&mut self, id: &str, recursive: bool) -> CoreResult<()> {
        if !self.folders.iter().any(|f| f.id == id) {
            return Err(CoreError::not_found("文件夹", id));
        }
        if recursive {
            let mut doomed = vec![id.to_string()];
            let mut i = 0;
            while i < doomed.len() {
                let current = doomed[i].clone();
                for child in self.folders.iter().filter(|f| f.parent_id.as_deref() == Some(current.as_str())) {
                    doomed.push(child.id.clone());
                }
                i += 1;
            }
            self.documents.retain(|d| match d.folder_id.as_deref() {
                Some(fid) => !doomed.iter().any(|x| x == fid),
                None => true,
            });
            self.folders.retain(|f| !doomed.iter().any(|x| x == &f.id));
        } else {
            for child in self.folders.iter_mut().filter(|f| f.parent_id.as_deref() == Some(id)) {
                child.parent_id = None;
                child.updated_at = now_ms();
            }
            for doc in self.documents.iter_mut().filter(|d| d.folder_id.as_deref() == Some(id)) {
                doc.folder_id = None;
                doc.updated_at = now_ms();
            }
            self.folders.retain(|f| f.id != id);
        }
        Ok(())
    }

    pub fn child_folders(&self, notebook_id: &str, parent_id: Option<&str>) -> Vec<Folder> {
        let mut list: Vec<Folder> = self
            .folders
            .iter()
            .filter(|f| f.notebook_id == notebook_id && f.parent_id.as_deref() == parent_id)
            .cloned()
            .collect();
        list.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then(a.name.cmp(&b.name)));
        list
    }

    // ---------- 文档 ----------

    /// 归属默认本地主体 —— 带票写入走 `WriteView`，它调 `_owned` 变体传票的主体（D054）。
    pub fn create_document(
        &mut self,
        notebook_id: &str,
        title: String,
        content: String,
        folder_id: Option<String>,
    ) -> CoreResult<Document> {
        self.create_document_owned(notebook_id, title, content, folder_id, DEFAULT_LOCAL_OWNER)
    }

    pub(crate) fn create_document_owned(
        &mut self,
        notebook_id: &str,
        title: String,
        content: String,
        folder_id: Option<String>,
        owner: &str,
    ) -> CoreResult<Document> {
        if !self.notebooks.iter().any(|n| n.id == notebook_id) {
            return Err(CoreError::not_found("笔记本", notebook_id));
        }
        if let Some(fid) = folder_id.as_deref() {
            let folder = self
                .folders
                .iter()
                .find(|f| f.id == fid)
                .ok_or_else(|| CoreError::not_found("文件夹", fid))?;
            if folder.notebook_id != notebook_id {
                return Err(CoreError::Invalid("文件夹不属于该笔记本".into()));
            }
        }
        let now = now_ms();
        let id = self.next_id("doc_");
        // 标题留空时按正文首行自动补，规则与 `update_document_content` 完全一致。
        //
        // 但只在正文已经非空时才补：新建一篇空白笔记应当保持空标题（列表里显示
        // 「未命名笔记」），等用户真正写进正文再命名，不能一创建就变成「无标题」。
        // 早先只有 update 路径会补标题，于是「先建空标题、再写正文」能自动命名，
        // 而在新建时就把正文一起提交（UI 的做法）反而永远拿不到自动标题。
        let title = if title.trim().is_empty() && !content.trim().is_empty() {
            auto_title(&content)
        } else {
            title
        };
        let doc = Document {
            id,
            notebook_id: notebook_id.to_string(),
            folder_id,
            title,
            content,
            is_favorite: false,
            sort_order: 0,
            created_at: now,
            updated_at: now,
            owner_id: owner.to_string(),
        };
        self.documents.push(doc.clone());
        Ok(doc)
    }

    /// 只写正文；标题留空时按正文首行自动补，避免列表里全是「无标题」。
    pub fn update_document_content(&mut self, id: &str, content: String) -> CoreResult<Document> {
        let doc = self
            .documents
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| CoreError::not_found("文档", id))?;
        doc.content = content;
        doc.updated_at = now_ms();
        if doc.title.trim().is_empty() {
            doc.title = auto_title(&doc.content);
        }
        Ok(doc.clone())
    }

    pub fn rename_document(&mut self, id: &str, title: String) -> CoreResult<Document> {
        let doc = self
            .documents
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| CoreError::not_found("文档", id))?;
        doc.title = title;
        doc.updated_at = now_ms();
        Ok(doc.clone())
    }

    pub fn toggle_favorite(&mut self, id: &str) -> CoreResult<Document> {
        let doc = self
            .documents
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| CoreError::not_found("文档", id))?;
        doc.is_favorite = !doc.is_favorite;
        doc.updated_at = now_ms();
        Ok(doc.clone())
    }

    pub fn move_document(&mut self, id: &str, folder_id: Option<String>) -> CoreResult<Document> {
        // 归属校验：文档的笔记本是既定的；目标文件夹必须在**同一本**里。
        // 不校验时传别本的 folder_id 也能成功，造出 notebook_id 与 folder_id
        // 不一致的文档 —— 它不在任何 documents_in_folder 的结果里（那个查询
        // 要两列同时等），列表里等于消失（D136）。
        let doc_nb = self
            .documents
            .iter()
            .find(|d| d.id == id)
            .ok_or_else(|| CoreError::not_found("文档", id))?
            .notebook_id
            .clone();
        if let Some(fid) = folder_id.as_deref() {
            let f = self
                .folders
                .iter()
                .find(|f| f.id == fid)
                .ok_or_else(|| CoreError::not_found("文件夹", fid))?;
            if f.notebook_id != doc_nb {
                return Err(CoreError::Invalid(format!(
                    "文件夹 {fid} 不在文档 {id} 的笔记本里（跨本移动不是改 folder_id 能做的事）"
                )));
            }
        }
        let doc = self
            .documents
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| CoreError::not_found("文档", id))?;
        doc.folder_id = folder_id;
        doc.updated_at = now_ms();
        Ok(doc.clone())
    }

    /// 把文档移到另一个笔记本的**根**（D138）。
    ///
    /// 跨本必须清 `folder_id`：那个文件夹属于旧本，留着就是 D136 修掉的
    /// 「两列不一致 → 任何查询都看不到」。目标本要存在。
    pub fn move_document_to_notebook(&mut self, id: &str, notebook_id: &str) -> CoreResult<Document> {
        if !self.notebooks.iter().any(|n| n.id == notebook_id) {
            return Err(CoreError::not_found("笔记本", notebook_id));
        }
        let doc = self
            .documents
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| CoreError::not_found("文档", id))?;
        doc.notebook_id = notebook_id.to_string();
        doc.folder_id = None;
        doc.updated_at = now_ms();
        Ok(doc.clone())
    }

    pub fn delete_document(&mut self, id: &str) -> CoreResult<()> {
        let before = self.documents.len();
        self.documents.retain(|d| d.id != id);
        if self.documents.len() == before {
            return Err(CoreError::not_found("文档", id));
        }
        Ok(())
    }

    pub fn document(&self, id: &str) -> Option<Document> {
        self.documents.iter().find(|d| d.id == id).cloned()
    }

    pub fn documents_in_folder(&self, notebook_id: &str, folder_id: Option<&str>) -> Vec<Document> {
        let mut list: Vec<Document> = self
            .documents
            .iter()
            .filter(|d| d.notebook_id == notebook_id && d.folder_id.as_deref() == folder_id)
            .cloned()
            .collect();
        list.sort_by(|a, b| a.sort_order.cmp(&b.sort_order).then(b.updated_at.cmp(&a.updated_at)));
        list
    }

    /// 一本笔记本里的全部文档，**不分文件夹层级**。
    ///
    /// 存在的理由只有一个：导出必须能枚举「这本笔记本里有哪些文档」，而不能靠
    /// 「先拿到文件夹列表再逐层取」。后者在票限制了 `folder:read` 时会漏 ——
    /// 文件夹看不见，里面的文档就不在遍历路径上，但它们本身是可读的。
    pub fn documents_in_notebook(&self, notebook_id: &str) -> Vec<Document> {
        let mut list: Vec<Document> = self
            .documents
            .iter()
            .filter(|d| d.notebook_id == notebook_id)
            .cloned()
            .collect();
        // 排序键选 (created_at, id) 而不是 updated_at：导出要能两两 `cmp`，
        // 而 updated_at 会在两次导出之间被别的进程改掉。
        list.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
        list
    }

    pub fn favorites(&self) -> Vec<Document> {
        let mut list: Vec<Document> = self.documents.iter().filter(|d| d.is_favorite).cloned().collect();
        list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        list
    }

    pub fn recent_documents(&self, limit: usize) -> Vec<Document> {
        let mut list = self.documents.clone();
        list.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        list.into_iter().take(limit).collect()
    }

    // ---------- 任务清单 ----------

    /// 归属默认本地主体 —— 带票写入走 `WriteView`，它调 `_owned` 变体传票的主体（D054）。
    pub fn create_task_list(&mut self, name: String, color: Option<String>) -> CoreResult<TaskList> {
        self.create_task_list_owned(name, color, DEFAULT_LOCAL_OWNER)
    }

    pub(crate) fn create_task_list_owned(
        &mut self,
        name: String,
        color: Option<String>,
        owner: &str,
    ) -> CoreResult<TaskList> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(CoreError::Invalid("清单名称不能为空".into()));
        }
        let now = now_ms();
        let id = self.next_id("tl_");
        // 用「已有最大序号 + 1」，不能用 len()：删掉过清单之后 len 会小于已有的
        // 最大序号，新建出来的清单就会和现有清单撞号（实测都是 2），
        // 依赖 sort_order 排序的地方顺序变得不可预期。
        let sort_order = self
            .task_lists
            .iter()
            .map(|l| l.sort_order)
            .max()
            .map_or(0, |m| m + 1);
        let list = TaskList {
            id,
            name,
            color: color.unwrap_or_else(|| "#4CAF50".to_string()),
            sort_order,
            is_default: self.task_lists.is_empty(),
            created_at: now,
            updated_at: now,
            owner_id: owner.to_string(),
        };
        self.task_lists.push(list.clone());
        Ok(list)
    }

    pub fn rename_task_list(&mut self, id: &str, name: String) -> CoreResult<TaskList> {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err(CoreError::Invalid("清单名称不能为空".into()));
        }
        let list = self
            .task_lists
            .iter_mut()
            .find(|l| l.id == id)
            .ok_or_else(|| CoreError::not_found("任务清单", id))?;
        list.name = name;
        list.updated_at = now_ms();
        Ok(list.clone())
    }

    /// 删除清单：其下所有任务一并删除（含子任务）。
    /// 若删的是默认清单，把默认标记转给剩下的第一个清单。
    pub fn delete_task_list(&mut self, id: &str) -> CoreResult<()> {
        let idx = self
            .task_lists
            .iter()
            .position(|l| l.id == id)
            .ok_or_else(|| CoreError::not_found("任务清单", id))?;
        let was_default = self.task_lists[idx].is_default;
        self.task_lists.remove(idx);
        // 收集该清单下所有任务及其后代
        let mut doomed: Vec<String> = self
            .tasks
            .iter()
            .filter(|t| t.list_id == id)
            .map(|t| t.id.clone())
            .collect();
        let mut i = 0;
        while i < doomed.len() {
            let current = doomed[i].clone();
            for child in self
                .tasks
                .iter()
                .filter(|t| t.parent_id.as_deref() == Some(current.as_str()))
            {
                doomed.push(child.id.clone());
            }
            i += 1;
        }
        self.tasks.retain(|t| !doomed.iter().any(|x| x == &t.id));

        if was_default {
            if let Some(first) = self.task_lists.first_mut() {
                first.is_default = true;
            }
        }
        // 清单被删空时，下次读写前重建默认清单，避免出现「无清单」状态。
        if self.task_lists.is_empty() {
            self.normalize();
        }
        Ok(())
    }

    pub fn task_list(&self, id: &str) -> Option<TaskList> {
        self.task_lists.iter().find(|l| l.id == id).cloned()
    }

    pub fn task_lists_sorted(&self) -> Vec<TaskList> {
        let mut list = self.task_lists.clone();
        list.sort_by(|a, b| {
            b.is_default
                .cmp(&a.is_default)
                .then(a.sort_order.cmp(&b.sort_order))
                .then(a.created_at.cmp(&b.created_at))
        });
        list
    }

    /// 计算任务自身所在的层级（任务本身算 1 层）。找不到时返回 0。
    pub fn task_depth(&self, task_id: &str) -> usize {
        let mut depth = 0usize;
        let mut current = Some(task_id.to_string());
        while let Some(id) = current {
            if depth > MAX_TASK_DEPTH + 1 {
                break; // 防御脏数据里的环
            }
            match self.tasks.iter().find(|t| t.id == id) {
                Some(t) => {
                    depth += 1;
                    current = t.parent_id.clone();
                }
                None => break,
            }
        }
        depth
    }

    // ---------- 待办 ----------

    #[allow(clippy::too_many_arguments)]
    /// 归属默认本地主体 —— 带票写入走 `WriteView`，它调 `_owned` 变体传票的主体（D054）。
    pub fn create_task(
        &mut self,
        list_id: Option<String>,
        title: String,
        note: String,
        priority: TaskPriority,
        due_at: Option<i64>,
        reminder_at: Option<i64>,
        parent_id: Option<String>,
    ) -> CoreResult<Task> {
        self.create_task_owned(list_id, title, note, priority, due_at, reminder_at, parent_id, DEFAULT_LOCAL_OWNER)
    }

    pub(crate) fn create_task_owned(
        &mut self,
        list_id: Option<String>,
        title: String,
        note: String,
        priority: TaskPriority,
        due_at: Option<i64>,
        reminder_at: Option<i64>,
        parent_id: Option<String>,
        owner: &str,
    ) -> CoreResult<Task> {
        let title = title.trim().to_string();
        if title.is_empty() {
            return Err(CoreError::Invalid("任务标题不能为空".into()));
        }
        // 清单：未指定或指定的清单不存在时落到默认清单
        let list_id = match list_id {
            Some(id) if self.task_lists.iter().any(|l| l.id == id) => id,
            Some(id) if !id.is_empty() => {
                return Err(CoreError::not_found("任务清单", &id));
            }
            _ => self.default_task_list_id(),
        };
        // 父子关系与层级：与 Dart 侧 MAX_TASK_DEPTH 语义一致
        if let Some(pid) = parent_id.as_deref() {
            if !self.tasks.iter().any(|t| t.id == pid) {
                return Err(CoreError::not_found("父任务", pid));
            }
            if self.task_depth(pid) >= MAX_TASK_DEPTH {
                return Err(CoreError::Invalid(format!(
                    "已达到最大层级限制（{}层）",
                    MAX_TASK_DEPTH + 1
                )));
            }
        }
        let now = now_ms();
        let id = self.next_id("tk_");
        let task = Task {
            id,
            list_id,
            title,
            note,
            done: false,
            completed_at: None,
            reminder_at,
            priority,
            due_at,
            parent_id,
            sort_order: 0,
            created_at: now,
            updated_at: now,
            owner_id: owner.to_string(),
        };
        self.tasks.push(task.clone());
        Ok(task)
    }

    pub fn set_task_done(&mut self, id: &str, done: bool) -> CoreResult<Task> {
        let now = now_ms();
        let idx = self
            .tasks
            .iter()
            .position(|t| t.id == id)
            .ok_or_else(|| CoreError::not_found("任务", id))?;
        self.tasks[idx].done = done;
        // 完成时记录完成时间；取消完成时清空，与 Dart 侧行为一致
        self.tasks[idx].completed_at = if done { Some(now) } else { None };
        self.tasks[idx].updated_at = now;
        let result = self.tasks[idx].clone();

        // 取消完成时，祖先链必须一并回到未完成：
        // 子任务未完成而父任务仍显示已完成，会让 UI 的任务树状态自相矛盾。
        if !done {
            let mut parent = result.parent_id.clone();
            let mut guard = 0usize;
            while let Some(pid) = parent {
                guard += 1;
                if guard > MAX_TASK_DEPTH + 2 {
                    break; // 防御脏数据里的环
                }
                match self.tasks.iter_mut().find(|t| t.id == pid) {
                    Some(p) => {
                        if p.done || p.completed_at.is_some() {
                            p.done = false;
                            p.completed_at = None;
                            p.updated_at = now;
                        }
                        parent = p.parent_id.clone();
                    }
                    None => break,
                }
            }
        }
        Ok(result)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_task(
        &mut self,
        id: &str,
        list_id: Option<String>,
        title: Option<String>,
        note: Option<String>,
        priority: Option<TaskPriority>,
        due_at: Option<i64>,
        clear_due: bool,
        reminder_at: Option<i64>,
        clear_reminder: bool,
    ) -> CoreResult<Task> {
        // 清单存在性先校验，避免改到一半才发现非法
        if let Some(lid) = list_id.as_ref() {
            if !self.task_lists.iter().any(|l| &l.id == lid) {
                return Err(CoreError::not_found("任务清单", lid));
            }
        }
        let task = self
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| CoreError::not_found("任务", id))?;
        if let Some(lid) = list_id {
            task.list_id = lid;
        }
        if let Some(t) = title {
            let t = t.trim().to_string();
            if t.is_empty() {
                return Err(CoreError::Invalid("任务标题不能为空".into()));
            }
            task.title = t;
        }
        if let Some(n) = note {
            task.note = n;
        }
        if let Some(p) = priority {
            task.priority = p;
        }
        if clear_due {
            task.due_at = None;
        } else if let Some(d) = due_at {
            task.due_at = Some(d);
        }
        if clear_reminder {
            task.reminder_at = None;
        } else if let Some(r) = reminder_at {
            task.reminder_at = Some(r);
        }
        task.updated_at = now_ms();
        Ok(task.clone())
    }

    pub fn delete_task(&mut self, id: &str) -> CoreResult<()> {
        let mut doomed = vec![id.to_string()];
        let mut i = 0;
        while i < doomed.len() {
            let current = doomed[i].clone();
            for child in self.tasks.iter().filter(|t| t.parent_id.as_deref() == Some(current.as_str())) {
                doomed.push(child.id.clone());
            }
            i += 1;
        }
        let before = self.tasks.len();
        self.tasks.retain(|t| !doomed.iter().any(|x| x == &t.id));
        if self.tasks.len() == before {
            return Err(CoreError::not_found("任务", id));
        }
        Ok(())
    }

    /// 全部清单下、指定父级的任务（`parent_id = None` 即各清单的根任务）。
    pub fn tasks_for(&self, parent_id: Option<&str>) -> Vec<Task> {
        self.filter_tasks(None, parent_id)
    }

    /// 指定清单下、指定父级的任务。UI 的清单视图走这里。
    pub fn tasks_in_list(&self, list_id: &str, parent_id: Option<&str>) -> Vec<Task> {
        self.filter_tasks(Some(list_id), parent_id)
    }

    /// 排序用的截止时间键：`(是否没有截止, 截止毫秒)`。
    ///
    /// 元组比较下 `(true, _)` 恒大于任何 `(false, _)`，所以「无截止」严格排在
    /// 所有有截止的任务之后 —— 不依赖另一个决胜键，也不受时钟粒度影响。
    fn due_key(t: &Task) -> (bool, i64) {
        (t.due_at.is_none(), t.due_at.unwrap_or(0))
    }

    fn filter_tasks(&self, list_id: Option<&str>, parent_id: Option<&str>) -> Vec<Task> {
        let mut list: Vec<Task> = self
            .tasks
            .iter()
            .filter(|t| t.parent_id.as_deref() == parent_id)
            .filter(|t| list_id.is_none() || Some(t.list_id.as_str()) == list_id)
            .cloned()
            .collect();
        list.sort_by(|a, b| {
            a.done
                .cmp(&b.done)
                .then(b.priority_rank().cmp(&a.priority_rank()))
                // 无截止 → 排在所有有截止的后面，用 (is_none, 值) 两段比较。
                //
                // 不能写 `unwrap_or(i64::MAX)`：那会让「无截止」和「截止时间恰好是
                // i64::MAX」在这个键上打平，于是决胜落到 updated_at；而同一毫秒内
                // 建出来的两个任务连 updated_at 都相同，最后退回稳定排序的落盘顺序
                // —— 同一个库在不同机器上可能排出不同顺序（CI 2026-11-28 因此红了
                // 一条边界用例，本机因为每条写盘差 1 ms 而侥幸绿）。
                .then(Self::due_key(a).cmp(&Self::due_key(b)))
                .then(b.updated_at.cmp(&a.updated_at))
        });
        list
    }

    // ---------- 搜索 ----------

    pub fn search(&self, query: &str, notebook_id: Option<&str>) -> Vec<SearchHit> {
        self.search_from(query, notebook_id, ReadScope::All, ReadScope::All, None)
    }

    /// 带读范围的搜索。范围是 [`ReadScope`]，不是 `Option<i64>` ——
    /// 「票不覆盖」（连一条都不给）与「覆盖但无边界」（全给）必须分开，
    /// 否则没有 `task:read` 的票也会在搜索里拿到任务命中。
    ///
    /// **过滤必须在生成 hit 的循环里做**：`SearchHit` 只有 `updated_at`、没有
    /// `created_at`，一旦出了这个函数就无从判断了。所以这不是「取回后再筛」，
    /// 而是唯一可能下推的位置。
    pub fn search_from(
        &self,
        query: &str,
        notebook_id: Option<&str>,
        doc_scope: ReadScope,
        task_scope: ReadScope,
        owner: Option<&str>,
    ) -> Vec<SearchHit> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for doc in &self.documents {
            if !doc_scope.permits(doc.created_at) {
                continue;
            }
            // 归属过滤必须在这里做，不能取回后再筛 —— 与 created_after 同理（D021 / D054）。
            if owner.is_some_and(|o| doc.owner_id != o) {
                continue;
            }
            if let Some(nid) = notebook_id {
                if doc.notebook_id != nid {
                    continue;
                }
            }
            let title_hit = doc.title.to_lowercase().contains(&q);
            let body = strip_tags(&doc.content);
            let body_lower = body.to_lowercase();
            if title_hit || body_lower.contains(&q) {
                hits.push(SearchHit {
                    kind: SearchKind::Document,
                    id: doc.id.clone(),
                    title: doc.title.clone(),
                    snippet: snippet_around(&body, &body_lower, &q, doc.preview(120)),
                    updated_at: doc.updated_at,
                });
            }
        }
        for task in &self.tasks {
            if !task_scope.permits(task.created_at) {
                continue;
            }
            if owner.is_some_and(|o| task.owner_id != o) {
                continue;
            }
            if notebook_id.is_some() {
                // 待办不归属笔记本，按笔记本搜索时不计入
                continue;
            }
            let title_hit = task.title.to_lowercase().contains(&q);
            let note_lower = task.note.to_lowercase();
            if title_hit || note_lower.contains(&q) {
                hits.push(SearchHit {
                    kind: SearchKind::Task,
                    id: task.id.clone(),
                    title: task.title.clone(),
                    snippet: snippet_around(&task.note, &note_lower, &q, task.note.clone()),
                    updated_at: task.updated_at,
                });
            }
        }
        hits.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        hits
    }

    pub fn stats(&self, storage_path: &str) -> CoreStats {
        self.stats_from(storage_path, &ReadBounds::default(), None)
    }

    /// 统计按可见集合算。`storage_path` 原样透出（它不含记录内容）。
    pub fn stats_from(&self, storage_path: &str, b: &ReadBounds, owner: Option<&str>) -> CoreStats {
        let keep = |created_at: i64, scope: ReadScope| scope.permits(created_at);
        // 归属过滤与 `search_from` 同口径：system 身份（None）不过滤。
        // 少了这条，「列表被限住但 stats 报总数」—— 隔离等于空话。
        let mine = |o: &str| owner.is_none_or(|want| o == want);
        let docs: Vec<&Document> = self
            .documents
            .iter()
            .filter(|d| keep(d.created_at, b.scope(res::note())) && mine(&d.owner_id))
            .collect();
        let tasks: Vec<&Task> = self
            .tasks
            .iter()
            .filter(|t| keep(t.created_at, b.scope(res::task())) && mine(&t.owner_id))
            .collect();
        CoreStats {
            notebooks: self.notebooks.iter().filter(|n| keep(n.created_at, b.scope(res::notebook())) && mine(&n.owner_id)).count() as u32,
            folders: self.folders.iter().filter(|f| keep(f.created_at, b.scope(res::folder())) && mine(&f.owner_id)).count() as u32,
            documents: docs.len() as u32,
            tasks: tasks.len() as u32,
            open_tasks: tasks.iter().filter(|t| !t.done).count() as u32,
            storage_path: storage_path.to_string(),
        }
    }
}

impl Task {
    fn priority_rank(&self) -> u8 {
        match self.priority {
            TaskPriority::Urgent => 4,
            TaskPriority::High => 3,
            TaskPriority::Normal => 2,
            TaskPriority::Low => 1,
            TaskPriority::None => 0,
        }
    }
}

/// 取正文第一行有效文本作为标题。
pub fn auto_title(content: &str) -> String {
    let plain = crate::model::plain_text(content);
    let first = plain.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    if first.is_empty() {
        return "无标题".to_string();
    }
    first.chars().take(40).collect()
}

fn strip_tags(input: &str) -> String {
    // 走 plain_text 而不是直接用 strip_html：正文现在是 Delta JSON，
    // 只剥 HTML 会把 `[{"insert":"…` 原样留给搜索片段。
    crate::model::plain_text(input)
}

/// 截一段命中上下文，命中词前后各留 24 字。
fn snippet_around(original: &str, lower: &str, q: &str, fallback: String) -> String {
    let Some(pos) = lower.find(q) else {
        return fallback;
    };
    // lower 与 original 在同一 case 折叠下长度可能不同，用 char 索引兜底裁剪
    let chars_before = lower[..pos].chars().count();
    let total: Vec<char> = original.chars().collect();
    let start = chars_before.saturating_sub(24);
    let end = (chars_before + q.chars().count() + 24).min(total.len());
    if start >= end || total.is_empty() {
        return fallback;
    }
    let mut s: String = total[start..end].iter().collect();
    if start > 0 {
        s.insert_str(0, "…");
    }
    if end < total.len() {
        s.push('…');
    }
    s
}

impl crate::persist::PersistStore for NoteStore {
    fn bootstrap() -> Self {
        Self::initial()
    }

    fn normalize(&mut self) {
        // 完全限定到 inherent 方法，避免调到 trait 的 `normalize` 自己。
        NoteStore::normalize(self)
    }

    fn trace_summary(&self) -> String {
        format!("tasks={}", self.tasks.len())
    }
}
