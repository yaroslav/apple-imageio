//! CoreFoundation: the objects the other frameworks take and give (data,
//! dictionaries, numbers and strings), and the handle that owns a reference
//! to any of them and gives it back.

use std::ffi::{c_char, c_void};
use std::marker::PhantomData;
use std::ptr::{self, NonNull};

use libloading::os::unix::Library;

use super::{Constant, Frameworks, address, constant, function};

/// Any CoreFoundation object: `CFTypeRef`.
pub(super) type Object = *const c_void;
/// `CFIndex`.
type Index = isize;

/// `kCFNumberSInt64Type`.
const SINT64: Index = 4;
/// `kCFStringEncodingUTF8`.
const UTF8: u32 = 0x0800_0100;

/// The functions and constants of CoreFoundation used here, with the
/// signatures its headers declare (`CFIndex` is `isize`, `Boolean` `u8`,
/// `CFTypeID` `usize`, `CFStringEncoding` `u32`).
pub(super) struct Symbols {
    release: unsafe extern "C" fn(Object),
    get_type_id: unsafe extern "C" fn(Object) -> usize,
    number_type_id: unsafe extern "C" fn() -> usize,
    data_create: unsafe extern "C" fn(Object, *const u8, Index) -> Object,
    dictionary_create: unsafe extern "C" fn(
        Object,
        *const Object,
        *const Object,
        Index,
        *const c_void,
        *const c_void,
    ) -> Object,
    dictionary_get_value: unsafe extern "C" fn(Object, Object) -> Object,
    number_create:
        unsafe extern "C" fn(Object, Index, *const c_void) -> Object,
    number_get_value: unsafe extern "C" fn(Object, Index, *mut c_void) -> u8,
    string_get_length: unsafe extern "C" fn(Object) -> Index,
    string_get_maximum_size_for_encoding:
        unsafe extern "C" fn(Index, u32) -> Index,
    string_get_c_string:
        unsafe extern "C" fn(Object, *mut c_char, Index, u32) -> u8,
    /// `kCFBooleanTrue`.
    yes: Constant,
    /// `kCFTypeDictionaryKeyCallBacks`, by address.
    key_callbacks: Constant,
    /// `kCFTypeDictionaryValueCallBacks`, by address.
    value_callbacks: Constant,
}

impl Symbols {
    /// What of CoreFoundation is used here, found in `library`; `None` when
    /// any of it isn't there.
    pub(super) fn find(library: &Library) -> Option<Symbols> {
        // SAFETY: each function is found by its name with the type
        // CoreFoundation's headers declare for it (see `Symbols`), and the
        // one constant read, `kCFBooleanTrue`, is one they declare as an
        // `extern const` `CFBooleanRef`, set as the framework loads.
        unsafe {
            Some(Symbols {
                release: function(library, b"CFRelease\0")?,
                get_type_id: function(library, b"CFGetTypeID\0")?,
                number_type_id: function(library, b"CFNumberGetTypeID\0")?,
                data_create: function(library, b"CFDataCreate\0")?,
                dictionary_create: function(
                    library,
                    b"CFDictionaryCreate\0",
                )?,
                dictionary_get_value: function(
                    library,
                    b"CFDictionaryGetValue\0",
                )?,
                number_create: function(library, b"CFNumberCreate\0")?,
                number_get_value: function(library, b"CFNumberGetValue\0")?,
                string_get_length: function(library, b"CFStringGetLength\0")?,
                string_get_maximum_size_for_encoding: function(
                    library,
                    b"CFStringGetMaximumSizeForEncoding\0",
                )?,
                string_get_c_string: function(
                    library,
                    b"CFStringGetCString\0",
                )?,
                yes: constant(library, b"kCFBooleanTrue\0")?,
                key_callbacks: address(
                    library,
                    b"kCFTypeDictionaryKeyCallBacks\0",
                )?,
                value_callbacks: address(
                    library,
                    b"kCFTypeDictionaryValueCallBacks\0",
                )?,
            })
        }
    }
}

// The kinds of CoreFoundation object a handle holds.

/// `CFDataRef`: bytes.
pub(crate) enum Data {}
/// `CFDictionaryRef`, its keys and values all CoreFoundation objects, each
/// of which has a type: ImageIO's dictionaries of properties, and those
/// made by [`Frameworks::dictionary`].
pub(crate) enum Dictionary {}
/// `CFNumberRef`.
pub(super) enum Number {}

/// One reference, owned, to a CoreFoundation object of kind `K`, never
/// null, released when dropped.
pub(crate) struct Owned<'f, K> {
    object: NonNull<c_void>,
    frameworks: &'f Frameworks,
    kind: PhantomData<K>,
}

impl<'f, K> Owned<'f, K> {
    /// Takes over `object`; `None` for null, which is what a function that
    /// creates or copies gives when it fails, and which is never released
    /// (CoreFoundation stops the process when asked to release null).
    ///
    /// # Safety
    /// `object` must be null, or a reference the caller owns (from a
    /// function that creates or copies) to an object of kind `K`.
    pub(super) unsafe fn new(
        frameworks: &'f Frameworks,
        object: Object,
    ) -> Option<Owned<'f, K>> {
        NonNull::new(object.cast_mut()).map(|object| Owned {
            object,
            frameworks,
            kind: PhantomData,
        })
    }

    pub(super) fn get(&self) -> Object {
        self.object.as_ptr().cast_const()
    }
}

