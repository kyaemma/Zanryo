package hub

import (
	"bytes"
	"context"
	"crypto/sha256"
	"database/sql"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

func newStore(t *testing.T) *Store {
	t.Helper()
	s, e := OpenStore(filepath.Join(t.TempDir(), "hub.db"))
	if e != nil {
		t.Fatal(e)
	}
	t.Cleanup(func() { s.Close() })
	return s
}
func newKey(t *testing.T, s *Store) (string, string) {
	t.Helper()
	k, token, e := s.CreateKey("test")
	if e != nil {
		t.Fatal(e)
	}
	return k.ID, token
}
func handlerCall(h http.Handler, method, path, token string, body any) *httptest.ResponseRecorder {
	var b io.Reader
	if body != nil {
		data, _ := json.Marshal(body)
		b = bytes.NewReader(data)
	}
	r := httptest.NewRequest(method, path, b)
	if token != "" {
		r.Header.Set("Authorization", "Bearer "+token)
	}
	w := httptest.NewRecorder()
	h.ServeHTTP(w, r)
	return w
}
func input(id, src, provider string, at time.Time, used float64) InputObservation {
	return InputObservation{ID: id, SourceID: src, Label: src, Provider: provider, ObservedAt: at, Windows: []InputWindow{{Bucket: "quota", Window: "primary", Kind: "subscription", WindowMinutes: 300, Used: &used}}}
}
func TestPrivateSpacesAndIngestion(t *testing.T) {
	s := newStore(t)
	a, ka := newKey(t, s)
	b, kb := newKey(t, s)
	if a == b || ka == kb {
		t.Fatal("keys not unique")
	}
	svc := Service{C: Config{Interval: 15 * time.Minute, Retention: 24 * time.Hour}, Store: s}
	h := svc.Handler()
	now := time.Now().UTC()
	for _, x := range []struct {
		token string
		v     InputObservation
	}{{ka, input("a1", "shared", "codex", now, 21)}, {ka, input("a2", "second", "codex", now, 33)}, {kb, input("b1", "shared", "codex", now, 79)}} {
		w := handlerCall(h, "POST", "/v1/observations", x.token, x.v)
		if w.Code != 200 {
			t.Fatalf("insert %d %s", w.Code, w.Body.String())
		}
	}
	for _, x := range []struct {
		token string
		want  int
	}{{ka, 2}, {ka, 2}, {kb, 1}} {
		w := handlerCall(h, "GET", "/v1/latest", x.token, nil)
		var got []Status
		if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &got) != nil || len(got) != x.want {
			t.Fatalf("scope mismatch: %d", w.Code)
		}
		for _, m := range got {
			if m.Origin != "client" || m.Provenance != "client-reported; not verified by hub" {
				t.Fatal("wrong provenance")
			}
			if x.token == kb && m.Used != 79 {
				t.Fatal("cross-space quota")
			}
		}
	}
	if w := handlerCall(h, "GET", "/v1/history?source=second", kb, nil); w.Code != 200 || strings.TrimSpace(w.Body.String()) != "[]" {
		t.Fatal("cross-space filter")
	}
	if w := handlerCall(h, "GET", "/v1/sources", kb, nil); w.Code != 200 || strings.Contains(w.Body.String(), "second") {
		t.Fatal("source leak")
	}
	for _, token := range []string{"", "invalid", "replace-with-a-long-random-secret"} {
		if w := handlerCall(h, "GET", "/v1/latest", token, nil); w.Code != 401 {
			t.Fatal("unauthenticated access")
		}
	}
	duplicate := input("a1", "shared", "codex", now, 21)
	if w := handlerCall(h, "POST", "/v1/observations", ka, duplicate); w.Code != 200 || !strings.Contains(w.Body.String(), `"duplicate":true`) {
		t.Fatal("not idempotent")
	}
	*duplicate.Windows[0].Used = 22
	if w := handlerCall(h, "POST", "/v1/observations", ka, duplicate); w.Code != 409 {
		t.Fatal("event conflict accepted")
	}
	bad := input("bad", "shared", "other", now, 21)
	if w := handlerCall(h, "POST", "/v1/observations", ka, bad); w.Code != 409 {
		t.Fatal("source provider changed")
	}
	bad = input("bad", "shared", "codex", now, 101)
	if w := handlerCall(h, "POST", "/v1/observations", ka, bad); w.Code != 400 {
		t.Fatal("invalid percentage accepted")
	}
	bad = input("bad", "shared", "codex", now.Add(time.Hour), 30)
	if w := handlerCall(h, "POST", "/v1/observations", ka, bad); w.Code != 400 {
		t.Fatal("future measurement accepted")
	}
	r := httptest.NewRequest("POST", "/v1/observations", strings.NewReader(`{"space_id":"`+b+`"}`))
	r.Header.Set("Authorization", "Bearer "+ka)
	w := httptest.NewRecorder()
	h.ServeHTTP(w, r)
	if w.Code != 400 {
		t.Fatal("space authority in body accepted")
	}
	r = httptest.NewRequest("POST", "/v1/observations", strings.NewReader(strings.Repeat(" ", 65537)))
	r.Header.Set("Authorization", "Bearer "+ka)
	w = httptest.NewRecorder()
	h.ServeHTTP(w, r)
	if w.Code != 400 {
		t.Fatal("oversized body accepted")
	}
	list, e := s.ListKeys()
	if e != nil {
		t.Fatal(e)
	}
	v, _ := json.Marshal(list)
	if strings.Contains(string(v), ka) || strings.Contains(string(v), kb) {
		t.Fatal("key leaked")
	}
	if e = s.Revoke(a); e != nil {
		t.Fatal(e)
	}
	if w = handlerCall(h, "GET", "/v1/latest", ka, nil); w.Code != 401 {
		t.Fatal("revoked key accepted")
	}
	if w = handlerCall(h, "GET", "/v1/latest", kb, nil); w.Code != 200 {
		t.Fatal("other key affected")
	}
}
func TestOlderObservationAndRestart(t *testing.T) {
	path := filepath.Join(t.TempDir(), "db")
	s, e := OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	_, token := newKey(t, s)
	svc := Service{C: Config{Interval: 15 * time.Minute, Retention: 24 * time.Hour}, Store: s}
	h := svc.Handler()
	now := time.Now().UTC()
	for _, o := range []InputObservation{input("new", "x", "codex", now, 80), input("old", "x", "codex", now.Add(-time.Hour), 20)} {
		if w := handlerCall(h, "POST", "/v1/observations", token, o); w.Code != 200 {
			t.Fatal(w.Code)
		}
	}
	s.Close()
	s, e = OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	svc.Store = s
	w := handlerCall(svc.Handler(), "GET", "/v1/latest", token, nil)
	var v []Status
	json.Unmarshal(w.Body.Bytes(), &v)
	if len(v) != 1 || v[0].Used != 80 || v[0].Status != "ok" {
		t.Fatal("out of order or restart")
	}
}
func TestIncompatibleSchemaUntouched(t *testing.T) {
	for _, version := range []int{1, 2} {
		path := filepath.Join(t.TempDir(), "legacy.db")
		db, e := sql.Open("sqlite", path)
		if e != nil {
			t.Fatal(e)
		}
		_, e = db.Exec(fmt.Sprintf("CREATE TABLE old (value TEXT); INSERT INTO old VALUES ('preserved'); PRAGMA user_version=%d", version))
		if e != nil {
			t.Fatal(e)
		}
		db.Close()
		if _, e = OpenStore(path); e == nil || !strings.Contains(e.Error(), "manually reset") {
			t.Fatal("legacy accepted")
		}
		db, e = sql.Open("sqlite", path)
		if e != nil {
			t.Fatal(e)
		}
		var value string
		if e = db.QueryRow("SELECT value FROM old").Scan(&value); e != nil || value != "preserved" {
			t.Fatal("old data changed")
		}
		db.Close()
	}
}
func TestLocalSourceSpaceAndIdentity(t *testing.T) {
	s := newStore(t)
	a, _ := newKey(t, s)
	b, _ := newKey(t, s)
	when := time.Now().UTC()
	fake := func(context.Context, string) (Observation, error) {
		return Observation{identity: "synthetic", Measurements: []Measurement{{Provider: "codex", Bucket: "quota", Window: "primary", Kind: "subscription", Used: 40, Remaining: 60, WindowMinutes: 300, Unit: "percent", CollectedAt: when}}}, nil
	}
	svc := Service{C: Config{Enabled: true, CodexSpace: a, CodexSource: "local", CodexLabel: "Local", Interval: 15 * time.Minute, Timeout: time.Second, Retention: 24 * time.Hour}, Store: s, Collect: fake}
	svc.poll(context.Background())
	va, e := s.Latest(a, "", time.Hour)
	if e != nil || len(va) != 1 || va[0].Origin != "hub" || va[0].Account == "" {
		t.Fatal("local not saved")
	}
	vb, e := s.Latest(b, "", time.Hour)
	if e != nil || len(vb) != 0 {
		t.Fatal("local leaked")
	}
	svc.Collect = func(context.Context, string) (Observation, error) { return Observation{}, fmt.Errorf("safe failure") }
	svc.poll(context.Background())
	va, _ = s.Latest(a, "", time.Hour)
	if va[0].Status != "stale" {
		t.Fatal("failure fresh")
	}
}

