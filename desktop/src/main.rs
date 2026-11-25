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
}

type CmdResult<T> = Result<T, String>;

fn lock<'a>(state: &'a State<'_, AppState>) -> CmdResult<std::sync::MutexGuard<'a, NoteCore>> {
    state.core.lock().map_err(|e| e.to_string())
}

#[tauri::command]
fn list_notebooks(state: State<'_, AppState>) -> CmdResult<Vec<Notebook>> {
    Ok(lock(&state)?.notebooks())
}

#[tauri::command]
fn list_folders(
    state: State<'_, AppState>,
    notebook_id: String,
    parent_id: Option<String>,
) -> CmdResult<Vec<Folder>> {
    Ok(lock(&state)?.child_folders(&notebook_id, parent_id))
}

#[tauri::command]
fn list_documents(
    state: State<'_, AppState>,
    notebook_id: String,
    folder_id: Option<String>,
) -> CmdResult<Vec<Document>> {
    Ok(lock(&state)?.documents_in_folder(&notebook_id, folder_id))
}

#[tauri::command]
fn get_document(state: State<'_, AppState>, id: String) -> CmdResult<Option<Document>> {
    Ok(lock(&state)?.document(&id))
}

#[tauri::command]
fn create_notebook(state: State<'_, AppState>, name: String) -> CmdResult<Notebook> {
    lock(&state)?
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
    lock(&state)?
        .create_document(&notebook_id, title, String::new(), folder_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_document(state: State<'_, AppState>, id: String, content: String) -> CmdResult<Document> {
    lock(&state)?
        .update_document_content(&id, content)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_document(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    lock(&state)?.delete_document(&id).map_err(|e| e.to_string())
}

#[tauri::command]
fn search(state: State<'_, AppState>, query: String) -> CmdResult<Vec<core_note::SearchHit>> {
    Ok(lock(&state)?.search(query, None))
}

#[tauri::command]
fn list_tasks(state: State<'_, AppState>) -> CmdResult<Vec<Task>> {
    // 桌面端暂不区分清单，传 None 表示「全部清单下的根任务」。
    Ok(lock(&state)?.tasks(None, None))
}

#[tauri::command]
fn stats(state: State<'_, AppState>) -> CmdResult<core_note::CoreStats> {
    Ok(lock(&state)?.stats())
}

#[tauri::command]
fn db_location(state: State<'_, AppState>) -> String {
    state.db_path.display().to_string()
}

fn main() {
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
            list_tasks,
            stats,
            db_location,
        ])
        .run(tauri::generate_context!())
        .expect("启动 LandcNote 桌面端失败");
}
