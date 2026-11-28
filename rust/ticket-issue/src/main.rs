//! 控制平面 v1 的最小替身：签票、撤票。
//!
//! # 为什么这个东西不在 `core-note` 里
//!
//! `05-protocol-v1.md` 要素一：数据平面**只持公钥**。如果签发代码和验签代码住在
//! 同一个 crate，只要宿主链得动，「数据平面不做授权判断」这条边界就从后门破了
//! —— 这与 05 拒绝 HMAC 是同一条理由。所以：签发在这里，验签在 `core-note`。
//!
//! # 它不是什么
//!
//! 不是控制平面的最终形态。这里没有用户库、没有登录、没有撤销推送、没有审计落库。
//! 它只是让「票」这件事在阶跃 1 就能被演示和被测试：
//!
//! ```text
//! ticket-issue keygen --out ticket.key
//! ticket-issue issue --key ticket.key --subject u-1 --cap "task:read,write" --ttl 3600
//! ticket-issue revoke --file revocations.txt --nonce <票里的 nonce>
//! ```

use std::process::ExitCode;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey};
use core_note::ticket::{
    parse_relative, Action, Capability, Constraints, RelativeTime, Resource, Subject, SubjectKind,
    Ticket,
};

const EXIT_OK: u8 = 0;
const EXIT_ERR: u8 = 1;
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        eprintln!("{}", usage());
        return ExitCode::from(EXIT_USAGE);
    };
    let tail = &args[1..];

    let result = match cmd {
        "keygen" => keygen(tail),
        "issue" => issue(tail),
        "revoke" => revoke(tail),
        "-h" | "--help" | "help" => {
            println!("{}", usage());
            Ok(())
        }
        other => Err(Fail::Usage(format!("未知子命令：{other}"))),
    };

    match result {
        Ok(()) => ExitCode::from(EXIT_OK),
        Err(Fail::Usage(m)) => {
            eprintln!("{m}");
            eprintln!("{}", usage());
            ExitCode::from(EXIT_USAGE)
        }
        Err(Fail::Err(m)) => {
            eprintln!("{m}");
            ExitCode::from(EXIT_ERR)
        }
    }
}

enum Fail {
    Usage(String),
    Err(String),
}

fn usage() -> &'static str {
    "用法:
  ticket-issue keygen --out <私钥文件>
  ticket-issue issue  --key <私钥文件> --subject <id> [--kind user|agent|system]
                      [--on-behalf-of <id>] --cap <资源:动作[,动作]>...
                      [--ttl <秒>] [--nonce <串>]
  ticket-issue revoke --file <撤销表> --nonce <串>

--cap 语法:
  task:read,write,delete          资源 + 动作（动作闭合：read|write|delete）
  note:read?created_after=-30d    带约束（只允许 read，见协议规则 2）
  资源闭合：note|notebook|folder|task|task_list

输出:
  keygen  私钥写文件（hex），公钥打到 stdout（64 个 hex 字符）
  issue   票打到 stdout，形如 base64url(payload).base64url(sig)
  revoke  追加一行到撤销表（文件不存在则创建）"
}

// ---------------- keygen ----------------

fn keygen(args: &[String]) -> Result<(), Fail> {
    let out = opt(args, "--out")?.ok_or_else(|| Fail::Usage("keygen 需要 --out".into()))?;
    let mut seed = [0u8; 32];
    getrandom::getrandom(&mut seed)
        .map_err(|e| Fail::Err(format!("取随机数失败（不能拿时间戳凑合）：{e}")))?;
    let key = SigningKey::from_bytes(&seed);

    std::fs::write(&out, format!("{}\n", hex(&seed)))
        .map_err(|e| Fail::Err(format!("写私钥到 {out} 失败：{e}")))?;
    println!("{}", hex(key.verifying_key().as_bytes()));
    eprintln!(
        "私钥已写入 {out}（32 字节 hex）。这个文件等价于签发权，别提交进 git。\n\
         公钥在上面 —— 数据平面只该拿到它。"
    );
    Ok(())
}