func TestLatestStaleAfterReset(t *testing.T) {
	s := newStore(t)
	space, _ := newKey(t, s)
	now := time.Now().UTC()
	reset := now.Add(-time.Second)
	svc := Service{C: Config{Enabled: true, CodexSpace: space, CodexSource: "local", CodexLabel: "Local", Interval: time.Minute, Timeout: time.Second, Retention: 24 * time.Hour}, Store: s, Collect: func(context.Context, string) (Observation, error) {
		return Observation{identity: "synthetic", Measurements: []Measurement{{Provider: "codex", Bucket: "q", Window: "primary", Kind: "subscription", WindowMinutes: 300, Unit: "percent", Used: 80, Remaining: 20, CollectedAt: now, ResetsAt: &reset}}}, nil
	}}
	svc.poll(context.Background())
	rows, err := s.Latest(space, "", time.Hour)
	if err != nil || len(rows) != 1 || rows[0].Status != "stale" || rows[0].Used != 80 {
		t.Fatalf("expired reset: rows=%+v err=%v", rows, err)
	}
}

type transportFunc func(*http.Request) (*http.Response, error)

func (f transportFunc) RoundTrip(r *http.Request) (*http.Response, error) { return f(r) }
func TestAlerts429DestinationAndIsolation(t *testing.T) {
	s := newStore(t)
	a, ka := newKey(t, s)
	_, kb := newKey(t, s)
	var calls atomic.Int32
	var status atomic.Int32
	status.Store(429)
	receiver := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		calls.Add(1)
		io.Copy(io.Discard, r.Body)
		w.Header().Set("Retry-After", "1")
		w.WriteHeader(int(status.Load()))
		w.Write([]byte(acceptedAlertJSON))
	}))
	defer receiver.Close()
	client := receiver.Client()
	client.Transport = transportFunc(func(r *http.Request) (*http.Response, error) {
		r.URL.Scheme = "http"
		r.URL.Host = strings.TrimPrefix(receiver.URL, "http://")
		return http.DefaultTransport.RoundTrip(r)
	})
	svc := Service{C: Config{AlertSpace: a, Discord: discordA, Interval: time.Second, Retention: 24 * time.Hour, Threshold: 80}, Store: s, Client: client}
	h := svc.Handler()
	o := input("event1", "src", "codex", time.Now().UTC(), 90)
	if w := handlerCall(h, "POST", "/v1/observations", kb, o); w.Code != 200 || calls.Load() != 0 {
		t.Fatal("alert leaked to other space")
	}
	if w := handlerCall(h, "POST", "/v1/observations", ka, o); w.Code != 200 || calls.Load() != 1 {
		t.Fatal("first 429 missing")
	}
	ms, _ := o.Measurements(time.Now())
	m := ms[0]
	dest, _ := s.secretHash("destination", a, "discord", svc.C.Discord)
	for i := 0; i < 4; i++ {
		s.SetCooldown(a, dest, time.Now().Add(-time.Second), i)
		state, _ := s.AlertState(a, metricKey(m), dest)
		state.PendingUntil = stamp(time.Now().Add(-time.Second))
		s.SetAlert(a, metricKey(m), dest, state)
		svc.notify(context.Background(), a, m)
	}
	state, e := s.AlertState(a, metricKey(m), dest)
	if e != nil || state.Attempts != 0 || calls.Load() != 5 {
		t.Fatalf("429 exhausted retries attempts=%d calls=%d", state.Attempts, calls.Load())
	}
	status.Store(200)
	s.SetCooldown(a, dest, time.Now().Add(-time.Second), 0)
	state.PendingUntil = stamp(time.Now().Add(-time.Second))
	s.SetAlert(a, metricKey(m), dest, state)
	svc.notify(context.Background(), a, m)
	if calls.Load() != 6 {
		t.Fatal("no recovery after 429")
	}
	svc.notify(context.Background(), a, m)
	if calls.Load() != 6 {
		t.Fatal("duplicate alert")
	}
	svc.C.Discord = discordB
	svc.notify(context.Background(), a, m)
	if calls.Load() != 7 {
		t.Fatal("new destination did not alert")
	}
	var ids string
	if e = s.db.QueryRow("SELECT group_concat(destination) FROM alerts").Scan(&ids); e != nil || strings.Contains(ids, "fixture") || strings.Contains(ids, "discord.com") {
		t.Fatal("destination secret stored")
	}
}
func TestUncertainDeliveryBoundedAndTelegram(t *testing.T) {
	s := newStore(t)
	space, _ := newKey(t, s)
	var calls atomic.Int32
	receiver := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		calls.Add(1)
		if !strings.Contains(r.URL.Path, "sendMessage") {
			t.Error("telegram path")
		}
		io.Copy(io.Discard, r.Body)
		time.Sleep(60 * time.Millisecond)
		w.WriteHeader(204)
	}))
	defer receiver.Close()
	client := receiver.Client()
	client.Timeout = 15 * time.Millisecond
	client.Transport = transportFunc(func(r *http.Request) (*http.Response, error) {
		r.URL.Scheme = "http"
		r.URL.Host = strings.TrimPrefix(receiver.URL, "http://")
		return http.DefaultTransport.RoundTrip(r)
	})
	svc := Service{C: Config{AlertSpace: space, TelegramToken: telegramToken, TelegramChat: "-100123456", Interval: time.Second, Retention: 24 * time.Hour, Threshold: 80}, Store: s, Client: client}
	o := input("e", "src", "codex", time.Now().UTC(), 90)
	ms, _ := o.Measurements(time.Now())
	d, _ := json.Marshal(o)
	hash := sha256.Sum256(d)
	if _, _, e := s.SaveObservation(space, o.SourceID, o.Label, o.Provider, "client", o.ID, o.ObservedAt, ms, hash[:], 24*time.Hour); e != nil {
		t.Fatal(e)
	}
	m := ms[0]
	dest, _ := s.secretHash("destination", space, "telegram", svc.C.TelegramToken+"/"+svc.C.TelegramChat)
	svc.notify(context.Background(), space, m)
	svc.notify(context.Background(), space, m)
	if calls.Load() != 1 {
		t.Fatal("ambiguous timeout retried immediately")
	}
	for i := 0; i < 5; i++ {
		a, _ := s.AlertState(space, metricKey(m), dest)
		a.PendingUntil = stamp(time.Now().Add(-time.Second))
		s.SetAlert(space, metricKey(m), dest, a)
		svc.notify(context.Background(), space, m)
	}
	if calls.Load() != 3 {
		t.Fatal("ambiguous retries not capped")
	}
}
func TestRetryDelay(t *testing.T) {
	if d := retryDelay("3600", time.Minute, 1); d != time.Hour {
		t.Fatal(d)
	}
	if d := retryDelay("", time.Minute, 5); d != 16*time.Minute {
		t.Fatal(d)
	}
	if d := retryDelay("172800", time.Minute, 1); d != 48*time.Hour {
		t.Fatal(d)
	}
}
func TestKeyPersistenceAndConfig(t *testing.T) {
	s := newStore(t)
	id, key := newKey(t, s)
	if got, e := s.Authenticate(key); e != nil || got != id {
		t.Fatal("auth")
	}
	var digest []byte
	if e := s.db.QueryRow("SELECT digest FROM spaces WHERE id=?", id).Scan(&digest); e != nil || bytes.Contains(digest, []byte(key)) {
		t.Fatal("raw key stored")
	}
	t.Setenv("HUB_TOKEN", "legacy")
	if _, e := ConfigFromEnv(); e == nil {
		t.Fatal("legacy token accepted")
	}
	t.Setenv("HUB_TOKEN", "")
	t.Setenv("HUB_CODEX_ENABLED", "true")
	t.Setenv("HUB_CODEX_SPACE", "")
	if _, e := ConfigFromEnv(); e == nil {
		t.Fatal("unbound collection accepted")
	}
	t.Setenv("HUB_CODEX_ENABLED", "false")
	c, e := ConfigFromEnv()
	if e != nil || c.Listen != "127.0.0.1:7007" {
		t.Fatal("bad default port")
	}
}

