use crate::{
    collectors,
    hub::{self, Hub, Remote},
    model::*,
    notifications::{self, Channel, Delivery},
    storage::Storage,
};
use chrono::Utc;
use serde::Serialize;
use std::{collections::HashSet, sync::Arc, time::Duration};
use tauri::Emitter;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

const HUB_POLL_SECONDS: i64 = 60;
const PENDING_LIMIT: usize = 100;
const UNKNOWN_DURATION_SYNC_WAIT: &str =
    "Ce Hub n’accepte pas les fenêtres de durée inconnue ; envoi en attente.";

pub struct State {
    pub data: Data,
    snapshot_revision: u64,
    config_replacement_revision: u64,
    pub collecting: HashSet<String>,
    pub key: Option<Zeroizing<String>>,
    pub key_persisted: bool,
    pub secret_warning: Option<String>,
    pub storage_error: Option<String>,
    pub read_only: bool,
    pub remote: Remote,
    pub hub_busy: bool,
    pub hub_revision: u64,
    pub hub_context_revision: u64,
    pub last_hub_attempt: Option<chrono::DateTime<Utc>>,
    pub collection_revision: u64,
    /// Set by the shell once the tray icon exists; never assumed.
    pub tray_available: bool,
    pub tray_popover: bool,
    pub notification_secrets: notifications::Secrets,
    pub notification_busy: bool,
    pub notification_revision: u64,
}
pub struct Runtime {
    pub state: Mutex<State>,
    pub storage: Storage,
    pub cancel: CancellationToken,
    app: Option<tauri::AppHandle>,
    notification_lock: Mutex<()>,
    #[cfg(test)]
    pub notification_endpoint: Option<reqwest::Url>,
}
#[derive(Serialize)]
pub struct SourceView {
    pub source: Source,
    pub latest: Option<Observation>,
    pub last_attempt: Option<chrono::DateTime<Utc>>,
    pub error: Option<String>,
    pub freshness: Freshness,
    pub collecting: bool,
    pub identity: Option<String>,
}
#[derive(Serialize)]
pub struct AliasView {
    pub source_id: String,
    pub label: String,
}
/// Window behaviour as the interface needs it. `tray_available` is true only once the tray icon was
/// really created; closing the window never hides the app without it.
#[derive(Serialize)]
pub struct UiView {
    pub close_to_tray: bool,
    pub close_notice_seen: bool,
    pub tray_available: bool,
    pub tray_popover: bool,
}
#[derive(Serialize)]
pub struct Snapshot {
    /// Captured under the state mutex. IPC responses can reach a window in a different order.
    pub snapshot_revision: u64,
    pub config: Config,
    pub sources: Vec<SourceView>,
    pub history_count: usize,
    pub pending_count: usize,
    pub blocked_count: usize,
    pub sync_error: Option<String>,
    pub remote: Remote,
    /// Local display names of Hub sources for the current Hub destination only.
    pub hub_aliases: Vec<AliasView>,
    pub ui: UiView,
    pub hub_busy: bool,
    pub hub_revision: u64,
    /// Connection identity/security only; local settings and queue edits do not change it.
    pub hub_context_revision: u64,
    pub has_hub_key: bool,
    pub key_persisted: bool,
    pub secret_warning: Option<String>,
    pub storage_error: Option<String>,
    pub read_only: bool,
    pub notifications: notifications::View,
}
impl Snapshot {
    /// Tray tooltip: how many sources are tracked and how many deserve a look. Disabled sources and
    /// an unconnected Hub are not counted; a measure that is not fresh counts as "à vérifier".
    pub fn tooltip(&self) -> String {
        let mut tracked = 0;
        let mut attention = 0;
        for view in self.sources.iter().filter(|v| v.source.enabled) {
            tracked += 1;
            if view.error.is_some() || !matches!(view.freshness, Freshness::Fresh) {
                attention += 1;
            }
        }
        if self.config.hub.enabled && self.has_hub_key {
            for source in &self.remote.sources {
                tracked += 1;
                let mut windows = self.remote.latest.iter().filter(|w| w.source == source.id);
                if source.error.is_some()
                    || windows.clone().next().is_none()
                    || windows.any(|w| w.status != "ok")
                {
                    attention += 1;
                }
            }
        }
        match (tracked, attention) {
            (0, _) => "Zanryo".into(),
            (1, 0) => "Zanryo · 1 source suivie".into(),
            (n, 0) => format!("Zanryo · {n} sources suivies"),
            (1, a) => format!("Zanryo · 1 source suivie · {a} à vérifier"),
            (n, a) => format!("Zanryo · {n} sources suivies · {a} à vérifier"),
        }
    }
}
impl Runtime {
    pub fn open(storage: Storage, app: Option<tauri::AppHandle>) -> Self {
        Self::open_inner(storage, app, true)
    }
    #[cfg(test)]
    #[allow(dead_code)] // Also compiled by clippy's library test target; integration tests call it.
    pub fn test(storage: Storage) -> Self {
        Self::open_inner(storage, None, false)
    }
    fn open_inner(storage: Storage, app: Option<tauri::AppHandle>, load_credential: bool) -> Self {
        let loaded = storage.load();
        let error = loaded.as_ref().err().cloned();
        let mut data = loaded.unwrap_or_default();
        data.prune();
        let key = if load_credential {
            data.credential_ref
                .as_ref()
                .map_or(Ok(None), |slot| hub::saved_key(slot))
        } else {
            Ok(None)
        };
        let warning = key.as_ref().err().cloned();
        let key = key.unwrap_or(None);
        let key_persisted = key.is_some();
        let notification_secrets = if load_credential {
            notifications::Secrets::load(&data.notifications)
        } else {
            Default::default()
        };
        Self {
            storage,
            cancel: CancellationToken::new(),
            app,
            notification_lock: Mutex::new(()),
            #[cfg(test)]
            notification_endpoint: None,
            state: Mutex::new(State {
                data,
                snapshot_revision: 0,
                config_replacement_revision: 0,
                collecting: HashSet::new(),
                key,
                key_persisted,
                secret_warning: warning,
                read_only: error.is_some(),
                storage_error: error,
                remote: Remote::default(),
                hub_busy: false,
                hub_revision: 0,
                hub_context_revision: 0,
                last_hub_attempt: None,
                collection_revision: 0,
                tray_available: false,
                tray_popover: false,
                notification_secrets,
                notification_busy: false,
                notification_revision: 0,
            }),
        }
    }
    fn emit(&self) {
        if let Some(app) = &self.app {
            let _ = app.emit("zanryo:changed", ());
        }
    }
    fn commit(&self, state: &mut State, mut next: Data) -> Result<()> {
        if state.read_only {
            return Err("Stockage protégé après erreur de lecture : réparez le fichier conservé puis relancez l’application.".into());
        }
        next.prune();
        if let Err(error) = self.storage.save(&next) {
            state.storage_error = Some(error.clone());
            self.emit();
            return Err(error);
        }
        state.data = next;
        state.storage_error = None;
        self.emit();
        Ok(())
    }
    /// Hub destination fingerprint, only while the Hub is enabled and a key is in memory.
    fn scope_of(s: &State) -> Option<String> {
        let key = s.key.as_ref().filter(|_| s.data.config.hub.enabled)?;
        hub::scope(&s.data.identity_salt, &s.data.config.hub, key).ok()
    }
    pub async fn snapshot(&self) -> Snapshot {
        let mut s = self.state.lock().await;
        let mut remote = s.remote.clone();
        let now = Utc::now();
        // The Hub knows the source cadence and its reset grace. Only age the local cache.
        if !s.data.config.hub.enabled
            || remote.error.is_some()
            || remote
                .checked_at
                .is_none_or(|at| now - at > chrono::Duration::seconds(2 * HUB_POLL_SECONDS))
        {
            for w in &mut remote.latest {
                w.status = "stale".into();
            }
        }
        s.snapshot_revision += 1;
        Snapshot {
            snapshot_revision: s.snapshot_revision,
            config: s.data.config.clone(),
            sources: s
                .data
                .config
                .sources
                .iter()
                .map(|source| {
                    let r = s
                        .data
                        .records
                        .iter()
                        .find(|r| r.source_id == source.id)
                        .cloned()
                        .unwrap_or_default();
                    SourceView {
                        freshness: freshness(source, &r, s.data.config.interval_minutes, now),
                        source: source.clone(),
                        latest: r.latest,
                        last_attempt: r.last_attempt,
                        error: r.error,
                        identity: r.identity,
                        collecting: s.collecting.contains(&source.id),
                    }
                })
                .collect(),
            history_count: s.data.history.len(),
            pending_count: s.data.pending.len(),
            blocked_count: s.data.pending.iter().filter(|p| p.blocked).count(),
            sync_error: if s.data.pending.len() >= PENDING_LIMIT {
                Some(format!(
                    "File de sync pleine ({PENDING_LIMIT}) ; les nouvelles mesures restent uniquement locales."
                ))
            } else {
                s.data.pending.iter().rev().find_map(|p| p.error.clone())
            },
            remote,
            hub_aliases: Self::scope_of(&s)
                .map(|scope| {
                    s.data
                        .hub_aliases
                        .iter()
                        .filter(|a| a.scope == scope)
                        .map(|a| AliasView {
                            source_id: a.source_id.clone(),
                            label: a.label.clone(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
            ui: UiView {
                close_to_tray: s.data.ui.close_to_tray(),
                close_notice_seen: s.data.ui.close_notice_seen,
                tray_available: s.tray_available,
                tray_popover: s.tray_popover,
            },
            hub_busy: s.hub_busy,
            hub_revision: s.hub_revision,
            hub_context_revision: s.hub_context_revision,
            has_hub_key: s.key.is_some(),
            key_persisted: s.key_persisted,
            secret_warning: s.secret_warning.clone(),
            storage_error: s.storage_error.clone(),
            read_only: s.read_only,
            notifications: s
                .notification_secrets
                .view(&s.data.notifications, s.notification_busy),
        }
    }
    fn check_config_snapshot(s: &State, snapshot_revision: u64) -> Result<()> {
        if snapshot_revision < s.config_replacement_revision {
            return Err(
                "Configuration remplacée depuis l’ouverture de ce réglage ; réessayez.".into(),
            );
        }
        Ok(())
    }

    pub async fn change_config(&self, change: ConfigChange, snapshot_revision: u64) -> Result<()> {
        let mut s = self.state.lock().await;
        Self::check_config_snapshot(&s, snapshot_revision)?;
        let mut config = s.data.config.clone();
        change.apply(&mut config, s.hub_context_revision)?;
        self.save_config_locked(&mut s, config)
    }
    #[cfg(test)]
    #[allow(dead_code)] // Integration fixtures may replace the whole configuration.
    pub async fn save_config(&self, config: Config) -> Result<()> {
        let mut s = self.state.lock().await;
        self.save_config_locked(&mut s, config)
    }
    fn save_config_locked(&self, s: &mut State, mut config: Config) -> Result<()> {
        config.validate()?;
        let changed_destination = s.data.config.hub.url != config.hub.url;
        let changed_context = changed_destination
            || s.data.config.hub.enabled != config.hub.enabled
            || s.data.config.hub.allow_insecure_local != config.hub.allow_insecure_local;
        let old_credential = s.data.credential_ref.clone();
        let mut next = s.data.clone();
        if changed_destination {
            for source in &mut config.sources {
                source.hub_source_id = None;
            }
        }
        next.records
            .retain(|r| config.sources.iter().any(|source| source.id == r.source_id));
        next.notifications
            .source_rules
            .retain(|r| config.sources.iter().any(|s| s.id == r.source_id));
        next.activity
            .failed
            .retain(|id| config.sources.iter().any(|s| &s.id == id));
        for r in &mut next.records {
            let old = s
                .data
                .config
                .sources
                .iter()
                .find(|source| source.id == r.source_id);
            let new = config
                .sources
                .iter()
                .find(|source| source.id == r.source_id);
            if !matches!((old, new), (Some(a), Some(b)) if a.same_collection(b)) {
                r.error =
                    Some("Réglages modifiés ; rafraîchissez pour revérifier cette source.".into());
            }
        }
        for pending in &mut next.pending {
            let linked = config.sources.iter().any(|source| {
                source.hub_source_id.is_some()
                    && next.records.iter().any(|r| {
                        r.source_id == source.id
                            && r.identity.as_ref() == Some(&pending.observation.source_id)
                    })
            });
            if linked {
                pending.blocked = true;
                pending.error = Some("Source liée à une collecte autonome du Hub ; ancien envoi suspendu pour éviter les doublons.".into());
            }
        }
        if changed_destination {
            next.pending.clear();
            next.credential_ref = None;
            next.hub_scope = None;
        }
        next.config = config;
        self.commit(s, next)?;
        s.hub_revision += 1;
        if changed_context {
            s.hub_context_revision += 1;
        }
        s.collection_revision += 1;
        s.last_hub_attempt = None;
        if changed_destination {
            s.key = None;
            s.key_persisted = false;
            s.remote = Remote::default();
            if let Some(slot) = old_credential
                && let Err(e) = hub::store_key(&slot, None)
            {
                s.secret_warning = Some(e);
            }
        }
        self.emit();
        Ok(())
    }
    pub async fn set_tray_status(&self, available: bool, popover: bool) {
        let mut s = self.state.lock().await;
        s.tray_available = available;
        s.tray_popover = popover;
        self.emit();
    }
    pub async fn ui_prefs(&self) -> UiPrefs {
        self.state.lock().await.data.ui.clone()
    }
    /// Persists window behaviour; `None` leaves a field unchanged.
    pub async fn set_ui(
        &self,
        close_to_tray: Option<bool>,
        notice_seen: Option<bool>,
    ) -> Result<UiPrefs> {
        let mut s = self.state.lock().await;
        let mut next = s.data.clone();
        if let Some(v) = close_to_tray {
            next.ui.close_to_tray = Some(v);
        }
        if let Some(v) = notice_seen {
            next.ui.close_notice_seen = v;
        }
        let prefs = next.ui.clone();
        if next.ui != s.data.ui {
            self.commit(&mut s, next)?;
        }
        Ok(prefs)
    }
    pub async fn set_key(&self, key: String, remember: bool) -> Result<()> {
        let key = Zeroizing::new(key);
        if !key.is_empty() && !hub::valid_key(&key) {
            return Err("Clé invalide : format zry_ suivi de 43 caractères attendu.".into());
        }
        let mut s = self.state.lock().await;
        if s.read_only {
            return Err("Stockage en lecture seule ; clé non modifiée.".into());
        }
        let old_credential = s.data.credential_ref.clone();
        let mut next = s.data.clone();
        next.credential_ref = None;
        let active_key = s.key.as_deref().map(String::as_str);
        let incoming_key = (!key.is_empty()).then_some(key.as_str());
        let incoming_scope = incoming_key
            .and_then(|key| hub::scope(&next.identity_salt, &next.config.hub, key).ok());
        let changed_context = active_key != incoming_key;
        // A temporary key is absent after restart. Its old queue may be resumed only if the
        // new key and URL match the persisted fingerprint. Legacy files without one stay safe.
        let same_destination = incoming_key.is_some()
            && (!changed_context
                || active_key.is_none()
                    && incoming_scope.is_some()
                    && incoming_scope == next.hub_scope);
        if !same_destination {
            next.pending.clear();
            for source in &mut next.config.sources {
                source.hub_source_id = None;
            }
        }
        next.hub_scope = incoming_scope;
        // Random slots make key replacement crash-safe: JSON only references the committed key.
        if remember && !key.is_empty() {
            if next.config.hub.url.is_empty() {
                return Err("Enregistrez d’abord l’URL du Hub avant de mémoriser sa clé.".into());
            }
            let slot = id();
            hub::store_key(&slot, Some(&key))?;
            next.credential_ref = Some(slot);
        }
        if let Err(error) = self.commit(&mut s, next.clone()) {
            if let Some(slot) = next.credential_ref {
                let _ = hub::store_key(&slot, None);
            }
            return Err(error);
        }
        s.key = if key.is_empty() { None } else { Some(key) };
        s.key_persisted = remember && s.key.is_some();
        s.secret_warning = if s.key.is_some() && !remember {
            Some("Clé temporaire en mémoire : elle sera perdue à la fermeture.".into())
        } else {
            None
        };
        if let Some(slot) = old_credential
            && let Err(e) = hub::store_key(&slot, None)
        {
            s.secret_warning = Some(e);
        }
        if changed_context {
            s.hub_revision += 1;
            s.hub_context_revision += 1;
            s.last_hub_attempt = None;
            s.remote = Remote::default();
        }
        self.emit();
        Ok(())
    }
    pub async fn import(&self, text: &str, confirmed: bool) -> Result<()> {
        let config = preview_import(text)?;
        if !confirmed {
            return Err("Confirmation explicite requise avant remplacement.".into());
        }
        let mut s = self.state.lock().await;
        let old_credential = s.data.credential_ref.clone();
        let notification_slots =
            Channel::ALL.map(|c| s.data.notifications.channel(c).credential_ref.clone());
        let mut next = s.data.clone();
        next.config = config;
        for source in &mut next.config.sources {
            source.enabled = false;
            source.hub_source_id = None;
        }
        next.config.hub.enabled = false;
        next.config.hub.sync_enabled = false;
        next.records.clear();
        next.history.clear();
        next.pending.clear();
        next.hub_aliases.clear();
        next.credential_ref = None;
        next.hub_scope = None;
        next.notifications = Default::default();
        next.activity = Default::default();
        self.commit(&mut s, next)?;
        // Only snapshots captured after this replacement may edit the imported configuration.
        s.config_replacement_revision = s.snapshot_revision + 1;
        s.key = None;
        s.key_persisted = false;
        s.remote = Remote::default();
        s.hub_revision += 1;
        s.hub_context_revision += 1;
        s.last_hub_attempt = None;
        s.collection_revision += 1;
        s.notification_revision += 1;
        s.notification_secrets = Default::default();
        for slot in notification_slots.into_iter().flatten() {
            if hub::store_key(&slot, None).is_err() {
                s.secret_warning = Some(
                    "Ancienne destination non supprimée du coffre ; elle n’est plus référencée."
                        .into(),
                );
            }
        }
        if let Some(slot) = old_credential
            && let Err(e) = hub::store_key(&slot, None)
        {
            s.secret_warning = Some(e);
        }
        self.emit();
        Ok(())
    }
    pub async fn clear_pending(&self) -> Result<()> {
        let mut s = self.state.lock().await;
        let mut next = s.data.clone();
        next.pending.clear();
        self.commit(&mut s, next)?;
        s.hub_revision += 1;
        Ok(())
    }
    /// Cosmetic rename of a local source: identity, history and collection settings stay untouched.
    pub async fn rename_source(&self, source_id: &str, label: &str) -> Result<()> {
        let label = label.trim();
        if !valid_label(label) {
            return Err("Libellé invalide : 1 à 120 octets, sans caractère de contrôle.".into());
        }
        let mut s = self.state.lock().await;
        let mut next = s.data.clone();
        let index = next
            .config
            .sources
            .iter()
            .position(|source| source.id == source_id)
            .ok_or("Source inconnue.")?;
        if next.config.sources[index].label == label {
            return Ok(());
        }
        if next
            .config
            .sources
            .iter()
            .any(|source| source.id != source_id && same_label(&source.label, label))
        {
            return Err("Une autre source locale porte déjà ce nom.".into());
        }
        next.config.sources[index].label = label.into();
        self.commit(&mut s, next)
    }
    pub async fn delete_hub_source(&self, source_id: &str, expected: u64) -> Result<()> {
        let (hub, key, scope) = {
            let s = self.state.lock().await;
            if self.cancel.is_cancelled() || expected != s.hub_context_revision {
                return Err(
                    "Configuration Hub modifiée pendant la requête ; résultat ignoré.".into(),
                );
            }
            if s.read_only {
                return Err("Stockage en lecture seule ; suppression refusée.".into());
            }
            if !s.data.config.hub.enabled {
                return Err("Connexion Hub désactivée.".into());
            }
            let key = s.key.clone().ok_or("Clé Hub requise.")?;
            let scope = hub::scope(&s.data.identity_salt, &s.data.config.hub, &key)?;
            (
                Hub::new(&s.data.config.hub, s.data.config.timeout_seconds)?,
                key,
                scope,
            )
        };
        hub.delete_source(&key, source_id, &self.cancel).await?;

        let mut s = self.state.lock().await;
        let same_destination = s
            .key
            .as_ref()
            .and_then(|current_key| {
                hub::scope(&s.data.identity_salt, &s.data.config.hub, current_key).ok()
            })
            .as_deref()
            == Some(scope.as_str());
        // The server already deleted this source. Adopt these local removals in memory even if
        // the disk is unavailable, so the next successful commit cannot write them back.
        let previous_alias_count = s.data.hub_aliases.len();
        s.data
            .hub_aliases
            .retain(|a| a.scope != scope || a.source_id != source_id);
        let mut local_cleanup = s.data.hub_aliases.len() != previous_alias_count;
        if same_destination {
            for source in &mut s.data.config.sources {
                if source.hub_source_id.as_deref() == Some(source_id) {
                    source.hub_source_id = None;
                    local_cleanup = true;
                }
            }
            s.remote.sources.retain(|source| source.id != source_id);
            s.remote.latest.retain(|window| window.source != source_id);
            // Reject reads begun before the DELETE and let the normal poll refresh the cache.
            s.hub_revision += 1;
            s.last_hub_attempt = None;
        }
        if local_cleanup {
            let next = s.data.clone();
            // The error is shown through storage_error. A failed write does not repeat the DELETE.
            let _ = self.commit(&mut s, next);
        }
        self.emit();
        Ok(())
    }
    /// Local display alias for a Hub source; None (or the original label) restores the original.
    /// The Hub itself is never renamed and other devices keep seeing its own label.
    pub async fn set_hub_alias(&self, source_id: &str, label: Option<&str>) -> Result<()> {
        if !valid_id(source_id) {
            return Err("ID de source Hub invalide.".into());
        }
        let label = label.map(str::trim).filter(|l| !l.is_empty());
        if let Some(label) = label
            && !valid_label(label)
        {
            return Err("Libellé invalide : 1 à 120 octets, sans caractère de contrôle.".into());
        }
        let mut s = self.state.lock().await;
        let scope = Self::scope_of(&s).ok_or("Connexion Hub requise pour nommer ses sources.")?;
        let original = s
            .remote
            .sources
            .iter()
            .find(|source| source.id == source_id)
            .map(|source| source.label.clone())
            .ok_or("Source Hub inconnue : relisez le Hub puis réessayez.")?;
        let mut next = s.data.clone();
        next.hub_aliases
            .retain(|a| !(a.scope == scope && a.source_id == source_id));
        if let Some(label) = label.filter(|l| *l != original) {
            let aliases = &next.hub_aliases;
            let displayed = |other: &hub::RemoteSource| {
                aliases
                    .iter()
                    .find(|a| a.scope == scope && a.source_id == other.id)
                    .map_or(other.label.as_str(), |a| a.label.as_str())
                    .to_string()
            };
            if s.remote
                .sources
                .iter()
                .any(|other| other.id != source_id && same_label(&displayed(other), label))
            {
                return Err("Une autre source du Hub porte déjà ce nom.".into());
            }
            if next.hub_aliases.len() >= MAX_HUB_ALIASES {
                next.hub_aliases.remove(0);
            }
            next.hub_aliases.push(HubAlias {
                scope,
                source_id: source_id.into(),
                label: label.into(),
            });
        }
        if next.hub_aliases == s.data.hub_aliases {
            return Ok(());
        }
        self.commit(&mut s, next)
    }
    /// Read-only local history of one source, matched on its verified identity — never on label,
    /// provider or order — so two accounts with the same display name stay separate.
    pub async fn local_history(&self, source_id: &str) -> Result<hub::History> {
        let s = self.state.lock().await;
        let source = s
            .data
            .config
            .sources
            .iter()
            .find(|source| source.id == source_id)
            .ok_or("Source inconnue.")?;
        let identity = s
            .data
            .records
            .iter()
            .find(|r| r.source_id == source_id)
            .and_then(|r| r.identity.clone());
        let observations = s
            .data
            .history
            .iter()
            .filter(|o| identity.as_ref() == Some(&o.source_id));
        let mut points: Vec<hub::HistoryPoint> = observations
            .flat_map(|o| {
                o.windows.iter().map(|w| hub::HistoryPoint {
                    source: source.id.clone(),
                    account: None,
                    provider: o.provider.clone(),
                    origin: "local".into(),
                    kind: w.kind.clone(),
                    bucket: w.bucket.clone(),
                    window: w.window.clone(),
                    window_minutes: w.window_minutes,
                    used: w.used_percent,
                    resets_at: w.resets_at,
                    collected_at: o.observed_at,
                })
            })
            .collect();
        points.sort_by_key(|p| p.collected_at);
        Ok(hub::History {
            // The local store keeps at most 1 000 observations: reaching it means older ones were dropped.
            truncated: s.data.history.len() >= 1000,
            limit: 1000,
            points,
            fetched_at: Utc::now(),
        })
    }
    pub async fn refresh(&self, source_id: &str) -> Result<()> {
        let (source, salt, timeout, revision) = {
            let mut s = self.state.lock().await;
            if s.read_only {
                return Err("Stockage en lecture seule ; collecte suspendue.".into());
            }
            let source = s
                .data
                .config
                .sources
                .iter()
                .find(|source| source.id == source_id)
                .cloned()
                .ok_or("Source inconnue.")?;
            if !source.enabled {
                return Err("Source désactivée.".into());
            }
            if !s.collecting.insert(source.id.clone()) {
                return Err("Collecte déjà en cours pour cette source.".into());
            }
            self.emit();
            (
                source,
                s.data.identity_salt.clone(),
                s.data.config.timeout_seconds,
                s.collection_revision,
            )
        };
        let result = collectors::collect(&source, &salt, timeout, &self.cancel).await;
        let mut s = self.state.lock().await;
        s.collecting.remove(source_id);
        if self.cancel.is_cancelled() {
            self.emit();
            return Ok(());
        }
        // Ignore late results after edits/imports; they belong to the previous settings.
        let current_source = s
            .data
            .config
            .sources
            .iter()
            .find(|v| v.id == source_id && v.same_collection(&source))
            .map(|v| (v.label.clone(), v.hub_source_id.is_some()));
        let Some((current_label, linked_to_hub)) =
            current_source.filter(|_| revision == s.collection_revision)
        else {
            self.emit();
            return Ok(());
        };
        let mut next = s.data.clone();
        let index = match next.records.iter().position(|r| r.source_id == source_id) {
            Some(i) => i,
            None => {
                next.records.push(Record {
                    source_id: source_id.into(),
                    ..Default::default()
                });
                next.records.len() - 1
            }
        };
        next.records[index].last_attempt = Some(Utc::now());
        let result = result.and_then(|(identity, windows)| {
            if next.records[index].identity.as_ref().is_some_and(|old| old != &identity) {
                return Err("Compte/workspace changé : mesure refusée. Créez une nouvelle source pour ce compte.".into());
            }
            if next.records.iter().any(|r| r.source_id != source_id && r.identity.as_ref() == Some(&identity)) {
                return Err("Cette identité est déjà suivie par une autre source : ce n’est pas un abonnement indépendant.".into());
            }
            Ok((identity, windows))
        });
        let mut hub_owns_alerts = linked_to_hub;
        match result {
            Err(e) => next.records[index].error = Some(e),
            Ok((identity, windows)) => {
                // A rename during collection must not leave the previous label on the new measure.
                let observation = Observation {
                    id: id(),
                    source_id: identity.clone(),
                    label: current_label,
                    provider: source.provider.clone(),
                    observed_at: Utc::now(),
                    windows,
                    provenance: match source.provider.as_str() {
                        "claude" => Some(
                            "Claude Code : contrôle get_usage, réponse structurée récente".into(),
                        ),
                        "grok" => Some(
                            "Grok Build ACP _x.ai/billing : quota inclus, crédits achetés exclus"
                                .into(),
                        ),
                        "antigravity" => Some(
                            "Antigravity CLI /usage : quotas déclarés, compte non fourni".into(),
                        ),
                        _ => None,
                    },
                    identity_kind: match source.provider.as_str() {
                        "antigravity" => Some("profile".into()),
                        "grok" => Some("cli_cache".into()),
                        "claude" => Some("account".into()),
                        _ => None,
                    },
                };
                next.records[index].identity = Some(identity);
                next.records[index].latest = Some(observation.clone());
                next.records[index].error = None;
                next.history.push(observation.clone());
                let sync_configured = !linked_to_hub
                    && next.config.hub.enabled
                    && next.config.hub.sync_enabled
                    && s.key.is_some();
                // Queue during capability discovery; POST still requires positive support.
                let sync_eligible = sync_configured
                    && Self::supported_duration(
                        &observation,
                        s.remote.accepts_unknown_duration.unwrap_or(true),
                    );
                // Keep one alert owner through overflow or a capability change with a backlog.
                hub_owns_alerts |= sync_eligible
                    || sync_configured
                        && next.pending.iter().any(|pending| {
                            !pending.blocked
                                && pending.observation.source_id == observation.source_id
                        });
                if sync_eligible && next.pending.len() < PENDING_LIMIT {
                    next.pending.push(Pending {
                        observation,
                        attempts: 0,
                        next_attempt: Utc::now(),
                        blocked: false,
                        error: None,
                    });
                }
            }
        }
        let observation = next.records[index]
            .latest
            .clone()
            .filter(|_| next.records[index].error.is_none());
        let old = s
            .data
            .records
            .iter()
            .find(|r| r.source_id == source_id)
            .and_then(|r| r.latest.as_ref());
        let (_, threshold) = next.notifications.rule(source_id);
        next.activity
            .record(source_id, old, observation.as_ref(), Utc::now(), threshold);
        self.commit(&mut s, next)?;
        self.emit();
        drop(s);
        // Ownership was decided under the state lock, before a POST could remove the receipt.
        if !hub_owns_alerts && let Some(observation) = observation {
            self.notify_local(source_id, &observation).await?;
        }
        Ok(())
    }

    #[cfg(test)]
    #[allow(dead_code)] // Integration fixtures may set the whole policy at once.
    pub async fn save_notifications(
        &self,
        enabled: bool,
        threshold: f64,
        recovery: bool,
    ) -> Result<()> {
        let revision = self.snapshot().await.snapshot_revision;
        self.patch_notifications(Some(enabled), Some(threshold), Some(recovery), revision)
            .await
    }
    pub async fn patch_notifications(
        &self,
        enabled: Option<bool>,
        threshold: Option<f64>,
        recovery: Option<bool>,
        snapshot_revision: u64,
    ) -> Result<()> {
        let mut s = self.state.lock().await;
        Self::check_config_snapshot(&s, snapshot_revision)?;
        let mut next = s.data.clone();
        if let Some(value) = enabled {
            next.notifications.enabled = value;
        }
        if let Some(value) = threshold {
            next.notifications.threshold = value;
        }
        if let Some(value) = recovery {
            next.notifications.recovery = value;
        }
        next.notifications.validate()?;
        if s.data.notifications.threshold != next.notifications.threshold {
            let records: Vec<_> = next
                .records
                .iter()
                .filter(|r| {
                    !next
                        .notifications
                        .source_rules
                        .iter()
                        .any(|rule| rule.source_id == r.source_id)
                })
                .cloned()
                .collect();
            next.notifications.rebase(&records);
        }
        self.commit(&mut s, next)?;
        s.notification_revision += 1;
        Ok(())
    }
    pub async fn set_source_alert_rule(
        &self,
        source_id: &str,
        rule: Option<notifications::SourceRule>,
    ) -> Result<()> {
        let mut s = self.state.lock().await;
        if !s.data.config.sources.iter().any(|v| v.id == source_id)
            || rule.as_ref().is_some_and(|r| r.source_id != source_id)
        {
            return Err("Source inconnue ou règle incompatible.".into());
        }
        let mut next = s.data.clone();
        next.notifications
            .source_rules
            .retain(|r| r.source_id != source_id);
        if let Some(rule) = rule {
            next.notifications.source_rules.push(rule);
        }
        next.notifications.validate()?;
        let records: Vec<_> = next
            .records
            .iter()
            .filter(|r| r.source_id == source_id)
            .cloned()
            .collect();
        next.notifications.rebase(&records);
        self.commit(&mut s, next)?;
        s.notification_revision += 1;
        self.emit();
        Ok(())
    }
    /// A new random vault slot prevents a crash from reviving a previous destination.
    pub async fn set_notification_destination(
        &self,
        input: notifications::DestinationInput,
    ) -> Result<()> {
        let destination = input.checked()?;
        let mut s = self.state.lock().await;
        if s.read_only {
            return Err("Stockage en lecture seule ; destination inchangée.".into());
        }
        let channel = input.channel;
        let same_destination = s.notification_secrets.get(channel) == Some(&destination);
        let old_slot = s.data.notifications.channel(channel).credential_ref.clone();
        let slot = input.remember.then(id);
        if let Some(slot) = &slot {
            hub::store_key(slot, Some(&destination.stored()))?;
        }
        let mut next = s.data.clone();
        if same_destination {
            next.notifications.channel_mut(channel).credential_ref = slot.clone();
        } else {
            *next.notifications.channel_mut(channel) = notifications::DestinationState {
                credential_ref: slot.clone(),
                next_test_at: s.data.notifications.channel(channel).next_test_at,
                ..Default::default()
            };
            next.notifications
                .transitions
                .retain(|t| t.channel != channel);
        }
        if let Err(e) = self.commit(&mut s, next) {
            if let Some(slot) = slot {
                let _ = hub::store_key(&slot, None);
            }
            return Err(e);
        }
        s.notification_secrets.set(channel, Some(destination));
        s.notification_revision += 1;
        if let Some(slot) = old_slot
            && hub::store_key(&slot, None).is_err()
        {
            s.secret_warning = Some(
                "Ancienne destination non supprimée du coffre ; elle n’est plus référencée.".into(),
            );
        }
        self.emit();
        Ok(())
    }
    pub async fn remove_notification_destination(&self, channel: Channel) -> Result<()> {
        let mut s = self.state.lock().await;
        let old_slot = s.data.notifications.channel(channel).credential_ref.clone();
        let mut next = s.data.clone();
        *next.notifications.channel_mut(channel) = Default::default();
        next.notifications
            .transitions
            .retain(|t| t.channel != channel);
        self.commit(&mut s, next)?;
        s.notification_secrets.set(channel, None);
        s.notification_revision += 1;
        if let Some(slot) = old_slot
            && hub::store_key(&slot, None).is_err()
        {
            s.secret_warning = Some(
                "Ancienne destination non supprimée du coffre ; elle n’est plus référencée.".into(),
            );
        }
        self.emit();
        Ok(())
    }
    async fn notification_outcome(
        &self,
        channel: Channel,
        revision: u64,
        result: &Delivery,
    ) -> Result<()> {
        let mut s = self.state.lock().await;
        s.notification_busy = false;
        self.emit();
        if s.notification_revision != revision {
            return Ok(());
        }
        let mut next = s.data.clone();
        let state = next.notifications.channel_mut(channel);
        if let Some(seconds) = result.retry_after {
            state.cooldown_until = Some(
                i64::try_from(seconds)
                    .ok()
                    .and_then(chrono::Duration::try_seconds)
                    .and_then(|delay| Utc::now().checked_add_signed(delay))
                    .unwrap_or(chrono::DateTime::<Utc>::MAX_UTC),
            );
        }
        state.last_result = Some(result.clone());
        self.commit(&mut s, next)
    }
    pub async fn test_notification(&self, channel: Channel) -> Result<Delivery> {
        let _guard = self.notification_lock.lock().await;
        let (destination, timeout, revision) = {
            let mut s = self.state.lock().await;
            let destination = s
                .notification_secrets
                .get(channel)
                .cloned()
                .ok_or("Destination non configurée ou coffre inaccessible.")?;
            let now = Utc::now();
            let state = s.data.notifications.channel(channel);
            if let Some(until) = [state.next_test_at, state.cooldown_until]
                .into_iter()
                .flatten()
                .max()
                .filter(|at| *at > now)
            {
                return Ok(Delivery::limited(
                    (until - now).num_seconds().max(0) as u64 + 1,
                ));
            }
            let mut next = s.data.clone();
            let state = next.notifications.channel_mut(channel);
            state.next_test_at = Some(now + chrono::Duration::seconds(60));
            state.last_attempt = Some(now);
            state.last_result = Some(Delivery::failed());
            self.commit(&mut s, next)?;
            s.notification_busy = true;
            self.emit();
            (
                destination,
                s.data.config.timeout_seconds,
                s.notification_revision,
            )
        };
        let result = match self.notification_transport(timeout) {
            Ok(client) => client
                .send(
                    &destination,
                    "Zanryo : test de notification demandé explicitement depuis cet ordinateur.",
                    &self.cancel,
                )
                .await,
            Err(_) => Delivery::failed(),
        };
        self.notification_outcome(channel, revision, &result)
            .await?;
        Ok(result)
    }
    pub(crate) async fn notify_local(
        &self,
        source_id: &str,
        observation: &Observation,
    ) -> Result<()> {
        let _guard = self.notification_lock.lock().await;
        for channel in Channel::ALL {
            let job = {
                let mut s = self.state.lock().await;
                let now = Utc::now();
                if self.cancel.is_cancelled() || s.read_only || !s.data.notifications.enabled {
                    return Ok(());
                }
                let current = s
                    .data
                    .config
                    .sources
                    .iter()
                    .find(|v| v.id == source_id)
                    .zip(s.data.records.iter().find(|v| v.source_id == source_id));
                if !current.is_some_and(|(source, record)| {
                    source.hub_source_id.is_none()
                        && matches!(
                            freshness(source, record, s.data.config.interval_minutes, now),
                            Freshness::Fresh
                        )
                        && record
                            .latest
                            .as_ref()
                            .is_some_and(|o| o.id == observation.id)
                }) {
                    return Ok(());
                }
                let Some(destination) = s.notification_secrets.get(channel).cloned() else {
                    continue;
                };
                if s.data
                    .notifications
                    .channel(channel)
                    .cooldown_until
                    .is_some_and(|at| at > now)
                {
                    continue;
                }
                let mut next = s.data.clone();
                let text = next
                    .notifications
                    .plan_for_source(channel, source_id, observation);
                if text.is_some() {
                    let state = next.notifications.channel_mut(channel);
                    state.last_attempt = Some(now);
                    state.last_result = Some(Delivery::failed());
                }
                self.commit(&mut s, next)?;
                text.map(|text| {
                    s.notification_busy = true;
                    self.emit();
                    (
                        destination,
                        text,
                        s.data.config.timeout_seconds,
                        s.notification_revision,
                    )
                })
            };
            if let Some((destination, text, timeout, revision)) = job {
                let result = match self.notification_transport(timeout) {
                    Ok(client) => client.send(&destination, &text, &self.cancel).await,
                    Err(_) => Delivery::failed(),
                };
                self.notification_outcome(channel, revision, &result)
                    .await?;
            }
        }
        Ok(())
    }
    fn notification_transport(&self, timeout: u32) -> Result<notifications::Transport> {
        let client = notifications::Transport::new(timeout)?;
        #[cfg(test)]
        let client = {
            let mut client = client;
            client.endpoint = self.notification_endpoint.clone();
            client
        };
        Ok(client)
    }
    pub async fn hub_context(&self) -> Result<(Hub, Zeroizing<String>, u64)> {
        let s = self.state.lock().await;
        if !s.data.config.hub.enabled {
            return Err("Connexion Hub désactivée.".into());
        }
        let key = s.key.clone().ok_or("Clé Hub requise.")?;
        Ok((
            Hub::new(&s.data.config.hub, s.data.config.timeout_seconds)?,
            key,
            s.hub_revision,
        ))
    }
    pub async fn check_hub_revision(&self, revision: u64) -> Result<()> {
        if self.state.lock().await.hub_revision != revision {
            return Err("Configuration Hub modifiée pendant la requête ; résultat ignoré.".into());
        }
        Ok(())
    }
    /// Capture a Complete request's destination atomically with its expected frontend context.
    /// Unlike hub_revision, this guard survives local settings and queue changes.
    pub async fn hub_flow_context(
        &self,
        expected: Option<u64>,
    ) -> Result<(Hub, Zeroizing<String>, u64)> {
        let s = self.state.lock().await;
        if self.cancel.is_cancelled()
            || expected.is_some_and(|revision| revision != s.hub_context_revision)
        {
            return Err("Configuration Hub modifiée pendant la requête ; résultat ignoré.".into());
        }
        if !s.data.config.hub.enabled {
            return Err("Connexion Hub désactivée.".into());
        }
        let key = s.key.clone().ok_or("Clé Hub requise.")?;
        Ok((
            Hub::new(&s.data.config.hub, s.data.config.timeout_seconds)?,
            key,
            s.hub_context_revision,
        ))
    }
    pub async fn check_hub_context_revision(&self, revision: u64) -> Result<()> {
        if self.cancel.is_cancelled() || self.state.lock().await.hub_context_revision != revision {
            return Err("Configuration Hub modifiée pendant la requête ; résultat ignoré.".into());
        }
        Ok(())
    }
    fn supported_duration(observation: &Observation, accepts_unknown_duration: bool) -> bool {
        observation
            .windows
            .iter()
            .all(|window| window.window_minutes.is_some())
            || accepts_unknown_duration
                && matches!(
                    observation.provider.as_str(),
                    "claude" | "antigravity" | "grok"
                )
    }
    pub async fn hub_cycle(&self, manual: bool) -> Result<()> {
        self.hub_cycle_for_context(manual, None).await
    }
    pub async fn hub_cycle_for_context(&self, manual: bool, expected: Option<u64>) -> Result<()> {
        let (config, key, timeout, revision, queue) = {
            let mut s = self.state.lock().await;
            if expected.is_some_and(|revision| revision != s.hub_context_revision)
                || self.cancel.is_cancelled()
            {
                return Err(
                    "Configuration Hub modifiée pendant la requête ; résultat ignoré.".into(),
                );
            }
            if s.read_only || s.hub_busy {
                return Err("Hub occupé ou stockage en lecture seule.".into());
            }
            if !s.data.config.hub.enabled {
                return Err("Connexion Hub désactivée.".into());
            }
            let key = s.key.clone().ok_or("Clé Hub requise.")?;
            s.hub_busy = true;
            s.last_hub_attempt = Some(Utc::now());
            self.emit();
            let queue = if s.data.config.hub.sync_enabled {
                s.data
                    .pending
                    .iter()
                    .filter(|p| !p.blocked && p.next_attempt <= Utc::now())
                    .cloned()
                    .collect::<Vec<_>>()
            } else {
                vec![]
            };
            (
                s.data.config.hub.clone(),
                key,
                s.data.config.timeout_seconds,
                s.hub_revision,
                queue,
            )
        };
        let client = Hub::new(&config, timeout);
        let mut read_result = match &client {
            Ok(c) => c.read(&key, &self.cancel).await,
            Err(e) => Err(e.clone()),
        };
        let initial_read_failed = read_result.is_err();
        let mut outcomes = vec![];
        if let Ok(remote) = &read_result
            && let Ok(client) = &client
        {
            for pending in queue
                .into_iter()
                .filter(|p| {
                    Self::supported_duration(
                        &p.observation,
                        remote.accepts_unknown_duration == Some(true),
                    )
                })
                .take(10)
            {
                // Stop before sending to settings that have been disabled/replaced mid-flight.
                if self.cancel.is_cancelled() || self.state.lock().await.hub_revision != revision {
                    break;
                }
                let result = client.post(&key, &pending.observation, &self.cancel).await;
                let failed = result.is_err();
                outcomes.push((pending.observation.id, result));
                if failed {
                    break;
                }
            }
            if !outcomes.is_empty() {
                read_result = client.read(&key, &self.cancel).await;
            }
        }
        let mut s = self.state.lock().await;
        s.hub_busy = false;
        if s.hub_revision != revision || self.cancel.is_cancelled() {
            self.emit();
            return Ok(());
        }
        let mut next = s.data.clone();
        let mut read_error = read_result.as_ref().err().cloned();
        let unknown_duration_support = read_result
            .as_ref()
            .ok()
            .and_then(|remote| remote.accepts_unknown_duration);
        for (id, result) in outcomes {
            if let Some(index) = next.pending.iter().position(|p| p.observation.id == id) {
                match result {
                    Ok(_) => {
                        next.pending.remove(index);
                    }
                    Err(error) => {
                        let p = &mut next.pending[index];
                        // A downgrade between the capability check and POST may reject an
                        // otherwise compatible receipt. Defer if the follow-up read has not
                        // confirmed support, including when that read failed.
                        if unknown_duration_support != Some(true)
                            && error.starts_with("Hub 400 ")
                            && !Self::supported_duration(&p.observation, false)
                        {
                            p.error = Some(if unknown_duration_support == Some(false) {
                                UNKNOWN_DURATION_SYNC_WAIT.into()
                            } else {
                                error
                            });
                            continue;
                        }
                        p.attempts = (p.attempts + 1).min(5);
                        p.blocked = error.contains("409")
                            || error.contains("400")
                            || error.contains("404")
                            || error.contains("4xx")
                            || error.contains("401")
                            || error.contains("redirection")
                            || error.contains("Observation locale invalide")
                            || error.contains("observation non acceptée");
                        p.next_attempt = Utc::now()
                            + chrono::Duration::seconds((30_i64 * 2_i64.pow(p.attempts)).min(900));
                        p.error = Some(error.clone());
                        read_error = Some(error);
                    }
                }
            }
        }
        if config.sync_enabled
            && let Ok(remote) = &read_result
        {
            for pending in next.pending.iter_mut().filter(|p| !p.blocked) {
                if !Self::supported_duration(
                    &pending.observation,
                    remote.accepts_unknown_duration == Some(true),
                ) {
                    pending.error = Some(UNKNOWN_DURATION_SYNC_WAIT.into());
                } else if pending.error.as_deref() == Some(UNKNOWN_DURATION_SYNC_WAIT) {
                    pending.error = None;
                }
            }
        }
        // A failed GET did not send anything: keep the POST attempt budget intact.
        if initial_read_failed
            && config.sync_enabled
            && let Err(error) = &read_result
        {
            for p in next
                .pending
                .iter_mut()
                .filter(|p| !p.blocked && p.next_attempt <= Utc::now())
                .take(10)
            {
                p.blocked = error.contains("401")
                    || error.contains("400")
                    || error.contains("404")
                    || error.contains("409")
                    || error.contains("redirection")
                    || error.contains("4xx");
                p.next_attempt = Utc::now() + chrono::Duration::seconds(60);
                p.error = Some(error.clone());
            }
        }
        self.commit(&mut s, next)?;
        match read_result {
            Ok(remote) => s.remote = remote,
            Err(e) => s.remote.error = Some(e),
        }
        self.emit();
        if manual && let Some(e) = read_error {
            return Err(e);
        }
        Ok(())
    }
    pub async fn run(self: Arc<Self>) {
        let mut timer = tokio::time::interval(Duration::from_secs(5));
        loop {
            tokio::select! { _ = self.cancel.cancelled() => break, _ = timer.tick() => () }
            let (due, hub_due) = {
                let s = self.state.lock().await;
                if s.read_only {
                    continue;
                }
                let now = Utc::now();
                let interval = chrono::Duration::minutes(i64::from(s.data.config.interval_minutes));
                let due = s
                    .data
                    .config
                    .sources
                    .iter()
                    .filter(|source| {
                        source.enabled
                            && !s.collecting.contains(&source.id)
                            && s.data
                                .records
                                .iter()
                                .find(|r| r.source_id == source.id)
                                .and_then(|r| r.last_attempt)
                                .is_none_or(|at| now - at >= interval)
                    })
                    .map(|source| source.id.clone())
                    .collect::<Vec<_>>();
                let hub_due = s.data.config.hub.enabled
                    && s.key.is_some()
                    && !s.hub_busy
                    && s.last_hub_attempt
                        .is_none_or(|at| now - at >= chrono::Duration::seconds(HUB_POLL_SECONDS));
                (due, hub_due)
            };
            for source in due {
                let runtime = self.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = runtime.refresh(&source).await;
                });
            }
            if hub_due {
                let runtime = self.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = runtime.hub_cycle(false).await;
                });
            }
        }
    }
}
/// Labels are compared case-insensitively so "Codex" and "codex" cannot pass as two accounts.
fn same_label(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}
pub fn preview_import(text: &str) -> Result<Config> {
    if text.len() > 128 * 1024 {
        return Err("Configuration importée trop volumineuse (128 Kio maximum).".into());
    }
    let config: Config = serde_json::from_str(text).map_err(|_| {
        "JSON de configuration invalide, inconnu ou contenant des champs non autorisés.".to_string()
    })?;
    config.validate()?;
    Ok(config)
}
