//! Ely.by accounts: the OAuth device-code flow at account.ely.by, the profile (UUID and name),
//! token validation and refresh at authserver.ely.by, and authlib-injector, which the Java game
//! loads so that it signs in and joins servers through Ely.by. The flow follows AstralRinth's
//! Ely.by support, with three differences: the OAuth client is Horizon's own (`HORIZON_ELY_CLIENT_ID`,
//! never AstralRinth's), the injector comes from its official release and is pinned by SHA-256,
//! and nothing falls back to offline when Ely.by refuses. Ely.by's tokens live in the keychain
//! under `ely:<uuid>`, beside the Microsoft ones and never mixed with them.

use super::{
    bearer, now, request_through, send, str_field, Account, AccountKind, Accounts, Body,
    Interleaved, SecretStore, System,
};
use crate::java_launch::Player;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SERVICE: &str = "Ely.by";
const DEVICE_URL: &str = "https://account.ely.by/api/oauth2/v1/devicecode";
const TOKEN_URL: &str = "https://account.ely.by/api/oauth2/v1/token";
const PROFILE_URL: &str = "https://account.ely.by/api/account/v1/info";
const VALIDATE_URL: &str = "https://authserver.ely.by/auth/validate";
const SCOPE: &str = "account_info offline_access minecraft_server_session";
/// The server the injector sends the game to (the value after `=` in `-javaagent`).
pub const INJECTOR_SERVER: &str = "ely.by";
/// authlib-injector's official release, pinned: the jar is used only when its SHA-256 matches.
pub const INJECTOR_VERSION: &str = "1.2.8";
pub const INJECTOR_SHA256: &str = "9c7f4343e6c82034958ffb48c14a2cb0c85928be7283103ce17da00c6d5a7b10";
const INJECTOR_MAX_BYTES: u64 = 16 * 1024 * 1024;
/// A token with less than this left is renewed before the game starts.
const RENEW_BEFORE: u64 = 60;
/// Without an expiry from Ely.by, a token is kept as long as the account (99 years).
const NO_EXPIRY: u64 = 99 * 365 * 24 * 3600;

pub const NOT_CONFIGURED: &str =
    "Sign-in with Ely.by isn't configured in this build (HORIZON_ELY_CLIENT_ID).";
pub const SIGN_IN_AGAIN: &str = "Your Ely.by sign-in expired. Sign in with Ely.by again.";

/// The OAuth client ID for Horizon's Ely.by app: the run-time variable wins over the build-time
/// one, and an empty value means none.
pub fn client_id() -> Option<String> {
    std::env::var("HORIZON_ELY_CLIENT_ID")
        .ok()
        .or_else(|| option_env!("HORIZON_ELY_CLIENT_ID").map(str::to_owned))
        .map(|id| id.trim().to_owned())
        .filter(|id| !id.is_empty())
}

fn request(method: &str, url: &str) -> super::Request {
    request_through(Interleaved(System), crate::proxy::for_url(url), method, url)
}

/// What the player types at the Ely.by page. The device code is never shown or logged.
#[derive(Clone, PartialEq)]
pub struct DeviceCode {
    pub user_code: String,
    pub verification_url: String,
    device_code: String,
    pub expires_in: u64,
    pub interval: u64,
}

impl std::fmt::Debug for DeviceCode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DeviceCode(<hidden>)")
    }
}

/// Ely.by's tokens from one answer. The refresh token may be missing; the expiry may be too.
pub struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in: u64,
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tokens(<hidden>)")
    }
}

/// One poll of the device code.
#[derive(Debug)]
pub enum Poll {
    Pending,
    SlowDown,
    Denied,
    Expired,
    Authorized(Tokens),
}

/// What the keychain keeps for one Ely.by account.
#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ElySecrets {
    pub access_token: String,
    pub refresh_token: String,
    /// Unix seconds.
    pub expires_at: u64,
}

impl std::fmt::Debug for ElySecrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ElySecrets(<hidden>)")
    }
}

impl ElySecrets {
    fn from_tokens(tokens: Tokens) -> Self {
        Self {
            access_token: tokens.access_token,
            refresh_token: tokens.refresh_token,
            expires_at: now() + tokens.expires_in,
        }
    }
}

fn tokens(v: &Value) -> Option<Tokens> {
    Some(Tokens {
        access_token: str_field(v, "access_token").filter(|t| !t.is_empty())?,
        refresh_token: str_field(v, "refresh_token").unwrap_or_default(),
        expires_in: v["expires_in"]
            .as_u64()
            .filter(|e| *e > 0)
            .unwrap_or(NO_EXPIRY),
    })
}

