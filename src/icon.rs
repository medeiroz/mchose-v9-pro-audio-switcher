//! The app icon, drawn in code: a white headset with its microphone on a
//! rounded badge, green while the headset is on and grey otherwise.

/// Pixel size of the tray icon; Windows scales it down as needed.
pub const TRAY_SIZE: u32 = 32;

/// `size`×`size` RGBA, smooth at any size.
pub fn rgba(size: u32, on: bool) -> Vec<u8> {
    // The shapes live on a 32×32 grid.
    let scale = size as f32 / 32.0;
    let (top, bottom): ([f32; 3], [f32; 3]) = if on {
        ([52.0, 211.0, 153.0], [4.0, 140.0, 100.0])
    } else {
        ([156.0; 3], [100.0; 3])
    };
    // One pixel of smoothing around the edge of a shape.
    let coverage = |distance: f32| (0.5 - distance * scale).clamp(0.0, 1.0);
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (px, py) = ((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
            let white = coverage(headset(px, py));
            for channel in 0..3 {
                let badge = top[channel] + (bottom[channel] - top[channel]) * py / 32.0;
                pixels.push((badge + (255.0 - badge) * white).round() as u8);
            }
            let badge = rounded_box(px - 16.0, py - 16.0, 16.0, 16.0, 8.0);
            pixels.push((coverage(badge) * 255.0).round() as u8);
        }
    }
    pixels
}

/// Signed distance from a point to the headset: negative inside.
fn headset(px: f32, py: f32) -> f32 {
    // Headband: the upper half of a ring.
    let band = if py <= 16.0 {
        ((px - 16.0).hypot(py - 16.0) - 8.75).abs() - 1.6
    } else {
        f32::MAX
    };
    let cup = |cx: f32| rounded_box(px - cx, py - 19.5, 3.0, 4.5, 2.2);
    // Microphone: an arm from the right cup ending in a capsule.
    let arm = segment(px, py, (23.5, 23.0), (21.5, 26.0))
        .min(segment(px, py, (21.5, 26.0), (17.5, 26.2)))
        - 0.85;
    let capsule = segment(px, py, (15.0, 26.2), (17.5, 26.2)) - 1.7;
    band.min(cup(8.5)).min(cup(23.5)).min(arm).min(capsule)
}

/// Signed distance to a rounded rectangle centred on the origin.
fn rounded_box(x: f32, y: f32, half_width: f32, half_height: f32, radius: f32) -> f32 {
    let (dx, dy) = (x.abs() - half_width + radius, y.abs() - half_height + radius);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
}

/// Distance to the line from `a` to `b`.
fn segment(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (vx, vy, wx, wy) = (b.0 - a.0, b.1 - a.1, px - a.0, py - a.1);
    let t = ((wx * vx + wy * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
    (wx - vx * t).hypot(wy - vy * t)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_a_white_headset_on_a_colored_badge_at_any_size() {
        for size in [16, 20, 24, 32, 64, 256] {
            let (on, off) = (rgba(size, true), rgba(size, false));
            assert_eq!(on.len() as u32, size * size * 4);
            // a pixel given by its position on the 32-unit design grid
            let at = |image: &[u8], x: f32, y: f32| {
                let to_pixel = |v: f32| (v * size as f32 / 32.0) as u32;
                let i = ((to_pixel(y) * size + to_pixel(x)) * 4) as usize;
                <[u8; 4]>::try_from(&image[i..i + 4]).unwrap()
            };
            for image in [&on, &off] {
                assert_eq!(at(image, 0.0, 0.0)[3], 0, "rounded corner, {size}");
                assert_eq!(at(image, 31.9, 31.9)[3], 0, "rounded corner, {size}");
                // headband and both ear cups
                for (x, y) in [(16.0, 7.5), (8.5, 19.5), (23.5, 19.5)] {
                    let [r, g, b, a] = at(image, x, y);
                    assert!(a == 255 && r.min(g).min(b) > 180, "white at {x},{y}, {size}");
                }
            }
            // between the cups the badge shows: green while on, grey otherwise
            let [r, g, _, a] = at(&on, 16.0, 17.0);
            assert!(a == 255 && g > r + 80, "green, {size}");
            let [r, g, b, a] = at(&off, 16.0, 17.0);
            assert!(a == 255 && r == g && g == b && r < 180, "grey, {size}");
        }
    }
}
