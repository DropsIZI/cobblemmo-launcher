use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use image::imageops::{crop_imm, flip_horizontal, overlay, resize, FilterType};
use image::{DynamicImage, ImageFormat, RgbaImage};
use reqwest::Client;
use serde::Serialize;
use std::io::Cursor;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct SkinPayload {
    pub head: String,
    pub body: String,
    pub source: String, // "premium" | "custom" | "default"
}

fn to_data_uri(img: &RgbaImage) -> Result<String, String> {
    let mut buf = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img.clone())
        .write_to(&mut buf, ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(buf.into_inner())
    ))
}

fn render_head(tex: &RgbaImage, scale: u32) -> RgbaImage {
    let mut head = RgbaImage::new(8, 8);
    let base = crop_imm(tex, 8, 8, 8, 8).to_image();
    let hat = crop_imm(tex, 40, 8, 8, 8).to_image();
    overlay(&mut head, &base, 0, 0);
    overlay(&mut head, &hat, 0, 0);
    resize(&head, 8 * scale, 8 * scale, FilterType::Nearest)
}

fn render_body(tex: &RgbaImage, scale: u32) -> RgbaImage {
    let legacy = tex.height() < 64;
    let mut head = RgbaImage::new(8, 8);
    overlay(&mut head, &crop_imm(tex, 8, 8, 8, 8).to_image(), 0, 0);
    overlay(&mut head, &crop_imm(tex, 40, 8, 8, 8).to_image(), 0, 0);

    let body = crop_imm(tex, 20, 20, 8, 12).to_image();
    let r_arm = crop_imm(tex, 44, 20, 4, 12).to_image();
    let r_leg = crop_imm(tex, 4, 20, 4, 12).to_image();
    let l_arm = if legacy {
        flip_horizontal(&r_arm)
    } else {
        crop_imm(tex, 36, 52, 4, 12).to_image()
    };
    let l_leg = if legacy {
        flip_horizontal(&r_leg)
    } else {
        crop_imm(tex, 20, 52, 4, 12).to_image()
    };

    let mut canvas = RgbaImage::new(16, 32);
    overlay(&mut canvas, &head, 4, 0);
    overlay(&mut canvas, &r_arm, 0, 8);
    overlay(&mut canvas, &body, 4, 8);
    overlay(&mut canvas, &l_arm, 12, 8);
    overlay(&mut canvas, &r_leg, 4, 20);
    overlay(&mut canvas, &l_leg, 8, 20);

    resize(&canvas, 16 * scale, 32 * scale, FilterType::Nearest)
}

async fn fetch_mojang_skin(client: &Client, uuid_str: &str) -> Option<RgbaImage> {
    let clean = uuid_str.replace('-', "");
    if clean.len() < 16 {
        return None;
    }
    let profile_url = format!(
        "https://sessionserver.mojang.com/session/minecraft/profile/{}",
        clean
    );
    let resp = client.get(profile_url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let val: serde_json::Value = resp.json().await.ok()?;
    let props = val.get("properties")?.as_array()?;
    let tex_b64 = props
        .iter()
        .find(|p| p.get("name").and_then(|n| n.as_str()) == Some("textures"))?
        .get("value")?
        .as_str()?;
    let decoded = STANDARD.decode(tex_b64).ok()?;
    let tex_json: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
    let skin_url = tex_json
        .get("textures")?
        .get("SKIN")?
        .get("url")?
        .as_str()?;
    let img_bytes = client.get(skin_url).send().await.ok()?.bytes().await.ok()?;
    image::load_from_memory(&img_bytes).ok().map(|i| i.to_rgba8())
}

fn default_steve() -> RgbaImage {
    let bundled = include_bytes!("../../src/assets/brand/steve.png");
    image::load_from_memory(bundled)
        .map(|i| i.to_rgba8())
        .unwrap_or_else(|_| RgbaImage::from_pixel(64, 64, image::Rgba([140, 110, 90, 255])))
}

pub async fn resolve_skin_payload(
    client: &Client,
    game_dir: &Path,
    uuid_str: Option<&str>,
    is_premium: bool,
) -> SkinPayload {
    let custom_path = game_dir.join("skin.png");
    let (tex, source) = if custom_path.exists() {
        match image::open(&custom_path) {
            Ok(im) => (im.to_rgba8(), "custom"),
            Err(_) => (default_steve(), "default"),
        }
    } else if is_premium {
        if let Some(u) = uuid_str {
            match fetch_mojang_skin(client, u).await {
                Some(im) => (im, "premium"),
                None => (default_steve(), "default"),
            }
        } else {
            (default_steve(), "default")
        }
    } else {
        (default_steve(), "default")
    };

    SkinPayload {
        head: to_data_uri(&render_head(&tex, 8)).unwrap_or_default(),
        body: to_data_uri(&render_body(&tex, 10)).unwrap_or_default(),
        source: source.to_string(),
    }
}
