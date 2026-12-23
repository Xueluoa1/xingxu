use crate::{asset_cache, config};
use regex::Regex;
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Read},
    os::windows::fs::MetadataExt,
    path::Path,
    sync::LazyLock,
};

const LIMIT: usize = 12 * 1024 * 1024;
const TAGS: &str = "svg g defs path rect circle ellipse polygon polyline line linearGradient radialGradient stop clipPath mask use title desc style animate animateTransform";
const ATTRS: &str = "id class style xmlns xmlns:xlink version viewBox preserveAspectRatio x y x1 y1 x2 y2 cx cy r rx ry width height d points fill fill-opacity fill-rule stroke stroke-width stroke-linecap stroke-linejoin stroke-opacity opacity transform clip-path mask offset stop-color stop-opacity gradientUnits gradientTransform href xlink:href attributeName from to by values dur begin end repeatCount type keyTimes keySplines calcMode additive shape-rendering color";
const ANIMATE: &str = "x x1 x2 y y1 y2 cx cy r rx ry opacity fill stroke transform width height d";
const FUNCTIONS: &str = "rgb rgba hsl hsla translate translatex translatey rotate scale scalex scaley matrix skewx skewy cubic-bezier steps calc var";
static LOCAL_URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)url\(\s*#[\w.-]+\s*\)").expect("invalid static sticker pattern"));
static KEYFRAMES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)@(?:-webkit-)?keyframes\s+[\w-]+").expect("invalid static sticker pattern"));
static CSS_FUNCTION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([\w-]+)\s*\(").expect("invalid static sticker pattern"));
static XML_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^<\?xml\s+version\s*=\s*["']1\.[01]["'](?:\s+encoding\s*=\s*["'](?i:utf-8)["'])?(?:\s+standalone\s*=\s*["'](?:yes|no)["'])?\s*\?>"#).expect("invalid static sticker pattern")
});

fn allowed(names: &str, s: &str) -> bool {
    names.split_ascii_whitespace().any(|n| n == s)
}
fn charset(value: &str, punctuation: &str) -> bool {
    value.chars().all(|c| {
        c.is_ascii_alphanumeric() || c.is_ascii_whitespace() || c == '_' || punctuation.contains(c)
    })
}
fn safe_css(value: &str) -> bool {
    let css = LOCAL_URL.replace_all(value, "");
    let css = KEYFRAMES.replace_all(&css, "");
    charset(&css, "{}#.:,%+();*-")
        && CSS_FUNCTION
            .captures_iter(&css)
            .all(|cap| allowed(FUNCTIONS, &cap[1].to_ascii_lowercase()))
}
fn safe_attr(key: &str, value: &str) -> bool {
    match key {
        "xmlns" => value == "http://www.w3.org/2000/svg",
        "xmlns:xlink" => value == "http://www.w3.org/1999/xlink",
        "style" => safe_css(value),
        "href" | "xlink:href" => value.strip_prefix('#').is_some_and(|id| {
            !id.is_empty()
                && id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
        }),
        "attributeName" => allowed(ANIMATE, value),
        _ => {
            let value = LOCAL_URL.replace_all(value, "");
            charset(&value, "#.,%+();-") && !value.to_ascii_lowercase().contains("url")
        }
    }
}
fn attributes(mut rest: &str) -> bool {
    let mut seen = HashSet::new();
    while !rest.is_empty() {
        if !rest.starts_with(char::is_whitespace) {
            return false;
        }
        rest = rest.trim_start();
        if rest.is_empty() {
            break;
        }
        let Some((key, tail)) = rest.split_once('=') else {
            return false;
        };
        let key = key.trim_end();
        if !allowed(ATTRS, key) || !seen.insert(key) {
            return false;
        }
        let tail = tail.trim_start();
        let Some(quote @ ('"' | '\'')) = tail.chars().next() else {
            return false;
        };
        let Some((value, tail)) = tail[1..].split_once(quote) else {
            return false;
        };
        if !safe_attr(key, value) {
            return false;
        }
        rest = tail;
    }
    true
}