func TestEqualTimestampMissingWindowsStale(t *testing.T) {
	s := newStore(t)
	_, token := newKey(t, s)
	svc := Service{C: Config{Interval: 15 * time.Minute, Retention: 24 * time.Hour}, Store: s}
	h := svc.Handler()
	now := time.Now().UTC()
	o := input("one", "source", "codex", now, 40)
	second := o.Windows[0]
	second.Window = "secondary"
	o.Windows = append(o.Windows, second)
	if w := handlerCall(h, "POST", "/v1/observations", token, o); w.Code != 200 {
		t.Fatal(w.Code)
	}
	o.ID = "two"
	o.Windows = o.Windows[:1]
	if w := handlerCall(h, "POST", "/v1/observations", token, o); w.Code != 200 {
		t.Fatal(w.Code)
	}
	w := handlerCall(h, "GET", "/v1/latest", token, nil)
	var v []Status
	json.Unmarshal(w.Body.Bytes(), &v)
	if len(v) != 2 {
		t.Fatal("missing history")
	}
	for _, m := range v {
		if m.Window == "secondary" && m.Status != "stale" {
			t.Fatal("missing window appeared fresh")
		}
	}
}
func TestCooldownRestartAndRetryScan(t *testing.T) {
	path := filepath.Join(t.TempDir(), "db")
	s, e := OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	space, key := newKey(t, s)
	var calls atomic.Int32
	status := 429
	client := &http.Client{Transport: transportFunc(func(*http.Request) (*http.Response, error) {
		calls.Add(1)
		return &http.Response{StatusCode: status, Header: http.Header{"Retry-After": []string{"1"}}, Body: acceptedAlertResponse().Body}, nil
	})}
	cfg := Config{AlertSpace: space, Discord: discordA, Interval: time.Second, Retention: 24 * time.Hour, Threshold: 80}
	svc := Service{C: cfg, Store: s, Client: client}
	o := input("event", "src", "codex", time.Now(), 99)
	if w := handlerCall(svc.Handler(), "POST", "/v1/observations", key, o); w.Code != 200 {
		t.Fatal(w.Code)
	}
	s.Close()
	s, e = OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	svc.Store = s
	svc.retryAlerts(context.Background())
	if calls.Load() != 1 {
		t.Fatal("lost cooldown after restart")
	}
	dest, _ := s.secretHash("destination", space, "discord", cfg.Discord)
	s.SetCooldown(space, dest, time.Now().Add(-time.Second), 1)
	ms, _ := o.Measurements(time.Now())
	a, _ := s.AlertState(space, metricKey(ms[0]), dest)
	a.PendingUntil = stamp(time.Now().Add(-time.Second))
	s.SetAlert(space, metricKey(ms[0]), dest, a)
	status = 200
	svc.retryAlerts(context.Background())
	if calls.Load() != 2 {
		t.Fatal("retry worker did not resume")
	}
}

