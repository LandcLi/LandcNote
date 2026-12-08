//! 跨语言夹具：Go 控制平面签的票，Rust 数据平面必须能验过。
//!
//! # 这份测试守的是什么
//!
//! 票的协议有两份实现（Go 签发、Rust 验签），**不共用代码**。两份实现对
//! JSON 形状的任何分歧都不会在两个仓库的编译里暴露 —— 只会在部署后表现为
//! 「签出来的票数据平面说格式错误」，而且错误信息通常指向不出问题在哪一侧。
//!
//! 所以这里不推理对齐，靠一个物理对象：`fixtures/go_signed_ticket.txt`
//! 是 LandcPermission 用固定种子签出来的一张真票。这份测试读它、验它、
//! 逐字段断言、再把 payload 重新序列化回去比字节。
//!
//! # 为什么不用 `--features ed25519`
//!
//! `ticket::ed25519::Verifier` 是 feature-gated（Flutter 的 `.so` 体积贵）。
//! 但这条测试是跨语言对齐的**唯一**机器验证，不能依赖「谁记得加参数」。
//! 所以测试自己实现一个 `SignatureVerifier`（dev-dependency 里 ed25519-dalek
//! 是无条件的），算法与生产实现一致（都走 `verify`，不是 `verify_strict`）。
//!
//! 代价：这条路验的是「形状 + 签名算法」能对上，不是「生产用的那个
//! `Verifier` 类型」能对上。后者由 `ticket.rs` 里 feature-gated 的那几条覆盖。

use core_note::ticket::{
    res, verify_ticket, Action, Capability, DenyReason, Resource, SignatureVerifier, SubjectKind,
};

const FIXTURE: &str = include_str!("fixtures/go_signed_ticket.txt");

/// 夹具里的「现在」。用 issued_at + 100 而不是真实时间：
/// 夹具是固定的，用真实时间的话这条测试会在 expires_at 之后自己烂掉。
const FIXTURE_NOW_OFFSET: i64 = 100;

// ---------------- 夹具解析 ----------------

/// 从夹具里按 `key=value` 取一行。`#` 开头是注释。
fn field(key: &str) -> &'static str {
    for line in FIXTURE.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(v) = line.strip_prefix(key) {
            if let Some(v) = v.strip_prefix('=') {
                return v;
            }
        }
    }
    panic!("夹具里没有 {key}= 这一行");
}

fn issued_at() -> i64 {
    field("issued_at").parse().expect("issued_at 应是整数")
}

fn expires_at() -> i64 {
    field("expires_at").parse().expect("expires_at 应是整数")
}

fn now() -> i64 {
    issued_at() + FIXTURE_NOW_OFFSET
}

/// 解析 64 个 hex 字符成 32 字节公钥。
fn parse_pubkey(hex: &str) -> [u8; 32] {
    let b = hex.trim().as_bytes();
    assert_eq!(b.len(), 64, "公钥应为 64 个 hex 字符，实际 {}", b.len());
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = (hex_val(b[i * 2]) << 4) | hex_val(b[i * 2 + 1]);
    }
    out
}

fn hex_val(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        other => panic!("不是 hex 字符: {}", other as char),
    }
}

/// 用 ed25519-dalek 验签，算法与生产 `ticket::ed25519::Verifier` 一致。
struct DalekVerifier(ed25519_dalek::VerifyingKey);

impl SignatureVerifier for DalekVerifier {
    fn verify(&self, message: &[u8], signature: &[u8]) -> bool {
        use ed25519_dalek::Verifier as _;
        let Ok(sig) = ed25519_dalek::Signature::from_slice(signature) else {
            return false;
        };
        self.0.verify(message, &sig).is_ok()
    }
}

fn verifier() -> DalekVerifier {
    let bytes = parse_pubkey(field("pubkey"));
    DalekVerifier(ed25519_dalek::VerifyingKey::from_bytes(&bytes).expect("夹具公钥不合法"))
}

// ---------------- 断言 ----------------

#[test]
fn go_签的票_rust_验得过() {
    let raw = field("ticket");
    let v = verify_ticket(raw, &verifier(), now()).expect("Go 签的票必须能通过 Rust 的验签");
    assert_eq!(v.nonce(), "fixture-nonce-0001");
    assert_eq!(v.expires_at(), Some(expires_at()));
}

#[test]
fn 主体字段逐个对上() {
    let v = verify_ticket(field("ticket"), &verifier(), now()).unwrap();
    let s = v.subject();
    assert_eq!(s.kind, SubjectKind::Agent, "kind 应是 agent");
    assert_eq!(s.id, "agent-cli-fixture");
    assert_eq!(
        s.on_behalf_of.as_deref(),
        Some("u-42"),
        "on_behalf_of 丢了的话，agent 就无法以被代人的身份通过 assert_subject"
    );
    // 票上写着的两个身份都能认。
    v.assert_subject("agent-cli-fixture").expect("自己的 id");
    v.assert_subject("u-42").expect("被代的人");
    assert!(v.assert_subject("u-99").is_err(), "第三个身份必须拒");
}

