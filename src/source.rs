//! A picture's bytes as an ImageIO image source: what it says of the
//! picture, and the picture drawn upright into sRGB.

use crate::frameworks::{
    Frameworks, ImageSource, Owned, Property, frameworks,
};
use crate::pixels::{UNDRAWN, straighten};
use crate::{Error, Failure, Info, Picture};

/// The smallest a thumbnail is asked to be on its longer side: ImageIO's
/// own smaller ones are poor (below about 16 pixels, colours from the far
/// side of the picture show at its edges). A picture wanted smaller is made
/// this large, then drawn smaller by CoreGraphics.
const SMALLEST_ASKED: u32 = 64;

/// The thinnest ImageIO makes a thumbnail on its shorter side: asked for
/// one thinner, it makes none (at its own size, a picture a pixel thin is
/// made). A thin picture is asked for large enough, then drawn smaller by
/// CoreGraphics.
const THINNEST_MADE: u64 = 2;

fn failed(reason: &'static str) -> Error {
    Error::Failed(Failure::new(reason))
}

pub(crate) fn info(data: &[u8]) -> Result<Info, Error> {
    let frameworks = frameworks().ok_or(Error::Unavailable)?;
    frameworks.in_pool(|f| Source::open(f, data)?.info())
}

/// The picture in `data`, at most `max_side` on its longer side when
/// given.
pub(crate) fn decode(
    data: &[u8],
    max_side: Option<u32>,
) -> Result<Picture, Error> {
    let frameworks = frameworks().ok_or(Error::Unavailable)?;
    frameworks.in_pool(|f| {
        let source = Source::open(f, data)?;
        let (longest, shortest) = {
            let info = source.info()?;
            (info.width.max(info.height), info.width.min(info.height))
        };
        let wanted = max_side.unwrap_or(longest).clamp(1, longest);
        // Its longer side when its shorter side is as thin as ImageIO makes.
        let thick_enough = (u64::from(longest) * THINNEST_MADE)
            .div_ceil(u64::from(shortest));
        let asked = u64::from(wanted.max(SMALLEST_ASKED)).max(thick_enough);
        // At most `longest`, a `u32`.
        let asked =
            u32::try_from(asked.min(u64::from(longest))).unwrap_or(longest);
        let thumbnail = f
            .thumbnail(&source.source, 0, asked)
            .map_err(Error::Failed)?;
        let made = f.size(&thumbnail);
        let made = (
            u32::try_from(made.0)
                .map_err(|_| failed("ImageIO made a picture too large"))?,
            u32::try_from(made.1)
                .map_err(|_| failed("ImageIO made a picture too large"))?,
        );
        let (width, height) = shrunk(made, wanted);
        let too_large = || failed("too large to hold in memory");
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(too_large)?;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(len).map_err(|_| too_large())?;
        pixels.extend(std::iter::repeat_n(UNDRAWN, len / 4).flatten());
        // Copying replaces every pixel drawn, so one still undrawn after it
        // was not decoded.
        f.draw(&thumbnail, &mut pixels, (width, height))
            .map_err(Error::Failed)?;
        if !straighten(&mut pixels) {
            return Err(failed("ImageIO could not decode it"));
        }
        Ok(Picture {
            width,
            height,
            pixels,
        })
    })
}

/// `size` shrunk, as it is, until its longer side is at most `longest`;
/// at least a pixel each way.
fn shrunk((w, h): (u32, u32), longest: u32) -> (u32, u32) {
    let side = w.max(h);
    if side <= longest {
        return (w, h);
    }
    let scale = |n: u32| {
        let scaled = (u64::from(n) * u64::from(longest)
            + u64::from(side) / 2)
            / u64::from(side);
        u32::try_from(scaled).unwrap_or(longest).max(1)
    };
    (scale(w), scale(h))
}

/// A picture's bytes, copied, and ImageIO's source over them: ImageIO may
/// keep what it reads past the call, so it never borrows the caller's.
struct Source<'f> {
    frameworks: &'f Frameworks,
    source: Owned<'f, ImageSource>,
    /// The kind of file, as a uniform type identifier.
    type_identifier: String,
}

impl<'f> Source<'f> {
    fn open(
        frameworks: &'f Frameworks,
        data: &[u8],
    ) -> Result<Source<'f>, Error> {
        if data.is_empty() {
            return Err(Error::NotAnImage);
        }
        let bytes = frameworks
            .data(data)
            .ok_or_else(|| failed("out of memory"))?;
        let source =
            frameworks.image_source(&bytes).ok_or(Error::NotAnImage)?;
        let type_identifier = frameworks
            .type_identifier(&source)
            .ok_or(Error::NotAnImage)?;
        Ok(Source {
            frameworks,
            source,
            type_identifier,
        })
    }

    fn info(&self) -> Result<Info, Error> {
        let f = self.frameworks;
        let frames = f.count(&self.source);
        if frames == 0 {
            return Err(failed("ImageIO finds no picture in it"));
        }
        let properties = f
            .properties(&self.source, 0)
            .ok_or_else(|| failed("ImageIO finds no picture in it"))?;
        let side = |property| {
            f.whole_number(&properties, property)
                .and_then(|n| u32::try_from(n).ok())
                .filter(|&n| n > 0)
                .ok_or_else(|| failed("ImageIO gives no size for it"))
        };
        let orientation = f
            .whole_number(&properties, Property::Orientation)
            .and_then(|n| u8::try_from(n).ok())
            .filter(|n| (1..=8).contains(n))
            .unwrap_or(1);
        Ok(Info {
            width: side(Property::PixelWidth)?,
            height: side(Property::PixelHeight)?,
            orientation,
            type_identifier: self.type_identifier.clone(),
            frames,
        })
    }
}
