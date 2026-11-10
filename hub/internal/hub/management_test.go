package hub

import (
	"context"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func TestManagedControlsPreserveHistoryAndSchedule(t *testing.T) {
	dir := t.TempDir()
	store, err := OpenStore(filepath.Join(dir, "hub.db"))
	if err != nil {
		t.Fatal(err)
	}
	defer store.Close()
	space, key := newKey(t, store)
	_, other := newKey(t, store)
	binary := filepath.Join(dir, "grok")
	script := `#!/bin/sh
echo call >> "$GROK_HOME/calls"
while IFS= read -r line; do
case "$line" in
*initialize*) echo '{"jsonrpc":"2.0","id":1,"result":{}}';;
*'"id":2'*) echo '{"jsonrpc":"2.0","id":2,"result":{"methodId":"cached_token","principalId":"fixture"}}';;
*'"id":3'*) echo '{"jsonrpc":"2.0","id":3,"result":{"config":{"creditUsagePercent":75}}}';;
*'"id":4'*) echo '{"jsonrpc":"2.0","id":4,"result":{"methodId":"cached_token","principalId":"fixture"}}';;
esac
done
`
	if err = os.WriteFile(binary, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	c := Config{ProviderDataDir: filepath.Join(dir, "profiles"), GrokBinary: binary, Interval: 15 * time.Minute, Timeout: time.Second, Retention: 24 * time.Hour}
	svc := &Service{C: c, Store: store}
	x, err := store.createProvider(c, space, "grok", "Grok", "grok")
	if err != nil {
		t.Fatal(err)
	}
	call := func(method, path string, body any) int {
		return handlerCall(svc.Handler(), method, path, key, body).Code
	}
	path := "/v1/managed-sources/grok"
	if got := call("PATCH", path, map[string]any{"enabled": true}); got != 409 {
		t.Fatalf("unverified source enabled: %d", got)
	}
	if got := handlerCall(svc.Handler(), "GET", path, other, nil).Code; got != 404 {
		t.Fatalf("space leaked: %d", got)
	}
	if got := handlerCall(svc.Handler(), "GET", path, "invalid", nil).Code; got != 401 {
		t.Fatalf("unauthorized: %d", got)
	}
	for _, body := range []map[string]any{{"interval_minutes": 0}, {"interval_minutes": 4}, {"interval_minutes": 1441}, {"binary": "/bad"}} {
		if got := call("PATCH", path, body); got != 400 {
			t.Fatalf("invalid settings: %d", got)
		}
	}
	initial, err := svc.managedDetail(space, x.ID)
	if err != nil || initial.Ready || initial.Enabled || initial.Paused {
		t.Fatalf("unexpected initial state: %+v %v", initial, err)
	}
	if got := call("PATCH", path, map[string]any{"enabled": false}); got != 200 {
		t.Fatalf("pause before first read: %d", got)
	}
	w := handlerCall(svc.Handler(), "GET", path, key, nil)
	var paused managedDetail
	if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &paused) != nil || !paused.Paused || paused.Ready || paused.Enabled {
		t.Fatalf("pause state before first read: %d %s", w.Code, w.Body.String())
	}
	if got := call("POST", path+"/test", nil); got != 200 {
		t.Fatalf("quota test: %d", got)
	}
	d, err := svc.managedDetail(space, x.ID)
	if err != nil || d.Enabled || !d.Ready || !d.Paused {
		t.Fatalf("manual test changed pause: %+v %v", d, err)
	}
	if got := call("PATCH", path, map[string]any{"enabled": true}); got != 200 {
		t.Fatalf("enable after first read: %d", got)
	}
	d, err = svc.managedDetail(space, x.ID)
	if err != nil || !d.Enabled || !d.Ready || d.Paused {
		t.Fatalf("not enabled: %+v %v", d, err)
	}
	if got := call("POST", path+"/test", nil); got != 429 {
		t.Fatalf("test not rate limited: %d", got)
	}
	home, err := providerHome(c, x)
	if err != nil {
		t.Fatal(err)
	}
	count := func() int {
		b, e := os.ReadFile(filepath.Join(home, "calls"))
		if e != nil {
			t.Fatal(e)
		}
		return strings.Count(string(b), "call")
	}
	before := count()
	svc.pollProviders(context.Background())
	if count() != before {
		t.Fatal("collected before interval")
	}
	if got := call("PATCH", path, map[string]any{"enabled": false, "interval_minutes": 60}); got != 200 {
		t.Fatalf("pause: %d", got)
	}
	_, err = store.db.Exec("UPDATE sources SET last_attempt=? WHERE space=? AND id=?", stamp(time.Now().Add(-2*time.Hour)), space, x.ID)
	if err != nil {
		t.Fatal(err)
	}
	svc.pollProviders(context.Background())
	if count() != before {
		t.Fatal("paused source collected")
	}
	history, err := store.History(space, x.ID, 100)
	if err != nil || len(history) != 1 {
		t.Fatalf("pause erased history: %v %v", history, err)
	}
	sources, err := store.Sources(space)
	if err != nil || len(sources) != 1 || sources[0].Enabled == nil || *sources[0].Enabled {
		t.Fatalf("pause not exposed: %+v %v", sources, err)
	}
	if got := call("PATCH", path, map[string]any{"enabled": true}); got != 200 {
		t.Fatalf("resume: %d", got)
	}
	svc.pollProviders(context.Background())
	if count() != before+1 {
		t.Fatal("due source did not resume")
	}
	d, err = svc.managedDetail(space, x.ID)
	if err != nil || d.IntervalMinutes != 60 {
		t.Fatalf("interval lost: %+v %v", d, err)
	}
	history, err = store.History(space, x.ID, 100)
	if err != nil || len(history) != 2 {
		t.Fatalf("history missing: %v %v", history, err)
	}
	var m Measurement
	if err = json.Unmarshal(history[0], &m); err != nil {
		t.Fatal(err)
	}
	m.CollectedAt = time.Now().Add(-35 * time.Minute).UTC()
	data, _ := json.Marshal(m)
	_, err = store.db.Exec("UPDATE measurements SET data=? WHERE space=? AND source=?", string(data), space, x.ID)
	if err != nil {
		t.Fatal(err)
	}
	_, err = store.db.Exec("UPDATE sources SET last_observed=? WHERE space=? AND id=?", stamp(m.CollectedAt), space, x.ID)
	if err != nil {
		t.Fatal(err)
	}
	latest, err := store.Latest(space, x.ID, 30*time.Minute)
	if err != nil || len(latest) != 1 || latest[0].Status != "ok" {
		t.Fatalf("custom cadence ignored: %v %v", latest, err)
	}
}

func TestManagedSettingsMigrationPreservesV9(t *testing.T) {
	dir := t.TempDir()
	path := filepath.Join(dir, "hub.db")
	store, err := OpenStore(path)
	if err != nil {
		t.Fatal(err)
	}
	space, _ := newKey(t, store)
	c := Config{ProviderDataDir: filepath.Join(dir, "profiles"), GrokBinary: "grok", Interval: 15 * time.Minute}
	_, err = store.createProvider(c, space, "source", "Source", "grok")
	if err != nil {
		t.Fatal(err)
	}
	_, err = store.db.Exec("DROP TABLE managed_source_settings; PRAGMA user_version=9")
	if err != nil {
		t.Fatal(err)
	}
	store.Close()
	store, err = OpenStore(path)
	if err != nil {
		t.Fatal(err)
	}
	defer store.Close()
	var version int
	if err = store.db.QueryRow("PRAGMA user_version").Scan(&version); err != nil || version != 10 {
		t.Fatalf("migration: %d %v", version, err)
	}
	if _, err = store.providerSource(space, "source"); err != nil {
		t.Fatal(err)
	}
	if !store.collectionEnabled(space, "source") {
		t.Fatal("legacy default changed")
	}
}
