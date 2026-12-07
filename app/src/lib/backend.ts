import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

/** All dates are RFC3339 UTC strings. Missing percentages never become zero. */
export type ProviderId = 'codex' | 'claude' | 'antigravity' | 'grok';
export interface ExportedFile { name: string; path: string; folder: string }
export interface ProviderInstallation { provider: ProviderId; status: 'absent' | 'ready' | 'installing' | 'failed' | 'unsupported'; version?: string; installable: boolean; error_code?: string }
export interface ProviderLogin { state: 'idle' | 'starting' | 'pending' | 'awaiting_code' | 'finalizing' | 'succeeded' | 'expired' | 'failed' | 'cancelling' | 'cancelled' | 'unsupported'; flow?: 'device' | 'browser' | 'code'; verification_url?: string; user_code?: string; expires_at?: string; error_code?: string }
export interface ManagedDetail { id: string; label: string; provider: ProviderId; enabled: boolean; ready: boolean; paused?: boolean; interval_minutes: number; last_observed?: string; last_attempt?: string; error?: string }
export interface Source {
  provider?: ProviderId;
  profile_dir?: string | null;
  hub_source_id?: string | null;
  id: string;
  label: string;
  enabled: boolean;
  binary: string;
  codex_home: string | null;
}
export interface HubConfig {
  url: string;
  enabled: boolean;
  sync_enabled: boolean;
  allow_insecure_local: boolean;
}
export interface Config {
  version: 1;
  interval_minutes: number;
  timeout_seconds: number;
  sources: Source[];
  hub: HubConfig;
}
export type ConfigChange =
  | ({ kind: 'collection' } & Partial<Pick<Config, 'interval_minutes' | 'timeout_seconds'>>)
  | ({ kind: 'hub' } & Partial<HubConfig>)
  | { kind: 'add_source'; source: Source; hub_context_revision?: number }
  | { kind: 'remove_source'; id: string }
  | { kind: 'source_enabled'; id: string; enabled: boolean }
  | { kind: 'source_profile'; id: string; binary?: string; profile?: string }
  | { kind: 'source_link'; id: string; hub_source_id: string | null; hub_context_revision: number };
export interface QuotaWindow {
  bucket: string;
  window: string;
  kind: 'subscription';
  window_minutes?: number | null;
  used_percent: number;
  resets_at?: string;
}
export interface Observation {
  id: string;
  /** Pseudonymous identity; identity_kind distinguishes account, CLI cache and profile path. */
  source_id: string;
  label: string;
  provider: ProviderId;
  observed_at: string;
  windows: QuotaWindow[];
  provenance?: string;
  identity_kind?: 'account' | 'cli_cache' | 'profile';
}
export type Freshness = 'missing' | 'fresh' | 'stale';
export interface SourceView {
  source: Source;
  latest: Observation | null;
  last_attempt: string | null;
  error: string | null;
  freshness: Freshness;
  collecting: boolean;
  identity: string | null;
}
export interface RemoteSource {
  enabled?: boolean;
  id: string;
  label: string;
  provider: string;
  origin: string;
  last_observed: string | null;
  last_attempt: string | null;
  error: string | null;
}
export interface RemoteWindow {
  source: string;
  account: string | null;
  provider: string;
  origin: string;
  kind: string;
  bucket: string;
  window: string;
  window_minutes?: number | null;
  used: number;
  remaining: number;
  resets_at: string | null;
  collected_at: string;
  status: 'ok' | 'stale';
  provenance: string;
  error: string | null;
}
export interface Remote {
  sources: RemoteSource[];
  latest: RemoteWindow[];
  checked_at: string | null;
  error: string | null;
}
/** Comportement des fenêtres. `tray_available` n’est vrai que si l’icône de la zone de notification existe réellement. */
export interface UiState {
  /** Fermer la fenêtre principale la masque dans la zone de notification au lieu de quitter. */
  close_to_tray: boolean;
  /** L’information « Zanryo continue en arrière-plan » a déjà été donnée. */
  close_notice_seen: boolean;
  tray_available: boolean;
  /** Mini-fenêtre personnalisée (Windows) ; ailleurs, le menu de l’icône est la seule entrée. */
  tray_popover: boolean;
}
/** Nom d’affichage local d’une source du Hub, limité à la destination Hub courante. Le Hub n’est pas renommé. */
export interface HubAlias { source_id: string; label: string }
export interface Snapshot {
  snapshot_revision: number;
  config: Config;
  sources: SourceView[];
  history_count: number;
  pending_count: number;
  blocked_count: number;
  sync_error: string | null;
  remote: Remote;
  hub_aliases: HubAlias[];
  ui: UiState;
  hub_busy: boolean;
  has_hub_key: boolean;
  key_persisted: boolean;
  secret_warning: string | null;
  storage_error: string | null;
  read_only: boolean;
  hub_revision: number;
  hub_context_revision: number;
  notifications: NotificationSettings;
}

