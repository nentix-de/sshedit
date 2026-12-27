//! The key symbol, defined once and used everywhere: sidebar, About dialog, window,
//! Dock, Windows executable and README. Run `cargo run --example icons` after changing it.
//!
//! Coordinates are in a 24 x 24 box.

/// Center of the ring
pub const RING_CENTER: [f32; 2] = [7.25, 12.0];
/// Radius of the ring, measured to the middle of its stroke
pub const RING_RADIUS: f32 = 4.0;
/// Stroke width of the ring
pub const STROKE: f32 = 2.2;
/// Shaft and teeth as rectangles: left, top, right, bottom
pub const BARS: [[f32; 4]; 3] = [
    [11.25, 10.9, 21.85, 13.1],
    [15.6, 10.9, 17.8, 16.2],
    [19.65, 10.9, 21.85, 16.9],
];
pub const BOX: f32 = 24.0;

/// Tile behind the key and the key itself
pub const DARK: [u8; 3] = [0x1C, 0x1C, 0x1B];
pub const LIGHT: [u8; 3] = [0xF3, 0xF2, 0xEE];
/// Corner radius of the tile relative to its width
pub const TILE_RADIUS: f32 = 0.225;
/// Size of the 24 x 24 box relative to the tile
pub const KEY_SCALE: f32 = 0.74;

/// Distance to the edge of the key, negative inside.
fn key_distance(x: f32, y: f32) -> f32 {
    let ring = ((x - RING_CENTER[0]).hypot(y - RING_CENTER[1]) - RING_RADIUS).abs() - STROKE / 2.0;
    BARS.iter()
        .map(|[l, t, r, b]| (l - x).max(x - r).max(t - y).max(y - b))
        .fold(ring, f32::min)
}

/// Draws the app icon with smooth edges as RGBA. `margin` is the transparent border
/// relative to the image size (macOS expects one, Windows does not).
pub fn render(size: u32, margin: f32) -> Vec<u8> {
    let n = size as f32;
    let tile = n * (1.0 - 2.0 * margin);
    let radius = tile * TILE_RADIUS;
    let unit = tile * KEY_SCALE / BOX;
    let coverage = |distance: f32| (0.5 - distance).clamp(0.0, 1.0);
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - n / 2.0, y as f32 + 0.5 - n / 2.0);
            let (qx, qy) = (dx.abs() - tile / 2.0 + radius, dy.abs() - tile / 2.0 + radius);
            let tile_distance = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
            let key = coverage(key_distance(dx / unit + BOX / 2.0, dy / unit + BOX / 2.0) * unit);
            for (dark, light) in DARK.into_iter().zip(LIGHT) {
                rgba.push((dark as f32 + (light as f32 - dark as f32) * key).round() as u8);
            }
            rgba.push((coverage(tile_distance) * 255.0).round() as u8);
        }
    }
    rgba
}

/// The app icon as SVG.
pub fn svg() -> String {
    let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    let (size, scale) = (256.0, 256.0 * KEY_SCALE / BOX);
    let offset = size * (1.0 - KEY_SCALE) / 2.0;
    let bars: String = BARS
        .iter()
        .map(|[l, t, r, b]| {
            format!(
                "    <rect x=\"{l}\" y=\"{t}\" width=\"{:.2}\" height=\"{:.2}\"/>\n",
                r - l,
                b - t
            )
        })
        .collect();
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {size} {size}\">\n  \
         <rect width=\"{size}\" height=\"{size}\" rx=\"{:.1}\" fill=\"{}\"/>\n  \
         <g transform=\"translate({offset:.2} {offset:.2}) scale({scale:.4})\" fill=\"{light}\">\n    \
         <circle cx=\"{}\" cy=\"{}\" r=\"{RING_RADIUS}\" fill=\"none\" stroke=\"{light}\" stroke-width=\"{STROKE}\"/>\n\
         {bars}  </g>\n</svg>\n",
        size * TILE_RADIUS,
        hex(DARK),
        RING_CENTER[0],
        RING_CENTER[1],
        light = hex(LIGHT),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rendered_icon_has_tile_and_key() {
        let n = 64;
        let rgba = render(n, 0.0);
        let pixel = |x: u32, y: u32| &rgba[((y * n + x) * 4) as usize..][..4];
        assert_eq!(pixel(0, 0)[3], 0, "rounded corner is transparent");
        assert_eq!(pixel(32, 5), [0x1C, 0x1C, 0x1B, 255]);
        assert_eq!(pixel(38, 32), [0xF3, 0xF2, 0xEE, 255], "shaft of the key");
    }
}
