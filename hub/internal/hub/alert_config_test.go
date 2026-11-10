package hub

import (
	"context"
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

// These destinations and tokens are synthetic fixtures; all requests are routed to localhost.
const discordA = "https://discord.com/api/webhooks/100000000000000001/FIXTURE_A"
const discordB = "https://discord.com/api/webhooks/100000000000000002/FIXTURE_B"
const telegramToken = "123456:FIXTURE_TOKEN"
const acceptedAlertJSON = `{"id":"100000000000000003","ok":true}`

func acceptedAlertResponse() *http.Response {
	return &http.Response{StatusCode: 200, Header: make(http.Header), Body: io.NopCloser(strings.NewReader(acceptedAlertJSON))}
}

func fakeAlertServer(t *testing.T) (*http.Client, *sync.Map) {
	t.Helper()
	counts := &sync.Map{}
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		v, _ := counts.LoadOrStore(r.URL.Path, &atomic.Int32{})
		v.(*atomic.Int32).Add(1)
		io.Copy(io.Discard, r.Body)
		w.Write([]byte(acceptedAlertJSON))
	}))
	t.Cleanup(server.Close)
	target, err := url.Parse(server.URL)
	if err != nil {
		t.Fatal(err)
	}
	client := &http.Client{Timeout: time.Second, Transport: transportFunc(func(r *http.Request) (*http.Response, error) {
		clone := r.Clone(r.Context())
		u := *r.URL
		u.Scheme = target.Scheme
		u.Host = target.Host
		clone.URL = &u
		clone.Host = target.Host
		return http.DefaultTransport.RoundTrip(clone)
	})}
	return client, counts
}
func alertCount(m *sync.Map, path string) int32 {
	v, ok := m.Load(path)
	if !ok {
		return 0
	}
	return v.(*atomic.Int32).Load()
}
func alertPatch(t *testing.T, svc *Service, key string, body any) alertView {
	t.Helper()
	w := handlerCall(svc.Handler(), "PATCH", "/v1/alert-settings", key, body)
	if w.Code != 200 {
		t.Fatalf("settings update failed: HTTP %d", w.Code)
	}
	if strings.Contains(w.Body.String(), "FIXTURE_A") || strings.Contains(w.Body.String(), "FIXTURE_B") || strings.Contains(w.Body.String(), telegramToken) || strings.Contains(w.Body.String(), "@chat_fixture") {
		t.Fatal("settings response disclosed destination")
	}
	var v alertView
	if json.Unmarshal(w.Body.Bytes(), &v) != nil {
		t.Fatal("invalid settings response")
	}
	return v
}
func ingestAlert(t *testing.T, svc *Service, key, id string, used float64) {
	t.Helper()
	w := handlerCall(svc.Handler(), "POST", "/v1/observations", key, input(id, "desktop", "codex", time.Now().UTC(), used))
	if w.Code != 200 {
		t.Fatal("ingest failed", w.Code)
	}
}
func TestAlertSettingsIsolationPersistenceAndLegacy(t *testing.T) {
	dir := t.TempDir()
	if err := os.Chmod(dir, 0700); err != nil {
		t.Fatal(err)
	}
	db := filepath.Join(dir, "hub.db")
	s, err := OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	a, ka := newKey(t, s)
	b, kb := newKey(t, s)
	client, counts := fakeAlertServer(t)
	c := Config{DB: db, AlertKeyFile: filepath.Join(dir, "alert.key"), AlertSpace: a, Discord: discordA, Threshold: 80, Interval: time.Hour, Retention: 24 * time.Hour}
	svc := &Service{C: c, Store: s, Client: client}
	w := handlerCall(svc.Handler(), "GET", "/v1/alert-settings", ka, nil)
	var view alertView
	if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &view) != nil || view.Source != "environment" || !view.DiscordConfigured {
		t.Fatal("legacy view")
	}
	if strings.Contains(w.Body.String(), "FIXTURE_A") {
		t.Fatal("legacy secret exposed")
	}
	ingestAlert(t, svc, ka, "a1", 90)
	pathA := "/api/webhooks/100000000000000001/FIXTURE_A"
	pathB := "/api/webhooks/100000000000000002/FIXTURE_B"
	tgPath := "/bot" + telegramToken + "/sendMessage"
	if alertCount(counts, pathA) != 1 {
		t.Fatal("legacy delivery missing")
	}
	view = alertPatch(t, svc, ka, map[string]any{"threshold": 70, "telegram": map[string]string{"token": telegramToken, "chat_id": "@chat_fixture"}})
	if view.Source != "space" || view.Threshold != 70 || !view.DiscordConfigured || !view.TelegramConfigured {
		t.Fatal("settings missing")
	}
	alertPatch(t, svc, kb, map[string]any{"threshold": 95, "discord_webhook": discordB})
	ingestAlert(t, svc, ka, "a2", 90)
	if alertCount(counts, pathA) != 1 || alertCount(counts, tgPath) != 1 {
		t.Fatal("legacy destination duplicated or telegram not delivered")
	}
	ingestAlert(t, svc, kb, "b1", 90)
	if alertCount(counts, pathB) != 0 {
		t.Fatal("wrong space threshold")
	}
	ingestAlert(t, svc, kb, "b2", 98)
	if alertCount(counts, pathB) != 1 {
		t.Fatal("second space did not alert")
	}
	w = handlerCall(svc.Handler(), "GET", "/v1/alert-settings", kb, nil)
	if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &view) != nil || view.Threshold != 95 || view.TelegramConfigured || !view.DiscordConfigured {
		t.Fatal("settings crossed spaces")
	}
	for _, key := range []string{"", "zry_invalid"} {
		if w = handlerCall(svc.Handler(), "GET", "/v1/alert-settings", key, nil); w.Code != 401 {
			t.Fatal("unauthorized settings")
		}
		if w = handlerCall(svc.Handler(), "PATCH", "/v1/alert-settings", key, map[string]any{"threshold": 50}); w.Code != 401 {
			t.Fatal("unauthorized update")
		}
	}
	// Ciphertext and SQLite WAL must not contain fixture secrets.
	for _, suffix := range []string{"", "-wal", "-shm"} {
		data, e := os.ReadFile(db + suffix)
		if e != nil && os.IsNotExist(e) {
			continue
		}
		if e != nil {
			t.Fatal(e)
		}
		for _, secret := range []string{discordA, discordB, telegramToken, "@chat_fixture"} {
			if strings.Contains(string(data), secret) {
				t.Fatal("plaintext destination in database files")
			}
		}
	}
	info, err := os.Stat(c.AlertKeyFile)
	if err != nil || info.Mode().Perm() != 0600 {
		t.Fatal("key permissions", err)
	}
	s.Close()
	s, err = OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	svc = &Service{C: c, Store: s, Client: client}
	w = handlerCall(svc.Handler(), "GET", "/v1/alert-settings", ka, nil)
	if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &view) != nil || view.Source != "space" || view.Threshold != 70 || !view.TelegramConfigured {
		t.Fatal("settings lost at restart")
	}
	svc.retryAlerts(context.Background())
	if alertCount(counts, pathA) != 1 || alertCount(counts, pathB) != 1 || alertCount(counts, tgPath) != 1 {
		t.Fatal("restart duplicated alert")
	}
	// Disabling one destination does not revert to the legacy environment destination.
	alertPatch(t, svc, ka, map[string]any{"discord_webhook": nil, "telegram": nil})
	ingestAlert(t, svc, ka, "a3", 10)
	ingestAlert(t, svc, ka, "a4", 99)
	if alertCount(counts, pathA) != 1 || alertCount(counts, tgPath) != 1 {
		t.Fatal("disabled destination sent or legacy fallback")
	}
	alertPatch(t, svc, kb, map[string]any{"discord_webhook": discordA, "threshold": 50})
	ingestAlert(t, svc, kb, "b3", 99)
	if alertCount(counts, pathA) != 2 {
		t.Fatal("replacement not used")
	}
	if err = s.Revoke(b); err != nil {
		t.Fatal(err)
	}
	if w = handlerCall(svc.Handler(), "GET", "/v1/alert-settings", kb, nil); w.Code != 401 {
		t.Fatal("revoked key accepted")
	}
	svc.retryAlerts(context.Background())
	if alertCount(counts, pathA) != 2 {
		t.Fatal("revoked space notified")
	}
}

