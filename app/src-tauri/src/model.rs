use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub type Result<T> = std::result::Result<T, String>;
pub fn id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}
pub fn valid_label(s: &str) -> bool {
    !s.is_empty() && s.len() <= 120 && s.trim() == s && !s.chars().any(char::is_control)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: String,
    pub label: String,
    pub enabled: bool,
    /// Empty means PATH discovery. A path is an executable, never a shell command.
    pub binary: String,
    pub codex_home: Option<String>,
    #[serde(default = "default_provider", skip_serializing_if = "is_codex")]
    pub provider: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_dir: Option<String>,
    /// Explicit user-declared link: this Hub source owns notifications and collection sync.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub_source_id: Option<String>,
}
fn default_provider() -> String {
    "codex".into()
}
fn is_codex(provider: &String) -> bool {
    provider == "codex"
}
pub fn supported_provider(provider: &str) -> bool {
    matches!(provider, "codex" | "claude" | "antigravity" | "grok")
}
impl Source {
    /// Same collection settings; the label is cosmetic and may change without invalidating a measure.
    pub fn same_collection(&self, other: &Source) -> bool {
        self.id == other.id
            && self.enabled == other.enabled
            && self.binary == other.binary
            && self.codex_home == other.codex_home
            && self.provider == other.provider
            && self.profile_dir == other.profile_dir
    }
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HubConfig {
    pub url: String,
    pub enabled: bool,
    pub sync_enabled: bool,
    pub allow_insecure_local: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    pub interval_minutes: u32,
    pub timeout_seconds: u32,
    pub sources: Vec<Source>,
    pub hub: HubConfig,
}
/// One UI action against the current local configuration.
#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConfigChange {
    Collection {
        interval_minutes: Option<u32>,
        timeout_seconds: Option<u32>,
    },
    Hub {
        url: Option<String>,
        enabled: Option<bool>,
        sync_enabled: Option<bool>,
        allow_insecure_local: Option<bool>,
    },
    AddSource {
        source: Source,
        hub_context_revision: Option<u64>,
    },
    RemoveSource {
        id: String,
    },
    SourceEnabled {
        id: String,
        enabled: bool,
    },
    SourceProfile {
        id: String,
        binary: Option<String>,
        /// An empty value clears the path. An omitted value leaves it unchanged.
        profile: Option<String>,
    },
    SourceLink {
        id: String,
        hub_source_id: Option<String>,
        hub_context_revision: u64,
    },
}
impl ConfigChange {
    pub fn apply(self, config: &mut Config, hub_context_revision: u64) -> Result<()> {
        let check_link_context = |expected| {
            if expected == Some(hub_context_revision) {
                Ok(())
            } else {
                Err(String::from(
                    "Configuration Hub modifiée pendant la requête ; résultat ignoré.",
                ))
            }
        };
        match self {
            Self::Collection {
                interval_minutes,
                timeout_seconds,
            } => {
                if let Some(value) = interval_minutes {
                    config.interval_minutes = value;
                }
                if let Some(value) = timeout_seconds {
                    config.timeout_seconds = value;
                }
            }
            Self::Hub {
                url,
                enabled,
                sync_enabled,
                allow_insecure_local,
            } => {
                if let Some(value) = url {
                    config.hub.url = value;
                }
                if let Some(value) = enabled {
                    config.hub.enabled = value;
                }
                if let Some(value) = sync_enabled {
                    config.hub.sync_enabled = value;
                }
                if let Some(value) = allow_insecure_local {
                    config.hub.allow_insecure_local = value;
                }
            }
            Self::AddSource {
                source,
                hub_context_revision: expected,
            } => {
                if source.hub_source_id.is_some() {
                    check_link_context(expected)?;
                }
                config.sources.push(source);
            }
            Self::RemoveSource { id } => config.sources.retain(|source| source.id != id),
            Self::SourceEnabled { id, enabled } => config.source_mut(&id)?.enabled = enabled,
            Self::SourceProfile {
                id,
                binary,
                profile,
            } => {
                let source = config.source_mut(&id)?;
                if let Some(value) = binary {
                    source.binary = value;
                }
                if let Some(value) = profile {
                    let path = (!value.is_empty()).then_some(value);
                    if source.provider == "codex" {
                        source.codex_home = path;
                    } else {
                        source.profile_dir = path;
                    }
                }
            }
            Self::SourceLink {
                id,
                hub_source_id,
                hub_context_revision: expected,
            } => {
                check_link_context(Some(expected))?;
                config.source_mut(&id)?.hub_source_id = hub_source_id;
            }
        }
        Ok(())
    }
}
impl Default for Config {
    fn default() -> Self {
        Self {
            version: 1,
            interval_minutes: 15,
            timeout_seconds: 20,
            sources: vec![],
            hub: HubConfig::default(),
        }
    }
}
impl Config {
    fn source_mut(&mut self, id: &str) -> Result<&mut Source> {
        self.sources
            .iter_mut()
            .find(|source| source.id == id)
            .ok_or_else(|| "Source inconnue.".into())
    }