func TestStaleObservationDoesNotAlert(t *testing.T) {
	s := newStore(t)
	space, key := newKey(t, s)
	var calls atomic.Int32
	svc := Service{C: Config{AlertSpace: space, Discord: discordA, Interval: time.Minute, Retention: 24 * time.Hour, Threshold: 80}, Store: s, Client: &http.Client{Transport: transportFunc(func(*http.Request) (*http.Response, error) {
		calls.Add(1)
		return acceptedAlertResponse(), nil
	})}}
	v := input("old", "src", "codex", time.Now().Add(-time.Hour), 90)
	if w := handlerCall(svc.Handler(), "POST", "/v1/observations", key, v); w.Code != 200 {
		t.Fatal(w.Code)
	}
	w := handlerCall(svc.Handler(), "GET", "/v1/latest", key, nil)
	var rows []Status
	json.Unmarshal(w.Body.Bytes(), &rows)
	if len(rows) != 1 || rows[0].Status != "stale" || calls.Load() != 0 {
		t.Fatal("stale observation sent an alert")
	}
}

func TestDiagnosticsIsolated(t *testing.T) {
	s := newStore(t)
	a, ka := newKey(t, s)
	_, kb := newKey(t, s)
	svc := Service{C: Config{Interval: time.Minute, Retention: 24 * time.Hour}, Store: s}
	now := time.Now()
	for _, token := range []string{ka, kb} {
		if w := handlerCall(svc.Handler(), "POST", "/v1/observations", token, input("e", "same", "codex", now, 20)); w.Code != 200 {
			t.Fatal(w.Code)
		}
	}
	if e := s.Failure(a, "same", "same", "codex", "client", "test failure"); e != nil {
		t.Fatal(e)
	}
	wa := handlerCall(svc.Handler(), "GET", "/v1/sources", ka, nil)
	wb := handlerCall(svc.Handler(), "GET", "/v1/sources", kb, nil)
	if !strings.Contains(wa.Body.String(), "test failure") || strings.Contains(wb.Body.String(), "test failure") {
		t.Fatal("diagnostic crossed spaces")
	}
}

