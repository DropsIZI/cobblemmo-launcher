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
    pub raw_skin: String,
    pub cape: Option<String>,
    pub model: String,  // "default" | "slim"
    pub source: String, // "premium" | "custom" | "default"
    pub cape_source: String, // "mojang" | "custom" | "none"
}

struct MojangTextures {
    skin_url: Option<String>,
    skin_model: String,
    cape_url: Option<String>,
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

fn parse_mojang_textures_value(tex_b64: &str) -> Option<MojangTextures> {
    let decoded = STANDARD.decode(tex_b64).ok()?;
    let tex_json: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
    let skin_obj = tex_json.pointer("/textures/SKIN");
    let skin_url = skin_obj
        .and_then(|s| s.get("url"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let skin_model = skin_obj
        .and_then(|s| s.pointer("/metadata/model"))
        .and_then(|v| v.as_str())
        .filter(|m| *m == "slim")
        .unwrap_or("default")
        .to_string();
    let cape_url = tex_json
        .pointer("/textures/CAPE/url")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    Some(MojangTextures {
        skin_url,
        skin_model,
        cape_url,
    })
}

async fn fetch_mojang_textures(client: &Client, uuid_str: &str) -> Option<MojangTextures> {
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
    parse_mojang_textures_value(tex_b64)
}

async fn download_rgba(client: &Client, url: &str) -> Option<RgbaImage> {
    let bytes = client.get(url).send().await.ok()?.bytes().await.ok()?;
    image::load_from_memory(&bytes).ok().map(|i| i.to_rgba8())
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
    let custom_skin = game_dir.join("skin.png");
    let custom_cape = game_dir.join("cape.png");

    let mojang_meta = if is_premium {
        if let Some(u) = uuid_str {
            fetch_mojang_textures(client, u).await
        } else {
            None
        }
    } else {
        None
    };

    // Resolve skin texture
    let (tex, model, source) = if custom_skin.exists() {
        match image::open(&custom_skin) {
            Ok(im) => (im.to_rgba8(), "default".to_string(), "custom"),
            Err(_) => (default_steve(), "default".to_string(), "default"),
        }
    } else if let Some(ref meta) = mojang_meta {
        if let Some(ref url) = meta.skin_url {
            match download_rgba(client, url).await {
                Some(im) => (im, meta.skin_model.clone(), "premium"),
                None => (default_steve(), "default".to_string(), "default"),
            }
        } else {
            (default_steve(), "default".to_string(), "default")
        }
    } else {
        (default_steve(), "default".to_string(), "default")
    };

    // Resolve cape texture (custom cape.png > official Mojang cape)
    let (cape_uri, cape_source) = if custom_cape.exists() {
        match image::open(&custom_cape) {
            Ok(im) => (to_data_uri(&im.to_rgba8()).ok(), "custom"),
            Err(_) => (None, "none"),
        }
    } else if let Some(ref meta) = mojang_meta {
        if let Some(ref url) = meta.cape_url {
            match download_rgba(client, url).await {
                Some(im) => (to_data_uri(&im).ok(), "mojang"),
                None => (None, "none"),
            }
        } else {
            (None, "none")
        }
    } else {
        (None, "none")
    };

    let raw_skin = to_data_uri(&tex).unwrap_or_default();

    SkinPayload {
        head: to_data_uri(&render_head(&tex, 8)).unwrap_or_default(),
        body: to_data_uri(&render_body(&tex, 10)).unwrap_or_default(),
        raw_skin,
        cape: cape_uri,
        model,
        source: source.to_string(),
        cape_source: cape_source.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mojang_textures_parses_slim_skin_and_cape() {
        let json = serde_json::json!({
            "textures": {
                "SKIN": {
                    "url": "https://textures.minecraft.net/texture/skin123",
                    "metadata": { "model": "slim" }
                },
                "CAPE": {
                    "url": "https://textures.minecraft.net/texture/cape456"
                }
            }
        });
        let b64 = STANDARD.encode(json.to_string().as_bytes());
        let parsed = parse_mojang_textures_value(&b64).expect("should parse");
        assert_eq!(
            parsed.skin_url.as_deref(),
            Some("https://textures.minecraft.net/texture/skin123")
        );
        assert_eq!(parsed.skin_model, "slim");
        assert_eq!(
            parsed.cape_url.as_deref(),
            Some("https://textures.minecraft.net/texture/cape456")
        );
    }
}
