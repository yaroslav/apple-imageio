//! ImageIO: an image source over a picture's bytes, what it says of the
//! picture, and the picture decoded at a size.

use std::ptr;

use libloading::os::unix::Library;

use super::core_foundation::{Data, Dictionary, Object, Owned};
use super::core_graphics::Image;
use super::{Constant, Frameworks, constant, function};
use crate::Failure;

/// The functions and constants of ImageIO used here, with the signatures
/// its headers declare (`size_t` is `usize`).
pub(super) struct Symbols {
    source_create_with_data: unsafe extern "C" fn(Object, Object) -> Object,
    source_get_type: unsafe extern "C" fn(Object) -> Object,
    source_get_count: unsafe extern "C" fn(Object) -> usize,
    source_copy_properties_at_index:
        unsafe extern "C" fn(Object, usize, Object) -> Object,
    source_create_thumbnail_at_index:
        unsafe extern "C" fn(Object, usize, Object) -> Object,
    /// `kCGImagePropertyPixelWidth`, a `CFStringRef`.
    pixel_width: Constant,
    /// `kCGImagePropertyPixelHeight`, a `CFStringRef`.
    pixel_height: Constant,
    /// `kCGImagePropertyOrientation`, a `CFStringRef`.
    orientation: Constant,
    /// `kCGImageSourceCreateThumbnailFromImageAlways`, a `CFStringRef`.
    from_image_always: Constant,
    /// `kCGImageSourceCreateThumbnailWithTransform`, a `CFStringRef`.
    with_transform: Constant,
    /// `kCGImageSourceThumbnailMaxPixelSize`, a `CFStringRef`.
    max_pixel_size: Constant,
}

impl Symbols {
    /// What of ImageIO is used here, found in `library`; `None` when any of
    /// it isn't there.
    pub(super) fn find(library: &Library) -> Option<Symbols> {
        // SAFETY: each function is found by its name with the type
        // ImageIO's headers declare for it (see `Symbols`), and each
        // constant read is one they declare as an `extern const`
        // `CFStringRef`, set as the framework loads.
        unsafe {
            Some(Symbols {
                source_create_with_data: function(
                    library,
                    b"CGImageSourceCreateWithData\0",
                )?,
                source_get_type: function(
                    library,
                    b"CGImageSourceGetType\0",
                )?,
                source_get_count: function(
                    library,
                    b"CGImageSourceGetCount\0",
                )?,
                source_copy_properties_at_index: function(
                    library,
                    b"CGImageSourceCopyPropertiesAtIndex\0",
                )?,
                source_create_thumbnail_at_index: function(
                    library,
                    b"CGImageSourceCreateThumbnailAtIndex\0",
                )?,
                pixel_width: constant(
                    library,
                    b"kCGImagePropertyPixelWidth\0",
                )?,
                pixel_height: constant(
                    library,
                    b"kCGImagePropertyPixelHeight\0",
                )?,
                orientation: constant(
                    library,
                    b"kCGImagePropertyOrientation\0",
                )?,
                from_image_always: constant(
                    library,
                    b"kCGImageSourceCreateThumbnailFromImageAlways\0",
                )?,
                with_transform: constant(
                    library,
                    b"kCGImageSourceCreateThumbnailWithTransform\0",
                )?,
                max_pixel_size: constant(
                    library,
                    b"kCGImageSourceThumbnailMaxPixelSize\0",
                )?,
            })
        }
    }
}

/// The kind of ImageIO object a handle holds: `CGImageSourceRef`, a
/// picture's bytes as ImageIO reads them. (The pictures it decodes are
/// CoreGraphics images.)
pub(crate) enum ImageSource {}

/// The properties of a picture read here.
#[derive(Clone, Copy)]
pub(crate) enum Property {
    PixelWidth,
    PixelHeight,
    Orientation,
}

