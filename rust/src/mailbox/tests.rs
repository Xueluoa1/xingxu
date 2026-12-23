use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use native_tls::{Certificate, Identity, TlsAcceptor, TlsConnector};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    os::windows::process::CommandExt,
    process::Command,
    thread,
};

struct Temp(std::path::PathBuf);
impl Temp {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "xingxu-mail-fixture-{:032x}",
            windows::core::GUID::new().unwrap().to_u128()
        ));
        fs::create_dir(&dir).unwrap();
        Self(dir)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        if let Ok(entries) = fs::read_dir(&self.0) {
            for file in entries.flatten() {
                let _ = fs::remove_file(file.path());
            }
        }
        let _ = fs::remove_dir(&self.0);
    }
}
fn parse(body: &str) -> Option<String> {
    otp::detect(
        format!(
            "From: Test <n@example.test>\r\nContent-Type: text/plain; charset=UTF-8\r\n\r\n{body}"
        )
        .as_bytes(),
    )
    .map(|(s, _)| s)
}
#[test]
fn original_code_cases() {
    for (input,code) in [("验证码：３２６７９１","326791"),("Your verification code is 639210","639210"),("登录码 AZ34H9","AZ34H9"),("523192 是您的验证码","523192"),("one-time code 123 456","123456"),("验证码 123‑456","123456"),("Verification code:\n\n849201\n\nThis code expires in 10 minutes.","849201"),("[Steam] 您的 Steam 令牌安全码\n您好！\n以下是您登录账户所需的令牌代码，有效期 15 分钟。\n\nX7K92\n\n© 2026 Valve Corporation","X7K92")]{assert_eq!(parse(input).as_deref(),Some(code),"{input}")}
    for input in [
        "错误码 123456",
        "登录验证码：错误码 12345",
        "安全码：2026-12-03",
        "OTP: https://example.test/?code=112233",
        "验证码：手机号 13800138000",
        "优惠券 999999",
        "邮编 123456",
        "普通消息 428603",
        "Content-Type: UTF8 HTML5",
    ] {
        assert_eq!(parse(input), None, "{input}")
    }
}
#[test]
fn multipart_gbk_html_and_rfc2047_sender() {
    let subject = "登录验证码".as_bytes();
    let split=format!("Subject: =?UTF-8?B?{}?=\r\n =?UTF-8?B?{}?=\r\nFrom: Test <demo@example.test>\r\n\r\n723954",STANDARD.encode(&subject[..7]),STANDARD.encode(&subject[7..]));
    assert_eq!(
        otp::detect(split.as_bytes()),
        Some(("723954".into(), "Test".into()))
    );
    let mut body = b"<style>OTP 111111</style><div>".to_vec();
    body.extend([0xd1, 0xe9, 0xd6, 0xa4, 0xc2, 0xeb, 0xa3, 0xba]);
    body.extend(b"639210</div>");
    let msg=format!("Subject: =?UTF-8?B?{}?=\r\nFrom: =?UTF-8?B?{}?= <demo@example.test>\r\nContent-Type: multipart/alternative; boundary=test\r\n\r\n--test\r\nContent-Type: text/plain\r\nContent-Disposition: attachment\r\n\r\nOTP 222222\r\n--test\r\nContent-Type: text/html; charset=gb18030\r\nContent-Transfer-Encoding: base64\r\n\r\n{}\r\n--test--\r\n",STANDARD.encode("星叙测试"),STANDARD.encode("星叙通行证"),STANDARD.encode(body));
    assert_eq!(
        otp::detect(msg.as_bytes()),
        Some(("639210".into(), "星叙通行证".into()))
    );
}
#[test]
fn config_and_legacy_credentials_roundtrip() {
    let legacy = Temp::new();
    let current = Temp::new();
    let a = json!({"id":"mb_a00","email":"a@example.test","host":"imap.example.test","port":993,"enabled":true});
    let b = json!({"id":"mb_b00","email":"b@example.test","host":"imap.example.test","port":993,"enabled":false});
    let accounts = json!([a,b]);
    let mut cfg = crate::config::defaults(1920);
    cfg["island"]["mailboxes"] = accounts.clone();
    crate::config::save(&legacy.0,&cfg).unwrap();
    let secrets = json!({"v":1,"items":{
        "mb_a00":STANDARD.encode(vault::legacy_fixture("one-test-code")),
        "mb_b00":STANDARD.encode(vault::legacy_fixture("two-test-code"))
    }});
    let before = serde_json::to_vec(&secrets).unwrap();
    fs::write(legacy.0.join("mail-secrets.json"),&before).unwrap();
    cfg["island"]["mailboxes"][0]["secret"] = json!("exclude-me");
    let mut empty = crate::config::defaults(1920);
    let mut old_blank = empty.clone();
    import_config(&mut old_blank,&accounts).unwrap();
    assert_eq!(old_blank["island"]["mailboxes"],accounts);
    export_config(&mut empty);
    import_config(&mut empty,&accounts).unwrap();
    assert_eq!(empty["island"]["mailboxes"],json!([]));
    export_config(&mut cfg);
    assert_eq!(cfg["island"]["mailboxes"],accounts);
    assert!(!cfg.to_string().contains("exclude-me"));
    cfg["island"]["mailboxes"][0]["id"]=json!("old_aa");
    import_config(&mut cfg,&accounts).unwrap();
    assert_eq!(cfg["island"]["mailboxes"],accounts);
    assert!(cfg.get(BACKUP_VERSION).is_none());
    let mut wrong = accounts.clone();
    wrong[0]["host"] = json!("another.example.test");
    migrate_legacy_secrets(&current.0, &legacy.0, &wrong);
    assert!(!current.0.join("mail-otp-mb_a00.dpapi").exists());
    let b_cipher = fs::read(current.0.join("mail-otp-mb_b00.dpapi")).unwrap();
    assert_eq!(vault::read(&current.0,"mb_b00",&Endpoint::parse(&b).unwrap()).unwrap().0,"two-test-code");
    migrate_legacy_secrets(&current.0, &legacy.0, &accounts);
    assert_eq!(vault::read(&current.0,"mb_a00",&Endpoint::parse(&a).unwrap()).unwrap().0,"one-test-code");
    assert_eq!(fs::read(current.0.join("mail-otp-mb_b00.dpapi")).unwrap(),b_cipher);
    assert_eq!(fs::read(legacy.0.join("mail-secrets.json")).unwrap(),before);
    cfg["island"]["mailboxes"]=wrong.clone();
    import_config(&mut cfg,&accounts).unwrap();
    let new_id=string(&cfg["island"]["mailboxes"][0]["id"]);
    assert_ne!(new_id,"mb_a00");
    assert!(vault::read(&current.0,new_id,&Endpoint::parse(&wrong[0]).unwrap()).is_err());
}
#[test]
fn vault_identity_rebinding_prune_and_metadata() {
    let profile = Temp::new();
    let account = json!({"id":"mb_0001","email":" User@Foxmail.com ","enabled":true,"secret":"fixture-\"auth\\test"});
    let ep = Endpoint::parse(&account).unwrap();
    assert_eq!(ep.host, "imap.qq.com");
    for bad in [
        "127.0.0.1",
        "localhost",
        "192.168.1.1",
        "imap.server.lan",
        "xx\r\n.test",
    ] {
        assert!(!valid_host(bad))
    }
    let safe = sanitize(&json!([account,account,{"id":"bad!"}]));
    assert_eq!(safe, json!([ep.record("mb_0001", true)]));
    assert!(safe[0].get("secret").is_none());
    let secret = string(&account["secret"]);
    let sealed = vault::protect("mb_0001", &ep, secret).unwrap();
    vault::save(&profile.0, "mb_0001", &sealed).unwrap();
    assert!(!sealed.windows(secret.len()).any(|p| p == secret.as_bytes()));
    assert_eq!(vault::read(&profile.0, "mb_0001", &ep).unwrap().0, secret);
    for altered in [
        json!({"email":ep.email,"host":"imap.attacker.test"}),
        json!({"email":ep.email,"port":994}),
        json!({"email":"other@foxmail.com"}),
    ] {
        assert!(vault::read(&profile.0, "mb_0001", &Endpoint::parse(&altered).unwrap()).is_err());
    }
    vault::prune(&profile.0, &safe);
    assert!(vault::read(&profile.0, "mb_0001", &ep).is_ok());
    vault::prune(&profile.0, &json!([]));
    assert!(vault::read(&profile.0, "mb_0001", &ep).is_err());
}
#[test]
fn local_tls_read_only_idle_skips_history_and_stale_messages() {
    let tmp = Temp::new();
    // Generate a short-lived, fixture-only identity in memory (no user certificate store).
    let script = r#"
        $ErrorActionPreference='Stop'
        $rsa=[Security.Cryptography.RSA]::Create(2048)
        $req=[Security.Cryptography.X509Certificates.CertificateRequest]::new('CN=localhost',$rsa,[Security.Cryptography.HashAlgorithmName]::SHA256,[Security.Cryptography.RSASignaturePadding]::Pkcs1)
        $san=[Security.Cryptography.X509Certificates.SubjectAlternativeNameBuilder]::new()
        $san.AddDnsName('localhost')
        $req.CertificateExtensions.Add($san.Build())
        $cert=$req.CreateSelfSigned([DateTimeOffset]::UtcNow.AddDays(-1),[DateTimeOffset]::UtcNow.AddDays(1))
        [IO.File]::WriteAllBytes((Join-Path $env:XX_MAIL_FIXTURE 'server.pfx'),$cert.Export('Pfx','fixture'))
        [IO.File]::WriteAllBytes((Join-Path $env:XX_MAIL_FIXTURE 'server.der'),$cert.Export('Cert'))
    "#;
    let result = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("XX_MAIL_FIXTURE", &tmp.0)
        .creation_flags(0x08000000)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let pfx = fs::read(tmp.0.join("server.pfx")).unwrap();
    let identity = Identity::from_pkcs12(&pfx, "fixture").unwrap();
    let accept = TlsAcceptor::new(identity).unwrap();
    let cert = Certificate::from_der(&fs::read(tmp.0.join("server.der")).unwrap()).unwrap();
    let tls = TlsConnector::builder()
        .add_root_certificate(cert)
        .build()
        .unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        let (tcp, _) = listener.accept().unwrap();
        tcp.set_read_timeout(Some(Duration::from_secs(12))).unwrap();
        let mut s = BufReader::new(accept.accept(tcp).unwrap());
        s.get_mut().write_all(b"* OK fixture ready\r\n").unwrap();
        let mut transcript = vec![];
        let mut idle_tag = String::new();
        let mut scans = 0;
        loop {
            let mut line = String::new();
            if s.read_line(&mut line).unwrap_or(0) == 0 {
                break;
            }
            let l = line.trim_end();
            if l == "DONE" {
                writeln!(s.get_mut(), "{idle_tag} OK idle completed\r").unwrap();
                continue;
            }
            let (tag, cmd) = l.split_once(' ').unwrap();
            let mut answer = String::new();
            if cmd == "CAPABILITY" {
                answer.push_str("* CAPABILITY IMAP4rev1 ID IDLE\r\n");
            } else if cmd.starts_with("LOGIN ") {
                assert_eq!(cmd, r#"LOGIN "fixture@example.test" "fixture-secret""#);
            } else if cmd.starts_with("ID ") {
            } else if cmd == "EXAMINE INBOX" {
                answer.push_str(
                    "* 1 EXISTS\r\n* OK [UIDNEXT 11] next\r\n* OK [UIDVALIDITY 10] valid\r\n",
                );
            } else if cmd == "IDLE" {
                idle_tag = tag.into();
                s.get_mut()
                    .write_all(b"+ waiting\r\n* 3 EXISTS\r\n")
                    .unwrap();
                transcript.push("IDLE".into());
                continue;
            } else if cmd.starts_with("UID SEARCH UID ") {
                scans += 1;
                answer.push_str(if scans == 1 {
                    "* SEARCH 10\r\n"
                } else {
                    "* SEARCH 10 11 12\r\n"
                });
            } else if cmd.starts_with("UID FETCH ") {
                let uid = cmd.split_whitespace().nth(2).unwrap();
                assert!(cmd.ends_with("BODY.PEEK[]<0.65536>)") && matches!(uid, "11" | "12"));
                let body=format!("From: Fixture <fixture@example.test>\r\nSubject: Your verification code\r\n\r\nOTP {}",if uid=="11"{"111111"}else{"674310"});
                let date = if uid == "11" {
                    " INTERNALDATE \"01-Jan-2000 12:00:00 +0000\""
                } else {
                    ""
                };
                answer.push_str(&format!(
                    "* 2 FETCH (UID {uid}{date} BODY[]<0> {{{}}}\r\n{body})\r\n",
                    body.len()
                ));
            } else {
                panic!("unexpected fixture command")
            }
            transcript.push(cmd.split_whitespace().take(2).collect::<Vec<_>>().join(" "));
            write!(s.get_mut(), "{answer}{tag} OK done\r\n").unwrap();
            if cmd.starts_with("UID FETCH 12 ") {
                break;
            }
        }
        transcript
    });
    let tcp = TcpStream::connect(addr).unwrap();
    tcp.set_read_timeout(Some(Duration::from_secs(12))).unwrap();
    let mut s = imap::Session::login(
        tls.connect("localhost", tcp).unwrap(),
        "fixture@example.test",
        "fixture-secret",
    )
    .unwrap();
    assert!(s.idle);
    assert_eq!((s.max_uid, s.validity), (10, Some(10)));
    let mut last = s.max_uid;
    let mut notices = vec![];
    s.new_mail(&mut last, |c, _| notices.push(c)).unwrap();
    assert!(notices.is_empty());
    s.wait(&Stop::default()).unwrap();
    s.new_mail(&mut last, |c, _| notices.push(c)).unwrap();
    assert_eq!(last, 12);
    assert_eq!(notices, ["674310"]);
    assert!(server.join().unwrap().contains(&"IDLE".into()));
}
