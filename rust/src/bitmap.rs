use std::io::Cursor;
fn word(b: &[u8], n: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(n..n + 4)?.try_into().ok()?))
}
pub fn dib_png(b: &[u8]) -> Option<Vec<u8>> {
    let header = word(b, 0)? as usize;
    let width = word(b, 4)? as i32;
    let signed = word(b, 8)? as i32;
    let height = signed.unsigned_abs() as usize;
    if width <= 0 || height == 0 || header < 40 || header > b.len() {
        return None;
    }
    let width = width as usize;
    if width.checked_mul(height)? > 16 * 1024 * 1024 {
        return None;
    }
    let depth = u16::from_le_bytes(b.get(14..16)?.try_into().ok()?);
    let comp = word(b, 16)?;
    if !matches!(depth, 24 | 32) || !matches!(comp, 0 | 3) {
        return None;
    }
    let pixel = depth as usize / 8;
    let stride = (width * pixel).div_ceil(4) * 4;
    let start = header
        .checked_add(if comp == 3 && header == 40 { 12 } else { 0 })?
        .checked_add((word(b, 32)? as usize).checked_mul(4)?)?;
    let input = b.get(start..start.checked_add(height.checked_mul(stride)?)?)?;
    let masks = comp == 3;
    if masks && (word(b, 40)? != 0xff0000 || word(b, 44)? != 0xff00 || word(b, 48)? != 0xff) {
        return None;
    }
    let alpha = depth == 32
        && (header >= 108 && word(b, 52)? == 0xff000000
            || input.chunks_exact(4).any(|c| c[3] != 0));
    let mut buf = Vec::with_capacity(height * width * 4);
    for y in 0..height {
        let pos = if signed < 0 { y } else { height - 1 - y } * stride;
        for p in input[pos..pos + width * pixel].chunks_exact(pixel) {
            buf.extend([p[2], p[1], p[0], if alpha { p[3] } else { 255 }]);
        }
    }
    let mut bytes = vec![];
    {
        let mut enc = png::Encoder::new(&mut bytes, width as u32, height as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(&buf).ok()?;
    }
    Some(bytes)
}
pub fn png_dib(b: &[u8]) -> Option<Vec<u8>> {
    let mut dec = png::Decoder::new(Cursor::new(b));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut rd = dec.read_info().ok()?;
    let size = rd.output_buffer_size();
    if size > 64 * 1024 * 1024 {
        return None;
    }
    let mut pixels = vec![0; size];
    let info = rd.next_frame(&mut pixels).ok()?;
    let (w, h) = (info.width as usize, info.height as usize);
    if w.checked_mul(h)? > 16 * 1024 * 1024 {
        return None;
    }
    let mut dib = vec![0u8; 124 + w * h * 4];
    for (off, val) in [
        (0, 124),
        (4, info.width),
        (8, info.height),
        (16, 3),
        (20, (w * h * 4) as u32),
        (40, 0xff0000),
        (44, 0xff00),
        (48, 0xff),
        (52, 0xff000000),
        (56, 0x73524742),
    ] {
        dib[off..off + 4].copy_from_slice(&val.to_le_bytes());
    }
    dib[12..14].copy_from_slice(&1u16.to_le_bytes());
    dib[14..16].copy_from_slice(&32u16.to_le_bytes());
    let n = info.color_type.samples();
    for y in 0..h {
        for x in 0..w {
            let p = &pixels[(y * w + x) * n..];
            let rgba = match info.color_type {
                png::ColorType::Rgba => [p[2], p[1], p[0], p[3]],
                png::ColorType::Rgb => [p[2], p[1], p[0], 255],
                png::ColorType::GrayscaleAlpha => [p[0], p[0], p[0], p[1]],
                png::ColorType::Grayscale => [p[0], p[0], p[0], 255],
                _ => return None,
            };
            let off = 124 + ((h - 1 - y) * w + x) * 4;
            dib[off..off + 4].copy_from_slice(&rgba);
        }
    }
    Some(dib)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translucent_png_roundtrip() {
        let mut src = vec![];
        {
            let mut enc = png::Encoder::new(&mut src, 1, 1);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()
                .unwrap()
                .write_image_data(&[11, 20, 245, 83])
                .unwrap();
        }
        let dib = png_dib(&src).unwrap();
        assert_eq!(&dib[124..], &[245, 20, 11, 83]);
        let back = png_dib(&dib_png(&dib).unwrap()).unwrap();
        assert_eq!(back, dib);
        assert!(dib_png(&[0; 20]).is_none());
    }
}