func TestAlertSettingsValidationAndMissingKey(t *testing.T) {
	dir := t.TempDir()
	if err := os.Chmod(dir, 0700); err != nil {
		t.Fatal(err)
	}
	s := newStore(t)
	_, key := newKey(t, s)
	svc := &Service{C: Config{AlertKeyFile: filepath.Join(dir, "key"), Threshold: 80}, Store: s}
	for _, bad := range []any{
		map[string]any{"discord_webhook": "https://evil.invalid/api/webhooks/x"},
		map[string]any{"discord_webhook": "https://discord.com.evil.invalid/api/webhooks/x"},
		map[string]any{"threshold": 0}, map[string]any{"threshold": 101},
		map[string]any{"telegram": map[string]any{"token": "a/b", "chat_id": "1"}},
		map[string]any{"telegram": map[string]any{"token": "abc", "chat_id": "1", "extra": 1}},
		map[string]any{"unknown": "secret-fixture"}, map[string]any{},
	} {
		w := handlerCall(svc.Handler(), "PATCH", "/v1/alert-settings", key, bad)
		if w.Code != 400 {
			t.Fatal("invalid configuration accepted", w.Code)
		}
		if strings.Contains(w.Body.String(), "secret-fixture") {
			t.Fatal("error leaked input")
		}
	}
	alertPatch(t, svc, key, map[string]any{"discord_webhook": discordA})
	if err := os.Chmod(svc.C.AlertKeyFile, 0644); err != nil {
		t.Fatal(err)
	}
	if w := handlerCall(svc.Handler(), "GET", "/v1/alert-settings", key, nil); w.Code != 500 {
		t.Fatal("insecure key accepted")
	}
	if err := os.Remove(svc.C.AlertKeyFile); err != nil {
		t.Fatal(err)
	}
	if w := handlerCall(svc.Handler(), "GET", "/v1/alert-settings", key, nil); w.Code != 500 {
		t.Fatal("lost key did not fail closed")
	}
	if w := handlerCall(svc.Handler(), "PATCH", "/v1/alert-settings", key, map[string]any{"threshold": 30}); w.Code != 500 {
		t.Fatal("lost key silently replaced")
	}
	if _, err := os.Stat(svc.C.AlertKeyFile); !os.IsNotExist(err) {
		t.Fatal("missing key recreated")
	}
	target := filepath.Join(dir, "other-key")
	if err := os.WriteFile(target, make([]byte, 32), 0600); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(target, svc.C.AlertKeyFile); err != nil {
		t.Fatal(err)
	}
	if w := handlerCall(svc.Handler(), "GET", "/v1/alert-settings", key, nil); w.Code != 500 {
		t.Fatal("symlink key accepted")
	}
}

