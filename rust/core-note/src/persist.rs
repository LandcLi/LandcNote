//! JSON 文件持久化。
//!
//! 选 JSON 而不是 SQLite 的原因：这一层是可替换实现，先用最简方案把
//! 「一份 core，两端复用」的链路跑通；文件小、可读、易备份，日后换 sqlite
//! 只需替换本模块，`NoteStore` 对外接口不变。
//!
//! 写入采用「临时文件 + 备份轮换」，避免写到一半崩溃导致资料库损坏。
//!
//! 入口函数 [`load_or_bootstrap`] 是「打开或创建」语义：文件不存在就建库并落盘，
//! 因此**读一次也会留下文件**。详见该函数的文档。
//!
//! 多进程（桌面端 + CLI）会同时打开同一个文件，所以「读磁盘 → 三方合并 → 写回」
//! 这一整段必须在一把文件锁里完成，否则两个进程都读到旧快照、都写回去，
//! 合并也救不回后写覆盖先写的问题。锁是 `note.lock` 这样的旁路文件，
//! 用 `O_EXCL` 创建；进程崩溃留下的陈旧锁超过 [`STALE_LOCK`] 会被自动回收。

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::error::{CoreError, CoreResult};
use crate::store::NoteStore;

/// 写锁最长持有时间：持有超过这个时长还没释放，视为进程崩溃后遗留。
const STALE_LOCK: Duration = Duration::from_secs(10);

/// 抢锁最长等待时间。正常写入是毫秒级，2 秒还没拿到只可能是真有另一个写者在跑。
const LOCK_TIMEOUT: Duration = Duration::from_secs(2);

/// 打开资料库：**打开或创建**。
///
/// 四种情形：
/// - 文件存在且可解析 → 直接读。
/// - 文件与 `.bak` 都不存在 → bootstrap 一份空库，**并立即落盘**。
/// - 主文件缺失但 `.bak` 在 → 从备份恢复内容，并把主文件补回去。
/// - 主文件损坏 → 试备份；都不可用就保留现场（另存 `.corrupt`）后报错，绝不静默清空。
///
/// 即：返回 `Ok` 时，`path` 一定已经存在于磁盘上。
///
/// # 副作用：只读用法也会创建文件
///
/// 第二条是「初始化契约」的要求：core 被打开之后，磁盘上就该有库，不能只存在内存里。
/// 代价是本函数**不再是只读的** —— 拿它去「探测库在不在」等于探测即创建。
///
/// 需要判断库是否存在，请自己看 [`file_stamp`] 或 `Path::exists()`；
/// 需要「不存在就什么都不做」的流程（备份、迁移、安装后自检），必须先判空再调用，
/// 不能靠本函数返回什么来区分。这条与 sqlite 的 `SQLITE_OPEN_CREATE` 语义一致。
pub fn load_or_bootstrap(path: &Path) -> CoreResult<NoteStore> {
    if !path.exists() {
        // 主文件不在、备份还在：说明上次替换中途失败（改名成功但换入失败，或进程被杀），
        // 这时必须从备份恢复。直接 bootstrap 会把用户数据变成空库。
        let backup = backup_path(path);
        if backup.exists() {
            if let Ok(store) = read_store(&backup) {
                let _ = fs::copy(&backup, path);
                return Ok(store);
            }
        }
        // 全新资料库：bootstrap 完必须立刻落盘。
        //
        // 早先这里只返回内存里的空库、不写文件，于是「已初始化」只存在于内存中：
        // 文件系统上看这个 App 从没建过库。任何以「文件存在与否」判断库是否可用的
        // 调用方（CLI 首次只读、备份、迁移、安装后的自检）都会把它当成未初始化。
        // 首次写操作确实会把文件补出来，但那是「写入契约」，不是「初始化契约」——
        // 真机上表现为装完 App 打开一次、什么都没做，私有目录里空空如也。
        //
        // 写失败就往上抛：连初始化都写不了盘，后续第一次写操作只会以更难懂的方式失败。
        let store = NoteStore::bootstrap();
        save(path, &store)?;
        return Ok(store);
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
        // 空文件不等于「新资料库」：新库压根不会有文件（文件不存在才走 bootstrap）。
        // 文件存在却为空，只可能是截断、掉电或磁盘写满，必须按损坏处理并交给上层试备份。
        // 早先这里直接返回空库，用户看到空库后随手新建一条，就会把唯一好备份也覆盖掉。
        return Err(CoreError::Decode("文件内容为空（疑似写入中断）".into()));
    }
    let store: NoteStore = serde_json::from_str(&raw)?;
    Ok(store)
}

