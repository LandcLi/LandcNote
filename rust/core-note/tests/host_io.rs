//! D145：host_call 模式的存储 —— `HostIo` + `open_host` / `save`（三方合并）/ `refresh`。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use core_note::{AuthContext, HostIo, NoteCore};
use serde_json::{json, Value};

/// 内存假宿主：只实现 fs.stat/read/write（形状同宿主 hostcall）。
#[derive(Default)]
struct MemHost {
    files: Mutex<HashMap<String, (String, i64)>>,
    /// 已被拿走的锁（key = `fs.lock` 的 path 参数）。
    locks: Mutex<std::collections::HashSet<String>>,
    tick: Mutex<i64>,
}

impl MemHost {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    fn tick(&self) -> i64 {
        let mut t = self.tick.lock().unwrap();
        *t += 1;
        *t
    }
}

impl HostIo for MemHost {
    fn call(&self, ns: &str, op: &str, params: &Value) -> Result<Value, String> {
        let path_of = || params.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
        match (ns, op) {
            ("fs", "stat") => {
                let f = self.files.lock().unwrap();
                match f.get(&path_of()) {
                    Some((text, mt)) => Ok(json!({
                        "exists": true, "isFile": true, "isDir": false,
                        "size": text.len(), "mtimeMs": mt,
                    })),
                    None => Ok(json!({
                        "exists": false, "isFile": false, "isDir": false, "size": 0, "mtimeMs": 0,
                    })),
                }
            }
            ("fs", "read") => {
                let f = self.files.lock().unwrap();
                match f.get(&path_of()) {
                    Some((text, _)) => Ok(json!({ "text": text, "size": text.len() })),
                    None => Err("no such file".into()),
                }
            }
            ("fs", "write") => {
                let text = params.get("text").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let backup = params.get("backup").and_then(|v| v.as_bool()).unwrap_or(false);
                let mt = self.tick();
                let size = text.len();
                let mut f = self.files.lock().unwrap();
                if backup {
                    if let Some((old, mt0)) = f.get(&path_of()).cloned() {
                        f.insert(format!("{}.bak", path_of()), (old, mt0));
                    }
                }
                f.insert(path_of(), (text, mt));
                Ok(json!({ "written": true, "size": size }))
            }
            ("fs", "lock") => {
                let mut l = self.locks.lock().unwrap();
                if l.insert(path_of()) {
                    Ok(json!({ "locked": true }))
                } else {
                    Err("另一个实例正在写入这份数据，请稍后重试".into())
                }
            }
            ("fs", "unlock") => {
                self.locks.lock().unwrap().remove(&path_of());
                Ok(json!({ "unlocked": true }))
            }
            other => Err(format!("未实现 {other:?}")),
        }
    }
}

const REL: &str = "notes/landc_note.json";

#[test]
fn open_host_bootstraps_and_save_roundtrips() {
    let host = MemHost::new();
    let mut core = NoteCore::open_host(host.clone(), REL).unwrap();
    let nb = core.read_as(&AuthContext::local()).notebooks()[0].id.clone();
    // bootstrap 已写回 host fs
    assert!(host.files.lock().unwrap().contains_key(REL));

    core.write_as(&AuthContext::local())
        .create_document(&nb, "标题".into(), "正文".into(), None)
        .unwrap();

    // 重新打开读回来（数据确实经 host fs.write 落到了「盘」）
    let core2 = NoteCore::open_host(host.clone(), REL).unwrap();
    let docs = core2.read_as(&AuthContext::local()).documents_in_notebook(&nb);
    assert_eq!(docs.len(), 1);
    assert_eq!(docs[0].title, "标题");
}

#[test]
fn host_mode_three_way_merges_concurrent_writes() {
    let host = MemHost::new();
    let mut a = NoteCore::open_host(host.clone(), REL).unwrap();
    let nb = a.read_as(&AuthContext::local()).notebooks()[0].id.clone();
    // B 也打开（同一个 base）
    let mut b = NoteCore::open_host(host.clone(), REL).unwrap();

    // A 写一条
    a.write_as(&AuthContext::local())
        .create_document(&nb, "甲".into(), String::new(), None)
        .unwrap();
    // B 基于旧 base 写一条 → save_via_host 读盘 + 三方合并 → 两条都在
    b.write_as(&AuthContext::local())
        .create_document(&nb, "乙".into(), String::new(), None)
        .unwrap();

    let c = NoteCore::open_host(host.clone(), REL).unwrap();
    let titles: Vec<String> = c
        .read_as(&AuthContext::local())
        .documents_in_notebook(&nb)
        .into_iter()
        .map(|d| d.title)
        .collect();
    assert!(titles.contains(&"甲".to_string()), "{titles:?}");
    assert!(titles.contains(&"乙".to_string()), "{titles:?}");
}

