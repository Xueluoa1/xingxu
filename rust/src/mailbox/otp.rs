use base64::{engine::general_purpose::STANDARD, Engine};
use mailparse::{DispositionType, MailHeaderMap, ParsedMail};
use regex::Regex;
use std::sync::LazyLock;

macro_rules! pattern {
    ($name:ident, $pat:literal) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).expect("invalid static mail pattern"));
    };
}
pattern!(
    KEY,
    r"(?i)验证码|校验码|动态码|登录码|确认码|安全码|认证码|激活码|一次性密码|口令码|安全代码|(?:verification|security|confirmation|authentication|login|access)\s*code|one[- ]time\s*(?:password|passcode|code)|\b(?:otp|2fa|passcode)\b"
);
pattern!(CANDIDATE, r"(?i-u)[0-9]{3,4}[- ][0-9]{3,4}|[a-z0-9]{4,8}");
pattern!(
    IGNORE,
    r"(?i)错误码|状态码|邮编|邮政编码|电话|手机号|客服|群号|订单号|流水号|运单号|快递|金额|优惠券|淘口令|房间号|端口号|版本|(?:error|status|postal|zip)\s*code|coupon|[$¥￥€£]"
);
pattern!(
    TOKEN,
    r"(?i)^(?:utf8|html5|http2|ipv[46]|sha\d+|md5|base64|imap4|pop3|smtp\d*|tls\d+|win\d+|oauth2|mp[34]|h26[45]|2fa)$"
);
pattern!(
    UNIT,
    r"(?i)^\s*(?:分钟|小时|秒|天|年|月|日|px|pt|kb|mb|gb|ms|hz|%|\b(?:min|mins|minutes?|hours?|hrs?|sec|seconds?|days?|years?)\b)"
);
pattern!(
    DATE,
    r"\b(?:\d{2,4}[-/年.]\d{1,2}(?:[-/月.]\d{1,4})?|\d{1,2}:\d{2})\b|\d\.\d"
);
pattern!(
    YEAR,
    r"(?i)©|copyright|年|\b(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)\b"
);
pattern!(
    STRIP,
    r"(?i)https?://\S+|[^\s@<>]+@[^\s@<>]+\.[^\s@<>]+|#(?:[0-9a-f]{8}|[0-9a-f]{6}|[0-9a-f]{3})\b"
);
pattern!(
    TAG,
    r"(?is)<(?:style\b[^>]*>.*?</style|script\b[^>]*>.*?</script|[^>]{0,2048})>"
);
pattern!(SPLIT, r"[。;；!！]|\n\s*\n\s*\n");

