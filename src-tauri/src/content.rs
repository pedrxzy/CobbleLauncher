use serde_json::{json, Map, Value};
use sha1::Sha1;
use sha2::{Digest, Sha512};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn field<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn component(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && !s.ends_with('.')
        && !s.ends_with(' ')
        && !s
            .chars()
            .any(|c| c.is_control() || "/\\:<>|?*\"".contains(c))
}
fn valid_file(s: &str, c: &str) -> bool {
    component(s)
        && s.to_ascii_lowercase()
            .ends_with(if c == "mod" { ".jar" } else { ".zip" })
}
fn safe_dir(p: &Path) -> Result<()> {
    for a in p.ancestors() {
        match fs::symlink_metadata(a) {
            Ok(m) if m.file_type().is_symlink() || !m.is_dir() => {
                return Err("Unsafe directory".into())
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(err(e)),
        }
    }
    Ok(())
}
fn root(p: &Value) -> Result<PathBuf> {
    Ok(crate::minecraft::build_instance(
        field(p, "id"),
        field(p, "slug"),
        field(p, "minecraftVersion"),
        field(p, "loader"),
        field(p, "loaderVersion"),
    )?
    .runtime_dir)
}
fn directory(p: &Value, i: &Value) -> Result<PathBuf> {
    let r = root(p)?;
    let d = match field(i, "category") {
        "mod" => r.join("mods"),
        "shader" => r.join("shaderpacks"),
        "resourcepack" => r.join("resourcepacks"),
        "datapack" => {
            let w = field(i, "worldId");
            if !component(w) {
                return Err("Invalid world".into());
            }
            let w = r.join("saves").join(w);
            safe_dir(&w)?;
            if !w.join("level.dat").is_file() {
                return Err("World not found".into());
            }
            w.join("datapacks")
        }
        _ => return Err("Unsupported content category".into()),
    };
    safe_dir(&d)?;
    Ok(d)
}
fn disabled(d: &Path) -> PathBuf {
    d.with_file_name(format!(
        "{}-disabled",
        d.file_name().unwrap().to_string_lossy()
    ))
}
fn metadata(d: &Path) -> Result<Map<String, Value>> {
    let p = d.join(".cobble-mods.json");
    match fs::symlink_metadata(&p) {
        Ok(m) if !m.is_file() || m.file_type().is_symlink() => {
            Err("Invalid content metadata".into())
        }
        Ok(_) => serde_json::from_slice(&fs::read(p).map_err(err)?).map_err(err),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(err(e)),
    }
}
fn store(d: &Path, m: &Map<String, Value>) -> Result<()> {
    safe_dir(d)?;
    fs::create_dir_all(d).map_err(err)?;
    let mut f = tempfile::NamedTempFile::new_in(d).map_err(err)?;
    serde_json::to_writer_pretty(&mut f, m).map_err(err)?;
    f.as_file().sync_all().map_err(err)?;
    f.persist(d.join(".cobble-mods.json")).map_err(err)?;
    Ok(())
}
fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}
fn regular(p: &Path) -> bool {
    fs::symlink_metadata(p)
        .map(|m| m.is_file() && !m.file_type().is_symlink())
        .unwrap_or(false)
}
pub fn worlds(p: &Value) -> Result<Value> {
    let d = root(p)?.join("saves");
    safe_dir(&d)?;
    let mut out = vec![];
    if d.is_dir() {
        for e in fs::read_dir(d).map_err(err)? {
            let e = e.map_err(err)?;
            if e.file_type().map_err(err)?.is_dir() && regular(&e.path().join("level.dat")) {
                let n = e.file_name().to_string_lossy().into_owned();
                out.push(json!({"id":n,"name":n,"icon":null}));
            }
        }
    }
    Ok(json!(out))
}
pub fn list(p: &Value, i: &Value) -> Result<Value> {
    if field(i, "category") == "modpack" {
        return Ok(if p["modpack"].is_object() {
            json!([{ "projectId":p["modpack"]["projectId"], "name":p["name"], "profileId":p["id"], "category":"modpack", "enabled":true, "source":p["modpack"]["source"], "versionId":p["modpack"]["versionId"] }])
        } else {
            json!([])
        });
    }
    let d = directory(p, i)?;
    let m = metadata(&d)?;
    let mut out = vec![];
    for (dir, on) in [(d.clone(), true), (disabled(&d), false)] {
        safe_dir(&dir)?;
        if !dir.exists() {
            continue;
        }
        for e in fs::read_dir(dir).map_err(err)? {
            let e = e.map_err(err)?;
            let n = e.file_name().to_string_lossy().into_owned();
            if !e.file_type().map_err(err)?.is_file() || !valid_file(&n, field(i, "category")) {
                continue;
            }
            let matches: Vec<_> = m
                .iter()
                .filter(|(_, v)| field(v, "filename") == n)
                .collect();
            let mut v = matches
                .first()
                .map(|(_, v)| (*v).clone())
                .unwrap_or(json!({"name":n,"description":"","iconUrl":""}));
            v["filename"] = json!(n);
            v["enabled"] = json!(on);
            v["category"] = i["category"].clone();
            v["projectId"] = matches
                .first()
                .map(|(k, _)| json!(k))
                .unwrap_or(Value::Null);
            v["projectIds"] = json!(matches.iter().map(|(k, _)| k).collect::<Vec<_>>());
            out.push(v);
        }
    }
    Ok(json!(out))
}
pub fn change(p: &Value, i: &Value, remove: bool) -> Result<Value> {
    let d = directory(p, i)?;
    let off = disabled(&d);
    safe_dir(&off)?;
    let n = field(i, "filename");
    if !valid_file(n, field(i, "category")) {
        return Err("Invalid filename".into());
    }
    let enabled = i["enabled"].as_bool().ok_or("Missing enabled state")?;
    let (src, dst) = if enabled { (&off, &d) } else { (&d, &off) };
    if remove {
        let f = if enabled { d.join(n) } else { off.join(n) };
        if !regular(&f) {
            return Err("File not found".into());
        }
        let mut m = metadata(&d)?;
        fs::remove_file(f).map_err(err)?;
        if !exists(&d.join(n)) && !exists(&off.join(n)) {
            m.retain(|_, v| field(v, "filename") != n);
            store(&d, &m)?;
        }
    } else {
        let a = src.join(n);
        let b = dst.join(n);
        if !regular(&a) || exists(&b) {
            return Err("Missing file or destination exists".into());
        }
        fs::create_dir_all(dst).map_err(err)?;
        fs::hard_link(&a, &b).map_err(err)?;
        if let Err(e) = fs::remove_file(&a) {
            let _ = fs::remove_file(&b);
            return Err(err(e));
        }
    }
    Ok(json!({"success":true,"enabled":enabled}))
}
fn client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent("ZaviraStudios/CobbleLauncher/2.0.0")
        .timeout(Duration::from_secs(180))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            let u = a.url();
            if a.previous().len() < 5
                && u.scheme() == "https"
                && u.username().is_empty()
                && u.password().is_none()
                && matches!(
                    u.host_str(),
                    Some(
                        "cdn.modrinth.com"
                            | "edge.forgecdn.net"
                            | "mediafilez.forgecdn.net"
                            | "media.forgecdn.net"
                    )
                )
            {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()
        .map_err(err)
}
async fn get(c: &reqwest::Client, u: &str, q: &[(&str, String)]) -> Result<Value> {
    c.get(u)
        .query(q)
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?
        .json()
        .await
        .map_err(err)
}
fn compatible(v: &Value, p: &Value, c: &str) -> bool {
    v["game_versions"]
        .as_array()
        .is_some_and(|a| a.iter().any(|x| x == &p["minecraftVersion"]))
        && (c != "mod" && c != "datapack"
            || v["loaders"].as_array().is_some_and(|a| {
                a.iter().any(|x| {
                    x.as_str()
                        == Some(if c == "datapack" {
                            "datapack"
                        } else {
                            field(p, "loader")
                        })
                })
            }))
}
fn id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric())
}
async fn download(
    c: &reqwest::Client,
    d: &Path,
    n: &str,
    url: &str,
    h: &Value,
    platform: &str,
) -> Result<()> {
    let u = reqwest::Url::parse(url).map_err(err)?;
    let host = u.host_str().unwrap_or("");
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || !(if platform == "modrinth" {
            host == "cdn.modrinth.com"
        } else {
            host == "edge.forgecdn.net"
                || host == "mediafilez.forgecdn.net"
                || host == "media.forgecdn.net"
        })
    {
        return Err("Untrusted download URL".into());
    }
    let a = field(h, "sha1");
    let b = field(h, "sha512");
    if a.is_empty() && b.is_empty() {
        return Err("Missing download hash".into());
    }
    safe_dir(d)?;
    fs::create_dir_all(d).map_err(err)?;
    let mut f = tempfile::NamedTempFile::new_in(d).map_err(err)?;
    let mut res = c
        .get(u)
        .send()
        .await
        .map_err(err)?
        .error_for_status()
        .map_err(err)?;
    if !res.status().is_success() {
        return Err("Unexpected download status".into());
    }
    let mut h1 = Sha1::new();
    let mut h2 = Sha512::new();
    let mut size = 0u64;
    while let Some(chunk) = res.chunk().await.map_err(err)? {
        size += chunk.len() as u64;
        if size > 512 * 1024 * 1024 {
            return Err("File too large".into());
        }
        h1.update(&chunk);
        h2.update(&chunk);
        f.write_all(&chunk).map_err(err)?;
    }
    if (!a.is_empty() && !format!("{:x}", h1.finalize()).eq_ignore_ascii_case(a))
        || (!b.is_empty() && !format!("{:x}", h2.finalize()).eq_ignore_ascii_case(b))
    {
        return Err("Download hash mismatch".into());
    }
    f.persist_noclobber(d.join(n)).map_err(err)?;
    Ok(())
}
const MR: &str = "https://api.modrinth.com/v2";
const CF: &str = "https://cobblelauncher-api.pedrxz.workers.dev/curseforge";
fn hashes_cf(f: &Value) -> Value {
    if let Some(a) = f["hashes"].as_array() {
        json!({"sha1":a.iter().find(|x|x["algo"].as_u64()==Some(1)).map(|x|field(x,"value")).unwrap_or("")})
    } else {
        f["hashes"].clone()
    }
}
// Content V3: local identity is independent of the download provider.
fn file_hashes(path: &Path) -> Result<Value> {
    let mut f = fs::File::open(path).map_err(err)?;
    let (mut a, mut b) = (Sha1::new(), Sha512::new());
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf).map_err(err)?;
        if n == 0 {
            break;
        }
        a.update(&buf[..n]);
        b.update(&buf[..n]);
    }
    Ok(json!({"sha1":format!("{:x}",a.finalize()),"sha512":format!("{:x}",b.finalize())}))
}
fn same_hash(a: &Value, b: &Value) -> bool {
    let mut matched = false;
    for k in ["sha1", "sha512"] {
        let (x, y) = (field(a, k), field(b, k));
        if !x.is_empty() && !y.is_empty() {
            if !x.eq_ignore_ascii_case(y) {
                return false;
            }
            matched = true;
        }
    }
    matched
}
fn mod_ids(path: &Path) -> Vec<String> {
    let mut ids = Vec::new();
    let Ok(file) = fs::File::open(path) else {
        return ids;
    };
    let Ok(mut z) = zip::ZipArchive::new(file) else {
        return ids;
    };
    let mut add = |id: &str| {
        if !id.is_empty()
            && id.len() <= 128
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            let id = id.to_ascii_lowercase();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    };
    for name in [
        "fabric.mod.json",
        "quilt.mod.json",
        "META-INF/mods.toml",
        "META-INF/neoforge.mods.toml",
        "mcmod.info",
    ] {
        let Ok(f) = z.by_name(name) else {
            continue;
        };
        if f.size() > 1024 * 1024 {
            continue;
        }
        let mut text = String::new();
        if f.take(1024 * 1024 + 1).read_to_string(&mut text).is_err() {
            continue;
        }
        if name.ends_with(".toml") {
            if let Ok(v) = text.parse::<toml::Value>() {
                if let Some(mods) = v.get("mods").and_then(|x| x.as_array()) {
                    for m in mods {
                        if let Some(x) = m.get("modId").and_then(|x| x.as_str()) {
                            add(x);
                        }
                    }
                }
            }
        } else if let Ok(v) = serde_json::from_str::<Value>(&text) {
            match name {
                "fabric.mod.json" => add(field(&v, "id")),
                "quilt.mod.json" => add(field(&v["quilt_loader"], "id")),
                _ => {
                    if let Some(a) = v.as_array().or_else(|| v["modList"].as_array()) {
                        for m in a {
                            add(field(m, "modid"));
                        }
                    }
                }
            }
        }
    }
    ids
}
fn identity(path: &Path, cat: &str) -> Result<Value> {
    let mut v = file_hashes(path)?;
    v["internalIds"] = json!(if cat == "mod" { mod_ids(path) } else { vec![] });
    Ok(v)
}
fn cached_identity(path: &Path, cat: &str) -> Result<Value> {
    type Cache = std::collections::HashMap<(PathBuf, String), (u64, std::time::SystemTime, Value)>;
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Cache>> = std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(|| std::sync::Mutex::new(Cache::new()));
    let m = fs::metadata(path).map_err(err)?;
    let modified = m.modified().map_err(err)?;
    let key = (path.to_owned(), cat.to_owned());
    if let Ok(c) = cache.lock() {
        if let Some((len, stamp, v)) = c.get(&key) {
            if *len == m.len() && *stamp == modified {
                return Ok(v.clone());
            }
        }
    }
    let v = identity(path, cat)?;
    if let Ok(mut c) = cache.lock() {
        if c.len() >= 4096 {
            c.clear();
        }
        c.insert(key, (m.len(), modified, v.clone()));
    }
    Ok(v)
}
fn normalized(s: &str) -> String {
    let s = s.to_ascii_lowercase();
    let s = s
        .strip_suffix(".jar")
        .or_else(|| s.strip_suffix(".zip"))
        .unwrap_or(&s);
    let re = regex::Regex::new(r"(?:^|[ _+.-])(?:mc|v)?[0-9]+(?:\.[0-9]+)+(?:[a-z0-9]*)").unwrap();
    let s = re.replace_all(s, " ");
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|x| {
            !matches!(
                *x,
                "fabric"
                    | "forge"
                    | "neoforge"
                    | "quilt"
                    | "mc"
                    | "minecraft"
                    | "release"
                    | "beta"
                    | "alpha"
            )
        })
        .collect::<String>()
}
fn same_ids(a: &Value, b: &Value) -> bool {
    match (a["internalIds"].as_array(), b["internalIds"].as_array()) {
        (Some(a), Some(b)) => a.iter().any(|x| b.contains(x)),
        _ => false,
    }
}
fn index(d: &Path, cat: &str, m: &Map<String, Value>, cached: bool) -> Result<Vec<Value>> {
    let mut out = vec![];
    for (dir, on) in [(d.to_owned(), true), (disabled(d), false)] {
        safe_dir(&dir)?;
        if !dir.exists() {
            continue;
        }
        for e in fs::read_dir(&dir).map_err(err)? {
            let e = e.map_err(err)?;
            let n = e.file_name().to_string_lossy().into_owned();
            if !e.file_type().map_err(err)?.is_file() || !valid_file(&n, cat) {
                continue;
            }
            let mut v = if cached {
                cached_identity(&e.path(), cat)?
            } else {
                identity(&e.path(), cat)?
            };
            let records: Vec<_> = m
                .iter()
                .filter(|(_, x)| field(x, "filename") == n && same_hash(x, &v))
                .collect();
            v["filename"] = json!(n);
            v["enabled"] = json!(on);
            v["projectIds"] = json!(records.iter().map(|(k, _)| k).collect::<Vec<_>>());
            v["source"] = json!(records
                .first()
                .map(|(_, x)| field(x, "source"))
                .unwrap_or("manual"));
            v["name"] = json!(records
                .first()
                .map(|(_, x)| field(x, "name"))
                .filter(|x| !x.is_empty())
                .unwrap_or(&n));
            out.push(v);
        }
    }
    Ok(out)
}
// The UI uses provider file hashes rather than claiming a title match is proof.
pub async fn identify(p: &Value, i: &Value) -> Result<Value> {
    let cat = field(i, "category");
    let d = directory(p, i)?;
    let local = index(&d, cat, &metadata(&d)?, true)?;
    let hits = i["hits"].as_array().ok_or("Invalid content results")?;
    if hits.len() > 40 {
        return Err("Too many content results".into());
    }
    if local.is_empty() {
        return Ok(json!({}));
    }
    let cf = field(i, "platform") == "curseforge";
    let c = client()?;
    let mut tasks = tokio::task::JoinSet::new();
    for hit in hits {
        let (c, p, local, hit, cat) = (
            c.clone(),
            (*p).clone(),
            local.clone(),
            (*hit).clone(),
            cat.to_owned(),
        );
        tasks.spawn(async move {
            let pid = field(&hit,"id").to_owned();
            let key = if cf { format!("curseforge-{pid}") } else { pid.clone() };
            let matched = |x: &Value| json!({"status":"installed","filename":x["filename"],"source":x["source"],"enabled":x["enabled"]});
            if let Some(x) = local.iter().find(|x|x["projectIds"].as_array().is_some_and(|a|a.contains(&json!(key)))) {
                return (pid,matched(x));
            }
            let request = async {
                if cf {
                    if pid.parse::<u64>().ok().filter(|x|*x>0).is_none() { return Err("Invalid project".into()); }
                    let mut q = vec![("modId",pid.clone()),("gameVersion",field(&p,"minecraftVersion").into()),("category",cat.clone())];
                    if cat == "mod" { q.push(("loader",field(&p,"loader").into())); }
                    let v = get(&c,&format!("{CF}/files"),&q).await?;
                    Ok::<Vec<Value>, String>(v["data"].as_array().into_iter().flatten().map(hashes_cf).collect::<Vec<_>>())
                } else {
                    if !id(&pid) { return Err("Invalid project".into()); }
                    let v = get(&c,&format!("{MR}/project/{pid}/version"),&[]).await?;
                    Ok(v.as_array().into_iter().flatten().flat_map(|v|v["files"].as_array().into_iter().flatten()).map(|f|f["hashes"].clone()).collect::<Vec<_>>())
                }
            };
            if let Ok(Ok(hashes)) = tokio::time::timeout(Duration::from_secs(12),request).await {
                if let Some(x) = local.iter().find(|x|hashes.iter().any(|h|same_hash(x,h))) { return (pid,matched(x)); }
            }
            let title = normalized(field(&hit,"title"));
            let slug = normalized(field(&hit,"slug"));
            let possible = local.iter().find(|x| [field(x,"name"),field(x,"filename")].iter().any(|s| {
                let n = normalized(s); n.len() >= 3 && (n == title || n == slug)
            }));
            (pid,possible.map(|x|json!({"status":"possible","filename":x["filename"]})).unwrap_or(Value::Null))
        });
    }
    let mut out = Map::new();
    while let Some(r) = tasks.join_next().await {
        if let Ok((id, v)) = r {
            if !v.is_null() {
                out.insert(id, v);
            }
        }
    }
    Ok(json!(out))
}
#[derive(Clone)]
struct Item {
    key: String,
    version: String,
    name: String,
    filename: String,
    url: String,
    hashes: Value,
    description: String,
    icon: String,
    source: &'static str,
    category: String,
}
impl Item {
    fn meta(&self) -> Value {
        json!({"filename":self.filename,"name":self.name,"description":self.description,"iconUrl":self.icon,"source":self.source,"category":self.category,"versionId":self.version,"sha1":self.hashes["sha1"],"sha512":self.hashes["sha512"]})
    }
}
async fn mr_version(
    c: &reqwest::Client,
    p: &Value,
    cat: &str,
    pid: &str,
    vid: &str,
) -> Result<Value> {
    if !vid.is_empty() {
        if !id(vid) {
            return Err("Invalid version ID".into());
        }
        let v = get(c, &format!("{MR}/version/{vid}"), &[]).await?;
        if (!pid.is_empty() && field(&v, "project_id") != pid) || !compatible(&v, p, cat) {
            return Err("Required dependency version is incompatible".into());
        }
        return Ok(v);
    }
    if !id(pid) {
        return Err("Invalid project ID".into());
    }
    let mut q = vec![("game_versions", json!([p["minecraftVersion"]]).to_string())];
    if cat == "mod" || cat == "datapack" {
        q.push((
            "loaders",
            json!([if cat == "datapack" {
                "datapack"
            } else {
                field(p, "loader")
            }])
            .to_string(),
        ));
    }
    let vs = get(c, &format!("{MR}/project/{pid}/version"), &q).await?;
    let ext = |f: &Value| {
        if cat == "modpack" {
            component(field(f, "filename")) && field(f, "filename").ends_with(".mrpack")
        } else {
            valid_file(field(f, "filename"), cat)
        }
    };
    let a = vs.as_array().ok_or("Invalid versions")?;
    let eligible = |v: &&Value| {
        compatible(v, p, cat) && v["files"].as_array().is_some_and(|a| a.iter().any(ext))
    };
    a.iter()
        .filter(eligible)
        .find(|v| field(v, "version_type") == "release")
        .or_else(|| a.iter().find(eligible))
        .cloned()
        .ok_or_else(|| format!("No compatible Modrinth version for {pid}"))
}
fn mr_item(v: &Value, pj: &Value, cat: &str) -> Result<Item> {
    let valid = |f: &&Value| {
        if cat == "modpack" {
            component(field(f, "filename")) && field(f, "filename").ends_with(".mrpack")
        } else {
            valid_file(field(f, "filename"), cat)
        }
    };
    let a = v["files"].as_array().ok_or("Missing files")?;
    let f = a
        .iter()
        .filter(valid)
        .find(|f| f["primary"].as_bool() == Some(true))
        .or_else(|| a.iter().find(valid))
        .ok_or("No compatible file")?;
    Ok(Item {
        key: field(v, "project_id").into(),
        version: field(v, "id").into(),
        name: field(pj, "title").into(),
        filename: field(f, "filename").into(),
        url: field(f, "url").into(),
        hashes: f["hashes"].clone(),
        description: field(pj, "description").into(),
        icon: field(pj, "icon_url").into(),
        source: "modrinth",
        category: cat.into(),
    })
}
async fn cf_file(
    c: &reqwest::Client,
    p: &Value,
    cat: &str,
    mid: u64,
    fid: Option<u64>,
) -> Result<Value> {
    if mid == 0 {
        return Err("Invalid CurseForge project".into());
    }
    let mut f = if let Some(fid) = fid {
        get(
            c,
            &format!("{CF}/file"),
            &[("modId", mid.to_string()), ("fileId", fid.to_string())],
        )
        .await?["data"]
            .clone()
    } else {
        let mut q = vec![
            ("modId", mid.to_string()),
            ("gameVersion", field(p, "minecraftVersion").into()),
            ("category", cat.into()),
        ];
        if cat == "mod" {
            q.push(("loader", field(p, "loader").into()));
        }
        let vs = get(c, &format!("{CF}/files"), &q).await?;
        vs["data"]
            .as_array()
            .and_then(|a| {
                a.iter().find(|f| {
                    valid_file(field(f, "fileName"), cat)
                        && f["gameVersions"]
                            .as_array()
                            .is_some_and(|a| a.contains(&p["minecraftVersion"]))
                })
            })
            .cloned()
            .ok_or("No compatible CurseForge file")?
    };
    if f.is_null() {
        return Err("Missing CurseForge file".into());
    }
    if field(&f, "downloadUrl").is_empty() && f["allowModDistribution"].as_bool() != Some(false) {
        if let Some(fid) = f["id"].as_u64() {
            let detail = get(
                c,
                &format!("{CF}/file"),
                &[("modId", mid.to_string()), ("fileId", fid.to_string())],
            )
            .await?;
            if let (Some(a), Some(b)) = (f.as_object_mut(), detail["data"].as_object()) {
                a.extend(b.clone());
            }
        }
    }
    Ok(f)
}
fn cf_item(f: &Value, mid: u64, cat: &str) -> Result<Item> {
    let n = field(f, "fileName");
    if !valid_file(n, cat) {
        return Err("Invalid CurseForge filename".into());
    }
    if f["allowModDistribution"].as_bool() == Some(false) || field(f, "downloadUrl").is_empty() {
        return Err(format!("CurseForge manual download required: {n}"));
    }
    Ok(Item {
        key: format!("curseforge-{mid}"),
        version: f["id"].to_string(),
        name: field(f, "displayName").into(),
        filename: n.into(),
        url: field(f, "downloadUrl").into(),
        hashes: hashes_cf(f),
        description: String::new(),
        icon: String::new(),
        source: "curseforge",
        category: cat.into(),
    })
}
struct Plan<'a> {
    c: &'a reqwest::Client,
    p: &'a Value,
    cat: &'a str,
    items: Vec<Item>,
    seen: Map<String, Value>,
    existing: &'a Map<String, Value>,
}
impl<'a> Plan<'a> {
    fn visit<'b>(
        &'b mut self,
        pid: String,
        vid: String,
        cf: bool,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<()>> + Send + 'b>> {
        Box::pin(async move {
            if self.seen.len() >= 256 {
                return Err("Too many dependencies".into());
            }
            let (item, deps) = if cf {
                let mid = pid.parse::<u64>().map_err(err)?;
                let f = cf_file(self.c, self.p, self.cat, mid, vid.parse().ok()).await?;
                let item = cf_item(&f, mid, self.cat)?;
                (
                    item,
                    f["dependencies"].as_array().cloned().unwrap_or_default(),
                )
            } else {
                let mut preferred = vid.clone();
                if preferred.is_empty() {
                    if let Some(old) = self.existing.get(&pid) {
                        let oldv = field(old, "versionId");
                        if id(oldv) {
                            preferred = oldv.to_owned();
                        } else {
                            let h = field(old, "sha1");
                            if h.len() == 40 && h.bytes().all(|x| x.is_ascii_hexdigit()) {
                                if let Ok(v) = get(
                                    self.c,
                                    &format!("{MR}/version_file/{h}"),
                                    &[("algorithm", "sha1".into())],
                                )
                                .await
                                {
                                    if compatible(&v, self.p, self.cat)
                                        && field(&v, "project_id") == pid
                                    {
                                        preferred = field(&v, "id").to_owned();
                                    }
                                }
                            }
                        }
                    }
                }
                let v = mr_version(self.c, self.p, self.cat, &pid, &preferred).await?;
                let key = field(&v, "project_id");
                if !id(key) {
                    return Err("Invalid dependency project".into());
                }
                let pj = get(self.c, &format!("{MR}/project/{key}"), &[]).await?;
                if self.cat != "datapack" && field(&pj, "project_type") != self.cat {
                    return Err("Content type mismatch".into());
                }
                let item = mr_item(&v, &pj, self.cat)?;
                (
                    item,
                    v["dependencies"].as_array().cloned().unwrap_or_default(),
                )
            };
            if let Some(old) = self.seen.get(&item.key) {
                if old.as_str() != Some(item.version.as_str()) {
                    return Err(format!("Conflicting required versions: {}", item.name));
                }
                return Ok(());
            }
            self.seen.insert(item.key.clone(), json!(item.version));
            for dep in deps {
                if cf {
                    if dep["relationType"].as_u64() == Some(3) {
                        self.visit(
                            dep["modId"]
                                .as_u64()
                                .ok_or("Invalid dependency")?
                                .to_string(),
                            String::new(),
                            true,
                        )
                        .await?;
                    }
                } else if field(&dep, "dependency_type") == "required" {
                    let p = field(&dep, "project_id").to_owned();
                    let v = field(&dep, "version_id").to_owned();
                    if p.is_empty() && v.is_empty() {
                        return Err("Required external dependency has no project ID".into());
                    }
                    self.visit(p, v, false).await?;
                }
            }
            self.items.push(item);
            Ok(())
        })
    }
}
struct Rollback {
    files: Vec<PathBuf>,
    committed: bool,
}
impl Drop for Rollback {
    fn drop(&mut self) {
        if !self.committed {
            for p in &self.files {
                let _ = fs::remove_file(p);
            }
        }
    }
}
pub async fn install(p: &Value, i: &Value, cf: bool) -> Result<Value> {
    let cat = field(i, "category");
    if cat == "mod" && field(p, "loader") == "vanilla" {
        return Err("Mods require a mod loader".into());
    }
    let d = directory(p, i)?;
    let off = disabled(&d);
    safe_dir(&off)?;
    let mut m = metadata(&d)?;
    let c = client()?;
    let pid = if cf {
        i["modId"].as_u64().ok_or("Invalid project ID")?.to_string()
    } else {
        field(i, "projectId").to_owned()
    };
    let mut plan = Plan {
        c: &c,
        p,
        cat,
        items: vec![],
        seen: Map::new(),
        existing: &m,
    };
    plan.visit(pid, String::new(), cf).await?;
    let items = plan.items;
    let main = items
        .last()
        .ok_or("Empty installation plan")?
        .filename
        .clone();
    let mut rb = Rollback {
        files: vec![],
        committed: false,
    };
    let mut installed = 0;
    let mut local = index(&d, cat, &m, false)?;
    for (position, item) in items.iter().enumerate() {
        let is_main = position + 1 == items.len();
        let n = &item.filename;
        let active = d.join(n);
        let inactive = off.join(n);
        let exact = local
            .iter()
            .filter(|x| same_hash(x, &item.hashes))
            .max_by_key(|x| x["enabled"].as_bool().unwrap_or(false));
        if let Some(old) = exact {
            if is_main {
                return Err(format!("COBBLE_DUPLICATE: {}", field(old, "filename")));
            }
            if old["enabled"].as_bool() != Some(true) {
                return Err(format!(
                    "Enable existing dependency first: {}",
                    field(old, "filename")
                ));
            }
            // Keep the original source and filename, not a misleading new install record.
            continue;
        }
        if let Some(old) = local.iter().find(|x| {
            x["projectIds"]
                .as_array()
                .is_some_and(|a| a.contains(&json!(item.key)))
        }) {
            return Err(format!(
                "COBBLE_VERSION_CONFLICT: {}",
                field(old, "filename")
            ));
        }
        if exists(&active) || exists(&inactive) {
            return Err(format!("File conflict: {n}"));
        }
        fs::create_dir_all(&d).map_err(err)?;
        let stage = tempfile::tempdir_in(&d).map_err(err)?;
        download(&c, stage.path(), n, &item.url, &item.hashes, item.source).await?;
        let candidate = stage.path().join(n);
        let mut ident = identity(&candidate, cat)?;
        if let Some(old) = local
            .iter()
            .find(|x| same_hash(x, &ident) || (cat == "mod" && same_ids(x, &ident)))
        {
            return Err(format!(
                "{}: {}",
                if is_main {
                    "COBBLE_DUPLICATE"
                } else {
                    "COBBLE_VERSION_CONFLICT"
                },
                field(old, "filename")
            ));
        }
        fs::hard_link(&candidate, &active).map_err(err)?;
        rb.files.push(active);
        installed += 1;
        let mut meta = item.meta();
        meta["sha1"] = ident["sha1"].clone();
        meta["sha512"] = ident["sha512"].clone();
        meta["internalIds"] = ident["internalIds"].clone();
        meta["normalizedName"] = json!(normalized(n));
        m.insert(item.key.clone(), meta);
        ident["filename"] = json!(n);
        ident["enabled"] = json!(true);
        ident["projectIds"] = json!([item.key]);
        local.push(ident);
    }
    store(&d, &m)?;
    rb.committed = true;
    Ok(json!({"success":true,"filename":main,"profileName":p["name"],"installedFiles":installed}))
}
fn relative(s: &str) -> Result<PathBuf> {
    let mut p = PathBuf::new();
    for part in s.split('/') {
        if !component(part) {
            return Err("Unsafe modpack path".into());
        }
        p.push(part);
    }
    Ok(p)
}
fn pack_path(base: &Path, s: &str) -> Result<PathBuf> {
    let p = relative(s)?;
    let first = p
        .components()
        .next()
        .and_then(|x| x.as_os_str().to_str())
        .unwrap_or("");
    if p.components().any(|c| c.as_os_str() == ".cobble-mods.json")
        || matches!(
            first,
            "launcher-settings.json"
                | ".cobble-mods.json"
                | "java"
                | "versions"
                | "libraries"
                | "assets"
                | "natives"
        )
    {
        return Err("Reserved modpack path".into());
    }
    Ok(base.join(p))
}
fn manifest(z: &mut zip::ZipArchive<fs::File>, name: &str) -> Result<Value> {
    let f = z.by_name(name).map_err(err)?;
    if f.size() > 8 * 1024 * 1024 {
        return Err("Manifest too large".into());
    }
    serde_json::from_reader(f.take(8 * 1024 * 1024 + 1)).map_err(err)
}
fn overrides(
    z: &mut zip::ZipArchive<fs::File>,
    prefix: &str,
    base: &Path,
    total: &mut u64,
) -> Result<()> {
    if !component(prefix) {
        return Err("Invalid overrides folder".into());
    }
    let prefix = format!("{prefix}/");
    for j in 0..z.len() {
        let mut f = z.by_index(j).map_err(err)?;
        let name = f.name().to_owned();
        let Some(rest) = name.strip_prefix(&prefix) else {
            continue;
        };
        if rest.is_empty() || f.is_dir() {
            continue;
        }
        if f.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err("Symlink in modpack".into());
        }
        let target = pack_path(base, rest)?;
        *total = total.checked_add(f.size()).ok_or("Archive too large")?;
        if *total > 2 * 1024 * 1024 * 1024 || f.size() > 512 * 1024 * 1024 {
            return Err("Archive too large".into());
        }
        let dir = target.parent().ok_or("Invalid override")?;
        safe_dir(dir)?;
        fs::create_dir_all(dir).map_err(err)?;
        if exists(&target) && !regular(&target) {
            return Err("Unsafe override destination".into());
        }
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
        let size = f.size();
        let written = std::io::copy(&mut (&mut f).take(size + 1), &mut tmp).map_err(err)?;
        if written != size {
            return Err("Invalid archive size".into());
        }
        tmp.persist(target).map_err(err)?;
    }
    Ok(())
}
pub async fn pack(p: &Value, i: &Value, cf: bool) -> Result<(Value, tempfile::TempDir, u64)> {
    let c = client()?;
    let item = if cf {
        let mid = i["modId"].as_u64().ok_or("Invalid modpack ID")?;
        let f = cf_file(&c, p, "modpack", mid, None).await?;
        cf_item(&f, mid, "modpack")?
    } else {
        let v = mr_version(&c, p, "modpack", field(i, "projectId"), "").await?;
        let pj = get(
            &c,
            &format!("{MR}/project/{}", field(&v, "project_id")),
            &[],
        )
        .await?;
        if field(&pj, "project_type") != "modpack" {
            return Err("Not a modpack".into());
        }
        mr_item(&v, &pj, "modpack")?
    };
    let archive = tempfile::tempdir().map_err(err)?;
    download(
        &c,
        archive.path(),
        &item.filename,
        &item.url,
        &item.hashes,
        item.source,
    )
    .await?;
    let mut z =
        zip::ZipArchive::new(fs::File::open(archive.path().join(&item.filename)).map_err(err)?)
            .map_err(err)?;
    if z.len() > 30000 {
        return Err("Too many archive entries".into());
    }
    let m = manifest(
        &mut z,
        if cf {
            "manifest.json"
        } else {
            "modrinth.index.json"
        },
    )?;
    let mut loader = "vanilla".to_owned();
    let mut lv = String::new();
    let mc = if cf {
        if field(&m, "manifestType") != "minecraftModpack" {
            return Err("Invalid CurseForge manifest".into());
        }
        if let Some(ls) = m["minecraft"]["modLoaders"].as_array() {
            if let Some(l) = ls
                .iter()
                .find(|l| l["primary"].as_bool() == Some(true))
                .or_else(|| ls.first())
            {
                let (a, b) = field(l, "id")
                    .split_once('-')
                    .ok_or("Invalid modpack loader")?;
                loader = a.into();
                lv = b.into();
            }
        }
        field(&m["minecraft"], "version").to_owned()
    } else {
        if field(&m, "game") != "minecraft" {
            return Err("Invalid Modrinth manifest".into());
        }
        for (key, l) in [
            ("fabric-loader", "fabric"),
            ("quilt-loader", "quilt"),
            ("forge", "forge"),
            ("neoforge", "neoforge"),
        ] {
            let v = field(&m["dependencies"], key);
            if !v.is_empty() {
                if loader != "vanilla" {
                    return Err("Multiple modpack loaders".into());
                }
                loader = l.into();
                lv = v.into();
            }
        }
        field(&m["dependencies"], "minecraft").to_owned()
    };
    if mc != field(p, "minecraftVersion")
        || !matches!(
            loader.as_str(),
            "vanilla" | "fabric" | "forge" | "neoforge" | "quilt"
        )
        || (loader != "vanilla"
            && (lv.is_empty()
                || lv.len() > 100
                || !lv
                    .bytes()
                    .all(|x| x.is_ascii_alphanumeric() || b"._+-".contains(&x))))
    {
        return Err("Invalid or incompatible modpack loader/version".into());
    }
    let uid = uuid::Uuid::new_v4().to_string();
    let name = field(&m, "name")
        .trim()
        .chars()
        .take(60)
        .collect::<String>();
    let name = if name.is_empty() {
        item.name.clone()
    } else {
        name
    };
    let slug = crate::minecraft::choose_folder(&uid, &name, &[])?;
    let profile = json!({"id":uid,"slug":slug,"name":name,"minecraftVersion":mc,"loader":loader,"loaderVersion":lv,"maxRam":p["maxRam"],"javaMode":"auto","javaPath":"","modpack":{"projectId":item.key,"source":item.source,"category":"modpack","name":item.name,"versionId":item.version}});
    let dest = root(&profile)?;
    let parent = dest.parent().ok_or("Invalid instance root")?;
    safe_dir(parent)?;
    fs::create_dir_all(parent).map_err(err)?;
    let stage = tempfile::tempdir_in(parent).map_err(err)?;
    let base = stage.path();
    let files = m["files"].as_array().ok_or("Invalid modpack files")?;
    if files.len() > 5000 {
        return Err("Too many modpack files".into());
    }
    let mut count = 0;
    let mut total = 0u64;
    for f in files {
        if cf {
            if f["required"].as_bool() == Some(false) {
                continue;
            }
            let mid = f["projectID"].as_u64().ok_or("Invalid project ID")?;
            let fid = f["fileID"].as_u64().ok_or("Invalid file ID")?;
            let detail = cf_file(&c, &profile, "mod", mid, Some(fid)).await?;
            let cat = if field(&detail, "fileName")
                .to_ascii_lowercase()
                .ends_with(".jar")
            {
                "mod"
            } else {
                match detail["classId"].as_u64() {
                    Some(12) => "resourcepack",
                    Some(6552) => "shader",
                    _ => return Err("Unknown modpack file category".into()),
                }
            };
            let x = cf_item(&detail, mid, cat)?;
            let dir = base.join(match cat {
                "mod" => "mods",
                "shader" => "shaderpacks",
                _ => "resourcepacks",
            });
            download(&c, &dir, &x.filename, &x.url, &x.hashes, x.source).await?;
            let mut data = metadata(&dir)?;
            data.insert(x.key.clone(), x.meta());
            store(&dir, &data)?;
        } else {
            if field(&f["env"], "client") == "unsupported"
                || field(&f["env"], "client") == "optional"
            {
                continue;
            }
            let path = pack_path(base, field(f, "path"))?;
            let dir = path.parent().ok_or("Invalid file path")?;
            let n = path
                .file_name()
                .and_then(|x| x.to_str())
                .ok_or("Invalid file name")?;
            let urls = f["downloads"].as_array().ok_or("No download URL")?;
            let mut ok = false;
            let mut error = String::from("No supported download URL");
            for url in urls.iter().filter_map(Value::as_str) {
                let source = if url.starts_with("https://cdn.modrinth.com/") {
                    "modrinth"
                } else {
                    "curseforge"
                };
                match download(&c, dir, n, url, &f["hashes"], source).await {
                    Ok(()) => {
                        ok = true;
                        break;
                    }
                    Err(e) => error = e,
                }
            }
            if !ok {
                return Err(error);
            }
        }
        count += 1;
    }
    if cf {
        let pre = field(&m, "overrides");
        overrides(
            &mut z,
            if pre.is_empty() { "overrides" } else { pre },
            base,
            &mut total,
        )?;
    } else {
        overrides(&mut z, "overrides", base, &mut total)?;
        overrides(&mut z, "client-overrides", base, &mut total)?;
    }
    Ok((profile, stage, count))
}
pub fn commit_pack(profile: &Value, stage: &tempfile::TempDir) -> Result<PathBuf> {
    let d = root(profile)?;
    safe_dir(&d)?;
    if exists(&d) {
        return Err("Instance already exists".into());
    }
    fs::rename(stage.path(), &d).map_err(err)?;
    Ok(d)
}