#[test]
fn refresh_reloads_when_host_stat_changes() {
    let host = MemHost::new();
    let mut a = NoteCore::open_host(host.clone(), REL).unwrap();
    let nb = a.read_as(&AuthContext::local()).notebooks()[0].id.clone();
    let mut b = NoteCore::open_host(host.clone(), REL).unwrap();

    b.write_as(&AuthContext::local())
        .create_document(&nb, "外部写入".into(), String::new(), None)
        .unwrap();

    // a 没保存过 → refresh 靠 host stat（mtimeMs/size）变化重载
    assert!(a.refresh().unwrap(), "host stat 变了就该重载");
    let docs = a.read_as(&AuthContext::local()).documents_in_notebook(&nb);
    assert_eq!(docs.len(), 1);
    // 再 refresh 无变化 → false
    assert!(!a.refresh().unwrap());
}

#[test]
fn corrupt_host_file_is_an_error_not_silently_rebootstrapped() {
    let host = MemHost::new();
    host.files
        .lock()
        .unwrap()
        .insert(REL.to_string(), ("{not json".to_string(), 1));
    let e = NoteCore::open_host(host.clone(), REL).expect_err("坏文件该报错");
    assert!(format!("{e}").contains("Decode") || format!("{e}").len() > 0, "{e}");
    // 没把坏文件冲掉（host fs 没有 rename 能力 → 不能另存 .corrupt）
    let text = host.files.lock().unwrap().get(REL).unwrap().0.clone();
    assert_eq!(text, "{not json");
}

/// D148：save 写前轮换 `.bak`；写完锁要释放（`fs.lock`/`fs.unlock` 成对）。
#[test]
fn save_rotates_bak_and_releases_lock() {
    let host = MemHost::new();
    let mut core = NoteCore::open_host(host.clone(), REL).unwrap();
    let nb = core.read_as(&AuthContext::local()).notebooks()[0].id.clone();
    // bootstrap 写了主（空库）
    core.write_as(&AuthContext::local())
        .create_document(&nb, "甲".into(), String::new(), None)
        .unwrap();
    // 第一次 save 把「空库」轮换进 .bak
    assert!(host.files.lock().unwrap().contains_key(&format!("{REL}.bak")));
    // 第二次 save 之前 .bak = 含「甲」的那版（第一次 save 后的主）
    core.write_as(&AuthContext::local())
        .create_document(&nb, "乙".into(), String::new(), None)
        .unwrap();
    let bak: serde_json::Value =
        serde_json::from_str(&host.files.lock().unwrap().get(&format!("{REL}.bak")).unwrap().0).unwrap();
    let docs = bak["documents"].as_array().unwrap().len();
    assert_eq!(docs, 1, "第二次 save 前，.bak 应是上一版（含 1 篇）：{bak}");
    // 锁已释放
    assert!(host.locks.lock().unwrap().is_empty(), "save 后必须 unlock");
}

/// D148：主文件坏了 → `open_host` 从 `.bak` 恢复（并写回主）。
#[test]
fn corrupt_main_recovers_from_bak() {
    let host = MemHost::new();
    let mut core = NoteCore::open_host(host.clone(), REL).unwrap();
    let nb = core.read_as(&AuthContext::local()).notebooks()[0].id.clone();
    core.write_as(&AuthContext::local())
        .create_document(&nb, "甲".into(), String::new(), None)
        .unwrap();
    // 再写一条 → 这次写前 .bak 会变成含「甲」的版本
    core.write_as(&AuthContext::local())
        .create_document(&nb, "乙".into(), String::new(), None)
        .unwrap();
    // 把主文件弄坏
    host.files.lock().unwrap().insert(REL.to_string(), ("{not json".to_string(), 99));
    let core2 = NoteCore::open_host(host.clone(), REL).unwrap();
    let titles: Vec<String> = core2
        .read_as(&AuthContext::local())
        .documents_in_notebook(&nb)
        .into_iter()
        .map(|d| d.title)
        .collect();
    assert!(titles.contains(&"甲".to_string()), "要从 .bak 恢复出上一版：{titles:?}");
    // 主文件已被写回有效 JSON
    let main = host.files.lock().unwrap().get(REL).unwrap().0.clone();
    assert!(serde_json::from_str::<serde_json::Value>(&main).is_ok(), "主应被回写：{main}");
}

/// D148：写锁被占时 save 失败（与本地 `WriteLock` 的 reject 同）；放锁后能写。
#[test]
fn save_fails_when_lock_held() {
    let host = MemHost::new();
    let mut core = NoteCore::open_host(host.clone(), REL).unwrap();
    let nb = core.read_as(&AuthContext::local()).notebooks()[0].id.clone();
    // 模拟另一个实例持锁
    host.call("fs", "lock", &json!({ "path": REL })).unwrap();
    let e = core
        .write_as(&AuthContext::local())
        .create_document(&nb, "丙".into(), String::new(), None)
        .expect_err("锁被占时该拒");
    assert!(format!("{e}").contains("lock") || format!("{e}").contains("另一个"), "{e}");
    host.call("fs", "unlock", &json!({ "path": REL })).unwrap();
    core.write_as(&AuthContext::local())
        .create_document(&nb, "丙".into(), String::new(), None)
        .expect("放锁后该能写");
}