/// The message for a failed answer: Ely.by's own text when it gave one.
fn failure(status: u16, v: &Value) -> String {
    str_field(v, "error_description")
        .or_else(|| str_field(v, "message"))
        .or_else(|| str_field(v, "error"))
        .unwrap_or_else(|| format!("{SERVICE} answered with status {status}."))
}

/// Reads one device-code poll's answer (the OAuth 2.0 device grant's error codes).
fn poll_answer(status: u16, v: &Value) -> Result<Poll, String> {
    if (200..300).contains(&status) {
        return tokens(v)
            .map(Poll::Authorized)
            .ok_or_else(|| format!("{SERVICE} sent no access token."));
    }
    match str_field(v, "error").as_deref() {
        Some("authorization_pending") => Ok(Poll::Pending),
        Some("slow_down") => Ok(Poll::SlowDown),
        Some("access_denied") => Ok(Poll::Denied),
        Some("expired_token") => Ok(Poll::Expired),
        _ => Err(failure(status, v)),
    }
}

/// Starts the device flow: the code, and the page where it is typed in (https only).
pub fn device_code(client_id: &str) -> Result<DeviceCode, String> {
    let (status, v) = send(
        request("POST", DEVICE_URL),
        Some(Body::Form(vec![("client_id", client_id), ("scope", SCOPE)])),
        SERVICE,
    )?;
    if !(200..300).contains(&status) {
        return Err(failure(status, &v));
    }
    let missing = || format!("{SERVICE} sent an incomplete sign-in code.");
    let device_code = str_field(&v, "device_code").ok_or_else(missing)?;
    let user_code = str_field(&v, "user_code").ok_or_else(missing)?;
    let verification_url = match str_field(&v, "verification_uri_complete") {
        Some(url) => url,
        None => format!(
            "{}?user_code={user_code}",
            str_field(&v, "verification_uri").ok_or_else(missing)?
        ),
    };
    if !verification_url.starts_with("https://") {
        return Err(format!("{SERVICE} gave a sign-in page that isn't secure."));
    }
    let expires_in = v["expires_in"]
        .as_u64()
        .filter(|e| *e > 0)
        .ok_or_else(missing)?;
    Ok(DeviceCode {
        user_code,
        verification_url,
        device_code,
        expires_in,
        interval: v["interval"].as_u64().unwrap_or(5).max(1),
    })
}

/// One poll of the device code.
pub fn poll(client_id: &str, device_code: &str) -> Result<Poll, String> {
    let (status, v) = send(
        request("POST", TOKEN_URL),
        Some(Body::Form(vec![
            ("client_id", client_id),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
            ("device_code", device_code),
        ])),
        SERVICE,
    )?;
    poll_answer(status, &v)
}

/// Exchanges a refresh token for new tokens. A refused refresh token means signing in again.
pub fn refresh(client_id: &str, refresh_token: &str) -> Result<Tokens, String> {
    let (status, v) = send(
        request("POST", TOKEN_URL),
        Some(Body::Form(vec![
            ("client_id", client_id),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("scope", SCOPE),
        ])),
        SERVICE,
    )?;
    if (200..300).contains(&status) {
        return tokens(&v).ok_or_else(|| format!("{SERVICE} sent no access token."));
    }
    if matches!(
        str_field(&v, "error").as_deref(),
        Some("invalid_grant" | "invalid_token" | "unauthorized_client")
    ) {
        return Err(SIGN_IN_AGAIN.into());
    }
    Err(failure(status, &v))
}

/// The profile's UUID (undashed, lowercase) and name.
fn profile(access_token: &str) -> Result<(String, String), String> {
    let (status, v) = send(
        bearer(request("GET", PROFILE_URL), access_token),
        None,
        SERVICE,
    )?;
    let (Some(uuid), Some(name)) = (str_field(&v, "uuid"), str_field(&v, "username")) else {
        return Err(format!("Could not read the {SERVICE} profile (status {status})."));
    };
    if !(200..300).contains(&status) {
        return Err(format!("Could not read the {SERVICE} profile (status {status})."));
    }
    Ok((uuid.replace('-', "").to_lowercase(), name))
}

/// Whether Ely.by still accepts `access_token` (its Yggdrasil validate endpoint).
fn token_valid(access_token: &str) -> Result<bool, String> {
    let (status, _) = send(
        request("POST", VALIDATE_URL),
        Some(Body::Json(json!({ "accessToken": access_token }))),
        SERVICE,
    )?;
    match status {
        200..=299 => Ok(true),
        400 | 401 => Ok(false),
        other => Err(format!(
            "{SERVICE} answered with status {other} when checking the sign-in."
        )),
    }
}