#[cfg(test)]
mod content_v3_tests {
    use super::*;
    #[test]
    fn hashes_match_across_providers() {
        assert!(same_hash(
            &json!({"sha1":"abc","sha512":"def"}),
            &json!({"sha1":"ABC"})
        ));
        assert!(!same_hash(
            &json!({"sha1":"abc","sha512":"def"}),
            &json!({"sha1":"abc","sha512":"bad"})
        ));
        assert!(!same_hash(&json!({}), &json!({})));
    }
    #[test]
    fn normalized_names_are_consistent() {
        assert_eq!(normalized("Sodium-Fabric-0.5.8+mc1.21.jar"), "sodium");
        assert_eq!(normalized("sodium-0.5.8.jar"), "sodium");
    }
    #[test]
    fn detects_manual_and_disabled_files_by_hash_and_mod_id() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path().join("mods");
        let off = disabled(&d);
        fs::create_dir_all(&off).unwrap();
        let path = off.join("different-name.jar");
        let mut z = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        z.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(br#"{"id":"modmenu"}"#).unwrap();
        z.finish().unwrap();
        let items = index(&d, "mod", &Map::new(), false).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["enabled"], json!(false));
        assert_eq!(items[0]["source"], json!("manual"));
        assert!(same_hash(&items[0], &file_hashes(&path).unwrap()));
        assert!(same_ids(&items[0], &json!({"internalIds":["modmenu"]})));
    }
}
