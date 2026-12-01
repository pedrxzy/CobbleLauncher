use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
};
use tauri::{AppHandle, Manager};

type Result<T> = std::result::Result<T, String>;

const MAX_SKIN_SIZE: usize = 2 * 1024 * 1024;

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn directory(app: &AppHandle) -> Result<PathBuf> {
    let path = app.path().app_data_dir().map_err(err)?.join("skins");

    fs::create_dir_all(&path).map_err(err)?;

    Ok(path)
}

fn validate_name(name: &str) -> Result<()> {
    if name.len() <= 4
        || name.len() > 100
        || !name.to_ascii_lowercase().ends_with(".png")
        || name.starts_with('.')
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._- ".contains(&c))
    {
        return Err("invalidSkinName".into());
    }

    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_uppercase();

    if matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    ) {
        return Err("invalidSkinName".into());
    }

    Ok(())
}

pub(crate) fn validate_png(bytes: &[u8]) -> Result<()> {
    if bytes.len() > MAX_SKIN_SIZE {
        return Err("skinTooLarge".into());
    }

    let decoder = png::Decoder::new(Cursor::new(bytes));

    let mut reader = decoder
        .read_info()
        .map_err(|_| "invalidSkinPng".to_string())?;

    let info = reader.info();

    if info.width != 64 || !matches!(info.height, 32 | 64) || info.animation_control.is_some() {
        return Err("invalidSkinDimensions".into());
    }

    let size = reader.output_buffer_size().ok_or("invalidSkinPng")?;

    if size > 32768 {
        return Err("invalidSkinPng".into());
    }

    let mut buffer = vec![0; size];

    reader
        .next_frame(&mut buffer)
        .map_err(|_| "invalidSkinPng".to_string())?;

    Ok(())
}

fn read_skin(path: &Path) -> Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path).map_err(err)?;

    if !metadata.is_file() || metadata.len() > MAX_SKIN_SIZE as u64 {
        return Err("invalidSkinPng".into());
    }

    let bytes = fs::read(path).map_err(err)?;
    validate_png(&bytes)?;

    Ok(bytes)
}

fn read_metadata(dir: &Path) -> Result<BTreeMap<String, String>> {
    match fs::read_to_string(dir.join("skins.json")) {
        Ok(data) => serde_json::from_str(&data).map_err(err),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(err(e)),
    }
}

fn write_metadata(dir: &Path, metadata: &BTreeMap<String, String>) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;

    let data = serde_json::to_vec_pretty(metadata).map_err(err)?;

    tmp.write_all(&data).map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;

    tmp.persist(dir.join("skins.json")).map_err(err)?;

    Ok(())
}

fn field<'a>(input: &'a Value, key: &str) -> Result<&'a str> {
    input[key].as_str().ok_or_else(|| "invalidSkinData".into())
}

pub fn get_saved_skins(app: &AppHandle) -> Result<Value> {
    let dir = directory(app)?;
    let metadata = read_metadata(&dir)?;
    let mut skins = Vec::new();

    for entry in fs::read_dir(&dir).map_err(err)? {
        let entry = entry.map_err(err)?;

        if !entry.file_type().map_err(err)?.is_file() {
            continue;
        }

        let name = entry.file_name().to_string_lossy().into_owned();

        if validate_name(&name).is_err() {
            continue;
        }

        let bytes = match read_skin(&entry.path()) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };

        let model = match metadata.get(&name).map(String::as_str) {
            Some("alex") => "alex",
            _ => "steve",
        };

        skins.push(json!({
            "name": name,
            "model": model,
            "data": format!(
                "data:image/png;base64,{}",
                STANDARD.encode(bytes)
            )
        }));
    }

    skins.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));

    Ok(json!(skins))
}

pub fn save_skin(app: &AppHandle, input: &Value) -> Result<Value> {
    let name = field(input, "name")?;
    validate_name(name)?;

    let data = field(input, "data")?;

    let encoded = data
        .strip_prefix("data:image/png;base64,")
        .ok_or("invalidSkinPng")?;

    if encoded.len() > ((MAX_SKIN_SIZE + 2) / 3) * 4 {
        return Err("skinTooLarge".into());
    }

    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| "invalidSkinPng".to_string())?;

    validate_png(&bytes)?;

    let dir = directory(app)?;
    let path = dir.join(name);

    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(err)?;

    tmp.write_all(&bytes).map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;

    tmp.persist_noclobber(&path).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            "skinAlreadyExists".to_string()
        } else {
            err(e)
        }
    })?;

    Ok(json!({
        "success": true,
        "name": name
    }))
}

pub fn set_skin_model(app: &AppHandle, input: &Value) -> Result<Value> {
    let name = field(input, "name")?;
    let model = field(input, "model")?;

    validate_name(name)?;

    if !matches!(model, "steve" | "alex") {
        return Err("invalidSkinModel".into());
    }

    let dir = directory(app)?;

    read_skin(&dir.join(name))?;

    let mut metadata = read_metadata(&dir)?;
    metadata.insert(name.to_owned(), model.to_owned());

    write_metadata(&dir, &metadata)?;

    Ok(json!({"success": true}))
}

pub fn delete_skin(app: &AppHandle, input: &Value) -> Result<Value> {
    let name = input.as_str().ok_or("invalidSkinName")?;

    validate_name(name)?;

    let dir = directory(app)?;
    let path = dir.join(name);

    let mut metadata = read_metadata(&dir)?;

    read_skin(&path)?;
    fs::remove_file(&path).map_err(err)?;

    metadata.remove(name);

    if let Err(error) = write_metadata(&dir, &metadata) {
        eprintln!("[Skins] Metadata cleanup failed: {error}");
    }

    Ok(json!({"success": true}))
}

pub fn rename_skin(app: &AppHandle, input: &Value) -> Result<Value> {
    let old_name = field(input, "oldName")?;
    let new_name = field(input, "newName")?;

    validate_name(old_name)?;
    validate_name(new_name)?;

    if old_name == new_name {
        return Ok(json!({"success": true}));
    }

    let dir = directory(app)?;
    let old_path = dir.join(old_name);
    let new_path = dir.join(new_name);

    let bytes = read_skin(&old_path)?;
    let mut metadata = read_metadata(&dir)?;
    let original_metadata = metadata.clone();

    let mut tmp = tempfile::NamedTempFile::new_in(&dir).map_err(err)?;

    tmp.write_all(&bytes).map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;

    tmp.persist_noclobber(&new_path).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            "skinAlreadyExists".to_string()
        } else {
            err(e)
        }
    })?;

    if let Some(model) = metadata.remove(old_name) {
        metadata.insert(new_name.to_owned(), model);
    }

    if let Err(error) = write_metadata(&dir, &metadata) {
        let _ = fs::remove_file(&new_path);
        return Err(error);
    }

    if let Err(error) = fs::remove_file(&old_path) {
        let _ = write_metadata(&dir, &original_metadata);
        let _ = fs::remove_file(&new_path);
        return Err(err(error));
    }

    Ok(json!({
        "success": true,
        "name": new_name
    }))
}