/** Une fenêtre mesurée à un instant, issue de l’historique local ou de `/v1/history` du Hub. `used` est un pourcentage. */
export interface HistoryPoint {
  source: string;
  account?: string | null;
  provider: string;
  origin: string;
  kind: string;
  bucket: string;
  window: string;
  window_minutes?: number | null;
  used: number;
  resets_at?: string | null;
  collected_at: string;
}
/** Points triés du plus ancien au plus récent. `truncated` : des mesures plus anciennes existent mais ne sont pas disponibles. */
export interface History {
  points: HistoryPoint[];
  limit: number;
  truncated: boolean;
  fetched_at: string;
}

/** Hub-managed sources are separate from Desktop local sources. */
export interface HubCodexSource { id: string; label: string; provider: 'codex'; origin: 'hub' }
export type HubLoginPhase = 'idle' | 'starting' | 'pending' | 'cancelling' | 'cancelled' | 'finalizing' | 'succeeded' | 'expired' | 'failed';
/** Device instructions are transient: do not persist or log them. idle does not imply disconnection. */
export interface HubLoginState { state: HubLoginPhase; verification_url?: string; user_code?: string; expires_at?: string; error?: string }
export interface HubCodexSourceDetail extends HubCodexSource { login: HubLoginState }
export interface HubAlertSettings { source: 'none' | 'environment' | 'space'; threshold: number; discord_configured: boolean; telegram_configured: boolean; discord_format?: 'text' | 'image'; source_rules_supported?: boolean; activity_supported?: boolean }
/** Omit to leave unchanged; null disables. Existing destination secrets are never returned. */
export interface HubAlertPatch { threshold?: number; discord_format?: 'text' | 'image'; discord_webhook?: string | null; telegram?: { token: string; chat_id: string } | null }
export interface SourceAlertRule { source_id: string; enabled: boolean; threshold: number }
export type ActivityKind = 'threshold' | 'exhausted' | 'recovery' | 'collection_failed' | 'collection_restored';
export interface ActivityEvent { id: string; source_id: string; account: string | null; at: string; kind: ActivityKind; bucket: string | null; window: string | null; minutes: number | null; used: number | null; threshold: number | null }
export interface Activity { started_at: string | null; events: ActivityEvent[] }

export type NotificationChannel = 'discord' | 'telegram';
export interface Delivery { status: 'sent' | 'failed' | 'rate_limited' | 'unavailable' | 'not_configured'; message: string; retry_after: number | null }
export interface NotificationDestination {
  configured: boolean;
  persisted: boolean;
  warning: string | null;
  next_test_at: string | null;
  cooldown_until: string | null;
  last_attempt: string | null;
  last_result: Delivery | null;
}
export interface NotificationSettings {
  source_rules?: SourceAlertRule[];
  enabled: boolean;
  threshold: number;
  recovery: boolean;
  busy: boolean;
  discord: NotificationDestination;
  telegram: NotificationDestination;
}
export type LocalNotificationPatch = Partial<Pick<NotificationSettings, 'enabled' | 'threshold' | 'recovery'>>;
export interface NotificationInput { channel: NotificationChannel; webhook?: string; token?: string; chat_id?: string; remember: boolean }

