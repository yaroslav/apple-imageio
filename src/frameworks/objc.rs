//! The Objective-C runtime: the autorelease pools the frameworks put what
//! they make for a while into.

use std::ffi::c_void;

use libloading::os::unix::Library;

use super::{Frameworks, function};

/// The functions of the Objective-C runtime used here, with the signatures
/// its headers declare.
pub(super) struct Symbols {
    autorelease_pool_push: unsafe extern "C" fn() -> *mut c_void,
    autorelease_pool_pop: unsafe extern "C" fn(*mut c_void),
}

impl Symbols {
    /// What of the Objective-C runtime is used here, found in `library`;
    /// `None` when any of it isn't there.
    pub(super) fn find(library: &Library) -> Option<Symbols> {
        // SAFETY: each function is found by its name with the type the
        // runtime's headers declare for it (see `Symbols`).
        unsafe {
            Some(Symbols {
                autorelease_pool_push: function(
                    library,
                    b"objc_autoreleasePoolPush\0",
                )?,
                autorelease_pool_pop: function(
                    library,
                    b"objc_autoreleasePoolPop\0",
                )?,
            })
        }
    }
}

impl Frameworks {
    /// `work` run in an autorelease pool: what the frameworks autorelease
    /// during it is let go when it ends, even on a thread that has no pool
    /// of its own (where it would wait for the thread to end). Pools are
    /// popped in the order they must be, the last pushed first, as each is
    /// popped by the call that pushed it, also when `work` panics.
    pub(crate) fn in_pool<R>(
        &self,
        work: impl FnOnce(&Frameworks) -> R,
    ) -> R {
        struct Popped<'f> {
            token: *mut c_void,
            frameworks: &'f Frameworks,
        }
        impl Drop for Popped<'_> {
            fn drop(&mut self) {
                // SAFETY: the token of the pool pushed last on this thread
                // and not popped yet: every pool pushed since was pushed by
                // a call within `work`, which has popped it.
                unsafe {
                    (self.frameworks.objc.autorelease_pool_pop)(self.token)
                }
            }
        }
        // SAFETY: no arguments; the token is popped once, on this thread,
        // when `popped` is dropped (a raw pointer keeps it from moving to
        // another thread).
        let token = unsafe { (self.objc.autorelease_pool_push)() };
        let popped = Popped {
            token,
            frameworks: self,
        };
        let result = work(self);
        drop(popped);
        result
    }
}
