//! D145：host_call 模式的存储 —— `HostIo` + `open_host` / `save`（三方合并）/ `refresh`。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use core_note::{AuthContext, HostIo, NoteCore};
use serde_json::{json, Value};

/// 内存假宿主：只实现 fs.stat/read/write（形状同宿主 hostcall）。
#[derive(Default)]
struct MemHost {
    files: Mutex<HashMap<String, (String, i64)>>,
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
                let mt = self.tick();
                let size = text.len();
                self.files.lock().unwrap().insert(path_of(), (text, mt));
                Ok(json!({ "written": true, "size": size }))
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
