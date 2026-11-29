//! 把一次 `Invoke` 变成一次真实子进程调用。
//!
//! 这里是整个 MCP 里唯一碰进程的地方，也是「逐字节一致」的物理落点：
//! 我们只读子进程的 stdout，**不做任何解析、不重新序列化**。
//! 一旦在这里 `serde_json::from_str` 再 `to_string`，字段顺序、数字格式、
//! Unicode 转义都会变，`cmp` 立刻红——而那种红最难查，因为「看起来一样」。
//!
//! # 为什么不猜数据库路径
//!
//! CLI 的 `--db` 缺省是相对 cwd 的 `landc_note.json`。MCP server 的 cwd 由**客户端**
//! 决定（WorkBuddy / Claude Desktop / 编辑器各不一样），猜错的后果不是「打不开」，
//! 而是**在某个奇怪目录里新建一个空库**，然后 agent 认真地向用户报告「你的库是空的」。
//! 这种「成功但答错」比报错坏得多，所以 `LANDCNOTE_DB` 缺失时直接启动失败。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::tools::Invoke;

pub struct Config {
    exe: PathBuf,
    db: String,
    ticket: Option<String>,
    pubkey: Option<String>,
    /// 本次 server 以谁的名义操作（05 要素二的 `on_behalf_of` 入口）。
    /// 是**宿主的配置**，不是模型的参数 —— 模型不该能声明自己的身份。
    act_as: Option<String>,
}

impl Config {
    /// 三个来源：
    /// - `LANDCNOTE_CLI`：note-cli 可执行文件路径；默认取本程序同目录下的 `note-cli`
    ///   （构建产物天然满足，部署时把两个 exe 放一起即可）。
    /// - `LANDCNOTE_DB`：**必填**，理由见模块文档。
    /// - `LANDCNOTE_TICKET` + `LANDCNOTE_PUBKEY`：要么都给，要么都不给。
    ///   给一半就启动失败——「有票没公钥」在 CLI 侧是用法错误，在这里更该早死早说。
    ///   撤销表路径 **不由 MCP 管**：CLI 自己从 `LANDC_REVOCATIONS` 读，环境变量会继承。
    ///   MCP 连这个路径都不该知道。
    /// - `LANDCNOTE_ACT_AS`：可选，本次 server 代表谁。只配 `LANDCNOTE_TICKET` 用。
    ///   **刻意不做成 tool 参数**：身份是宿主的配置，模型不该能声明「我现在是谁」。
    ///   真要做成参数，模型一次 `--as` 就能把审计改写成别人。
    pub fn from_env() -> Result<Config, String> {
        let exe = match std::env::var("LANDCNOTE_CLI") {
            Ok(p) => PathBuf::from(p),
            Err(_) => {
                let here = std::env::current_exe()
                    .map_err(|e| format!("取不到自身路径：{e}"))?;
                let dir = here.parent().unwrap_or(Path::new("."));
                let name = if cfg!(windows) { "note-cli.exe" } else { "note-cli" };
                dir.join(name)
            }
        };

        let db = std::env::var("LANDCNOTE_DB").map_err(|_| {
            "必须设 LANDCNOTE_DB（绝对路径）。MCP server 的工作目录由客户端决定，\
             不猜路径：猜错会在某个奇怪目录里新建一个空库，然后 prompt 里报「你的库是空的」。"
                .to_string()
        })?;
        if db.trim().is_empty() {
            return Err("LANDCNOTE_DB 是空的".into());
        }

        let ticket = std::env::var("LANDCNOTE_TICKET").ok().filter(|s| !s.trim().is_empty());
        let pubkey = std::env::var("LANDCNOTE_PUBKEY").ok().filter(|s| !s.trim().is_empty());
        match (&ticket, &pubkey) {
            (Some(_), None) => return Err("给了 LANDCNOTE_TICKET 却没给 LANDCNOTE_PUBKEY（数据平面只持公钥）".into()),
            (None, Some(_)) => return Err("给了 LANDCNOTE_PUBKEY 却没给 LANDCNOTE_TICKET".into()),
            _ => {}
        }

        // 与 CLI 同一条规矩：`--as` 只能配票。这里早死，免得每条 tool 调用都返回
        // 一个 usage 错误，模型会把它读成「工具坏了」而不是「配置写错了」。
        let act_as = std::env::var("LANDCNOTE_ACT_AS").ok().filter(|s| !s.trim().is_empty());
        if act_as.is_some() && ticket.is_none() {
            return Err(
                "给了 LANDCNOTE_ACT_AS 却没给 LANDCNOTE_TICKET：不带票是本地全权身份，\
                 没有「代谁」这回事（身份来自票，不来自环境变量）"
                    .into(),
            );
        }

        Ok(Config { exe, db, ticket, pubkey, act_as })
    }

