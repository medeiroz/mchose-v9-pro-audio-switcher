//! The tray icon, drawn in code.

pub const SIZE: u32 = 32;

/// A headset as 32×32 RGBA: green while on, grey while off or unknown.
pub fn rgba(on: bool) -> Vec<u8> {
    let [r, g, b] = if on { [46, 204, 113] } else { [150, 150, 150] };
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // One pixel of smoothing around the edge of the shape.
            let alpha = ((0.5 - distance(px, py)).clamp(0.0, 1.0) * 255.0).round() as u8;
            pixels.extend([r, g, b, alpha]);
        }
    }
    pixels
}

/// Signed distance from a point to the headset: negative inside.
fn distance(px: f32, py: f32) -> f32 {
    // Headband: the upper half of a ring.
    let band = if py <= 17.0 {
        ((px - 16.0).hypot(py - 17.0) - 12.0).abs() - 1.75
    } else {
        f32::MAX
    };
    // Ear cups: rounded rectangles.
    let cup = |cx: f32| {
        let (dx, dy) = ((px - cx).abs() - 1.5, (py - 21.5).abs() - 4.0);
        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - 2.0
    };
    band.min(cup(6.5)).min(cup(25.5))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_is_colored_and_off_is_grey() {
        let (on, off) = (rgba(true), rgba(false));
        assert_eq!((on.len(), off.len()), (4096, 4096));
        assert!(off.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2]));
        assert!(on.chunks(4).any(|p| p[3] > 0 && p[0] != p[1]));
        // a headset, not a filled square: the middle and the corners are empty
        let alpha = |x: usize, y: usize| on[(y * 32 + x) * 4 + 3];
        assert_eq!((alpha(0, 0), alpha(16, 20), alpha(31, 31)), (0, 0, 0));
        assert_eq!((alpha(16, 5), alpha(7, 21), alpha(24, 21)), (255, 255, 255));
    }
}
