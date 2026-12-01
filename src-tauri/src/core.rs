#[path = "content.rs"]
mod content;
use serde_json::{json, Value};
use std::{fs, path::PathBuf, time::Duration};
use tauri::{AppHandle, Manager};
use tokio::sync::Mutex;

#[derive(Default)]
pub struct State {
    language: Mutex<String>,
    profiles: Mutex<()>,
    launching: Mutex<()>,
    skins: Mutex<()>,
    versions: Mutex<Option<Value>>,
    auth: crate::auth::AuthState,
}
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().trim().to_owned()
}
fn token(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 100
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._+-".contains(&c))
}
fn loader(s: &str) -> bool {
    matches!(s, "vanilla" | "fabric" | "forge" | "neoforge" | "quilt")
}
fn category(s: &str) -> bool {
    matches!(
        s,
        "mod" | "resourcepack" | "datapack" | "modpack" | "shader"
    )
}
fn client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .user_agent("ZaviraStudios/CobbleLauncher/2.0.0")
        .build()
        .map_err(err)
}
async fn get(url: &str, params: &[(&str, String)]) -> Result<Value> {
    client()?
        .get(url)
        .query(params)
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?
        .json()
        .await
        .map_err(err)
}
async fn catalog(state: &State) -> Result<Value> {
    let mut cache = state.versions.lock().await;
    if let Some(v) = cache.as_ref() {
        return Ok(v.clone());
    }
    let v = get(
        "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json",
        &[],
    )
    .await?;
    let list = v["versions"]
        .as_array()
        .ok_or("Invalid version manifest")?
        .iter()
        .filter(|v| {
            v["id"].is_string()
                && matches!(
                    v["type"].as_str(),
                    Some("release" | "snapshot" | "old_beta" | "old_alpha")
                )
        })
        .map(|v| json!({"id":v["id"],"type":v["type"]}))
        .collect::<Vec<_>>();
    let out = json!(list);
    *cache = Some(out.clone());
    Ok(out)
}
async fn validate_version(state: &State, version: &str) -> Result<()> {
    if !token(version)
        || !catalog(state)
            .await?
            .as_array()
            .ok_or("Invalid manifest")?
            .iter()
            .any(|v| v["id"].as_str() == Some(version))
    {
        return Err("Versão do Minecraft inválida".into());
    }
    Ok(())
}
fn total_ram_mb() -> u64 {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    system.total_memory() / 1024 / 1024
}

fn max_allowed_ram() -> u64 {
    total_ram_mb().min(65536)
}

