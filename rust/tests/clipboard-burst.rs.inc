// Appended to the end of a scratch copy of src/clipboard.rs by clipboard-burst.ps1.
// Exercise the real worker and atomic writer after the clipboard has been released.
#[cfg(test)]
#[test]
fn synthetic_4k_burst() {
    fn input(seq: u32, color: u8) -> Capture {
        let (w, h) = (3840_u32, 2160_u32);
        let mut bytes = vec![0_u8; 40 + (w * h * 4) as usize];
        bytes[0..4].copy_from_slice(&40_u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&w.to_le_bytes());
        bytes[8..12].copy_from_slice(&h.to_le_bytes());
        bytes[12..14].copy_from_slice(&1_u16.to_le_bytes());
        bytes[14..16].copy_from_slice(&32_u16.to_le_bytes());
        for (i, px) in bytes[40..].chunks_exact_mut(4).enumerate() {
            px.copy_from_slice(&[(i % 256) as u8, color, (i / 3840) as u8, 255]);
        }
        Capture {
            seq, at: seq.into(),
            text: Some(wide(format!("row-{seq}")).into_iter().flat_map(u16::to_le_bytes).collect()),
            image: Some(Image::Dib(bytes)),
        }
    }

    fn drain(clips: &mut Clips) -> Vec<(bool, String)> {
        let start = Instant::now();
        let mut results = Vec::new();
        while clips.running.is_some() || !clips.waiting.is_empty() {
            if let Some(event) = clips.poll_images() { results.push(event); }
            assert!(start.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(2));
        }
        results
    }

    let dir = std::env::temp_dir().join(format!("xingxu-burst-{:?}", unsafe {
        windows::Win32::System::Com::CoCreateGuid().unwrap()
    }));
    fs::create_dir(&dir).unwrap();
    let mut clips = Clips::new(dir.clone());
    let start = Instant::now();
    for group in 0..3 {
        let first = group * 2 + 1;
        for seq in first..=first + 1 {
            assert!(!clips.full());
            assert!(clips.submit(input(seq, (seq % 4) as u8)).is_none());
        }
        assert!(clips.full());
        assert_eq!(clips.waiting.len(), 1);
        assert!(clips.running.is_some());
        assert_eq!(
            drain(&mut clips),
            vec![(true, format!("row-{first}")), (true, format!("row-{}", first+1))]
        );
    }
    assert_eq!(clips.texts.len(), 6);
    assert_eq!(clips.images.len(), 4);
    assert_eq!(clips.images.iter().map(|v| v["at"].as_u64().unwrap()).collect::<Vec<_>>(),
               vec![6,5,4,3]);
    for row in &clips.images {
        let png = fs::read(row["p"].as_str().unwrap()).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(row["width"], 3840);
        assert_eq!(row["height"], 2160);
        assert!(crate::bitmap::png_dib(&png).is_some());
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
    clips.submit(input(7, 7));
    clips.submit(input(8, 8));
    clips.clear();
    assert!(drain(&mut clips).is_empty());
    assert!(clips.texts.is_empty() && clips.images.is_empty());
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
    drop(clips);
    fs::remove_dir(&dir).unwrap();
    println!("Synthetic DIB 3840x2160, 6 ingested + 2 cleared, 4 distinct, 0 files left, {} ms", start.elapsed().as_millis());
}