    /// 启动自检。**存在性检查放在启动时**而不是每次调用时：客户端在握手阶段就能看到
    /// 「server 起不来」，而不是等模型调了 tool 才发现路径写错。
    pub fn check(&self) -> Result<(), String> {
        if !self.exe.is_file() {
            return Err(format!(
                "找不到 note-cli：{}（用 LANDCNOTE_CLI 指定，或把两个 exe 放同一目录）",
                self.exe.display()
            ));
        }
        Ok(())
    }

    pub fn describe(&self) -> String {
        format!(
            "db={} ticket={} act_as={}",
            self.db,
            match self.ticket {
                Some(_) => "有（内容不打印）",
                None => "无（本地全权身份）",
            },
            self.act_as.as_deref().unwrap_or("（票声明的身份）"),
        )
    }
}

pub struct Run {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
    /// 本次调用给 CLI 的追踪号。MCP 日志与 CLI 的拒绝回执用**同一个值** ——
    /// 这就是「`request_id` 便于两端日志对齐」在 MCP 这一层的落点。
    pub request_id: String,
}

static RID_SEQ: AtomicU64 = AtomicU64::new(0);

/// MCP 是请求方，所以 id 由它给。
///
/// 三个成分缺一不可：微秒（时间）、本进程自增（同微秒内不撞）、pid（多个 MCP 实例
/// 并发时各自的 seq 都从 0 起 —— core 那边 id 撞车那次的教训，别重演一遍）。
fn next_request_id() -> String {
    let n = RID_SEQ.fetch_add(1, Ordering::Relaxed);
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or(0);
    format!("mcp-{micros:x}-{n:x}-{}", std::process::id())
}

pub fn run(cfg: &Config, inv: &Invoke) -> Result<Run, String> {
    let rid = next_request_id();
    let mut cmd = Command::new(&cfg.exe);
    // `--json` 恒定给：MCP 只要结构化那一份。`--db`/票也在前面，CLI 允许开关出现在任意位置。
    cmd.arg("--json").arg("--db").arg(&cfg.db).arg("--request-id").arg(&rid);
    if let (Some(t), Some(p)) = (&cfg.ticket, &cfg.pubkey) {
        cmd.arg("--ticket").arg(t).arg("--pubkey").arg(p);
    }
    if let Some(who) = &cfg.act_as {
        cmd.arg("--as").arg(who);
    }
    cmd.args(&inv.argv);

    cmd.stdin(if inv.stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("启动 note-cli 失败（{}）：{e}", cfg.exe.display()))?;

    if let Some(body) = &inv.stdin {
        let mut pipe = child.stdin.take().ok_or("拿不到子进程 stdin")?;
        pipe.write_all(body.as_bytes())
            .map_err(|e| format!("往 note-cli 的 stdin 写正文失败：{e}"))?;
        // drop 掉管道 = 送 EOF。CLI 的 `--body @-` 是读到 EOF 为止。
    }

    let out = child.wait_with_output().map_err(|e| format!("等 note-cli 结束失败：{e}"))?;
    let stdout = String::from_utf8(out.stdout)
        .map_err(|_| "note-cli 的 stdout 不是合法 UTF-8（--json 输出不该出现这种情况）".to_string())?;
    Ok(Run {
        stdout,
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        code: out.status.code().unwrap_or(-1),
        request_id: rid,
    })
}

/// CLI 的 `--json` 输出是「紧凑 JSON + 一个换行」。MCP 的 text 去掉**那一个**换行。
///
/// 这样两边都不需要额外约定：`jq -r` 取 text 时会自己补一个换行，
/// 结果与 CLI 的 stdout 逐字节相同，`cmp` 直接过。
/// （若原样带着换行，`jq -r` 会补成两个，比对就得先 `tr -d '\n'`——
/// 那就不是「逐字节」了，是「大致一样」。）
pub fn clip_trailing_newline(s: &str) -> &str {
    s.strip_suffix('\n').unwrap_or(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_exactly_one_newline() {
        assert_eq!(clip_trailing_newline("{\"ok\":true}\n"), "{\"ok\":true}");
        // 只去一个：文本内容自己的尾随换行（JSON 里是转义的 `\n`）不受影响
        assert_eq!(clip_trailing_newline("a\n\n"), "a\n");
        assert_eq!(clip_trailing_newline("no-newline"), "no-newline");
    }
}
