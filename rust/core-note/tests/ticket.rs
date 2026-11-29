//! 票据：`strategy/05-protocol-v1.md` 要素一 / 三 / 四的验收。
//!
//! 这些测试只走公开 API —— 它们同时是「crate 外能不能正确用票」的证明。
//! 一条 private 的构造入口就足以让这整组测试编译不过，那正是想要的。

use core_note::ticket::{
    parse_relative, Action, Capability, Constraints, DenyReason, NoRevocations, RelativeTime,
    Resource, RevocationList, SignatureVerifier, Subject, SubjectKind, Ticket,
};
use core_note::{verify_ticket, AuthContext, Denied};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;

/// 「签名」= payload 末尾追加魔数。只为区分「验签通过 / 不通过」，
/// 不模拟任何密码学 —— 真签名在文件末尾 `real_ed25519` 那组。
struct ToySigner;

impl SignatureVerifier for ToySigner {
    fn verify(&self, message: &[u8], signature: &[u8]) -> bool {
        signature == b"toy-signature" && !message.is_empty()
    }
}

fn signed(ticket: &Ticket) -> String {
    let payload = serde_json::to_vec(ticket).expect("序列化票");
    format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(&payload),
        URL_SAFE_NO_PAD.encode(b"toy-signature")
    )
}

fn ticket(caps: Vec<Capability>) -> Ticket {
    Ticket {
        subject: Subject { kind: SubjectKind::User, id: "u-1".into(), on_behalf_of: None },
        capabilities: caps,
        issued_at: 1_000,
        expires_at: None,
        nonce: "n-1".into(),
    }
}

fn cap(resource: Resource, actions: Vec<Action>, constraints: Option<Constraints>) -> Capability {
    Capability { resource, actions, constraints }
}

fn allowed(now: i64) -> Ticket {
    ticket(vec![
        cap(Resource::Note, vec![Action::Read], None),
        cap(Resource::Task, vec![Action::Read, Action::Write, Action::Delete], None),
    ])
    .tap_issued(now)
}

/// 让 `issued_at` 落在「不是未来」的区间里。
trait TapIssued {
    fn tap_issued(self, now: i64) -> Self;
}

impl TapIssued for Ticket {
    fn tap_issued(mut self, now: i64) -> Self {
        self.issued_at = now;
        self
    }
}

const NOW: i64 = 1_800_000_000;

#[test]
fn 好票能过_主体与能力都在() {
    let v = verify_ticket(&signed(&allowed(NOW)), &ToySigner, NOW).expect("应当通过");
    assert_eq!(v.subject().id, "u-1");
    assert_eq!(v.nonce(), "n-1");
    assert_eq!(v.capabilities().len(), 2);
    assert!(v.allows(Resource::Task, Action::Write).is_ok());
}

#[test]
fn 缺一段_是_Malformed() {
    let raw = URL_SAFE_NO_PAD.encode(b"{\"subject\":1}");
    let d = verify_ticket(&raw, &ToySigner, NOW).expect_err("缺签名段必须拒");
    assert!(matches!(d.reason, DenyReason::Malformed { .. }), "{:?}", d.reason);
}

#[test]
fn 非_base64_是_Malformed() {
    let d = verify_ticket("不是base64.也不是", &ToySigner, NOW).expect_err("必须拒");
    match d.reason {
        DenyReason::Malformed { detail } => assert!(detail.contains("base64url"), "{detail}"),
        other => panic!("期望 Malformed，得到 {other:?}"),
    }
}

#[test]
fn 签名不对_是_Malformed_而不是_expired() {
    let t = allowed(NOW);
    let payload = serde_json::to_vec(&t).unwrap();
    let raw = format!(
        "{}.{}",
        URL_SAFE_NO_PAD.encode(&payload),
        URL_SAFE_NO_PAD.encode(b"not-the-signature")
    );
    let d = verify_ticket(&raw, &ToySigner, NOW).expect_err("必须拒");
    match d.reason {
        DenyReason::Malformed { detail } => assert!(detail.contains("签名"), "{detail}"),
        other => panic!("期望 Malformed，得到 {other:?}"),
    }
}

