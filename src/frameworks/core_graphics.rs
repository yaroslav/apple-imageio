//! CoreGraphics: the images ImageIO makes, and drawing one into pixels.

use std::ffi::c_void;

use libloading::os::unix::Library;

use super::core_foundation::{Object, Owned};
use super::{Constant, Frameworks, constant, function};
use crate::Failure;

/// `kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big`: red, green,
/// blue and alpha in that order in memory, the colours premultiplied (the
/// only way CoreGraphics draws RGBA with 8 bits a channel).
const RGBA_PREMULTIPLIED: u32 = 1 | 4 << 12;
/// `kCGBlendModeCopy`: a pixel drawn replaces what was there.
const BLEND_COPY: i32 = 17;
/// `kCGInterpolationHigh`.
const INTERPOLATION_HIGH: i32 = 3;

/// `CGRect`, with `CGFloat` a 64-bit float as on every 64-bit Mac: four
/// doubles, laid out and passed as the nested `CGPoint` and `CGSize` are.
#[repr(C)]
struct Rect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// The functions and constants of CoreGraphics used here, with the
/// signatures its headers declare (`size_t` is `usize`, `CGBitmapInfo`
/// `u32`, enums of `int32_t` `i32`).
pub(super) struct Symbols {
    image_get_width: unsafe extern "C" fn(Object) -> usize,
    image_get_height: unsafe extern "C" fn(Object) -> usize,
    color_space_create_with_name: unsafe extern "C" fn(Object) -> Object,
    bitmap_context_create: unsafe extern "C" fn(
        *mut c_void,
        usize,
        usize,
        usize,
        usize,
        Object,
        u32,
    ) -> Object,
    context_set_blend_mode: unsafe extern "C" fn(Object, i32),
    context_set_interpolation_quality: unsafe extern "C" fn(Object, i32),
    context_draw_image: unsafe extern "C" fn(Object, Rect, Object),
    /// `kCGColorSpaceSRGB`, a `CFStringRef`.
    srgb: Constant,
}

impl Symbols {
    /// What of CoreGraphics is used here, found in `library`; `None` when
    /// any of it isn't there.
    pub(super) fn find(library: &Library) -> Option<Symbols> {
        // SAFETY: each function is found by its name with the type
        // CoreGraphics's headers declare for it (see `Symbols`), and the one
        // constant read, `kCGColorSpaceSRGB`, is one they declare as an
        // `extern const` `CFStringRef`, set as the framework loads.
        unsafe {
            Some(Symbols {
                image_get_width: function(library, b"CGImageGetWidth\0")?,
                image_get_height: function(library, b"CGImageGetHeight\0")?,
                color_space_create_with_name: function(
                    library,
                    b"CGColorSpaceCreateWithName\0",
                )?,
                bitmap_context_create: function(
                    library,
                    b"CGBitmapContextCreate\0",
                )?,
                context_set_blend_mode: function(
                    library,
                    b"CGContextSetBlendMode\0",
                )?,
                context_set_interpolation_quality: function(
                    library,
                    b"CGContextSetInterpolationQuality\0",
                )?,
                context_draw_image: function(
                    library,
                    b"CGContextDrawImage\0",
                )?,
                srgb: constant(library, b"kCGColorSpaceSRGB\0")?,
            })
        }
    }
}

// The kinds of CoreGraphics object a handle holds.

/// `CGImageRef`: a picture, as ImageIO decodes it.
pub(crate) enum Image {}
/// `CGColorSpaceRef`.
enum ColorSpace {}
/// `CGContextRef`: a bitmap context, drawing into pixels it was given.
enum Context {}

impl Frameworks {
    /// The width and height of `image`.
    pub(crate) fn size(&self, image: &Owned<'_, Image>) -> (usize, usize) {
        let cg = &self.core_graphics;
        // SAFETY: an image, twice.
        unsafe {
            (
                (cg.image_get_width)(image.get()),
                (cg.image_get_height)(image.get()),
            )
        }
    }

    /// `image` drawn over the whole of `pixels`, `width` by `height` RGBA
    /// pixels in sRGB, row after row from the top, the colours
    /// premultiplied: each pixel replaced by what is drawn there.
    ///
    /// # Panics
    /// When `pixels` doesn't hold `width × height × 4` bytes.
    pub(crate) fn draw(
        &self,
        image: &Owned<'_, Image>,
        pixels: &mut [u8],
        (width, height): (u32, u32),
    ) -> Result<(), Failure> {
        let cg = &self.core_graphics;
        let (w, h) = (width as usize, height as usize);
        let row = w.checked_mul(4);
        assert_eq!(
            row.and_then(|row| row.checked_mul(h)),
            Some(pixels.len()),
            "{width} by {height} RGBA pixels",
        );
        let row = row.unwrap_or_default();
        // SAFETY: a string naming a colour space.
        let space =
            unsafe { (cg.color_space_create_with_name)(cg.srgb.get()) };
        // SAFETY: CGColorSpaceCreateWithName gives a colour space the
        // caller owns, or null.
        let space = unsafe { Owned::<ColorSpace>::new(self, space) }
            .ok_or_else(|| Failure::new("out of memory"))?;
        // SAFETY: `pixels` holds `h` rows of `row` bytes, 4 bytes of 8 bits
        // a pixel as the bitmap info says, and stays borrowed (so neither
        // moved, nor freed, nor touched by anything else) until this
        // function returns, after the context is let go. CoreGraphics
        // writes to them only while drawing into the context, below, and
        // never frees what it was given.
        let context = unsafe {
            (cg.bitmap_context_create)(
                pixels.as_mut_ptr().cast(),
                w,
                h,
                8,
                row,
                space.get(),
                RGBA_PREMULTIPLIED,
            )
        };
        // SAFETY: CGBitmapContextCreate gives a context the caller owns, or
        // null.
        let context = unsafe { Owned::<Context>::new(self, context) }
            .ok_or_else(|| Failure::new("CoreGraphics could not draw it"))?;
        let all = Rect {
            x: 0.0,
            y: 0.0,
            width: f64::from(width),
            height: f64::from(height),
        };
        // SAFETY: a context, a blend mode and an interpolation quality
        // CoreGraphics defines, and an image drawn into the rectangle the
        // context covers, which writes within `pixels` alone.
        unsafe {
            (cg.context_set_blend_mode)(context.get(), BLEND_COPY);
            (cg.context_set_interpolation_quality)(
                context.get(),
                INTERPOLATION_HIGH,
            );
            (cg.context_draw_image)(context.get(), all, image.get());
        }
        drop(context);
        Ok(())
    }
}
