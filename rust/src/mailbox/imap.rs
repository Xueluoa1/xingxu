use super::{otp, vault, Endpoint, MailResult, Stop};
use native_tls::{TlsConnector, TlsStream};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{IpAddr, TcpStream, ToSocketAddrs},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const IO: &str = "邮箱连接中断或超时";
pub(super) const AUTH: &str = "邮箱登录失败，请检查 IMAP 服务及客户端授权码";
const BAD: &str = "邮箱服务器响应无效";
const TIMEOUT: Duration = Duration::from_secs(12);
struct Response {
    lines: Vec<String>,
    body: Option<Vec<u8>>,
    ok: bool,
}
pub(super) struct Session<T> {
    stream: BufReader<T>,
    serial: u32,
    pub(super) idle: bool,
    pub(super) max_uid: u32,
    pub(super) validity: Option<u32>,
}
fn number_after(s: &str, key: &str) -> Option<u32> {
    s.to_ascii_uppercase()
        .split_once(key)?
        .1
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}
fn public_ip(a: IpAddr) -> bool {
    match a {
        IpAddr::V4(v) => {
            let [a, b, _, _] = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_documentation()
                || a == 0
                || a >= 224
                || (a == 100 && (64..128).contains(&b))
                || (a == 198 && matches!(b, 18 | 19)))
        }
        IpAddr::V6(v) => {
            if let Some(ip) = v.to_ipv4_mapped() {
                return public_ip(ip.into());
            }
            let seg = v.segments();
            (seg[0] & 0xe000) == 0x2000 && !(seg[0] == 0x2001 && seg[1] == 0xdb8)
        }
    }
}
pub(super) fn connect(
    ep: &Endpoint,
    secret: &str,
    stop: &Stop,
) -> MailResult<Session<TlsStream<TcpStream>>> {
    let tls = TlsConnector::new().map_err(|_| "Windows TLS 初始化失败")?;
    let addrs = (ep.host.as_str(), ep.port)
        .to_socket_addrs()
        .map_err(|_| "邮箱服务器域名解析失败")?;
    let until = Instant::now() + TIMEOUT;
    let mut stream = None;
    for addr in addrs.filter(|a| public_ip(a.ip())).take(8) {
        let left = until.saturating_duration_since(Instant::now());
        if stop.stopped() || left.is_zero() {
            break;
        }
        if let Ok(s) = TcpStream::connect_timeout(&addr, left.min(Duration::from_secs(4))) {
            stream = Some(s);
            break;
        }
    }
    let stream = stream.ok_or("无法连接到公网 IMAP 服务器")?;
    stream.set_read_timeout(Some(TIMEOUT)).map_err(|_| IO)?;
    stream.set_write_timeout(Some(TIMEOUT)).map_err(|_| IO)?;
    stop.attach(&stream)?;
    let wire = tls
        .connect(&ep.host, stream)
        .map_err(|_| "邮箱 TLS 证书验证或加密连接失败")?;
    if stop.stopped() {
        return Err(IO);
    }
    Session::login(wire, &ep.email, secret)
}
impl<T: Read + Write> Session<T> {
    fn read_line(&mut self) -> MailResult<String> {
        let mut line = Vec::new();
        let n = (&mut self.stream)
            .take(65537)
            .read_until(b'\n', &mut line)
            .map_err(|_| IO)?;
        if n == 0 || n > 65536 || !line.ends_with(b"\r\n") {
            return Err(BAD);
        }
        line.truncate(n - 2);
        String::from_utf8(line).map_err(|_| BAD)
    }
    fn send(&mut self, bytes: &[u8]) -> MailResult<()> {
        let s = self.stream.get_mut();
        s.write_all(bytes).and_then(|_| s.flush()).map_err(|_| IO)
    }
    fn begin(&mut self, cmd: &str) -> MailResult<String> {
        self.serial = self.serial.wrapping_add(1);
        let tag = format!("X{}", self.serial);
        self.send(tag.as_bytes())?;
        self.send(b" ")?;
        self.send(cmd.as_bytes())?;
        self.send(b"\r\n")?;
        Ok(tag)
    }
    fn response(&mut self, tag: &str) -> MailResult<Response> {
        let mut lines = Vec::new();
        let mut body = None;
        let mut total = 0usize;
        let start = Instant::now();
        while lines.len() < 256 && total < 262144 && start.elapsed() < Duration::from_secs(25) {
            let line = self.read_line()?;
            total += line.len();
            if let Some(end) = line.strip_prefix(tag).and_then(|r| r.strip_prefix(' ')) {
                let ok = end
                    .split_whitespace()
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("OK"));
                lines.push(end.to_owned());
                return Ok(Response { lines, body, ok });
            }
            if let Some(prefix) = line.strip_suffix('}') {
                let n = prefix
                    .rsplit_once('{')
                    .and_then(|v| v.1.parse::<usize>().ok())
                    .filter(|n| *n <= 65536)
                    .ok_or(BAD)?;
                if body.is_some() {
                    return Err(BAD);
                }
                let mut bytes = vec![0; n];
                self.stream.read_exact(&mut bytes).map_err(|_| IO)?;
                total += n;
                body = Some(bytes);
            }
            if line.to_ascii_uppercase().starts_with("* BYE") {
                return Err(IO);
            }
            lines.push(line);
        }
        Err(BAD)
    }
    fn cmd(&mut self, cmd: &str) -> MailResult<Response> {
        let tag = self.begin(cmd)?;
        self.response(&tag)
    }
    pub(super) fn login(stream: T, email: &str, secret: &str) -> MailResult<Self> {
        let mut s = Self {
            stream: BufReader::new(stream),
            serial: 0,
            idle: false,
            max_uid: 0,
            validity: None,
        };
        if !s.read_line()?.to_ascii_uppercase().starts_with("* OK") {
            return Err(BAD);
        }
        let cap = s.cmd("CAPABILITY")?;
        let quote = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let mut login = format!("LOGIN {} {}", quote(email), quote(secret));
        let auth = s.cmd(&login);
        unsafe { vault::wipe(login.as_bytes_mut()) }
        let auth = auth?;
        if !auth.ok {
            return Err(AUTH);
        }
        s.idle = cap.lines.iter().chain(&auth.lines).any(|s| {
            s.split(|c: char| c.is_whitespace() || c == ']')
                .any(|w| w.eq_ignore_ascii_case("IDLE"))
        });
        let _ = s.cmd(concat!("ID (\"name\" \"XingXu\" \"version\" \"",env!("CARGO_PKG_VERSION"),"\" \"vendor\" \"XingXu\")"))?;
        let exam = s.cmd("EXAMINE INBOX")?;
        if !exam.ok {
            return Err("无法以只读方式打开收件箱");
        }
        s.validity = exam
            .lines
            .iter()
            .find_map(|s| number_after(s, "UIDVALIDITY "));
        let next = exam.lines.iter().find_map(|s| number_after(s, "UIDNEXT "));
        s.max_uid = if let Some(next) = next {
            next.saturating_sub(1)
        } else if exam
            .lines
            .iter()
            .any(|s| s.eq_ignore_ascii_case("* 0 EXISTS"))
        {
            0
        } else {
            let last = s.cmd("UID FETCH * (UID)")?;
            if !last.ok {
                return Err(BAD);
            }
            last.lines
                .iter()
                .find_map(|s| number_after(s, "UID "))
                .ok_or(BAD)?
        };
        Ok(s)
    }
    pub(super) fn new_mail(
        &mut self,
        last: &mut u32,
        mut emit: impl FnMut(String, String),
    ) -> MailResult<()> {
        let Some(next) = last.checked_add(1) else {
            return Ok(());
        };
        let search = self.cmd(&format!("UID SEARCH UID {next}:*"))?;
        if !search.ok {
            return Err(BAD);
        }
        let mut ids = Vec::new();
        for line in &search.lines {
            let mut fields = line.split_whitespace();
            if fields.next() == Some("*")
                && fields
                    .next()
                    .is_some_and(|s| s.eq_ignore_ascii_case("SEARCH"))
            {
                ids.extend(
                    fields
                        .filter_map(|v| v.parse::<u32>().ok())
                        .filter(|v| v >= &next),
                );
            }
        }
        ids.sort_unstable();
        ids.dedup();
        for uid in ids.iter().skip(ids.len().saturating_sub(3)) {
            let msg = self.cmd(&format!(
                "UID FETCH {uid} (UID INTERNALDATE BODY.PEEK[]<0.65536>)"
            ))?;
            if !msg.ok {
                continue;
            }
            let stale = msg
                .lines
                .iter()
                .find_map(|s| {
                    let pos = s.to_ascii_uppercase().find("INTERNALDATE \"")? + 14;
                    let date = s.get(pos..)?.split('"').next()?;
                    mailparse::dateparse(&date.replacen('-', " ", 2)).ok()
                })
                .is_some_and(|t| {
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs() as i64
                        - t
                        > 180
                });
            if !stale {
                if let Some((code, source)) = msg.body.as_deref().and_then(otp::detect) {
                    emit(code, source)
                }
            }
            *last = *uid;
        }
        if let Some(uid) = ids.last() {
            *last = *uid
        }
        Ok(())
    }
}
impl Session<TlsStream<TcpStream>> {
    pub(super) fn wait(&mut self, stop: &Stop) -> MailResult<()> {
        if !self.idle {
            if stop.sleep(Duration::from_secs(20)) {
                return Err(IO);
            }
            return self
                .cmd("NOOP")
                .and_then(|r| if r.ok { Ok(()) } else { Err(BAD) });
        }
        let tag = self.begin("IDLE")?;
        if !self.read_line()?.starts_with('+') {
            self.idle = false;
            return Ok(());
        }
        self.stream
            .get_ref()
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(60)))
            .map_err(|_| IO)?;
        let start = Instant::now();
        loop {
            if stop.stopped() {
                return Err(IO);
            }
            match self.read_line() {
                Ok(line) if line.to_ascii_uppercase().ends_with(" EXISTS") => break,
                Ok(line) if line.to_ascii_uppercase().starts_with("* BYE") => return Err(IO),
                Err(IO) if start.elapsed() >= Duration::from_secs(59) => break,
                Err(e) => return Err(e),
                _ if start.elapsed() >= Duration::from_secs(60) => break,
                _ => continue,
            }
        }
        self.stream
            .get_ref()
            .get_ref()
            .set_read_timeout(Some(TIMEOUT))
            .map_err(|_| IO)?;
        self.send(b"DONE\r\n")?;
        if !self.response(&tag)?.ok {
            return Err(BAD);
        }
        Ok(())
    }
}
