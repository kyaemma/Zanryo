use crate::model::{HubConfig, Observation, Result};
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use reqwest::{Client, Method, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{net::IpAddr, time::Duration};
use tokio_util::sync::CancellationToken;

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
pub fn valid_key(key: &str) -> bool {
    key.len() == 47
        && key.starts_with("zry_")
        && key[4..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RemoteSource {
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
    pub provider: String,
    pub origin: String,
    pub kind: String,
    pub bucket: String,
    pub window: String,
    pub window_minutes: u32,
    pub used: f64,
    pub remaining: f64,
    pub resets_at: Option<DateTime<Utc>>,
    pub collected_at: DateTime<Utc>,
    pub status: String,
    pub provenance: String,
    pub error: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Remote {
    pub sources: Vec<RemoteSource>,
    pub latest: Vec<RemoteWindow>,
    pub checked_at: Option<DateTime<Utc>>,
    pub error: Option<String>,
}
#[derive(Deserialize)]
struct Receipt {
    accepted: bool,
    duplicate: bool,
}

pub struct Hub {
    client: Client,
    base: Url,
}
impl Hub {
    pub fn new(config: &HubConfig, timeout: u32) -> Result<Self> {
        let base = base_url(config)?;
        let client = Client::builder()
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
        body: Option<&Observation>,
        cancel: &CancellationToken,
    ) -> Result<T> {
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
            if !body.validate(Utc::now()) {
                return Err("Observation locale invalide ; envoi refusé.".into());
            }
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
                200..=299 => (),
                401 => return Err("Hub 401 : clé invalide ou révoquée.".into()),
                408 => return Err("Hub 408 : délai dépassé ; réessayez plus tard.".into()),
                429 => return Err("Hub 429 : trop de requêtes ; réessayez plus tard.".into()),
                409 => {
                    return Err(
                        "Hub 409 : conflit de source ou d’observation ; envoi bloqué.".into(),
                    );
                }
                300..=399 => {
                    return Err("Hub : redirection refusée pour protéger la clé Bearer.".into());
                }
                400..=499 => {
                    return Err(
                        "Hub 4xx : requête refusée ; vérifiez le contrat et la configuration."
                            .into(),
                    );
                }
                _ => return Err("Hub : erreur serveur temporaire.".into()),
            }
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
                .map_err(|_| "Réponse Hub incompatible avec le contrat attendu.".into())
        };
        tokio::select! { _ = cancel.cancelled() => Err("Requête Hub annulée.".into()), result = work => result }
    }
    pub async fn read(&self, key: &str, cancel: &CancellationToken) -> Result<Remote> {
        // Success is authenticated data access, never /health.
        let sources = self
            .request(key, Method::GET, "/v1/sources", None, cancel)
            .await?;
        let latest: Vec<RemoteWindow> = self
            .request(key, Method::GET, "/v1/latest", None, cancel)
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
        })
    }
    pub async fn post(
        &self,
        key: &str,
        observation: &Observation,
        cancel: &CancellationToken,
    ) -> Result<bool> {
        let receipt: Receipt = self
            .request(
                key,
                Method::POST,
                "/v1/observations",
                Some(observation),
                cancel,
            )
            .await?;
        if !receipt.accepted {
            return Err("Hub : observation non acceptée.".into());
        }
        Ok(receipt.duplicate)
    }
}

// Only Zanryo's own key is stored here. Provider credentials are never accessed.
pub fn saved_key(slot: &str) -> Result<Option<zeroize::Zeroizing<String>>> {
    #[cfg(any(windows, target_os = "linux"))]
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
    #[cfg(any(windows, target_os = "linux"))]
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
    use super::*;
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
