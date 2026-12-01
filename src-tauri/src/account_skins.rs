use base64::{engine::general_purpose::STANDARD, Engine as _};
use reqwest::{multipart, Client, Response};
use serde_json::{json, Value};
use std::time::Duration;

type Result<T> = std::result::Result<T, String>;

const PROFILE: &str = "https://api.minecraftservices.com/minecraft/profile";

fn client() -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("ZaviraStudios/CobbleLauncher/2.0.0")
        .build()
        .map_err(|_| "minecraftNetworkError".into())
}

async fn checked(response: std::result::Result<Response, reqwest::Error>) -> Result<Response> {
    let response = response.map_err(|_| "minecraftNetworkError".to_string())?;

    let status = response.status();

    if !status.is_success() {
        return Err(match status.as_u16() {
            401 => "minecraftSessionExpired",
            403 => "minecraftAccessDenied",
            429 => "minecraftRateLimited",
            _ => "minecraftRequestFailed",
        }
        .into());
    }

    Ok(response)
}

async fn get_profile(token: &str) -> Result<Value> {
    checked(client()?.get(PROFILE).bearer_auth(token).send().await)
        .await?
        .json()
        .await
        .map_err(|_| "minecraftInvalidResponse".into())
}

fn normalize(items: &Value) -> Vec<Value> {
    let mut result = items.as_array().cloned().unwrap_or_default();

    for item in &mut result {
        if let Some(state) = item["state"].as_str() {
            item["state"] = json!(state.to_ascii_lowercase());
        }

        if let Some(url) = item["url"].as_str() {
            if let Some(rest) = url.strip_prefix("http://textures.minecraft.net/") {
                item["url"] = json!(format!("https://textures.minecraft.net/{rest}"));
            }
        }
    }

    result
}

pub async fn get_account_skin(token: &str) -> Result<Value> {
    let profile = get_profile(token).await?;
    Ok(json!(normalize(&profile["skins"])))
}

async fn download_cape_texture(url: &str) -> Result<String> {
    let url = reqwest::Url::parse(url).map_err(|_| "invalidCapeTexture".to_string())?;

    if url.scheme() != "https"
        || url.host_str() != Some("textures.minecraft.net")
        || !url.path().starts_with("/texture/")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err("invalidCapeTexture".into());
    }

    const MAX_SIZE: usize = 2 * 1024 * 1024;

    let mut response = checked(client()?.get(url).send().await).await?;

    let mut bytes = Vec::new();

    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "minecraftNetworkError".to_string())?
    {
        if bytes.len() + chunk.len() > MAX_SIZE {
            return Err("invalidCapeTexture".into());
        }

        bytes.extend_from_slice(&chunk);
    }

    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err("invalidCapeTexture".into());
    }

    Ok(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}

pub async fn get_account_capes(token: &str) -> Result<Value> {
    let profile = get_profile(token).await?;
    let mut capes = normalize(&profile["capes"]);

    for cape in &mut capes {
        let url = cape["url"].as_str().unwrap_or_default().to_owned();

        match download_cape_texture(&url).await {
            Ok(data) => {
                cape["textureData"] = json!(data);
            }
            Err(error) => {
                eprintln!("[Capes] Texture error: {error}");
            }
        }
    }

    Ok(json!({
        "success": true,
        "count": capes.len(),
        "capes": capes
    }))
}

pub async fn update_account_skin(token: &str, input: &Value) -> Result<Value> {
    let model = input["model"].as_str().ok_or("invalidSkinModel")?;

    let variant = match model {
        "steve" => "classic",
        "alex" => "slim",
        _ => return Err("invalidSkinModel".into()),
    };

    let data = input["data"].as_str().ok_or("invalidSkinData")?;

    let encoded = data
        .strip_prefix("data:image/png;base64,")
        .ok_or("invalidSkinPng")?;

    if encoded.len() > 2_796_204 {
        return Err("skinTooLarge".into());
    }

    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| "invalidSkinPng".to_string())?;

    crate::skins::validate_png(&bytes)?;

    let file = multipart::Part::bytes(bytes)
        .file_name("skin.png")
        .mime_str("image/png")
        .map_err(|_| "invalidSkinPng".to_string())?;

    let form = multipart::Form::new()
        .text("variant", variant)
        .part("file", file);

    checked(
        client()?
            .post(format!("{PROFILE}/skins"))
            .bearer_auth(token)
            .multipart(form)
            .send()
            .await,
    )
    .await?;

    Ok(json!({
        "success": true,
        "messageKey": "skinUpdatedSuccess",
        "skinData": data
    }))
}

pub async fn switch_account_cape(token: &str, input: &Value) -> Result<Value> {
    let cape_id = input.as_str().ok_or("invalidCapeId")?;

    uuid::Uuid::parse_str(cape_id).map_err(|_| "invalidCapeId".to_string())?;

    checked(
        client()?
            .put(format!("{PROFILE}/capes/active"))
            .bearer_auth(token)
            .json(&json!({"capeId": cape_id}))
            .send()
            .await,
    )
    .await?;

    Ok(json!({"success": true}))
}

pub async fn hide_account_cape(token: &str) -> Result<Value> {
    checked(
        client()?
            .delete(format!("{PROFILE}/capes/active"))
            .bearer_auth(token)
            .send()
            .await,
    )
    .await?;

    Ok(json!({"success": true}))
}