#[test]
fn 过期票_是_Expired() {
    let mut t = allowed(NOW);
    t.expires_at = Some(NOW);
    let d = verify_ticket(&signed(&t), &ToySigner, NOW).expect_err("到期即拒");
    assert_eq!(d.reason, DenyReason::Expired);
    assert!(!d.retryable, "过期要重签，不是重试");
}

#[test]
fn 快过期的票还能用() {
    let mut t = allowed(NOW);
    t.expires_at = Some(NOW + 1);
    verify_ticket(&signed(&t), &ToySigner, NOW).expect("还差 1 秒没过期");
}

#[test]
fn issued_at_在未来超过五分钟_是_Malformed() {
    let mut t = allowed(NOW);
    t.issued_at = NOW + 301;
    let d = verify_ticket(&signed(&t), &ToySigner, NOW).expect_err("必须拒");
    assert!(matches!(d.reason, DenyReason::Malformed { .. }), "{:?}", d.reason);
}

#[test]
fn 五分钟内的时钟漂移放行() {
    let mut t = allowed(NOW);
    t.issued_at = NOW + 299;
    verify_ticket(&signed(&t), &ToySigner, NOW).expect("漂移不是错误");
}

#[test]
fn 约束出现在_write_上_整张票拒() {
    let t = ticket(vec![cap(
        Resource::Note,
        vec![Action::Read, Action::Write],
        Some(Constraints { created_after: Some(RelativeTime::days(30)) }),
    )])
    .tap_issued(NOW);
    let d = verify_ticket(&signed(&t), &ToySigner, NOW).expect_err("规则 2");
    match d.reason {
        DenyReason::Malformed { detail } => assert!(detail.contains("规则 2"), "{detail}"),
        other => panic!("期望 Malformed，得到 {other:?}"),
    }
}

#[test]
fn 约束只在_read_上是合法的() {
    let t = ticket(vec![cap(
        Resource::Note,
        vec![Action::Read],
        Some(Constraints { created_after: Some(RelativeTime::days(30)) }),
    )])
    .tap_issued(NOW);
    verify_ticket(&signed(&t), &ToySigner, NOW).expect("read 带约束是协议允许的");
}

#[test]
fn 不覆盖的动作_是_NotCovered_而不是_Malformed() {
    let v = verify_ticket(&signed(&allowed(NOW)), &ToySigner, NOW).unwrap();
    let d = v.allows(Resource::Notebook, Action::Read).expect_err("没给 notebook");
    match d.reason {
        DenyReason::NotCovered { resource, action } => {
            assert_eq!(resource, Resource::Notebook);
            assert_eq!(action, Action::Read);
        }
        other => panic!("期望 NotCovered，得到 {other:?}"),
    }
    assert!(v.allows(Resource::Note, Action::Read).is_ok());
}

#[test]
fn 只给了_read_就不能_write() {
    let v = verify_ticket(&signed(&allowed(NOW)), &ToySigner, NOW).unwrap();
    let d = v.allows(Resource::Note, Action::Write).expect_err("note 只给了 read");
    assert!(matches!(d.reason, DenyReason::NotCovered { .. }), "{:?}", d.reason);
}

#[test]
fn 主体不一致_是_SubjectMismatch() {
    let v = verify_ticket(&signed(&allowed(NOW)), &ToySigner, NOW).unwrap();
    v.assert_subject("u-1").expect("同一个");
    let d = v.assert_subject("u-2").expect_err("agent 用 A 的票替 B 操作");
    assert_eq!(d.reason, DenyReason::SubjectMismatch);
}

/// 代他人操作的票：`{agent, agent-a, on_behalf_of: user-b}`。
///
/// 这组测试存在的理由（2026-11-29）：在这之前 `assert_subject` **只比 `id`**，
/// 于是这种票永远无法以 `user-b` 的身份通过校验 —— 签发器能签、票里有这个字段、
/// 校验不认。`on_behalf_of` 从写进协议那天起就没生效过，因为一直没有调用方
/// （CLI 没有 `--as`），没人发现。加 `--as` 时立刻撞上。
fn on_behalf_of(agent: &str, who: Option<&str>) -> Ticket {
    let mut t = allowed(NOW);
    t.subject = Subject {
        kind: SubjectKind::Agent,
        id: agent.into(),
        on_behalf_of: who.map(Into::into),
    };
    t
}

