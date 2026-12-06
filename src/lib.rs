//! Pictures decoded by Apple's ImageIO, the decoder macOS itself uses:
//! HEIC, AVIF, JPEG, PNG, TIFF, camera RAW and every other format the
//! system reads. The decoders, their licences (HEVC's included) and their
//! fixes come with the system, so a program gains them at no cost in size.
//!
//! The frameworks (ImageIO, CoreGraphics, CoreFoundation and the
//! Objective-C runtime) are loaded from their places in the system by the
//! first call into this crate, and kept for the life of the process. They
//! are never linked: a program linking them loads them at every start,
//! whether it decodes a picture or not, while one using this crate pays
//! nothing until it does.
//!
//! # A short tour
//!
//! Ask first whether ImageIO is there. It is on every Mac; on any other
//! system the crate still builds, and every call says it is not.
//!
//! ```
//! if apple_imageio::is_available() {
//!     println!("ImageIO decodes pictures here");
//! } else {
//!     println!("another decoder is needed here");
//! }
//! # #[cfg(target_os = "macos")]
//! # assert!(apple_imageio::is_available());
//! ```
//!
//! Then read what a file says of its picture, without decoding a pixel,
//! and decode it: whole with [`decode`], or at a size with [`thumbnail`],
//! which costs far less for a large picture shown small.
//!
//! ```no_run
//! let bytes = std::fs::read("photo.heic")?;
//!
//! let info = apple_imageio::info(&bytes)?;
//! let (width, height) = info.upright();
//! println!("{width}×{height} {}", info.type_identifier);
//!
//! // Upright, in sRGB, at most 256 pixels on its longer side.
//! let picture = apple_imageio::thumbnail(&bytes, 256)?;
//! assert!(picture.width.max(picture.height) <= 256);
//! assert_eq!(
//!     picture.pixels.len(),
//!     picture.width as usize * picture.height as usize * 4
//! );
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! # Errors
//!
//! Every call that reads a picture gives an [`Error`]: [`Error::Unavailable`]
//! when ImageIO is not there, [`Error::NotAnImage`] for bytes that are no
//! kind of picture it knows, and [`Error::Failed`] with a few words of why
//! for a picture it knows the kind of but could not read (damaged, cut
//! short, or too large to hold).
//!
//! # Threads and memory
//!
//! Calls may come from any thread, several at once. Each runs in an
//! autorelease pool of its own and lets go of everything ImageIO and
//! CoreGraphics made for it before it returns, also on a thread with no
//! pool of its own. The bytes are copied in, as ImageIO may hold on to what
//! it reads.

#![deny(unsafe_op_in_unsafe_fn)]
#![deny(missing_docs)]
#![deny(clippy::undocumented_unsafe_blocks)]

#[cfg(target_os = "macos")]
mod frameworks;
#[cfg(target_os = "macos")]
mod pixels;
#[cfg(target_os = "macos")]
mod source;

use std::fmt;

/// What ImageIO says of a picture without decoding it: the first one, in a
/// file of several.
///
/// More may be told in later versions, so it is made by this crate alone.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    /// Its width in pixels as stored, before `orientation` turns it; never
    /// 0.
    pub width: u32,
    /// Its height in pixels as stored, before `orientation` turns it; never
    /// 0.
    pub height: u32,
    /// How it is turned and mirrored to be upright, numbered as Exif
    /// numbers it, always 1 to 8: 1 as it is, 3 upside down, 6 a quarter
    /// turn clockwise, 8 a quarter turn anticlockwise, and 2, 4, 5 and 7
    /// those mirrored. In a HEIC file this is what its own rotation and
    /// mirroring say. [`decode`] and [`thumbnail`] apply it.
    pub orientation: u8,
    /// The kind of file, as a uniform type identifier: `public.heic`,
    /// `public.png`, `public.jpeg` and so on.
    pub type_identifier: String,
    /// How many pictures the file holds: frames of an animation, pages, or
    /// pictures of a burst. At least 1.
    pub frames: usize,
}

impl Info {
    /// Its width and height once upright: swapped when `orientation` turns
    /// it a quarter. This is the size [`decode`] gives.
    ///
    /// ```
    /// # #[cfg(target_os = "macos")] {
    /// # let bytes = std::fs::read(concat!(
    /// #     env!("CARGO_MANIFEST_DIR"),
    /// #     "/tests/fixtures/turned.heic"
    /// # ))?;
    /// // `bytes`: a HEIC file stored 32 by 64, to be turned a quarter
    /// // clockwise.
    /// let info = apple_imageio::info(&bytes)?;
    /// assert_eq!((info.width, info.height, info.orientation), (32, 64, 6));
    /// assert_eq!(info.upright(), (64, 32));
    /// # }
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    #[must_use]
    pub fn upright(&self) -> (u32, u32) {
        if (5..=8).contains(&self.orientation) {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }
}

/// A decoded picture: straight (not premultiplied) RGBA in sRGB, 8 bits a
/// channel, row after row from the top, at least a pixel either way.
///
/// More may be told in later versions, so it is made by this crate alone;
/// its fields can still be read, and its pixels moved out of it.
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// `width × height × 4` bytes: red, green, blue and alpha of each pixel.
    pub pixels: Vec<u8>,
}

impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Picture")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

