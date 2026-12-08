//! LandcNote 作为 XiAnHost 插件的**外壳**（spike）。
//!
//! # 这一步只证一件事
//!
//! 「同一个 `core-note` 能同时被 CLI / FFI / 宿主插件三种外部形态驱动」——
//! 也就是阶跃 4 出口条件一要的那句「功能与独立形态等价」的**前提**。
//!
//! **它还没有证明等价**：等价要求「同一套断言跑两遍」，那需要宿主侧把 Note 的
//! 断言接过来（出口条件一/三），当前只做到「ABI 通、业务真的来自 `core-note`」。
//! 汇报时别把这两件事说成一件。
//!
//! # 为什么外壳里没有业务
//!
//! 三个方法全都是「开库 → 调 `core-note` → 序列化」。插件不该有第二份规则：
//! 一旦这里出现「按标题去重」「按时间排序」之类的判断，它就和 CLI 分叉了，
//! 而分叉的代价要过很久才显形（两边对同一份数据给出不同答案）。
//!
//! # 与宿主的耦合只有 ABI
//!
//! 宿主给的 `host_call` 这里**不调用**：Note 的读写在本地库上完成，不需要反向
//! 调宿主的 `fs`/`kv`。这也说明「票」暂时不在插件路径上 —— 见 D095。

use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_void};
use std::sync::Mutex;

use core_note::{AuthContext, NoteCore};

type HostCallFn = unsafe extern "C" fn(
    ctx: *mut c_void,
    method: *const c_char,
    params: *const c_char,
    out: *mut c_char,
    out_len: usize,
) -> usize;

/// 插件的运行参数。数据目录由宿主给（`plugin_init_v3` 的 `data_dir`），
/// **不自己猜路径** —— 猜出来的目录在桌面上「碰巧对」、在手机上一定错。
struct PluginCtx {
    data_dir: String,
    /// 保留宿主给的 bridge：现在不用，但 `plugin_init_v3` 的契约要求接住它。
    /// 留成字段而不是丢弃，是为了将来真要反向调宿主时不用改 ABI 形状。
    #[allow(dead_code)]
    bridge: (usize, HostCallFn),
}

static CTX: Mutex<Option<PluginCtx>> = Mutex::new(None);

/// 按协议写缓冲：够就写 + NUL + 返回含 NUL 的字节数；不够就只返回所需字节数。
unsafe fn write_out(out: *mut c_char, out_len: usize, s: &str) -> usize {
    let bytes = s.as_bytes();
    let need = bytes.len() + 1;
    if out.is_null() || out_len < need {
        return need;
    }
    std::ptr::copy_nonoverlapping(bytes.as_ptr(), out as *mut u8, bytes.len());
    *(out.add(bytes.len()) as *mut u8) = 0;
    need
}

fn ok(data: serde_json::Value) -> String {
    serde_json::json!({ "ok": true, "data": data }).to_string()
}

fn err(code: &str, message: impl AsRef<str>) -> String {
    serde_json::json!({ "ok": false, "error": { "code": code, "message": message.as_ref() } })
        .to_string()
}

#[no_mangle]
pub extern "C" fn plugin_init_v3(
    ctx: *mut c_void,
    host_call: HostCallFn,
    data_dir: *const c_char,
    _config_json: *const c_char,
) -> c_int {
    let dir = if data_dir.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(data_dir) }.to_string_lossy().into_owned()
    };
    if dir.is_empty() {
        // 没有数据目录就不该假装能用：让宿主在加载阶段就失败，比运行时空指针好。
        return 1;
    }
    if let Ok(mut g) = CTX.lock() {
        *g = Some(PluginCtx {
            data_dir: dir,
            bridge: (ctx as usize, host_call),
        });
    }
    0
}

/// 打开本地笔记库。每次调用开一次 —— 与 CLI 同构（每条命令一次），
/// 这样「多一个宿主」不会改变文件锁与合并的语义。
fn open(data_dir: &str) -> Result<NoteCore, String> {
    let db = std::path::Path::new(data_dir).join("notes").join("landc_note.json");
    if let Some(parent) = db.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("建数据目录失败：{e}"))?;
    }
    NoteCore::open(&db).map_err(|e| format!("打开笔记库失败：{e}"))
}

