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
//! 宿主给的 `host_call`：**D145 起存储走它** —— `plugin_invoke` 时若 probe 成功
//!（真宿主，不是 embedded/standalone 的 stub），`NoteApi` 接上 `PluginHost`（HostIo），
//! `NoteCore::open_host` 用宿主的 `fs.read/write/stat` 读写 `notes/landc_note.json`。
//! 没有宿主（模块导出 / 测试 / embedded / standalone）仍走本地 fs。

use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// 模块导出面：给宿主以外的 Rust 程序 `use` 的 API（第三种产物的后半）。
/// 业务在 `api::NoteApi` 里，`plugin_invoke` 只是它的 C ABI 薄壳。
pub mod api;
use crate::api::NoteApi;

// 插件契约（C ABI 签名 / 缓冲区协议 / 信封 / 错误码）**只有一份**，在 Frame 的
// `kit-plugin`（D118）。这里以前手抄了一份 `HostCallFn` 和 `write_out` ——
// 那是「用户只写插件代码」跑不起来的地基问题：插件作者没有可依赖的契约，只能
// 反读宿主内部代码。现在插件与宿主 import 同一个 crate，抄错的风险随之消失。
use kit_plugin::abi::{write_out, HostCallFn, InvokeEnvelope};

/// 插件的运行参数。数据目录由宿主给（`plugin_init_v3` 的 `data_dir`），
/// **不自己猜路径** —— 猜出来的目录在桌面上「碰巧对」、在手机上一定错。
struct PluginCtx {
    data_dir: String,
    /// 宿主注入的配置（config.json）。以前这个参数被忽略，于是「设置」只存在于宿主，
    /// 插件行为不会随设置变化。D125 起接住它，`note.config` 返回给界面。
    config: serde_json::Value,
    /// 保留宿主给的 bridge：现在不用，但 `plugin_init_v3` 的契约要求接住它。
    /// 留成字段而不是丢弃，是为了将来真要反向调宿主时不用改 ABI 形状。
    bridge: (usize, HostCallFn),
}

/// D145：把 ABI 的 `HostCallFn`（C 函数指针）适配成 `core_note::HostIo`。
///
/// 协议与宿主 `host_call_trampoline` 一致：方法名 `ns.op` + 参数 JSON 进，
/// 信封 `{ok,data|error}` 出；缓冲区不够返回所需字节数（含 NUL），扩容重调一次。
struct PluginHost {
    ctx: usize,
    call: HostCallFn,
}

// `HostCallFn` 是 C 函数指针。这里按「宿主调用同步、单线程串行（同一把 CTX 锁内）」
// 的约定声明 Send/Sync。
unsafe impl Send for PluginHost {}
unsafe impl Sync for PluginHost {}

impl PluginHost {
    /// 宿主给的是**真** `host_call` 还是 stub（null / no-op —— 编译期内嵌与 standalone 都是 stub）？
    ///
    /// 探测用 always-allowed 的 `core.ping`：真宿主回 `{ok,data}`；stub 返回 0（空）→ 解析失败。
    /// 非真宿主时必须走本地 fs（D145），否则 embedded/standalone 两条路打不开库。
    fn probe(&self) -> bool {
        if self.call as usize == 0 {
            return false;
        }
        <Self as core_note::HostIo>::call(self, "core", "ping", &serde_json::Value::Null).is_ok()
    }
}

impl core_note::HostIo for PluginHost {
    fn call(
        &self,
        ns: &str,
        op: &str,
        params: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        let method = std::ffi::CString::new(format!("{ns}.{op}")).map_err(|e| e.to_string())?;
        let p = std::ffi::CString::new(params.to_string()).map_err(|e| e.to_string())?;
        let mut buf: Vec<u8> = vec![0u8; 4096];
        let r = unsafe {
            (self.call)(
                self.ctx as *mut c_void,
                method.as_ptr(),
                p.as_ptr(),
                buf.as_mut_ptr() as *mut c_char,
                buf.len(),
            )
        };
        let r = if r > buf.len() {
            if r > 64 * 1024 * 1024 {
                return Err(format!("host_call 结果过大（{r} 字节）"));
            }
            buf.resize(r, 0);
            let r2 = unsafe {
                (self.call)(
                    self.ctx as *mut c_void,
                    method.as_ptr(),
                    p.as_ptr(),
                    buf.as_mut_ptr() as *mut c_char,
                    buf.len(),
                )
            };
            if r2 > buf.len() {
                return Err("host_call 缓冲区二次不足".into());
            }
            r2
        } else {
            r
        };
        let end = if r > 0 && buf[r - 1] == 0 { r - 1 } else { r };
        let v: serde_json::Value = serde_json::from_slice(&buf[..end])
            .map_err(|e| format!("host_call 回的不是 JSON：{e}"))?;
        if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
            Ok(v.get("data").cloned().unwrap_or(serde_json::Value::Null))
        } else {
            let e = v.get("error").cloned().unwrap_or_default();
            Err(format!(
                "{}: {}",
                e.get("code").and_then(|x| x.as_str()).unwrap_or("ERROR"),
                e.get("message").and_then(|x| x.as_str()).unwrap_or("host_call 失败")
            ))
        }
    }
}

static CTX: Mutex<Option<PluginCtx>> = Mutex::new(None);

// ---------- MCP：把 note 工具交给 landc.mcp-manager（D165） ----------

/// Manager 的插件 id 与 note 端点 id。
///
/// 端点 = 客户端那边的一条 server 条目（隔离单元）；`/mcp/note` 只列 note 的工具。
/// `plugin.call` 的目标必须在 manifest 的 `permissions.plugin` 里声明
/// （`landc.mcp-manager`），否则宿主在闸门就拒掉。
const MCP_MANAGER_ID: &str = "landc.mcp-manager";
const MCP_ENDPOINT_ID: &str = "note";
const MCP_ENDPOINT_TITLE: &str = "LandcNote";

