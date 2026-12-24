//! Package the transparent photograph and a tight head crop for small Windows icons.
use std::{env, fs, path::PathBuf};
use tiny_skia::{Color, FilterQuality, Pixmap, PixmapPaint, Transform};

fn render(photo: &Pixmap, width: u32, height: u32, face: bool) -> Pixmap {
    let mut image = Pixmap::new(width, height).unwrap();
    let w = photo.width() as f32;
    let h = photo.height() as f32;
    let transform = if face {
        image.fill(Color::from_rgba8(204, 214, 220, 255));
        let scale = width as f32 / (w * 0.326);
        Transform::from_row(scale, 0., 0., scale, -w * 0.674 * scale, -h * 0.23 * scale)
    } else {
        Transform::from_scale(width as f32 / w, height as f32 / h)
    };
    let paint = PixmapPaint {
        quality: FilterQuality::Bicubic,
        ..Default::default()
    };
    image.draw_pixmap(0, 0, photo.as_ref(), &paint, transform, None);
    image
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/szimat.png");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let photo = Pixmap::load_png("assets/szimat.png").expect("read mascot");
    let body = render(&photo, 768, 313, false);
    fs::write(out.join("szimat.rgba"), body.data()).unwrap();
    let icon = render(&photo, 256, 256, true);
    fs::write(out.join("icon.rgba"), icon.data()).unwrap();

    let sizes = [256u32, 64, 48, 32, 16];
    let mut ico = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = Vec::new();
    for size in sizes {
        let png = render(&icon, size, size, false).encode_png().unwrap();
        let offset = 6 + sizes.len() * 16 + data.len();
        ico.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        data.extend(png);
    }
    ico.extend(data);
    let path = out.join("szimat.ico");
    fs::write(&path, ico).unwrap();
    winresource::WindowsResource::new()
        .set_icon(path.to_str().unwrap())
        .set("FileDescription", "Szimat | HyMeKo disk usage explorer")
        .set("ProductName", "Szimat")
        .set("CompanyName", "HyMeKo")
        .compile()
        .unwrap();
}
