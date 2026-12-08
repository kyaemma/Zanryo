//! Desktop delivery is native and opt-in. Only fresh local observations enter this engine.
use crate::model::{Observation, Result, valid_id};
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use zeroize::{Zeroize, Zeroizing};

/// Every Discord message is signed as Zanryo, with its logo, whatever the webhook is called.
/// Discord fetches the avatar itself from this public address; Desktop never downloads it.
pub const DISCORD_NAME: &str = "Zanryo";
pub const DISCORD_AVATAR: &str =
    "https://raw.githubusercontent.com/kyaemma/Zanryo/main/branding/discord/zanryo-avatar.png";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Discord,
    Telegram,
}
impl Channel {
    pub const ALL: [Self; 2] = [Self::Discord, Self::Telegram];
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryStatus {
    Sent,
    Failed,
    RateLimited,
    Unavailable,
    NotConfigured,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Delivery {
    pub status: DeliveryStatus,
    pub message: String,
    pub retry_after: Option<u64>,
}
impl Delivery {
    pub fn new(status: DeliveryStatus, message: &str) -> Self {
        Self {
            status,
            message: message.into(),
            retry_after: None,
        }
    }
    pub fn limited(seconds: u64) -> Self {
        Self {
            status: DeliveryStatus::RateLimited,
            message: "Limite d’envoi atteinte. Attendez avant de relancer le test.".into(),
            retry_after: Some(seconds.max(1)),
        }
    }
    pub fn failed() -> Self {
        Self::new(
            DeliveryStatus::Failed,
            "Envoi non confirmé. Le fournisseur peut avoir reçu le message ; aucun nouvel essai automatique.",
        )
    }
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DestinationState {
    pub credential_ref: Option<String>,
    pub next_test_at: Option<DateTime<Utc>>,
    pub cooldown_until: Option<DateTime<Utc>>,
    pub last_attempt: Option<DateTime<Utc>>,
    pub last_result: Option<Delivery>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub channel: Channel,
    pub source: String,
    pub bucket: String,
    pub window: String,
    pub minutes: Option<u32>,
    pub above: bool,
    #[serde(default = "legacy_exhausted")]
    pub exhausted: bool,
    pub observed_at: DateTime<Utc>,
    pub resets_at: Option<DateTime<Utc>>,
}

impl Transition {
    fn new_period(&self, window: &crate::model::QuotaWindow, observed_at: DateTime<Utc>) -> bool {
        window.window_minutes.is_some()
            && matches!((self.resets_at, window.resets_at), (Some(previous), Some(next)) if next > previous && observed_at >= previous)
    }

    fn unexpired_reset(&self, observed_at: DateTime<Utc>) -> Option<DateTime<Utc>> {
        self.resets_at.filter(|reset| observed_at < *reset)
    }
}
/// Stable local source ID. Applies to every verified window of that source.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SourceRule {
    pub source_id: String,
    pub enabled: bool,
    pub threshold: f64,
}
// Legacy files only knew the high state. Do not send a retroactive exhaustion on upgrade.
fn legacy_exhausted() -> bool {
    true
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub enabled: bool,
    pub threshold: f64,
    pub recovery: bool,
    pub discord: DestinationState,
    pub telegram: DestinationState,
    pub transitions: Vec<Transition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_rules: Vec<SourceRule>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: false,
            threshold: 80.0,
            recovery: true,
            discord: Default::default(),
            telegram: Default::default(),
            transitions: vec![],
            source_rules: vec![],
        }
    }
}
impl Settings {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
    pub fn channel(&self, channel: Channel) -> &DestinationState {
        match channel {
            Channel::Discord => &self.discord,
            Channel::Telegram => &self.telegram,
        }
    }
    pub fn channel_mut(&mut self, channel: Channel) -> &mut DestinationState {
        match channel {
            Channel::Discord => &mut self.discord,
            Channel::Telegram => &mut self.telegram,
        }
    }
    pub fn validate(&self) -> Result<()> {
        let mut ids = std::collections::HashSet::new();
        if !self.threshold.is_finite()
            || self.threshold <= 0.0
            || self.threshold > 100.0
            || self.transitions.len() > 2048
            || self.source_rules.len() > 32
            || self.source_rules.iter().any(|r| {
                !valid_id(&r.source_id)
                    || !ids.insert(&r.source_id)
                    || !r.threshold.is_finite()
                    || r.threshold <= 0.0
                    || r.threshold > 100.0
            })
            || Channel::ALL.iter().any(|c| {
                self.channel(*c)
                    .credential_ref
                    .as_ref()
                    .is_some_and(|s| s.len() != 32 || !valid_id(s))
            })
            || self.transitions.iter().any(|t| {
                !valid_id(&t.source)
                    || !valid_id(&t.bucket)
                    || !valid_id(&t.window)
                    || t.minutes.is_some_and(|m| !(1..=5_256_000).contains(&m))
            })
        {
            return Err("Réglages de notifications invalides.".into());
        }
        Ok(())
    }
    /// Reserve transitions durably before any network I/O. Uncertain sends are never replayed.
    #[cfg(test)]
    pub fn plan(&mut self, channel: Channel, observation: &Observation) -> Option<String> {
        self.plan_for_source(channel, &observation.source_id, observation)
    }
    pub fn rule(&self, source_id: &str) -> (bool, f64) {
        self.source_rules
            .iter()
            .find(|r| r.source_id == source_id)
            .map(|r| (r.enabled, r.threshold))
            .unwrap_or((true, self.threshold))
    }
    /// Editing a policy establishes a baseline at the last known value, without replaying it.
    pub fn rebase(&mut self, records: &[crate::model::Record]) {
        for record in records {
            let (_, threshold) = self.rule(&record.source_id);
            if let Some(o) = &record.latest {
                for state in &mut self.transitions {
                    if state.source != o.source_id || state.observed_at > o.observed_at {
                        continue;
                    }
                    if let Some(w) = o.windows.iter().find(|w| {
                        w.bucket == state.bucket
                            && w.window == state.window
                            && w.window_minutes == state.minutes
                    }) {
                        let new_period = state.new_period(w, o.observed_at);
                        state.above = w.used_percent >= threshold;
                        state.exhausted = w.used_percent == 100.0
                            || (state.above && !new_period && state.exhausted);
                        state.observed_at = o.observed_at;
                        // An omitted reset before the last known boundary leaves that boundary intact.
                        state.resets_at =
                            w.resets_at.or_else(|| state.unexpired_reset(o.observed_at));
                    }
                }
            }
        }
    }
    pub fn plan_for_source(
        &mut self,
        channel: Channel,
        source_id: &str,
        observation: &Observation,
    ) -> Option<String> {
        let (enabled, threshold) = self.rule(source_id);
        if !enabled {
            return None;
        }
        let mut messages = vec![];
        for w in &observation.windows {
            let previous = self.transitions.iter().position(|t| {
                t.channel == channel
                    && t.source == observation.source_id
                    && t.bucket == w.bucket
                    && t.window == w.window
                    && t.minutes == w.window_minutes
            });
            let old = previous.map(|i| &self.transitions[i]);
            let duration = w
                .window_minutes
                .map(|m| format!("{m} min"))
                .unwrap_or_else(|| "période non précisée".into());
            if old.is_some_and(|t| t.observed_at >= observation.observed_at) {
                continue;
            }
            let above = w.used_percent >= threshold;
            let new_period = old.is_some_and(|t| t.new_period(w, observation.observed_at));
            if w.used_percent == 100.0
                && (old.is_none_or(|t| !t.above || !t.exhausted) || new_period)
            {
                messages.push(format!(
                    "{} / {} ({}) : quota épuisé · 100% utilisé",
                    w.bucket, w.window, duration
                ));
            } else if above && (old.is_none_or(|t| !t.above) || new_period) {
                messages.push(format!(
                    "{} / {} ({}) : {:.1}% utilisé · seuil {:.1}%",
                    w.bucket, w.window, duration, w.used_percent, threshold
                ));
            } else if !above && old.is_some_and(|t| t.above) && self.recovery {
                messages.push(format!(
                    "{} / {} ({}) : retour sous le seuil · {:.1}% utilisé",
                    w.bucket, w.window, duration, w.used_percent
                ));
            }
            let state = Transition {
                channel,
                source: observation.source_id.clone(),
                bucket: w.bucket.clone(),
                window: w.window.clone(),
                minutes: w.window_minutes,
                above,
                exhausted: w.used_percent == 100.0
                    || (above && !new_period && old.is_some_and(|t| t.exhausted)),
                observed_at: observation.observed_at,
                resets_at: w.resets_at.or_else(|| {
                    old.and_then(|state| state.unexpired_reset(observation.observed_at))
                }),
            };
            if let Some(i) = previous {
                self.transitions[i] = state;
            } else {
                self.transitions.push(state);
            }
        }
        // Bounded, even after many source/account replacements. Current states are most recent.
        self.transitions.sort_by_key(|t| t.observed_at);
        let excess = self.transitions.len().saturating_sub(2048);
        self.transitions.drain(..excess);
        if messages.is_empty() {
            return None;
        }
        let mut text = format!(
            "Zanryo (desktop) · {} · source {}",
            observation.provider, observation.source_id
        );
        for (i, message) in messages.iter().enumerate() {
            if text.len() + message.len() > 1800 {
                text.push_str(&format!(
                    "\n… {} autres transitions. Consultez l’aperçu Zanryo.",
                    messages.len() - i
                ));
                break;
            }
            text.push('\n');
            text.push_str(message);
        }
        Some(text)
    }
}