/// 本进程是否已成功向 manager 注册（成功后的快路径/状态标记）。
///
/// **不是**「不用再问 manager」的凭据（D167）：manager 的端点表只在内存里，
/// manager 单独被重载（详情页关→开、覆盖安装）时这张表会清空，而本进程这个标记
/// 仍是 true。所以每次 `plugin_invoke` 都先用幂等的 `mcp.endpoint.create` 探一次：
/// `created:false` = 端点还在（快路径，只多一次本地调用）；`created:true` = 首次
/// 或 manager 重载后重建，此时把全部工具重挂一遍。
///
/// 失败**不冒泡**：note 不靠 manager 才能用。manager 没安装/没加载/未授权时
/// 注册只是「还没做」，下一次 `plugin_invoke` 会再试一次；每次 `plugin_init_v3`
/// （重载）都会先清零。
static MCP_REGISTERED: AtomicBool = AtomicBool::new(false);

/// 失败日志只打一次，避免 manager 不在时每次 note 调用都刷一行（D167）。
static MCP_WARNED: AtomicBool = AtomicBool::new(false);

/// 从编译期嵌入的 `manifest.json` 的 `exports` 生成 MCP 工具定义。
///
/// 工具表**不另写一份**：exports 就是插件对外声明的方法表，抄一份迟早漂移。
/// `inputSchema` 统一 `{"type":"object"}`（exports 的 `params` 是人读的自由文本，
/// 不是 JSON Schema）；参数形状放进 description，客户端（LLM）看得见。
fn mcp_tool_defs() -> Result<Vec<serde_json::Value>, String> {
    let raw = include_str!("../manifest.json");
    let m: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("内嵌 manifest 不是合法 JSON：{e}"))?;
    let exports = m
        .get("exports")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "内嵌 manifest 缺 exports".to_string())?;
    let mut out = Vec::with_capacity(exports.len());
    for e in exports {
        let name = e
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "manifest.exports[*] 缺 name".to_string())?;
        let desc = e.get("description").and_then(|v| v.as_str()).unwrap_or("");
        let params = e.get("params").and_then(|v| v.as_str()).unwrap_or("");
        let description = if params.is_empty() || params == "无" {
            desc.to_string()
        } else {
            format!("{desc}（参数：{params}）")
        };
        out.push(serde_json::json!({
            "name": name,
            "description": description,
            "inputSchema": { "type": "object" },
        }));
    }
    Ok(out)
}

/// 经宿主的 `plugin.call` 调 `landc.mcp-manager` 的一个方法。
fn call_manager(
    ph: &PluginHost,
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    <PluginHost as core_note::HostIo>::call(
        ph,
        "plugin",
        "call",
        &serde_json::json!({
            "id": MCP_MANAGER_ID,
            "method": method,
            "params": params,
        }),
    )
}

/// 把全部 note 工具挂到已建好的端点（`mcp.tool.add` 同名是替换，重试幂等）。
fn add_all_tools(ph: &PluginHost) -> Result<usize, String> {
    let tools = mcp_tool_defs()?;
    for t in &tools {
        let name = t["name"].as_str().unwrap_or("");
        call_manager(
            ph,
            "mcp.tool.add",
            serde_json::json!({
                "endpoint": MCP_ENDPOINT_ID,
                "name": name,
                "description": t["description"],
                "inputSchema": t["inputSchema"],
                "target": "landc.note",
                "method": name,
            }),
        )?;
    }
    Ok(tools.len())
}

/// 每次 invoke 调一次：先幂等探 manager 的注册表，丢了就重挂全部工具（D167）。
fn maybe_register_mcp(ph: &PluginHost) {
    static LOCK: Mutex<()> = Mutex::new(());
    let _g = match LOCK.lock() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    match call_manager(
        ph,
        "mcp.endpoint.create",
        serde_json::json!({ "id": MCP_ENDPOINT_ID, "title": MCP_ENDPOINT_TITLE }),
    ) {
        Ok(v) => {
            let created = match v.get("created").and_then(|x| x.as_bool()) {
                Some(b) => b,
                None => {
                    MCP_REGISTERED.store(false, Ordering::SeqCst);
                    if !MCP_WARNED.swap(true, Ordering::SeqCst) {
                        eprintln!(
                            "[note] manager 的 mcp.endpoint.create 回复缺 created（布尔）；注册状态未知，后续重试"
                        );
                    }
                    return;
                }
            };
            MCP_WARNED.store(false, Ordering::SeqCst);
            if !created {
                // 端点还在：manager 的注册表没丢，不需要重发 31 次 tool.add。
                MCP_REGISTERED.store(true, Ordering::SeqCst);
                return;
            }
            // 首次注册，或 manager 重载后注册表被清空 → 把全部工具挂上。
            let was_registered = MCP_REGISTERED.swap(true, Ordering::SeqCst);
            match add_all_tools(ph) {
                Ok(n) => {
                    if was_registered {
                        eprintln!(
                            "[note] manager 注册表已重置，已重新向 {MCP_MANAGER_ID} 注册 MCP 端点 {MCP_ENDPOINT_ID}（{n} 个工具）"
                        );
                    } else {
                        eprintln!(
                            "[note] 已向 {MCP_MANAGER_ID} 注册 MCP 端点 {MCP_ENDPOINT_ID}（{n} 个工具）"
                        );
                    }
                }
                Err(e) => {
                    MCP_REGISTERED.store(false, Ordering::SeqCst);
                    if !MCP_WARNED.swap(true, Ordering::SeqCst) {
                        eprintln!(
                            "[note] MCP 工具注册未完成（{e}）；note 自身不受影响，后续会重试"
                        );
                    }
                }
            }
        }
        Err(e) => {
            let was = MCP_REGISTERED.swap(false, Ordering::SeqCst);
            // 不冒泡：manager 未安装/未加载/未授权时 note 仍要能用；下次调用或重载再试。
            if was || !MCP_WARNED.swap(true, Ordering::SeqCst) {
                if was {
                    eprintln!(
                        "[note] MCP 注册已失效（{e}）；note 自身不受影响，manager 恢复后会重新注册"
                    );
                } else {
                    eprintln!(
                        "[note] MCP 工具注册未完成（{e}）；note 自身不受影响，后续会重试"
                    );
                }
            }
        }
    }
}

/// 用契约里的信封构造成功/失败 JSON —— 形状由 `kit-plugin` 定义，插件不再手拼。
fn ok(data: serde_json::Value) -> String {
    serde_json::to_string(&InvokeEnvelope::ok(data)).unwrap_or_else(|_| "{}".to_string())
}

