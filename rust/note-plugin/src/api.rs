//! 模块导出面：给宿主以外的 Rust 程序 `use` 的 API。
//!
//! 「同一个插件工程出三种产物」里的第三种的另一半：`cdylib` 给宿主 dlopen、
//! `rlib` 编进独立程序，**再加一个不经过 C ABI 的 Rust API**。它存在的意义是：
//! 一个 Rust 程序想用笔记业务时，不必先伪造 `plugin_init_v3`、不必自己管 64 KB
//! 缓冲区、不必解析信封 —— C ABI 是**链接边界**的形状，不是业务的形状。
//!
//! # 与 `plugin_invoke` 的关系
//!
//! `plugin_invoke` 现在是本模块的薄壳：取进程全局 `CTX` 里的数据目录 → 解析参数 →
//! `NoteApi::call` → 包成信封。**业务只有一份**，在 `NoteApi` 里。
//! 反过来说：`NoteApi` **不读**全局 `CTX` —— 它自己带着目录。
//! 这条边界很要紧，否则「模块导出」只是把 C ABI 换个名字，第三方程序照样要先
//! 调一次 `plugin_init_v3` 才能用。
//!
//! # 它没做到的
//!
//! 不是「打开一次、复用连接」：每次调用仍是开一次库（与 CLI/MCP 同构，D003 的
//! 三向合并语义靠这个）。也没有事件/订阅、没有流式读。要那些得先有跨进程的需求。

use core_note::{AuthContext, HostIo, NoteCore};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// 业务错误。`code` 是稳定标识（进信封给 C ABI 侧），`message` 只给人看。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    pub code: &'static str,
    pub message: String,
}

impl ApiError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({})", self.message, self.code)
    }
}

impl std::error::Error for ApiError {}

/// 一个绑定了数据目录的笔记 API。构造不做 I/O —— 目录不存在时由第一次调用报
/// `IO`，这样「路径写错」在调用点暴露，而不是在 `new` 里（宿主那边 `new` 发生在
/// `plugin_init_v3`，那里报错信息更难看见）。
pub struct NoteApi {
    dir: PathBuf,
    /// D145：`Some` = 存储走宿主 `host_call` 的 fs（插件在宿主里时）；`None` = 本地 fs
    /// （tests / 模块导出 / 无宿主的 Rust 调用方）。
    host: Option<Arc<dyn HostIo>>,
    /// 宿主注入的配置（`plugin_init_v3` 的 config_json）。
    ///
    /// 以前这个参数被忽略（`_config_json`），于是「设置」只能存在宿主里、插件读不到 ——
    /// 设置页改了值，插件的实际行为不会变。D125 起把它接住：`note.config` 返回它，
    /// 界面据此决定自动保存延迟等。模块导出（standalone）那条路没有宿主，构造时为空对象。
    config: serde_json::Value,
}

impl NoteApi {
    pub fn new(dir: impl AsRef<Path>) -> Self {
        Self {
            dir: dir.as_ref().to_path_buf(),
            host: None,
            config: serde_json::Value::Object(Default::default()),
        }
    }

    /// D145：接上宿主的 host_call（`plugin_init_v3` 的 bridge）—— 存储改走 `fs.read/write/stat`。
    pub fn with_host(mut self, host: Arc<dyn HostIo>) -> Self {
        self.host = Some(host);
        self
    }

    /// 带宿主配置的构造。宿主侧走这条（`plugin_init_v3` 已经把 config.json 读好了）。
    pub fn with_config(dir: impl AsRef<Path>, config: serde_json::Value) -> Self {
        Self {
            dir: dir.as_ref().to_path_buf(),
            host: None,
            config,
        }
    }