/// Why a picture was not read.
#[non_exhaustive]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// ImageIO is not there: a system other than macOS, or its frameworks
    /// didn't load.
    Unavailable,
    /// The bytes are no kind of picture ImageIO knows.
    NotAnImage,
    /// ImageIO knows the kind of picture but could not read this one:
    /// damaged, cut short, or too large to hold.
    Failed(Failure),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unavailable => {
                f.write_str("ImageIO is not available on this system")
            }
            Error::NotAnImage => {
                f.write_str("not a kind of picture ImageIO knows")
            }
            Error::Failed(failure) => failure.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

/// Why ImageIO could not read a picture it knows the kind of, in a few
/// words its [`Display`](fmt::Display) gives: `ImageIO could not decode
/// it`, `too large to hold in memory` and the like.
///
/// The words are for people to read, and may change from one version to
/// the next: a program that acts on an error tells errors apart by
/// [`Error`]'s variants, never by these words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    reason: &'static str,
}

impl Failure {
    #[cfg(target_os = "macos")]
    pub(crate) fn new(reason: &'static str) -> Failure {
        Failure { reason }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.reason)
    }
}

impl std::error::Error for Failure {}

/// Whether ImageIO is there: on macOS, once its frameworks load; never
/// elsewhere. The first call into the crate, this one included, loads
/// them; a later one only looks.
#[must_use]
pub fn is_available() -> bool {
    #[cfg(target_os = "macos")]
    {
        frameworks::frameworks().is_some()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}

/// What ImageIO says of the picture in `data`, the bytes of a whole file:
/// its size, orientation, kind and how many pictures it holds. No pixels
/// are decoded; a file cut short may still be described when what
/// describes it comes first.
///
/// ```
/// # #[cfg(target_os = "macos")] {
/// # let bytes = std::fs::read(concat!(
/// #     env!("CARGO_MANIFEST_DIR"),
/// #     "/tests/fixtures/quadrants.heic"
/// # ))?;
/// // `bytes`: a HEIC file of 64 by 32 pixels.
/// let info = apple_imageio::info(&bytes)?;
/// assert_eq!((info.width, info.height), (64, 32));
/// assert_eq!(info.type_identifier, "public.heic");
/// assert_eq!(info.frames, 1);
/// # }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
/// [`Error::Unavailable`] without ImageIO, [`Error::NotAnImage`] for bytes
/// that are no picture it knows, [`Error::Failed`] when it finds no picture
/// in them or no size for it, or when there is no memory left to copy them
/// into.
pub fn info(data: &[u8]) -> Result<Info, Error> {
    #[cfg(target_os = "macos")]
    {
        source::info(data)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = data;
        Err(Error::Unavailable)
    }
}

/// The picture in `data`, the bytes of a whole file, decoded at its own
/// size: the first one, in a file of several; upright, as its orientation
/// says; and in sRGB, from whatever colour space it is in (a Display P3
/// photo comes out in sRGB colours). Damaged data ImageIO can decode in
/// part is drawn as far as it goes, as the system's own viewers draw it.
///
/// A picture to be shown smaller than it is costs far less through
/// [`thumbnail`]: decoded whole, a HEIC photo takes about four times its
/// RGBA size at the peak, the picture handed back included.
///
/// ```
/// # #[cfg(target_os = "macos")] {
/// # let bytes = std::fs::read(concat!(
/// #     env!("CARGO_MANIFEST_DIR"),
/// #     "/tests/fixtures/quadrants.heic"
/// # ))?;
/// // `bytes`: a HEIC file of 64 by 32 pixels, red at the top left.
/// let picture = apple_imageio::decode(&bytes)?;
/// assert_eq!((picture.width, picture.height), (64, 32));
/// let [red, green, blue, alpha] = picture.pixels[..4] else {
///     unreachable!()
/// };
/// assert!(red > 250 && green < 5 && blue < 5 && alpha == 255);
/// # }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
/// As [`info`] does, and [`Error::Failed`] when the picture's data can't be
/// decoded at all (cut short, say: ImageIO's own blank picture for such a
/// file is never handed out) or the picture is too large to hold.
pub fn decode(data: &[u8]) -> Result<Picture, Error> {
    #[cfg(target_os = "macos")]
    {
        source::decode(data, None)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = data;
        Err(Error::Unavailable)
    }
}

/// The picture in `data` decoded as [`decode`] decodes it, but at most
/// `max_side` pixels on its longer side (0 counts as 1), with its shape
/// kept, never enlarged, and at least a pixel either way however thin it
/// is. ImageIO decodes it at about that size, which for a large picture
/// costs far less than decoding it whole, and makes it from the picture
/// itself, never from a smaller preview the file may carry.
///
/// ```
/// # #[cfg(target_os = "macos")] {
/// # let bytes = std::fs::read(concat!(
/// #     env!("CARGO_MANIFEST_DIR"),
/// #     "/tests/fixtures/quadrants.heic"
/// # ))?;
/// // `bytes`: a HEIC file of 64 by 32 pixels.
/// let small = apple_imageio::thumbnail(&bytes, 16)?;
/// assert_eq!((small.width, small.height), (16, 8));
/// // Never larger than the picture.
/// let whole = apple_imageio::thumbnail(&bytes, 1000)?;
/// assert_eq!((whole.width, whole.height), (64, 32));
/// # }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
/// As [`decode`] does.
pub fn thumbnail(data: &[u8], max_side: u32) -> Result<Picture, Error> {
    #[cfg(target_os = "macos")]
    {
        source::decode(data, Some(max_side))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (data, max_side);
        Err(Error::Unavailable)
    }
}
