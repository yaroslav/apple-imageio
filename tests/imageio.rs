//! Pictures decoded by the system's ImageIO: what it says of a file without
//! decoding it, and the picture upright, at most the size asked for, in
//! sRGB with straight alpha; bytes it can't read are an error, never a
//! crash. On other systems every call says ImageIO is unavailable.
//!
//! The fixtures were made on macOS 27.0 with ImageMagick 7.1.2-32 and sips,
//! from `quadrants.png` (64 by 32: red and green above, blue and yellow
//! below; not kept), made with `magick -size 32x16 xc:'#ff0000'
//! xc:'#00ff00' +append \( -size 32x16 xc:'#0000ff' xc:'#ffff00' +append
//! \) -append PNG24:quadrants.png`:
//!
//! - `quadrants.heic`: `sips -s format heic quadrants.png --out
//!   quadrants.heic`
//! - `turned.heic`: the same stored a quarter turn anticlockwise (32 by 64)
//!   with Exif orientation 6 (a quarter turn clockwise shows it): an Exif
//!   block saying 6 put after its first two bytes, then made HEIC:
//!
//!   ```text
//!   magick quadrants.png -rotate -90 -quality 95 stored.jpg
//!   { printf \
//!   '\377\330\377\341\000\042Exif\000\000MM\000*\000\000\000\010\000\001'\
//!   '\001\022\000\003\000\000\000\001\000\006\000\000\000\000\000\000'
//!   tail -c +3 stored.jpg; } > turned.jpg
//!   sips -s format heic turned.jpg --out turned.heic
//!   ```
//! - `p3.heic`: the picture in Display P3, its red stored as (234, 51, 35):
//!   `sips -m '/System/Library/ColorSync/Profiles/Display P3.icc'
//!   quadrants.png --out p3.png`, then `sips -s format heic p3.png --out
//!   p3.heic`
//! - `thin.heic`: 3000 by 2, red on the left half and green on the right:
//!   `magick -size 1500x2 xc:'#ff0000' xc:'#00ff00' +append PNG24:thin.png`,
//!   then `sips -s format heic thin.png --out thin.heic`
//!
//! What a thousand decodes hold is measured in `memory.rs`, a process of
//! its own.

#[cfg(not(target_os = "macos"))]
#[test]
fn every_call_says_imageio_is_unavailable_elsewhere() {
    let file = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/quadrants.heic"
    ))
    .unwrap();
    assert!(!apple_imageio::is_available());
    assert_eq!(
        apple_imageio::info(&file),
        Err(apple_imageio::Error::Unavailable)
    );
    assert_eq!(
        apple_imageio::decode(&file),
        Err(apple_imageio::Error::Unavailable)
    );
    assert_eq!(
        apple_imageio::thumbnail(&file, 16),
        Err(apple_imageio::Error::Unavailable)
    );
}

#[cfg(target_os = "macos")]
mod macos {
    use std::path::Path;

