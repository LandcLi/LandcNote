//! # core-note
//!
//! LandcNote 的领域核心。**不依赖任何 UI / 框架**，Flutter（经 `note-ffi`）
//! 与 Tauri 桌面壳（直接 `use core_note`）共用同一份实现，保证两端的
//! 数据规则、层级限制、搜索语义完全一致。
//!
//! ```no_run
//! use core_note::{AuthContext, NoteCore};
//! let mut core = NoteCore::open(std::path::Path::new("note.json")).unwrap();
//! // 业务方法只能经带票视图调用：core.create_notebook(...) 会编译不过。
//! let nb = core.write_as(&AuthContext::local()).create_notebook("工作".into(), None).unwrap();
//! ```

pub mod error;
pub mod links;
pub mod merge;
pub mod model;
pub mod persist;
pub mod store;
pub mod subject;

use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use error::{CoreError, CoreResult};
pub use links::{BacklinkInfo, LinkInfo, ParsedLink};
pub use merge::{Conflict, ConflictKind, MergeReport, Side};
pub use model::*;
pub use store::{auto_title, now_ms, NoteStore};
pub use subject::{AuthContext, ReadView, WriteView};


/// 对外的门面：一把锁 + 一个落盘路径。
///
/// 每次写操作自动落盘（数据量小，写 JSON 够快）；读操作走内存。
///
/// 同时持有「上一次与磁盘对齐时的快照」（`base`）。落盘前会先看磁盘有没有被别人改过，
/// 改过就先做三方合并再写 —— 桌面端开着时用 CLI 加一条任务，两边的改动都不会丢。
/// 宿主 `host_call` 的最小通道（D145）。
///
/// core-note 不认识 host-core —— 只认识「给 (ns, op, params) 返回信封里的 data」这一个形状。
/// 由 note-plugin 把 ABI 的 `HostCallFn` 适配成它（解信封、管缓冲区）。
///
/// 约定：`fs.read` / `fs.write` / `fs.stat` 的 path 是**相对宿主插件数据目录**的路径
/// （宿主 `host_call` 的 fs 沙箱）；本 crate 不拼绝对路径、不自己建目录。
pub trait HostIo: Send + Sync {
    /// 调 `ns.op`，返回**成功时的 data**（信封已拆）；失败给人话。
    fn call(
        &self,
        ns: &str,
        op: &str,
        params: &serde_json::Value,
    ) -> Result<serde_json::Value, String>;
}

pub struct NoteCore {
    store: NoteStore,
    path: PathBuf,
    /// 上一次与磁盘对齐时的快照。三方合并的基准。
    base: serde_json::Value,
    /// 最近一次落盘时的合并报告，供宿主打日志/提示。
    last_report: MergeReport,
    /// 上次落盘后文件的（长度, 修改时间）：只用来低成本判断「磁盘被别人改过没有」。
    stamp: Option<persist::FileStamp>,
    /// D145：`Some` = 走宿主 `host_call`（fs）读写；`None` = 本地 fs（kit-store，默认/测试）。
    host: Option<Arc<dyn HostIo>>,
    /// host 模式的变化判据 `(size, mtimeMs)`（来自 host `fs.stat`）。
    host_stamp: Option<(u64, i64)>,
}

impl std::fmt::Debug for NoteCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NoteCore")
            .field("path", &self.path)
            .field("host", &self.host.is_some())
            .field("store", &self.store)
            .finish()
    }
}

