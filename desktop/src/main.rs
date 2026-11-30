//! LandcNote 桌面壳（Tauri 2）。
//!
//! 这里的定位是「壳」：窗口 + 命令转发，**零业务逻辑**。
//! 所有规则都来自 `core-note`，与 Flutter 端调的是同一个 crate、同一个数据文件格式。
//! 想验证这一点：用 Flutter 写一条笔记，然后 `note-cli --db <同一路径> list` 就能看到。

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Mutex;

use core_note::{Document, Folder, NoteCore, Notebook, Task};
use tauri::{Manager, State};

struct AppState {
    core: Mutex<NoteCore>,
    db_path: PathBuf,
    /// 本端主体身份。批 1 的接口占位：票机制落地后由前端传入并验签。
    ctx: core_note::AuthContext,
}

type CmdResult<T> = Result<T, String>;

/// 取锁，顺手把磁盘上的外部改动拉进来。
///
/// 桌面端是常驻进程，用户在终端里用 `note-cli` 加了任务后不该需要重启才能看见。
/// 刷新失败不影响本次操作（读到的只是稍旧的数据），所以只打日志。
fn lock<'a>(state: &'a State<'_, AppState>) -> CmdResult<std::sync::MutexGuard<'a, NoteCore>> {
    let mut guard = state.core.lock().map_err(|e| e.to_string())?;
    if let Err(e) = guard.refresh() {
        eprintln!("刷新磁盘数据失败：{e}");
    }
    Ok(guard)
}

#[tauri::command]
fn list_notebooks(state: State<'_, AppState>) -> CmdResult<Vec<Notebook>> {
    Ok(lock(&state)?.read_as(&state.ctx).notebooks())
}

#[tauri::command]
fn list_folders(
    state: State<'_, AppState>,
    notebook_id: String,
    parent_id: Option<String>,
) -> CmdResult<Vec<Folder>> {
    Ok(lock(&state)?.read_as(&state.ctx).child_folders(&notebook_id, parent_id))
}

#[tauri::command]
fn list_documents(
    state: State<'_, AppState>,
    notebook_id: String,
    folder_id: Option<String>,
) -> CmdResult<Vec<Document>> {
    Ok(lock(&state)?.read_as(&state.ctx).documents_in_folder(&notebook_id, folder_id))
}

#[tauri::command]
fn get_document(state: State<'_, AppState>, id: String) -> CmdResult<Option<Document>> {
    Ok(lock(&state)?.read_as(&state.ctx).document(&id))
}

