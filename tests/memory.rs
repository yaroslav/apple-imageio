//! What a thousand decodes hold: in a process of its own, as it measures
//! the whole process's memory.

#[cfg(target_os = "macos")]
#[test]
fn a_thousand_decodes_hold_no_more_memory_than_the_first_few() {
    use apple_imageio::{decode, info, thumbnail};

    // A HEIC file through the HEVC decoder, and a PNG of 256 KiB of pixels
    // drawn smaller: what ImageIO and the drawing make is let go after each
    // call, on a thread without an autorelease pool of its own too. Held on
    // to, each round would keep more than 300 KiB.
    let heic = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/quadrants.heic"
    ))
    .unwrap();
    let noise: Vec<u8> = (0..256 * 256 * 4u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
        .collect();
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, 256, 256);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&noise)
        .unwrap();
    std::thread::spawn(move || {
        let each = || {
            decode(&heic).unwrap();
            thumbnail(&png, 100).unwrap();
            info(&heic).unwrap();
        };
        for _ in 0..20 {
            each();
        }
        let before = resident();
        for _ in 0..1000 {
            each();
        }
        let grown = resident().saturating_sub(before);
        assert!(grown < 16 * 1024 * 1024, "grew by {grown} bytes");
    })
    .join()
    .unwrap();
}

/// This process's resident memory in bytes.
#[cfg(target_os = "macos")]
fn resident() -> u64 {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    let kib: u64 = String::from_utf8(out.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    kib * 1024
}