impl NoteCore {
    /// 打开资料库：**打开或创建**。
    ///
    /// 文件不存在则初始化一个带「默认笔记本」「默认清单」的空库，
    /// 并且**立刻把这份空库写到磁盘**——返回 `Ok` 时文件一定已经存在。
    /// （早先只初始化内存、不落盘，于是装完 App 打开一次、什么都不做，
    /// 私有目录里 `find '*.json'` 一条都没有，任何以「文件在不在」判断库可用的
    /// 调用方都会把它当成从没初始化过。）
    ///
    /// # 副作用：只读调用也会创建文件
    ///
    /// 这是「打开或创建」语义（同 sqlite 的 `SQLITE_OPEN_CREATE`），不是纯读操作：
    ///
    /// - 想判断库在不在，先看 [`NoteCore::path`] 指向的文件、或 `Path::exists()`，
    ///   **不要**靠 `open` 的返回值——调用即创建，探测恒为「在」。
    /// - 「打不开就算了、不要留下空库」的流程不能拿 `open` 去试，得先判空。
    /// - 文件已存在时 `open` 不改写内容，只读不写盘。
    ///
    /// 打开后立即做一次数据修复（v1 → v2 迁移），保证上层拿到的
    /// `NoteStore` 一定带清单表、且每个任务都归属到合法清单。
    pub fn open(path: impl AsRef<Path>) -> CoreResult<Self> {
        let path = path.as_ref().to_path_buf();
        // `load_or_bootstrap` 已经做过一次 normalize（见 persist 的说明），这里不再重复。
        let store: NoteStore = persist::load_or_bootstrap(&path)?;
        let base = serde_json::to_value(&store)?;
        let stamp = persist::file_stamp(&path);
        Ok(Self {
            store,
            path,
            base,
            last_report: MergeReport::default(),
            stamp,
            host: None,
            host_stamp: None,
        })
    }