fn dispatch(method: &str, params: &str) -> String {
    let dir = match CTX.lock() {
        Ok(g) => match g.as_ref() {
            Some(c) => c.data_dir.clone(),
            None => return err("NOT_INITIALIZED", "还没有 plugin_init_v3"),
        },
        Err(_) => return err("INTERNAL", "插件状态锁被污染"),
    };
    let params: serde_json::Value = match serde_json::from_str(if params.is_empty() { "null" } else { params }) {
        Ok(v) => v,
        Err(e) => return err("BAD_PARAMS", format!("参数不是合法 JSON：{e}")),
    };
    let mut core = match open(&dir) {
        Ok(c) => c,
        Err(e) => return err("IO", e),
    };
    // 插件在宿主进程内被调用，身份就是宿主（与 CLI 主流程同构，见 D095 第 3 条）。
    let ctx = AuthContext::local();

    match method {
        // 概览：只回数量。用来验「读的是真库」，比回整棵树更容易读断言失败。
        "note.count" => {
            let view = core.read_as(&ctx);
            // 文档没有「全库直取」的入口，按笔记本枚举 —— 与 CLI 的 `print_all`
            // 同一条路，这样两边看到的集合天然一致（不必各自定义「全部」）。
            let notebooks = view.notebooks();
            let docs: usize = notebooks
                .iter()
                .map(|n| view.documents_in_folder(&n.id, None).len())
                .sum();
            ok(serde_json::json!({
                "notebooks": notebooks.len(),
                "documents": docs,
                "tasks": view.tasks(None, None).len(),
            }))
        }
        // 列表：只要稳定字段。`updated_at` 换成 CLI 里那套…… 不，别在这里做格式转换，
        // 那是壳的事；这里给原始值。
        "note.list" => {
            let view = core.read_as(&ctx);
            let items: Vec<serde_json::Value> = view
                .notebooks()
                .iter()
                .flat_map(|n| view.documents_in_folder(&n.id, None))
                .collect::<Vec<_>>()
                .into_iter()
                .map(|d| {
                    serde_json::json!({
                        "id": d.id,
                        "title": d.title,
                        "notebookId": d.notebook_id,
                        "createdAt": d.created_at,
                    })
                })
                .collect();
            ok(serde_json::json!({ "items": items }))
        }
        // 写一条：真走 `core-note`，归属与 CLI/MCP 同一个规则（系统身份 = u-1）。
        "note.add" => {
            let title = params.get("title").and_then(|v| v.as_str()).unwrap_or("");
            if title.trim().is_empty() {
                return err("BAD_PARAMS", "note.add 需要 title");
            }
            let body = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
            let notebook = core
                .read_as(&ctx)
                .notebooks()
                .first()
                .map(|n| n.id.clone())
                .unwrap_or_else(|| "default".into());
            match core
                .write_as(&ctx)
                .create_document(&notebook, title.to_string(), body.to_string(), None)
            {
                Ok(d) => ok(serde_json::json!({ "id": d.id, "title": d.title })),
                Err(e) => err("WRITE_FAILED", e.to_string()),
            }
        }
        // 任务列表：只回稳定字段。这条与 `note-cli tasks --json` 同一个数据源。
        "note.tasks" => {
            let view = core.read_as(&ctx);
            let items: Vec<serde_json::Value> = view
                .tasks(None, None)
                .into_iter()
                .map(|t| {
                    serde_json::json!({
                        "id": t.id,
                        "title": t.title,
                        "done": t.done,
                    })
                })
                .collect();
            ok(serde_json::json!({ "items": items }))
        }
        // 搜索：与 CLI 的 `search` 同一条路（`ReadView::search`），不在插件里另写匹配规则。
        "note.search" => {
            let query = params.get("query").and_then(|v| v.as_str()).unwrap_or("");
            if query.is_empty() {
                return err("BAD_PARAMS", "note.search 需要 query");
            }
            let view = core.read_as(&ctx);
            let hits: Vec<serde_json::Value> = view
                .search(query.to_string(), None)
                .into_iter()
                .map(|h| serde_json::json!({ "id": h.id, "title": h.title }))
                .collect();
            ok(serde_json::json!({ "hits": hits }))
        }
        // 写任务：同样的 `WriteView::create_task`，归属规则与 CLI 一致。
        "note.task.add" => {
            let title = params.get("title").and_then(|v| v.as_str()).unwrap_or("");
            if title.trim().is_empty() {
                return err("BAD_PARAMS", "note.task.add 需要 title");
            }
            let list = core.read_as(&ctx).task_lists().first().map(|l| l.id.clone());
            match core.write_as(&ctx).create_task(
                list,
                title.to_string(),
                String::new(),
                core_note::TaskPriority::Normal,
                None,
                None,
                None,
            ) {
                Ok(t) => ok(serde_json::json!({ "id": t.id, "title": t.title })),
                Err(e) => err("WRITE_FAILED", e.to_string()),
            }
        }
        other => err("NO_METHOD", format!("未知方法: {other}")),
    }
}