func TestAlertSettingsConcurrentPartialUpdates(t *testing.T) {
	dir := t.TempDir()
	if err := os.Chmod(dir, 0700); err != nil {
		t.Fatal(err)
	}
	s := newStore(t)
	_, key := newKey(t, s)
	svc := &Service{C: Config{AlertKeyFile: filepath.Join(dir, "key"), Threshold: 80}, Store: s}
	var wg sync.WaitGroup
	var failed atomic.Int32
	for _, patch := range []map[string]any{{"threshold": 67}, {"discord_webhook": discordA}} {
		wg.Add(1)
		go func(body map[string]any) {
			defer wg.Done()
			if handlerCall(svc.Handler(), "PATCH", "/v1/alert-settings", key, body).Code != 200 {
				failed.Add(1)
			}
		}(patch)
	}
	wg.Wait()
	w := handlerCall(svc.Handler(), "GET", "/v1/alert-settings", key, nil)
	var v alertView
	if failed.Load() != 0 || w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &v) != nil || v.Threshold != 67 || !v.DiscordConfigured {
		t.Fatal("concurrent updates lost a field")
	}
}

func TestAlertSettingsAutonomousManagedSourcesAfterRestart(t *testing.T) {
	dir := t.TempDir()
	if err := os.Chmod(dir, 0700); err != nil {
		t.Fatal(err)
	}
	db := filepath.Join(dir, "db")
	s, err := OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	a, ka := newKey(t, s)
	b, kb := newKey(t, s)
	client, counts := fakeAlertServer(t)
	c := Config{DB: db, AlertKeyFile: filepath.Join(dir, "key"), CodexDataDir: filepath.Join(dir, "sessions"), CodexBinary: fakeDeviceBinary(t), Threshold: 80, Timeout: time.Second, Interval: time.Hour, Retention: 24 * time.Hour}
	svc := &Service{C: c, Store: s, Client: client}
	for _, item := range []struct {
		space, key, identity, discord string
		threshold                     float64
	}{{a, ka, "fixture-one", discordA, 20}, {b, kb, "fixture-two", discordB, 30}} {
		home, e := s.CreateManagedSource(c, item.space, "managed", "Managed")
		if e != nil {
			t.Fatal(e)
		}
		if e = os.WriteFile(filepath.Join(home, "auth.json"), []byte(item.identity), 0600); e != nil {
			t.Fatal(e)
		}
		alertPatch(t, svc, item.key, map[string]any{"discord_webhook": item.discord, "threshold": item.threshold})
	}
	s.Close()
	s, err = OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	svc = &Service{C: c, Store: s, Client: client}
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan struct{})
	go func() { defer close(done); svc.Run(ctx) }()
	deadline := time.Now().Add(5 * time.Second)
	for time.Now().Before(deadline) {
		if svc.isVerified(a, "managed") && svc.isVerified(b, "managed") {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	cancel()
	<-done
	if !svc.isVerified(a, "managed") || !svc.isVerified(b, "managed") {
		t.Fatal("managed polling did not complete")
	}
	if alertCount(counts, "/api/webhooks/100000000000000001/FIXTURE_A") != 1 || alertCount(counts, "/api/webhooks/100000000000000002/FIXTURE_B") != 0 {
		t.Fatal("autonomous thresholds or isolation failed")
	}
	for _, space := range []string{a, b} {
		rows, e := s.Latest(space, "managed", 2*time.Hour)
		if e != nil || len(rows) != 1 || rows[0].Status != "ok" {
			t.Fatal("autonomous collection unavailable", e)
		}
	}
}

func TestAlertSettingsRetryAfterRestart(t *testing.T) {
	dir := t.TempDir()
	if err := os.Chmod(dir, 0700); err != nil {
		t.Fatal(err)
	}
	db := filepath.Join(dir, "db")
	s, err := OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	space, key := newKey(t, s)
	var calls atomic.Int32
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		n := calls.Add(1)
		io.Copy(io.Discard, r.Body)
		if n == 1 {
			w.Header().Set("Retry-After", "1")
			w.WriteHeader(429)
		} else {
			w.Write([]byte(acceptedAlertJSON))
		}
	}))
	defer server.Close()
	target, err := url.Parse(server.URL)
	if err != nil {
		t.Fatal(err)
	}
	client := &http.Client{Timeout: time.Second, Transport: transportFunc(func(r *http.Request) (*http.Response, error) {
		clone := r.Clone(r.Context())
		u := *r.URL
		u.Scheme = target.Scheme
		u.Host = target.Host
		clone.URL = &u
		clone.Host = target.Host
		return http.DefaultTransport.RoundTrip(clone)
	})}
	c := Config{DB: db, AlertKeyFile: filepath.Join(dir, "key"), Threshold: 80, Interval: time.Second, Retention: 24 * time.Hour}
	svc := &Service{C: c, Store: s, Client: client}
	alertPatch(t, svc, key, map[string]any{"discord_webhook": discordA})
	o := input("event", "src", "codex", time.Now(), 99)
	if w := handlerCall(svc.Handler(), "POST", "/v1/observations", key, o); w.Code != 200 {
		t.Fatal(w.Code)
	}
	if calls.Load() != 1 {
		t.Fatal("initial send missing")
	}
	s.Close()
	s, err = OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	svc = &Service{C: c, Store: s, Client: client}
	svc.retryAlerts(context.Background())
	if calls.Load() != 1 {
		t.Fatal("cooldown lost")
	}
	dest, err := s.secretHash("destination", space, "discord", discordA)
	if err != nil {
		t.Fatal(err)
	}
	if err = s.SetCooldown(space, dest, time.Now().Add(-time.Second), 1); err != nil {
		t.Fatal(err)
	}
	ms, _ := o.Measurements(time.Now())
	state, err := s.AlertState(space, metricKey(ms[0]), dest)
	if err != nil {
		t.Fatal(err)
	}
	state.PendingUntil = stamp(time.Now().Add(-time.Second))
	if err = s.SetAlert(space, metricKey(ms[0]), dest, state); err != nil {
		t.Fatal(err)
	}
	svc.retryAlerts(context.Background())
	if calls.Load() != 2 {
		t.Fatal("retry after restart failed")
	}
}

