//! The system frameworks ImageIO needs, loaded once at the first call from
//! their places in the system, never linked: a program linking them loads
//! them at every start, whether it decodes a picture or not.
//!
//! Every call into them is made here, each in a safe function over handles
//! that say what kind of object they hold, so this module is the crate's
//! only unsafe code: the rest never sees a raw pointer.
//!
//! This file loads them. Each framework has a file of its own, holding the
//! functions and constants of it used here, as its headers declare them, the
//! kinds of its objects a handle holds, and the safe functions over them;
//! no file calls another framework's functions but through those.
//!
//! - `core_foundation`: data, dictionaries, numbers and strings, and the
//!   handle that owns a reference to any object and gives it back;
//! - `core_graphics`: images, and drawing one into pixels;
//! - `image_io`: image sources, what they say of a picture, and the picture
//!   decoded at a size;
//! - `objc`: the Objective-C runtime's autorelease pools.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::OnceLock;

use libloading::os::unix::{Library, RTLD_LAZY, RTLD_LOCAL};

mod core_foundation;
mod core_graphics;
mod image_io;
mod objc;

pub(crate) use core_foundation::Owned;
pub(crate) use image_io::{ImageSource, Property};

// The frameworks, by name, and the Objective-C runtime, by its path. Each
// is opened by its absolute install name (see `framework`), never by a bare
// or relative one: dyld looks for a bare name in the directories
// `DYLD_LIBRARY_PATH` and the program's run paths name and then in the
// current directory, and for a relative one under `DYLD_FRAMEWORK_PATH` and
// then from the current directory, so a framework planted in any of those
// places would run inside the program. (An absolute framework path is still
// looked for under `DYLD_FRAMEWORK_PATH` first, but only when that was set
// as the program started, as `DYLD_INSERT_LIBRARIES` may be, and never in a
// program signed with entitlements or running set-id.)
const CORE_FOUNDATION: &str = "CoreFoundation";
const CORE_GRAPHICS: &str = "CoreGraphics";
const IMAGE_IO: &str = "ImageIO";
/// A library, not a framework, so it keeps a path of its own.
const OBJC: &str = "/usr/lib/libobjc.A.dylib";

/// The absolute install name of the system framework `name`:
/// `/System/Library/Frameworks/NAME.framework/NAME`.
fn framework(name: &str) -> String {
    format!("/System/Library/Frameworks/{name}.framework/{name}")
}

/// A constant a framework exports, never null: an immutable object, or a
/// table of callbacks, that lives as long as the process.
#[derive(Clone, Copy)]
struct Constant(NonNull<c_void>);

// SAFETY: the constants are immutable, made once by the framework that
// exports them, never freed, and CoreFoundation lets any thread read them.
unsafe impl Send for Constant {}
// SAFETY: as above.
unsafe impl Sync for Constant {}

impl Constant {
    fn get(self) -> *const c_void {
        self.0.as_ptr().cast_const()
    }
}

/// The frameworks, loaded.
pub(crate) struct Frameworks {
    core_foundation: core_foundation::Symbols,
    core_graphics: core_graphics::Symbols,
    image_io: image_io::Symbols,
    objc: objc::Symbols,
    /// Held for as long as the process runs (they live in a static), so
    /// every function and constant found in them stays where it is.
    _libraries: [Library; 4],
}

/// The frameworks, loaded at the first call; `None` when one of them, or
/// anything used here, isn't there.
pub(crate) fn frameworks() -> Option<&'static Frameworks> {
    static LOADED: OnceLock<Option<Frameworks>> = OnceLock::new();
    LOADED.get_or_init(load).as_ref()
}

fn open(path: &str) -> Option<Library> {
    // SAFETY: a system library opened by its path; loading it runs its
    // initialisers, which are made to run in any process at any time.
    unsafe { Library::open(Some(path), RTLD_LAZY | RTLD_LOCAL) }.ok()
}

/// The function `name` (ending in a NUL) in `library`, as `F`; `None` when
/// there is no such symbol, or it is null.
///
/// # Safety
/// `F` must be an `unsafe extern "C" fn` type with the signature the
/// function `name` has.
unsafe fn function<F: Copy>(library: &Library, name: &[u8]) -> Option<F> {
    // SAFETY: the symbol is read as an `Option<F>`, which, `F` being a
    // function pointer of the function's own type as the caller promises,
    // is a pointer that reads as `None` when null: a symbol libloading
    // hands back as null (as it does on macOS when dlsym finds one whose
    // value is null) never becomes a function pointer.
    unsafe { library.get::<Option<F>>(name) }
        .ok()
        .and_then(|symbol| *symbol)
}

/// The address of the symbol `name` (ending in a NUL) in `library`; `None`
/// when there is no such symbol, or it is null.
fn address(library: &Library, name: &[u8]) -> Option<Constant> {
    // SAFETY: only the symbol's address is taken; nothing is read or
    // called through it here.
    let symbol = unsafe { library.get::<*mut c_void>(name) }.ok()?;
    NonNull::new(symbol.into_raw()).map(Constant)
}

/// What the constant `name` (ending in a NUL) in `library` holds: the
/// pointer stored at the symbol's address; `None` when there is no such
/// symbol, or it or the pointer is null.
///
/// # Safety
/// `name` must be a constant holding a pointer, set by the time its
/// library has loaded and never changed.
unsafe fn constant(library: &Library, name: &[u8]) -> Option<Constant> {
    let at = address(library, name)?;
    // SAFETY: the address, not null, of a constant holding a pointer (as
    // the caller promises), aligned as every exported pointer is, which its
    // framework set as it loaded and never changes.
    let value = unsafe { at.0.cast::<*mut c_void>().read() };
    NonNull::new(value).map(Constant)
}

fn load() -> Option<Frameworks> {
    let cf = open(&framework(CORE_FOUNDATION))?;
    let cg = open(&framework(CORE_GRAPHICS))?;
    let io = open(&framework(IMAGE_IO))?;
    let objc = open(OBJC)?;
    Some(Frameworks {
        core_foundation: core_foundation::Symbols::find(&cf)?,
        core_graphics: core_graphics::Symbols::find(&cg)?,
        image_io: image_io::Symbols::find(&io)?,
        objc: objc::Symbols::find(&objc)?,
        _libraries: [cf, cg, io, objc],
    })
}