/// Secrets have no Debug/Serialize implementation and are erased when dropped.
#[derive(Clone, PartialEq, Eq)]
pub enum Destination {
    Discord(Zeroizing<String>),
    Telegram {
        token: Zeroizing<String>,
        chat: Zeroizing<String>,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DestinationInput {
    pub channel: Channel,
    pub webhook: Option<String>,
    pub token: Option<String>,
    pub chat_id: Option<String>,
    pub remember: bool,
}
impl Drop for DestinationInput {
    fn drop(&mut self) {
        self.webhook.zeroize();
        self.token.zeroize();
        self.chat_id.zeroize();
    }
}
fn digits(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_digit())
}
fn token_part(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
pub fn valid_discord(s: &str) -> bool {
    if s.len() > 2048 {
        return false;
    }
    let Some(path) = s.strip_prefix("https://discord.com/api/webhooks/") else {
        return false;
    };
    let Some((id, token)) = path.split_once('/') else {
        return false;
    };
    digits(id, 32) && token_part(token, 256)
}
pub fn valid_telegram(token: &str, chat: &str) -> bool {
    token.len() <= 256
        && token
            .split_once(':')
            .is_some_and(|(id, part)| digits(id, 32) && token_part(part, 256))
        && (chat.strip_prefix('@').is_some_and(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        }) || {
            let s = chat.strip_prefix('-').unwrap_or(chat);
            digits(s, 20) && s.bytes().any(|b| b != b'0')
        })
}
impl DestinationInput {
    pub fn checked(&self) -> Result<Destination> {
        match self.channel {
            Channel::Discord if self.token.is_none() && self.chat_id.is_none() && self.webhook.as_deref().is_some_and(valid_discord) => Ok(Destination::Discord(Zeroizing::new(self.webhook.clone().unwrap()))),
            Channel::Telegram if self.webhook.is_none() && self.token.as_ref().zip(self.chat_id.as_ref()).is_some_and(|(t, c)| valid_telegram(t, c)) => Ok(Destination::Telegram { token: Zeroizing::new(self.token.clone().unwrap()), chat: Zeroizing::new(self.chat_id.clone().unwrap()) }),
            _ => Err("Destination invalide : webhook Discord HTTPS exact, ou jeton et chat Telegram valides requis.".into()),
        }
    }
}
impl Destination {
    pub fn stored(&self) -> Zeroizing<String> {
        Zeroizing::new(match self { Self::Discord(url) => serde_json::json!({"channel":"discord","webhook":**url,"remember":true}).to_string(), Self::Telegram { token, chat } => serde_json::json!({"channel":"telegram","token":**token,"chat_id":**chat,"remember":true}).to_string() })
    }
    pub fn restore(text: &str, channel: Channel) -> Result<Self> {
        let input: DestinationInput =
            serde_json::from_str(text).map_err(|_| "Destination du coffre invalide.")?;
        if input.channel != channel {
            return Err("Destination du coffre incompatible.".into());
        }
        input.checked()
    }
}

pub struct Transport {
    client: Client,
    #[cfg(test)]
    pub endpoint: Option<Url>,
}
impl Transport {
    pub fn new(timeout: u32) -> Result<Self> {
        let client = Client::builder()
            .retry(reqwest::retry::never())
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(timeout.clamp(1, 60).into()))
            .build()
            .map_err(|_| "Transport de notifications indisponible.")?;
        Ok(Self {
            client,
            #[cfg(test)]
            endpoint: None,
        })
    }
    pub async fn send(
        &self,
        destination: &Destination,
        text: &str,
        cancel: &CancellationToken,
    ) -> Delivery {
        let work = async {
            let (url, body, discord) = match destination {
                Destination::Discord(url) => (
                    Url::parse(&format!("{}?wait=true", **url)).ok(),
                    serde_json::json!({"username":DISCORD_NAME,"avatar_url":DISCORD_AVATAR,"content":text,"allowed_mentions":{"parse":[]}}),
                    true,
                ),
                Destination::Telegram { token, chat } => (
                    Url::parse(&format!(
                        "https://api.telegram.org/bot{}/sendMessage",
                        **token
                    ))
                    .ok(),
                    serde_json::json!({"chat_id":**chat,"text":text}),
                    false,
                ),
            };
            let Some(url) = url else {
                return Delivery::failed();
            };
            #[cfg(test)]
            let url = {
                let Some(mut endpoint) = self.endpoint.clone() else {
                    return Delivery::failed();
                };
                endpoint.set_path(url.path());
                endpoint.set_query(url.query());
                endpoint
            };
            let Ok(response) = self.client.post(url).json(&body).send().await else {
                return Delivery::failed();
            };
            let status = response.status().as_u16();
            let retry = response
                .headers()
                .get("retry-after")
                .and_then(|h| h.to_str().ok())
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|s| s.is_finite() && *s >= 0.0)
                .map(|s| s.ceil() as u64);
            let failed = || {
                if status == 429 {
                    Delivery::limited(retry.unwrap_or(60))
                } else {
                    Delivery::failed()
                }
            };
            let mut bytes = Zeroizing::new(Vec::new());
            let mut stream = response.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let Ok(chunk) = chunk else {
                    return failed();
                };
                if bytes.len() + chunk.len() > 64 * 1024 {
                    return failed();
                }
                bytes.extend_from_slice(&chunk);
            }
            let json = serde_json::from_slice::<serde_json::Value>(&bytes).ok();
            let body_retry = json
                .as_ref()
                .and_then(|v| {
                    if discord {
                        v.get("retry_after")?.as_f64()
                    } else {
                        v.get("parameters")?.get("retry_after")?.as_f64()
                    }
                })
                .filter(|s| s.is_finite() && *s >= 0.0)
                .map(|s| s.ceil() as u64);
            if status == 429
                || (!discord
                    && json
                        .as_ref()
                        .and_then(|v| v.get("error_code"))
                        .and_then(|v| v.as_u64())
                        == Some(429))
            {
                let delay = retry.max(body_retry).unwrap_or(60).max(1);
                return Delivery::limited(delay);
            }
            let confirmed = (200..300).contains(&status)
                && json.as_ref().is_some_and(|v| {
                    if discord {
                        v.get("id")
                            .and_then(|s| s.as_str())
                            .is_some_and(|s| digits(s, 32))
                    } else {
                        v.get("ok").and_then(|s| s.as_bool()) == Some(true)
                            && v.get("error_code").is_none_or(|s| s.as_u64() == Some(0))
                    }
                });
            if confirmed {
                Delivery::new(
                    DeliveryStatus::Sent,
                    "Requête acceptée par le fournisseur. La lecture du message n’est pas confirmée.",
                )
            } else {
                Delivery::failed()
            }
        };
        tokio::select! { biased; _ = cancel.cancelled() => Delivery::failed(), result = work => result }
    }
}

