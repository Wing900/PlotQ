//! Background clear encoding for the ordered target.
//!
//! [`encoded_clear`] converts a straight sRGB8 authored background into the
//! clear value the premultiplied target needs. It is the only rule that turns
//! a background colour into a clear; the route, the contract's
//! [`FinalColorTarget::clear`](super::contract::FinalColorTarget::clear) and
//! both backends call it instead of keeping their own copy.

/// Convert a straight sRGB8 background to the target's encoded clear.
///
/// The clear value is the authored straight background scaled by its own alpha.
/// For an opaque background this is the identity, which is why the same formula
/// serves every opaque frame and leaves it byte-identical. A fully transparent
/// background clears to zero, which keeps the MSAA resolve's division defined
/// under either representation.
pub fn encoded_clear([r, g, b, a]: [u8; 4]) -> wgpu::Color {
    let alpha = f64::from(a) / 255.0;
    let channel = |value: u8| f64::from(value) / 255.0 * alpha;
    wgpu::Color {
        r: channel(r),
        g: channel(g),
        b: channel(b),
        a: alpha,
    }
}

#[cfg(test)]
mod tests {
    use super::encoded_clear;

    #[test]
    fn opaque_background_clear_is_the_straight_value() {
        let clear = encoded_clear([255, 128, 0, 255]);
        assert!((clear.r - 1.0).abs() < 1e-9);
        assert!((clear.g - 128.0 / 255.0).abs() < 1e-9);
        assert!((clear.b - 0.0).abs() < 1e-9);
        assert!((clear.a - 1.0).abs() < 1e-9);
    }

    #[test]
    fn transparent_background_clear_is_zero() {
        let clear = encoded_clear([255, 128, 0, 0]);
        assert_eq!(clear.r, 0.0);
        assert_eq!(clear.g, 0.0);
        assert_eq!(clear.b, 0.0);
        assert_eq!(clear.a, 0.0);
    }

    #[test]
    fn partial_background_clear_is_premultiplied() {
        let clear = encoded_clear([200, 100, 50, 128]);
        let alpha = 128.0 / 255.0;
        assert!((clear.r - 200.0 / 255.0 * alpha).abs() < 1e-12);
        assert!((clear.g - 100.0 / 255.0 * alpha).abs() < 1e-12);
        assert!((clear.b - 50.0 / 255.0 * alpha).abs() < 1e-12);
        assert!((clear.a - alpha).abs() < 1e-12);
    }
}
