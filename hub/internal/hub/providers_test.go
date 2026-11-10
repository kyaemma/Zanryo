package hub

import (
	"context"
	"encoding/json"
	"os"
	"path/filepath"
	"runtime"
	"testing"
	"time"
)

func TestProviderIsolationAndFailedRefresh(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("shell fixture requires Unix")
	}
	dir := t.TempDir()
	s, err := OpenStore(filepath.Join(dir, "hub.db"))
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	a, keyA := newKey(t, s)
	b, keyB := newKey(t, s)
	bin := filepath.Join(dir, "fake-grok")
	script := `#!/bin/sh
while IFS= read -r line; do
 case "$line" in
 *initialize*) printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{}}';;
 *'"id":2'*) printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"methodId":"cached_token","principalId":"test-user"}}';;
 *'"id":3'*) if [ -f "$GROK_HOME/fail" ]; then printf '%s\n' '{"jsonrpc":"2.0","id":3,"error":{"code":-32000}}'; else printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"config":{"creditUsagePercent":25,"isUnifiedBillingUser":true}}}'; fi;;
 *'"id":4'*) printf '%s\n' '{"jsonrpc":"2.0","id":4,"result":{"methodId":"cached_token","principalId":"test-user"}}';;
 esac
done
`
	if err = os.WriteFile(bin, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	c := Config{ProviderDataDir: filepath.Join(dir, "profiles"), GrokBinary: bin, Timeout: time.Second, Interval: time.Hour, Retention: 24 * time.Hour}
	svc := &Service{C: c, Store: s}
	create := handlerCall(svc.Handler(), "POST", "/v1/provider-sources", keyA, map[string]string{"id": "source-a", "label": "Grok", "provider": "grok"})
	if create.Code != 201 {
		t.Fatalf("create: %d %s", create.Code, create.Body.String())
	}
	var view providerSource
	if err := json.Unmarshal(create.Body.Bytes(), &view); err != nil || view.Enabled || view.LoginCommand == "" {
		t.Fatalf("unexpected initial state: %+v %v", view, err)
	}
	if w := handlerCall(svc.Handler(), "GET", "/v1/provider-sources/source-a", keyB, nil); w.Code != 404 {
		t.Fatalf("cross-space status %d", w.Code)
	}
	if w := handlerCall(svc.Handler(), "GET", "/v1/provider-sources/source-a", "invalid", nil); w.Code != 401 {
		t.Fatalf("unauthorized status %d", w.Code)
	}
	x, err := s.providerSource(a, "source-a")
	if err != nil {
		t.Fatal(err)
	}
	home, err := providerHome(c, x)
	if err != nil {
		t.Fatal(err)
	}
	info, err := os.Stat(home)
	if err != nil || info.Mode().Perm() != 0700 {
		t.Fatalf("profile permissions %v %v", info, err)
	}
	if rows, err := s.Latest(a, "source-a", time.Hour); err != nil || len(rows) != 0 {
		t.Fatalf("source collected before test: %v %v", rows, err)
	}
	if err = svc.collectProvider(context.Background(), x); err != nil {
		t.Fatal(err)
	}
	x, err = s.providerSource(a, "source-a")
	if err != nil || !x.Enabled {
		t.Fatalf("not enabled: %+v %v", x, err)
	}
	rows, err := s.Latest(a, "source-a", time.Hour)
	if err != nil || len(rows) != 1 || rows[0].Used != 25 {
		t.Fatalf("quota: %v %v", rows, err)
	}
	if rows[0].WindowMinutes != 0 {
		t.Fatalf("unknown duration was invented: %d", rows[0].WindowMinutes)
	}
	w := handlerCall(svc.Handler(), "GET", "/v1/latest", keyA, nil)
	var payload []map[string]any
	if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &payload) != nil || len(payload) != 1 {
		t.Fatalf("latest: %d %s", w.Code, w.Body.String())
	}
	if _, present := payload[0]["window_minutes"]; present {
		t.Fatal("unknown duration serialized as a known duration")
	}
	unlock, err := lockProviderManagement(home)
	if err != nil {
		t.Fatal(err)
	}
	busy := handlerCall(svc.Handler(), "POST", "/v1/provider-sources/source-a/test", keyA, nil)
	unlock()
	if busy.Code != 409 {
		t.Fatalf("busy test: %d", busy.Code)
	}
	rows, err = s.Latest(a, "source-a", time.Hour)
	if err != nil || len(rows) != 1 || rows[0].Status != "ok" {
		t.Fatalf("busy test damaged valid observation: %v %v", rows, err)
	}
	if err = os.WriteFile(filepath.Join(home, "fail"), []byte("fail"), 0600); err != nil {
		t.Fatal(err)
	}
	if err = svc.collectProvider(context.Background(), x); err == nil {
		t.Fatal("failed auth accepted")
	}
	rows, err = s.Latest(a, "source-a", time.Hour)
	if err != nil || len(rows) != 1 || rows[0].Used != 25 || rows[0].Status != "stale" {
		t.Fatalf("last observation lost: %v %v", rows, err)
	}
	if rows, err = s.Latest(b, "", time.Hour); err != nil || len(rows) != 0 {
		t.Fatalf("data leaked between spaces: %v %v", rows, err)
	}
}