#[derive(Serialize)]
pub struct ChannelView {
    pub configured: bool,
    pub persisted: bool,
    pub warning: Option<String>,
    pub next_test_at: Option<DateTime<Utc>>,
    pub cooldown_until: Option<DateTime<Utc>>,
    pub last_attempt: Option<DateTime<Utc>>,
    pub last_result: Option<Delivery>,
}
#[derive(Serialize)]
pub struct View {
    pub enabled: bool,
    pub threshold: f64,
    pub recovery: bool,
    pub busy: bool,
    pub source_rules: Vec<SourceRule>,
    pub discord: ChannelView,
    pub telegram: ChannelView,
}
#[derive(Default)]
pub struct Secrets {
    pub discord: Option<Destination>,
    pub telegram: Option<Destination>,
    pub discord_warning: Option<String>,
    pub telegram_warning: Option<String>,
}
impl Secrets {
    pub fn get(&self, channel: Channel) -> Option<&Destination> {
        match channel {
            Channel::Discord => self.discord.as_ref(),
            Channel::Telegram => self.telegram.as_ref(),
        }
    }
    pub fn set(&mut self, channel: Channel, value: Option<Destination>) {
        match channel {
            Channel::Discord => {
                self.discord = value;
                self.discord_warning = None;
            }
            Channel::Telegram => {
                self.telegram = value;
                self.telegram_warning = None;
            }
        }
    }
    pub fn load(settings: &Settings) -> Self {
        let mut secrets = Self::default();
        for channel in Channel::ALL {
            if let Some(slot) = &settings.channel(channel).credential_ref {
                match crate::hub::saved_key(slot)
                    .and_then(|s| s.ok_or("Destination absente du coffre.".into()))
                    .and_then(|s| Destination::restore(&s, channel))
                {
                    Ok(value) => secrets.set(channel, Some(value)),
                    Err(_) => {
                        let warning = Some("Destination inaccessible dans le coffre. Saisissez de nouveau son secret.".into());
                        match channel {
                            Channel::Discord => secrets.discord_warning = warning,
                            Channel::Telegram => secrets.telegram_warning = warning,
                        }
                    }
                }
            }
        }
        secrets
    }
    pub fn view(&self, settings: &Settings, busy: bool) -> View {
        let channel = |c| {
            let s = settings.channel(c);
            ChannelView {
                configured: self.get(c).is_some(),
                persisted: s.credential_ref.is_some(),
                warning: match c {
                    Channel::Discord => self.discord_warning.clone(),
                    Channel::Telegram => self.telegram_warning.clone(),
                },
                next_test_at: s.next_test_at,
                cooldown_until: s.cooldown_until,
                last_attempt: s.last_attempt,
                last_result: s.last_result.clone(),
            }
        };
        View {
            source_rules: settings.source_rules.clone(),
            enabled: settings.enabled,
            threshold: settings.threshold,
            recovery: settings.recovery,
            busy,
            discord: channel(Channel::Discord),
            telegram: channel(Channel::Telegram),
        }
    }
}
