//! Microsoft public-client authentication. Tokens never cross the IPC boundary.
use reqwest::{Client, Response};
use serde_json::{json, Value};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use tokio::sync::Mutex;

type Result<T> = std::result::Result<T, String>;
const DEVICE: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const TOKEN: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const SCOPE: &str = "XboxLive.signin offline_access";
#[derive(Default)]
pub struct AuthState {
    session: Mutex<Option<Session>>,
    login: Mutex<()>,
    cancelled: AtomicBool,
}
struct Session {
    profile: Value,
    _minecraft_token: String,
    expires: Instant,
}
fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Missing authentication field: {key}"))
}
fn client_id() -> Result<String> {
    let id = std::env::var("COBBLE_MICROSOFT_CLIENT_ID").ok().filter(|s| !s.trim().is_empty())
        .or_else(|| option_env!("COBBLE_MICROSOFT_CLIENT_ID").map(str::to_owned))
        .ok_or("Microsoft login is not configured. Set COBBLE_MICROSOFT_CLIENT_ID to the approved CobbleLauncher application ID.")?;
    uuid::Uuid::parse_str(id.trim())
        .map_err(|_| "Invalid Microsoft application (client) ID".to_owned())?;
    Ok(id.trim().to_owned())
}
fn http() -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("ZaviraStudios/CobbleLauncher/2.0.0")
        .build()
        .map_err(|_| "Could not initialize authentication HTTP client".into())
}
async fn checked(
    response: std::result::Result<Response, reqwest::Error>,
    stage: &str,
) -> Result<Value> {
    let r = response.map_err(|_| format!("{stage}: network request failed"))?;
    let status = r.status();
    if !status.is_success() {
        if stage == "Minecraft Services" && status.as_u16() == 403 {
            return Err("Minecraft Services rejected the application (403). Verify that CobbleLauncher's own client ID has Minecraft API approval.".into());
        }
        if stage == "XSTS" {
            return Err(format!("Xbox authorization failed ({status}). Check the account's Xbox profile and family permissions."));
        }
        return Err(format!("{stage}: HTTP {status}"));
    }
    r.json()
        .await
        .map_err(|_| format!("{stage}: invalid response"))
}
fn open_browser(uri: &str) {
    // Only exact, Microsoft-owned device verification destinations are accepted.
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open").arg(uri).spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", uri])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(uri).spawn();
    }
}

fn credential_entry() -> Result<keyring::Entry> {
    keyring::Entry::new("com.cobblelauncher.alpha", "microsoft-refresh-token")
        .map_err(|_| "Could not access credential storage".into())
}

async fn save_refresh_token(token: String) -> Result<()> {
    tokio::task::spawn_blocking(move || {
        credential_entry()?
            .set_password(&token)
            .map_err(|_| "Could not save Microsoft session".into())
    })
    .await
    .map_err(|_| "Credential storage unavailable")?
}

async fn load_refresh_token() -> Result<Option<String>> {
    tokio::task::spawn_blocking(|| match credential_entry()?.get_password() {
        Ok(token) => Ok(Some(token)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(_) => Err("Could not read Microsoft session".into()),
    })
    .await
    .map_err(|_| "Credential storage unavailable")?
}

async fn delete_refresh_token() -> Result<()> {
    tokio::task::spawn_blocking(|| match credential_entry()?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(_) => Err("Could not remove saved session".into()),
    })
    .await
    .map_err(|_| "Credential storage unavailable")?
}

impl AuthState {
    pub(crate) async fn launch_profile(&self) -> Result<lighty_launcher::auth::UserProfile> {
        use lighty_launcher::auth::{AuthProvider, UserProfile};

        if self.restore().await.is_null() {
            return Err("minecraftLoginRequired".into());
        }

        let session = self.session.lock().await;

        let current = session.as_ref().ok_or("minecraftLoginRequired")?;

        if Instant::now() >= current.expires {
            return Err("minecraftSessionExpired".into());
        }

        Ok(UserProfile {
            id: None,
            username: field(&current.profile, "name")?.to_owned(),
            uuid: field(&current.profile, "uuid")?.to_owned(),
            access_token: Some(current._minecraft_token.clone().into()),
            token_handle: None,
            xuid: None,
            email: None,
            email_verified: false,
            money: None,
            role: None,
            banned: false,
            provider: AuthProvider::Microsoft {
                client_id: client_id()?,
                refresh_token: None,
            },
        })
    }
    pub(crate) async fn minecraft_token(&self) -> Result<String> {
        if self.restore().await.is_null() {
            return Err("minecraftLoginRequired".into());
        }

        let session = self.session.lock().await;

        let current = session.as_ref().ok_or("minecraftLoginRequired")?;

        Ok(current._minecraft_token.clone())
    }