impl<K> Drop for Owned<'_, K> {
    fn drop(&mut self) {
        // SAFETY: an object, not null, whose one owned reference is given
        // back once, here.
        unsafe { (self.frameworks.core_foundation.release)(self.get()) }
    }
}

impl Frameworks {
    /// A copy of `bytes`; `None` when CoreFoundation can't make one.
    pub(crate) fn data(&self, bytes: &[u8]) -> Option<Owned<'_, Data>> {
        let len = Index::try_from(bytes.len()).ok()?;
        // SAFETY: `bytes` holds `len` bytes to read, which CFDataCreate
        // copies before it returns; a null allocator is the default one.
        let data = unsafe {
            (self.core_foundation.data_create)(
                ptr::null(),
                bytes.as_ptr(),
                len,
            )
        };
        // SAFETY: CFDataCreate gives data the caller owns, or null.
        unsafe { Owned::new(self, data) }
    }

    /// `n` as a number; `None` when CoreFoundation can't make one.
    pub(super) fn number(&self, n: i64) -> Option<Owned<'_, Number>> {
        // SAFETY: the number type says what `n` is, which CFNumberCreate
        // copies; a null allocator is the default one.
        let number = unsafe {
            (self.core_foundation.number_create)(
                ptr::null(),
                SINT64,
                (&raw const n).cast(),
            )
        };
        // SAFETY: CFNumberCreate gives a number the caller owns, or null.
        unsafe { Owned::new(self, number) }
    }

    /// `kCFBooleanTrue`, an object that lives as long as the process.
    pub(super) fn yes(&self) -> Object {
        self.core_foundation.yes.get()
    }

    /// A dictionary taking each of `keys` to the value at its place in
    /// `values`, with a reference of its own to every one of them; `None`
    /// when CoreFoundation can't make one.
    ///
    /// # Safety
    /// Every key and value must be a CoreFoundation object alive during the
    /// call.
    pub(super) unsafe fn dictionary<const N: usize>(
        &self,
        keys: &[Object; N],
        values: &[Object; N],
    ) -> Option<Owned<'_, Dictionary>> {
        let cf = &self.core_foundation;
        let len = Index::try_from(N).ok()?;
        // SAFETY: as many keys as values, `len`, all objects alive through
        // the call (as the caller promises), and the callbacks that retain
        // and release objects of any type; a null allocator is the default
        // one.
        let dictionary = unsafe {
            (cf.dictionary_create)(
                ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                len,
                cf.key_callbacks.get(),
                cf.value_callbacks.get(),
            )
        };
        // SAFETY: CFDictionaryCreate gives a dictionary the caller owns, or
        // null; its keys and values are the objects given.
        unsafe { Owned::new(self, dictionary) }
    }

    /// The text of `string`, as UTF-8: empty when it can't be had.
    ///
    /// # Safety
    /// `string` must be a `CFString` that stays alive during the call.
    pub(super) unsafe fn text(&self, string: Object) -> String {
        let cf = &self.core_foundation;
        // SAFETY: a string, as the caller promises.
        let len = unsafe { (cf.string_get_length)(string) };
        // SAFETY: two numbers; no object is read.
        let most =
            unsafe { (cf.string_get_maximum_size_for_encoding)(len, UTF8) };
        // One more byte for the NUL.
        let Some(room) = most.checked_add(1) else {
            return String::new();
        };
        let Ok(bytes) = usize::try_from(room) else {
            return String::new();
        };
        let mut buffer = vec![0u8; bytes];
        // SAFETY: a string, as the caller promises, and a buffer of `room`
        // bytes to write, which is what it is told.
        let whole = unsafe {
            (cf.string_get_c_string)(
                string,
                buffer.as_mut_ptr().cast(),
                room,
                UTF8,
            )
        };
        if whole == 0 {
            return String::new();
        }
        let end = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
        buffer.truncate(end);
        String::from_utf8(buffer).unwrap_or_default()
    }

    /// The whole number `dictionary` holds for `key`, if it holds a number
    /// there that fits 64 bits exactly.
    ///
    /// # Safety
    /// `key` must be a CoreFoundation object alive during the call.
    pub(super) unsafe fn whole_number_in(
        &self,
        dictionary: &Owned<'_, Dictionary>,
        key: Object,
    ) -> Option<i64> {
        let cf = &self.core_foundation;
        // SAFETY: a dictionary and a key, an object as the caller promises.
        // The value is the dictionary's own (null when it has none), alive
        // while `dictionary`, borrowed for this call, is.
        let value =
            unsafe { (cf.dictionary_get_value)(dictionary.get(), key) };
        if value.is_null() {
            return None;
        }
        // SAFETY: an object (a `Dictionary` holds CoreFoundation objects
        // only, each of which has a type), and a function of no arguments.
        let number =
            unsafe { (cf.get_type_id)(value) == (cf.number_type_id)() };
        if !number {
            return None;
        }
        let mut n: i64 = 0;
        // SAFETY: a number, and room for the 64-bit integer asked for.
        let exact = unsafe {
            (cf.number_get_value)(
                value,
                SINT64,
                (&raw mut n).cast::<c_void>(),
            )
        };
        (exact != 0).then_some(n)
    }
}