fn settings(app: &AppHandle) -> Result<PathBuf> {
    Ok(app
        .path()
        .app_data_dir()
        .map_err(err)?
        .join("launcher-settings.json"))
}
fn profiles(app: &AppHandle) -> Result<Vec<Value>> {
    let path = settings(app)?;
    match fs::read_to_string(path) {
        Ok(s) => {
            let v: Value = serde_json::from_str(&s).map_err(err)?;
            v["profiles"]
                .as_array()
                .cloned()
                .ok_or("Invalid profile data".into())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(vec![]),
        Err(e) => Err(err(e)),
    }
}
fn store(app: &AppHandle, list: &[Value]) -> Result<()> {
    let path = settings(app)?;
    fs::create_dir_all(path.parent().ok_or("Invalid settings path")?).map_err(err)?;
    let tmp = path.with_extension("tmp");
    fs::write(
        &tmp,
        serde_json::to_vec_pretty(&json!({"profiles":list})).map_err(err)?,
    )
    .map_err(err)?;
    // rename is atomic on Linux; Windows replacement semantics must be tested.
    fs::rename(tmp, path).map_err(err)
}
async fn save_profile(app: &AppHandle, state: &State, input: Value) -> Result<Value> {
    let name = text(&input, "name");
    if name.is_empty() || name.chars().count() > 60 {
        return Err("Nome inválido".into());
    }
    let version = text(&input, "minecraftVersion");
    validate_version(state, &version).await?;
    let l = text(&input, "loader");
    if !loader(&l) {
        return Err("Loader inválido".into());
    }
    let lv = text(&input, "loaderVersion");
    if l != "vanilla" && (!token(&lv) || lv.len() > 50) {
        return Err("Versão do loader inválida".into());
    }
    let ram = input["maxRam"].as_u64().unwrap_or(4096);
    if !(1024..=max_allowed_ram()).contains(&ram) {
        return Err("RAM inválida".into());
    }
    let manual = input["javaMode"].as_str() == Some("manual");
    let java = text(&input, "javaPath");
    if manual {
        validate_java(&java)?;
    }
    let _guard = state.profiles.lock().await;
    let mut list = profiles(app)?;
    let id = text(&input, "id");
    let idx = list
        .iter()
        .position(|p| p["id"].as_str() == Some(id.as_str()));
    let old = idx.map(|i| list[i].clone());
    let id = old
        .as_ref()
        .map(|p| text(p, "id"))
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let slug = old
        .as_ref()
        .map(|p| text(p, "slug"))
        .unwrap_or_else(|| format!("profile-{id}"));
    let profile = json!({"id":id,"name":name,"slug":slug,"minecraftVersion":version,"loader":l,"loaderVersion":if l=="vanilla" { "" } else { &lv },"maxRam":ram,"javaMode":if manual{"manual"}else{"auto"},"javaPath":java,"modpack":old.as_ref().map(|p|p["modpack"].clone()).unwrap_or(Value::Null)});
    if let Some(i) = idx {
        list[i] = profile.clone();
    } else {
        list.push(profile.clone());
    }
    store(app, &list)?;
    Ok(profile)
}
fn validate_java(s: &str) -> Result<Value> {
    let p = PathBuf::from(s);
    let expected = if cfg!(windows) { "java.exe" } else { "java" };
    if !p.is_absolute()
        || !p.is_file()
        || !p
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.eq_ignore_ascii_case(expected))
            .unwrap_or(false)
    {
        return Err("Selecione o caminho absoluto de um executável Java existente".into());
    }
    Ok(json!({"valid":true,"path":s}))
}
async fn loader_versions(state: &State, input: &Value) -> Result<Value> {
    let v = text(input, "minecraftVersion");
    validate_version(state, &v).await?;
    let l = text(input, "loader");
    let mut out: Vec<String> = vec![];
    match l.as_str() {
        "vanilla" => {}
        "fabric" | "quilt" => {
            let url = if l == "fabric" {
                format!("https://meta.fabricmc.net/v2/versions/loader/{v}")
            } else {
                format!("https://meta.quiltmc.org/v3/versions/loader/{v}")
            };
            let data = get(&url, &[]).await?;
            for a in data.as_array().ok_or("Invalid loader catalog")? {
                let stable = a["loader"]["stable"].as_bool();
                if (l == "fabric" && stable == Some(true))
                    || (l == "quilt" && stable != Some(false))
                {
                    if let Some(s) = a["loader"]["version"].as_str() {
                        out.push(s.into());
                    }
                }
            }
        }
        "forge" | "neoforge" => {
            let url = if l == "forge" {
                "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml"
            } else {
                "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml"
            };
            let xml = client()?
                .get(url)
                .send()
                .await
                .map_err(err)?
                .error_for_status()
                .map_err(err)?
                .text()
                .await
                .map_err(err)?;
            let re = regex::Regex::new(r"<version>([^<]+)</version>").map_err(err)?;
            let parts: Vec<_> = v.split('.').collect();
            let prefix = if l == "forge" {
                format!("{v}-")
            } else {
                format!(
                    "{}.{}.",
                    parts.get(1).unwrap_or(&"0"),
                    parts.get(2).unwrap_or(&"0")
                )
            };
            for c in re.captures_iter(&xml) {
                let s = &c[1];
                if let Some(rest) = s.strip_prefix(&prefix) {
                    out.push(if l == "forge" { rest.into() } else { s.into() });
                }
            }
            out.reverse();
        }
        _ => return Err("Loader inválido".into()),
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|s| seen.insert(s.clone()));
    out.truncate(100);
    Ok(json!(out))
}
async fn modrinth_search(state: &State, input: &Value) -> Result<Value> {
    let q = text(input, "query");
    let v = text(input, "minecraftVersion");
    let l = text(input, "loader");
    let c = text(input, "category");
    let c = if c.is_empty() { "mod" } else { &c };
    validate_version(state, &v).await?;
    if !category(c) || q.chars().count() == 1 || q.chars().count() > 100 {
        return Err("Pesquisa inválida".into());
    }
    let mut facets = vec![
        vec![format!("project_type:{c}")],
        vec![format!("versions:{v}")],
    ];
    if c == "mod" {
        if !loader(&l) || l == "vanilla" {
            return Err("Loader inválido".into());
        }
        facets.push(vec![format!("categories:{l}")]);
    }
    let offset = input["offset"].as_u64().unwrap_or(0).min(100000);
    let data = get(
        "https://api.modrinth.com/v2/search",
        &[
            ("query", q),
            ("limit", "20".into()),
            ("offset", offset.to_string()),
            ("index", "relevance".into()),
            ("facets", json!(facets).to_string()),
        ],
    )
    .await?;
    let hits=data["hits"].as_array().ok_or("Invalid search results")?.iter().map(|p|json!({"id":p["project_id"],"slug":p["slug"],"title":p["title"],"description":p["description"],"author":p["author"],"downloads":p["downloads"],"iconUrl":p["icon_url"],"projectType":p["project_type"]})).collect::<Vec<_>>();
    Ok(json!({"totalHits":data["total_hits"],"offset":offset,"limit":20,"hits":hits}))
}
async fn modrinth_versions(state: &State, input: &Value) -> Result<Value> {
    let p = text(input, "projectId");
    let v = text(input, "minecraftVersion");
    let l = text(input, "loader");
    if p.is_empty()
        || p.len() > 64
        || !p.bytes().all(|b| b.is_ascii_alphanumeric())
        || !loader(&l)
        || l == "vanilla"
    {
        return Err("Projeto ou loader inválido".into());
    }
    validate_version(state, &v).await?;
    let data = get(
        &format!("https://api.modrinth.com/v2/project/{p}/version"),
        &[
            ("game_versions", json!([v]).to_string()),
            ("loaders", json!([l]).to_string()),
        ],
    )
    .await?;
    Ok(json!(data.as_array().ok_or("Invalid versions")?.iter().map(|v|json!({"id":v["id"],"name":v["name"],"versionNumber":v["version_number"],"gameVersions":v["game_versions"],"loaders":v["loaders"],"files":v["files"],"dependencies":v["dependencies"]})).collect::<Vec<_>>()))
}
async fn curseforge(input: &Value, files: bool) -> Result<Value> {
    let endpoint = if files { "files" } else { "search" };
    let mut params = vec![];
    let keys = if files {
        vec!["modId", "gameVersion", "loader"]
    } else {
        vec!["query", "category", "gameVersion", "loader", "index"]
    };
    for key in keys {
        if let Some(v) = input.get(key) {
            let s = v
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| v.to_string());
            if s.len() > 100 {
                return Err("Parâmetro inválido".into());
            }
            params.push((key, s));
        }
    }
    if files {
        if input["modId"].as_u64().unwrap_or(0) == 0 {
            return Err("ID inválido".into());
        }
    } else {
        let q = text(input, "query");
        if q.chars().count() < 2 || q.chars().count() > 100 || !category(&text(input, "category")) {
            return Err("Pesquisa inválida".into());
        }
    }
    match get(
        &format!("https://cobblelauncher-api.pedrxz.workers.dev/curseforge/{endpoint}"),
        &params,
    )
    .await
    {
        Ok(v) => Ok(json!({"success":true,"data":v["data"],"pagination":v["pagination"]})),
        Err(e) => Ok(json!({"success":false,"error":e})),
    }
}
#[tauri::command]
pub async fn dispatch(
    app: AppHandle,
    state: tauri::State<'_, State>,
    operation: String,
    input: Value,
) -> Result<Value> {
    match operation.as_str() {
        "get-account-skin" => {
            let token = state.auth.minecraft_token().await?;
            crate::account_skins::get_account_skin(&token).await
        }
        "get-account-capes" => {
            let token = state.auth.minecraft_token().await?;
            crate::account_skins::get_account_capes(&token).await
        }
        "update-account-skin" => {
            let token = state.auth.minecraft_token().await?;
            crate::account_skins::update_account_skin(&token, &input).await
        }
        "switch-account-cape" => {
            let token = state.auth.minecraft_token().await?;
            crate::account_skins::switch_account_cape(&token, &input).await
        }
        "hide-account-cape" => {
            let token = state.auth.minecraft_token().await?;
            crate::account_skins::hide_account_cape(&token).await
        }
        "get-saved-skins" => {
            let _guard = state.skins.lock().await;
            crate::skins::get_saved_skins(&app)
        }
        "save-skin" => {
            let _guard = state.skins.lock().await;
            crate::skins::save_skin(&app, &input)
        }
        "set-skin-model" => {
            let _guard = state.skins.lock().await;
            crate::skins::set_skin_model(&app, &input)
        }
        "delete-skin" => {
            let _guard = state.skins.lock().await;
            crate::skins::delete_skin(&app, &input)
        }
        "rename-skin" => {
            let _guard = state.skins.lock().await;
            crate::skins::rename_skin(&app, &input)
        }
        "get-system-memory" => Ok(json!({
            "totalRamMb": total_ram_mb(),
            "maxRamMb": max_allowed_ram()
        })),
        "get-language" => {
            let l = state.language.lock().await;
            Ok(json!(if l.is_empty() { "pt-BR" } else { l.as_str() }))
        }
        "set-language" => {
            let l = input.as_str().unwrap_or("");
            if !matches!(l, "pt-BR" | "en-US" | "es-ES") {
                return Err("Idioma inválido".into());
            }
            *state.language.lock().await = l.into();
            Ok(Value::Null)
        }
        "get-profiles" => {
            let _g = state.profiles.lock().await;
            Ok(json!(profiles(&app)?))
        }
        "save-profile" => save_profile(&app, &state, input).await,
        "delete-profile" => {
            let _g = state.profiles.lock().await;
            let mut list = profiles(&app)?;
            let id = input.as_str().ok_or("ID inválido")?;
            let before = list.len();
            list.retain(|p| p["id"].as_str() != Some(id));
            if list.len() == before {
                return Err("Perfil não encontrado".into());
            }
            store(&app, &list)?;
            Ok(json!({"success":true}))
        }

        "get-minecraft-versions" => catalog(&state).await,
        "get-loader-versions" => loader_versions(&state, &input).await,
        "validate-java" => validate_java(input.as_str().unwrap_or_default()),
        "get-installed-content"
        | "identify-content"
        | "get-installed-mods"
        | "get-profile-worlds"
        | "install-modrinth-content"
        | "install-curseforge-mod"
        | "toggle-installed-content"
        | "remove-installed-content"
        | "toggle-installed-mod"
        | "remove-installed-mod" => {
            let mut input = input;
            if operation == "get-installed-mods" || operation == "get-profile-worlds" {
                input = json!({"profileId":input,"category":"mod"});
            }
            if operation == "toggle-installed-mod" || operation == "remove-installed-mod" {
                input["category"] = json!("mod");
            }
            let writing = operation.starts_with("install-")
                || operation.starts_with("toggle-")
                || operation.starts_with("remove-");
            let _launch_guard = if writing {
                Some(
                    state
                        .launching
                        .try_lock()
                        .map_err(|_| "Close Minecraft first")?,
                )
            } else {
                None
            };
            let _profiles_guard = state.profiles.lock().await;
            let id = text(&input, "profileId");
            let profile = profiles(&app)?
                .into_iter()
                .find(|p| p["id"].as_str() == Some(id.as_str()))
                .ok_or("Perfil não encontrado")?;
            match operation.as_str() {
                "get-profile-worlds" => content::worlds(&profile),
                "identify-content" => content::identify(&profile, &input).await,
                "get-installed-content" | "get-installed-mods" => content::list(&profile, &input),
                "install-modrinth-content" | "install-curseforge-mod" => {
                    if input["category"].as_str() == Some("modpack") {
                        let (new_profile, stage, count) =
                            content::pack(&profile, &input, operation == "install-curseforge-mod")
                                .await?;
                        validate_version(&state, &text(&new_profile, "minecraftVersion")).await?;
                        let mut all = profiles(&app)?;
                        all.push(new_profile.clone());
                        let dest = content::commit_pack(&new_profile, &stage)?;
                        if let Err(e) = store(&app, &all) {
                            let _ = fs::remove_dir_all(&dest);
                            return Err(e);
                        }
                        Ok(json!({"success":true,"profile":new_profile,"installedFiles":count}))
                    } else {
                        content::install(&profile, &input, operation == "install-curseforge-mod")
                            .await
                    }
                }
                _ => content::change(&profile, &input, operation.starts_with("remove-")),
            }
        }
        "modrinth-search" => modrinth_search(&state, &input).await,
        "modrinth-versions" => modrinth_versions(&state, &input).await,
        "curseforge-search" => curseforge(&input, false).await,
        "curseforge-files" => curseforge(&input, true).await,
        "login-microsoft" => state.auth.sign_in(&app).await,
        "cancel-microsoft-login" => Ok(state.auth.cancel()),
        "restore-session" => Ok(state.auth.restore().await),
        "logout-microsoft" => state.auth.logout().await,
        "check-for-updates" => {
            Ok(json!({"success":false,"error":"Use the native Tauri updater"}))
        }
        "get-game-directory" => Ok(json!(crate::minecraft::data_directory())),

        "install-and-launch" => {
            let _launch_guard = state
                .launching
                .try_lock()
                .map_err(|_| "Minecraft is already running")?;
            let id = text(&input, "profileId");

            let profile = {
                let _guard = state.profiles.lock().await;

                profiles(&app)?
                    .into_iter()
                    .find(|p| p["id"].as_str() == Some(id.as_str()))
                    .ok_or("Perfil não encontrado")?
            };

            if text(&profile, "javaMode") == "manual" {
                return Err("Java manual ainda não implementado".into());
            }

            let account = state.auth.launch_profile().await?;

            let max_ram = profile["maxRam"].as_u64().unwrap_or(4096);

            crate::minecraft::launch_instance(
                &app,
                &id,
                &text(&profile, "minecraftVersion"),
                &text(&profile, "loader"),
                &text(&profile, "loaderVersion"),
                max_ram,
                &account,
            )
            .await
        }
        "install-instance" => {
            let id = text(&input, "id");

            let profile = {
                let _guard = state.profiles.lock().await;

                profiles(&app)?
                    .into_iter()
                    .find(|p| p["id"].as_str() == Some(id.as_str()))
                    .ok_or("Perfil não encontrado")?
            };

            if text(&profile, "javaMode") == "manual" {
                return Err("Java manual ainda não implementado".into());
            }

            crate::minecraft::install_instance(
                &id,
                &text(&profile, "minecraftVersion"),
                &text(&profile, "loader"),
                &text(&profile, "loaderVersion"),
            )
            .await
        }
        "get-instance-metadata" => {
            let id = text(&input, "id");

            let profile = {
                let _guard = state.profiles.lock().await;

                profiles(&app)?
                    .into_iter()
                    .find(|p| p["id"].as_str() == Some(id.as_str()))
                    .ok_or("Perfil não encontrado")?
            };

            crate::minecraft::get_instance_metadata(
                &id,
                &text(&profile, "minecraftVersion"),
                &text(&profile, "loader"),
                &text(&profile, "loaderVersion"),
            )
            .await
        }

        "open-game-folder" => {
            let id = text(&input, "id");

            let profile = {
                let _guard = state.profiles.lock().await;

                profiles(&app)?
                    .into_iter()
                    .find(|p| p["id"].as_str() == Some(id.as_str()))
                    .ok_or("Perfil não encontrado")?
            };

            let instance = crate::minecraft::build_instance(
                &id,
                &text(&profile, "minecraftVersion"),
                &text(&profile, "loader"),
                &text(&profile, "loaderVersion"),
            )?;

            let path = instance.runtime_dir;

            fs::create_dir_all(&path).map_err(err)?;

            #[cfg(target_os = "linux")]
            std::process::Command::new("xdg-open")
                .arg(&path)
                .spawn()
                .map_err(err)?;

            #[cfg(target_os = "windows")]
            std::process::Command::new("explorer.exe")
                .arg(&path)
                .spawn()
                .map_err(err)?;

            #[cfg(target_os = "macos")]
            std::process::Command::new("open")
                .arg(&path)
                .spawn()
                .map_err(err)?;

            Ok(json!({"success": true}))
        }
        _ => Err(format!(
            "Operação não suportada: {operation}"
        )),
    }
}