#[test]
fn 代他人操作的票_认票上写的那个主体() {
    let v = verify_ticket(&signed(&on_behalf_of("agent-a", Some("user-b"))), &ToySigner, NOW)
        .unwrap();
    v.assert_subject("user-b").expect("票上写了 on_behalf_of=user-b");
    v.assert_subject("agent-a").expect("以自己的身份也可以");
    let d = v.assert_subject("user-c").expect_err("票里没有的身份");
    assert_eq!(d.reason, DenyReason::SubjectMismatch);
}

#[test]
fn 没有_on_behalf_of_的票_只认自己的_id() {
    let v = verify_ticket(&signed(&on_behalf_of("agent-a", None)), &ToySigner, NOW).unwrap();
    v.assert_subject("agent-a").expect("自己的 id");
    for other in ["user-b", "agent-b", ""] {
        let d = v.assert_subject(other).expect_err("不该放行");
        assert_eq!(d.reason, DenyReason::SubjectMismatch, "误放行 {other:?}");
    }
}

#[test]
fn 系统身份_不接受_assert_acting_as() {
    // 05 要素二「不做默认值」的延伸：系统身份没有「代谁」这回事。
    // CLI 层在参数校验就拒了（exit 3），这里守住深层语义。
    let d = AuthContext::local().assert_acting_as("local").expect_err("自指也不行");
    assert_eq!(d.reason, DenyReason::SubjectMismatch);
}

#[test]
fn 空_nonce_被拒() {
    let mut t = allowed(NOW);
    t.nonce = "  ".into();
    let d = verify_ticket(&signed(&t), &ToySigner, NOW).expect_err("撤销表靠 nonce 定位");
    assert!(matches!(d.reason, DenyReason::Malformed { .. }), "{:?}", d.reason);
}

// ---------------- 撤销 ----------------

struct Fixed(bool);

impl RevocationList for Fixed {
    fn is_revoked(&self, _nonce: &str) -> Result<bool, String> {
        Ok(self.0)
    }
}

struct Down;

impl RevocationList for Down {
    fn is_revoked(&self, _nonce: &str) -> Result<bool, String> {
        Err("控制平面不可达".into())
    }
}

#[test]
fn 撤销后_下一次调用就是_Revoked() {
    let v = verify_ticket(&signed(&allowed(NOW)), &ToySigner, NOW).unwrap();
    let ctx = AuthContext::from_ticket(v, &Fixed(false)).expect("没撤销");
    assert!(ctx.ticket().is_some());
    assert!(!ctx.is_system());

    // 同一张票、换成「已撤销」的表 —— 这就是撤销生效的瞬间，中间没有任何缓存。
    let v2 = verify_ticket(&signed(&allowed(NOW)), &ToySigner, NOW).unwrap();
    let d = AuthContext::from_ticket(v2, &Fixed(true)).expect_err("必须拒");
    assert_eq!(d.reason, DenyReason::Revoked);
}

#[test]
fn 撤销表不可达_是_fail_closed() {
    let v = verify_ticket(&signed(&allowed(NOW)), &ToySigner, NOW).unwrap();
    let d = AuthContext::from_ticket(v, &Down).expect_err("不可达必须拒，不许放行");
    match d.reason {
        DenyReason::Unavailable { detail } => assert!(detail.contains("不可达"), "{detail}"),
        other => panic!("期望 Unavailable，得到 {other:?}"),
    }
    assert!(d.retryable, "不可达值得重试；与 Expired/Revoked 的处置不同");
}

#[test]
fn 系统身份_恒放行_且没有票() {
    let ctx = AuthContext::system("local");
    assert!(ctx.is_system());
    assert!(ctx.ticket().is_none());
    assert!(ctx.allows(Resource::Task, Action::Delete).is_ok());
    assert_eq!(ctx.subject_id(), "local");
}

#[test]
fn 带票身份_覆盖检查走票() {
    let v = verify_ticket(&signed(&allowed(NOW)), &ToySigner, NOW).unwrap();
    let ctx = AuthContext::from_ticket(v, &NoRevocations).unwrap();
    assert!(ctx.allows(Resource::Task, Action::Delete).is_ok());
    let d = ctx.allows(Resource::Notebook, Action::Read).expect_err("票里没有 notebook");
    assert!(matches!(d.reason, DenyReason::NotCovered { .. }), "{:?}", d.reason);
}