#[no_mangle]
pub extern "C" fn plugin_invoke(
    method: *const c_char,
    params: *const c_char,
    out: *mut c_char,
    out_len: usize,
) -> usize {
    let method = if method.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(method) }.to_string_lossy().into_owned()
    };
    let params = if params.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(params) }.to_string_lossy().into_owned()
    };
    let reply = dispatch(&method, &params);
    unsafe { write_out(out, out_len, &reply) }
}

#[no_mangle]
pub extern "C" fn plugin_dispose() -> c_int {
    if let Ok(mut g) = CTX.lock() {
        *g = None;
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;
    use std::path::PathBuf;

    /// ABI 是**单实例**的（一个插件一份进程全局 ctx），所以测试必须串行。
    ///
    /// 第一版没加这把锁：四条测试并行跑，各自 `plugin_init_v3` 到自己的临时目录，
    /// 全局 ctx 被互相覆盖 —— 单独跑每条都绿，一起跑就红。这不是测试写错，
    /// 是 ABI 的形状决定的：宿主也只会加载一个实例。
    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "note-plugin-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&d).expect("建 tmp");
        d
    }

    /// 以宿主的方式初始化：`data_dir` 一定是个存在的目录。
    fn init(dir: &std::path::Path) {
        let c = CString::new(dir.to_string_lossy().as_bytes()).unwrap();
        let rc = plugin_init_v3(std::ptr::null_mut(), fake_host_call, c.as_ptr(), std::ptr::null());
        assert_eq!(rc, 0, "plugin_init_v3 应当成功");
    }

    /// 这个 spike 不反向调宿主，所以这里只用来占位（ABI 要求传进来）。
    unsafe extern "C" fn fake_host_call(
        _ctx: *mut c_void,
        _method: *const c_char,
        _params: *const c_char,
        _out: *mut c_char,
        _out_len: usize,
    ) -> usize {
        0
    }

    /// 走 ABI 而不是直接调 `dispatch`：既然要证「宿主能驱动」，就从最外层进。
    fn invoke(method: &str, params: &str) -> serde_json::Value {
        let m = CString::new(method).unwrap();
        let p = CString::new(params).unwrap();
        let mut buf = vec![0u8; 64 * 1024];
        let n = plugin_invoke(m.as_ptr(), p.as_ptr(), buf.as_mut_ptr() as *mut c_char, buf.len());
        assert!(n > 0 && n <= buf.len(), "写回长度不合法：{n}");
        let end = if buf[n - 1] == 0 { n - 1 } else { n };
        serde_json::from_slice(&buf[..end]).expect("插件回的必须是合法 JSON")
    }

    #[test]
    fn add_then_count_goes_through_core_note() {
        let _guard = serial();
        let dir = tmp("basic");
        init(&dir);

        let before = invoke("note.count", "null");
        assert_eq!(before["ok"], true, "count 应当成功：{before}");
        assert_eq!(before["data"]["documents"], 0, "新库应当是空的");

        let added = invoke("note.add", r#"{"title":"插件写的第一条","body":"正文"}"#);
        assert_eq!(added["ok"], true, "add 应当成功：{added}");
        let id = added["data"]["id"].as_str().expect("要回 id");

        let after = invoke("note.count", "null");
        assert_eq!(after["data"]["documents"], 1, "写完之后应当是 1 条");

        let list = invoke("note.list", "null");
        let items = list["data"]["items"].as_array().expect("items 要存在");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["id"], id, "列表里的就是刚写的那条");
        assert_eq!(items[0]["title"], "插件写的第一条");

        // 正对照：数据真的落在宿主给的目录里，而不是活在内存里
        let db = dir.join("notes").join("landc_note.json");
        assert!(db.exists(), "库文件应当落在 {db:?}");
        let raw = std::fs::read_to_string(&db).expect("读库文件");
        assert!(raw.contains("插件写的第一条"), "文件里应当有这条标题");

        plugin_dispose();
    }

    /// 任务与搜索：这两条在差分脚本里也要跑，这里先各自钉一条，故障定位更快。
    #[test]
    fn task_and_search_roundtrip() {
        let _guard = serial();
        let dir = tmp("tasksearch");
        init(&dir);

        invoke("note.add", r#"{"title":"可被搜到的笔记","body":"正文"}"#);
        let hits = invoke("note.search", r#"{"query":"可被搜到"}"#);
        assert_eq!(hits["ok"], true, "search 应当成功：{hits}");
        let titles: Vec<&str> = hits["data"]["hits"]
            .as_array()
            .expect("hits 要存在")
            .iter()
            .map(|h| h["title"].as_str().unwrap_or(""))
            .collect();
        assert!(titles.contains(&"可被搜到的笔记"), "命中的标题里要有一条：{titles:?}");

        let empty = invoke("note.tasks", "null");
        assert_eq!(empty["data"]["items"].as_array().map(|a| a.len()), Some(0));

        let t = invoke("note.task.add", r#"{"title":"插件建的任务"}"#);
        assert_eq!(t["ok"], true, "task.add 应当成功：{t}");

        let after = invoke("note.tasks", "null");
        let items = after["data"]["items"].as_array().expect("items 要存在");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["title"], "插件建的任务");
        assert_eq!(items[0]["done"], false);

        plugin_dispose();
    }

    #[test]
    fn unknown_method_is_a_structured_error() {
        let _guard = serial();
        let dir = tmp("nomethod");
        init(&dir);
        let r = invoke("note.nope", "null");
        assert_eq!(r["ok"], false);
        assert_eq!(r["error"]["code"], "NO_METHOD", "要回稳定的码：{r}");
        plugin_dispose();
    }

    /// `manifest.json` 的 `exports` 里写的每个方法，插件必须真的认。
    ///
    /// 为什么需要这条：manifest 是**另一个人另一次改动**会碰的文件（详情页展示、
    /// 安装确认都读它）。声明了 `note.search` 而 `dispatch` 里没有这个分支，
    /// 用户看到的是「插件说它支持搜索」+ 调用返回「未知方法」—— 两个说法打架，
    /// 而两边各自的测试都会绿。
    ///
    /// 判据不是「调用成功」：空参数下 `note.add` 本来就该回 `BAD_PARAMS`。
    /// 判据是**不许回 `NO_METHOD`** —— 那才是「方法不存在」的唯一信号。
    ///
    /// 覆盖不到的方向：`dispatch` 有、manifest 没声明（新增方法忘了写 exports）。
    /// 那个方向没有可枚举的清单（match 分支不在运行时可见），只能靠改动时自觉。
    #[test]
    fn manifest_exports_are_real_methods() {
        let _guard = serial();
        let dir = tmp("manifest");
        init(&dir);

        let raw = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/manifest.json"))
            .expect("读 rust/note-plugin/manifest.json");
        let m: serde_json::Value = serde_json::from_str(&raw).expect("manifest 必须是合法 JSON");
        let exports = m["exports"]
            .as_array()
            .expect("manifest.exports 必须是数组（详情页要展示它）");
        assert!(!exports.is_empty(), "exports 不能为空");

        let mut checked = Vec::new();
        for e in exports {
            let name = e["name"].as_str().expect("exports[*].name 必须是字符串");
            let r = invoke(name, "{}");
            let code = r["error"]["code"].as_str().unwrap_or("");
            assert_ne!(
                code, "NO_METHOD",
                "manifest 声明了 {name}，但插件不认这个方法：{r}"
            );
            checked.push(name.to_string());
        }
        // 负对照：随便编一个名字必须被拒 —— 否则上面的 `assert_ne` 可能只是
        // 因为「任何调用都不返回 NO_METHOD」而恒真。
        let bogus = invoke("note.__not_a_method__", "null");
        assert_eq!(bogus["error"]["code"], "NO_METHOD", "未知方法必须回 NO_METHOD：{bogus}");

        println!("manifest 声明的 {} 个方法都在：{checked:?}", checked.len());
        plugin_dispose();
    }

    #[test]
    fn add_without_title_is_rejected() {
        let _guard = serial();
        let dir = tmp("notitle");
        init(&dir);
        let r = invoke("note.add", r#"{"body":"只有正文"}"#);
        assert_eq!(r["ok"], false);
        assert_eq!(r["error"]["code"], "BAD_PARAMS");
        plugin_dispose();
    }

    #[test]
    fn init_without_data_dir_fails_loudly() {
        let _guard = serial();
        // 空目录 = 宿主没给可用参数。**不许**回落成当前目录：那会在用户机器上
        // 建一个看不见的库，而且「碰巧能用」会掩盖宿主的参数错误。
        let empty = CString::new("").unwrap();
        let rc = plugin_init_v3(
            std::ptr::null_mut(),
            fake_host_call,
            empty.as_ptr(),
            std::ptr::null(),
        );
        assert_ne!(rc, 0, "没有数据目录时必须让宿主加载失败");
    }
}
