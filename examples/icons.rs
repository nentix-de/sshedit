//! Regenerates all icon files from `src/icon.rs` and the disk image background: `cargo run --example icons`
//! The macOS .icns file is only written on macOS (it needs `iconutil`).

use sshedit::icon;
use std::fs;
use std::path::Path;
use std::process::Command;

/// Transparent border of macOS app icons (824 of 1024 pixels are used).
const MACOS_MARGIN: f32 = 100.0 / 1024.0;

fn save_png(path: &Path, size: u32, margin: f32) {
    let rgba = icon::render(size, margin);
    image::save_buffer(path, &rgba, size, size, image::ColorType::Rgba8).unwrap();
}

/// An .ico file is a small directory followed by one PNG per size.
fn write_ico(path: &Path, temp: &Path) {
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 128, 256];
    let images: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&size| {
            let png = temp.join("ico.png");
            save_png(&png, size, 0.0);
            fs::read(png).unwrap()
        })
        .collect();
    let mut file = vec![0, 0, 1, 0];
    file.extend((sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (size, image) in sizes.iter().zip(&images) {
        let side = (size % 256) as u8; // 0 means 256
        file.extend([side, side, 0, 0, 1, 0, 32, 0]);
        file.extend((image.len() as u32).to_le_bytes());
        file.extend(offset.to_le_bytes());
        offset += image.len() as u32;
    }
    images.iter().for_each(|image| file.extend(image));
    fs::write(path, file).unwrap();
}

/// Background of the disk image window: a plain surface with an arrow from the
/// app to the Applications folder. `scale` is 2 for high-resolution displays.
fn save_dmg_background(path: &Path, scale: u32) {
    const SURFACE: [f32; 3] = [240.0, 239.0, 235.0];
    const ARROW: [f32; 3] = [150.0, 148.0, 142.0];
    let (width, height) = (540 * scale, 400 * scale);
    // Shaft and both halves of the arrow head
    let lines = [
        ((242.0, 160.0), (298.0, 160.0)),
        ((280.0, 142.0), (298.0, 160.0)),
        ((280.0, 178.0), (298.0, 160.0)),
    ];
    let distance = |x: f32, y: f32, ((ax, ay), (bx, by)): ((f32, f32), (f32, f32))| {
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (x - ax - t * dx).hypot(y - ay - t * dy)
    };
    let mut rgb = Vec::with_capacity((width * height * 3) as usize);
    for row in 0..height {
        for column in 0..width {
            let (x, y) = ((column as f32 + 0.5) / scale as f32, (row as f32 + 0.5) / scale as f32);
            let nearest = lines.iter().map(|&line| distance(x, y, line)).fold(f32::MAX, f32::min);
            let cover = ((2.5 - nearest) * scale as f32 + 0.5).clamp(0.0, 1.0);
            rgb.extend((0..3).map(|i| (SURFACE[i] + (ARROW[i] - SURFACE[i]) * cover).round() as u8));
        }
    }
    image::save_buffer(path, &rgb, width, height, image::ColorType::Rgb8).unwrap();
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = root.join("assets").join("icon");
    let temp = std::env::temp_dir().join(format!("sshedit-icons-{}", std::process::id()));
    let iconset = temp.join("sshedit.iconset");
    fs::create_dir_all(&iconset).unwrap();
    fs::create_dir_all(&out).unwrap();

    fs::write(out.join("sshedit.svg"), icon::svg()).unwrap();
    write_ico(&out.join("sshedit.ico"), &temp);
    let packaging = root.join("packaging").join("macos");
    save_dmg_background(&packaging.join("dmg-background.png"), 1);
    save_dmg_background(&packaging.join("dmg-background@2x.png"), 2);
    if cfg!(target_os = "macos") {
        for size in [16, 32, 128, 256, 512] {
            save_png(&iconset.join(format!("icon_{size}x{size}.png")), size, MACOS_MARGIN);
            save_png(
                &iconset.join(format!("icon_{size}x{size}@2x.png")),
                size * 2,
                MACOS_MARGIN,
            );
        }
        let status = Command::new("iconutil")
            .args(["-c", "icns", "-o"])
            .arg(out.join("sshedit.icns"))
            .arg(&iconset)
            .status()
            .unwrap();
        assert!(status.success(), "iconutil failed");
    }
    fs::remove_dir_all(&temp).unwrap();
    println!("Icons written to {}", out.display());
}
