//! Pixels as CoreGraphics draws them, made straight: CoreGraphics draws
//! RGBA only with the colours premultiplied by alpha.

/// What every pixel holds before the picture is drawn over it: white with
/// no alpha, which a premultiplied pixel never is (with no alpha it has no
/// colour). A pixel still holding it was never drawn: ImageIO hands out a
/// picture that draws nothing when its data can't be decoded.
pub(crate) const UNDRAWN: [u8; 4] = [255, 255, 255, 0];

/// Divides each pixel's colours by its alpha, in place, rounding to the
/// nearest. False, part done, when a pixel was never drawn.
pub(crate) fn straighten(pixels: &mut [u8]) -> bool {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        match pixel[3] {
            255 => {}
            0 if *pixel == UNDRAWN => return false,
            0 => {}
            alpha => {
                let alpha = u16::from(alpha);
                for colour in &mut pixel[..3] {
                    let straight =
                        (u16::from(*colour) * 255 + alpha / 2) / alpha;
                    *colour = straight.min(255) as u8;
                }
            }
        }
    }
    true
}
