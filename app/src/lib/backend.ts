import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

/** All dates are RFC3339 UTC strings. Missing percentages never become zero. */
export interface Source {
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
export interface QuotaWindow {
  bucket: string;
  window: string;
  kind: 'subscription';
  window_minutes: number;
  used_percent: number;
  resets_at?: string;
}
export interface Observation {
  id: string;
  /** HMAC alias of a verified real identity, shared by duplicate profiles. */
  source_id: string;
  label: string;
  provider: 'codex';
  observed_at: string;
  windows: QuotaWindow[];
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
  provider: string;
  origin: string;
  kind: string;
  bucket: string;
  window: string;
  window_minutes: number;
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
export interface Snapshot {
  config: Config;
  sources: SourceView[];
  history_count: number;
  pending_count: number;
  blocked_count: number;
  sync_error: string | null;
  remote: Remote;
  hub_busy: boolean;
  has_hub_key: boolean;
  key_persisted: boolean;
  secret_warning: string | null;
  storage_error: string | null;
  read_only: boolean;
}

/** Errors reject with a sanitized French string; refresh errors also appear on SourceView. */
export const backend = {
  snapshot: () => invoke<Snapshot>('get_snapshot'),
  saveConfig: (config: Config) => invoke<Snapshot>('save_config', { config }),
  refresh: (sourceId: string) => invoke<Snapshot>('refresh_source', { sourceId }),
  setHubKey: (key: string, remember: boolean) => invoke<Snapshot>('set_hub_key', { key, remember }),
  testHub: () => invoke<Snapshot>('test_hub'),
  clearPending: () => invoke<Snapshot>('clear_pending'),
  exportConfig: () => invoke<string>('export_config'),
  previewImport: (text: string) => invoke<Config>('preview_import', { text }),
  importConfig: (text: string, confirmed: boolean) => invoke<Snapshot>('import_config', { text, confirmed }),
  onChange: (reload: () => void): Promise<UnlistenFn> => listen('zanryo:changed', reload),
};
