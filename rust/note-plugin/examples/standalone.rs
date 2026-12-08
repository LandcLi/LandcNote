//! 「独立程序」形态的最小证据：**同一份插件实现被编进一个可执行文件**。
//!
//! # 它回答的是哪句话
//!
//! 阶跃 4 出口条件二要的是「同一个插件工程一条命令出三种产物」。D068 把它拆成
//! 「编译工具换个链接目标」：插件 = `cdylib`（给宿主 dlopen），独立程序 = 同一个
//! crate 作为 `rlib` 编进 exe。**这句话目前只有叙述，没有证据。**
//!
//! 这里就是那条证据的第一块：`note-plugin` 这个 crate 同时声明了
//! `crate-type = ["cdylib", "rlib"]`，所以它既能被宿主 `dlopen`，也能被一个普通
//! Rust 程序 `use` 进来直接调 —— 而且**一行实现都不改**（业务仍在 `core-note`）。
//!
//! # 它不回答什么
//!
//! - 不是「三种产物已齐」：桌面形态（宿主 + 这一个插件）还没有；
//! - 不是「等价」：这里只是第三个入口，等价要靠差分脚本比可观察输出；
//! - 不是「发布形态」：它不打包、不带 UI，只证明链接这一层成立。
//!
//! 用法：`cargo run --example standalone -- <data_dir>`
//! 输出 JSONL，步骤名与 `note_plugin_probe` 保持一致，方便直接对比。

use std::ffi::CString;
use std::os::raw::{c_char, c_void};

use serde_json::{json, Value};

unsafe extern "C" fn no_bridge(
    _ctx: *mut c_void,
    _method: *const c_char,
    _params: *const c_char,
    _out: *mut c_char,
    _out_len: usize,
) -> usize {
    0
}

/// 走**插件自己的 ABI**，而不是 `dispatch`（后者是私有实现细节）。
/// 这样这条证据说的才是「独立程序用的是同一个对外接口」，而不是「它偷偷调了内部函数」。
fn invoke(method: &str, params: &str) -> Value {
    let m = CString::new(method).expect("方法名");
    let p = CString::new(params).expect("参数");
    let mut buf = vec![0u8; 64 * 1024];
    let n = unsafe {
        note_plugin::plugin_invoke(m.as_ptr(), p.as_ptr(), buf.as_mut_ptr() as *mut c_char, buf.len())
    };
    assert!(n > 0 && n <= buf.len(), "写回长度不合法：{n}");
    let end = if buf[n - 1] == 0 { n - 1 } else { n };
    serde_json::from_slice(&buf[..end]).expect("插件回的必须是合法 JSON")
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("用法: standalone <data_dir>");
        std::process::exit(2);
    }
    let dir = &args[1];
    std::fs::create_dir_all(dir).expect("建 data_dir");
    let c = CString::new(dir.as_str()).expect("data_dir");
    let rc = unsafe {
        note_plugin::plugin_init_v3(std::ptr::null_mut(), no_bridge, c.as_ptr(), std::ptr::null())
    };
    assert_eq!(rc, 0, "plugin_init_v3 应当成功");

    let step = |name: &str, v: Value| println!("{}", json!({"step": name, "ok": v["ok"], "data": v["data"], "error": v["error"]}));

    step("count.before", invoke("note.count", "null"));
    step("add1", invoke("note.add", r#"{"title":"独立程序写的第一条","body":"正文"}"#));
    step("add2", invoke("note.add", r#"{"title":"独立程序写的第二条","body":"正文"}"#));
    step("count.after", invoke("note.count", "null"));
    step("list", invoke("note.list", "null"));
    step("tasks.before", invoke("note.tasks", "null"));
    step("task.add", invoke("note.task.add", r#"{"title":"独立程序建的任务"}"#));
    step("tasks.after", invoke("note.tasks", "null"));
    step("search", invoke("note.search", r#"{"query":"独立程序"}"#));
    step("unknown", invoke("note.__nope__", "null"));

    note_plugin::plugin_dispose();
}