    /// 本模块认的全部方法名。`manifest.json` 的 `exports` 必须与它逐项对齐
    /// （测试 `methods_match_manifest_exports` 钉的是**双向**包含）。
    pub const METHODS: &'static [&'static str] = &[
        "note.count",
        "note.config",
        "note.list",
        "note.get",
        "note.add",
        "note.edit",
        "note.rm",
        "note.tasks",
        "note.search",
        "note.links",
        "note.backlinks",
        "note.task.add",
        "note.task.toggle",
        "note.notebooks",
        "note.folders",
        "note.notebook.options",
        "note.notebook.add",
        "note.folder.add",
        "note.notebook.rename",
        "note.notebook.rm",
        "note.folder.rename",
        "note.folder.rm",
        "note.favorites",
        "note.recent",
        "note.stats",
        "note.favorite.toggle",
        "note.move",
        "note.tasklists",
        "note.tasklist.add",
        "note.tasklist.rename",
        "note.tasklist.rm",
    ];

    /// 唯一入口：按方法名分派。`plugin_invoke` 与第三方 Rust 程序走同一条。
    pub fn call(&self, method: &str, params: &Value) -> Result<Value, ApiError> {
        let mut core = open(&self.dir, self.host.as_ref())?;
        // 插件在宿主进程内被调用时身份就是宿主（D095 第 3 条）；
        // 第三方 Rust 程序调本模块同理 —— 它是本地库，不是远端服务。
        let ctx = AuthContext::local();

        match method {
            // 宿主注入的配置，原样回。界面用它决定自动保存延迟、默认标签等 ——
            // 设置页改的是同一份 config.json，所以这里读到的一定是最新值。
            // 只读：写配置是宿主的事（设置页），插件不该绕过闸门改自己的配置。
            "note.config" => Ok(self.config.clone()),
            // 概览：只回数量。用来验「读的是真库」，比回整棵树更容易读断言失败。
            "note.count" => {
                let view = core.read_as(&ctx);
                // 文档没有「全库直取」的入口，按笔记本枚举 —— 与 CLI 的 `print_all`
                // 同一条路，这样两边看到的集合天然一致（不必各自定义「全部」）。
                let notebooks = view.notebooks();
                let docs: usize = notebooks
                    .iter()
                    .map(|n| view.documents_in_folder(&n.id, None).len())
                    .sum();
                Ok(serde_json::json!({
                    "notebooks": notebooks.len(),
                    "documents": docs,
                    "tasks": view.tasks(None, None).len(),
                }))
            }
            // 列表：只要稳定字段；格式化是壳的事，这里给原始值。
            // 列文档。参数可选：
            //   {notebookId}            → 该笔记本全部（不分文件夹层级）
            //   {notebookId, folderId}  → 该文件夹里的
            //   无参                    → 所有笔记本的、所有层级
            //
            // 这里**不是**「过滤」而是「改枚举口径」：原来无参只列
            // `documents_in_folder(nb, None)`（根级），文件夹里的笔记在界面上
            // 永远看不到 —— core 有、没有出口。一有文件夹用户就「丢笔记」。
            "note.list" => {
                let view = core.read_as(&ctx);
                let notebook_id = params.get("notebookId").and_then(|v| v.as_str());
                let folder_id = params.get("folderId").and_then(|v| v.as_str());
                let docs: Vec<_> = match (notebook_id, folder_id) {
                    (Some(nb), Some(f)) => view.documents_in_folder(nb, Some(f.to_string())),
                    (Some(nb), None) => view.documents_in_notebook(nb),
                    _ => view
                        .notebooks()
                        .iter()
                        .flat_map(|n| view.documents_in_notebook(&n.id))
                        .collect(),
                };
                let items: Vec<Value> = docs
                    .into_iter()
                    .map(|d| {
                        serde_json::json!({
                            "id": d.id,
                            "title": d.title,
                            "notebookId": d.notebook_id,
                            "createdAt": d.created_at,
                        })
                    })
                    .collect();
                Ok(serde_json::json!({ "items": items }))
            }
            // 写一条：真走 `core-note`，归属与 CLI/MCP 同一个规则（系统身份 = u-1）。
            "note.add" => {
                let title = params.get("title").and_then(|v| v.as_str()).unwrap_or("");
                if title.trim().is_empty() {
                    return Err(ApiError::new("BAD_PARAMS", "note.add 需要 title"));
                }
                let body = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
                // D139：设置页「默认笔记本」（动态选项）优先；没设 / 指向已删的本 → 第一个（旧行为）。
                let want = self
                    .config
                    .get("defaultNotebook")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                let view = core.read_as(&ctx);
                let notebook = want
                    .and_then(|id| view.notebooks().into_iter().find(|n| n.id == id).map(|n| n.id))
                    .or_else(|| view.notebooks().first().map(|n| n.id.clone()))
                    .unwrap_or_else(|| "default".into());
                match core
                    .write_as(&ctx)
                    .create_document(&notebook, title.to_string(), body.to_string(), None)
                {
                    Ok(d) => Ok(serde_json::json!({ "id": d.id, "title": d.title })),
                    Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                }
            }
            // 任务列表：只回稳定字段。这条与 `note-ctl tasks --json` 同一个数据源。
            "note.tasks" => {
                // listId 可选（D138）：不给 = 所有清单（向后兼容）；给 = 该清单。
                let list_id = params
                    .get("listId")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                let view = core.read_as(&ctx);
                let items: Vec<Value> = view
                    .tasks(list_id, None)
                    .into_iter()
                    .map(|t| {
                        serde_json::json!({
                            "id": t.id,
                            "title": t.title,
                            "done": t.done,
                        })
                    })
                    .collect();
                Ok(serde_json::json!({ "items": items }))
            }
            // 搜索：与 CLI 的 `search` 同一条路（`ReadView::search`），不另写匹配规则。
            "note.search" => {
                let query = params.get("query").and_then(|v| v.as_str()).unwrap_or("");
                if query.is_empty() {
                    return Err(ApiError::new("BAD_PARAMS", "note.search 需要 query"));
                }
                let view = core.read_as(&ctx);
                let hits: Vec<Value> = view
                    .search(query.to_string(), None)
                    .into_iter()
                    .map(|h| serde_json::json!({ "id": h.id, "title": h.title }))
                    .collect();
                Ok(serde_json::json!({ "hits": hits }))
            }
            // 双链（D157）：出链解析（目标/别名/状态/唯一目标 id）。
            // 规则（解析语法、同名不猜、id: 精确匹配）全在 core-note::links，不在插件层重写。
            "note.links" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s,
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.links 需要 id")),
                };
                let view = core.read_as(&ctx);
                match view.links(id) {
                    Some(items) => Ok(serde_json::json!({ "items": items })),
                    None => Err(ApiError::new("NOT_FOUND", format!("没有这条笔记：{id}"))),
                }
            }
            // 反向链接（D157）：其它笔记中链接到这条的（排除自引用），按最近更新排。
            "note.backlinks" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s,
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.backlinks 需要 id")),
                };
                let view = core.read_as(&ctx);
                match view.backlinks(id) {
                    Some(items) => Ok(serde_json::json!({ "items": items })),
                    None => Err(ApiError::new("NOT_FOUND", format!("没有这条笔记：{id}"))),
                }
            }
            // 写任务：同样的 `WriteView::create_task`，归属规则与 CLI 一致。
            // 新增待办（D138）：listId 可选 —— 不给用第一个清单（旧行为）。
            "note.task.add" => {
                let title = params.get("title").and_then(|v| v.as_str()).unwrap_or("");
                if title.trim().is_empty() {
                    return Err(ApiError::new("BAD_PARAMS", "note.task.add 需要 title"));
                }
                let list = params
                    .get("listId")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .or_else(|| core.read_as(&ctx).task_lists().first().map(|l| l.id.clone()));
                match core.write_as(&ctx).create_task(
                    list,
                    title.to_string(),
                    String::new(),
                    core_note::TaskPriority::Normal,
                    None,
                    None,
                    None,
                ) {
                    Ok(t) => Ok(serde_json::json!({ "id": t.id, "title": t.title })),
                    Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                }
            }
            // ---- 以下是「桌面端 = 插件端」所必需的读写能力（D124）----
            //
            // 原来只有 count/list/add/tasks/search/task.add 六个，于是插件面板只能
            // 「看列表 + 新增」；而桌面端曾经另起了一个 Tauri 壳去直连 core。
            // 那份壳已删，界面回到 webui 之后，这六个不够用了 —— 读正文、改、删、
            // 拿笔记本/文件夹树、勾任务，全都没有入口。
            // 每条都只是 `core-note` 已有方法的薄包装，**不在这里加业务规则**。

            // 读单条（含正文）。`note.list` 故意不带 content（列表只给稳定字段），
            // 要正文就按 id 取 —— 免得列表把整库正文都搬一遍。
            "note.get" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s,
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.get 需要 id")),
                };
                let view = core.read_as(&ctx);
                match view.document(id) {
                    Some(d) => Ok(serde_json::json!({
                        "id": d.id,
                        "title": d.title,
                        "content": d.content,
                        "notebookId": d.notebook_id,
                        "folderId": d.folder_id,
                        "favorite": d.is_favorite,
                        "createdAt": d.created_at,
                        "updatedAt": d.updated_at,
                    })),
                    None => Err(ApiError::new("NOT_FOUND", format!("没有这条笔记：{id}"))),
                }
            }
            // 改一条：title / content 各自可选，但至少给一个。
            // 两个都给时先改名再改正文 —— 顺序不影响结果，core 各自落盘一次。
            "note.edit" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s,
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.edit 需要 id")),
                };
                let title = params.get("title").and_then(|v| v.as_str());
                let content = params.get("content").and_then(|v| v.as_str());
                if title.is_none() && content.is_none() {
                    return Err(ApiError::new("BAD_PARAMS", "note.edit 需要 title 或 content"));
                }
                let mut w = core.write_as(&ctx);
                let mut last = None;
                if let Some(t) = title {
                    last = Some(
                        w.rename_document(id, t.to_string())
                            .map_err(|e| ApiError::new("WRITE_FAILED", e.to_string()))?,
                    );
                }
                if let Some(c) = content {
                    last = Some(
                        w.update_document_content(id, c.to_string())
                            .map_err(|e| ApiError::new("WRITE_FAILED", e.to_string()))?,
                    );
                }
                let d = last.expect("上面已保证 title/content 至少一个");
                Ok(serde_json::json!({ "id": d.id, "title": d.title, "updatedAt": d.updated_at }))
            }
            // 删除一条。注意：core 是**硬删**（`retain` 掉，没有回收站）——
            // 所以界面上必须二次确认，而不是在这里假装成可撤销。
            "note.rm" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s,
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.rm 需要 id")),
                };
                let mut w = core.write_as(&ctx);
                w.delete_document(id)
                    .map_err(|e| ApiError::new("WRITE_FAILED", e.to_string()))?;
                Ok(serde_json::json!({ "ok": true, "id": id }))
            }
            // 笔记本列表：界面左栏的根。
            "note.notebooks" => {
                let view = core.read_as(&ctx);
                let items: Vec<Value> = view
                    .notebooks()
                    .iter()
                    .map(|n| {
                        serde_json::json!({
                            "id": n.id,
                            "name": n.name,
                            "color": n.color,
                            "sortOrder": n.sort_order,
                        })
                    })
                    .collect();
                Ok(serde_json::json!({ "items": items }))
            }
            // 某笔记本下、某父文件夹下的子文件夹。`parentId` 缺省 = 顶层。
            // 层级上限由 core 管（3 层），这里不重复判断。
            "note.folders" => {
                let notebook_id = match params.get("notebookId").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s.to_string(),
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.folders 需要 notebookId")),
                };
                let parent = params
                    .get("parentId")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let view = core.read_as(&ctx);
                let items: Vec<Value> = view
                    .child_folders(&notebook_id, parent)
                    .iter()
                    .map(|f| {
                        serde_json::json!({
                            "id": f.id,
                            "name": f.name,
                            "parentId": f.parent_id,
                            "sortOrder": f.sort_order,
                        })
                    })
                    .collect();
                Ok(serde_json::json!({ "items": items }))
            }
            // D139：动态选项数据 —— 给设置页的 `optionsFrom` 用（value=笔记本 id、
            // label=名字）。形状与静态 options 一致（SettingOption 的 value/label），
            // 宿主拿到直接填回 item.options，前端不用改。
            "note.notebook.options" => {
                let view = core.read_as(&ctx);
                let items: Vec<Value> = view
                    .notebooks()
                    .iter()
                    .map(|n| serde_json::json!({ "value": n.id, "label": n.name }))
                    .collect();
                Ok(serde_json::json!({ "items": items }))
            }
            // 建笔记本（D133）。core 早就有 create_notebook，但没暴露 ——
            // 用户在界面上建不了新笔记本，只能改 json/用 CLI。这不是「缺一个
            // 功能」，是「domain 有、出口没有」。
            "note.notebook.add" => {
                let name = params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if name.is_empty() {
                    return Err(ApiError::new("BAD_PARAMS", "note.notebook.add 需要 name"));
                }
                let color = params
                    .get("color")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                match core.write_as(&ctx).create_notebook(name, color) {
                    Ok(nb) => Ok(serde_json::json!({ "id": nb.id, "name": nb.name })),
                    Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                }
            }
            // 建文件夹（D133）。`parentId` 缺省 = 顶层；层级上限由 core 管。
            // 与 note.folders 同参数形状，便于界面「在哪个文件夹下建」直接传同一个 id。
            "note.folder.add" => {
                let notebook_id = match params.get("notebookId").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s.to_string(),
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.folder.add 需要 notebookId")),
                };
                let name = params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if name.is_empty() {
                    return Err(ApiError::new("BAD_PARAMS", "note.folder.add 需要 name"));
                }
                let parent = params
                    .get("parentId")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                match core.write_as(&ctx).create_folder(&notebook_id, name, parent) {
                    Ok(f) => Ok(serde_json::json!({ "id": f.id, "name": f.name, "parentId": f.parent_id })),
                    Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                }
            }
            // 重命名 / 删除笔记本与文件夹（D134）。core 有，插件没暴露 ——
            // 建错了删不掉的尴尬缺口。
            //
            // 两个口径差异写在这里、也写进界面的确认文案：
            //   note.notebook.rm  是**级联删**（notebooks/folders/documents 全清）
            //   note.folder.rm    默认 **recursive=false**（文件夹没、子文件夹与文档
            //                     提升到顶层 —— 不丢内容）。要连内容一起删传 recursive=true。
            "note.notebook.rename" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s.to_string(),
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.notebook.rename 需要 id")),
                };
                let name = params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if name.is_empty() {
                    return Err(ApiError::new("BAD_PARAMS", "note.notebook.rename 需要 name"));
                }
                match core.write_as(&ctx).rename_notebook(&id, name) {
                    Ok(n) => Ok(serde_json::json!({ "id": n.id, "name": n.name })),
                    Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                }
            }
            "note.notebook.rm" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s.to_string(),
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.notebook.rm 需要 id")),
                };
                match core.write_as(&ctx).delete_notebook(&id) {
                    Ok(()) => Ok(serde_json::json!({ "deleted": true })),
                    Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                }
            }
            "note.folder.rename" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s.to_string(),
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.folder.rename 需要 id")),
                };
                let name = params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if name.is_empty() {
                    return Err(ApiError::new("BAD_PARAMS", "note.folder.rename 需要 name"));
                }
                match core.write_as(&ctx).rename_folder(&id, name) {
                    Ok(f) => Ok(serde_json::json!({ "id": f.id, "name": f.name })),
                    Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                }
            }
            "note.folder.rm" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s.to_string(),
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.folder.rm 需要 id")),
                };
                let recursive = params
                    .get("recursive")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                match core.write_as(&ctx).delete_folder(&id, recursive) {
                    Ok(()) => Ok(serde_json::json!({ "deleted": true, "recursive": recursive })),
                    Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                }
            }
            // 收藏 / 最近 / 统计（D135）。core 有 favorites / recent_documents / stats /
            // toggle_favorite，插件没暴露 —— 笔记多了之后的「找回来」入口。
            "note.favorites" => {
                let view = core.read_as(&ctx);
                let items: Vec<Value> = view
                    .favorites()
                    .iter()
                    .map(|d| {
                        serde_json::json!({
                            "id": d.id, "title": d.title,
                            "notebookId": d.notebook_id, "createdAt": d.created_at,
                        })
                    })
                    .collect();
                Ok(serde_json::json!({ "items": items }))
            }
            "note.recent" => {
                let limit = params
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .map(|n| n.min(200) as u32)
                    .unwrap_or(20);
                let view = core.read_as(&ctx);
                let items: Vec<Value> = view
                    .recent_documents(limit)
                    .iter()
                    .map(|d| {
                        serde_json::json!({
                            "id": d.id, "title": d.title,
                            "notebookId": d.notebook_id, "createdAt": d.created_at,
                        })
                    })
                    .collect();
                Ok(serde_json::json!({ "items": items }))
            }
            "note.stats" => {
                let view = core.read_as(&ctx);
                let s = view.stats();
                Ok(serde_json::json!({
                    "notebooks": s.notebooks, "folders": s.folders,
                    "documents": s.documents, "tasks": s.tasks,
                    "openTasks": s.open_tasks,
                }))
            }
            "note.favorite.toggle" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s.to_string(),
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.favorite.toggle 需要 id")),
                };
                match core.write_as(&ctx).toggle_favorite(&id) {
                    Ok(d) => Ok(serde_json::json!({ "id": d.id, "favorite": d.is_favorite })),
                    Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                }
            }
            // 移动文档（D136/D138）：进某个文件夹、回根、或跨笔记本（移到该本根）。
            // 同本归属校验与跨本清 folder_id 都在 core —— 插件只转参数、不重写规则。
            "note.move" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s.to_string(),
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.move 需要 id")),
                };
                let notebook_id = params
                    .get("notebookId")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                let folder_id = params
                    .get("folderId")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                if let Some(nb) = notebook_id.as_deref() {
                    if folder_id.is_some() {
                        return Err(ApiError::new(
                            "BAD_PARAMS",
                            "note.move 的 notebookId 与 folderId 不能同时给（先跨本、再进夹）",
                        ));
                    }
                    match core.write_as(&ctx).move_document_to_notebook(&id, nb) {
                        Ok(d) => Ok(serde_json::json!({
                            "id": d.id, "folderId": d.folder_id, "notebookId": d.notebook_id,
                        })),
                        Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                    }
                } else {
                    match core.write_as(&ctx).move_document(&id, folder_id) {
                        Ok(d) => Ok(serde_json::json!({
                            "id": d.id, "folderId": d.folder_id, "notebookId": d.notebook_id,
                        })),
                        Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                    }
                }
            }
            // 勾选/取消任务。`done` 缺省 true（点一下就是完成）。
            "note.task.toggle" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s,
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.task.toggle 需要 id")),
                };
                let done = params.get("done").and_then(|v| v.as_bool()).unwrap_or(true);
                let mut w = core.write_as(&ctx);
                let t = w
                    .set_task_done(id, done)
                    .map_err(|e| ApiError::new("WRITE_FAILED", e.to_string()))?;
                Ok(serde_json::json!({ "id": t.id, "done": t.done }))
            }
            // 任务清单（D138）：core 有 task_lists/create/rename/delete，插件没暴露 ——
            // 界面只有一个默认清单，所有待办挤在一起。
            //
            // **delete 是级联**：该清单下的任务（含后代）一起删；删默认清单时第一个
            // 顶上、删空 core 会 normalize 重建 —— 界面确认文案要说清级联。
            "note.tasklists" => {
                let view = core.read_as(&ctx);
                let items: Vec<Value> = view
                    .task_lists()
                    .iter()
                    .map(|l| {
                        serde_json::json!({
                            "id": l.id, "name": l.name, "color": l.color,
                            "isDefault": l.is_default, "sortOrder": l.sort_order,
                        })
                    })
                    .collect();
                Ok(serde_json::json!({ "items": items }))
            }
            "note.tasklist.add" => {
                let name = params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if name.is_empty() {
                    return Err(ApiError::new("BAD_PARAMS", "note.tasklist.add 需要 name"));
                }
                let color = params.get("color").and_then(|v| v.as_str()).map(|s| s.to_string());
                match core.write_as(&ctx).create_task_list(name, color) {
                    Ok(l) => Ok(serde_json::json!({ "id": l.id, "name": l.name })),
                    Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                }
            }
            "note.tasklist.rename" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s.to_string(),
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.tasklist.rename 需要 id")),
                };
                let name = params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if name.is_empty() {
                    return Err(ApiError::new("BAD_PARAMS", "note.tasklist.rename 需要 name"));
                }
                match core.write_as(&ctx).rename_task_list(&id, name) {
                    Ok(l) => Ok(serde_json::json!({ "id": l.id, "name": l.name })),
                    Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                }
            }
            "note.tasklist.rm" => {
                let id = match params.get("id").and_then(|v| v.as_str()) {
                    Some(s) if !s.is_empty() => s.to_string(),
                    _ => return Err(ApiError::new("BAD_PARAMS", "note.tasklist.rm 需要 id")),
                };
                match core.write_as(&ctx).delete_task_list(&id) {
                    Ok(()) => Ok(serde_json::json!({ "deleted": true })),
                    Err(e) => Err(ApiError::new("WRITE_FAILED", e.to_string())),
                }
            }
            other => Err(ApiError::new("NO_METHOD", format!("未知方法: {other}"))),
        }
    }

    // ---- 便捷方法：给 Rust 调用方的类型化入口，等价于 call() 但省掉手拼 JSON ----

    /// 文档 / 笔记本 / 任务的数量。
    pub fn count(&self) -> Result<Value, ApiError> {
        self.call("note.count", &Value::Null)
    }

    /// 全部笔记（id / title / notebookId / createdAt）。
    pub fn list(&self) -> Result<Value, ApiError> {
        self.call("note.list", &Value::Null)
    }

    /// 新建一条笔记，回 `{ id, title }`。
    pub fn add(&self, title: &str, body: &str) -> Result<Value, ApiError> {
        self.call("note.add", &serde_json::json!({ "title": title, "body": body }))
    }

    /// 全部任务。
    pub fn tasks(&self) -> Result<Value, ApiError> {
        self.call("note.tasks", &Value::Null)
    }

    /// 新建一条任务，回 `{ id, title }`。
    pub fn add_task(&self, title: &str) -> Result<Value, ApiError> {
        self.call("note.task.add", &serde_json::json!({ "title": title }))
    }

    /// 按标题关键词搜。
    pub fn search(&self, query: &str) -> Result<Value, ApiError> {
        self.call("note.search", &serde_json::json!({ "query": query }))
    }
}