#[tauri::command]
fn create_notebook(state: State<'_, AppState>, name: String) -> CmdResult<Notebook> {
    lock(&state)?.write_as(&state.ctx)
        .create_notebook(name, None)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn create_document(
    state: State<'_, AppState>,
    notebook_id: String,
    title: String,
    folder_id: Option<String>,
) -> CmdResult<Document> {
    lock(&state)?.write_as(&state.ctx)
        .create_document(&notebook_id, title, String::new(), folder_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_document(state: State<'_, AppState>, id: String, content: String) -> CmdResult<Document> {
    lock(&state)?.write_as(&state.ctx)
        .update_document_content(&id, content)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_document(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    lock(&state)?.write_as(&state.ctx).delete_document(&id).map_err(|e| e.to_string())
}

#[tauri::command]
fn search(state: State<'_, AppState>, query: String) -> CmdResult<Vec<core_note::SearchHit>> {
    Ok(lock(&state)?.read_as(&state.ctx).search(query, None))
}

// ---------- 待办 ----------
// 这些命令刻意做得很薄：不校验层级、不猜默认清单、不处理完成联动，
// 一律交给 core。桌面端能点出什么行为，就是 core 的真实行为。

#[tauri::command]
fn list_task_lists(state: State<'_, AppState>) -> CmdResult<Vec<core_note::TaskList>> {
    Ok(lock(&state)?.read_as(&state.ctx).task_lists())
}

#[tauri::command]
fn create_task_list(state: State<'_, AppState>, name: String) -> CmdResult<core_note::TaskList> {
    lock(&state)?.write_as(&state.ctx)
        .create_task_list(name, None)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn rename_task_list(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> CmdResult<core_note::TaskList> {
    lock(&state)?.write_as(&state.ctx)
        .rename_task_list(&id, name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_task_list(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    lock(&state)?.write_as(&state.ctx)
        .delete_task_list(&id)
        .map_err(|e| e.to_string())
}

/// `list_id` 为空表示「所有清单下的任务」（CLI 视角）。
#[tauri::command]
fn list_tasks(
    state: State<'_, AppState>,
    list_id: Option<String>,
    parent_id: Option<String>,
) -> CmdResult<Vec<Task>> {
    Ok(lock(&state)?.read_as(&state.ctx).tasks(list_id, parent_id))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn create_task(
    state: State<'_, AppState>,
    list_id: Option<String>,
    title: String,
    note: String,
    priority: core_note::TaskPriority,
    due_at: Option<i64>,
    parent_id: Option<String>,
) -> CmdResult<Task> {
    lock(&state)?.write_as(&state.ctx)
        .create_task(list_id, title, note, priority, due_at, None, parent_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_task_done(state: State<'_, AppState>, id: String, done: bool) -> CmdResult<Task> {
    lock(&state)?.write_as(&state.ctx)
        .set_task_done(&id, done)
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn update_task(
    state: State<'_, AppState>,
    id: String,
    title: Option<String>,
    note: Option<String>,
    priority: Option<core_note::TaskPriority>,
    due_at: Option<i64>,
    clear_due: bool,
) -> CmdResult<Task> {
    lock(&state)?.write_as(&state.ctx)
        .update_task(&id, None, title, note, priority, due_at, clear_due, None, false)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_task(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    lock(&state)?.write_as(&state.ctx).delete_task(&id).map_err(|e| e.to_string())
}

#[tauri::command]
fn stats(state: State<'_, AppState>) -> CmdResult<core_note::CoreStats> {
    Ok(lock(&state)?.read_as(&state.ctx).stats())
}

#[tauri::command]
fn db_location(state: State<'_, AppState>) -> String {
    state.db_path.display().to_string()
}

/// 仅 debug 构建：把外部给的参数接到 WebView2 的 **API 值**上，用于自动化验证。
///
/// 为什么不直接用 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`：wry 在
/// `webview2/mod.rs:367` **无条件**调 `set_additional_browser_arguments`，
/// 而 WebView2 **157** 会让这个 API 值**覆盖**同名环境变量（158 起才是合并）。
/// 2026-11-30 的 CI 上调试端口就是这样被悄悄丢掉的：窗口起来了、浏览器进程也在，
/// 命令行里却没有 `--remote-debugging-port`。走 API 值则与运行时版本无关。
///
/// release 构建里没有这个函数，产品不带测试开关。
#[cfg(debug_assertions)]
fn apply_extra_browser_args(config: &mut tauri::Config) {
    let Ok(extra) = std::env::var("LANDC_NOTE_BROWSER_ARGS") else {
        return;
    };
    let extra = extra.trim();
    if extra.is_empty() {
        return;
    }
    // 一旦自己给 API 值，wry 就不再追加它的默认参数（`unwrap_or_else` 只在 None 时
    // 用默认），所以默认那几项要在这里补齐，否则会悄悄改掉产品行为。
    let args = format!(
        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
         --autoplay-policy=no-user-gesture-required {extra}"
    );
    for w in config.app.windows.iter_mut() {
        w.additional_browser_args = Some(args.clone());
    }
}

fn main() {
    #[allow(unused_mut)]
    let mut context = tauri::generate_context!();
    #[cfg(debug_assertions)]
    apply_extra_browser_args(context.config_mut());

    tauri::Builder::default()
        .setup(|app| {
            let dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("定位数据目录失败：{e}"))?;
            std::fs::create_dir_all(&dir)?;
            let db_path = dir.join("note.json");
            let core = NoteCore::open(&db_path).map_err(|e| e.to_string())?;
            app.manage(AppState {
                core: Mutex::new(core),
                db_path,
                ctx: core_note::AuthContext::local(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_notebooks,
            list_folders,
            list_documents,
            get_document,
            create_notebook,
            create_document,
            save_document,
            delete_document,
            search,
            list_task_lists,
            create_task_list,
            rename_task_list,
            delete_task_list,
            list_tasks,
            create_task,
            set_task_done,
            update_task,
            delete_task,
            stats,
            db_location,
        ])
        .run(context)
        .expect("启动 LandcNote 桌面端失败");
}