// ---------------- issue ----------------

fn issue(args: &[String]) -> Result<(), Fail> {
    let key_path = opt(args, "--key")?.ok_or_else(|| Fail::Usage("issue 需要 --key".into()))?;
    let subject_id =
        opt(args, "--subject")?.ok_or_else(|| Fail::Usage("issue 需要 --subject".into()))?;
    if subject_id.trim().is_empty() {
        return Err(Fail::Usage("--subject 不能为空".into()));
    }

    let kind = match opt(args, "--kind")?.as_deref() {
        None | Some("user") => SubjectKind::User,
        Some("agent") => SubjectKind::Agent,
        Some("system") => SubjectKind::System,
        Some(other) => return Err(Fail::Usage(format!("--kind 只认 user|agent|system，收到 {other}"))),
    };

    let caps_raw = opts(args, "--cap");
    if caps_raw.is_empty() {
        return Err(Fail::Usage("至少给一个 --cap（不给能力的票没有意义）".into()));
    }
    let capabilities = caps_raw
        .iter()
        .map(|s| parse_cap(s))
        .collect::<Result<Vec<_>, String>>()
        .map_err(Fail::Usage)?;

    let ttl = match opt(args, "--ttl")? {
        None => None,
        Some(v) => {
            let secs: i64 = v
                .parse()
                .map_err(|_| Fail::Usage(format!("--ttl 必须是整数秒，收到 {v}")))?;
            if secs <= 0 {
                return Err(Fail::Usage("--ttl 必须为正".into()));
            }
            Some(secs)
        }
    };

    let now = core_note::ticket::now_secs();
    let ticket = Ticket {
        subject: Subject {
            kind,
            id: subject_id,
            on_behalf_of: opt(args, "--on-behalf-of")?,
        },
        capabilities,
        issued_at: now,
        expires_at: ttl.map(|s| now + s),
        nonce: match opt(args, "--nonce")? {
            Some(n) if !n.trim().is_empty() => n,
            Some(_) => return Err(Fail::Usage("--nonce 不能是空白".into())),
            // 唯一即可，不需要不可预测：票本身有签名，nonce 只用来在撤销表里定位。
            None => format!("{now:x}-{:x}", std::process::id()),
        },
    };

    let seed = read_key(&key_path)?;
    let key = SigningKey::from_bytes(&seed);
    let payload = serde_json::to_vec(&ticket)
        .map_err(|e| Fail::Err(format!("序列化票失败：{e}")))?;
    let sig = key.sign(&payload);

    println!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(&payload),
        URL_SAFE_NO_PAD.encode(sig.to_bytes())
    );
    Ok(())
}

fn parse_cap(raw: &str) -> Result<Capability, String> {
    let (head, constraints) = match raw.split_once('?') {
        None => (raw, None),
        Some((h, q)) => (h, Some(q)),
    };
    let (resource, actions) = head
        .split_once(':')
        .ok_or_else(|| format!("--cap 需要 <资源>:<动作> 形如 task:read，收到 {raw:?}"))?;

    let resource = match resource.trim() {
        "note" => Resource::Note,
        "notebook" => Resource::Notebook,
        "folder" => Resource::Folder,
        "task" => Resource::Task,
        "task_list" => Resource::TaskList,
        other => return Err(format!("未知资源 {other:?}（note|notebook|folder|task|task_list）")),
    };

    let mut acts = Vec::new();
    for a in actions.split(',') {
        let a = a.trim();
        if a.is_empty() {
            continue;
        }
        acts.push(match a {
            "read" => Action::Read,
            "write" => Action::Write,
            "delete" => Action::Delete,
            other => return Err(format!("未知动作 {other:?}（read|write|delete）")),
        });
    }
    if acts.is_empty() {
        return Err(format!("{raw:?} 里没有动作"));
    }

    let constraints = match constraints {
        None => None,
        Some(q) => {
            let (k, v) = q
                .split_once('=')
                .ok_or_else(|| format!("约束要写成 key=value，收到 {q:?}"))?;
            if k.trim() != "created_after" {
                return Err(format!("v1 只有一个约束键 created_after，收到 {k:?}"));
            }
            let rel: RelativeTime = parse_relative(v.trim())?;
            Some(Constraints { created_after: Some(rel) })
        }
    };

    // 协议规则 2：约束只允许出现在 read 上，出现即整张票作废。
    // 数据平面验票时也会拒（`verify_ticket`），这里再拒一次不是冗余：
    // 控制平面签出一张注定被拒的票，是把问题推给下一个环节。
    if constraints.is_some() && acts.iter().any(|a| *a != Action::Read) {
        return Err(format!(
            "{raw:?}：约束只允许出现在 read 上（协议规则 2），收到动作 {acts:?}"
        ));
    }

    Ok(Capability { resource, actions: acts, constraints })
}

