use crate::model::{HubConfig, Observation, Result, valid_id, valid_label};
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use hmac::{Hmac, Mac};
use reqwest::{Client, Method, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::Sha256;
use std::{net::IpAddr, time::Duration};
use tokio_util::sync::CancellationToken;
use zeroize::Zeroize;

pub fn base_url(config: &HubConfig) -> Result<Url> {
    let url = Url::parse(&config.url).map_err(|_| "URL Hub invalide.")?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.host_str().is_none()
        || url.path() != "/"
    {
        return Err(
            "Hub : URL d’origine requise, sans chemin, identifiants, paramètres ou fragment."
                .into(),
        );
    }
    let host = url.host_str().unwrap_or("");
    let local = host == "localhost"
        || match host.trim_matches(['[', ']']).parse::<IpAddr>() {
            Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
            Ok(IpAddr::V6(ip)) => {
                ip.is_loopback()
                    || (ip.segments()[0] & 0xfe00) == 0xfc00
                    || ip
                        .to_ipv4_mapped()
                        .is_some_and(|v| v.is_loopback() || v.is_private())
            }
            _ => false,
        };
    if url.scheme() != "https" && !(url.scheme() == "http" && local && config.allow_insecure_local)
    {
        return Err("HTTPS requis. HTTP exige une adresse localhost/IP privée et une acceptation explicite du risque.".into());
    }
    Ok(url)
}
/// Keyed fingerprint of one Hub destination (origin + key): the identity of a Hub space as far as
/// the Desktop can tell. It scopes local display aliases; the key itself is never stored.
pub fn scope(salt: &str, config: &HubConfig, key: &str) -> Result<String> {
    let url = base_url(config)?;
    let mut mac =
        Hmac::<Sha256>::new_from_slice(salt.as_bytes()).map_err(|_| "Empreinte impossible.")?;
    mac.update(b"zanryo-hub-scope\0");
    mac.update(url.as_str().as_bytes());
    mac.update(&[0]);
    mac.update(key.as_bytes());
    Ok(format!("{:x}", mac.finalize().into_bytes()))
}
pub fn valid_key(key: &str) -> bool {
    key.len() == 47
        && key.starts_with("zry_")
        && key[4..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RemoteSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    pub id: String,
    pub label: String,
    pub provider: String,
    pub origin: String,
    pub last_observed: Option<DateTime<Utc>>,
    pub last_attempt: Option<DateTime<Utc>>,
    pub error: Option<String>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RemoteWindow {
    pub source: String,
    #[serde(default)]
    pub account: Option<String>,
    pub provider: String,
    pub origin: String,
    pub kind: String,
    pub bucket: String,
    pub window: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_minutes: Option<u32>,
    pub used: f64,
    pub remaining: f64,
    pub resets_at: Option<DateTime<Utc>>,
    pub collected_at: DateTime<Utc>,
    pub status: String,
    pub provenance: String,
    pub error: Option<String>,
}
/// One measured window at one collection time, from the Hub history or the local history.
/// `account` separates historical accounts of one source; `used` is a percentage.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct HistoryPoint {
    pub source: String,
    #[serde(default)]
    pub account: Option<String>,
    pub provider: String,
    pub origin: String,
    pub kind: String,
    pub bucket: String,
    pub window: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_minutes: Option<u32>,
    pub used: f64,
    pub resets_at: Option<DateTime<Utc>>,
    pub collected_at: DateTime<Utc>,
}
/// The Hub caps `/v1/history` at 500 windows per request and has no pagination.
pub const HISTORY_LIMIT: usize = 500;
#[derive(Clone, Debug, Serialize)]
pub struct History {
    pub points: Vec<HistoryPoint>,
    /// Maximum number of windows the origin can return for one request; `points.len()` reaching it
    /// means older measures exist but cannot be fetched.
    pub limit: usize,
    pub truncated: bool,
    pub fetched_at: DateTime<Utc>,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Remote {
    pub sources: Vec<RemoteSource>,
    pub latest: Vec<RemoteWindow>,
    pub checked_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
    /// Unknown until a successful authenticated read for the current destination.
    #[serde(skip)]
    pub accepts_unknown_duration: Option<bool>,
}
#[derive(Deserialize)]
struct Receipt {
    accepted: bool,
    duplicate: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoginPhase {
    Idle,
    Starting,
    Pending,
    Cancelling,
    Cancelled,
    Finalizing,
    Succeeded,
    Expired,
    Failed,
}
#[derive(Serialize, Deserialize)]
pub struct LoginState {
    pub state: LoginPhase,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
impl LoginState {
    fn checked(mut self) -> Result<Self> {
        // Never expose arbitrary server error text or instructions outside pending.
        self.error = self
            .error
            .map(|_| "Échec de l’autorisation sur le Hub.".into());
        if matches!(self.state, LoginPhase::Pending) {
            if self.verification_url.as_deref() != Some("https://auth.openai.com/codex/device")
                || self.user_code.as_ref().is_none_or(|c| {
                    c.is_empty()
                        || c.len() > 64
                        || !c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
                || self.expires_at.is_none()
            {
                return Err("Réponse Hub incompatible avec le contrat attendu.".into());
            }
        } else {
            self.verification_url = None;
            self.user_code = None;
            self.expires_at = None;
        }
        Ok(self)
    }
}
#[derive(Serialize, Deserialize)]
pub struct ManagedSource {
    pub id: String,
    pub label: String,
    pub provider: String,
    pub origin: String,
}
#[derive(Serialize, Deserialize)]
pub struct ManagedSourceDetail {
    #[serde(flatten)]
    pub source: ManagedSource,
    pub login: LoginState,
}

#[derive(Serialize, Deserialize)]
pub struct ProviderCapability {
    pub provider: String,
    pub available: bool,
    pub setup: String,
}

#[derive(Serialize, Deserialize)]
pub struct ProviderInstallation {
    pub provider: String,
    pub status: String,
    pub version: Option<String>,
    pub installable: bool,
    pub error_code: Option<String>,
}
impl ProviderInstallation {
    fn checked(mut self) -> Result<Self> {
        if !crate::model::supported_provider(&self.provider)
            || !["absent", "ready", "installing", "failed", "unsupported"]
                .contains(&self.status.as_str())
            || self
                .version
                .as_ref()
                .is_some_and(|v| v.len() > 64 || v.chars().any(char::is_control))
        {
            return Err("État de préparation Hub incompatible.".into());
        }
        self.error_code = self
            .error_code
            .filter(|v| !v.is_empty())
            .map(|_| "installation_failed".into());
        Ok(self)
    }
}

#[derive(Serialize, Deserialize)]
pub struct ProviderLogin {
    pub state: String,
    #[serde(default)]
    pub flow: Option<String>,
    pub verification_url: Option<String>,
    pub user_code: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub error_code: Option<String>,
}
pub fn provider_login_url(provider: &str, value: &str) -> bool {
    if value.len() > 8192 || value.chars().any(char::is_control) {
        return false;
    }
    let Ok(u) = Url::parse(value) else {
        return false;
    };
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
        || u.fragment().is_some()
    {
        return false;
    }
    let mut query_keys = std::collections::HashSet::new();
    if u.query_pairs()
        .any(|(k, v)| !query_keys.insert(k.into_owned()) || v.chars().any(char::is_control))
    {
        return false;
    }
    let redirect = u
        .query_pairs()
        .find(|(k, _)| k == "redirect_uri")
        .map(|(_, v)| v.into_owned());
    match provider {
        "codex" => value == "https://auth.openai.com/codex/device",
        "grok" => {
            u.host_str() == Some("accounts.x.ai")
                && u.path() == "/oauth2/device"
                && u.query().is_none()
        }
        "antigravity" => {
            u.host_str() == Some("accounts.google.com")
                && ["/o/oauth2/auth", "/o/oauth2/v2/auth"].contains(&u.path())
                && redirect.as_deref() == Some("https://antigravity.google/oauth-callback")
        }
        "claude" => {
            u.host_str() == Some("claude.com")
                && u.path() == "/cai/oauth/authorize"
                && redirect.as_deref() == Some("https://platform.claude.com/oauth/code/callback")
        }
        _ => false,
    }
}
impl ProviderLogin {
    fn checked(mut self, provider: &str) -> Result<Self> {
        if ![
            "idle",
            "starting",
            "pending",
            "awaiting_code",
            "finalizing",
            "succeeded",
            "expired",
            "failed",
            "cancelling",
            "cancelled",
            "unsupported",
        ]
        .contains(&self.state.as_str())
            || self
                .flow
                .as_ref()
                .is_some_and(|f| !["device", "browser", "code"].contains(&f.as_str()))
        {
            return Err("État de connexion Hub incompatible.".into());
        }
        if ["pending", "awaiting_code"].contains(&self.state.as_str()) {
            if self
                .verification_url
                .as_ref()
                .is_none_or(|u| !provider_login_url(provider, u))
                || self.user_code.as_ref().is_some_and(|v| {
                    v.is_empty()
                        || v.len() > 64
                        || !v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                })
            {
                return Err("Instructions de connexion fournisseur non reconnues.".into());
            }
        } else {
            self.verification_url = None;
            self.user_code = None;
        }
        self.error_code = self
            .error_code
            .filter(|v| !v.is_empty())
            .map(|v| match v.as_str() {
                "reauth_requires_new_source" => v,
                "cli_missing" | "cli_unavailable" => "cli_missing".into(),
                "unsupported" | "unsupported_version" => "unsupported".into(),
                _ => "login_failed".into(),
            });
        Ok(self)
    }
}

#[derive(Serialize, Deserialize)]
pub struct ManagedDetail {
    pub id: String,
    pub label: String,
    pub provider: String,
    pub enabled: bool,
    pub ready: bool,
    #[serde(default)]
    pub paused: bool,
    pub interval_minutes: u32,
    pub last_observed: Option<String>,
    pub last_attempt: Option<String>,
    pub error: Option<String>,
}

const HUB_AGY_ELIGIBILITY_DENIED: &str = "Access to Antigravity denied. Check the status of your Google account in the official Antigravity app, then retry collection.";

impl ManagedDetail {
    fn checked(mut self, id: &str) -> Result<Self> {
        if self.id != id
            || !valid_label(&self.label)
            || !crate::model::supported_provider(&self.provider)
            || !(5..=1440).contains(&self.interval_minutes)
        {
            return Err("Réglages de source Hub incompatibles.".into());
        }
        self.error = self.error.filter(|e| !e.is_empty()).map(|e| {
            if self.provider == "antigravity" && e == HUB_AGY_ELIGIBILITY_DENIED {
                return HUB_AGY_ELIGIBILITY_DENIED.into();
            }
            let e = e.to_ascii_lowercase();
            if e.contains("authentication") || e.contains("sign-in") || e.contains("session missing") || e.contains("expired") {
                "Session fournisseur absente ou expirée. Connectez ce profil depuis cette fenêtre."
            } else if e.contains("cli unavailable") || e.contains("cannot start") || e.contains("executable") {
                "CLI fournisseur indisponible. Vérifiez sa préparation dans les sources du Hub."
            } else if e.contains("version") || e.contains("unsupported") || e.contains("slash commands") {
                "Cette version de la CLI ne fournit pas la méthode de quotas attendue."
            } else if e.contains("identity") || e.contains("account changed") || e.contains("already tracked") {
                "L’identité du compte est différente, indisponible ou déjà suivie. Utilisez une source distincte pour un autre compte."
            } else if e.contains("busy") {
                "Une opération est déjà en cours sur ce profil. Réessayez dans une minute."
            } else {
                "Aucun quota récent exploitable. La session peut être connectée sans que le fournisseur expose ses quotas ; la dernière mesure est conservée."
            }.into()
        });
        Ok(self)
    }
}
#[derive(Serialize, Deserialize)]
pub struct ProviderSource {
    pub id: String,
    pub label: String,
    pub provider: String,
    pub enabled: bool,
    pub login_command: String,
    pub error: Option<String>,
}
impl ProviderSource {
    fn checked(mut self, id: &str) -> Result<Self> {
        if self.id != id
            || !valid_label(&self.label)
            || !matches!(self.provider.as_str(), "claude" | "antigravity" | "grok")
            || self.login_command.len() > 8192
            || self.login_command.chars().any(char::is_control)
        {
            return Err("Source Hub incompatible.".into());
        }
        // The remote may be older or compromised: don't forward arbitrary process output.
        self.error = self.error.filter(|e| !e.is_empty()).map(|e| {
            if self.provider == "antigravity" && e == HUB_AGY_ELIGIBILITY_DENIED {
                return HUB_AGY_ELIGIBILITY_DENIED.into();
            }
            let e = e.to_lowercase();
            if e.contains("authentication") || e.contains("sign-in") || e.contains("session missing") || e.contains("expired") {
                "Session fournisseur absente ou expirée. Reconnectez la CLI directement sur le Hub."
            } else if e.contains("cli unavailable") || e.contains("cannot start") || e.contains("executable") {
                "CLI fournisseur absente ou impossible à démarrer sur le Hub."
            } else if e.contains("version") || e.contains("unsupported") || e.contains("slash commands") {
                "Version ou méthode de collecte non prise en charge par le fournisseur."
            } else if e.contains("already tracked") || e.contains("account changed") || e.contains("identity") {
                "Identité du compte modifiée, indisponible ou déjà suivie. Vérifiez le profil du Hub."
            } else if e.contains("busy") {
                "Une lecture est déjà en cours pour ce profil. Réessayez dans une minute."
            } else {
                "Aucun quota récent exploitable. Vérifiez la connexion et la version de la CLI sur le Hub ; les dernières données sont conservées."
            }.into()
        });
        Ok(self)
    }
}
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertSource {
    None,
    Environment,
    Space,
}
#[derive(Serialize, Deserialize)]
pub struct AlertSettings {
    pub source: AlertSource,
    pub threshold: f64,
    pub discord_configured: bool,
    pub telegram_configured: bool,
    /// Missing on older Hubs: absence is not evidence of write support.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discord_format: Option<DiscordFormat>,
    #[serde(default)]
    pub source_rules_supported: bool,
    #[serde(default)]
    pub activity_supported: bool,
}
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscordFormat {
    Text,
    Image,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TelegramPatch {
    pub token: String,
    pub chat_id: String,
}
impl Drop for TelegramPatch {
    fn drop(&mut self) {
        self.token.zeroize();
        self.chat_id.zeroize();
    }
}
fn double_option<'de, D, T>(d: D) -> std::result::Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AlertPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discord_format: Option<DiscordFormat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub discord_webhook: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub telegram: Option<Option<TelegramPatch>>,
}
impl Drop for AlertPatch {
    fn drop(&mut self) {
        self.discord_webhook.zeroize();
    }
}
fn source_path(id: &str) -> Result<String> {
    if !valid_id(id) || id == "." || id == ".." {
        return Err("ID de source Hub invalide.".into());
    }
    Ok(format!("/v1/codex-sources/{id}"))
}
impl ManagedSource {
    fn checked(self, id: &str) -> Result<Self> {
        if self.id != id
            || !valid_label(&self.label)
            || self.provider != "codex"
            || self.origin != "hub"
        {
            return Err("Réponse Hub incompatible avec le contrat attendu.".into());
        }
        Ok(self)
    }
}

pub struct Hub {
    client: Client,
    base: Url,
}
impl Hub {
    pub async fn installations(
        &self,
        key: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<ProviderInstallation>> {
        let rows: Vec<ProviderInstallation> = self
            .request(
                key,
                Method::GET,
                "/v1/provider-installations",
                None,
                200,
                cancel,
            )
            .await?;
        if rows.len() > 4 {
            return Err("Liste de fournisseurs incompatible.".into());
        }
        rows.into_iter()
            .map(ProviderInstallation::checked)
            .collect()
    }
    pub async fn install_provider(
        &self,
        key: &str,
        provider: &str,
        cancel: &CancellationToken,
    ) -> Result<ProviderInstallation> {
        if !crate::model::supported_provider(provider) {
            return Err("Fournisseur inconnu.".into());
        }
        let row: ProviderInstallation = self
            .request(
                key,
                Method::POST,
                &format!("/v1/provider-installations/{provider}"),
                None,
                202,
                cancel,
            )
            .await?;
        if row.provider != provider {
            return Err("Fournisseur Hub incompatible.".into());
        }
        row.checked()
    }
    pub async fn provider_login(
        &self,
        key: &str,
        id: &str,
        provider: &str,
        action: &str,
        code: Option<&str>,
        cancel: &CancellationToken,
    ) -> Result<ProviderLogin> {
        if !valid_id(id) || !["claude", "antigravity", "grok"].contains(&provider) {
            return Err("Source fournisseur invalide.".into());
        }
        let (method, suffix) = match action {
            "get" => (Method::GET, ""),
            "start" => (Method::POST, ""),
            "cancel" => (Method::DELETE, ""),
            "complete" => (Method::POST, "/complete"),
            _ => return Err("Action de connexion inconnue.".into()),
        };
        if action == "complete"
            && code.is_none_or(|v| {
                v.is_empty()
                    || v.len() > 1024
                    || v.chars().any(char::is_whitespace)
                    || v.chars().any(char::is_control)
            })
        {
            return Err("Code à usage unique invalide.".into());
        }
        let body = code.map(|v| serde_json::json!({"code":v}));
        let result: ProviderLogin = self
            .request(
                key,
                method,
                &format!("/v1/provider-sources/{id}/login{suffix}"),
                body.as_ref(),
                if action == "start" { 202 } else { 200 },
                cancel,
            )
            .await?;
        result.checked(provider)
    }
    /// Supprime une source de l’espace : historique, réglages et, pour une source gérée, son profil.
    pub async fn delete_source(&self, key: &str, id: &str, cancel: &CancellationToken) -> Result<()> {
        if !valid_id(id) {
            return Err("ID de source Hub invalide.".into());
        }
        let _: serde_json::Value = self
            .request(key, Method::DELETE, &format!("/v1/sources/{id}"), None, 200, cancel)
            .await?;
        Ok(())
    }
    pub async fn managed_detail(
        &self,
        key: &str,
        id: &str,
        action: &str,
        enabled: Option<bool>,
        interval: Option<u32>,
        cancel: &CancellationToken,
    ) -> Result<ManagedDetail> {
        if !valid_id(id) || interval.is_some_and(|n| !(5..=1440).contains(&n)) {
            return Err("Réglages de collecte invalides.".into());
        }
        let (method, suffix) = match action {
            "get" => (Method::GET, ""),
            "save" => (Method::PATCH, ""),
            "test" => (Method::POST, "/test"),
            _ => return Err("Action inconnue.".into()),
        };
        let body = if action == "save" {
            let mut b = serde_json::Map::new();
            if let Some(v) = enabled {
                b.insert("enabled".into(), v.into());
            }
            if let Some(v) = interval {
                b.insert("interval_minutes".into(), v.into());
            }
            Some(serde_json::Value::Object(b))
        } else {
            None
        };
        let d: ManagedDetail = self
            .request(
                key,
                method,
                &format!("/v1/managed-sources/{id}{suffix}"),
                body.as_ref(),
                200,
                cancel,
            )
            .await?;
        d.checked(id)
    }
    pub async fn provider_capabilities(
        &self,
        key: &str,
        cancel: &CancellationToken,
    ) -> Result<Vec<ProviderCapability>> {
        let rows: Vec<ProviderCapability> = self
            .request(
                key,
                Method::GET,
                "/v1/provider-capabilities",
                None,
                200,
                cancel,
            )
            .await?;
        if rows.len() > 4
            || rows
                .iter()
                .any(|r| !crate::model::supported_provider(&r.provider) || r.setup != "terminal")
        {
            return Err("Capacités du Hub incompatibles.".into());
        }
        Ok(rows)
    }
    pub async fn create_provider_source(
        &self,
        key: &str,
        id: &str,
        label: &str,
        provider: &str,
        cancel: &CancellationToken,
    ) -> Result<ProviderSource> {
        if !valid_id(id)
            || !valid_label(label)
            || !matches!(provider, "claude" | "antigravity" | "grok")
        {
            return Err("Source Hub invalide.".into());
        }
        let body = serde_json::json!({"id":id,"label":label,"provider":provider});
        let source: ProviderSource = self
            .request(
                key,
                Method::POST,
                "/v1/provider-sources",
                Some(&body),
                201,
                cancel,
            )
            .await?;
        source.checked(id)
    }
    pub async fn provider_source(
        &self,
        key: &str,
        id: &str,
        test: bool,
        cancel: &CancellationToken,
    ) -> Result<ProviderSource> {
        if !valid_id(id) {
            return Err("Identifiant de source Hub invalide.".into());
        }
        let path = format!(
            "/v1/provider-sources/{id}{}",
            if test { "/test" } else { "" }
        );
        let source: ProviderSource = self
            .request(
                key,
                if test { Method::POST } else { Method::GET },
                &path,
                None,
                200,
                cancel,
            )
            .await?;
        source.checked(id)
    }
    pub fn new(config: &HubConfig, timeout: u32) -> Result<Self> {
        let base = base_url(config)?;
        let client = Client::builder()
            .retry(reqwest::retry::never())
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .timeout(Duration::from_secs(u64::from(timeout)))
            .connect_timeout(Duration::from_secs(u64::from(timeout.min(10))))
            .build()
            .map_err(|_| "Client TLS Hub indisponible.")?;
        Ok(Self { client, base })
    }
    async fn request<T: DeserializeOwned>(
        &self,
        key: &str,
        method: Method,
        path: &str,
        body: Option<&serde_json::Value>,
        expected: u16,
        cancel: &CancellationToken,
    ) -> Result<T> {
        self.request_with_capability(key, method, path, body, expected, cancel)
            .await
            .map(|(value, _)| value)
    }
    async fn request_with_capability<T: DeserializeOwned>(
        &self,
        key: &str,
        method: Method,
        path: &str,
        body: Option<&serde_json::Value>,
        expected: u16,
        cancel: &CancellationToken,
    ) -> Result<(T, bool)> {
        if !valid_key(key) {
            return Err("Clé Hub absente ou invalide (zry_…).".into());
        }
        let mut request = self
            .client
            .request(
                method,
                self.base.join(path).map_err(|_| "Route Hub invalide.")?,
            )
            .bearer_auth(key);
        if let Some(body) = body {
            request = request.json(body);
        }
        let work = async {
            let response = request.send().await.map_err(|e| {
                if e.is_timeout() {
                    "Hub : délai dépassé."
                } else {
                    "Hub indisponible ou certificat TLS invalide."
                }
            })?;
            match response.status().as_u16() {
                status if status == expected => (),
                200..=299 => return Err("Hub : statut de réponse inattendu.".into()),
                400 => return Err("Hub 400 : requête ou réglages invalides.".into()),
                401 => return Err("Hub 401 : clé invalide ou révoquée.".into()),
                404 => return Err("Hub 404 : source introuvable.".into()),
                408 => return Err("Hub 408 : délai dépassé ; réessayez plus tard.".into()),
                429 => return Err("Hub 429 : trop de requêtes ; réessayez plus tard.".into()),
                409 if path.starts_with("/v1/sources/") => {
                    return Err("Une connexion ou une lecture est en cours pour cette source : réessayez dans un instant.".into());
                }
                409 => {
                    if path.starts_with("/v1/provider-sources/") && path.ends_with("/login") {
                        let mut bytes = Vec::new();
                        let mut stream = response.bytes_stream();
                        while let Some(Ok(chunk)) = stream.next().await {
                            if bytes.len() + chunk.len() > 1024 {
                                break;
                            }
                            bytes.extend_from_slice(&chunk);
                        }
                        if serde_json::from_slice::<serde_json::Value>(&bytes)
                            .ok()
                            .and_then(|v| {
                                v.get("error_code")
                                    .and_then(|c| c.as_str())
                                    .map(str::to_owned)
                            })
                            .as_deref()
                            == Some("reauth_requires_new_source")
                        {
                            return Err("Ce fournisseur exige un nouveau profil pour se reconnecter. Mettez cette source en pause puis ajoutez une nouvelle source.".into());
                        }
                    }
                    return Err(
                        "Hub 409 : conflit ou opération impossible dans l’état actuel.".into(),
                    );
                }
                300..=399 => {
                    return Err("Hub : redirection refusée pour protéger la clé Bearer.".into());
                }
                402..=403 | 405..=407 | 410..=428 | 430..=499 => {
                    return Err(
                        "Hub 4xx : requête refusée ; vérifiez le contrat et la configuration."
                            .into(),
                    );
                }
                _ => return Err("Hub : erreur serveur temporaire.".into()),
            }
            let accepts_unknown_duration = response
                .headers()
                .get("Zanryo-Observation-Unknown-Duration")
                .is_some_and(|value| value == "1");
            let mut bytes = Vec::new();
            let mut stream = response.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk.map_err(|_| "Réponse Hub interrompue ou délai dépassé.")?;
                if bytes.len() + chunk.len() > 2 * 1024 * 1024 {
                    return Err("Réponse Hub trop volumineuse.".into());
                }
                bytes.extend_from_slice(&chunk);
            }
            serde_json::from_slice(&bytes)
                .map(|value| (value, accepts_unknown_duration))
                .map_err(|_| "Réponse Hub incompatible avec le contrat attendu.".into())
        };
        tokio::select! { _ = cancel.cancelled() => Err("Requête Hub annulée.".into()), result = work => result }
    }

    pub async fn create_source(
        &self,
        key: &str,
        id: &str,
        label: &str,
        cancel: &CancellationToken,
    ) -> Result<ManagedSource> {
        source_path(id)?;
        if !valid_label(label) {
            return Err("Libellé de source Hub invalide.".into());
        }
        let body = serde_json::json!({"id": id, "label": label});
        let source: ManagedSource = self
            .request(
                key,
                Method::POST,
                "/v1/codex-sources",
                Some(&body),
                201,
                cancel,
            )
            .await?;
        source.checked(id)
    }
    pub async fn source(
        &self,
        key: &str,
        id: &str,
        cancel: &CancellationToken,
    ) -> Result<ManagedSourceDetail> {
        let path = source_path(id)?;
        let detail: ManagedSourceDetail = self
            .request(key, Method::GET, &path, None, 200, cancel)
            .await?;
        Ok(ManagedSourceDetail {
            source: detail.source.checked(id)?,
            login: detail.login.checked()?,
        })
    }
    pub async fn login(
        &self,
        key: &str,
        id: &str,
        method: Method,
        cancel: &CancellationToken,
    ) -> Result<LoginState> {
        let path = format!("{}/login", source_path(id)?);
        let starting = method == Method::POST;
        let expected = if starting { 202 } else { 200 };
        let state: LoginState = self
            .request(key, method, &path, None, expected, cancel)
            .await?;
        if starting && !matches!(state.state, LoginPhase::Starting) {
            return Err("Réponse Hub incompatible avec le contrat attendu.".into());
        }
        state.checked()
    }
    pub async fn alerts(
        &self,
        key: &str,
        patch: Option<&AlertPatch>,
        cancel: &CancellationToken,
    ) -> Result<AlertSettings> {
        if patch.is_some_and(|p| p.discord_format.is_some()) {
            let current: AlertSettings = self
                .request(key, Method::GET, "/v1/alert-settings", None, 200, cancel)
                .await?;
            if current.discord_format.is_none() {
                return Err("Ce Hub ne prend pas en charge le choix du format Discord. Aucun réglage modifié.".into());
            }
        }
        let body = patch
            .map(serde_json::to_value)
            .transpose()
            .map_err(|_| "Réglages d’alerte invalides.")?;
        let result: AlertSettings = self
            .request(
                key,
                if patch.is_some() {
                    Method::PATCH
                } else {
                    Method::GET
                },
                "/v1/alert-settings",
                body.as_ref(),
                200,
                cancel,
            )
            .await?;
        if !result.threshold.is_finite() || result.threshold <= 0.0 || result.threshold > 100.0 {
            return Err("Réponse Hub incompatible avec le contrat attendu.".into());
        }
        if let Some(wanted) = patch.and_then(|p| p.discord_format) {
            if result.discord_format != Some(wanted) {
                return Err(
                    "Le Hub n’a pas confirmé le format Discord demandé. Relisez ses réglages."
                        .into(),
                );
            }
        }
        Ok(result)
    }
    pub async fn source_alert_rules(
        &self,
        key: &str,
        source: Option<(&str, Option<&crate::notifications::SourceRule>)>,
        cancel: &CancellationToken,
    ) -> Result<Vec<crate::notifications::SourceRule>> {
        let settings = self.alerts(key, None, cancel).await?;
        if !settings.source_rules_supported {
            return Err("Ce Hub ne prend pas en charge les règles par source.".into());
        }
        let (method, path, body) = match source {
            None => (Method::GET, "/v1/source-alert-rules".into(), None),
            Some((id, rule)) => {
                if !valid_id(id)
                    || id == "."
                    || id == ".."
                    || rule.is_some_and(|r| {
                        r.source_id != id
                            || !r.threshold.is_finite()
                            || r.threshold <= 0.0
                            || r.threshold > 100.0
                    })
                {
                    return Err("Règle de source invalide.".into());
                }
                (
                    if rule.is_some() {
                        Method::PUT
                    } else {
                        Method::DELETE
                    },
                    format!("/v1/source-alert-rules/{id}"),
                    rule.map(|r| serde_json::to_value(r).unwrap()),
                )
            }
        };
        let rules: Vec<crate::notifications::SourceRule> = self
            .request(key, method, &path, body.as_ref(), 200, cancel)
            .await?;
        let mut ids = std::collections::HashSet::new();
        if rules.len() > 1000
            || rules.iter().any(|r| {
                !valid_id(&r.source_id)
                    || !ids.insert(&r.source_id)
                    || !r.threshold.is_finite()
                    || r.threshold <= 0.0
                    || r.threshold > 100.0
            })
        {
            return Err("Règles Hub invalides.".into());
        }
        Ok(rules)
    }
    pub async fn activity(
        &self,
        key: &str,
        cancel: &CancellationToken,
    ) -> Result<crate::activity::Journal> {
        let settings = self.alerts(key, None, cancel).await?;
        if !settings.activity_supported {
            return Err("Ce Hub ne propose pas de chronologie persistante.".into());
        }
        let mut journal: crate::activity::Journal = self
            .request(key, Method::GET, "/v1/activity", None, 200, cancel)
            .await?;
        journal
            .validate()
            .map_err(|_| "Chronologie Hub invalide.".to_string())?;
        journal.prune(Utc::now());
        journal.failed.clear();
        Ok(journal)
    }
    /// One explicit action, one POST. Never retry: a timeout can follow a successful delivery.
    pub async fn test_alert(
        &self,
        key: &str,
        channel: crate::notifications::Channel,
        cancel: &CancellationToken,
    ) -> Result<crate::notifications::Delivery> {
        use crate::notifications::{Delivery, DeliveryStatus};
        if !valid_key(key) {
            return Err("Clé Hub absente ou invalide (zry_…).".into());
        }
        let work = async {
            let response = match self
                .client
                .post(
                    self.base
                        .join("/v1/alert-settings/test")
                        .map_err(|_| "Route Hub invalide.")?,
                )
                .bearer_auth(key)
                .json(&serde_json::json!({"destination":channel}))
                .send()
                .await
            {
                Ok(response) => response,
                Err(_) => return Ok(Delivery::failed()),
            };
            match response.status().as_u16() {
                200 => (),
                404 | 405 => {
                    return Ok(Delivery::new(
                        DeliveryStatus::Unavailable,
                        "Ce Hub ne propose pas le test d’envoi. Mettez-le à jour pour l’utiliser.",
                    ));
                }
                409 => {
                    return Ok(Delivery::new(
                        DeliveryStatus::NotConfigured,
                        "Cette destination n’est pas configurée sur le Hub.",
                    ));
                }
                429 => {
                    let seconds = response
                        .headers()
                        .get("retry-after")
                        .and_then(|h| h.to_str().ok())
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(60);
                    return Ok(Delivery::limited(seconds));
                }
                401 => return Err("Hub 401 : clé invalide ou révoquée.".into()),
                400 => return Err("Hub 400 : requête de test invalide.".into()),
                500 => return Err("Réglages d’alerte du Hub indisponibles.".into()),
                _ => return Ok(Delivery::failed()),
            }
            let mut bytes = Vec::new();
            let mut stream = response.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let Ok(chunk) = chunk else {
                    return Ok(Delivery::failed());
                };
                if bytes.len() + chunk.len() > 1024 {
                    return Ok(Delivery::failed());
                }
                bytes.extend_from_slice(&chunk);
            }
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
            if json.get("status").and_then(|v| v.as_str()) == Some("sent")
                && json.get("destination") == Some(&serde_json::to_value(channel).unwrap())
            {
                Ok(Delivery::new(
                    DeliveryStatus::Sent,
                    "Requête acceptée par le fournisseur via le Hub. La lecture du message n’est pas confirmée.",
                ))
            } else {
                Ok(Delivery::failed())
            }
        };
        tokio::select! { biased; _ = cancel.cancelled() => Ok(Delivery::failed()), result = work => result }
    }
    pub async fn read(&self, key: &str, cancel: &CancellationToken) -> Result<Remote> {
        // Success is authenticated data access, never /health.
        let (sources, accepts_unknown_duration) = self
            .request_with_capability(key, Method::GET, "/v1/sources", None, 200, cancel)
            .await?;
        let latest: Vec<RemoteWindow> = self
            .request(key, Method::GET, "/v1/latest", None, 200, cancel)
            .await?;
        if latest.iter().any(|w| {
            !w.used.is_finite()
                || !(0.0..=100.0).contains(&w.used)
                || !matches!(w.status.as_str(), "ok" | "stale")
        }) {
            return Err("Mesures Hub invalides ; lecture refusée.".into());
        }
        Ok(Remote {
            sources,
            latest,
            checked_at: Some(Utc::now()),
            error: None,
            accepts_unknown_duration: Some(accepts_unknown_duration),
        })
    }
    /// Read-only history of one Hub source. Points are sorted oldest first; values outside 0–100 and
    /// incoherent windows reject the whole answer rather than being clamped.
    pub async fn history(
        &self,
        key: &str,
        source_id: &str,
        cancel: &CancellationToken,
    ) -> Result<History> {
        if !valid_id(source_id) {
            return Err("ID de source Hub invalide.".into());
        }
        let path = format!("/v1/history?limit={HISTORY_LIMIT}&source={source_id}");
        let mut points: Vec<HistoryPoint> = self
            .request(key, Method::GET, &path, None, 200, cancel)
            .await?;
        let now = Utc::now();
        if points.iter().any(|p| {
            p.source != source_id
                || !p.used.is_finite()
                || !(0.0..=100.0).contains(&p.used)
                || p.window_minutes.is_some_and(|m| m == 0 || m > 5_256_000)
                || p.collected_at > now + chrono::Duration::minutes(10)
        }) {
            return Err("Historique Hub invalide ; lecture refusée.".into());
        }
        let truncated = points.len() >= HISTORY_LIMIT;
        points.sort_by_key(|p| p.collected_at);
        Ok(History {
            points,
            limit: HISTORY_LIMIT,
            truncated,
            fetched_at: now,
        })
    }
    pub async fn post(
        &self,
        key: &str,
        observation: &Observation,
        cancel: &CancellationToken,
    ) -> Result<bool> {
        if !observation.validate(Utc::now()) {
            return Err("Observation locale invalide ; envoi refusé.".into());
        }
        let mut body =
            serde_json::to_value(observation).map_err(|_| "Observation locale invalide.")?;
        // Keep the established ingestion contract for older Hubs. The Hub marks all
        // pushed measurements client-reported, independently of local provenance.
        if let Some(body) = body.as_object_mut() {
            body.remove("provenance");
            body.remove("identity_kind");
        }
        let receipt: Receipt = self
            .request(
                key,
                Method::POST,
                "/v1/observations",
                Some(&body),
                200,
                cancel,
            )
            .await?;
        if !receipt.accepted {
            return Err("Hub : observation non acceptée.".into());
        }
        Ok(receipt.duplicate)
    }
}

#[cfg(target_os = "linux")]
#[path = "vault_linux.rs"]
mod vault_linux;

#[cfg(target_os = "linux")]
pub(crate) use vault_linux::run_worker as run_vault_worker;

// Random native vault slots hold the Hub key and explicit notification destinations.
// Collector/provider login credentials are never accessed here.
pub fn saved_key(slot: &str) -> Result<Option<zeroize::Zeroizing<String>>> {
    #[cfg(target_os = "linux")]
    return vault_linux::read(slot);
    #[cfg(windows)]
    {
        let entry = keyring::Entry::new("fr.kyaemma.zanryo", slot)
            .map_err(|_| "Coffre système indisponible ; clé temporaire possible.")?;
        match entry.get_password() {
            Ok(key) => Ok(Some(zeroize::Zeroizing::new(key))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err("Coffre système inaccessible ; saisissez une clé temporaire ou réessayez le coffre.".into()),
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Err("Coffre non pris en charge ; clé temporaire uniquement.".into())
    }
}
pub fn store_key(slot: &str, key: Option<&str>) -> Result<()> {
    #[cfg(target_os = "linux")]
    return vault_linux::write(slot, key);
    #[cfg(windows)]
    {
        let entry = keyring::Entry::new("fr.kyaemma.zanryo", slot)
            .map_err(|_| "Coffre système indisponible.")?;
        let result = match key {
            Some(key) => entry.set_password(key),
            None => entry.delete_credential(),
        };
        match result {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(
                "Écriture/suppression de la clé dans le coffre impossible. Aucun repli en clair."
                    .into(),
            ),
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = key;
        Err("Coffre non pris en charge.".into())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn complete_login_urls_and_transient_secrets_are_bounded() {
        use super::*;
        let agy = "https://accounts.google.com/o/oauth2/auth?redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&state=fixture";
        assert!(provider_login_url("antigravity", agy));
        assert!(provider_login_url(
            "grok",
            "https://accounts.x.ai/oauth2/device"
        ));
        assert!(provider_login_url(
            "codex",
            "https://auth.openai.com/codex/device"
        ));
        for bad in [
            agy.replace("accounts.google.com", "accounts.google.com.evil.invalid"),
            format!("{agy}&redirect_uri=https://evil.invalid"),
            agy.replace("https://accounts", "http://accounts"),
            format!("{agy}#private"),
        ] {
            assert!(!provider_login_url("antigravity", &bad));
        }
        let state = ProviderLogin {
            state: "failed".into(),
            flow: Some("code".into()),
            verification_url: Some("PRIVATE".into()),
            user_code: Some("PRIVATE".into()),
            expires_at: None,
            error_code: Some("secret=PRIVATE".into()),
        }
        .checked("claude")
        .unwrap();
        assert!(state.verification_url.is_none() && state.user_code.is_none());
        assert!(!serde_json::to_string(&state).unwrap().contains("PRIVATE"));
    }
    use super::*;

    #[test]
    fn hub_source_checks_keep_only_the_fixed_antigravity_eligibility_diagnostic() {
        let expected = "Access to Antigravity denied. Check the status of your Google account in the official Antigravity app, then retry collection.";
        let decorated = format!("{expected} private-cli-detail");
        for (error, recognized) in [(expected, true), (decorated.as_str(), false)] {
            let reply = serde_json::json!({
                "id": "fixture", "label": "Fixture", "provider": "antigravity", "enabled": true,
                "ready": true, "interval_minutes": 15, "login_command": "agy", "error": error,
            });
            let managed: ManagedDetail = serde_json::from_value(reply.clone()).unwrap();
            let provider: ProviderSource = serde_json::from_value(reply).unwrap();
            for displayed in [
                managed.checked("fixture").unwrap().error.unwrap(),
                provider.checked("fixture").unwrap().error.unwrap(),
            ] {
                assert_eq!(displayed == expected, recognized);
                assert!(!displayed.contains("private-cli-detail"));
            }
        }
    }

    #[test]
    fn url_security() {
        for url in [
            "http://example.com",
            "https://user:pass@example.com",
            "https://example.com/?key=secret",
            "https://example.com/path",
            "file:///tmp/hub",
        ] {
            assert!(
                base_url(&HubConfig {
                    url: url.into(),
                    allow_insecure_local: true,
                    ..Default::default()
                })
                .is_err()
            );
        }
        for url in [
            "http://localhost:7007",
            "http://127.0.0.1:7007",
            "http://192.168.1.4",
            "http://[::1]:7007",
        ] {
            let mut c = HubConfig {
                url: url.into(),
                ..Default::default()
            };
            assert!(base_url(&c).is_err());
            c.allow_insecure_local = true;
            assert!(base_url(&c).is_ok());
        }
        assert!(
            base_url(&HubConfig {
                url: "https://hub.example.com".into(),
                ..Default::default()
            })
            .is_ok()
        );
    }
}