#[test]
fn 拒绝带_request_id_且可区分() {
    let a: Denied = AuthContext::from_ticket(
        verify_ticket(&signed(&allowed(NOW)), &ToySigner, NOW).unwrap(),
        &Fixed(true),
    )
    .unwrap_err();
    let b: Denied = AuthContext::from_ticket(
        verify_ticket(&signed(&allowed(NOW)), &ToySigner, NOW).unwrap(),
        &Fixed(true),
    )
    .unwrap_err();
    assert!(a.request_id.starts_with("req-"));
    assert_ne!(a.request_id, b.request_id, "两端日志对齐靠它，不能重复");
}

// ---------------- 相对时间 ----------------

#[test]
fn 相对时间只认_负的天数() {
    assert_eq!(parse_relative("-30d").unwrap().as_days(), 30);
    assert_eq!(parse_relative("-0d").unwrap().as_days(), 0);
    for bad in ["30d", "+30d", "-30", "-1w", "-d", "-", "- 3d", "-3.5d"] {
        assert!(parse_relative(bad).is_err(), "{bad} 不该被接受");
    }
}

#[test]
fn 相对时间在票里就是字符串形式() {
    let json = serde_json::to_string(&RelativeTime::days(30)).unwrap();
    assert_eq!(json, "\"-30d\"");
    let back: RelativeTime = serde_json::from_str("\"-30d\"").unwrap();
    assert_eq!(back, RelativeTime::days(30));
}

#[test]
fn 截止时间按毫秒下推() {
    let cutoff = RelativeTime::days(30).cutoff_millis(1_800_000_000_000);
    assert_eq!(cutoff, 1_800_000_000_000 - 30 * 86_400_000);
}

// ---------------- 真 Ed25519 ----------------

#[cfg(feature = "ed25519")]
mod real_ed25519 {
    use super::*;
    use core_note::ticket::ed25519::{KeyRing, Verifier};
    use ed25519_dalek::{Signer, SigningKey};

    /// 固定种子：测试不需要随机，固定才好复现。
    fn key() -> SigningKey {
        SigningKey::from_bytes(&[7u8; 32])
    }