// ---------------- revoke ----------------

fn revoke(args: &[String]) -> Result<(), Fail> {
    let file = opt(args, "--file")?.ok_or_else(|| Fail::Usage("revoke 需要 --file".into()))?;
    let nonce = opt(args, "--nonce")?.ok_or_else(|| Fail::Usage("revoke 需要 --nonce".into()))?;
    if nonce.trim().is_empty() {
        return Err(Fail::Usage("--nonce 不能为空".into()));
    }

    let mut body = match std::fs::read_to_string(&file) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(Fail::Err(format!("读撤销表 {file} 失败：{e}"))),
    };
    if !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    body.push_str(nonce.trim());
    body.push('\n');
    std::fs::write(&file, body).map_err(|e| Fail::Err(format!("写撤销表 {file} 失败：{e}")))?;
    eprintln!("已撤销 {nonce}（写入 {file}）。下一条命令立即生效，无缓存。");
    Ok(())
}

// ---------------- 参数解析 ----------------

fn opt(args: &[String], name: &str) -> Result<Option<String>, Fail> {
    let mut it = args.iter();
    let mut found = None;
    while let Some(a) = it.next() {
        if a == name {
            let v = it
                .next()
                .ok_or_else(|| Fail::Usage(format!("{name} 后面缺值")))?;
            found = Some(v.clone());
        } else if let Some(v) = a.strip_prefix(&format!("{name}=")) {
            found = Some(v.to_string());
        }
    }
    Ok(found)
}

fn opts(args: &[String], name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == name {
            if let Some(v) = args.get(i + 1) {
                out.push(v.clone());
                i += 1;
            }
        } else if let Some(v) = args[i].strip_prefix(&format!("{name}=")) {
            out.push(v.to_string());
        }
        i += 1;
    }
    out
}

fn read_key(path: &str) -> Result<[u8; 32], Fail> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| Fail::Err(format!("读私钥 {path} 失败：{e}")))?;
    let bytes = unhex(text.trim()).map_err(Fail::Err)?;
    bytes
        .as_slice()
        .try_into()
        .map_err(|_| Fail::Err(format!("私钥必须是 32 字节（64 个 hex），{path} 里是 {} 字节", bytes.len())))
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn unhex(s: &str) -> Result<Vec<u8>, String> {
    if s.len() % 2 != 0 {
        return Err("hex 长度必须是偶数".into());
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len() / 2);
    for i in (0..b.len()).step_by(2) {
        let hi = nib(b[i])?;
        let lo = nib(b[i + 1])?;
        out.push(hi << 4 | lo);
    }
    Ok(out)
}

fn nib(c: u8) -> Result<u8, String> {
    match c {
        b'0'..=b'9' => Ok(c - b'0'),
        b'a'..=b'f' => Ok(c - b'a' + 10),
        b'A'..=b'F' => Ok(c - b'A' + 10),
        _ => Err(format!("不是 hex 字符：{}", c as char)),
    }
}