    fn check_cancel(&self) -> Result<()> {
        if self.cancelled.load(Ordering::SeqCst) {
            Err("Microsoft sign-in cancelled".into())
        } else {
            Ok(())
        }
    }
    pub fn cancel(&self) -> Value {
        self.cancelled.store(true, Ordering::SeqCst);
        json!({"success":true})
    }
    pub async fn restore(&self) -> Value {
        let _guard = self.login.lock().await;

        {
            let session = self.session.lock().await;

            if let Some(current) = session.as_ref() {
                if Instant::now() + Duration::from_secs(60) < current.expires {
                    return current.profile.clone();
                }
            }
        }

        self.cancelled.store(false, Ordering::SeqCst);

        match self.refresh_session().await {
            Ok(profile) => profile,
            Err(_) => {
                eprintln!("[Auth] Saved session could not be restored");
                *self.session.lock().await = None;
                Value::Null
            }
        }
    }

    async fn refresh_session(&self) -> Result<Value> {
        let refresh = load_refresh_token()
            .await?
            .ok_or("minecraftLoginRequired")?;

        let id = client_id()?;
        let http = http()?;

        let response = http
            .post(TOKEN)
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", id.as_str()),
                ("refresh_token", refresh.as_str()),
                ("scope", SCOPE),
            ])
            .send()
            .await
            .map_err(|_| "Microsoft refresh request failed")?;

        let status = response.status();

        let mut msa: Value = response
            .json()
            .await
            .map_err(|_| "Invalid Microsoft refresh response")?;

        if !status.is_success() {
            if matches!(
                msa["error"].as_str(),
                Some("invalid_grant" | "interaction_required")
            ) {
                delete_refresh_token().await?;
            }

            return Err("Microsoft session refresh failed".into());
        }

        if !msa["refresh_token"].is_string() {
            msa["refresh_token"] = json!(refresh);
        }

        self.complete_login(&http, msa).await
    }

    pub async fn logout(&self) -> Result<Value> {
        self.cancel();

        let _guard = self.login.lock().await;

        delete_refresh_token().await?;

        *self.session.lock().await = None;

        Ok(json!({"success":true}))
    }

    pub async fn sign_in(&self, app: &AppHandle) -> Result<Value> {
        let _guard = self
            .login
            .try_lock()
            .map_err(|_| "Microsoft sign-in already running")?;
        self.cancelled.store(false, Ordering::SeqCst);
        let id = client_id()?;
        let http = http()?;
        let d = checked(
            http.post(DEVICE)
                .form(&[("client_id", id.as_str()), ("scope", SCOPE)])
                .send()
                .await,
            "Microsoft device authorization",
        )
        .await?;
        let code = field(&d, "user_code")?;
        let device = field(&d, "device_code")?;
        let uri = field(&d, "verification_uri")?;
        if !matches!(
            uri,
            "https://microsoft.com/devicelogin"
                | "https://www.microsoft.com/devicelogin"
                | "https://microsoft.com/link"
                | "https://www.microsoft.com/link"
        ) {
            return Err("Unexpected Microsoft verification URL".into());
        }
        let ttl = d["expires_in"].as_u64().unwrap_or(900).min(1800);
        let deadline = Instant::now() + Duration::from_secs(ttl);
        let mut interval = d["interval"].as_u64().unwrap_or(5).max(5).min(60);
        self.check_cancel()?;
        app.emit("microsoft-device-code", json!({"code":code,"url":uri}))
            .map_err(|_| "Could not display Microsoft sign-in code")?;
        open_browser(uri);
        let msa = loop {
            for _ in 0..interval {
                self.check_cancel()?;
                if Instant::now() >= deadline {
                    return Err("Microsoft sign-in code expired".into());
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            self.check_cancel()?;
            let r = http
                .post(TOKEN)
                .form(&[
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ("client_id", id.as_str()),
                    ("device_code", device),
                ])
                .send()
                .await
                .map_err(|_| "Microsoft token request failed")?;
            let status = r.status();
            let v: Value = r
                .json()
                .await
                .map_err(|_| "Invalid Microsoft token response")?;
            if status.is_success() {
                break v;
            }
            match v["error"].as_str() {
                Some("authorization_pending") => {}
                Some("slow_down") => interval = (interval + 5).min(120),
                Some("authorization_declined" | "access_denied") => {
                    return Err("Microsoft sign-in declined".into())
                }
                Some("expired_token" | "code_expired") => {
                    return Err("Microsoft sign-in code expired".into())
                }
                _ => return Err(format!("Microsoft token request rejected ({status})")),
            }
        };
        self.complete_login(&http, msa).await
    }

    async fn complete_login(&self, http: &Client, msa: Value) -> Result<Value> {
        self.check_cancel()?;
        let access = field(&msa, "access_token")?;
        let xbl = checked(http.post("https://user.auth.xboxlive.com/user/authenticate").json(&json!({"Properties":{"AuthMethod":"RPS","SiteName":"user.auth.xboxlive.com","RpsTicket":format!("d={access}")},"RelyingParty":"http://auth.xboxlive.com","TokenType":"JWT"})).send().await,"Xbox Live").await?;
        self.check_cancel()?;
        let xsts = checked(http.post("https://xsts.auth.xboxlive.com/xsts/authorize").json(&json!({"Properties":{"SandboxId":"RETAIL","UserTokens":[field(&xbl,"Token")?]},"RelyingParty":"rp://api.minecraftservices.com/","TokenType":"JWT"})).send().await,"XSTS").await?;
        let uhs = field(&xsts["DisplayClaims"]["xui"][0], "uhs")?;
        self.check_cancel()?;
        let mc = checked(
            http.post("https://api.minecraftservices.com/authentication/login_with_xbox")
                .json(&json!({"identityToken":format!("XBL3.0 x={uhs};{}",field(&xsts,"Token")?)}))
                .send()
                .await,
            "Minecraft Services",
        )
        .await?;
        let mc_token = field(&mc, "access_token")?.to_owned();
        self.check_cancel()?;
        let ownership = checked(
            http.get("https://api.minecraftservices.com/entitlements/mcstore")
                .bearer_auth(&mc_token)
                .send()
                .await,
            "Minecraft entitlements",
        )
        .await?;
        if let Some(items) = ownership["items"].as_array() {
            println!("[Minecraft] Entitlements encontrados: {}", items.len());

            for item in items {
                println!(
                    "[Minecraft] Entitlement: {}",
                    item["name"].as_str().unwrap_or("unknown")
                );
            }
        } else {
            println!("[Minecraft] Resposta de entitlements inesperada");
        }
        if !ownership["items"].as_array().is_some_and(|items| {
            items.iter().any(|item| {
                matches!(
                    item["name"].as_str(),
                    Some(
                        "game_minecraft"
                            | "product_minecraft"
                            | "game_minecraft_java"
                            | "product_minecraft_java"
                    )
                )
            })
        }) {
            return Err("No supported Minecraft Java entitlement found. Verify your license or subscription.".into());
        }
        let p = checked(
            http.get("https://api.minecraftservices.com/minecraft/profile")
                .bearer_auth(&mc_token)
                .send()
                .await,
            "Minecraft profile",
        )
        .await?;
        let name = field(&p, "name")?;
        let uuid = field(&p, "id")?;
        if name.len() > 16
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || uuid.len() != 32
            || !uuid.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err("Invalid Minecraft profile".into());
        }
        let profile = json!({"name":name,"uuid":uuid});
        let expires = Instant::now()
            + Duration::from_secs(mc["expires_in"].as_u64().unwrap_or(3600).min(86400));
        self.check_cancel()?;

        if let Some(refresh) = msa["refresh_token"].as_str() {
            if save_refresh_token(refresh.to_owned()).await.is_err() {
                eprintln!("[Auth] Could not persist Microsoft session");
            }
        }

        let mut session = self.session.lock().await;
        self.check_cancel()?;
        *session = Some(Session {
            profile: profile.clone(),
            _minecraft_token: mc_token,
            expires,
        });
        Ok(profile)
    }
}