/** Errors reject with a sanitized French string; refresh errors also appear on SourceView. */
export interface ProviderCapability { provider: ProviderId; available: boolean; setup: 'terminal' }
export interface HubProviderSource { id: string; label: string; provider: ProviderId; enabled: boolean; login_command: string; error?: string | null }
export const backend = {
  hubInstallations: (contextRevision?: number) => invoke<ProviderInstallation[]>('get_hub_installations', { contextRevision }),
  installHubProvider: (provider: ProviderId, contextRevision?: number) => invoke<ProviderInstallation>('install_hub_provider', { provider, contextRevision }),
  providerLogin: (id: string, provider: ProviderId, action: 'get' | 'start' | 'cancel' | 'complete' = 'get', code?: string, contextRevision?: number) => invoke<ProviderLogin>('hub_provider_login', { id, provider, action, code, contextRevision }),
  managedSource: (id: string, action: 'get' | 'save' | 'test' = 'get', enabled?: boolean, interval?: number, contextRevision?: number) => invoke<ManagedDetail>('hub_managed_source', { id, action, enabled, interval, contextRevision }),
  openProviderLogin: (id: string, provider: ProviderId, contextRevision?: number) => invoke<void>('open_provider_login', { id, provider, contextRevision }),
  providerAvailability: (source: Source) => invoke<{ available: boolean; message: string }>('provider_availability', { source }),
  hubProviderCapabilities: () => invoke<ProviderCapability[]>('get_hub_provider_capabilities'),
  createHubProviderSource: (id: string, label: string, provider: ProviderId, contextRevision?: number) => invoke<HubProviderSource>('create_hub_provider_source', { id, label, provider, contextRevision }),
  hubProviderSource: (id: string, test = false) => invoke<HubProviderSource>('get_hub_provider_source', { id, test }),
  snapshot: () => invoke<Snapshot>('get_snapshot'),
  changeConfig: (change: ConfigChange, snapshotRevision: number) => invoke<Snapshot>('save_config', { change, snapshotRevision }),
  refresh: (sourceId: string) => invoke<Snapshot>('refresh_source', { sourceId }),
  /** Renomme une source locale sans toucher à son identité, son historique ni sa collecte. */
  renameSource: (sourceId: string, label: string) => invoke<Snapshot>('rename_source', { sourceId, label }),
  /** Alias d’affichage local d’une source du Hub ; `null` rétablit le libellé du Hub. */
  setHubAlias: (sourceId: string, label: string | null) => invoke<Snapshot>('set_hub_alias', { sourceId, label }),
  /** Lecture seule de l’historique conservé pour une source locale (identité vérifiée, 30 jours / 1 000 mesures). */
  localHistory: (sourceId: string) => invoke<History>('get_local_history', { sourceId }),
  /** Lecture seule de `/v1/history` pour une source du Hub (500 fenêtres au plus, sans pagination). */
  hubHistory: (sourceId: string) => invoke<History>('get_hub_history', { sourceId }),
  setHubKey: (key: string, remember: boolean) => invoke<Snapshot>('set_hub_key', { key, remember }),
  testHub: (contextRevision?: number) => invoke<Snapshot>('test_hub', { contextRevision }),
  clearPending: () => invoke<Snapshot>('clear_pending'),
  exportConfig: () => invoke<string>('export_config'),
  /** Écrit l’export dans Téléchargements et dit où. */
  exportConfigFile: () => invoke<ExportedFile>('export_config_file'),
  revealExport: (path: string) => invoke<void>('reveal_export', { path }),
  previewImport: (text: string) => invoke<Config>('preview_import', { text }),
  importConfig: (text: string, confirmed: boolean) => invoke<Snapshot>('import_config', { text, confirmed }),
  createHubCodexSource: (id: string, label: string, contextRevision?: number) => invoke<HubCodexSource>('create_hub_codex_source', { id, label, contextRevision }),
  getHubCodexSource: (id: string) => invoke<HubCodexSourceDetail>('get_hub_codex_source', { id }),
  startHubCodexLogin: (id: string, contextRevision?: number) => invoke<HubLoginState>('start_hub_codex_login', { id, contextRevision }),
  getHubCodexLogin: (id: string, contextRevision?: number) => invoke<HubLoginState>('get_hub_codex_login', { id, contextRevision }),
  cancelHubCodexLogin: (id: string, contextRevision?: number) => invoke<HubLoginState>('cancel_hub_codex_login', { id, contextRevision }),
  /** Supprime une source du Hub (historique, réglages, profil d’une source gérée), puis relit le Hub. */
  deleteHubSource: (id: string, contextRevision: number) => invoke<Snapshot>('delete_hub_source', { id, contextRevision }),
  getHubAlertSettings: () => invoke<HubAlertSettings>('get_hub_alert_settings'),
  patchHubAlertSettings: (patch: HubAlertPatch) => invoke<HubAlertSettings>('patch_hub_alert_settings', { patch }),
  /** Explicit test only. No automatic retry, even after a timeout. */
  testHubAlert: (channel: NotificationChannel) => invoke<Delivery>('test_hub_alert', { channel }),
  saveNotifications: (patch: LocalNotificationPatch, snapshotRevision: number) => invoke<Snapshot>('save_notifications', { ...patch, snapshotRevision }),
  setSourceAlertRule: (sourceId: string, rule: SourceAlertRule | null) => invoke<Snapshot>('set_source_alert_rule', { sourceId, rule }),
  localActivity: () => invoke<Activity>('get_local_activity'),
  hubActivity: () => invoke<Activity>('get_hub_activity'),
  hubSourceAlertRules: () => invoke<SourceAlertRule[]>('get_hub_source_alert_rules'),
  setHubSourceAlertRule: (sourceId: string, rule: SourceAlertRule | null) => invoke<SourceAlertRule[]>('set_hub_source_alert_rule', { sourceId, rule }),
  setNotificationDestination: (input: NotificationInput) => invoke<Snapshot>('set_notification_destination', { input }),
  removeNotificationDestination: (channel: NotificationChannel) => invoke<Snapshot>('remove_notification_destination', { channel }),
  testNotification: (channel: NotificationChannel) => invoke<Delivery>('test_notification', { channel }),
  setCloseToTray: (enabled: boolean) => invoke<Snapshot>('set_close_to_tray', { enabled }),
  /** Après l’information unique : retient qu’elle a été donnée puis masque la fenêtre. */
  confirmCloseToTray: () => invoke<Snapshot>('confirm_close_to_tray'),
  /** Arrête réellement Zanryo : collectes annulées, processus enfants terminés. */
  quitApp: () => invoke<void>('quit_app'),
  /** Affiche la fenêtre principale, éventuellement sur une page précise (réglages ou notifications). */
  showMain: (view?: 'settings' | 'notifications') => invoke<void>('show_main', { view: view ?? null }),
  onNavigate: (open: (view: 'settings' | 'notifications') => void): Promise<UnlistenFn> =>
    listen<'settings' | 'notifications'>('zanryo:navigate', (event) => open(event.payload)),
  hideTray: () => invoke<void>('hide_tray'),
  trayReady: () => invoke<void>('tray_ready'),
  trayResize: (height: number) => invoke<void>('tray_resize', { height }),
  /** Fermeture de la fenêtre demandée alors que l’information unique n’a pas encore été donnée. */
  onCloseNotice: (notice: () => void): Promise<UnlistenFn> => listen('zanryo:close-notice', notice),
  onTrayVisible: (changed: (visible: boolean) => void): Promise<UnlistenFn> =>
    listen<boolean>('zanryo:tray-visible', (event) => changed(event.payload)),
  onChange: (reload: () => void): Promise<UnlistenFn> => listen('zanryo:changed', reload),
};
