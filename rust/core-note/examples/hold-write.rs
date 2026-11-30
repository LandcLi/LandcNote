//! 跨端覆盖演练用的「长驻宿主」替身。
//!
//! ## 它替谁说话
//!
//! 桌面端是常驻进程，内存里有一份 `NoteStore` 和一份「与磁盘对齐的基准」（`base`）。
//! 只要它活着，就可能出现「拿着旧基准去写」的时刻 —— 那一写能不能不覆盖别人的新增，
//! 完全取决于 `NoteCore::save` 的三方合并。
//!
//! 桌面端自己在每个命令前调一次 `refresh()`（见 `desktop/src/main.rs` 的 `lock`），
//! 所以「持旧基准」这个状态在界面上是**极短**的，靠点鼠标根本撞不稳。这个程序把那段
//! 时间拉长成可控的毫秒数：`open` 之后先睡，睡醒了再写。这段时间里别的进程写进去的
//! 东西，就是它「没看见」的部分。
//!
//! ## 为什么不用 `note-cli`
//!
//! CLI 一命令一进程，`open` 之后立刻写，`base` 永远是新的 —— 它压不到合并路径。
//! 要压到，必须有一个**先 open、后写、中间隔一段时间**的进程。就这么简单，所以
//! 它不该长成产品代码，放 `examples/`：不参与任何宿主的构建，只是演练的夹具。
//!
//! ## 协议（给脚本读的）
//!
//! `stdout` 逐行：
//! - `READY tasks=N pid=P` —— 已经 `open`，`base` 定格在现在；接下来睡 `--hold-ms`。
//!   `pid` 由进程自己报，**不用 shell 的 `$!`**：MSYS 的 pid 与 Windows 的
//!   `std::process::id()` 未必同源，而 trace 里记的是后者 —— 拿 `$!` 去匹配
//!   追踪日志会一条都匹配不上，然后「判据二层」静默退化成「读不到」。
//! - `WROTE <id>` —— 写成功
//! - `FAILED <原因>` —— 写失败（退出码 1）
//!
//! 用法：`hold-write --db <库路径> --hold-ms 3000 --wait-file <门> --title <任务标题>`
//!
//! `--wait-file` 是「等一下」的确定性版本：睡完 `--hold-ms` 之后再轮询这个文件，
//! 出现才写。演练脚本在别的进程写完所有记录后才创建它，于是「持有旧基准」这件事
//! 是被**构造**出来的，不是靠 sleep 撞出来的 —— 第一版只用 `--hold-ms`，
//! 实测 CLI 的首条启动要 1.6 s（进程启动 + 杀软扫描），长驻写者偶尔会抢在它前面
//! 落盘，那一轮 trace 里 `merge_events=0`，判据二报红，而红的是演练的时序不是产品。

use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use core_note::{AuthContext, NoteCore, TaskPriority};

fn die(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(3);
}

fn main() {
    let mut db: Option<PathBuf> = None;
    let mut hold_ms = 0u64;
    let mut wait_file: Option<PathBuf> = None;
    let mut wait_timeout_ms = 30_000u64;
    let mut title = String::from("长驻进程写的");
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--db" => db = args.next().map(PathBuf::from),
            "--hold-ms" => {
                hold_ms = args
                    .next()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or_else(|| die("--hold-ms 需要一个整数毫秒"));
            }
            "--wait-file" => wait_file = args.next().map(PathBuf::from),
            "--wait-timeout-ms" => {
                wait_timeout_ms = args
                    .next()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or_else(|| die("--wait-timeout-ms 需要一个整数毫秒"));
            }
            "--title" => title = args.next().unwrap_or_else(|| die("--title 需要一个值")),
            other => die(&format!("未知参数：{other}")),
        }
    }
    let db = db.unwrap_or_else(|| die("--db 必填"));

    let mut core = match NoteCore::open(&db) {
        Ok(c) => c,
        Err(e) => die(&format!("打开资料库失败：{e}")),
    };
    let ctx = AuthContext::local();
    println!(
        "READY tasks={} pid={}",
        core.read_as(&ctx).tasks(None, None).len(),
        std::process::id()
    );
    let _ = std::io::stdout().flush();

    if hold_ms > 0 {
        std::thread::sleep(Duration::from_millis(hold_ms));
    }

    // 门：等脚本放行。放行那一刻磁盘上已经是别人写完的样子，而我们的 `base`
    // 还是 `open` 时的旧版本 —— 合并路径必然被走到，不靠 sleep 抢时序。
    if let Some(gate) = wait_file {
        let deadline = std::time::Instant::now() + Duration::from_millis(wait_timeout_ms);
        while !gate.exists() {
            if std::time::Instant::now() >= deadline {
                println!(
                    "FAILED 等门超时（{wait_timeout_ms} ms）：{}",
                    gate.display()
                );
                let _ = std::io::stdout().flush();
                std::process::exit(4);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    match core.write_as(&ctx).create_task(
        None,
        title,
        String::new(),
        TaskPriority::Normal,
        None,
        None,
        None,
    ) {
        Ok(t) => {
            println!("WROTE {}", t.id);
            let _ = std::io::stdout().flush();
        }
        Err(e) => {
            println!("FAILED {e}");
            let _ = std::io::stdout().flush();
            std::process::exit(1);
        }
    }
}
