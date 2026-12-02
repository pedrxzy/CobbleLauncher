use lighty_launcher::prelude::*;
use std::{
    fs,
    path::{Path, PathBuf},
};

// The full UUID remains the game ID even when the folder is renamed.
fn old_folder(id: &str) -> Result<String, String> {
    let uuid = uuid::Uuid::parse_str(id).map_err(|_| "Invalid profile ID".to_string())?;
    Ok(format!("profile-{uuid}"))
}

fn folder_present(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => Ok(true),
        Ok(_) => Err(format!("Unsafe instance directory: {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

pub fn folder_base(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '.' {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 48 {
            break;
        }
    }
    let out = out.trim_matches(['-', '.']);
    if out.is_empty() {
        return "instance".into();
    }
    let stem = out.split('.').next().unwrap_or_default();
    if matches!(
        stem,
        "con"
            | "prn"
            | "aux"
            | "nul"
            | "com1"
            | "com2"
            | "com3"
            | "com4"
            | "com5"
            | "com6"
            | "com7"
            | "com8"
            | "com9"
            | "lpt1"
            | "lpt2"
            | "lpt3"
            | "lpt4"
            | "lpt5"
            | "lpt6"
            | "lpt7"
            | "lpt8"
            | "lpt9"
    ) {
        return format!("game-{}", out);
    }
    out.into()
}

pub fn choose_folder(id: &str, name: &str, reserved: &[String]) -> Result<String, String> {
    let uuid = uuid::Uuid::parse_str(id).map_err(|_| "Invalid profile ID".to_string())?;
    let suffix = uuid.simple().to_string();
    let base = folder_base(name);
    let parent = data_directory().join("instances");
    for len in [8, 12, 16, 32] {
        let slug = format!("{}-{}", base, &suffix[..len]);
        if reserved.iter().any(|s| s.eq_ignore_ascii_case(&slug)) {
            continue;
        }
        match fs::symlink_metadata(parent.join(&slug)) {
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(slug),
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("No unused instance folder name available".into())
}

fn folder_paths(id: &str, slug: &str) -> Result<(PathBuf, PathBuf), String> {
    let old = old_folder(id)?;
    let uuid = uuid::Uuid::parse_str(id).map_err(|_| "Invalid profile ID".to_string())?;
    let suffix = uuid.simple().to_string();
    let slug = if slug.is_empty() { old.as_str() } else { slug };
    if slug != old
        && !(slug.len() <= 90
            && slug
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.')
            && !slug.starts_with('.')
            && [8, 12, 16, 32]
                .iter()
                .any(|&n| slug.ends_with(format!("-{}", &suffix[..n]).as_str())))
    {
        return Err("Invalid instance folder name".into());
    }
    let parent = data_directory().join("instances");
    Ok((parent.join(&old), parent.join(slug)))
}

// Read-only resolution also handles a crash between saving the new slug and moving the old folder.
pub fn instance_directory(id: &str, slug: &str) -> Result<PathBuf, String> {
    let (old, target) = folder_paths(id, slug)?;
    if old == target {
        folder_present(&old)?;
        return Ok(old);
    }
    let old_exists = folder_present(&old)?;
    let target_exists = folder_present(&target)?;
    if old_exists && target_exists {
        return Err(format!(
            "Conflicting instance directories: {} and {}",
            old.display(),
            target.display()
        ));
    }
    Ok(if old_exists { old } else { target })
}

// Only called while the profile lock is held, and not during a launcher-managed game.
pub fn prepare_instance_directory(id: &str, slug: &str) -> Result<PathBuf, String> {
    let (old, target) = folder_paths(id, slug)?;
    let current = instance_directory(id, slug)?;
    if current == old && old != target {
        // The destination was checked above; never merge existing directories.
        fs::rename(&old, &target).map_err(|e| {
            format!(
                "Could not migrate {} to {}: {}",
                old.display(),
                target.display(),
                e
            )
        })?;
    } else {
        fs::create_dir_all(&target).map_err(|e| e.to_string())?;
    }
    Ok(target)
}

#[cfg(test)]
mod folder_tests {
    use super::*;
    #[test]
    fn folder_names_are_portable() {
        assert_eq!(folder_base("Fabric 1.21.1"), "fabric-1.21.1");
        assert_eq!(folder_base("../A/B: Test?"), "a-b-test");
        assert_eq!(folder_base("..."), "instance");
        assert_eq!(folder_base("CON.test"), "game-con.test");
        assert!(folder_base(&"a".repeat(100)).len() <= 48);
    }
}

pub fn build_instance(
    id: &str,
    folder_slug: &str,
    minecraft_version: &str,
    loader: &str,
    loader_version: &str,
) -> Result<VersionBuilder<Loader>, String> {
    let loader_type = match loader {
        "vanilla" => Loader::Vanilla,
        "fabric" => Loader::Fabric,
        "forge" => Loader::Forge,
        "neoforge" => Loader::NeoForge,
        "quilt" => Loader::Quilt,
        _ => return Err("Invalid mod loader".into()),
    };

    let uuid = uuid::Uuid::parse_str(id).map_err(|_| "Invalid profile ID".to_string())?;

    let name = format!("profile-{}", uuid);

    let mut instance = VersionBuilder::new(&name, loader_type, loader_version, minecraft_version);

    instance.game_dirs = instance_directory(id, folder_slug)?;

    instance.runtime_dir = instance.game_dirs.clone();

    instance.java_dirs = AppState::data_dir().join("java");

    Ok(instance)
}

pub fn data_directory() -> PathBuf {
    AppState::data_dir().to_path_buf()
}

pub async fn get_instance_metadata(
    id: &str,
    folder_slug: &str,
    minecraft_version: &str,
    loader: &str,
    loader_version: &str,
) -> Result<serde_json::Value, String> {
    let instance = build_instance(id, folder_slug, minecraft_version, loader, loader_version)?;

    let metadata = instance.get_metadata().await.map_err(|e| e.to_string())?;

    match metadata.as_ref() {
        lighty_launcher::loaders::VersionMetaData::Version(version) => Ok(serde_json::json!({
            "success": true,
            "minecraftVersion": minecraft_version,
            "loader": loader,
            "loaderVersion": loader_version,
            "javaVersion": version.java_version.major_version,
            "gameDirectory": instance.game_dirs
        })),
        _ => Err("Invalid Minecraft metadata".into()),
    }
}

pub async fn install_instance(
    id: &str,
    folder_slug: &str,
    minecraft_version: &str,
    loader: &str,
    loader_version: &str,
) -> Result<serde_json::Value, String> {
    use lighty_launcher::java::jre_downloader::{find_java_binary, jre_download};
    use lighty_launcher::launch::Installer;

    let instance = build_instance(id, folder_slug, minecraft_version, loader, loader_version)?;

    let metadata = instance.get_metadata().await.map_err(|e| e.to_string())?;

    let version = match metadata.as_ref() {
        lighty_launcher::loaders::VersionMetaData::Version(v) => v,
        _ => return Err("Invalid Minecraft metadata".into()),
    };

    let java_version = version.java_version.major_version;
    let distribution = JavaDistribution::Temurin;

    let java_path = match find_java_binary(&instance.java_dirs, &distribution, &java_version).await
    {
        Ok(path) => path,
        Err(_) => jre_download(
            &instance.java_dirs,
            &distribution,
            &java_version,
            |current, total| {
                println!("[Java] {current}/{total}");
            },
            None,
        )
        .await
        .map_err(|e| e.to_string())?,
    };

    instance
        .install(version, None)
        .await
        .map_err(|e| e.to_string())?;

    Ok(serde_json::json!({
        "success": true,
        "javaVersion": java_version,
        "javaPath": java_path,
        "gameDirectory": instance.game_dirs,
        "dependenciesInstalled": true
    }))
}

pub async fn launch_instance(
    app: &tauri::AppHandle,
    id: &str,
    folder_slug: &str,
    minecraft_version: &str,
    loader: &str,
    loader_version: &str,
    max_ram: u64,
    profile: &lighty_launcher::auth::UserProfile,
) -> Result<serde_json::Value, String> {
    use lighty_event::{Event, EventBus, LaunchEvent};
    use lighty_launcher::launch::Launch;
    use serde_json::json;
    use tauri::Emitter;

    if !(1024..=65536).contains(&max_ram) {
        return Err("Invalid RAM allocation".into());
    }

    let mut instance = build_instance(id, folder_slug, minecraft_version, loader, loader_version)?;

    std::fs::create_dir_all(&instance.runtime_dir).map_err(|e| e.to_string())?;

    let runtime_dir = instance.runtime_dir.to_string_lossy().into_owned();

    let bus = EventBus::new(4096);
    let mut receiver = bus.subscribe();
    let event_app = app.clone();

    let _ = app.emit(
        "launch-progress",
        json!({
            "stage": "checking"
        }),
    );

    let event_task = tauri::async_runtime::spawn(async move {
        let mut total_bytes = 0u64;
        let mut running_pid: Option<u32> = None;

        while let Ok(event) = receiver.next().await {
            let payload = match event {
                Event::Launch(LaunchEvent::InstallStarted {
                    total_bytes: total, ..
                }) => {
                    total_bytes = total;

                    json!({
                        "stage": "downloading",
                        "message": "preparing-download",
                        "percent": 0
                    })
                }

                Event::Launch(LaunchEvent::InstallProgress { bytes, .. }) => {
                    if total_bytes == 0 {
                        continue;
                    }

                    let percent = (bytes as f64 / total_bytes as f64 * 100.0).clamp(0.0, 100.0);

                    json!({
                        "stage": "downloading",
                        "message": "download-progress",
                        "percent": percent.round(),
                        "downloadedText": format!(
                            "{:.1} MB",
                            bytes as f64 / 1048576.0
                        ),
                        "totalText": format!(
                            "{:.1} MB",
                            total_bytes as f64 / 1048576.0
                        ),
                        "speedText": ""
                    })
                }

                Event::Launch(LaunchEvent::InstallCompleted { .. }) => json!({
                    "stage": "installed",
                    "message": "downloads-completed",
                    "percent": 100
                }),

                Event::Launch(LaunchEvent::Launching { .. }) => json!({
                    "stage": "launching",
                    "message": "preparing"
                }),

                Event::Launch(LaunchEvent::Launched { pid, .. }) => {
                    running_pid = Some(pid);

                    json!({
                        "stage": "started",
                        "percent": 100
                    })
                }

                Event::InstanceLaunched(event) => {
                    running_pid = Some(event.pid);

                    json!({
                        "stage": "started",
                        "percent": 100
                    })
                }

                Event::Launch(LaunchEvent::ProcessExited { pid, exit_code })
                    if running_pid == Some(pid) =>
                {
                    let _ = event_app.emit(
                        "launch-progress",
                        json!({
                            "stage": if exit_code == 0 {
                                "closed"
                            } else {
                                "crashed"
                            }
                        }),
                    );

                    break;
                }

                Event::InstanceExited(event) if running_pid == Some(event.pid) => {
                    let _ = event_app.emit(
                        "launch-progress",
                        json!({
                            "stage": if event.exit_code == Some(0) {
                                "closed"
                            } else {
                                "crashed"
                            }
                        }),
                    );

                    break;
                }

                Event::Launch(LaunchEvent::NotLaunched { .. }) => {
                    let _ = event_app.emit(
                        "launch-progress",
                        json!({
                            "stage": "error",
                            "message": "Minecraft launch failed"
                        }),
                    );

                    break;
                }

                Event::Java(_) => json!({
                    "stage": "java"
                }),

                _ => continue,
            };

            let _ = event_app.emit("launch-progress", payload);
        }
    });

    let ram = format!("{max_ram}M");

    let result = instance
        .launch(profile, JavaDistribution::Temurin)
        .with_event_bus(&bus)
        .with_jvm_options()
        .set("Xmx", &ram)
        .done()
        .with_arguments()
        .set("game_directory", &runtime_dir)
        .done()
        .run()
        .await;

    if result.is_err() {
        event_task.abort();
        return Err("Minecraft launch failed".into());
    }

    drop(bus);

    let _ = event_task.await;

    Ok(json!({
        "success": true
    }))
}