func TestLocalIdentitySwitchIsSeparate(t *testing.T) {
	s := newStore(t)
	space, _ := newKey(t, s)
	identity := "first"
	when := time.Now().UTC()
	svc := Service{C: Config{Enabled: true, CodexSpace: space, CodexSource: "local", CodexLabel: "Local", Interval: time.Minute, Timeout: time.Second, Retention: 24 * time.Hour}, Store: s, Collect: func(context.Context, string) (Observation, error) {
		return Observation{identity: identity, Measurements: []Measurement{{Provider: "codex", Bucket: "q", Window: "primary", Kind: "subscription", WindowMinutes: 300, Unit: "percent", Used: 80, Remaining: 20, CollectedAt: when}}}, nil
	}}
	svc.poll(context.Background())
	identity = "second"
	when = when.Add(time.Second)
	svc.poll(context.Background())
	v, e := s.Latest(space, "", time.Hour)
	if e != nil || len(v) != 2 || v[0].Account == v[1].Account {
		t.Fatal("identities merged")
	}
	stale, fresh := 0, 0
	for _, x := range v {
		if x.Status == "ok" {
			fresh++
		} else {
			stale++
		}
	}
	if stale != 1 || fresh != 1 {
		t.Fatal("old identity remained fresh")
	}
}
func TestNewDatabasePrivateMode(t *testing.T) {
	path := filepath.Join(t.TempDir(), "db")
	s, e := OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	s.Close()
	info, e := os.Stat(path)
	if e != nil || info.Mode().Perm()&0077 != 0 {
		t.Fatal("database permissions too broad")
	}
}