/// The whole device-code sign-in: shows the code through `show`, polls until Ely.by answers, and
/// reads the profile. `cancelled` is asked between polls; once it says yes, nothing is kept.
pub fn sign_in(
    client_id: &str,
    show: &dyn Fn(&DeviceCode),
    cancelled: &dyn Fn() -> bool,
) -> Result<(Account, ElySecrets), String> {
    let code = device_code(client_id)?;
    show(&code);
    let deadline = Instant::now() + Duration::from_secs(code.expires_in);
    let mut wait = Duration::from_secs(code.interval);
    let mut next = Instant::now() + wait;
    loop {
        if cancelled() {
            return Err("Sign-in with Ely.by was cancelled.".into());
        }
        if Instant::now() >= deadline {
            return Err("The Ely.by sign-in code expired. Start again.".into());
        }
        if Instant::now() < next {
            std::thread::sleep(Duration::from_millis(200));
            continue;
        }
        match poll(client_id, &code.device_code)? {
            Poll::Pending => {}
            Poll::SlowDown => wait += Duration::from_secs(5),
            Poll::Denied => return Err("Sign-in with Ely.by was refused.".into()),
            Poll::Expired => return Err("The Ely.by sign-in code expired. Start again.".into()),
            Poll::Authorized(tokens) => {
                let (uuid, name) = profile(&tokens.access_token)?;
                let account = Account {
                    uuid,
                    name,
                    skin: None,
                    cape: None,
                    kind: AccountKind::Ely,
                };
                return Ok((account, ElySecrets::from_tokens(tokens)));
            }
        }
        next = Instant::now() + wait;
    }
}

fn key(uuid: &str) -> String {
    format!("ely:{uuid}")
}

/// The keychain's Ely.by secrets for `uuid`, if it has them.
pub fn secrets_in(store: &dyn SecretStore, uuid: &str) -> Result<Option<ElySecrets>, String> {
    match store.get(&key(uuid))? {
        None => Ok(None),
        Some(text) => serde_json::from_str(&text).map(Some).map_err(|_| {
            "The Ely.by sign-in on this computer can't be read. Sign in with Ely.by again.".into()
        }),
    }
}

fn save_secrets(store: &dyn SecretStore, uuid: &str, secrets: &ElySecrets) -> Result<(), String> {
    store.set(
        &key(uuid),
        &serde_json::to_string(secrets).map_err(|e| e.to_string())?,
    )
}

/// Sign-out: the Ely.by secrets leave the keychain.
pub fn forget(store: &dyn SecretStore, uuid: &str) -> Result<(), String> {
    store.delete(&key(uuid))
}

/// Keeps a signed-in Ely.by account and its secrets, and selects it.
pub fn keep(
    store: &dyn SecretStore,
    accounts: &mut Accounts,
    account: Account,
    secrets: &ElySecrets,
) -> Result<(), String> {
    let _operation = super::session::lock(store)?;
    save_secrets(store, &account.uuid, secrets)?;
    accounts.selected = Some(account.uuid.clone());
    match accounts.accounts.iter_mut().find(|a| a.uuid == account.uuid) {
        Some(a) => *a = account,
        None => accounts.accounts.push(account),
    }
    Ok(())
}

/// The Java player for an Ely.by account: its token checked (renewed when it has run out or
/// Ely.by refuses it), the injector in place, and `-javaagent` for the game. A failure is an
/// error for the player, never a quiet offline start.
pub fn player_for(
    client_id: Option<&str>,
    store: &dyn SecretStore,
    account: &Account,
    injector_dir: &Path,
) -> Result<Player, String> {
    let mut secrets = secrets_in(store, &account.uuid)?.ok_or_else(|| {
        format!(
            "{} is no longer signed in with Ely.by on this computer. Sign in with Ely.by again.",
            account.name
        )
    })?;
    let fresh = secrets.expires_at > now() + RENEW_BEFORE && token_valid(&secrets.access_token)?;
    if !fresh {
        let client_id = client_id.ok_or(NOT_CONFIGURED)?;
        if secrets.refresh_token.is_empty() {
            return Err(SIGN_IN_AGAIN.into());
        }
        let renewed = refresh(client_id, &secrets.refresh_token)?;
        let refresh_token = if renewed.refresh_token.is_empty() {
            secrets.refresh_token.clone()
        } else {
            renewed.refresh_token.clone()
        };
        secrets = ElySecrets {
            access_token: renewed.access_token,
            refresh_token,
            expires_at: now() + renewed.expires_in,
        };
        save_secrets(store, &account.uuid, &secrets)?;
    }
    let jar = ensure_injector(injector_dir)?;
    Ok(Player {
        name: account.name.clone(),
        uuid: account.uuid.clone(),
        token: secrets.access_token,
        xuid: String::new(),
        user_type: "mojang".into(),
        agents: vec![injector_arg(&jar)],
    })
}