fn err(code: &str, message: impl AsRef<str>) -> String {
    serde_json::to_string(&InvokeEnvelope::err(code, message.as_ref()))
        .unwrap_or_else(|_| "{}".to_string())
}

pub extern "C" fn plugin_init_v3(
    ctx: *mut c_void,
    host_call: HostCallFn,
    data_dir: *const c_char,
    config_json: *const c_char,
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
    // 配置读不出来不该让插件装不上：空对象 = 全用默认值，设置页仍能显示并写入。
    let config = if config_json.is_null() {
        serde_json::Value::Object(Default::default())
    } else {
        let raw = unsafe { CStr::from_ptr(config_json) }
            .to_string_lossy()
            .into_owned();
        serde_json::from_str(&raw).unwrap_or_else(|_| serde_json::Value::Object(Default::default()))
    };
    if let Ok(mut g) = CTX.lock() {
        *g = Some(PluginCtx {
            data_dir: dir,
            config,
            bridge: (ctx as usize, host_call),
        });
    }
    // D165：加载即向 MCP 管理器注册（真宿主才调；stub / standalone 的 host_call 调不通）。
    // 注册失败不改变 init 结果：note 不依赖 manager 才能用。
    MCP_REGISTERED.store(false, Ordering::SeqCst);
    MCP_WARNED.store(false, Ordering::SeqCst);
    let ph = PluginHost { ctx: ctx as usize, call: host_call };
    if ph.probe() {
        maybe_register_mcp(&ph);
    }
    0
}

fn dispatch(method: &str, params: &str) -> String {
    // 这里只做 C ABI 侧的三件事：取数据目录、把参数从字符串解析成 JSON、把结果包成信封。
    // **业务全在 `api::NoteApi` 里** —— 那是同一份实现的第二个出口（模块导出），
    // 第三方 Rust 程序直接 `use note_plugin::api::NoteApi`，不必伪造 init、不必管缓冲区。
    let (dir, config, bridge) = match CTX.lock() {
        Ok(g) => match g.as_ref() {
            Some(c) => (c.data_dir.clone(), c.config.clone(), (c.bridge.0, c.bridge.1)),
            None => return err("NOT_INITIALIZED", "还没有 plugin_init_v3"),
        },
        Err(_) => return err("INTERNAL", "插件状态锁被污染"),
    };
    let params: serde_json::Value = match serde_json::from_str(if params.is_empty() { "null" } else { params }) {
        Ok(v) => v,
        Err(e) => return err("BAD_PARAMS", format!("参数不是合法 JSON：{e}")),
    };
    // 带上宿主注入的 config：`note.config` 要把它原样回给界面（D125）。
    // D145：存储走宿主的 host_call（fs.read/write/stat）—— 经 PluginHost 适配成 HostIo。
    // 先 probe：stub（embedded / standalone）或 null → 本地 fs，不然那两条路打不开库。
    let api = NoteApi::with_config(&dir, config);
    let ph = PluginHost { ctx: bridge.0, call: bridge.1 };
    let api = if ph.probe() {
        // D167：每次调用都幂等探一次 manager 的注册表 —— 端点还在只多一次本地调用，
        // manager 被单独重载过则在这里把 31 个工具重挂回去。
        maybe_register_mcp(&ph);
        api.with_host(std::sync::Arc::new(ph))
    } else {
        api
    };
    match api.call(method, &params) {
        Ok(v) => ok(v),
        Err(e) => err(e.code, e.message),
    }
}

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

pub extern "C" fn plugin_dispose() -> c_int {
    if let Ok(mut g) = CTX.lock() {
        *g = None;
    }
    0
}