func TestAlertNewCycleAndRecovery(t *testing.T) {
	s := newStore(t)
	space, key := newKey(t, s)
	var calls atomic.Int32
	svc := Service{C: Config{AlertSpace: space, Discord: discordA, Interval: time.Minute, Retention: 24 * time.Hour, Threshold: 80}, Store: s, Client: &http.Client{Transport: transportFunc(func(*http.Request) (*http.Response, error) {
		calls.Add(1)
		return acceptedAlertResponse(), nil
	})}}
	h := svc.Handler()
	now := time.Now().UTC()
	oldReset := now.Add(-time.Second)
	newReset := now.Add(time.Hour)
	o := input("old", "src", "codex", now.Add(-2*time.Second), 90)
	o.Windows[0].ResetsAt = &oldReset
	if w := handlerCall(h, "POST", "/v1/observations", key, o); w.Code != 200 {
		t.Fatal(w.Code)
	}
	// An expired client reading may still be displayed during reset grace, but
	// neither its ingest nor the retry loop should notify on this quota window.
	svc.retryAlerts(context.Background())
	if calls.Load() != 0 {
		t.Fatal("expired client quota window alerted during reset grace")
	}
	o.ID = "new"
	o.ObservedAt = now
	o.Windows[0].ResetsAt = &newReset
	if w := handlerCall(h, "POST", "/v1/observations", key, o); w.Code != 200 {
		t.Fatal(w.Code)
	}
	if calls.Load() != 1 {
		t.Fatal("expired cycle alerted or new cycle did not alert")
	}
	o.ID = "unknown-reset"
	o.ObservedAt = now.Add(time.Millisecond)
	o.Windows[0].ResetsAt = nil
	if w := handlerCall(h, "POST", "/v1/observations", key, o); w.Code != 200 {
		t.Fatal(w.Code)
	}
	if calls.Load() != 1 {
		t.Fatal("invented cycle")
	}
	o.ID = "recovery"
	o.ObservedAt = now.Add(2 * time.Millisecond)
	v := 40.0
	o.Windows[0].Used = &v
	if w := handlerCall(h, "POST", "/v1/observations", key, o); w.Code != 200 {
		t.Fatal(w.Code)
	}
	if calls.Load() != 2 {
		t.Fatal("recovery missing")
	}
}
