//! Regenerates `assets/orangelink.ico`, `assets/icon.png`, and the browser
//! extension icons (`extension/icon48.png`, `extension/icon128.png`) from `src/icon.rs`:
//! `cargo run --example gen_icon`

#[path = "../src/icon.rs"]
mod icon;

use image::codecs::ico::{IcoEncoder, IcoFrame};

fn main() {
    std::fs::create_dir_all("assets").unwrap();
    icon::render(512).save("assets/icon.png").unwrap();
    let frames: Vec<IcoFrame> = [16, 24, 32, 48, 64, 128, 256]
        .into_iter()
        .map(|s| {
            let img = icon::render(s);
            IcoFrame::as_png(img.as_raw(), s, s, image::ExtendedColorType::Rgba8).unwrap()
        })
        .collect();
    let file = std::fs::File::create("assets/orangelink.ico").unwrap();
    IcoEncoder::new(file).encode_images(&frames).unwrap();
    if std::path::Path::new("extension").is_dir() {
        icon::render(48).save("extension/icon48.png").unwrap();
        icon::render(128).save("extension/icon128.png").unwrap();
    }
    println!("wrote assets/orangelink.ico, assets/icon.png, and extension icons");
}