/// 完整落盘（带锁）。给「不需要合并」的调用方用，例如测试与初始化。
///
/// 注意：`NoteCore::save` **不能**调这个函数 —— 它自己已经持有同一把锁，
/// 再进一次会把自己锁死。
pub fn save(path: &Path, store: &NoteStore) -> CoreResult<()> {
    let _lock = WriteLock::acquire(path)?;
    write_atomic(path, store)
}

/// 原子写：临时文件 + 备份轮换，任何一步失败都不会让主文件消失或变成半截。
pub fn write_atomic(path: &Path, store: &NoteStore) -> CoreResult<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let json = serde_json::to_string_pretty(store)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json.as_bytes())?;

    // 旧版先「复制」成备份再删主文件；改成「改名」有两个好处：
    //   1. 不做全量复制，大库也快；
    //   2. 主文件从不出现「已删但新文件还没就位」的空窗——任一步失败，
    //      要么 path 是旧的、要么 .bak 是完整的旧的，load 都能救回来。
    // 注意不能拿空文件去覆盖 .bak：那会把最后一份好数据毁掉。
    if path.exists() {
        let backup = backup_path(path);
        // 空的主文件说明它本身已损坏，不能拿它顶掉可能还有效的旧备份。
        let healthy = fs::metadata(path).map(|m| m.len() > 0).unwrap_or(false);
        if healthy {
            let _ = fs::remove_file(&backup);
            fs::rename(path, &backup)?;
        } else {
            fs::remove_file(path)?;
        }
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/// 读磁盘上的当前快照（不修复、不迁移，只为合并比对）。
///
/// 文件不存在、为空、JSON 坏掉都返回 `None` —— 这几种情况没法参与合并，
/// 由调用方决定「照旧覆盖」还是「报错」。
pub fn read_snapshot(path: &Path) -> Option<Value> {
    let raw = fs::read_to_string(path).ok()?;
    if raw.trim().is_empty() {
        return None;
    }
    serde_json::from_str(&raw).ok()
}

/// 文件指纹：长度 + 修改时间。
///
/// 只用来判断「磁盘有没有可能被改过」—— 相等就跳过读文件与解析，
/// 让常驻的桌面端在每次读数据前都能低成本地自查一次。
pub type FileStamp = (u64, Option<std::time::SystemTime>);

pub fn file_stamp(path: &Path) -> Option<FileStamp> {
    fs::metadata(path)
        .ok()
        .map(|m| (m.len(), m.modified().ok()))
}

/// 写盘锁。`Drop` 时删除锁文件，panic 展开也会走到。
#[derive(Debug)]
pub struct WriteLock {
    path: PathBuf,
}

impl WriteLock {
    /// 抢锁；拿不到就短暂重试，超时才报错（不无限等，避免 UI 卡死）。
    pub fn acquire(path: &Path) -> CoreResult<Self> {
        let lock = lock_path(path);
        if let Some(parent) = lock.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let deadline = Instant::now() + LOCK_TIMEOUT;
        loop {
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock)
            {
                Ok(mut f) => {
                    use std::io::Write;
                    let _ = write!(f, "{}", std::process::id());
                    return Ok(Self { path: lock });
                }
                Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                    if is_stale(&lock) {
                        // 上一个写者崩了，锁留了下来；回收后立刻重试。
                        let _ = fs::remove_file(&lock);
                        continue;
                    }
                    if Instant::now() >= deadline {
                        return Err(CoreError::Io(
                            "另一个实例正在写入这份数据，请稍后重试".to_string(),
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn is_stale(lock: &Path) -> bool {
    fs::metadata(lock)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .map(|elapsed| elapsed > STALE_LOCK)
        .unwrap_or(false)
}

fn lock_path(path: &Path) -> PathBuf {
    path.with_extension("lock")
}

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bak");
    path.with_file_name(name)
}
