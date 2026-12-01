//! The app icon, drawn in code: a white headset with its microphone on a
//! rounded badge. The badge's color tells the state: red off, green on, blue
//! with the battery at half or less, yellow with it low, grey when unknown.

use crate::model::Light;

/// Pixel size of the tray icon; Windows scales it down as needed.
pub const TRAY_SIZE: u32 = 32;

/// The colors of one state.
struct Shades {
    /// For the dot in the window.
    flat: [u8; 3],
    /// The badge, shaded from top to bottom.
    top: [u8; 3],
    bottom: [u8; 3],
}

fn shades(light: Light) -> Shades {
    let (flat, top, bottom) = match light {
        Light::Unknown => ([150; 3], [156; 3], [100; 3]),
        Light::Off => ([239, 68, 68], [248, 113, 113], [185, 28, 28]),
        Light::On => ([46, 204, 113], [52, 211, 153], [4, 140, 100]),
        Light::Half => ([59, 130, 246], [96, 165, 250], [29, 78, 216]),
        Light::Low => ([234, 179, 8], [250, 204, 21], [180, 130, 0]),
    };
    Shades { flat, top, bottom }
}

/// The flat color of a state, as red, green and blue.
pub fn color(light: Light) -> [u8; 3] {
    shades(light).flat
}

/// `size`×`size` RGBA, smooth at any size.
pub fn rgba(size: u32, light: Light) -> Vec<u8> {
    // The shapes live on a 32×32 grid.
    let scale = size as f32 / 32.0;
    let Shades { top, bottom, .. } = shades(light);
    let (top, bottom) = (top.map(f32::from), bottom.map(f32::from));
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
    let arm = segment(px, py, (23.5, 23.0), (21.5, 26.0)).min(segment(
        px,
        py,
        (21.5, 26.0),
        (17.5, 26.2),
    )) - 0.85;
    let capsule = segment(px, py, (15.0, 26.2), (17.5, 26.2)) - 1.7;
    band.min(cup(8.5)).min(cup(23.5)).min(arm).min(capsule)
}

/// Signed distance to a rounded rectangle centred on the origin.
fn rounded_box(x: f32, y: f32, half_width: f32, half_height: f32, radius: f32) -> f32 {
    let (dx, dy) = (
        x.abs() - half_width + radius,
        y.abs() - half_height + radius,
    );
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
        use Light::{Half, Low, Off, On, Unknown};
        for size in [16, 20, 24, 32, 64, 256] {
            let images = [Unknown, Off, On, Half, Low].map(|light| (light, rgba(size, light)));
            // a pixel given by its position on the 32-unit design grid
            let at = |image: &[u8], x: f32, y: f32| {
                let to_pixel = |v: f32| (v * size as f32 / 32.0) as u32;
                let i = ((to_pixel(y) * size + to_pixel(x)) * 4) as usize;
                <[u8; 4]>::try_from(&image[i..i + 4]).unwrap()
            };
            for (light, image) in &images {
                assert_eq!(image.len() as u32, size * size * 4);
                assert_eq!(at(image, 0.0, 0.0)[3], 0, "rounded corner, {size}");
                assert_eq!(at(image, 31.9, 31.9)[3], 0, "rounded corner, {size}");
                // headband and both ear cups
                for (x, y) in [(16.0, 7.5), (8.5, 19.5), (23.5, 19.5)] {
                    let [r, g, b, a] = at(image, x, y);
                    assert!(
                        a == 255 && r.min(g).min(b) > 180,
                        "white at {x},{y}, {size}"
                    );
                }
                // between the cups the badge shows the color of the state
                let [r, g, b, a] = at(image, 16.0, 17.0);
                let [r, g, b] = [r, g, b].map(i32::from);
                let right = match light {
                    Unknown => r == g && g == b && r < 180,
                    Off => r > g + 80 && r > b + 80,
                    On => g > r + 80,
                    Half => b > r + 80 && b > g + 40,
                    Low => r > b + 80 && g > b + 80,
                };
                assert!(a == 255 && right, "{light:?} is {r},{g},{b} at {size}");
            }
        }
    }
}
