# apple-imageio

Pictures decoded by Apple's ImageIO, the decoder macOS itself uses: HEIC,
AVIF, JPEG, PNG, TIFF, camera RAW and every other format the system reads. The
decoders, their licences (HEVC's included) and their fixes come with the
system, so a program gains them at no cost in size.

The frameworks are loaded from their places in the system by the first call,
and kept for the life of the process. They are never linked: a program that
links ImageIO loads it at every start, whether it decodes a picture or not,
while one using this crate pays nothing until it does. That suits a program
for which pictures are one thing among many, a terminal image viewer, say, or
a file manager's previews.

> [!WARNING]
> This crate was produced entirely by Claude Opus.
> It is nicely tested, but if you are anti-AI, you've been warned.

## Use

```toml
[dependencies]
apple-imageio = "0.1"
```

The crate builds on every system: elsewhere every call says ImageIO is
unavailable, so a program can choose another decoder as it runs. One that
wants nothing of it there can list it under
`[target.'cfg(target_os = "macos")'.dependencies]` instead.

```rust
if !apple_imageio::is_available() {
    // Not macOS: another decoder is needed here.
}

let bytes = std::fs::read("photo.heic")?;

// What the file says, without decoding a pixel.
let info = apple_imageio::info(&bytes)?;
let (width, height) = info.upright();
println!(
    "{width}×{height} {} ({} picture(s))",
    info.type_identifier, info.frames
);

// The picture upright, in sRGB, at most 256 pixels on its longer side.
let picture = apple_imageio::thumbnail(&bytes, 256)?;
assert_eq!(
    picture.pixels.len(),
    picture.width as usize * picture.height as usize * 4
);

// Or the whole picture at its own size.
let whole = apple_imageio::decode(&bytes)?;
```

## API

- `is_available() -> bool`: whether ImageIO is there (macOS, once its
  frameworks load).
- `info(data) -> Result<Info, Error>`:
  `Info { width, height, orientation, type_identifier, frames }`. The size is
  as stored, before the orientation (1 to 8, numbered as Exif numbers it; in a
  HEIC file what its own rotation and mirroring say) turns it;
  `Info::upright()` gives it turned. `type_identifier` is the uniform type
  identifier (`public.heic`), `frames` how many pictures the file holds.
- `decode(data) -> Result<Picture, Error>`: the first picture, upright, as
  straight (not premultiplied) 8-bit RGBA in sRGB, whatever colour space it is
  in (a Display P3 photo comes out in sRGB colours).
- `thumbnail(data, max_side) -> Result<Picture, Error>`: the same, at most
  `max_side` pixels on its longer side, its shape kept, never enlarged, and
  never less than a pixel either way, however thin the picture. ImageIO
  decodes it at about that size, which costs far less than decoding a large
  picture whole (decoded whole, a HEIC photo takes about four times its RGBA
  size at the peak, the picture handed back included). It is made from the
  picture itself, never from a smaller preview the file may carry.
- `Error`: `Unavailable` (not macOS, or the frameworks didn't load),
  `NotAnImage` (no kind of picture ImageIO knows), `Failed(Failure)` (damaged,
  cut short, or too large to hold; the `Failure` says why in a few words, for
  people to read: they may change from one version to the next).

Calls may come from any thread at once. Each runs in an autorelease pool of
its own and lets go of everything it made before it returns. The bytes are
copied in, as ImageIO may hold on to what it reads.

A picture whose data is cut short, or can't be decoded at all, is an error:
ImageIO itself hands out a picture that draws nothing for such a file, which
this crate never passes on. Damaged data ImageIO can decode in part is drawn
as far as it goes, as the system's own viewers draw it.

## Platforms

Pictures are decoded on macOS only. Elsewhere the crate builds, but
`is_available()` is false and every call returns `Error::Unavailable`; a
program that reads HEIC there needs a decoder of its own. Rust 1.88 or later.

## Assisted by

Claude Opus 5.5+

## License

MIT