    fn signed_real(t: &Ticket) -> String {
        let payload = serde_json::to_vec(t).unwrap();
        let sig = key().sign(&payload);
        format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(&payload),
            URL_SAFE_NO_PAD.encode(sig.to_bytes())
        )
    }

    #[test]
    fn 真签名能过_改一个字节就不过() {
        let t = allowed(NOW);
        let raw = signed_real(&t);
        let vf = Verifier::from_bytes(&key().verifying_key().to_bytes()).unwrap();
        verify_ticket(&raw, &vf, NOW).expect("真签名应当通过");

        // 把 payload 里一个字符改掉（仍合法 base64，但内容变了）→ 签名必须失效。
        let (payload_b64, sig_b64) = raw.split_once('.').unwrap();
        let mut bytes = URL_SAFE_NO_PAD.decode(payload_b64).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0x01;
        let tampered = format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(&bytes),
            sig_b64
        );
        let d = verify_ticket(&tampered, &vf, NOW).expect_err("改动 payload 必须验签失败");
        match d.reason {
            DenyReason::Malformed { detail } => assert!(detail.contains("签名"), "{detail}"),
            other => panic!("期望 Malformed，得到 {other:?}"),
        }
    }

    #[test]
    fn 换一把公钥就拒() {
        let raw = signed_real(&allowed(NOW));
        let other = SigningKey::from_bytes(&[9u8; 32]);
        let vf = Verifier::from_bytes(&other.verifying_key().to_bytes()).unwrap();
        let d = verify_ticket(&raw, &vf, NOW).expect_err("别人的票");
        assert!(matches!(d.reason, DenyReason::Malformed { .. }), "{:?}", d.reason);
    }

    #[test]
    fn 公钥_hex_往返() {
        let hex = Verifier::from_bytes(&key().verifying_key().to_bytes())
            .unwrap()
            .public_key_hex();
        assert_eq!(hex.len(), 64);
        let again = Verifier::from_hex(&hex).unwrap();
        verify_ticket(&signed_real(&allowed(NOW)), &again, NOW).expect("从 hex 重建后仍能验");
        assert!(Verifier::from_hex("zz").is_err());
        assert!(Verifier::from_hex(&"0".repeat(62)).is_err(), "31 字节不是公钥");
    }

    fn hex_of(k: &SigningKey) -> String {
        Verifier::from_bytes(&k.verifying_key().to_bytes())
            .unwrap()
            .public_key_hex()
    }

    fn signed_by(k: &SigningKey, t: &Ticket) -> String {
        let payload = serde_json::to_vec(t).unwrap();
        let sig = k.sign(&payload);
        format!(
            "{}.{}",
            URL_SAFE_NO_PAD.encode(&payload),
            URL_SAFE_NO_PAD.encode(sig.to_bytes())
        )
    }

    #[test]
    fn 轮换期_旧票在新旧并列的公钥表里仍能验() {
        // 「为什么要多公钥」的直接答案：控制平面换了签名钥匙之后，已经签出去、
        // 还没过期的票不能一下子全废 —— 那意味着要么停机等它们过期，要么让
        // 所有人重签。客户端多持一把旧钥匙，这个窗口就不存在。
        let old = key();
        let new = SigningKey::from_bytes(&[11u8; 32]);

        // 新的写前面，尾逗号是部署时的手滑常态
        let ring =
            KeyRing::from_text(&format!("{},{},", hex_of(&new), hex_of(&old))).unwrap();
        assert_eq!(ring.len(), 2, "尾逗号是排版噪声，不该算进把数");

        verify_ticket(&signed_by(&old, &allowed(NOW)), &ring, NOW).expect("旧票必须还能验");
        // 新票也要能验 —— 否则就不是「并列」而是「换掉了」
        verify_ticket(&signed_by(&new, &allowed(NOW)), &ring, NOW).expect("新票必须能验");
    }

    #[test]
    fn 多公钥_一把都不匹配时报签名失败而不是新拒因() {
        // 不新增 DenyReason：对调用方来说「没有一把钥匙能开」就是签名不对，
        // 它能做的事完全一样（回去换张票）。多一个枚举值只会让每个客户端
        // 多写一个分支，而那个分支什么也做不了。
        let stranger = SigningKey::from_bytes(&[13u8; 32]);
        let ring = KeyRing::from_text(&hex_of(&key())).unwrap();
        let d = verify_ticket(&signed_by(&stranger, &allowed(NOW)), &ring, NOW)
            .expect_err("谁的钥匙都不对");
        match d.reason {
            DenyReason::Malformed { detail } => assert!(detail.contains("签名"), "{detail}"),
            other => panic!("期望 Malformed 且提到签名，得到 {other:?}"),
        }
    }

    #[test]
    fn 多公钥_坏的一把整体失败并点名第几把() {
        let good = hex_of(&key());
        let e = KeyRing::from_text(&format!("{good},zz")).unwrap_err();
        assert!(
            e.contains("第 2 把"),
            "要点名是哪一把，否则两把的配置只能靠猜：{e}"
        );
        let e = KeyRing::from_text(&format!("zz,{good}")).unwrap_err();
        assert!(e.contains("第 1 把"), "{e}");
    }

    #[test]
    fn 多公钥_空表是配置错不是票错() {
        // 空表若被接受，表现是「所有票都报签名失败」—— 一个配置问题
        // 伪装成票据问题，排查会从票一路查到时钟。
        for s in ["", "   ", "\n\n", "# 只有注释\n"] {
            assert!(KeyRing::from_text(s).is_err(), "{s:?} 应当被拒");
        }
    }

    #[test]
    fn 多公钥_换行与注释都认_重复只算一把() {
        let h = hex_of(&key());
        let text = format!("# 当前的\n{h}\n\n# 上一把（轮换期保留）\n{h},\n");
        let ring = KeyRing::from_text(&text).unwrap();
        assert_eq!(ring.len(), 1, "同一把写两遍只该算一把");
        verify_ticket(&signed_by(&key(), &allowed(NOW)), &ring, NOW).expect("去重后仍能验");
    }
}
