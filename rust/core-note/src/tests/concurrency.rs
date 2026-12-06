//! 落盘与加载的并发不变量。
//!
//! 这一组测试盯的是 2026-11-30 那次「40 个进程写同一份库、静默丢 1–5 条」事故。
//! 当时所有进程退出码都是 0，事后只能看到少了几条，看不出是谁在哪一步少的。
//! 追踪定位到两个分支：`load_or_bootstrap` 在**锁外**看到「主文件不在」，
//! 于是回灌旧备份、甚至 bootstrap 一个空库再写盘；而「主文件不在」这个状态
//! 是 `write_atomic` 先 `rename(path → .bak)`、再 `rename(tmp → path)` 造出来的。
//!
//! 所以这里断言两条**不变量**，而不是断言某个实现细节：
//!
//! 1. 落盘过程中，主文件**任何时刻**都不能不存在（README 级承诺：读者看到旧版或新版，
//!    不会看到「没有」）。
//! 2. 一边落盘一边打开，拿到的库不能比磁盘上已有的少 —— 尤其不能是空库。
//!
//! 旧实现下这两条都会被打红（主文件每次落盘都有一次消失窗口）。新实现下是 0 次。

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

use crate::persist;
use crate::{NoteCore, NoteStore, TaskPriority};

fn temp_path(name: &str) -> std::path::PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("landcnote_conc_{}_{}.json", name, std::process::id()));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("json.bak"));
    p
}

/// 造一份带 `n` 条任务的库（标题即序号，方便断言是哪一条不见了）。
fn store_with_tasks(n: usize) -> NoteStore {
    let mut store = NoteStore::bootstrap();
    for i in 0..n {
        store
            .create_task(
                None,
                format!("任务-{i}"),
                String::new(),
                TaskPriority::Normal,
                None,
                None,
                None,
            )
            .expect("建任务不应失败");
    }
    store
}

/// 不变量 1：落盘期间主文件不能消失。
#[test]
fn main_file_never_disappears_during_save() {
    let path = temp_path("vanish");
    persist::save(&path, &store_with_tasks(10)).expect("首次落盘");

    let misses = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let rounds = 200;

    let watch_path = path.clone();
    let watch_misses = Arc::clone(&misses);
    let watch_done = Arc::clone(&done);
    let watcher = std::thread::spawn(move || {
        while !watch_done.load(Ordering::Relaxed) {
            if !watch_path.exists() {
                watch_misses.fetch_add(1, Ordering::Relaxed);
            }
        }
    });

    for i in 0..rounds {
        persist::save(&path, &store_with_tasks(10 + i)).expect("落盘不应失败");
    }
    done.store(true, Ordering::Relaxed);
    watcher.join().expect("观察线程不应 panic");

    let misses = misses.load(Ordering::Relaxed);
    assert_eq!(
        misses, 0,
        "主文件在 {rounds} 次落盘过程中被人观察到「不存在」{misses} 次 —— \
         这就是并发丢记录的上游状态：别的进程会据此回灌旧备份或建空库"
    );

    // 最终内容完整（10 + 199 条）
    let core = NoteCore::open(&path).expect("打开");
    assert_eq!(core.store().tasks.len(), 10 + rounds - 1);
}

/// 不变量 2：**主文件本身不能倒退**，哪怕有人正在并发打开它。
///
/// 这是那次事故里真正的伤害：`load_or_bootstrap` 看到「主文件不在」（其实是别人
/// 替换文件的一瞬间），就去读 `.bak`，然后把旧内容 `copy` 回主文件 —— 主文件从
/// 第 k+5 版退回第 k 版，中间那几次新增全部消失。注意此时**读到 `.bak` 的返回值
/// 并不算「倒退」**（`.bak` 就是上一版），倒退发生在磁盘上，所以观测量必须是
/// 「主文件当前内容的版本号」，而不能是「加载函数返回了什么」。
///
/// 本测试只增不删，磁盘版本严格单调递增，任何一次「主文件变少」都是缺陷。
#[test]
fn main_file_never_goes_backwards_during_concurrent_load() {
    let path = temp_path("shrink");
    let seed = 5;
    persist::save(&path, &store_with_tasks(seed)).expect("种子落盘");

    let done = Arc::new(AtomicBool::new(false));
    let backwards = Arc::new(AtomicUsize::new(0));
    let worst = Arc::new(AtomicUsize::new(usize::MAX));
    let samples = Arc::new(AtomicUsize::new(0));
    let loads = Arc::new(AtomicUsize::new(0));

    // 采样器：只看磁盘上主文件的版本号，不调用加载函数。
    let sample_path = path.clone();
    let sample_done = Arc::clone(&done);
    let sample_back = Arc::clone(&backwards);
    let sample_worst = Arc::clone(&worst);
    let sample_n = Arc::clone(&samples);
    let sampler = std::thread::spawn(move || {
        let mut prev: Option<usize> = None;
        while !sample_done.load(Ordering::Relaxed) {
            // 主文件可能正被替换（旧实现里还会消失），读不到就跳过这次采样。
            let Some(v) = persist::read_snapshot(&sample_path) else {
                continue;
            };
            let Some(tasks) = v.get("tasks").and_then(|t| t.as_array()) else {
                continue;
            };
            let n = tasks.len();
            sample_n.fetch_add(1, Ordering::Relaxed);
            sample_worst.fetch_min(n, Ordering::Relaxed);
            if let Some(p) = prev {
                if n < p {
                    sample_back.fetch_add(1, Ordering::Relaxed);
                }
            }
            prev = Some(n);
        }
    });

    // 加载器：专门去走「锁外判断文件在不在」这条路径（旧实现里它会回灌 .bak）。
    let load_path = path.clone();
    let load_done = Arc::clone(&done);
    let load_n = Arc::clone(&loads);
    let loader = std::thread::spawn(move || {
        while !load_done.load(Ordering::Relaxed) {
            if persist::load_or_bootstrap::<NoteStore>(&load_path).is_ok() {
                load_n.fetch_add(1, Ordering::Relaxed);
            }
        }
    });

    for i in 0..120 {
        persist::save(&path, &store_with_tasks(seed + 1 + i)).expect("落盘不应失败");
    }
    done.store(true, Ordering::Relaxed);
    sampler.join().expect("采样线程不应 panic");
    loader.join().expect("加载线程不应 panic");

    let n = samples.load(Ordering::Relaxed);
    let back = backwards.load(Ordering::Relaxed);
    assert!(n > 0, "采样线程一次都没读到，测试没起作用");
    assert!(
        loads.load(Ordering::Relaxed) > 0,
        "加载线程一次都没成功，测试没覆盖到加载路径"
    );
    assert_eq!(
        back, 0,
        "共采样 {n} 次，其中 {back} 次看到主文件倒退（最少一次只有 {} 条，种子就有 {seed} 条）—— \
         说明加载路径把旧备份回灌到了主文件",
        worst.load(Ordering::Relaxed)
    );
}