    /// 以**宿主 `host_call`** 为 IO 打开资料库（D145）：读写经 `fs.read`/`fs.write`/`fs.stat`，
    /// `rel` 是相对宿主插件数据目录的路径（如 `notes/landc_note.json`）。
    ///
    /// 语义对照 [`open`]：文件不存在 → 初始化默认库并立刻写回（host `fs.write` 是原子写）。
    /// 与本地模式的区别（host fs 没有这些原语，写在这里别当成「一样」）：
    /// - **没有跨进程写锁**（host fs 无 O_EXCL）—— 写前仍「读盘 → 三方合并」，但那不是锁；
    /// - **没有 `.bak` 轮换、没有损坏改名**（坏 JSON → 报 `Decode` 错、不覆盖，
    ///   不会悄悄 bootstrap 出一个空库把内容冲掉）。
    pub fn open_host(host: Arc<dyn HostIo>, rel: impl Into<String>) -> CoreResult<Self> {
        let path = PathBuf::from(rel.into());
        let rel_s = rel_of(&path);
        let parse = |text: &str| -> CoreResult<NoteStore> {
            if text.trim().is_empty() {
                return Err(CoreError::Decode("笔记库为空（疑似写入中断）".into()));
            }
            let v: serde_json::Value =
                serde_json::from_str(text).map_err(|e| CoreError::Decode(e.to_string()))?;
            Ok(serde_json::from_value(v)?)
        };
        let recopy = |store: &NoteStore| -> CoreResult<()> {
            let text = serde_json::to_string_pretty(&serde_json::to_value(store)?)?;
            host_write_text(host.as_ref(), &rel_s, &text, false)
        };
        // 同 kit 的 load 分支（D148）：主 → 坏/缺 → `.bak` 复活（写回主）→ 否 → bootstrap。
        let store: NoteStore = match host_read_text(host.as_ref(), &rel_s)? {
            Some(text) => match parse(&text) {
                Ok(st) => st,
                Err(e) => match host_read_bak(host.as_ref(), &rel_s)? {
                    Some(bak) => match parse(&bak) {
                        Ok(st) => {
                            recopy(&st)?;
                            st
                        }
                        Err(_) => return Err(e),
                    },
                    None => return Err(e),
                },
            },
            None => match host_read_bak(host.as_ref(), &rel_s)? {
                Some(bak) => match parse(&bak) {
                    Ok(st) => {
                        recopy(&st)?;
                        st
                    }
                    Err(_) => {
                        let st = <NoteStore as persist::PersistStore>::bootstrap();
                        recopy(&st)?;
                        st
                    }
                },
                None => {
                    let st = <NoteStore as persist::PersistStore>::bootstrap();
                    recopy(&st)?;
                    st
                }
            },
        };
        let mut store = store;
        store.normalize();
        let base = serde_json::to_value(&store)?;
        let st = host_stamp(host.as_ref(), &rel_s);
        Ok(Self {
            store,
            path,
            base,
            last_report: MergeReport::default(),
            stamp: None,
            host: Some(host),
            host_stamp: st,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn store(&self) -> &NoteStore {
        &self.store
    }

    /// 最近一次落盘发生了什么合并（无合并时 `is_clean()` 为真）。
    pub fn last_merge_report(&self) -> &MergeReport {
        &self.last_report
    }

    /// 落盘。写方法已自动调用，一般不需要手动用。
    ///
    /// 流程固定为：拿锁 → 读磁盘快照 → 与 `base` 比对 → 变了就三方合并
    /// （合并结果回写到内存，所以本进程的读视图也立刻包含对方的新增）→ 原子写 → 更新基准。
    pub fn save(&mut self) -> CoreResult<MergeReport> {
        if let Some(host) = self.host.clone() {
            return self.save_via_host(host.as_ref());
        }
        let _lock = persist::WriteLock::acquire(&self.path)?;

        let local = serde_json::to_value(&self.store)?;
        let mut report = MergeReport::default();
        // 追踪用（只在 LANDCKIT_TRACE 打开时才付代价）：进入本次落盘时内存里
        // 认为的「与磁盘对齐的基准」。它若比磁盘旧，就说明本进程的 base 漂移了。
        //
        // 变量名跟着**库**走（D074）：persist 已迁进 `LandcClientFrame`，改名
        // `LANDCKIT_TRACE`。旧名 `LANDCNOTE_TRACE` 设了也不会生效 —— 这一句是
        // 唯一在应用侧读它的地方，故意不留兼容分支（让库认应用前缀会把
        // 「共享库不认识任何应用」那条往回退一步）。
        let trace_on = std::env::var_os("LANDCKIT_TRACE").is_some();
        let base_before = if trace_on { Some(self.base.clone()) } else { None };
        // 追踪用：磁盘快照取到没有、以及它有多少条任务。`disk=None` 意味着
        // 「读不到磁盘」，此时下面的合并整段被跳过 —— 那本身就是一个丢记录的入口。
        let mut disk_seen: Option<serde_json::Value> = None;

        if let Some(disk) = persist::read_snapshot(&self.path) {
            // 只在追踪时留一份副本，正常路径不为诊断付内存与拷贝的代价。
            if trace_on {
                disk_seen = Some(disk.clone());
            }
            if disk != self.base {
                // 类型标注是泛型化的代价，也是它的好处：合并回来的是哪个库，
                // 调用方必须说清（以前 `merge_stores` 里写死的就是 NoteStore，
                // 于是第二个应用只能复制整份文件）。
                let (mut merged, rep): (NoteStore, MergeReport) =
                    merge::merge_stores(&self.base, &local, &disk)?;
                // 合并可能让跨记录关系失效（任务指向的清单被对方删了），交给 normalize 收拾。
                merged.normalize();
                self.store = merged;
                report = rep;
            }
        }

        persist::write_atomic(&self.path, &self.store)?;
        self.base = serde_json::to_value(&self.store)?;
        self.stamp = persist::file_stamp(&self.path);
        self.last_report = report.clone();

        if let (true, Some(base_before)) = (trace_on, base_before.as_ref()) {
            let ids = |v: &serde_json::Value| persist::trace_ids(v, "tasks");
            let out = ids(&self.base);
            let disk = disk_seen.as_ref().map(ids).unwrap_or_default();
            let base_ids = ids(base_before);
            // gone：基准里有、这次写出去却没有 —— 这一方把别人的记录弄没了。
            // lost：磁盘上有、写出去却没有 —— 更直接，但空库写空盘时它为空。
            let gone: Vec<&str> = base_ids
                .iter()
                .filter(|id| !out.iter().any(|o| o == *id))
                .map(String::as_str)
                .collect();
            let lost: Vec<&str> = disk
                .iter()
                .filter(|id| !out.iter().any(|o| o == *id))
                .map(String::as_str)
                .collect();
            persist::trace(&format!(
                "SAVE base={} disk={} out={} gone={} lost={} merge_events={}",
                base_ids.len(),
                if disk_seen.is_some() {
                    disk.len().to_string()
                } else {
                    "none".to_string()
                },
                out.len(),
                if gone.is_empty() { "-".to_string() } else { gone.join(",") },
                if lost.is_empty() { "-".to_string() } else { lost.join(",") },
                report.added + report.removed + report.conflicts.len(),
            ));
        }

        Ok(report)
    }

    /// D145：host 模式的落盘 —— 读盘（host fs）→ 三方合并 → 写（host fs.write 原子）。
    ///
    /// 没有锁（host fs 无 O_EXCL）：调用方（宿主）本身是串行的；跨进程并发时
    /// 「读-并-写」之间仍有窗口。这是 host 模式与本地模式（WriteLock）的真实差别。
    fn save_via_host(&mut self, host: &dyn HostIo) -> CoreResult<MergeReport> {
        let rel = rel_of(&self.path);
        // D148：host 模式也拿写锁（`fs.lock` → 与本地 WriteLock 同一套 O_EXCL 规则；
        // host fs 没有 guard 概念，所以是「拿锁 → … → unlock」显式成对）。
        host_lock(host, &rel)?;
        let r = self.save_via_host_locked(host, &rel);
        host_unlock(host, &rel);
        r
    }

    fn save_via_host_locked(&mut self, host: &dyn HostIo, rel: &str) -> CoreResult<MergeReport> {
        let local = serde_json::to_value(&self.store)?;
        let mut report = MergeReport::default();
        if let Some(text) = host_read_text(host, rel)? {
            if let Ok(disk) = serde_json::from_str::<serde_json::Value>(&text) {
                if disk != self.base {
                    let (mut merged, rep): (NoteStore, MergeReport) =
                        merge::merge_stores(&self.base, &local, &disk)?;
                    merged.normalize();
                    self.store = merged;
                    report = rep;
                }
            }
            // 坏盘（parse 失败）按「读不到快照」处理：跳过合并直接写。
        }
        let text = serde_json::to_string_pretty(&serde_json::to_value(&self.store)?)?;
        // D148：`backup: true` —— 写前轮换 `<名>.bak`（与 kit 的 write_atomic 规则同）。
        host_write_text(host, rel, &text, true)?;
        self.base = serde_json::to_value(&self.store)?;
        self.host_stamp = host_stamp(host, rel);
        self.last_report = report.clone();
        Ok(report)
    }

    /// D145：host 模式的刷新 —— stat 的 `(size, mtimeMs)` 变了才读盘比较。
    fn refresh_via_host(&mut self, host: &dyn HostIo) -> CoreResult<bool> {
        let rel = rel_of(&self.path);
        if host_stamp(host, &rel).is_none() || host_stamp(host, &rel) == self.host_stamp {
            return Ok(false);
        }
        // D148：与本地 refresh 一样拿锁（读前串行化；读到的还是原子写落地的完整版本）。
        host_lock(host, &rel)?;
        let r = self.refresh_via_host_locked(host, &rel);
        host_unlock(host, &rel);
        r
    }

    fn refresh_via_host_locked(&mut self, host: &dyn HostIo, rel: &str) -> CoreResult<bool> {
        let now = host_stamp(host, rel);
        if now.is_none() || now == self.host_stamp {
            return Ok(false);
        }
        let Some(text) = host_read_text(host, rel)? else {
            self.host_stamp = host_stamp(host, &rel);
            return Ok(false);
        };
        let disk: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| CoreError::Decode(e.to_string()))?;
        if disk == self.base {
            self.host_stamp = now;
            return Ok(false);
        }
        let mut store: NoteStore = serde_json::from_value(disk)?;
        store.normalize();
        self.store = store;
        self.base = serde_json::to_value(&self.store)?;
        self.host_stamp = host_stamp(host, &rel);
        Ok(true)
    }

    /// 磁盘被别的进程改过就重载，返回是否真的重载了。
    ///
    /// 因为每次写操作都立即落盘，内存里不会有「还没保存」的改动，重载是安全的。
    /// 常驻宿主（桌面端）在每次读数据前调用一次即可，用户不用重启就能看到
    /// 另一个进程（CLI / 另一台客户端）写进来的内容。
    ///
    /// 先用文件指纹短路：文件没变就直接返回，不读文件、不碰锁。
    pub fn refresh(&mut self) -> CoreResult<bool> {
        if let Some(host) = self.host.clone() {
            return self.refresh_via_host(host.as_ref());
        }
        let now = persist::file_stamp(&self.path);
        if now.is_none() || now == self.stamp {
            return Ok(false);
        }
        let _lock = persist::WriteLock::acquire(&self.path)?;
        let Some(disk) = persist::read_snapshot(&self.path) else {
            // 文件被删/被清空：保持内存现状，等下一次写入时再重建。
            self.stamp = persist::file_stamp(&self.path);
            return Ok(false);
        };
        if disk == self.base {
            self.stamp = persist::file_stamp(&self.path);
            return Ok(false);
        }
        let mut store: NoteStore = serde_json::from_value(disk)?;
        store.normalize();
        self.store = store;
        self.base = serde_json::to_value(&self.store)?;
        self.stamp = persist::file_stamp(&self.path);
        Ok(true)
    }

    fn mutate<T>(&mut self, f: impl FnOnce(&mut NoteStore) -> CoreResult<T>) -> CoreResult<T> {
        let out = f(&mut self.store)?;
        self.save()?;
        Ok(out)
    }

    // ---------- 笔记本 ----------
    pub(crate) fn create_notebook(&mut self, name: String, color: Option<String>) -> CoreResult<Notebook> {
        self.create_notebook_owned(name, color, crate::model::DEFAULT_LOCAL_OWNER)
    }

    pub(crate) fn create_notebook_owned(
        &mut self,
        name: String,
        color: Option<String>,
        owner: &str,
    ) -> CoreResult<Notebook> {
        self.mutate(|s| s.create_notebook_owned(name, color, owner))
    }

    pub(crate) fn rename_notebook(&mut self, id: &str, name: String) -> CoreResult<Notebook> {
        self.mutate(|s| s.rename_notebook(id, name))
    }

    pub(crate) fn delete_notebook(&mut self, id: &str) -> CoreResult<()> {
        self.mutate(|s| s.delete_notebook(id))
    }

    pub(crate) fn notebooks(&self) -> Vec<Notebook> {
        self.store.notebooks_sorted()
    }

    pub(crate) fn notebook(&self, id: &str) -> Option<Notebook> {
        self.store.notebook(id)
    }

    // ---------- 文件夹 ----------
    pub(crate) fn create_folder(
        &mut self,
        notebook_id: &str,
        name: String,
        parent_id: Option<String>,
    ) -> CoreResult<Folder> {
        self.create_folder_owned(notebook_id, name, parent_id, crate::model::DEFAULT_LOCAL_OWNER)
    }

    pub(crate) fn create_folder_owned(
        &mut self,
        notebook_id: &str,
        name: String,
        parent_id: Option<String>,
        owner: &str,
    ) -> CoreResult<Folder> {
        self.mutate(|s| s.create_folder_owned(notebook_id, name, parent_id, owner))
    }

    pub(crate) fn rename_folder(&mut self, id: &str, name: String) -> CoreResult<Folder> {
        self.mutate(|s| s.rename_folder(id, name))
    }

    pub(crate) fn delete_folder(&mut self, id: &str, recursive: bool) -> CoreResult<()> {
        self.mutate(|s| s.delete_folder(id, recursive))
    }

    pub(crate) fn child_folders(&self, notebook_id: &str, parent_id: Option<String>) -> Vec<Folder> {
        self.store.child_folders(notebook_id, parent_id.as_deref())
    }

    pub(crate) fn folder_depth(&self, folder_id: &str) -> u32 {
        self.store.folder_depth(folder_id) as u32
    }

    // ---------- 文档 ----------
    pub(crate) fn create_document(
        &mut self,
        notebook_id: &str,
        title: String,
        content: String,
        folder_id: Option<String>,
    ) -> CoreResult<Document> {
        self.create_document_owned(notebook_id, title, content, folder_id, crate::model::DEFAULT_LOCAL_OWNER)
    }

    pub(crate) fn create_document_owned(
        &mut self,
        notebook_id: &str,
        title: String,
        content: String,
        folder_id: Option<String>,
        owner: &str,
    ) -> CoreResult<Document> {
        self.mutate(|s| s.create_document_owned(notebook_id, title, content, folder_id, owner))
    }

    pub(crate) fn update_document_content(&mut self, id: &str, content: String) -> CoreResult<Document> {
        self.mutate(|s| s.update_document_content(id, content))
    }

    pub(crate) fn rename_document(&mut self, id: &str, title: String) -> CoreResult<Document> {
        self.mutate(|s| s.rename_document(id, title))
    }

    pub(crate) fn toggle_favorite(&mut self, id: &str) -> CoreResult<Document> {
        self.mutate(|s| s.toggle_favorite(id))
    }

    pub(crate) fn move_document(&mut self, id: &str, folder_id: Option<String>) -> CoreResult<Document> {
        self.mutate(|s| s.move_document(id, folder_id))
    }

    pub(crate) fn move_document_to_notebook(&mut self, id: &str, notebook_id: &str) -> CoreResult<Document> {
        self.mutate(|s| s.move_document_to_notebook(id, notebook_id))
    }

    pub(crate) fn delete_document(&mut self, id: &str) -> CoreResult<()> {
        self.mutate(|s| s.delete_document(id))
    }

    pub(crate) fn document(&self, id: &str) -> Option<Document> {
        self.store.document(id)
    }

    pub(crate) fn documents_in_folder(&self, notebook_id: &str, folder_id: Option<String>) -> Vec<Document> {
        self.store.documents_in_folder(notebook_id, folder_id.as_deref())
    }

    pub(crate) fn documents_in_notebook(&self, notebook_id: &str) -> Vec<Document> {
        self.store.documents_in_notebook(notebook_id)
    }

    pub(crate) fn favorites(&self) -> Vec<Document> {
        self.store.favorites()
    }

    pub(crate) fn recent_documents(&self, limit: u32) -> Vec<Document> {
        self.store.recent_documents(limit as usize)
    }

    // ---------- 任务清单 ----------
    pub(crate) fn create_task_list(&mut self, name: String, color: Option<String>) -> CoreResult<TaskList> {
        self.create_task_list_owned(name, color, crate::model::DEFAULT_LOCAL_OWNER)
    }

    pub(crate) fn create_task_list_owned(
        &mut self,
        name: String,
        color: Option<String>,
        owner: &str,
    ) -> CoreResult<TaskList> {
        self.mutate(|s| s.create_task_list_owned(name, color, owner))
    }

    pub(crate) fn rename_task_list(&mut self, id: &str, name: String) -> CoreResult<TaskList> {
        self.mutate(|s| s.rename_task_list(id, name))
    }

    pub(crate) fn delete_task_list(&mut self, id: &str) -> CoreResult<()> {
        self.mutate(|s| s.delete_task_list(id))
    }

    pub(crate) fn task_lists(&self) -> Vec<TaskList> {
        self.store.task_lists_sorted()
    }

    pub(crate) fn task_list(&self, id: &str) -> Option<TaskList> {
        self.store.task_list(id)
    }

    // ---------- 待办 ----------
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn create_task(
        &mut self,
        list_id: Option<String>,
        title: String,
        note: String,
        priority: TaskPriority,
        due_at: Option<i64>,
        reminder_at: Option<i64>,
        parent_id: Option<String>,
    ) -> CoreResult<Task> {
        self.create_task_owned(list_id, title, note, priority, due_at, reminder_at, parent_id, crate::model::DEFAULT_LOCAL_OWNER)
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
        self.mutate(|s| s.create_task_owned(list_id, title, note, priority, due_at, reminder_at, parent_id, owner))
    }

    pub(crate) fn set_task_done(&mut self, id: &str, done: bool) -> CoreResult<Task> {
        self.mutate(|s| s.set_task_done(id, done))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn update_task(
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
        self.mutate(|s| {
            s.update_task(
                id,
                list_id,
                title,
                note,
                priority,
                due_at,
                clear_due,
                reminder_at,
                clear_reminder,
            )
        })
    }

    pub(crate) fn delete_task(&mut self, id: &str) -> CoreResult<()> {
        self.mutate(|s| s.delete_task(id))
    }

    /// `list_id` 为 None 时返回所有清单下的任务（CLI 视角），
    /// 指定清单则只返回该清单的任务（移动端清单视图）。
    pub(crate) fn tasks(&self, list_id: Option<String>, parent_id: Option<String>) -> Vec<Task> {
        match list_id {
            Some(lid) => self.store.tasks_in_list(&lid, parent_id.as_deref()),
            None => self.store.tasks_for(parent_id.as_deref()),
        }
    }

    // ---------- 搜索 / 统计 ----------
    /// 搜索（D140：票清后无读边界参数；宿主走视图层的 `ReadView::search`）。
    pub(crate) fn search(&self, query: String, notebook_id: Option<String>) -> Vec<SearchHit> {
        self.store.search(&query, notebook_id.as_deref())
    }

    /// 统计（同搜索，走 `ReadView::stats`）。
    pub(crate) fn stats(&self) -> CoreStats {
        self.store.stats(&self.path.display().to_string())
    }

    // ---------- 双链（D157） ----------
    /// 出链解析；文档不存在 → None。
    pub(crate) fn links_of(&self, id: &str) -> Option<Vec<LinkInfo>> {
        let doc = self.store.document(id)?;
        Some(links::links_of_doc(&doc, &self.store.documents))
    }

    /// 反向链接；文档不存在 → None。
    pub(crate) fn backlinks_of(&self, id: &str) -> Option<Vec<BacklinkInfo>> {
        let doc = self.store.document(id)?;
        Some(links::backlinks_of_doc(&doc, &self.store.documents))
    }
}

#[cfg(test)]
mod tests;

// ---------- D145：host_call 模式的 IO 辅助（相对路径、信封已拆的 data） ----------

fn rel_of(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn host_call_err(what: &str, e: String) -> CoreError {
    CoreError::Io(format!("host_call {what}: {e}"))
}

/// 读文本：不存在 → None；失败 → Err。
fn host_read_text(host: &dyn HostIo, rel: &str) -> CoreResult<Option<String>> {
    let stat = host
        .call("fs", "stat", &serde_json::json!({ "path": rel }))
        .map_err(|e| host_call_err("fs.stat", e))?;
    if !stat.get("exists").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Ok(None);
    }
    let got = host
        .call("fs", "read", &serde_json::json!({ "path": rel }))
        .map_err(|e| host_call_err("fs.read", e))?;
    Ok(Some(
        got.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string(),
    ))
}

fn host_write_text(host: &dyn HostIo, rel: &str, text: &str, backup: bool) -> CoreResult<()> {
    let mut p = serde_json::json!({ "path": rel, "text": text });
    if backup {
        p["backup"] = serde_json::Value::Bool(true);
    }
    host.call("fs", "write", &p)
        .map_err(|e| host_call_err("fs.write", e))?;
    Ok(())
}

/// 读 `.bak`（单代备份，D148）：`<rel>.bak` 不存在 → None。
fn host_read_bak(host: &dyn HostIo, rel: &str) -> CoreResult<Option<String>> {
    host_read_text(host, &format!("{rel}.bak"))
}

/// 拿写锁（`fs.lock`：kit-store 的 lock_file —— O_EXCL `<名>.lock` + stale 回收 + 2s 重试）。
fn host_lock(host: &dyn HostIo, rel: &str) -> CoreResult<()> {
    host.call("fs", "lock", &serde_json::json!({ "path": rel }))
        .map_err(|e| host_call_err("fs.lock", e))?;
    Ok(())
}

/// 放写锁（`fs.unlock`；失败不掩盖前面的结果 —— 锁 10s 后会被 stale 回收）。
fn host_unlock(host: &dyn HostIo, rel: &str) {
    let _ = host.call("fs", "unlock", &serde_json::json!({ "path": rel }));
}

/// 变化判据：`(size, mtimeMs)`（host `fs.stat`；D145 给它加了 mtime）。
fn host_stamp(host: &dyn HostIo, rel: &str) -> Option<(u64, i64)> {
    let stat = host.call("fs", "stat", &serde_json::json!({ "path": rel })).ok()?;
    if !stat.get("exists").and_then(|v| v.as_bool()).unwrap_or(false) {
        return None;
    }
    Some((
        stat.get("size").and_then(|v| v.as_u64()).unwrap_or(0),
        stat.get("mtimeMs").and_then(|v| v.as_i64()).unwrap_or(0),
    ))
}