    pub fn validate(&self) -> Result<()> {
        if self.version != 1
            || !(5..=1440).contains(&self.interval_minutes)
            || !(1..=60).contains(&self.timeout_seconds)
            || self.sources.len() > 32
        {
            return Err("Configuration invalide : version 1, intervalle 5–1440 min, timeout 1–60 s, 32 sources maximum.".into());
        }
        let mut ids = HashSet::new();
        for source in &self.sources {
            if !valid_id(&source.id)
                || !ids.insert(&source.id)
                || !valid_label(&source.label)
                || source.binary.len() > 2048
                || source.binary.chars().any(char::is_control)
                || !supported_provider(&source.provider)
                || source
                    .hub_source_id
                    .as_ref()
                    .is_some_and(|id| !valid_id(id))
                || (source.provider != "codex" && source.codex_home.is_some())
                || (source.provider == "codex" && source.profile_dir.is_some())
                || source.profile_dir.as_ref().is_some_and(|v| {
                    v.is_empty()
                        || v.len() > 2048
                        || v.chars().any(char::is_control)
                        || !std::path::Path::new(v).is_absolute()
                })
                || source.codex_home.as_ref().is_some_and(|v| {
                    v.is_empty()
                        || v.len() > 2048
                        || v.chars().any(char::is_control)
                        || !std::path::Path::new(v).is_absolute()
                })
            {
                return Err("Source invalide : identifiant unique, libellé 1–120 octets et CODEX_HOME absolu requis.".into());
            }
        }
        if !self.hub.url.is_empty() {
            crate::hub::base_url(&self.hub)?;
        } else if self.hub.enabled || self.hub.sync_enabled {
            return Err("URL du Hub requise.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct QuotaWindow {
    pub bucket: String,
    pub window: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window_minutes: Option<u32>,
    pub used_percent: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<DateTime<Utc>>,
}
impl QuotaWindow {
    pub fn validate(&self, now: DateTime<Utc>) -> bool {
        valid_id(&self.bucket)
            && valid_id(&self.window)
            && self.kind == "subscription"
            && self
                .window_minutes
                .is_none_or(|m| (1..=5_256_000).contains(&m))
            && self.used_percent.is_finite()
            && (0.0..=100.0).contains(&self.used_percent)
            && self.resets_at.is_none_or(|v| {
                v >= now - chrono::Duration::days(365) && v <= now + chrono::Duration::days(3650)
            })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub id: String,
    pub source_id: String,
    pub label: String,
    pub provider: String,
    pub observed_at: DateTime<Utc>,
    pub windows: Vec<QuotaWindow>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance: Option<String>,
    /// `profile` explicitly means the CLI did not expose an account identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity_kind: Option<String>,
}
impl Observation {
    pub fn validate(&self, now: DateTime<Utc>) -> bool {
        let mut seen = HashSet::new();
        valid_id(&self.id)
            && valid_id(&self.source_id)
            && valid_label(&self.label)
            && supported_provider(&self.provider)
            && self
                .provenance
                .as_ref()
                .is_none_or(|s| s.len() <= 256 && !s.chars().any(char::is_control))
            && self
                .identity_kind
                .as_deref()
                .is_none_or(|s| matches!(s, "account" | "cli_cache" | "profile"))
            && self.observed_at <= now + chrono::Duration::minutes(2)
            && self.observed_at >= now - chrono::Duration::days(365)
            && !self.windows.is_empty()
            && self.windows.len() <= 32
            && self
                .windows
                .iter()
                .all(|w| w.validate(now) && seen.insert((&w.bucket, &w.window)))
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub source_id: String,
    pub identity: Option<String>,
    pub latest: Option<Observation>,
    pub last_attempt: Option<DateTime<Utc>>,
    pub error: Option<String>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pending {
    pub observation: Observation,
    pub attempts: u32,
    pub next_attempt: DateTime<Utc>,
    pub blocked: bool,
    pub error: Option<String>,
}
/// Local display name for a Hub source. `scope` is a keyed fingerprint of one Hub destination
/// (URL + key), so the same source id in another space never inherits the alias.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HubAlias {
    pub scope: String,
    pub source_id: String,
    pub label: String,
}
pub const MAX_HUB_ALIASES: usize = 256;

/// What closing the main window does, decided from facts only.
#[derive(Debug, PartialEq, Eq)]
pub enum CloseAction {
    /// Keep running in the tray and tell the person once.
    HideWithNotice,
    HideSilently,
    Quit,
}
pub fn close_action(available: bool, close_to_tray: bool, notice_seen: bool) -> CloseAction {
    match (available && close_to_tray, notice_seen) {
        // Never hide an app that has no working tray icon: it would become unreachable.
        (false, _) => CloseAction::Quit,
        (true, false) => CloseAction::HideWithNotice,
        (true, true) => CloseAction::HideSilently,
    }
}

/// Window behaviour preferences owned by the native side (it decides what closing a window does).
/// `close_to_tray: None` follows the platform default: hide to the tray on Windows, quit elsewhere.
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct UiPrefs {
    #[serde(default)]
    pub close_to_tray: Option<bool>,
    /// The person has been told once that closing the window keeps Zanryo running.
    #[serde(default)]
    pub close_notice_seen: bool,
}
impl UiPrefs {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
    pub fn close_to_tray(&self) -> bool {
        self.close_to_tray.unwrap_or(cfg!(windows))
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    pub version: u32,
    pub identity_salt: String,
    pub credential_ref: Option<String>,
    /// Fingerprint of the URL and key that own the queue and configured Hub source links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hub_scope: Option<String>,
    pub config: Config,
    pub records: Vec<Record>,
    pub history: Vec<Observation>,
    pub pending: Vec<Pending>,
    /// Omitted while empty so a file that never used aliases stays readable by an older build.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hub_aliases: Vec<HubAlias>,
    #[serde(default, skip_serializing_if = "UiPrefs::is_default")]
    pub ui: UiPrefs,
    #[serde(
        default,
        skip_serializing_if = "crate::notifications::Settings::is_default"
    )]
    pub notifications: crate::notifications::Settings,
    #[serde(default, skip_serializing_if = "crate::activity::Journal::is_empty")]
    pub activity: crate::activity::Journal,
}
impl Default for Data {
    fn default() -> Self {
        Self {
            version: 1,
            identity_salt: id(),
            credential_ref: None,
            hub_scope: None,
            config: Config::default(),
            records: vec![],
            history: vec![],
            pending: vec![],
            hub_aliases: vec![],
            ui: UiPrefs::default(),
            notifications: Default::default(),
            activity: Default::default(),
        }
    }
}
impl Data {
    pub fn validate(&self) -> Result<()> {
        self.config.validate()?;
        self.notifications.validate()?;
        self.activity.validate()?;
        if self.version != 1
            || self.identity_salt.len() != 32
            || !valid_id(&self.identity_salt)
            || self
                .credential_ref
                .as_ref()
                .is_some_and(|s| s.len() != 32 || !valid_id(s))
            || self.hub_scope.as_ref().is_some_and(|scope| {
                scope.len() != 64 || !scope.bytes().all(|byte| byte.is_ascii_hexdigit())
            })
            || self.history.len() > 1000
            || self.pending.len() > 100
            || self.records.len() > 32
            || self
                .notifications
                .source_rules
                .iter()
                .any(|r| !self.config.sources.iter().any(|s| s.id == r.source_id))
            || self.hub_aliases.len() > MAX_HUB_ALIASES
            || !self.hub_aliases.iter().all(|a| {
                a.scope.len() == 64
                    && valid_id(&a.scope)
                    && valid_id(&a.source_id)
                    && valid_label(&a.label)
            })
            || !self.history.iter().all(|o| o.validate(o.observed_at))
            || !self
                .pending
                .iter()
                .all(|p| p.observation.validate(p.observation.observed_at) && p.attempts <= 5)
            || !self.records.iter().all(|r| {
                self.config.sources.iter().any(|s| s.id == r.source_id)
                    && r.identity
                        .as_ref()
                        .is_none_or(|s| s.len() == 64 && valid_id(s))
                    && r.latest.as_ref().is_none_or(|o| {
                        o.validate(o.observed_at) && r.identity.as_ref() == Some(&o.source_id)
                    })
            })
        {
            return Err(
                "Fichier de données invalide ou version inconnue ; original conservé.".into(),
            );
        }
        let mut ids = HashSet::new();
        if !self.records.iter().all(|r| ids.insert(&r.source_id)) {
            return Err("Enregistrements dupliqués ; original conservé.".into());
        }
        let mut aliases = HashSet::new();
        if !self
            .hub_aliases
            .iter()
            .all(|a| aliases.insert((&a.scope, &a.source_id)))
        {
            return Err("Alias dupliqués ; original conservé.".into());
        }
        Ok(())
    }
    pub fn prune(&mut self) {
        self.activity.prune(Utc::now());
        let cutoff = Utc::now() - chrono::Duration::days(30);
        self.history.retain(|o| o.observed_at > cutoff);
        let excess = self.history.len().saturating_sub(1000);
        self.history.drain(..excess);
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    Missing,
    Fresh,
    Stale,
}
pub fn reset_expired(
    reset: Option<DateTime<Utc>>,
    observed: DateTime<Utc>,
    now: DateTime<Utc>,
) -> bool {
    reset.is_some_and(|at| observed < at && now >= at)
}
pub fn freshness(source: &Source, record: &Record, interval: u32, now: DateTime<Utc>) -> Freshness {
    match &record.latest {
        None => Freshness::Missing,
        Some(o)
            if source.enabled
                && record.error.is_none()
                && o.windows
                    .iter()
                    .all(|w| !reset_expired(w.resets_at, o.observed_at, now))
                && o.observed_at <= now + chrono::Duration::minutes(2)
                && now - o.observed_at <= chrono::Duration::minutes(i64::from(interval) * 2) =>
        {
            Freshness::Fresh
        }
        Some(_) => Freshness::Stale,
    }
}
