use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::Value;
use std::{
    borrow::Cow,
    fs,
    path::{Path, PathBuf},
};
use wry::http::Response;
mod preview;
pub use preview::serve;
pub const ORIGIN: &str = "http://xingxu.localhost";
pub const CC_ORIGIN: &str = "https://xingxu.localhost";
const PREFIX: &str = "http://xingxu.localhost/image/";
const CC_PREFIX: &str = "https://xingxu.localhost/image/";
pub(crate) fn built_in(path: &str) -> Option<(&'static str, &'static [u8])> {
    include!(concat!(env!("OUT_DIR"), "/assets.rs"))
}
pub fn mapped(s: &str) -> String {
    format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(s))
}
pub fn translate(v: &mut Value, out: bool, control: bool) {
    let prefix = if control { CC_PREFIX } else { PREFIX };
    match v {
        Value::String(s) if out && s.starts_with("file:///") => {
            *s = if control { format!("{prefix}{}", URL_SAFE_NO_PAD.encode(s.as_bytes())) } else { mapped(s) };
        }
        Value::String(s) if !out && s.starts_with(prefix) => {
            if let Some(url) = decode(&s[prefix.len()..]) {
                *s = url
            }
        }
        Value::Object(o) => {
            for a in o.values_mut() {
                translate(a, out, control)
            }
        }
        Value::Array(a) => {
            for val in a {
                translate(val, out, control)
            }
        }
        _ => {}
    }
}
#[test]
fn separate_control_origin_preserves_local_images() {
    let original = serde_json::json!({"items":[{"src":"file:///D:/folder/photo.png"}]});
    for control in [true, false] {
        let mut value = original.clone();
        translate(&mut value, true, control);
        let origin = if control { CC_ORIGIN } else { ORIGIN };
        assert!(value["items"][0]["src"].as_str().unwrap().starts_with(&format!("{origin}/image/")));
        let translated = value.clone();
        translate(&mut value, false, !control);
        assert_eq!(value, translated);
        translate(&mut value, false, control);
        assert_eq!(value, original);
    }
}
fn decode(s: &str) -> Option<String> {
    let v = String::from_utf8(URL_SAFE_NO_PAD.decode(s).ok()?).ok()?;
    v.starts_with("file:///").then_some(v)
}
fn image(path: &str, roots: &[PathBuf], wall: Option<&Path>) -> Option<(&'static str, Vec<u8>)> {
    let url = url::Url::parse(&decode(path)?).ok()?;
    let p = url.to_file_path().ok()?.canonicalize().ok()?;
    if !(wall.and_then(|w| w.canonicalize().ok()).as_ref() == Some(&p)
        || roots
            .iter()
            .any(|r| r.canonicalize().ok().as_ref() == p.parent().map(Path::to_path_buf).as_ref()))
    {
        return None;
    }
    if fs::metadata(&p).ok()?.len() > 32 * 1024 * 1024 {
        return None;
    }
    let bytes = fs::read(&p).ok()?;
    Some((image_type(&p, &bytes)?, bytes))
}
pub(crate) fn image_type(p: &Path, bytes: &[u8]) -> Option<&'static str> {
    let ty = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8") {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else if bytes.starts_with(b"BM") {
        "image/bmp"
    } else if bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else if bytes.get(4..12) == Some(b"ftypavif") {
        "image/avif"
    } else if bytes.starts_with(&[0, 0, 1, 0]) {
        "image/x-icon"
    } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) && crate::sticker::safe_svg(bytes) {
        "image/svg+xml"
    } else {
        return None;
    };
    Some(ty)
}
pub fn response(
    path: &str,
    roots: &[PathBuf],
    wall: Option<&Path>,
) -> Response<Cow<'static, [u8]>> {
    let found = built_in(path)
        .map(|(t, b)| (t, Cow::Borrowed(b)))
        .or_else(|| {
            image(path.strip_prefix("/image/")?, roots, wall).map(|(t, b)| (t, Cow::Owned(b)))
        });
    reply(found)
}
fn reply(found: Option<(&'static str, Cow<'static, [u8]>)>) -> Response<Cow<'static, [u8]>> {
    let (status, ty, bytes) = match found {
        Some((t, b)) => (200, t, b),
        None => (404, "text/plain", Cow::Borrowed(&[][..])),
    };
    let csp = if ty == "image/svg+xml" {
        "sandbox; default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'"
    } else {
        "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; frame-src 'none'; object-src 'none'; base-uri 'none'; form-action 'none'"
    };
    Response::builder().status(status).header("Content-Type",ty).header("X-Content-Type-Options","nosniff").header("Content-Security-Policy",csp).body(bytes).unwrap_or_else(|_| {
        let mut failure = Response::new(Cow::Borrowed(&[][..]));
        *failure.status_mut() = wry::http::StatusCode::INTERNAL_SERVER_ERROR;
        failure
    })
}