// D160：dlopen 符号由 kit-plugin 的薄壳宏导出（默认开 `landc-c-export`）；
// 静态链进应用时 gen-embed 关闭它，避免多插件同名导出符号冲突。
kit_plugin::export_c_abi!();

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

    /// 测试用 mini 宿主的数据目录（fake_host_call 从它取路径）。
    static HOST_DIR: Mutex<Option<std::path::PathBuf>> = Mutex::new(None);

    /// 记录 fake 宿主收到的 `plugin.call`（manager 注册请求，含 id/method/params）。
    static MCP_CALLS: Mutex<Vec<serde_json::Value>> = Mutex::new(Vec::new());
    /// 模拟「manager 尚不可用」（未加载/未授权）：plugin.call 返回错误。
    static MCP_FAIL: AtomicBool = AtomicBool::new(false);
    /// 模拟 manager 注册表里 `note` 端点是否存在（manager 重载 = 置回 false）。
    static MCP_ENDPOINT_EXISTS: AtomicBool = AtomicBool::new(false);

    fn manifest_export_count() -> usize {
        let m: serde_json::Value =
            serde_json::from_str(include_str!("../manifest.json")).expect("manifest");
        m["exports"].as_array().expect("exports").len()
    }

    /// 以宿主的方式初始化：`data_dir` 一定是个存在的目录。
    fn init(dir: &std::path::Path) {
        *HOST_DIR.lock().unwrap() = Some(dir.to_path_buf());
        let c = CString::new(dir.to_string_lossy().as_bytes()).unwrap();
        let rc = plugin_init_v3(std::ptr::null_mut(), fake_host_call, c.as_ptr(), std::ptr::null());
        assert_eq!(rc, 0, "plugin_init_v3 应当成功");
    }

    /// D145 测试用 mini 宿主：按 `HOST_DIR` 在 std::fs 上应答 `fs.stat/read/write`，
    /// 形状与宿主 `host_call_trampoline` 一致（信封 `{ok,data|error}` + 缓冲区协议）。
    unsafe extern "C" fn fake_host_call(
        _ctx: *mut c_void,
        method: *const c_char,
        params: *const c_char,
        out: *mut c_char,
        out_len: usize,
    ) -> usize {
        let m = if method.is_null() { "" } else { CStr::from_ptr(method).to_str().unwrap_or("") };
        let p = if params.is_null() { "" } else { CStr::from_ptr(params).to_str().unwrap_or("") };
        let pv: serde_json::Value =
            serde_json::from_str(if p.is_empty() { "null" } else { p }).unwrap_or(serde_json::Value::Null);
        let (ns, op) = m.split_once('.').unwrap_or(("", m));
        let dir = HOST_DIR.lock().unwrap().clone().unwrap_or_default();
        let path_of = |v: &serde_json::Value| {
            dir.join(v.get("path").and_then(|x| x.as_str()).unwrap_or(""))
        };
        let res: Result<serde_json::Value, String> = match (ns, op) {
            ("core", "ping") => Ok(serde_json::json!({ "pong": true })),
            ("fs", "stat") => {
                let path = path_of(&pv);
                let meta = std::fs::metadata(&path);
                let mtime_ms = meta
                    .as_ref()
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64)
                    .unwrap_or(0);
                Ok(serde_json::json!({
                    "exists": meta.is_ok(),
                    "isFile": meta.as_ref().map(|m| m.is_file()).unwrap_or(false),
                    "isDir": meta.as_ref().map(|m| m.is_dir()).unwrap_or(false),
                    "size": meta.as_ref().map(|m| m.len()).unwrap_or(0),
                    "mtimeMs": mtime_ms,
                }))
            }
            ("fs", "read") => std::fs::read_to_string(path_of(&pv))
                .map(|t| serde_json::json!({ "text": t, "size": t.len() }))
                .map_err(|e| e.to_string()),
            // D148：core 的 host 模式写前要拿锁（fs.lock）/ 写完释放（fs.unlock）。
            // fake_host_call 原来没有这两条，D148 之后这组 ABI 测试全挂在
            // 「fake_host_call 未实现：("fs", "lock")」——补上同形应答。
            ("fs", "lock") => Ok(serde_json::json!({ "locked": true })),
            ("fs", "unlock") => Ok(serde_json::json!({ "unlocked": true })),
            ("plugin", "call") => {
                if MCP_FAIL.load(Ordering::SeqCst) {
                    Err("TARGET_NOT_LOADED: 目标插件 landc.mcp-manager 未加载".to_string())
                } else {
                    let method = pv.get("method").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let params = pv.get("params").cloned().unwrap_or(serde_json::Value::Null);
                    let id = pv.get("id").cloned().unwrap_or(serde_json::Value::Null);
                    MCP_CALLS.lock().unwrap().push(serde_json::json!({
                        "id": id,
                        "method": method,
                        "params": params,
                    }));
                    match method.as_str() {
                        "mcp.endpoint.create" => {
                            let created = !MCP_ENDPOINT_EXISTS.swap(true, Ordering::SeqCst);
                            Ok(serde_json::json!({
                                "id": params.get("id").cloned().unwrap_or(serde_json::Value::Null),
                                "title": params.get("title").cloned().unwrap_or(serde_json::Value::Null),
                                "created": created,
                            }))
                        }
                        "mcp.tool.add" => Ok(serde_json::json!({
                            "endpoint": params.get("endpoint").cloned().unwrap_or(serde_json::Value::Null),
                            "name": params.get("name").cloned().unwrap_or(serde_json::Value::Null),
                            "replaced": false,
                        })),
                        _ => Ok(serde_json::json!({ "registered": true })),
                    }
                }
            }
            ("fs", "write") => {
                let path = path_of(&pv);
                let text = pv.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string();
                (|| -> Result<(), String> {
                    if let Some(parent) = path.parent() {
                        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    // 与宿主 hostcall 的原子写同语义（tmp + rename）；这里不 fsync。
                    let mut tmp = path.as_os_str().to_os_string();
                    tmp.push(".tmp");
                    let tmp = std::path::PathBuf::from(tmp);
                    std::fs::write(&tmp, text.as_bytes()).map_err(|e| e.to_string())?;
                    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
                })()
                .map(|_| serde_json::json!({ "written": true, "size": text.len() }))
            }
            other => Err(format!("fake_host_call 未实现：{other:?}")),
        };
        let env = match res {
            Ok(d) => serde_json::json!({ "ok": true, "data": d }),
            Err(e) => serde_json::json!({ "ok": false, "error": { "code": "ERR", "message": e } }),
        };
        let bytes = env.to_string().into_bytes();
        let needed = bytes.len() + 1;
        if out.is_null() || out_len < needed {
            return needed;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), out as *mut u8, bytes.len());
        *out.add(bytes.len()) = 0;
        needed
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

        println!(
            "manifest 声明的 {} 个方法都在（D147：requires 票要求已删）：{checked:?}",
            checked.len()
        );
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

    /// D165：加载即向 `landc.mcp-manager` 注册端点 `note` 与**全部** manifest 工具。
    ///
    /// 判据：调用序列 = 1 次 `mcp.endpoint.create` + 每个 export 恰好 1 次
    /// `mcp.tool.add`（同序、target=landc.note、method==工具名、带 description/schema）。
    /// 只验「调用数 > 0」的话，漏注册一半工具也能过。
    #[test]
    fn init_registers_all_manifest_tools_to_mcp_manager() {
        let _guard = serial();
        let dir = tmp("mcp_register");
        MCP_FAIL.store(false, Ordering::SeqCst);
        MCP_ENDPOINT_EXISTS.store(false, Ordering::SeqCst);
        MCP_CALLS.lock().unwrap().clear();
        init(&dir);

        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../manifest.json")).expect("manifest");
        let exports: Vec<String> = manifest["exports"]
            .as_array()
            .expect("exports")
            .iter()
            .map(|e| e["name"].as_str().unwrap_or("").to_string())
            .collect();

        let calls = MCP_CALLS.lock().unwrap().clone();
        assert_eq!(calls.len(), 1 + exports.len(), "create + 每个 export 一个 tool.add：{}", calls.len());
        assert_eq!(calls[0]["id"], "landc.mcp-manager");
        assert_eq!(calls[0]["method"], "mcp.endpoint.create");
        assert_eq!(calls[0]["params"]["id"], "note");

        let mut registered = Vec::new();
        for c in &calls[1..] {
            assert_eq!(c["id"], "landc.mcp-manager");
            assert_eq!(c["method"], "mcp.tool.add", "顺序错/少了 create？{c}");
            let p = &c["params"];
            assert_eq!(p["endpoint"], "note");
            assert_eq!(p["target"], "landc.note", "转发目标必须是 note 自己");
            let name = p["name"].as_str().unwrap_or("");
            assert_eq!(p["method"], name, "method 必须与工具名一致：{c}");
            assert!(!p["description"].as_str().unwrap_or("").is_empty(), "工具要有描述：{c}");
            assert_eq!(p["inputSchema"]["type"], "object");
            registered.push(name.to_string());
        }
        assert_eq!(registered, exports, "注册的工具必须与 manifest exports 一一对应且同序");
        plugin_dispose();
    }

    /// D165：manager 尚不可用（未加载/未授权）时，注册失败**不得**拖垮 note；
    /// manager 后来可用时，下一次 `plugin_invoke` 补注册，成功之后不再重复发。
    #[test]
    fn registration_failure_does_not_break_note_and_retries_later() {
        let _guard = serial();
        let dir = tmp("mcp_retry");
        MCP_FAIL.store(true, Ordering::SeqCst);
        MCP_ENDPOINT_EXISTS.store(false, Ordering::SeqCst);
        MCP_CALLS.lock().unwrap().clear();
        init(&dir); // init 必须仍然成功（rc=0），只是没注册上

        // note 自身照常工作：写一条、读数量
        let w = invoke("note.add", r#"{"title":"没 manager 也能写"}"#);
        assert_eq!(w["ok"], true, "manager 不可用不应影响 note：{w}");
        let c = invoke("note.count", "null");
        assert_eq!(c["data"]["documents"], 1);
        assert_eq!(MCP_CALLS.lock().unwrap().len(), 0, "失败的注册不算成功的调用记录");

        // manager 后来可用 → 下一次调用补注册
        MCP_FAIL.store(false, Ordering::SeqCst);
        let c = invoke("note.count", "null");
        assert_eq!(c["ok"], true);
        let n = MCP_CALLS.lock().unwrap().len();
        assert_eq!(n, 1 + manifest_export_count(), "应补发 create + 全部 tool.add：{n}");

        // D167：之后每次调用只做一次幂等探活（endpoint.create），不再重发 tool.add
        invoke("note.count", "null");
        invoke("note.list", "null");
        let calls = MCP_CALLS.lock().unwrap().clone();
        assert_eq!(calls.len(), n + 2, "每次调用一次探活：{}", calls.len());
        for c in &calls[n..] {
            assert_eq!(c["method"], "mcp.endpoint.create", "成功后不该再重发 tool.add：{c}");
            assert_eq!(c["params"]["id"], "note");
        }
        let tool_adds = calls.iter().filter(|c| c["method"] == "mcp.tool.add").count();
        assert_eq!(tool_adds, manifest_export_count(), "tool.add 只在补注册时发一遍");
        plugin_dispose();
    }

    /// D167：manager 在同一宿主进程里被重载（端点表清空）而 note 未重载时，
    /// note 的下一次调用必须发现 `created:true` 并把全部工具重挂回去 ——
    /// 只靠本地 `MCP_REGISTERED=true` 判断会永远不重挂（D165 推翻条件 3）。
    #[test]
    fn manager_reload_losing_endpoint_is_re_registered_on_next_invoke() {
        let _guard = serial();
        let dir = tmp("mcp_reload");
        MCP_FAIL.store(false, Ordering::SeqCst);
        MCP_ENDPOINT_EXISTS.store(false, Ordering::SeqCst);
        MCP_CALLS.lock().unwrap().clear();
        init(&dir);
        let n = manifest_export_count();
        assert_eq!(
            MCP_CALLS.lock().unwrap().len(),
            1 + n,
            "init 应发 create + 全部 tool.add"
        );

        // 模拟 manager 单独重载：注册表清空，note 进程状态不变（MCP_REGISTERED 仍是 true）
        MCP_ENDPOINT_EXISTS.store(false, Ordering::SeqCst);
        MCP_CALLS.lock().unwrap().clear();
        let c = invoke("note.count", "null");
        assert_eq!(c["ok"], true, "重挂不应影响 note 自身：{c}");
        let calls = MCP_CALLS.lock().unwrap().clone();
        assert_eq!(calls.len(), 1 + n, "下一次调用应重挂全部工具：{}", calls.len());
        assert_eq!(calls[0]["method"], "mcp.endpoint.create");
        for c in &calls[1..] {
            assert_eq!(c["method"], "mcp.tool.add", "{c}");
            assert_eq!(c["params"]["endpoint"], "note");
            assert_eq!(c["params"]["target"], "landc.note");
        }
        assert_eq!(
            calls[1..].iter().map(|c| c["params"]["name"].clone()).collect::<Vec<_>>().len(),
            n,
            "工具数必须与 manifest exports 一致"
        );

        // 重挂成功后回到快路径：只探活一次、不再发 tool.add
        MCP_CALLS.lock().unwrap().clear();
        invoke("note.count", "null");
        let calls = MCP_CALLS.lock().unwrap().clone();
        assert_eq!(calls.len(), 1, "已重挂后只应有一次探活：{calls:?}");
        assert_eq!(calls[0]["method"], "mcp.endpoint.create");
        plugin_dispose();
    }

    /// C ABI 与模块导出是**同一份实现的两种出口**，不只是「都能跑」。
    ///
    /// 判据是双向可见：API 写的，ABI 读得到；ABI 写的，API 读得到。
    /// 只验一个方向的话，「两个出口各开各的库」也能过 —— 那正好是本节要防的事。
    #[test]
    fn api_and_abi_share_the_same_store() {
        let _guard = serial();
        let dir = tmp("twoexits");
        init(&dir);

        // ABI 先写一条，模块 API 必须看得见（同一个库、同一套归属规则）
        let via_abi = invoke("note.add", r#"{"title":"ABI 写的一条","body":"正文"}"#);
        assert_eq!(via_abi["ok"], true, "ABI 写入应当成功：{via_abi}");

        let api = crate::api::NoteApi::new(&dir);
        let seen = api.list().expect("模块 API 应当能读");
        let titles: Vec<&str> = seen["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|i| i["title"].as_str().unwrap_or(""))
            .collect();
        assert!(
            titles.contains(&"ABI 写的一条"),
            "模块 API 读不到 ABI 写的那条，说明两个出口不是同一个库：{titles:?}"
        );

        // 反向：API 写的，ABI 必须读得到
        api.add("模块 API 写的一条", "正文").expect("API 写入应当成功");
        let listed = invoke("note.list", "null");
        let count = listed["data"]["items"].as_array().map(|a| a.len()).unwrap_or(0);
        assert_eq!(count, 2, "ABI 这边应当看到两条（API 写的也算）：{listed}");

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

    /// note.list 的三个范围：无参全量（**含文件夹里**）、按笔记本、按文件夹。
    ///
    /// 原来无参只列根级（`documents_in_folder(nb, None)`）—— 一有文件夹，
    /// 里面的笔记在界面上永远看不到，而 core 里明明存着。
    #[test]
    fn list_scope_includes_folder_docs_and_filters() {
        let _g = serial();
        let dir = tmp("list_scope");
        init(&dir);

        let (nb1, nb2, folder);
        // 注意路径：NoteApi 打开的是 `dir/notes/landc_note.json`，不是 dir/note.json ——
        // 造到另一个文件里，接口那边读出来当然是空集。
        let db = dir.join("notes").join("landc_note.json");
        std::fs::create_dir_all(db.parent().unwrap()).unwrap();
        {
            let mut core = core_note::NoteCore::open(&db).expect("open");
            let ctx = core_note::AuthContext::local();
            let n1 = core.write_as(&ctx).create_notebook("工作".into(), None).expect("nb1");
            let n2 = core.write_as(&ctx).create_notebook("生活".into(), None).expect("nb2");
            let f = core.write_as(&ctx).create_folder(&n1.id, "项目A".into(), None).expect("folder");
            core.write_as(&ctx).create_document(&n1.id, "根级".into(), "".into(), None).expect("d1");
            core.write_as(&ctx).create_document(&n1.id, "文件夹里的".into(), "".into(), Some(f.id.clone())).expect("d2");
            core.write_as(&ctx).create_document(&n2.id, "另一本".into(), "".into(), None).expect("d3");
            nb1 = n1.id;
            nb2 = n2.id;
            folder = f.id;
        }

        // 无参 = 全部：三篇都在（含文件夹里的那篇 —— 这是修掉的 bug）
        let all = invoke("note.list", "null");
        let items = all["data"]["items"].as_array().expect("items");
        assert_eq!(items.len(), 3, "无参必须列全，含文件夹里的：{all}");

        // 按笔记本：只该本两篇
        let by_nb = invoke("note.list", &serde_json::json!({ "notebookId": nb1 }).to_string());
        let items = by_nb["data"]["items"].as_array().expect("items");
        assert_eq!(items.len(), 2, "nb1 应有两篇：{by_nb}");
        assert!(items.iter().all(|d| d["notebookId"] == nb1), "只能是 nb1 的");

        // 按文件夹：只该文件夹里一篇
        let by_folder = invoke(
            "note.list",
            &serde_json::json!({ "notebookId": nb1, "folderId": folder }).to_string(),
        );
        let items = by_folder["data"]["items"].as_array().expect("items");
        assert_eq!(items.len(), 1, "文件夹里只有一篇：{by_folder}");
        assert_eq!(items[0]["title"], "文件夹里的");

        // 另一本只一篇
        let nb2_list = invoke("note.list", &serde_json::json!({ "notebookId": nb2 }).to_string());
        assert_eq!(nb2_list["data"]["items"].as_array().unwrap().len(), 1);
    }

    /// 建笔记本 / 建文件夹（D133）：core 有、插件原本没暴露 → 用户建不了。
    ///
    /// 走 ABI 而不是直接调 core：要验「插件真的把这两个方法接出来了」，
    /// 并且建完的东西在 **note.notebooks / note.folders** 里真能读到。
    #[test]
    fn notebook_and_folder_add_then_visible() {
        let _g = serial();
        let dir = tmp("nb_folder_add");
        init(&dir);

        // 新建笔记本 → note.notebooks 里见
        let created = invoke("note.notebook.add", r#"{"name":"新的本"}"#);
        assert_eq!(created["ok"], true, "note.notebook.add 应当成功：{created}");
        let nb_id = created["data"]["id"].as_str().expect("要回 id").to_string();
        assert_eq!(created["data"]["name"], "新的本");

        let nbs = invoke("note.notebooks", "null");
        let found = nbs["data"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == nb_id);
        assert!(found.is_some(), "note.notebooks 里应能看到刚建的本：{nbs}");

        // 空的 name 要拒（不是建一个没名字的本）
        let bad = invoke("note.notebook.add", r#"{"name":"  "}"#);
        assert_eq!(bad["ok"], false);
        assert_eq!(bad["error"]["code"], "BAD_PARAMS");

        // 在这个本下建文件夹 → note.folders 里见
        let f = invoke(
            "note.folder.add",
            &serde_json::json!({ "notebookId": nb_id, "name": "子文件夹" }).to_string(),
        );
        assert_eq!(f["ok"], true, "note.folder.add 应当成功：{f}");
        assert_eq!(f["data"]["parentId"], serde_json::Value::Null, "顶层缺省");

        let fs = invoke(
            "note.folders",
            &serde_json::json!({ "notebookId": nb_id }).to_string(),
        );
        let items = fs["data"]["items"].as_array().unwrap();
        assert!(
            items.iter().any(|x| x["name"] == "子文件夹"),
            "note.folders 里应有刚建的：{fs}"
        );
    }

    /// 改名与删除，以及**两种删除口径**（D134）。
    ///
    /// `folder.rm` 默认 non-recursive：文件夹没了但**内容不丢**（提升到顶层）；
    /// `notebook.rm` 是级联删（core 的 delete_notebook 会把 folders/documents 全清）。
    /// 这两条口径如果写反，界面上的「删除」就是用户以为只是删文件夹、实际删了笔记。
    #[test]
    fn rename_and_rm_notebook_and_folder_semantics() {
        let _g = serial();
        let dir = tmp("rename_rm");
        init(&dir);

        let db = dir.join("notes").join("landc_note.json");
        std::fs::create_dir_all(db.parent().unwrap()).unwrap();
        let (nb, folder);
        {
            let mut core = core_note::NoteCore::open(&db).expect("open");
            let ctx = core_note::AuthContext::local();
            let n = core.write_as(&ctx).create_notebook("旧本".into(), None).unwrap();
            let f = core.write_as(&ctx).create_folder(&n.id, "旧夹".into(), None).unwrap();
            core.write_as(&ctx)
                .create_document(&n.id, "夹里篇".into(), "".into(), Some(f.id.clone()))
                .unwrap();
            nb = n.id;
            folder = f.id;
        }

        // 改名：笔记本、文件夹
        let r = invoke(
            "note.notebook.rename",
            &serde_json::json!({ "id": nb, "name": "新本" }).to_string(),
        );
        assert_eq!(r["ok"], true, "notebook.rename: {r}");
        let nbs = invoke("note.notebooks", "null");
        assert!(
            nbs["data"]["items"].as_array().unwrap().iter().any(|n| n["id"] == nb && n["name"] == "新本"),
            "改名后 note.notebooks 里应是新名：{nbs}"
        );

        let r = invoke(
            "note.folder.rename",
            &serde_json::json!({ "id": folder, "name": "新夹" }).to_string(),
        );
        assert_eq!(r["ok"], true, "folder.rename: {r}");
        let fs = invoke("note.folders", &serde_json::json!({ "notebookId": nb }).to_string());
        assert!(
            fs["data"]["items"].as_array().unwrap().iter().any(|f| f["id"] == folder && f["name"] == "新夹"),
            "改名后 note.folders 里应是新名：{fs}"
        );

        // folder.rm 默认 non-recursive：文件夹没了、文档还在
        let r = invoke("note.folder.rm", &serde_json::json!({ "id": folder }).to_string());
        assert_eq!(r["ok"], true, "folder.rm: {r}");
        assert_eq!(r["data"]["recursive"], false, "默认必须不是递归删");
        let fs = invoke("note.folders", &serde_json::json!({ "notebookId": nb }).to_string());
        assert!(fs["data"]["items"].as_array().unwrap().is_empty(), "文件夹应没了：{fs}");
        let list = invoke("note.list", &serde_json::json!({ "notebookId": nb }).to_string());
        assert_eq!(
            list["data"]["items"].as_array().unwrap().len(),
            1,
            "删文件夹默认不能带走笔记：{list}"
        );

        // notebook.rm 级联：笔记跟着没了（界面的确认文案必须说清这一点）
        let r = invoke("note.notebook.rm", &serde_json::json!({ "id": nb }).to_string());
        assert_eq!(r["ok"], true, "notebook.rm: {r}");
        let all = invoke("note.list", "null");
        assert!(
            all["data"]["items"].as_array().unwrap().is_empty(),
            "删笔记本应级联清掉里面的笔记：{all}"
        );
    }

    /// 收藏 / 最近 / 统计（D135）。核心是 toggle 的语义：切一次是收、再切一次是取。
    #[test]
    fn favorites_recent_stats_and_toggle() {
        let _g = serial();
        let dir = tmp("fav_recent_stats");
        init(&dir);

        let a = invoke("note.add", r#"{"title":"第一篇","body":"x"}"#);
        assert_eq!(a["ok"], true);
        let _b = invoke("note.add", r#"{"title":"第二篇","body":"y"}"#);
        assert_eq!(_b["ok"], true);
        let id1 = a["data"]["id"].as_str().unwrap().to_string();

        assert_eq!(
            invoke("note.favorites", "null")["data"]["items"].as_array().unwrap().len(),
            0,
            "初始无收藏"
        );

        // toggle → 收藏；再 toggle → 取消
        let t = invoke("note.favorite.toggle", &serde_json::json!({ "id": id1 }).to_string());
        assert_eq!(t["ok"], true, "toggle: {t}");
        assert_eq!(t["data"]["favorite"], true);
        let favs = invoke("note.favorites", "null");
        assert_eq!(favs["data"]["items"].as_array().unwrap().len(), 1);
        assert_eq!(favs["data"]["items"][0]["id"], id1);

        let t2 = invoke("note.favorite.toggle", &serde_json::json!({ "id": id1 }).to_string());
        assert_eq!(t2["data"]["favorite"], false, "再切应取消");
        assert_eq!(
            invoke("note.favorites", "null")["data"]["items"].as_array().unwrap().len(),
            0
        );

        // recent：limit 生效
        let rec = invoke("note.recent", r#"{"limit":1}"#);
        assert_eq!(rec["data"]["items"].as_array().unwrap().len(), 1, "limit=1 应只回一条：{rec}");

        // stats：两篇文档
        let st = invoke("note.stats", "null");
        assert_eq!(st["data"]["documents"], 2, "stats 应报 2 篇：{st}");
        assert!(st["data"]["notebooks"].as_u64().unwrap() >= 1, "至少有默认笔记本");
    }

    /// 移动文档（D136）：进文件夹 / 回根 / 跨本文件夹被拒。
    #[test]
    fn move_document_to_folder_and_back() {
        let _g = serial();
        let dir = tmp("move_doc");
        init(&dir);

        let db = dir.join("notes").join("landc_note.json");
        std::fs::create_dir_all(db.parent().unwrap()).unwrap();
        let (nb_a, fa, fb, doc_id);
        {
            let mut core = core_note::NoteCore::open(&db).unwrap();
            let ctx = core_note::AuthContext::local();
            let a = core.write_as(&ctx).create_notebook("A".into(), None).unwrap();
            let b = core.write_as(&ctx).create_notebook("B".into(), None).unwrap();
            let f_a = core.write_as(&ctx).create_folder(&a.id, "A夹".into(), None).unwrap();
            let f_b = core.write_as(&ctx).create_folder(&b.id, "B夹".into(), None).unwrap();
            let d = core
                .write_as(&ctx)
                .create_document(&a.id, "要移动的".into(), "".into(), None)
                .unwrap();
            nb_a = a.id;
            fa = f_a.id;
            fb = f_b.id;
            doc_id = d.id;
        }

        // 进文件夹
        let r = invoke(
            "note.move",
            &serde_json::json!({ "id": doc_id, "folderId": fa }).to_string(),
        );
        assert_eq!(r["ok"], true, "move 进夹: {r}");
        assert_eq!(r["data"]["folderId"], fa);
        let in_f = invoke(
            "note.list",
            &serde_json::json!({ "notebookId": nb_a, "folderId": fa }).to_string(),
        );
        assert_eq!(
            in_f["data"]["items"].as_array().unwrap().len(),
            1,
            "移动后夹里应有：{in_f}"
        );

        // 回根（folderId 缺省）
        let r = invoke("note.move", &serde_json::json!({ "id": doc_id }).to_string());
        assert_eq!(r["ok"], true, "move 回根: {r}");
        let in_f = invoke(
            "note.list",
            &serde_json::json!({ "notebookId": nb_a, "folderId": fa }).to_string(),
        );
        assert_eq!(
            in_f["data"]["items"].as_array().unwrap().len(),
            0,
            "回根后夹里不该有：{in_f}"
        );
        let all = invoke("note.list", &serde_json::json!({ "notebookId": nb_a }).to_string());
        assert_eq!(
            all["data"]["items"].as_array().unwrap().len(),
            1,
            "全量仍能看到（没丢）：{all}"
        );

        // 跨本文件夹：core 拒（Invalid），插件包成 WRITE_FAILED
        let r = invoke(
            "note.move",
            &serde_json::json!({ "id": doc_id, "folderId": fb }).to_string(),
        );
        assert_eq!(r["ok"], false, "跨本移动必须拒：{r}");
    }

    /// 任务清单多本（D138）：建清单 → 各加任务 → 按清单过滤 → 改名 → 删清单级联。
    #[test]
    fn task_lists_are_separate_and_rm_cascades() {
        let _g = serial();
        let dir = tmp("tasklists");
        init(&dir);

        let ls = invoke("note.tasklists", "null");
        let items = ls["data"]["items"].as_array().unwrap();
        assert!(!items.is_empty(), "至少有默认清单：{ls}");
        let default_id = items[0]["id"].as_str().unwrap().to_string();

        let r = invoke("note.tasklist.add", r#"{"name":"工作"}"#);
        assert_eq!(r["ok"], true, "tasklist.add: {r}");
        let work = r["data"]["id"].as_str().unwrap().to_string();

        let t1 = invoke(
            "note.task.add",
            &serde_json::json!({ "title": "默认的事", "listId": default_id }).to_string(),
        );
        assert_eq!(t1["ok"], true);
        let t2 = invoke(
            "note.task.add",
            &serde_json::json!({ "title": "工作的事", "listId": work }).to_string(),
        );
        assert_eq!(t2["ok"], true);

        // 按清单过滤
        let d_tasks = invoke(
            "note.tasks",
            &serde_json::json!({ "listId": default_id }).to_string(),
        );
        assert_eq!(
            d_tasks["data"]["items"].as_array().unwrap().len(),
            1,
            "默认清单 1 条：{d_tasks}"
        );
        let w_tasks = invoke("note.tasks", &serde_json::json!({ "listId": work }).to_string());
        assert_eq!(
            w_tasks["data"]["items"].as_array().unwrap().len(),
            1,
            "工作清单 1 条：{w_tasks}"
        );
        assert_eq!(w_tasks["data"]["items"][0]["title"], "工作的事");

        // 不传 listId = 全部（向后兼容）
        let all = invoke("note.tasks", "null");
        assert_eq!(
            all["data"]["items"].as_array().unwrap().len(),
            2,
            "不过滤应 2 条：{all}"
        );

        // 改名
        let r = invoke(
            "note.tasklist.rename",
            &serde_json::json!({ "id": work, "name": "工作二" }).to_string(),
        );
        assert_eq!(r["ok"], true, "tasklist.rename: {r}");
        let ls = invoke("note.tasklists", "null");
        assert!(
            ls["data"]["items"].as_array().unwrap().iter().any(|l| l["id"] == work && l["name"] == "工作二"),
            "改名后列表里应是新名：{ls}"
        );

        // 删清单 → 级联删它下面的任务
        let r = invoke("note.tasklist.rm", &serde_json::json!({ "id": work }).to_string());
        assert_eq!(r["ok"], true, "tasklist.rm: {r}");
        let all = invoke("note.tasks", "null");
        assert_eq!(
            all["data"]["items"].as_array().unwrap().len(),
            1,
            "删清单应级联清任务：{all}"
        );
    }

    /// D139：动态选项数据源 + defaultNotebook 设置真的改变 note.add 的去处。
    #[test]
    fn notebook_options_and_default_notebook_setting() {
        let _g = serial();
        let dir = tmp("nb_options");
        init(&dir);

        let db = dir.join("notes").join("landc_note.json");
        std::fs::create_dir_all(db.parent().unwrap()).unwrap();
        let second;
        {
            let mut core = core_note::NoteCore::open(&db).unwrap();
            let ctx = core_note::AuthContext::local();
            let n = core.write_as(&ctx).create_notebook("工作".into(), None).unwrap();
            second = n.id;
        }

        // 选项形状：value=id, label=name
        let opts = invoke("note.notebook.options", "null");
        let items = opts["data"]["items"].as_array().unwrap();
        assert!(items.len() >= 2, "选项应含所有本：{opts}");
        assert!(
            items.iter().any(|it| it["value"] == second && it["label"] == "工作"),
            "选项里应有工作本：{opts}"
        );

        // defaultNotebook 生效：新建的笔记进「工作」
        let api = crate::api::NoteApi::with_config(
            &dir,
            serde_json::json!({ "defaultNotebook": second }),
        );
        let r = api
            .call("note.add", &serde_json::json!({ "title": "设置生效的结果", "body": "" }))
            .expect("add");
        let id = r["id"].as_str().expect("id").to_string();
        let got = invoke("note.get", &serde_json::json!({ "id": id }).to_string());
        assert_eq!(
            got["data"]["notebookId"], second,
            "应进 defaultNotebook 指定的本：{got}"
        );

        // 没设 → 第一个（旧行为）
        let api2 = crate::api::NoteApi::with_config(&dir, serde_json::json!({}));
        let r2 = api2
            .call("note.add", &serde_json::json!({ "title": "没设", "body": "" }))
            .expect("add2");
        let id2 = r2["id"].as_str().unwrap().to_string();
        let got2 = invoke("note.get", &serde_json::json!({ "id": id2 }).to_string());
        assert_ne!(
            got2["data"]["notebookId"], second,
            "没设不该进第二个本：{got2}"
        );
    }
}