func TestClaudeLegacyAndManagedClaimsCannotDuplicateAccount(t *testing.T) {
	for _, legacyFirst := range []bool{true, false} {
		t.Run(map[bool]string{true: "legacy-first", false: "managed-first"}[legacyFirst], func(t *testing.T) {
			dir := t.TempDir()
			store, err := OpenStore(filepath.Join(dir, "hub.db"))
			if err != nil {
				t.Fatal(err)
			}
			defer store.Close()
			space, _ := newKey(t, store)
			config := Config{ProviderDataDir: filepath.Join(dir, "profiles"), ClaudeBinary: "/missing/claude", ClaudeSpace: space, ClaudeSource: "legacy", ClaudeLabel: "Legacy", ClaudeEnabled: true}
			svc := &Service{C: config, Store: store}
			managed, err := store.createProvider(config, space, "managed", "Managed", "claude")
			if err != nil {
				t.Fatal(err)
			}
			if err = store.Failure(space, "legacy", "Legacy", "claude", "hub", "fixture"); err != nil {
				t.Fatal(err)
			}
			legacyIdentity := `["fixture@example.invalid","fixture-org"]`
			managedIdentity := `["claude","fixture@example.invalid","fixture-org"]`
			oldAlias, err := store.IdentityAlias(space, legacyIdentity)
			if err != nil {
				t.Fatal(err)
			}
			newAlias, err := store.IdentityAlias(space, managedIdentity)
			if err != nil {
				t.Fatal(err)
			}
			if legacyFirst {
				if err = svc.pinLegacyClaudeIdentity(legacyIdentity, oldAlias); err != nil {
					t.Fatal(err)
				}
				if err = svc.pinProviderIdentity(managed, managedIdentity, newAlias); err == nil {
					t.Fatal("managed duplicate accepted")
				}
			} else {
				if err = svc.pinProviderIdentity(managed, managedIdentity, newAlias); err != nil {
					t.Fatal(err)
				}
				if err = svc.pinLegacyClaudeIdentity(legacyIdentity, oldAlias); err == nil {
					t.Fatal("legacy duplicate accepted")
				}
			}
			svc.C.ClaudeSource = managed.ID
			if err = svc.collectProvider(context.Background(), managed); err == nil {
				t.Fatal("source ID collision accepted")
			}
			svc.pollClaude(context.Background())
			fresh, err := store.providerSource(space, managed.ID)
			if err != nil || fresh.Error != "source conflicts with managed collector" {
				t.Fatalf("legacy collision guard: %+v %v", fresh, err)
			}
		})
	}
}

func TestProviderPersistence(t *testing.T) {
	dir := t.TempDir()
	db := filepath.Join(dir, "hub.db")
	s, err := OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	space, _ := newKey(t, s)
	c := Config{ProviderDataDir: filepath.Join(dir, "profiles"), GrokBinary: "/fake/grok"}
	before, err := s.createProvider(c, space, "grok", "Grok", "grok")
	if err != nil {
		t.Fatal(err)
	}
	if err = s.Close(); err != nil {
		t.Fatal(err)
	}
	s, err = OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	after, err := s.providerSource(space, "grok")
	if err != nil || after.Enabled || after.homeID != before.homeID {
		t.Fatalf("source not preserved: %+v %v", after, err)
	}
	if _, err = providerHome(c, after); err != nil {
		t.Fatal(err)
	}
	home := filepath.Join(c.ProviderDataDir, after.homeID)
	if err = os.Chmod(home, 0755); err != nil {
		t.Fatal(err)
	}
	if _, err = providerHome(c, after); err == nil {
		t.Fatal("insecure profile accepted")
	}
}

func TestProviderMigrationPreservesObservations(t *testing.T) {
	db := filepath.Join(t.TempDir(), "hub.db")
	s, err := OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	space, key := newKey(t, s)
	svc := &Service{C: Config{Interval: time.Minute, Retention: 24 * time.Hour}, Store: s}
	if w := handlerCall(svc.Handler(), "POST", "/v1/observations", key, input("old-event", "old-source", "codex", time.Now().UTC(), 34)); w.Code != 200 {
		t.Fatalf("seed: %d", w.Code)
	}
	if _, err = s.db.Exec("DROP TABLE managed_source_settings; DROP TABLE managed_providers; PRAGMA user_version=8"); err != nil {
		t.Fatal(err)
	}
	if err = s.Close(); err != nil {
		t.Fatal(err)
	}
	s, err = OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	rows, err := s.Latest(space, "old-source", time.Hour)
	if err != nil || len(rows) != 1 || rows[0].Used != 34 {
		t.Fatalf("migration lost observation: %v %v", rows, err)
	}
	var version int
	if err = s.db.QueryRow("PRAGMA user_version").Scan(&version); err != nil || version != 10 {
		t.Fatalf("migration version %d: %v", version, err)
	}
}

func TestProviderIngestUnknownDuration(t *testing.T) {
	s := newStore(t)
	_, key := newKey(t, s)
	svc := &Service{C: Config{Interval: time.Minute, Retention: 24 * time.Hour}, Store: s}
	body := map[string]any{"id": "event", "source_id": "grok", "label": "Grok", "provider": "grok", "observed_at": time.Now().UTC(), "windows": []any{map[string]any{"bucket": "grok_shared", "window": "weekly", "kind": "subscription", "window_minutes": nil, "used_percent": 25}}}
	if w := handlerCall(svc.Handler(), "POST", "/v1/observations", key, body); w.Code != 200 {
		t.Fatalf("ingestion: %d %s", w.Code, w.Body.String())
	}
	w := handlerCall(svc.Handler(), "GET", "/v1/latest", key, nil)
	var payload []map[string]any
	if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &payload) != nil || len(payload) != 1 {
		t.Fatalf("latest: %d %s", w.Code, w.Body.String())
	}
	if _, ok := payload[0]["window_minutes"]; ok {
		t.Fatal("missing duration was serialized as a number")
	}
	if payload[0]["used"] != float64(25) || payload[0]["origin"] != "client" {
		t.Fatalf("incorrect observation: %v", payload[0])
	}
}