/// 打开本地笔记库。每次调用开一次 —— 与 CLI 同构（每条命令一次），
/// 这样「多一个宿主」不会改变文件锁与合并的语义。
fn open(dir: &Path, host: Option<&Arc<dyn HostIo>>) -> Result<NoteCore, ApiError> {
    // D145：在宿主里 → 存储走 `host_call` 的 fs（相对插件数据目录，同一份 notes/landc_note.json）。
    // 没有宿主（测试 / 模块导出的 Rust 调用方）→ 本地 fs。
    if let Some(h) = host {
        return NoteCore::open_host(h.clone(), "notes/landc_note.json")
            .map_err(|e| ApiError::new("IO", format!("打开笔记库失败（host fs）：{e}")));
    }
    let db = dir.join("notes").join("landc_note.json");
    if let Some(parent) = db.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| ApiError::new("IO", format!("建数据目录失败：{e}")))?;
    }
    NoteCore::open(&db).map_err(|e| ApiError::new("IO", format!("打开笔记库失败：{e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "note-api-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&d).expect("建 tmp");
        d
    }

    /// 这条是「模块导出」存在的全部理由：**不用先调 `plugin_init_v3`**。
    ///
    /// 如果哪天有人把 `NoteApi` 改成读进程全局 `CTX`，这条会立刻红 ——
    /// 而那时「第三方 Rust 程序能用」这句话就已经是假的了。
    #[test]
    fn api_works_without_plugin_init() {
        let dir = tmp("noinit");
        let api = NoteApi::new(&dir);

        let before = api.count().expect("count 不该要求先 init");
        assert_eq!(before["documents"], 0, "新库应当是空的");

        api.add("模块 API 写的一条", "正文").expect("add 应当成功");
        assert_eq!(api.count().expect("count")["documents"], 1);

        let list = api.list().expect("list");
        let titles: Vec<&str> = list["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|i| i["title"].as_str().unwrap_or(""))
            .collect();
        assert!(titles.contains(&"模块 API 写的一条"), "列出的标题里要有它：{titles:?}");

        // 正对照：库文件真的在目录里（不是活在一个内存对象里）
        assert!(dir.join("notes").join("landc_note.json").is_file());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unknown_method_is_a_structured_error() {
        let api = NoteApi::new(tmp("nomethod"));
        let e = api.call("note.__nope__", &Value::Null).unwrap_err();
        assert_eq!(e.code, "NO_METHOD");
        assert!(e.message.contains("note.__nope__"), "要说清是哪个方法：{}", e.message);
    }

    #[test]
    fn add_without_title_is_rejected() {
        let api = NoteApi::new(tmp("notitle"));
        let e = api.call("note.add", &serde_json::json!({ "body": "只有正文" })).unwrap_err();
        assert_eq!(e.code, "BAD_PARAMS");
    }

    /// `METHODS` 与 `manifest.exports` **双向**对齐。
    ///
    /// 另一条测试（`lib` 里的 `manifest_exports_are_real_methods`）只验单向：
    /// manifest 声明的必须真的认。这一条补上反方向 —— 新增方法忘了写 exports
    /// 同样会让用户看到「插件不支持它明明有的东西」。
    #[test]
    fn methods_match_manifest_exports() {
        let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/manifest.json"))
            .expect("读 rust/note-plugin/manifest.json");
        let m: Value = serde_json::from_str(&raw).expect("manifest 必须是合法 JSON");
        let declared: std::collections::BTreeSet<&str> = m["exports"]
            .as_array()
            .expect("exports 必须是数组")
            .iter()
            .map(|e| e["name"].as_str().expect("exports[*].name 必须是字符串"))
            .collect();
        let implemented: std::collections::BTreeSet<&str> =
            NoteApi::METHODS.iter().copied().collect();

        let missing_in_code: Vec<&&str> = declared.difference(&implemented).collect();
        let missing_in_manifest: Vec<&&str> = implemented.difference(&declared).collect();
        assert!(
            missing_in_code.is_empty(),
            "manifest 声明了但 METHODS 里没有：{missing_in_code:?}"
        );
        assert!(
            missing_in_manifest.is_empty(),
            "METHODS 里有但 manifest 没声明：{missing_in_manifest:?}"
        );
        assert_eq!(
            declared.len(),
            31,
            "数量变了就顺手改这条，别让它悄悄涨。\
             6 → 12 是 D124（界面回到 webui 后要能读正文/改/删/拿树/勾任务）；\
             12 → 13 是 D125（加 note.config，让设置真正生效）；\
             13 → 15 是 D133（加 note.notebook.add / note.folder.add：\
             core 有 create、插件没接，用户在界面上建不了笔记本和文件夹）；\
             15 → 19 是 D134（加 notebook/folder 的 rename 与 rm：建错了删不掉）；\
             19 → 23 是 D135（加 favorites / recent / stats / favorite.toggle：\
             笔记多了之后的「找回来」入口）；\
             23 → 24 是 D136（加 note.move：文件夹建好了，笔记得放得进去）；\
             24 → 28 是 D138（加 tasklists / tasklist.add / .rename / .rm：\
             任务清单只有默认一本、所有待办挤在一起；note.move 加 notebookId）；\
             28 → 29 是 D139（加 note.notebook.options：设置页动态选项 optionsFrom 的数据源）；\
             29 → 31 是 D157（加 note.links / note.backlinks：双链出链与反向链接）；\
             下次再涨也请写清是哪一轮、为什么。"
        );
    }

    /// D157：双链经模块 API 走通 —— 出链解析（标题 / id: / 悬空）+ 反链 + 错误码。
    #[test]
    fn links_and_backlinks_through_api() {
        let dir = tmp("links");
        let api = NoteApi::new(&dir);
        let target = api
            .call("note.add", &serde_json::json!({ "title": "目标笔记", "body": "正文" }))
            .expect("add target");
        let target_id = target["id"].as_str().unwrap().to_string();
        let src = api
            .call(
                "note.add",
                &serde_json::json!({
                    "title": "引用来源",
                    "body": format!("先看 [[目标笔记]]，再看 [[不存在]]，还有 [[id:{target_id}]]。")
                }),
            )
            .expect("add src");
        let src_id = src["id"].as_str().unwrap().to_string();

        let links = api
            .call("note.links", &serde_json::json!({ "id": src_id }))
            .expect("links");
        let items = links["items"].as_array().unwrap();
        assert_eq!(items.len(), 3, "三条去重出链：{links}");
        assert_eq!(items[0]["target"], "目标笔记");
        assert_eq!(items[0]["status"], "ok");
        assert_eq!(items[0]["docId"], target_id);
        assert_eq!(items[1]["target"], "不存在");
        assert_eq!(items[1]["status"], "missing");
        assert!(items[1]["docId"].is_null());
        assert_eq!(items[2]["target"], format!("id:{target_id}"));
        assert_eq!(items[2]["status"], "ok");
        assert_eq!(items[2]["docId"], target_id);

        let backs = api
            .call("note.backlinks", &serde_json::json!({ "id": target_id }))
            .expect("backlinks");
        let items = backs["items"].as_array().unwrap();
        assert_eq!(items.len(), 1, "一条反链：{backs}");
        assert_eq!(items[0]["id"], src_id);
        assert_eq!(items[0]["title"], "引用来源");
        assert!(items[0]["snippet"].as_str().unwrap().contains("[[目标笔记]]"));
        assert!(items[0]["updatedAt"].as_i64().unwrap() > 0);

        let bad = api.call("note.links", &serde_json::json!({})).unwrap_err();
        assert_eq!(bad.code, "BAD_PARAMS");
        let missing = api
            .call("note.backlinks", &serde_json::json!({ "id": "doc_nope" }))
            .unwrap_err();
        assert_eq!(missing.code, "NOT_FOUND");
    }
}
