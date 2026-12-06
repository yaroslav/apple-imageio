# Changelog

## 0.1.0 (not released yet)

- `is_available()` says whether ImageIO is there. Its frameworks (ImageIO,
  CoreGraphics, CoreFoundation and the Objective-C runtime) are loaded by the
  first call, never linked.
- `info(data)` gives what a file says of its picture without decoding it:
  `Info { width, height, orientation, type_identifier, frames }`, with
  `Info::upright()` for the size once turned.
- `decode(data)` decodes the first picture at its own size, and
  `thumbnail(data, max_side)` at most `max_side` pixels on its longer side:
  upright, in sRGB, as straight 8-bit RGBA
  (`Picture { width, height, pixels }`).
- `Error` is `Unavailable`, `NotAnImage` or `Failed(Failure)`; a `Failure`
  says in a few words why a picture could not be read, and is an error of its
  own too.
- On systems other than macOS the crate builds, and every call says ImageIO is
  unavailable.
- Rust 1.88 or later.
