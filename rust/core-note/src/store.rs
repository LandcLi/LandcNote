//! 内存态存储：所有增删改查的唯一真相源。
//!
//! 这一层不碰文件、不碰 UI，纯数据操作，方便在单元测试里直接跑，
//! 也方便以后换成 SQLite 实现而不影响上层接口。

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, CoreResult};
use crate::model::*;

pub fn now_ms() -> i64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteStore {
    pub schema_version: u32,
    pub notebooks: Vec<Notebook>,
    pub folders: Vec<Folder>,
    pub documents: Vec<Document>,
    pub tasks: Vec<Task>,
    #[serde(default)]
    next_seq: u64,
}

impl Default for NoteStore {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            notebooks: Vec::new(),
            folders: Vec::new(),
            documents: Vec::new(),
            tasks: Vec::new(),
            next_seq: 0,
        }
    }
}

impl NoteStore {
    /// 全新资料库：带一个「默认笔记本」，与旧版 Dart 行为一致。
    pub fn bootstrap() -> Self {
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
        });
        store
    }

    fn next_id(&mut self, prefix: &str) -> String {
        self.next_seq += 1;
        format!("{prefix}{}_{}", now_ms(), self.next_seq)
    }

    // ---------- 笔记本 ----------

    pub fn create_notebook(&mut self, name: String, color: Option<String>) -> CoreResult<Notebook> {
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

    pub fn create_folder(
        &mut self,
        notebook_id: &str,
        name: String,
        parent_id: Option<String>,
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
            .count() as i32;
        let folder = Folder {
            id,
            notebook_id: notebook_id.to_string(),
            name,
            parent_id,
            sort_order,
            is_expanded: true,
            created_at: now,
            updated_at: now,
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

    pub fn create_document(
        &mut self,
        notebook_id: &str,
        title: String,
        content: String,
        folder_id: Option<String>,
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
        if let Some(fid) = folder_id.as_deref() {
            if !self.folders.iter().any(|f| f.id == fid) {
                return Err(CoreError::not_found("文件夹", fid));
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

    // ---------- 待办 ----------

    #[allow(clippy::too_many_arguments)]
    pub fn create_task(
        &mut self,
        title: String,
        note: String,
        priority: TaskPriority,
        due_at: Option<i64>,
        parent_id: Option<String>,
    ) -> CoreResult<Task> {
        let title = title.trim().to_string();
        if title.is_empty() {
            return Err(CoreError::Invalid("任务标题不能为空".into()));
        }
        if let Some(pid) = parent_id.as_deref() {
            if !self.tasks.iter().any(|t| t.id == pid) {
                return Err(CoreError::not_found("父任务", pid));
            }
        }
        let now = now_ms();
        let id = self.next_id("tk_");
        let task = Task {
            id,
            title,
            note,
            done: false,
            priority,
            due_at,
            parent_id,
            sort_order: 0,
            created_at: now,
            updated_at: now,
        };
        self.tasks.push(task.clone());
        Ok(task)
    }

    pub fn set_task_done(&mut self, id: &str, done: bool) -> CoreResult<Task> {
        let task = self
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| CoreError::not_found("任务", id))?;
        task.done = done;
        task.updated_at = now_ms();
        Ok(task.clone())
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
        let task = self
            .tasks
            .iter_mut()
            .find(|t| t.id == id)
            .ok_or_else(|| CoreError::not_found("任务", id))?;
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

    pub fn tasks_for(&self, parent_id: Option<&str>) -> Vec<Task> {
        let mut list: Vec<Task> = self
            .tasks
            .iter()
            .filter(|t| t.parent_id.as_deref() == parent_id)
            .cloned()
            .collect();
        list.sort_by(|a, b| {
            a.done
                .cmp(&b.done)
                .then(b.priority_rank().cmp(&a.priority_rank()))
                .then(a.due_at.unwrap_or(i64::MAX).cmp(&b.due_at.unwrap_or(i64::MAX)))
                .then(b.updated_at.cmp(&a.updated_at))
        });
        list
    }

    // ---------- 搜索 ----------

    pub fn search(&self, query: &str, notebook_id: Option<&str>) -> Vec<SearchHit> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for doc in &self.documents {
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
        CoreStats {
            notebooks: self.notebooks.len() as u32,
            folders: self.folders.len() as u32,
            documents: self.documents.len() as u32,
            tasks: self.tasks.len() as u32,
            open_tasks: self.tasks.iter().filter(|t| !t.done).count() as u32,
            storage_path: storage_path.to_string(),
        }
    }
}

impl Task {
    fn priority_rank(&self) -> u8 {
        match self.priority {
            TaskPriority::Urgent => 3,
            TaskPriority::High => 2,
            TaskPriority::Normal => 1,
            TaskPriority::Low => 0,
        }
    }
}

/// 取正文第一行有效文本作为标题。
pub fn auto_title(content: &str) -> String {
    let plain = strip_html(content);
    let first = plain.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    if first.is_empty() {
        return "无标题".to_string();
    }
    first.chars().take(40).collect()
}

fn strip_tags(input: &str) -> String {
    crate::model::strip_html(input)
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