impl Frameworks {
    /// An image source reading `data`; `None` when ImageIO makes none.
    pub(crate) fn image_source<'f>(
        &'f self,
        data: &Owned<'f, Data>,
    ) -> Option<Owned<'f, ImageSource>> {
        // SAFETY: data, and no options. The source keeps a reference of its
        // own to the data.
        let source = unsafe {
            (self.image_io.source_create_with_data)(data.get(), ptr::null())
        };
        // SAFETY: CGImageSourceCreateWithData gives a source the caller
        // owns, or null.
        unsafe { Owned::new(self, source) }
    }

    /// The uniform type identifier of the kind of file `source` reads;
    /// `None` when ImageIO knows no kind of file its bytes are.
    pub(crate) fn type_identifier(
        &self,
        source: &Owned<'_, ImageSource>,
    ) -> Option<String> {
        // SAFETY: a source. The string it gives is the source's own (null
        // when it has none), alive while the source is.
        let kind = unsafe { (self.image_io.source_get_type)(source.get()) };
        if kind.is_null() {
            return None;
        }
        // SAFETY: a string, which `source`, borrowed for this call, keeps
        // alive.
        Some(unsafe { self.text(kind) })
    }

    /// How many pictures `source` finds in its bytes.
    pub(crate) fn count(&self, source: &Owned<'_, ImageSource>) -> usize {
        // SAFETY: a source.
        unsafe { (self.image_io.source_get_count)(source.get()) }
    }

    /// The properties of picture `index` of `source`; `None` when ImageIO
    /// has none for it (an index past its pictures included).
    pub(crate) fn properties<'f>(
        &'f self,
        source: &Owned<'f, ImageSource>,
        index: usize,
    ) -> Option<Owned<'f, Dictionary>> {
        // SAFETY: a source, any index (one past its pictures gives null),
        // and no options.
        let properties = unsafe {
            (self.image_io.source_copy_properties_at_index)(
                source.get(),
                index,
                ptr::null(),
            )
        };
        // SAFETY: CGImageSourceCopyPropertiesAtIndex gives a copy the
        // caller owns, or null, of a dictionary that holds CoreFoundation
        // objects only.
        unsafe { Owned::new(self, properties) }
    }

    /// The whole number `properties` holds for `property`, if it holds one
    /// that fits 64 bits exactly.
    pub(crate) fn whole_number(
        &self,
        properties: &Owned<'_, Dictionary>,
        property: Property,
    ) -> Option<i64> {
        let io = &self.image_io;
        let key = match property {
            Property::PixelWidth => io.pixel_width,
            Property::PixelHeight => io.pixel_height,
            Property::Orientation => io.orientation,
        };
        // SAFETY: a string ImageIO exports, alive as long as the process.
        unsafe { self.whole_number_in(properties, key.get()) }
    }

    /// Picture `index` of `source` decoded at most `max_side` pixels on its
    /// longer side and never enlarged, made from the picture itself (never
    /// from a smaller preview the file holds) and turned upright as its
    /// orientation says.
    pub(crate) fn thumbnail<'f>(
        &'f self,
        source: &Owned<'f, ImageSource>,
        index: usize,
        max_side: u32,
    ) -> Result<Owned<'f, Image>, Failure> {
        let io = &self.image_io;
        let out_of_memory = || Failure::new("out of memory");
        let size =
            self.number(i64::from(max_side)).ok_or_else(out_of_memory)?;
        let keys = [
            io.from_image_always.get(),
            io.with_transform.get(),
            io.max_pixel_size.get(),
        ];
        let values = [self.yes(), self.yes(), size.get()];
        // SAFETY: the keys are strings ImageIO exports and the values the
        // true constant and `size`: all objects, alive through the call.
        let options = unsafe { self.dictionary(&keys, &values) }
            .ok_or_else(out_of_memory)?;
        // SAFETY: a source, any index (one past its pictures gives null),
        // and a dictionary of options.
        let image = unsafe {
            (io.source_create_thumbnail_at_index)(
                source.get(),
                index,
                options.get(),
            )
        };
        // SAFETY: CGImageSourceCreateThumbnailAtIndex gives an image the
        // caller owns, or null.
        unsafe { Owned::new(self, image) }
            .ok_or_else(|| Failure::new("ImageIO could not decode it"))
    }
}