func TestAlertSettingsV4MigrationAndEncryptionBinding(t *testing.T) {
	dir := t.TempDir()
	if err := os.Chmod(dir, 0700); err != nil {
		t.Fatal(err)
	}
	db := filepath.Join(dir, "db")
	s, err := OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	a, ka := newKey(t, s)
	b, kb := newKey(t, s)
	svc := &Service{C: Config{DB: db, AlertKeyFile: filepath.Join(dir, "key"), Threshold: 80, Interval: time.Minute, Retention: 24 * time.Hour}, Store: s}
	if w := handlerCall(svc.Handler(), "POST", "/v1/observations", ka, input("event", "legacy", "codex", time.Now(), 55)); w.Code != 200 {
		t.Fatal("seed failed")
	}
	if err = s.SetAlert(a, "metric", "destination", alertState{High: true, Cycle: "cycle"}); err != nil {
		t.Fatal(err)
	}
	if _, err = s.db.Exec("DROP TABLE managed_source_settings; DROP TABLE managed_providers; DROP TABLE activity_failures; DROP TABLE activity_events; DROP TABLE activity_spaces; DROP TABLE source_alert_rules; ALTER TABLE alerts DROP COLUMN exhausted; DROP TABLE alert_test_limits; DROP TABLE alert_settings; PRAGMA user_version=4"); err != nil {
		t.Fatal(err)
	}
	s.Close()
	s, err = OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	svc.Store = s
	if id, err := s.Authenticate(ka); err != nil || id != a {
		t.Fatal("key lost")
	}
	if h, err := s.History(a, "legacy", 10); err != nil || len(h) != 1 {
		t.Fatal("history lost")
	}
	state, err := s.AlertState(a, "metric", "destination")
	if err != nil || !state.High || state.Cycle != "cycle" {
		t.Fatal("alert state lost")
	}
	alertPatch(t, svc, ka, map[string]any{"discord_webhook": discordA})
	var ciphertext []byte
	if err = s.db.QueryRow("SELECT ciphertext FROM alert_settings WHERE space=?", a).Scan(&ciphertext); err != nil {
		t.Fatal(err)
	}
	if _, err = s.db.Exec("INSERT INTO alert_settings(space,ciphertext) VALUES(?,?)", b, ciphertext); err != nil {
		t.Fatal(err)
	}
	if w := handlerCall(svc.Handler(), "GET", "/v1/alert-settings", kb, nil); w.Code != 500 {
		t.Fatal("ciphertext reused across spaces")
	}
}