pub fn safe_svg(bytes: &[u8]) -> bool {
    if bytes.len() > LIMIT {
        return false;
    }
    let Ok(xml) = std::str::from_utf8(bytes) else {
        return false;
    };
    let mut xml = xml.trim_start_matches('\u{feff}').trim();
    if let Some(header) = XML_HEADER.find(xml) {
        xml = &xml[header.end()..];
    }
    let mut stack = Vec::new();
    let mut complete = false;
    while !xml.is_empty() {
        if let Some(after) = xml.strip_prefix("<!--") {
            let Some((comment, rest)) = after.split_once("-->") else {
                return false;
            };
            if comment.contains("--") {
                return false;
            }
            xml = rest;
        } else if let Some(after) = xml.strip_prefix('<') {
            let Some((element, rest)) = after.split_once('>') else {
                return false;
            };
            if element.contains(['<', '&', '\\']) {
                return false;
            }
            if let Some(end) = element.strip_prefix('/') {
                if stack.pop() != Some(end.trim_end()) {
                    return false;
                }
            } else {
                let open = element.strip_suffix('/').unwrap_or(element);
                let name_end = open.find(char::is_whitespace).unwrap_or(open.len());
                let tag = &open[..name_end];
                if complete
                    || (stack.is_empty() && tag != "svg")
                    || !allowed(TAGS, tag)
                    || !attributes(&open[name_end..])
                {
                    return false;
                }
                if !element.ends_with('/') {
                    stack.push(tag);
                }
            }
            complete = stack.is_empty();
            xml = rest;
        } else {
            let end = xml.find('<').unwrap_or(xml.len());
            let text = &xml[..end];
            if text.contains(['&', '\\'])
                || text.bytes().any(|b| b < 0x20 && !b.is_ascii_whitespace())
            {
                return false;
            }
            match stack.last() {
                Some(&"style") if safe_css(text) => (),
                Some(&"title" | &"desc") => (),
                _ if text.trim().is_empty() => (),
                _ => return false,
            }
            xml = &xml[end..];
        }
    }
    complete && stack.is_empty()
}

pub fn import(profile: &Path, source: &Path) -> io::Result<Value> {
    let invalid = || config::invalid("无效贴纸或图片超过 12 MB");
    let meta = fs::symlink_metadata(source)?;
    if !meta.is_file() || meta.file_attributes() & 0x400 != 0 || meta.len() > LIMIT as u64 {
        return Err(invalid());
    }
    let ext = source
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut bytes = Vec::new();
    File::open(source)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    let valid = match ext.as_str() {
        "jpg" | "jpeg" => bytes.starts_with(&[0xff,0xd8,0xff]),
        "gif" => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        "webp" => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
        "apng" | "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "svg" => safe_svg(&bytes),
        _ => false,
    };
    if bytes.len() > LIMIT || !valid {
        return Err(invalid());
    }
    let guid = windows::core::GUID::new().map_err(io::Error::other)?;
    let id = format!("custom_{:032x}", guid.to_u128());
    let dest = asset_cache::private_folder(profile, "img")?.join(format!("{id}.{ext}"));
    config::write_atomic(&dest, &bytes, false)?;
    let src = url::Url::from_file_path(dest).map_err(|_| invalid())?;
    let name: String = source
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .take(24)
        .collect();
    Ok(json!({"id":id,"name":name,"src":src.as_str()}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sticker_workshop_roundtrip() {
        let profile = std::env::temp_dir().join(format!(
            "xingxu-sticker-{:032x}",
            windows::core::GUID::new().unwrap().to_u128()
        ));
        fs::create_dir(&profile).unwrap();
        let svg = br##"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg"><defs><linearGradient id="paint"><stop offset="0" stop-color="#999"/></linearGradient></defs><style>@keyframes wave{from{opacity:0}to{opacity:1}}</style><circle fill="url(#paint)" r="4"><animate attributeName="r" values="4;8;4" dur="2s" repeatCount="indefinite"/></circle></svg>"##;
        let mut png = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut png, 1, 1);
            enc.set_color(png::ColorType::Grayscale);
            enc.set_animated(2, 0).unwrap();
            let mut wr = enc.write_header().unwrap();
            wr.write_image_data(&[0]).unwrap();
            wr.write_image_data(&[255]).unwrap();
        }
        for (name, bytes, mime) in [
            ("矢量.svg", svg.as_slice(), "image/svg+xml"),
            ("动画.apng", &png, "image/png"),
        ] {
            let src = profile.join(name);
            fs::write(&src, bytes).unwrap();
            let item = import(&profile, &src).unwrap();
            assert!(item["id"].as_str().unwrap().starts_with("custom_"));
            let url = crate::assets::mapped(item["src"].as_str().unwrap());
            let reply = crate::assets::response(
                &url[crate::assets::ORIGIN.len()..],
                &[profile.join("img")],
                None,
            );
            assert_eq!(reply.status(), 200);
            assert_eq!(reply.headers()["Content-Type"], mime);
            assert_eq!(reply.body().as_ref(), bytes);
        }
        for bad in [
            "<svg><unknown/></svg>",
            "<svg><path href='https://example.test'/></svg>",
            "<svg><path fill='url(external)'/></svg>",
            "<svg><style>@import 'external';</style></svg>",
            "<svg>",
            "<svg/><svg/>",
        ] {
            assert!(!safe_svg(bad.as_bytes()));
        }
        let stale = profile.join("img").join("bad.svg");
        fs::write(&stale, b"<html></html>").unwrap();
        let mapped = crate::assets::mapped(url::Url::from_file_path(stale).unwrap().as_str());
        assert_eq!(
            crate::assets::response(
                &mapped[crate::assets::ORIGIN.len()..],
                &[profile.join("img")],
                None
            )
            .status(),
            404
        );
        fs::remove_dir_all(profile).unwrap();
    }
}