fn normalize(s: &str, max: usize) -> String {
    let text = s
        .chars()
        .take(max)
        .filter_map(|c| match c {
            '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' => None,
            '‐' | '‑' | '‒' | '–' | '—' => Some('-'),
            '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0),
            _ => Some(c),
        })
        .collect::<String>();
    STRIP.replace_all(&text, " ").into_owned()
}
fn candidate(s: &str, m: regex::Match<'_>) -> Option<String> {
    let (a, b) = (m.start(), m.end());
    let boundary = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    if s[..a].chars().next_back().is_some_and(boundary)
        || s[b..].chars().next().is_some_and(boundary)
    {
        return None;
    }
    let code = m.as_str().replace(['-', ' '], "");
    if !code.bytes().any(|c| c.is_ascii_digit()) || TOKEN.is_match(&code) {
        return None;
    }
    let before = s[..a].char_indices().rev().nth(17).map_or(0, |(i, _)| i);
    let after = s[b..]
        .char_indices()
        .nth(14)
        .map_or(s.len(), |(i, _)| b + i);
    let near = &s[before..after];
    if IGNORE.is_match(near)
        || DATE.is_match(near)
        || (code.bytes().all(|c| c.is_ascii_digit()) && UNIT.is_match(&s[b..]))
        || (code.len() == 4
            && (code.starts_with("19") || code.starts_with("20"))
            && YEAR.is_match(near))
    {
        return None;
    }
    Some(code)
}
fn extract(subject: &str, body: &str) -> Option<String> {
    let body = normalize(body, 16384);
    let text = format!("{}\n{}", normalize(subject, 512), body);
    for (input, distance) in [(text.replace('\n', "。"), 24), (text.clone(), 42)] {
        let mut best: Option<(isize, String)> = None;
        for raw in SPLIT.split(&input) {
            let chunk = raw.split_whitespace().collect::<Vec<_>>().join(" ");
            let keys: Vec<_> = KEY.find_iter(&chunk).collect();
            if keys.is_empty() {
                continue;
            }
            for m in CANDIDATE.find_iter(&chunk) {
                let Some(code) = candidate(&chunk, m) else {
                    continue;
                };
                let Some(d) = keys
                    .iter()
                    .map(|k| {
                        if k.end() < m.start() {
                            chunk[k.end()..m.start()].chars().count()
                        } else if m.end() < k.start() {
                            chunk[m.end()..k.start()].chars().count()
                        } else {
                            0
                        }
                    })
                    .min() else { continue };
                let score = d as isize
                    - if code.len() == 6 && code.bytes().all(|c| c.is_ascii_digit()) {
                        2
                    } else {
                        0
                    };
                if d <= distance && best.as_ref().is_none_or(|(old, _)| *old > score) {
                    best = Some((score, code))
                }
            }
        }
        if let Some((_, code)) = best {
            return Some(code);
        }
    }
    if !KEY.is_match(&text) {
        return None;
    }
    body.lines().map(str::trim).find_map(|line| {
        let m = CANDIDATE.find(line)?;
        let year = line.len() == 4 && (line.starts_with("19") || line.starts_with("20"));
        (m.as_str() == line && !year && !line.bytes().any(|b| b.is_ascii_lowercase()))
            .then(|| candidate(line, m))
            .flatten()
    })
}
fn body(part: &ParsedMail<'_>, wanted: &str, depth: usize) -> Option<String> {
    if depth > 16 || part.get_content_disposition().disposition == DispositionType::Attachment {
        return None;
    }
    if part.ctype.mimetype.eq_ignore_ascii_case(wanted) {
        return part.get_body().ok();
    }
    if part.ctype.mimetype.starts_with("multipart/") {
        return part
            .subparts
            .iter()
            .find_map(|p| body(p, wanted, depth + 1));
    }
    None
}
fn header(mail: &ParsedMail<'_>, name: &str) -> String {
    let Some(h) = mail.headers.get_first_header(name) else {
        return String::new();
    };
    let value = h.get_value();
    if !value.contains('\u{fffd}') {
        return value;
    }
    // Some senders split a UTF-8 code point across adjacent base64 encoded words.
    pattern!(WORD, r"(?i)=\?([a-z0-9._-]+)\?b\?([a-z0-9+/=]+)\?=");
    let Ok(raw) = std::str::from_utf8(h.get_value_raw()) else {
        return value;
    };
    let mut decoded = String::from("X: ");
    let mut end = 0;
    let mut words = WORD.captures_iter(raw).peekable();
    while let Some(first) = words.next() {
        let Some(word) = first.get(0) else { return value };
        decoded.push_str(&raw[end..word.start()]);
        let Ok(mut bytes) = STANDARD.decode(&first[2]) else {
            return value;
        };
        end = word.end();
        while let Some(next) = words.peek() {
            let Some(word) = next.get(0) else { return value };
            if !next[1].eq_ignore_ascii_case(&first[1]) || !raw[end..word.start()].trim().is_empty()
            {
                break;
            }
            let Ok(part) = STANDARD.decode(&next[2]) else {
                return value;
            };
            bytes.extend(part);
            end = word.end();
            words.next();
        }
        decoded.push_str(&format!("=?{}?B?{}?=", &first[1], STANDARD.encode(bytes)));
    }
    decoded.push_str(&raw[end..]);
    decoded.push_str("\r\n");
    mailparse::parse_header(decoded.as_bytes()).map_or(value, |(h, _)| h.get_value())
}
pub(super) fn detect(bytes: &[u8]) -> Option<(String, String)> {
    // Bound multipart recursion before passing untrusted bytes to the parser.
    if bytes.len() > 65536
        || bytes
            .windows(10)
            .filter(|v| v.eq_ignore_ascii_case(b"multipart/"))
            .take(33)
            .count()
            > 32
    {
        return None;
    }
    let mail = mailparse::parse_mail(bytes).ok()?;
    let subject = header(&mail, "Subject");
    let text = body(&mail, "text/plain", 0)
        .or_else(|| {
            body(&mail, "text/html", 0).map(|h| {
                TAG.replace_all(&h, " ")
                    .replace("&nbsp;", " ")
                    .replace("&#160;", " ")
            })
        })
        .unwrap_or_default();
    let code = extract(&subject, &text)?;
    let from = header(&mail, "From");
    let label = from
        .split_once('<')
        .map(|(name, _)| name.trim().trim_matches(['"', '\'']))
        .filter(|n| !n.is_empty() && !n.contains('@'))
        .or_else(|| {
            from.split_once('@')
                .map(|(_, d)| d.trim().trim_end_matches('>'))
        })
        .unwrap_or("邮箱");
    Some((
        code,
        label.chars().filter(|c| !c.is_control()).take(24).collect(),
    ))
}