/// The `-javaagent` argument that loads authlib-injector for Ely.by.
pub fn injector_arg(jar: &Path) -> String {
    format!("-javaagent:{}={INJECTOR_SERVER}", jar.display())
}

/// The pinned authlib-injector jar in `dir`: kept when its checksum matches, else downloaded from
/// the official release, verified, and only then used. A mismatch is an error, and the file is
/// not used.
pub fn ensure_injector(dir: &Path) -> Result<PathBuf, String> {
    let path = dir.join(format!("authlib-injector-{INJECTOR_VERSION}.jar"));
    if let Ok(bytes) = std::fs::read(&path) {
        if sha256_hex(&bytes) == INJECTOR_SHA256 {
            return Ok(path);
        }
    }
    let url = format!(
        "https://github.com/yushijinhun/authlib-injector/releases/download/v{INJECTOR_VERSION}/authlib-injector-{INJECTOR_VERSION}.jar"
    );
    let bytes = download(&url)?;
    if sha256_hex(&bytes) != INJECTOR_SHA256 {
        return Err("The authlib-injector download didn't match its checksum, so it wasn't used.".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let tmp = path.with_extension("jar.tmp");
    std::fs::write(&tmp, &bytes)
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let response = request_through(Interleaved(System), crate::proxy::for_url(url), "GET", url)
        .inner
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => {
                format!("authlib-injector couldn't be downloaded (status {code}).")
            }
            ureq::Error::Transport(_) => {
                "authlib-injector couldn't be downloaded: check the connection.".to_string()
            }
        })?;
    let mut bytes = Vec::new();
    response
        .into_reader()
        .take(INJECTOR_MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("authlib-injector couldn't be read: {e}"))?;
    if bytes.len() as u64 > INJECTOR_MAX_BYTES {
        return Err("authlib-injector is larger than expected, so it wasn't used.".into());
    }
    Ok(bytes)
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_successful_poll_reads_the_tokens() {
        let v = json!({
            "access_token": "a1", "refresh_token": "r1", "expires_in": 3600
        });
        match poll_answer(200, &v).unwrap() {
            Poll::Authorized(t) => {
                assert_eq!(t.access_token, "a1");
                assert_eq!(t.refresh_token, "r1");
                assert_eq!(t.expires_in, 3600);
            }
            other => panic!("expected tokens, got {other:?}"),
        }
    }

    #[test]
    fn the_device_grant_errors_map_to_the_waiting_states() {
        let answer = |code: &str| poll_answer(400, &json!({ "error": code }));
        assert!(matches!(answer("authorization_pending"), Ok(Poll::Pending)));
        assert!(matches!(answer("slow_down"), Ok(Poll::SlowDown)));
        assert!(matches!(answer("access_denied"), Ok(Poll::Denied)));
        assert!(matches!(answer("expired_token"), Ok(Poll::Expired)));
        assert!(answer("something_else").is_err());
    }

    #[test]
    fn a_token_without_an_expiry_is_kept_long() {
        let t = tokens(&json!({ "access_token": "a" })).unwrap();
        assert_eq!(t.expires_in, NO_EXPIRY);
        assert!(t.refresh_token.is_empty());
        assert!(tokens(&json!({ "access_token": "" })).is_none());
    }

    #[test]
    fn secrets_and_codes_never_print_their_tokens() {
        let secrets = ElySecrets {
            access_token: "secret-access".into(),
            refresh_token: "secret-refresh".into(),
            expires_at: 0,
        };
        let shown = format!("{secrets:?}");
        assert!(!shown.contains("secret"));
    }

    #[test]
    fn the_injector_is_loaded_for_ely_by() {
        assert_eq!(
            injector_arg(Path::new("/x/authlib-injector-1.2.8.jar")),
            "-javaagent:/x/authlib-injector-1.2.8.jar=ely.by"
        );
    }

    #[test]
    fn checksums_are_sha256() {
        // SHA-256 of the empty input is a published constant, independent of this code.
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(INJECTOR_SHA256.len(), 64);
        assert_ne!(sha256_hex(b"not the jar"), INJECTOR_SHA256);
    }
}
