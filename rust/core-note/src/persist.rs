//! JSON 文件持久化。
//!
//! 选 JSON 而不是 SQLite 的原因：这一层是可替换实现，先用最简方案把
//! 「一份 core，两端复用」的链路跑通；文件小、可读、易备份，日后换 sqlite
//! 只需替换本模块，`NoteStore` 对外接口不变。
//!
//! 写入采用「临时文件 + 备份轮换」，避免写到一半崩溃导致资料库损坏。

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{CoreError, CoreResult};
use crate::store::NoteStore;

pub fn load_or_bootstrap(path: &Path) -> CoreResult<NoteStore> {
    if !path.exists() {
        return Ok(NoteStore::bootstrap());
    }
    match read_store(path) {
        Ok(store) => Ok(store),
        Err(first_err) => {
            // 主文件坏了，尝试备份；两者都坏则保留现场再报错，绝不静默清空。
            let backup = backup_path(path);
            if backup.exists() {
                if let Ok(store) = read_store(&backup) {
                    let _ = fs::copy(&backup, path);
                    return Ok(store);
                }
            }
            let corrupt = path.with_extension("corrupt");
            let _ = fs::rename(path, &corrupt);
            Err(CoreError::Decode(format!(
                "{first_err}（原文件已另存为 {}）",
                corrupt.display()
            )))
        }
    }
}

fn read_store(path: &Path) -> CoreResult<NoteStore> {
    let raw = fs::read_to_string(path)?;
    if raw.trim().is_empty() {
        return Ok(NoteStore::bootstrap());
    }
    let store: NoteStore = serde_json::from_str(&raw)?;
    Ok(store)
}

pub fn save(path: &Path, store: &NoteStore) -> CoreResult<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let json = serde_json::to_string_pretty(store)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json.as_bytes())?;

    // 旧文件先留一份备份，替换成功后备份保留一份，供 load_or_bootstrap 兜底。
    if path.exists() {
        let backup = backup_path(path);
        let _ = fs::copy(path, &backup);
        // Windows 上 rename 不能覆盖已存在文件，先删再换
        fs::remove_file(path)?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bak");
    path.with_file_name(name)
}