#[test]
fn 能力与约束逐个对上() {
    let v = verify_ticket(field("ticket"), &verifier(), now()).unwrap();
    let caps = v.capabilities();
    assert_eq!(caps.len(), 2, "夹具里有两条能力");

    assert_eq!(caps[0].resource, res::note());
    assert_eq!(caps[0].actions, vec![Action::Read]);
    let c = caps[0]
        .constraints
        .as_ref()
        .expect("note 那条应带 created_after 约束");
    let rel = c.created_after.expect("created_after 应被解析出来");
    assert_eq!(rel.as_days(), 30, "-30d 应解析成 30 天");

    assert_eq!(caps[1].resource, res::task());
    assert_eq!(caps[1].actions, vec![Action::Read, Action::Write]);
    assert!(
        caps[1].constraints.is_none(),
        "task 那条没有约束；有的话说明 Go 侧的 omitempty 反了"
    );
}

#[test]
fn 覆盖判断与约束下推都对() {
    let v = verify_ticket(field("ticket"), &verifier(), now()).unwrap();
    // 票里有的
    v.allows(res::note(), Action::Read).expect("note:read");
    v.allows(res::task(), Action::Write).expect("task:write");
    // 票里没有的
    assert!(matches!(
        v.allows(res::note(), Action::Write).unwrap_err().reason,
        DenyReason::NotCovered { .. }
    ));
    assert!(v.allows(res::notebook(), Action::Read).is_err());

    // 约束：note 的 read 被限制在最近 30 天（下推到 created_at 毫秒）。
    let bounds = v.read_bounds(&res::all(), now() * 1000);
    let cutoff = (now() - 30 * 86_400) * 1000;
    assert!(bounds.scope(res::note()).permits(cutoff), "刚好处在边界上应当可见");
    assert!(!bounds.scope(res::note()).permits(cutoff - 1), "边界前一毫秒应当不可见");
    // task 没有约束 = 无边界。
    assert!(bounds.scope(res::task()).is_all(), "task 没有 constraints，应当是全部可见");
}

/// 最强的一条：把 payload 反序列化再序列化回去，与 Go 产出的字节**逐字节**相同。
///
/// 这条断言的意义：两边对 JSON 的理解不只是「字段名对得上」，而是
/// 字段顺序、可选字段的有无、数字与字符串的形式全部一致。
/// 将来任何一侧「顺手」调整了结构体字段顺序或加了 omitempty，这里立刻红 ——
/// 而那种改动在各自的仓库里都完全合法，编译测试全绿。
#[test]
fn payload_重新序列化后与_go_的字节相同() {
    let payload = field("payload");
    let parsed: core_note::ticket::Ticket =
        serde_json::from_str(payload).expect("夹具 payload 应能被 Rust 反序列化");
    let round_trip = serde_json::to_string(&parsed).expect("重新序列化");
    assert_eq!(
        round_trip, payload,
        "两边序列化不一致：Go 与 serde 在同一张票上产出了不同字节。\n\
         常见原因：字段顺序不同、某侧加了 omitempty、或 Go 侧没关 HTML 转义。"
    );
}

/// 篡改 Go 签的票必须验不过 —— 证明「验的是这份字节」而不是「验了个形状」。
#[test]
fn 篡改夹具后验不过() {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;

    let raw = field("ticket");
    let (payload_b64, sig_b64) = raw.split_once('.').expect("两段");
    let mut bytes = URL_SAFE_NO_PAD.decode(payload_b64).expect("payload 是 base64url");

    // 把 on_behalf_of 从 u-42 改成 u-99：形状仍合法，只有签名能拦。
    let text = String::from_utf8(bytes.clone()).unwrap();
    let forged_text = text.replace("u-42", "u-99");
    assert_ne!(forged_text, text, "替换没生效，测试本身写错了");
    bytes = forged_text.into_bytes();

    let forged = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(&bytes),
        sig_b64
    );
    let d = verify_ticket(&forged, &verifier(), now()).expect_err("改过 payload 必须被拒");
    match d.reason {
        DenyReason::Malformed { detail } => {
            assert!(detail.contains("签名"), "应报签名失败，实际: {detail}");
        }
        other => panic!("期望 Malformed，得到 {other:?}"),
    }
}

/// 夹具自洽性：文件里的 payload 与 ticket 的第一段必须一致。
///
/// 这条防的是「改了夹具的 payload 行、忘了重新生成 ticket 行」——
/// 那种情况下上面的断言都还能过（它们各自读自己的行），
/// 但夹具已经自相矛盾了。
#[test]
fn 夹具自身一致() {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine as _;

    let (head, _) = field("ticket").split_once('.').unwrap();
    let decoded = URL_SAFE_NO_PAD.decode(head).expect("base64url");
    assert_eq!(
        String::from_utf8(decoded).unwrap(),
        field("payload"),
        "夹具的 payload 行与 ticket 第一段不一致（改了其中一个、忘了另一个）"
    );
}

/// 夹具里的动作与资源必须在协议枚举内 —— 否则 `Capability` 里留着未使用变体。
#[test]
fn 夹具覆盖了两类资源() {
    let v = verify_ticket(field("ticket"), &verifier(), now()).unwrap();
    let resources: Vec<Resource> = v.capabilities().iter().map(|c: &Capability| c.resource.clone()).collect();
    assert!(resources.contains(&res::note()));
    assert!(resources.contains(&res::task()));
}