    use apple_imageio::{
        Error, Info, Picture, decode, info, is_available, thumbnail,
    };
    use proptest::prelude::*;

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(name),
        )
        .unwrap()
    }

    const RED: [u8; 4] = [255, 0, 0, 255];
    const GREEN: [u8; 4] = [0, 255, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const YELLOW: [u8; 4] = [255, 255, 0, 255];
    const QUADRANTS: [[u8; 4]; 4] = [RED, GREEN, BLUE, YELLOW];

    fn pixel(picture: &Picture, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * picture.width + x) * 4) as usize;
        picture.pixels[at..at + 4].try_into().unwrap()
    }

    /// The colours at the top-left, top-right, bottom-left and bottom-right
    /// corners.
    fn corners(picture: &Picture) -> [[u8; 4]; 4] {
        let (r, b) = (picture.width - 1, picture.height - 1);
        [
            pixel(picture, 0, 0),
            pixel(picture, r, 0),
            pixel(picture, 0, b),
            pixel(picture, r, b),
        ]
    }

    fn assert_corners(picture: &Picture, tolerance: u8, what: &str) {
        let got = corners(picture);
        let close = got.iter().zip(QUADRANTS).all(|(got, want)| {
            (0..4).all(|c| got[c].abs_diff(want[c]) <= tolerance)
        });
        assert!(close, "{what}: corners {got:?}, wanted {QUADRANTS:?}");
    }

    /// What `info` says, all of it.
    fn told(info: &Info) -> (u32, u32, u8, &str, usize) {
        (
            info.width,
            info.height,
            info.orientation,
            &info.type_identifier,
            info.frames,
        )
    }

    /// The picture in `data`, whole or at most `max_side` on its longer
    /// side.
    fn decoded(data: &[u8], max_side: Option<u32>) -> Result<Picture, Error> {
        match max_side {
            None => decode(data),
            Some(most) => thumbnail(data, most),
        }
    }

    /// A PNG of `frames`, each `width` by `height` RGBA pixels; more than
    /// one make an animated PNG.
    fn png_of(width: u32, height: u32, frames: &[&[u8]]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        if frames.len() > 1 {
            encoder.set_animated(frames.len() as u32, 0).unwrap();
        }
        let mut writer = encoder.write_header().unwrap();
        for frame in frames {
            writer.write_image_data(frame).unwrap();
        }
        writer.finish().unwrap();
        out
    }

    #[test]
    fn a_heic_file_tells_its_size_turn_kind_and_pictures() {
        assert!(is_available());
        let quadrants = info(&fixture("quadrants.heic")).unwrap();
        assert_eq!(told(&quadrants), (64, 32, 1, "public.heic", 1));
        assert_eq!(quadrants.upright(), (64, 32));
        // Stored on its side, to be turned a quarter clockwise.
        let turned = info(&fixture("turned.heic")).unwrap();
        assert_eq!((turned.width, turned.height), (32, 64));
        assert_eq!(turned.orientation, 6);
        assert_eq!(turned.upright(), (64, 32));
    }

    #[test]
    fn each_fixture_decodes_whole_upright_and_in_srgb() {
        // Display P3 turned into sRGB: its red, stored as (234, 51, 35),
        // shows as red again, within what lossy coding and the colour
        // conversion move.
        for (name, tolerance) in
            [("quadrants.heic", 4), ("turned.heic", 4), ("p3.heic", 8)]
        {
            let picture = decode(&fixture(name)).unwrap();
            assert_eq!((picture.width, picture.height), (64, 32), "{name}");
            assert_eq!(picture.pixels.len(), 64 * 32 * 4, "{name}");
            assert_corners(&picture, tolerance, name);
        }
    }

    #[test]
    fn the_longer_side_is_at_most_what_is_asked_and_never_enlarged() {
        // (file, longest side asked for, size); the turned file's longer
        // side is its width once upright.
        let table = [
            ("quadrants.heic", 1000, (64, 32)),
            ("quadrants.heic", 64, (64, 32)),
            ("quadrants.heic", 63, (63, 32)),
            ("quadrants.heic", 32, (32, 16)),
            ("turned.heic", 32, (32, 16)),
            ("quadrants.heic", 16, (16, 8)),
            ("quadrants.heic", 8, (8, 4)),
            ("turned.heic", 8, (8, 4)),
            ("quadrants.heic", 2, (2, 1)),
            ("quadrants.heic", 1, (1, 1)),
            // Nothing is no picture: at least a pixel.
            ("quadrants.heic", 0, (1, 1)),
        ];
        for (name, max_side, size) in table {
            let what = format!("{name} at most {max_side}");
            let picture = thumbnail(&fixture(name), max_side).unwrap();
            assert_eq!((picture.width, picture.height), size, "{what}");
            assert_eq!(
                picture.pixels.len() as u32,
                size.0 * size.1 * 4,
                "{what}"
            );
            // Each quadrant is still a block of its own colour at 8 by 4:
            // no colour from elsewhere in the picture bleeds into a corner.
            if size.0 >= 8 {
                assert_corners(&picture, 6, &what);
            }
        }
    }

    #[test]
    fn a_png_made_here_decodes_with_straight_alpha() {
        // Opaque red, green at alpha 128, nothing at all, and blue at alpha
        // 51: drawn premultiplied, given back straight.
        let pixels = [
            [255, 0, 0, 255],
            [0, 255, 0, 128],
            [0, 0, 0, 0],
            [0, 0, 255, 51],
        ];
        let png = png_of(2, 2, &[pixels.as_flattened()]);
        assert_eq!(told(&info(&png).unwrap()), (2, 2, 1, "public.png", 1));
        let picture = decode(&png).unwrap();
        assert_eq!((picture.width, picture.height), (2, 2));
        for (i, want) in pixels.iter().enumerate() {
            let got = pixel(&picture, i as u32 % 2, i as u32 / 2);
            let close = (0..4).all(|c| got[c].abs_diff(want[c]) <= 1);
            assert!(close, "pixel {i}: {got:?}, wanted {want:?}");
        }
    }

    #[test]
    fn an_animated_png_counts_its_frames_and_shows_its_first() {
        let frames = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]];
        let frames: Vec<&[u8]> = frames.iter().map(|f| &f[..]).collect();
        let png = png_of(1, 1, &frames);
        assert_eq!(info(&png).unwrap().frames, 3);
        assert_eq!(decode(&png).unwrap().pixels, [255, 0, 0, 255]);
    }

    #[test]
    fn bytes_that_are_no_picture_are_not_an_image() {
        let text = b"A note about pictures, which is not one.\n".repeat(100);
        for (what, data) in [
            ("nothing", &b""[..]),
            ("text", &text[..]),
            ("zeros", &[0; 4096][..]),
        ] {
            assert_eq!(info(data), Err(Error::NotAnImage), "{what}");
            assert_eq!(decode(data), Err(Error::NotAnImage), "{what}");
            assert_eq!(thumbnail(data, 8), Err(Error::NotAnImage), "{what}");
        }
    }

    /// Whether `result` is an error ImageIO may give for broken bytes: not
    /// an image, or a failure that says something.
    fn a_reason<T>(result: &Result<T, Error>) -> bool {
        match result {
            Err(Error::NotAnImage) => true,
            Err(Error::Failed(why)) => !why.to_string().is_empty(),
            _ => false,
        }
    }

    #[test]
    fn a_file_cut_short_anywhere_fails_and_never_draws_a_blank_picture() {
        // ImageIO itself hands out a blank picture for a file whose picture
        // data is cut short: cut anywhere, decoding fails, and so does
        // asking about it when not even the description is there.
        for name in ["quadrants.heic", "turned.heic"] {
            let file = fixture(name);
            let mut described = 0;
            for keep in 0..file.len() {
                let cut = &file[..keep];
                let what = format!("{name} cut to {keep}");
                match info(cut) {
                    Ok(said) => {
                        assert_eq!(said, info(&file).unwrap(), "{what}");
                        described += 1;
                    }
                    Err(e) => assert!(a_reason::<()>(&Err(e)), "{what}"),
                }
                let decoded = decode(cut);
                assert!(a_reason(&decoded), "{what}: {decoded:?}");
            }
            // The picture's data comes last: cut there, the description is
            // whole.
            assert!(described > 0, "{name}: never described");
        }
    }

    #[test]
    fn decoding_on_many_threads_at_once_gives_the_same_pictures() {
        let file = fixture("turned.heic");
        let want = thumbnail(&file, 48).unwrap();
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..20 {
                        assert_eq!(thumbnail(&file, 48).unwrap(), want);
                    }
                });
            }
        });
    }

    /// `file` with the size its `ispe` property says replaced: a stored
    /// size unlike its stream's.
    fn claiming(file: &[u8], width: u32, height: u32) -> Vec<u8> {
        let at = file.windows(4).position(|w| w == b"ispe").unwrap() + 8;
        let mut file = file.to_vec();
        file[at..at + 4].copy_from_slice(&width.to_be_bytes());
        file[at + 4..at + 8].copy_from_slice(&height.to_be_bytes());
        file
    }

    #[test]
    fn a_thin_picture_decodes_at_every_size_asked() {
        // ImageIO makes no thumbnail less than 2 pixels across: one this
        // thin is made at least that large, and drawn smaller.
        let file = fixture("thin.heic");
        let said = info(&file).unwrap();
        assert_eq!((said.width, said.height), (3000, 2));
        let table = [
            (None, (3000, 2)),
            (Some(3000), (3000, 2)),
            (Some(1500), (1500, 1)),
            (Some(100), (100, 1)),
            (Some(2), (2, 1)),
        ];
        for (max_side, size) in table {
            let what = format!("at most {max_side:?}");
            let picture = decoded(&file, max_side).unwrap();
            assert_eq!((picture.width, picture.height), size, "{what}");
            // Each half is still its own colour at its far end (at 2 by 1 a
            // pixel blends the halves).
            if size.0 >= 8 {
                let (left, right) =
                    (pixel(&picture, 0, 0), pixel(&picture, size.0 - 1, 0));
                let near = |got: [u8; 4], want: [u8; 4]| {
                    (0..4).all(|c| got[c].abs_diff(want[c]) <= 6)
                };
                assert!(near(left, RED), "{what}: left {left:?}");
                assert!(near(right, GREEN), "{what}: right {right:?}");
            }
        }
    }

    #[test]
    fn a_stored_size_unlike_the_stream_s_decodes_or_fails() {
        // quadrants.heic (a stream of 64 by 32) saying it is 16 384 by 8,
        // 3000 by 2, 60 by 32, 64 by 40 or 32 by 64: described as it says,
        // and decoded at that shape, never larger than asked, as ImageIO
        // scales its stream; or a failure. Decoded alone, ImageIO draws
        // every shape but the thinnest; while other pictures decode at
        // once (as the other tests here do), it fails any of them now and
        // then. Never a crash.
        let file = fixture("quadrants.heic");
        for (size, max_side) in [
            ((16_384, 8), Some(1500)),
            ((16_384, 8), Some(64)),
            ((3000, 2), Some(1500)),
            ((60, 32), None),
            ((64, 40), None),
            ((32, 64), None),
        ] {
            let what = format!("{size:?} at most {max_side:?}");
            let claimed = claiming(&file, size.0, size.1);
            let said = info(&claimed).unwrap();
            assert_eq!((said.width, said.height), size, "{what}");
            let picture = match decoded(&claimed, max_side) {
                Ok(picture) => picture,
                Err(Error::Failed(_)) => continue,
                Err(e) => panic!("{what}: {e:?}"),
            };
            let longest = max_side.unwrap_or(size.0);
            assert_eq!(picture.width, longest, "{what}");
            let height = (u64::from(size.1) * u64::from(longest))
                .div_ceil(u64::from(size.0));
            assert!(
                picture.height.abs_diff(height as u32) <= 1,
                "{what}: {}",
                picture.height
            );
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(256))]

        /// Whatever happens to a file's bytes, and wherever it is cut,
        /// asking about it and decoding it end in a picture of the size
        /// asked for at most, or a reason: never a crash.
        #[test]
        fn damaged_files_end_in_a_picture_or_a_reason(
            which in 0usize..3,
            flips in proptest::collection::vec(
                (any::<proptest::sample::Index>(), any::<u8>()),
                0..8,
            ),
            keep in proptest::option::of(any::<proptest::sample::Index>()),
            max_side in proptest::option::of(0u32..80),
        ) {
            let name = ["quadrants.heic", "turned.heic", "p3.heic"][which];
            let mut bytes = fixture(name);
            for (at, value) in flips {
                let at = at.index(bytes.len());
                bytes[at] = value;
            }
            if let Some(keep) = keep {
                bytes.truncate(keep.index(bytes.len()));
            }
            let said = info(&bytes);
            prop_assert!(said.is_ok() || a_reason(&said), "{said:?}");
            match decoded(&bytes, max_side) {
                Ok(picture) => {
                    let (w, h) = (picture.width, picture.height);
                    prop_assert!(w >= 1 && h >= 1);
                    prop_assert_eq!(
                        picture.pixels.len() as u64,
                        u64::from(w) * u64::from(h) * 4
                    );
                    if let Some(most) = max_side {
                        prop_assert!(
                            w.max(h) <= most.max(1),
                            "{}x{} for {}",
                            w,
                            h,
                            most
                        );
                    }
                }
                Err(e) => {
                    prop_assert!(a_reason::<()>(&Err(e.clone())), "{e:?}")
                }
            }
        }
    }
}
