//! WebView requests thumbnails for display. Editing and exports always use the original.
use super::{image, reply, response};
use crate::asset_cache::digest;
use std::{
    borrow::Cow,
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        mpsc::{self, SyncSender},
        OnceLock,
    },
};
use windows::Win32::{
    Graphics::Imaging::*,
    System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    },
};
use wry::RequestAsyncResponder;

struct Job {
    dimensions: (u32, u32),
    encoded: String,
    roots: Vec<PathBuf>,
    responder: RequestAsyncResponder,
}

impl Job {
    fn run(self, cache: Option<&mut Thumbnails>) {
        let result = image(&self.encoded, &self.roots, None).map(|(ty, original)| {
            if let Some(png) = cache.and_then(|c| c.get(ty, &original, self.dimensions)) {
                ("image/png", Cow::Owned(png))
            } else {
                (ty, Cow::Owned(original))
            }
        });
        self.responder.respond(reply(result));
    }
}

fn worker() -> &'static SyncSender<Job> {
    static QUEUE: OnceLock<SyncSender<Job>> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Job>(32);
        let _ = std::thread::Builder::new()
            .name("XingXu previews".into())
            .spawn(move || {
                let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
                let mut cache = com.then(Thumbnails::default);
                for job in rx {
                    job.run(cache.as_mut());
                }
                if com {
                    unsafe { CoUninitialize() }
                }
            });
        tx
    })
}

pub fn serve(path: &str, roots: &[PathBuf], wall: Option<&Path>, responder: RequestAsyncResponder) {
    let Some((size, encoded)) = path
        .strip_prefix("/preview/")
        .and_then(|p| p.split_once('/'))
    else {
        responder.respond(response(path, roots, wall));
        return;
    };
    let parse = |s: &str| s.parse::<u32>().ok().filter(|n| (1..=8192).contains(n));
    let Some(dimensions) = size
        .split_once('x')
        .and_then(|(w, h)| Some((parse(w)?, parse(h)?)))
    else {
        responder.respond(reply(None));
        return;
    };
    let job = Job {
        encoded: encoded.into(),
        roots: roots.to_vec(),
        dimensions,
        responder,
    };
    if let Err(mpsc::TrySendError::Full(job) | mpsc::TrySendError::Disconnected(job)) =
        worker().try_send(job)
    {
        // Queue saturation or a missing codec must not leave a blank frame.
        job.run(None);
    }
}

#[derive(Default)]
struct Thumbnails {
    entries: VecDeque<(String, Vec<u8>)>,
}

impl Thumbnails {
    fn get(&mut self, ty: &str, bytes: &[u8], size: (u32, u32)) -> Option<Vec<u8>> {
        if !eligible(ty, bytes) {
            return None;
        }
        let key = format!("{}-{}x{}", digest(bytes)?, size.0, size.1);
        if let Some((_, png)) = self.entries.iter().find(|(k, _)| *k == key) {
            return Some(png.clone());
        }
        let png = thumbnail(bytes, size)?;
        const BUDGET: usize = 2 * 1024 * 1024;
        if png.len() <= BUDGET {
            while self.entries.len() >= 24
                || self.entries.iter().map(|(_, p)| p.len()).sum::<usize>() + png.len() > BUDGET
            {
                self.entries.pop_front();
            }
            self.entries.push_back((key, png.clone()));
        }
        Some(png)
    }
}

// Never flatten animation or change the orientation of a photograph.
// Standard images written via the editor's canvas do not contain EXIF.
fn eligible(ty: &str, bytes: &[u8]) -> bool {
    match ty {
        "image/jpeg" => !bytes.windows(6).any(|v| v == b"Exif\0\0"),
        "image/png" => {
            let mut offset = 8;
            while let Some(chunk) = bytes.get(offset..offset + 8) {
                match &chunk[4..] {
                    b"acTL" | b"eXIf" => return false,
                    b"IDAT" => return true,
                    _ => offset += 12 + u32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as usize,
                }
            }
            false
        }
        _ => false,
    }
}

// All COM references are confined to this apartment. WIC borrows the original
// compressed bytes until the stream, frame and converter go out of scope.
fn thumbnail(bytes: &[u8], (w, h): (u32, u32)) -> Option<Vec<u8>> {
    let (width, height, rgba) = unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?;
        if decoder.GetFrameCount().ok()? != 1 {
            return None;
        }
        let frame = decoder.GetFrame(0).ok()?;
        let (mut src_w, mut src_h) = (0, 0);
        frame.GetSize(&mut src_w, &mut src_h).ok()?;
        if src_w == 0 || src_h == 0 || src_w.checked_mul(src_h)? > 32 * 1024 * 1024 {
            return None;
        }
        let k = (w as f64 / src_w as f64).max(h as f64 / src_h as f64);
        if k >= 0.9 {
            return None;
        }
        let width = (src_w as f64 * k).ceil() as u32;
        let height = (src_h as f64 * k).ceil() as u32;
        if width.checked_mul(height)? > 2 * 1024 * 1024 {
            return None;
        }
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler
            .Initialize(&frame, width, height, WICBitmapInterpolationModeFant)
            .ok()?;
        let convert = factory.CreateFormatConverter().ok()?;
        convert
            .Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )
            .ok()?;
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        convert
            .CopyPixels(std::ptr::null(), width * 4, &mut pixels)
            .ok()?;
        (width, height, pixels)
    };
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header().ok()?.write_image_data(&rgba).ok()?;
    Some(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animated_or_oriented_inputs_keep_the_original() {
        assert!(!eligible("image/gif", b"GIF89a"));
        assert!(!eligible("image/webp", b"RIFF"));
        assert!(!eligible("image/jpeg", b"\xff\xd8Exif\0\0"));
        assert!(!eligible("image/png", b"\x89PNG\r\n\x1a\n\0\0\0\x08acTL"));
        assert!(!eligible("image/png", b"\x89PNG\r\n\x1a\n\0\0\0\x08eXIf"));
        assert!(!eligible("image/png", &[]));
    }

    #[test]
    fn wic_uses_cover_dimensions_and_bounded_cache_without_upscaling() {
        // A dedicated apartment isolates this test from the main application's UI.
        std::thread::spawn(|| {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
            let mut bytes = Vec::new();
            let mut encoder = png::Encoder::new(&mut bytes, 320, 160);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().unwrap().write_image_data(&vec![90u8; 320 * 160 * 4]).unwrap();
            let mut cache = Thumbnails::default();
            let out = cache.get("image/png", &bytes, (32, 40)).unwrap();
            assert_eq!(u32::from_be_bytes(out[16..20].try_into().unwrap()), 80);
            assert_eq!(u32::from_be_bytes(out[20..24].try_into().unwrap()), 40);
            assert_eq!(cache.get("image/png", &bytes, (32, 40)).unwrap(), out);
            assert_eq!(cache.entries.len(), 1);
            assert!(cache.get("image/png", &bytes, (500, 500)).is_none());
            for i in 1..=30 {
                assert!(cache.get("image/png", &bytes, (i, i)).is_some());
            }
            assert_eq!(cache.entries.len(), 24);
            assert!(cache.entries.iter().map(|(_, v)| v.len()).sum::<usize>() <= 2 * 1024 * 1024);
            unsafe { CoUninitialize() }
        }).join().unwrap();
    }
}
