//! `persist` 分层的验收（D056）：**第二种 Store** 能不能复用同一套落盘逻辑。
//!
//! 为什么必须有这一条：泛型化本身很容易「看起来对」—— 编译器接受、笔记应用的测试全绿，
//! 但那只证明「笔记 Store 还能用」，不证明「别的 Store 也能用」。真正要验的是：
//! 一个与笔记毫无关系的极简结构，能不能白拿原子写、备份轮换、损坏恢复这三件事。
//!
//! 这里的 `BookmarkStore` 刻意做得极简（一张 `items` 表、无层级、无引用完整性），
//! 它就是「第二个应用最朴素的样子」。

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use core_note::persist::{load_or_bootstrap, save, write_atomic, PersistStore};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Item {
    id: String,
    url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct BookmarkStore {
    schema_version: u32,
    items: Vec<Item>,
}

impl PersistStore for BookmarkStore {
    fn bootstrap() -> Self {
        Self {
            schema_version: 1,
            items: vec![Item { id: "default".into(), url: "about:blank".into() }],
        }
    }

    fn normalize(&mut self) {
        // 幂等：空表补一条默认记录、版本号补齐。和 `NoteStore::normalize` 同一形状，
        // 但规则是书签自己的 —— 分层抽的是**时机**（载入后必调），不是规则。
        if self.items.is_empty() {
            self.items.push(Item { id: "default".into(), url: "about:blank".into() });
        }
        if self.schema_version < 1 {
            self.schema_version = 1;
        }
    }

    fn trace_summary(&self) -> String {
        format!("items={}", self.items.len())
    }
}

fn tmp(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    p.push(format!("landc-generic-{name}-{}-{nanos}.json", std::process::id()));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("json.bak"));
    p
}

#[test]
fn 第二种_store_也能_打开即建库并落盘() {
    let path = tmp("bootstrap");
    let store: BookmarkStore = load_or_bootstrap(&path).expect("打开");

    assert_eq!(store.items.len(), 1, "bootstrap 应给出默认记录");
    assert_eq!(store.items[0].id, "default");
    // 「初始化契约」：打开之后磁盘上就该有库，不能只存在内存里。
    assert!(path.exists(), "打开后必须已经落盘");

    let _ = std::fs::remove_file(&path);
}

#[test]
fn 第二种_store_写读往返与原子写都走同一套() {
    let path = tmp("roundtrip");
    {
        let mut store: BookmarkStore = load_or_bootstrap(&path).expect("打开");
        store.items.push(Item { id: "b1".into(), url: "https://example.com".into() });
        write_atomic(&path, &store).expect("落盘");
    }
    let reloaded: BookmarkStore = load_or_bootstrap(&path).expect("重开");
    assert_eq!(reloaded.items.len(), 2);
    assert_eq!(reloaded.items[1].url, "https://example.com");
    // 临时文件不能留在盘上（残留 `.tmp` 会让库永久只读，那是笔记侧踩过的坑）
    assert!(!path.with_extension("json.tmp").exists());

    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(path.with_extension("json.bak"));
}

#[test]
fn 第二种_store_损坏时能从备份恢复() {
    let path = tmp("backup");
    // 第一次落盘：1 条；第二次：2 条。第二次会轮换出「1 条那一版」的备份。
    {
        let mut store: BookmarkStore = load_or_bootstrap(&path).expect("打开");
        write_atomic(&path, &store).expect("第一次");
        store.items.push(Item { id: "b2".into(), url: "https://two.example".into() });
        write_atomic(&path, &store).expect("第二次");
    }
    // 把主文件写坏（模拟掉电后的半截文件），备份仍在
    std::fs::write(&path, b"{ not json").expect("写坏");

    let recovered: BookmarkStore = load_or_bootstrap(&path).expect("应从备份恢复");
    assert_eq!(recovered.items.len(), 1, "恢复的是备份那一版（1 条）");

    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(path.with_extension("json.bak"));
}

#[test]
fn 第二种_store_空文件且无备份时报错而不是清空() {
    let path = tmp("empty");
    std::fs::write(&path, b"").expect("写空文件");

    let err = load_or_bootstrap::<BookmarkStore>(&path).expect_err("空文件应报错");
    assert!(
        err.to_string().contains("为空"),
        "错误信息要说清是空文件，实际：{err}"
    );
    // 报错之后现场要留着：损坏的文件被改名成 `.corrupt`，不是被静默删掉。
    // （原路径变空是正常的 —— 它被 rename 走了，这样才能确认「坏的那份没丢」。）
    assert!(
        path.with_extension("corrupt").exists(),
        "损坏的原文件应另存为 .corrupt"
    );

    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(path.with_extension("corrupt"));
}

#[test]
fn normalize_在载入后一定会被调用() {
    // 造一份「合法但没有默认记录」的库：文件存在、能解析，只有 normalize 能把它修好。
    let path = tmp("normalize");
    std::fs::write(
        &path,
        br#"{"schema_version":0,"items":[]}"#,
    )
    .expect("写库");

    let store: BookmarkStore = load_or_bootstrap(&path).expect("打开");
    assert_eq!(store.items.len(), 1, "normalize 应补出默认记录");
    assert_eq!(store.schema_version, 1, "normalize 应补齐版本号");

    let _ = std::fs::remove_file(&path);
}

#[test]
fn save_与_write_atomic_都能独立用() {
    let path = tmp("save");
    let mut store = BookmarkStore::bootstrap();
    store.items.push(Item { id: "b9".into(), url: "https://nine.example".into() });

    // `save` 自己抢锁；`write_atomic` 假定调用方已持锁（`NoteCore::save` 用后者）。
    // 两种入口都从泛型里来，证明分层没有把「带锁」和「不带锁」搞混。
    save(&path, &store).expect("save");
    let a: BookmarkStore = load_or_bootstrap(&path).expect("重开");
    assert_eq!(a.items.len(), 2);

    store.items.push(Item { id: "b10".into(), url: "https://ten.example".into() });
    write_atomic(&path, &store).expect("write_atomic");
    let b: BookmarkStore = load_or_bootstrap(&path).expect("重开");
    assert_eq!(b.items.len(), 3);

    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(path.with_extension("json.bak"));
}
