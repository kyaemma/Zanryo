package hub

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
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

const fixture = `{"rateLimits":{"limitId":"codex","primary":{"usedPercent":99,"windowDurationMins":300}},"rateLimitsByLimitId":{"codex":{"limitId":"codex","primary":{"usedPercent":25,"windowDurationMins":300,"resetsAt":1800000000},"secondary":{"usedPercent":80,"windowDurationMins":10080}}}}`

func TestParseLimits(t *testing.T) {
	now := time.Now().UTC()
	ms, e := parseLimits([]byte(fixture), now)
	if e != nil || len(ms) != 2 {
		t.Fatalf("%v: %#v", e, ms)
	}
	if ms[0].Used != 25 || ms[0].Remaining != 75 || ms[0].ResetsAt == nil || ms[1].ResetsAt != nil {
		t.Fatalf("bad normalization: %#v", ms)
	}
	for _, input := range []string{`{}`, `{"rateLimitsByLimitId":{}}`, `{"rateLimits":{"limitId":"other","primary":{"usedPercent":1,"windowDurationMins":1}}}`, `{"rateLimits":{"primary":{"usedPercent":101,"windowDurationMins":5}}}`, `{"rateLimits":{"primary":{"windowDurationMins":5}}}`, `{"rateLimitsByLimitId":{"codex":{"limitId":"wrong","primary":{"usedPercent":5,"windowDurationMins":5}}}}`} {
		if _, e = parseLimits([]byte(input), now); e == nil {
			t.Errorf("accepted %s", input)
		}
	}
}
func TestProcessRPC(t *testing.T) {
	dir := t.TempDir()
	p := filepath.Join(dir, "codex")
	script := `#!/bin/sh
read line
printf '%s\n' '{"id":1,"result":{}}'
read line
read line
printf '%s\n' '{"id":2,"result":{"account":{"type":"chatgpt","email":"synthetic@example.invalid"},"workspaceRouting":{"chatgptAccountId":"synthetic"}}}'
read line
printf '%s\n' '{"id":3,"result":` + fixture + `}'
read line
printf '%s\n' '{"id":4,"result":{"account":{"type":"chatgpt","email":"synthetic@example.invalid"},"workspaceRouting":{"chatgptAccountId":"synthetic"}}}'
`
	if e := os.WriteFile(p, []byte(script), 0700); e != nil {
		t.Fatal(e)
	}
	ctx, cancel := context.WithTimeout(context.Background(), time.Second)
	defer cancel()
	m, e := CollectCodex(ctx, p)
	if e != nil || len(m.Measurements) != 2 {
		t.Fatalf("%v %v", m, e)
	}
	p = filepath.Join(dir, "slow")
	os.WriteFile(p, []byte("#!/bin/sh\nexec sleep 10\n"), 0700)
	ctx, cancel = context.WithTimeout(context.Background(), 50*time.Millisecond)
	defer cancel()
	if _, e = CollectCodex(ctx, p); e == nil {
		t.Fatal("timeout accepted")
	}
}
func TestStorePersistenceAndStale(t *testing.T) {
	path := filepath.Join(t.TempDir(), "data.db")
	s, e := OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	now := time.Now().UTC()
	ms, _ := parseLimits([]byte(fixture), now)
	for i := range ms {
		ms[i].Account = "synthetic"
	}
	if e = s.Save(ms, now, "", 24*time.Hour); e != nil {
		t.Fatal(e)
	}
	if e = s.Save(ms, now, "", 24*time.Hour); e != nil {
		t.Fatal(e)
	}
	s.Close()
	s, e = OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	history, e := s.History(100, 0)
	if e != nil || len(history) != 2 {
		t.Fatalf("history %d %v", len(history), e)
	}
	latest, e := s.Latest(time.Hour)
	if e != nil || len(latest) != 2 || latest[0].Status != "ok" {
		t.Fatalf("latest %#v %v", latest, e)
	}
	if e = s.Save(nil, now.Add(time.Second), "collection failed", 24*time.Hour); e != nil {
		t.Fatal(e)
	}
	latest, _ = s.Latest(time.Hour)
	if latest[0].Status != "stale" || latest[0].Used != 25 || latest[0].Error == "" {
		t.Fatalf("lost last good: %#v", latest)
	}
	if e = s.Save(ms[:1], now.Add(2*time.Second), "", 24*time.Hour); e != nil {
		t.Fatal(e)
	}
	latest, _ = s.Latest(time.Hour)
	if latest[1].Status != "stale" {
		t.Fatalf("missing window fresh: %#v", latest)
	}
}
func TestAPIAndConfig(t *testing.T) {
	t.Setenv("HUB_LISTEN", "0.0.0.0:8080")
	t.Setenv("HUB_TOKEN", "")
	if _, e := ConfigFromEnv(); e == nil {
		t.Fatal("nonlocal without token")
	}
	t.Setenv("HUB_TOKEN", "some-unique-valid-token-for-tests")
	c, e := ConfigFromEnv()
	if e != nil {
		t.Fatal(e)
	}
	s, e := OpenStore(filepath.Join(t.TempDir(), "db"))
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	service := Service{C: c, Store: s}
	h := service.Handler()
	for _, tt := range []struct {
		path, auth string
		want       int
	}{{"/health", "", 200}, {"/v1/latest", "", 401}, {"/v1/latest", c.Token, 401}, {"/v1/latest", "Bearer " + c.Token, 200}, {"/v1/history?limit=501", "Bearer " + c.Token, 400}} {
		r := httptest.NewRequest("GET", tt.path, nil)
		r.Header.Set("Authorization", tt.auth)
		w := httptest.NewRecorder()
		h.ServeHTTP(w, r)
		if w.Code != tt.want {
			t.Errorf("%s: %d", tt.path, w.Code)
		}
	}
	t.Setenv("HUB_TOKEN", "replace-with-a-long-random-secret")
	if _, e = ConfigFromEnv(); e == nil {
		t.Fatal("example token accepted")
	}
	t.Setenv("HUB_TOKEN", "some-unique-valid-token-for-tests")
	t.Setenv("HUB_THRESHOLD", "NaN")
	if _, e = ConfigFromEnv(); e == nil {
		t.Fatal("NaN threshold")
	}
}

type transportFunc func(*http.Request) (*http.Response, error)

func (f transportFunc) RoundTrip(r *http.Request) (*http.Response, error) { return f(r) }
func TestAlertTransitionsAndRetry(t *testing.T) {
	var count atomic.Int32
	var fail atomic.Bool
	fail.Store(true)
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		count.Add(1)
		var b map[string]string
		json.NewDecoder(r.Body).Decode(&b)
		if b["content"] == "" {
			t.Error("missing content")
		}
		if fail.Load() {
			http.Error(w, "fail", 429)
		}
	}))
	defer server.Close()
	client := server.Client()
	client.Transport = transportFunc(func(r *http.Request) (*http.Response, error) {
		r.URL.Scheme = "http"
		r.URL.Host = strings.TrimPrefix(server.URL, "http://")
		return http.DefaultTransport.RoundTrip(r)
	})
	path := filepath.Join(t.TempDir(), "db")
	s, e := OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	svc := Service{C: Config{Discord: "https://discord.com/api/webhooks/test", Threshold: 80, Interval: 10 * time.Millisecond}, Store: s, Client: client}
	m := Measurement{Provider: "codex", Source: "source", Bucket: "codex", Window: "primary", Used: 90}
	svc.notify(context.Background(), m)
	fail.Store(false)
	time.Sleep(15 * time.Millisecond)
	svc.notify(context.Background(), m)
	svc.notify(context.Background(), m)
	if count.Load() != 2 {
		t.Fatalf("retry or dedup %d", count.Load())
	}
	s.Close()
	s, e = OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	svc.Store = s
	svc.notify(context.Background(), m)
	if count.Load() != 2 {
		t.Fatal("restart duplicated alert")
	}
	m.Used = 40
	svc.notify(context.Background(), m)
	svc.notify(context.Background(), m)
	if count.Load() != 3 {
		t.Fatalf("recovery %d", count.Load())
	}
}
func TestPollFailureKeepsGood(t *testing.T) {
	s, e := OpenStore(filepath.Join(t.TempDir(), "db"))
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	ms, _ := parseLimits([]byte(fixture), time.Now().UTC())
	fail := false
	svc := Service{C: Config{Timeout: time.Second, Retention: 24 * time.Hour, Threshold: 80}, Store: s, Client: &http.Client{}, Collect: func(context.Context, string) (Observation, error) {
		if fail {
			return Observation{}, errors.New("safe error")
		}
		return Observation{Measurements: ms, identity: "synthetic"}, nil
	}}
	svc.poll(context.Background())
	fail = true
	svc.poll(context.Background())
	v, e := s.Latest(time.Hour)
	if e != nil || len(v) != 2 || v[0].Status != "stale" {
		t.Fatalf("%v %v", v, e)
	}
}

func TestTelegramAndSequentialScheduler(t *testing.T) {
	var sends, active, overlap atomic.Int32
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		sends.Add(1)
		var v map[string]string
		json.NewDecoder(r.Body).Decode(&v)
		if v["chat_id"] != "123" || v["text"] == "" {
			t.Error("invalid telegram payload")
		}
	}))
	defer server.Close()
	client := server.Client()
	client.Transport = transportFunc(func(r *http.Request) (*http.Response, error) {
		if !strings.HasSuffix(r.URL.Path, "/sendMessage") {
			t.Error("invalid telegram path")
		}
		r.URL.Scheme = "http"
		r.URL.Host = strings.TrimPrefix(server.URL, "http://")
		return http.DefaultTransport.RoundTrip(r)
	})
	s, e := OpenStore(filepath.Join(t.TempDir(), "db"))
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	ctx, cancel := context.WithCancel(context.Background())
	svc := Service{C: Config{Enabled: true, Interval: 10 * time.Millisecond, Timeout: time.Second, Retention: 24 * time.Hour, Threshold: 80, TelegramToken: "example", TelegramChat: "123"}, Store: s, Client: client, Collect: func(ctx context.Context, _ string) (Observation, error) {
		if active.Add(1) > 1 {
			overlap.Add(1)
		}
		defer active.Add(-1)
		time.Sleep(20 * time.Millisecond)
		return Observation{identity: "synthetic", Measurements: []Measurement{{Provider: "codex", Source: "codex-app-server", Bucket: "codex", Window: "primary", Used: 90, CollectedAt: time.Now().UTC()}}}, nil
	}}
	done := make(chan struct{})
	go func() { svc.Run(ctx); close(done) }()
	time.Sleep(100 * time.Millisecond)
	cancel()
	<-done
	if overlap.Load() != 0 || sends.Load() != 1 {
		t.Fatalf("overlap=%d sends=%d", overlap.Load(), sends.Load())
	}
}

func TestRetryDelay(t *testing.T) {
	if d := retryDelay("120", 5*time.Minute); d != 5*time.Minute {
		t.Fatal(d)
	}
	if d := retryDelay("3600", 5*time.Minute); d != time.Hour {
		t.Fatal(d)
	}
	if d := retryDelay("9999999", 5*time.Minute); d != 24*time.Hour {
		t.Fatal(d)
	}
}

func TestIdentityProofAndAccountSwitch(t *testing.T) {
	valid := `{"account":{"type":"chatgpt","email":"first@example.invalid"},"workspaceRouting":{"chatgptAccountId":"workspace-a"}}`
	id, e := accountIdentity([]byte(valid))
	if e != nil {
		t.Fatal(e)
	}
	for _, bad := range []string{`{}`, `{"account":{"type":"apiKey"}}`, `{"account":{"type":"chatgpt","email":"a"}}`, `{"account":{"type":"chatgpt","email":null},"workspaceRouting":{"chatgptAccountId":"a"}}`} {
		if _, e := accountIdentity([]byte(bad)); e == nil {
			t.Fatal("accepted unverified identity")
		}
	}
	path := filepath.Join(t.TempDir(), "db")
	s, e := OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	current := id
	fail := false
	svc := Service{C: Config{Enabled: true, Instance: "main", Timeout: time.Second, Retention: 24 * time.Hour, Threshold: 80}, Store: s, Client: &http.Client{}, Collect: func(context.Context, string) (Observation, error) {
		if fail {
			return Observation{}, errors.New("identity unverified")
		}
		m, _ := parseLimits([]byte(fixture), time.Now().UTC())
		return Observation{Measurements: m, identity: current}, nil
	}}
	svc.poll(context.Background())
	old, e := s.Latest(time.Hour)
	if e != nil || len(old) != 2 || old[0].Status != "ok" {
		t.Fatalf("%v %v", old, e)
	}
	// A restarted or disabled service must not claim a previous observation is fresh.
	restarted := Service{C: svc.C, Store: s}
	w := httptest.NewRecorder()
	restarted.Handler().ServeHTTP(w, httptest.NewRequest("GET", "/v1/latest", nil))
	var afterRestart []Status
	if json.Unmarshal(w.Body.Bytes(), &afterRestart) != nil || afterRestart[0].Status != "stale" {
		t.Fatal("restart appeared fresh")
	}
	restarted.C.Enabled = false
	w = httptest.NewRecorder()
	restarted.Handler().ServeHTTP(w, httptest.NewRequest("GET", "/v1/latest", nil))
	if json.Unmarshal(w.Body.Bytes(), &afterRestart) != nil || afterRestart[0].Status != "stale" {
		t.Fatal("disabled appeared fresh")
	}
	// A second workspace with the same email must have another alias and history.
	current, _ = accountIdentity([]byte(strings.Replace(valid, "workspace-a", "workspace-b", 1)))
	svc.poll(context.Background())
	v, _ := s.Latest(time.Hour)
	if len(v) != 4 {
		t.Fatalf("mixed account history: %d", len(v))
	}
	fresh := 0
	for _, m := range v {
		if m.Status == "ok" {
			fresh++
			if m.Account == old[0].Account {
				t.Fatal("account mixed")
			}
		}
	}
	if fresh != 2 {
		t.Fatalf("fresh=%d", fresh)
	}
	fail = true
	svc.poll(context.Background())
	v, _ = s.Latest(time.Hour)
	for _, m := range v {
		if m.Status != "stale" {
			t.Fatal("failure remained fresh")
		}
	}
	fail = false
	svc.poll(context.Background())
	v, _ = s.Latest(time.Hour)
	fresh = 0
	for _, m := range v {
		if m.Status == "ok" {
			fresh++
		}
	}
	if fresh != 2 {
		t.Fatal("recovery")
	}
	raw, e := os.ReadFile(path)
	if e != nil {
		t.Fatal(e)
	}
	if strings.Contains(string(raw), "first@example.invalid") || strings.Contains(string(raw), "workspace-a") {
		t.Fatal("raw identity stored")
	}
}

func TestMigrateV1PreservesHistory(t *testing.T) {
	path := filepath.Join(t.TempDir(), "db")
	db, e := sql.Open("sqlite", path)
	if e != nil {
		t.Fatal(e)
	}
	_, e = db.Exec(`CREATE TABLE measurements (id INTEGER PRIMARY KEY,key TEXT NOT NULL,collected_at TEXT NOT NULL,data TEXT NOT NULL, UNIQUE(key,collected_at));CREATE INDEX history_key ON measurements(key,id DESC);CREATE TABLE attempts (source TEXT PRIMARY KEY,at TEXT NOT NULL,error TEXT NOT NULL);CREATE TABLE alerts (key TEXT NOT NULL,destination TEXT NOT NULL,high INTEGER NOT NULL,PRIMARY KEY(key,destination));PRAGMA user_version=1;`)
	if e != nil {
		t.Fatal(e)
	}
	m := Measurement{Instance: "old", Provider: "codex", Source: "codex-app-server", Bucket: "codex", Window: "primary", CollectedAt: time.Now().UTC(), Used: 90}
	b, _ := json.Marshal(m)
	_, e = db.Exec("INSERT INTO measurements(key,collected_at,data) VALUES(?,?,?)", "old-key", stamp(m.CollectedAt), string(b))
	if e != nil {
		t.Fatal(e)
	}
	db.Close()
	s, e := OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	h, e := s.History(100, 0)
	if e != nil || len(h) != 1 {
		t.Fatal("history lost")
	}
	v, e := s.Latest(time.Hour)
	if e != nil || len(v) != 1 || v[0].Status != "stale" {
		t.Fatal("legacy identity not stale")
	}
	a, e := s.IdentityAlias("synthetic")
	if e != nil || a == "" {
		t.Fatal("identity migration")
	}
}

func TestAlertCyclesAndUncertainDelivery(t *testing.T) {
	path := filepath.Join(t.TempDir(), "db")
	s, e := OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	var calls atomic.Int32
	mode := "ok"
	client := &http.Client{Transport: transportFunc(func(r *http.Request) (*http.Response, error) {
		calls.Add(1)
		if mode == "timeout" {
			return nil, context.DeadlineExceeded
		}
		return &http.Response{StatusCode: 204, Header: make(http.Header), Body: io.NopCloser(strings.NewReader(""))}, nil
	})}
	svc := Service{C: Config{Discord: "https://discord.com/api/webhooks/test", Threshold: 80, Interval: time.Minute}, Store: s, Client: client}
	now := time.Now().UTC()
	reset := now.Add(time.Hour)
	m := Measurement{Account: "a", Provider: "codex", Source: "s", Bucket: "codex", Window: "primary", Used: 90, CollectedAt: now, ResetsAt: &reset}
	svc.notify(context.Background(), m)
	svc.notify(context.Background(), m)
	if calls.Load() != 1 {
		t.Fatal("same cycle repeated")
	}
	// A shifted future timestamp is not proof that the current period ended.
	m.ResetsAt = nil
	svc.notify(context.Background(), m)
	if calls.Load() != 1 {
		t.Fatal("invented cycle without reset")
	}
	shifted := reset.Add(time.Hour)
	m.ResetsAt = &shifted
	svc.notify(context.Background(), m)
	if calls.Load() != 1 {
		t.Fatal("invented cycle")
	}
	m.CollectedAt = reset.Add(time.Second)
	svc.notify(context.Background(), m)
	if calls.Load() != 2 {
		t.Fatal("new cycle not alerted")
	}
	s.Close()
	s, e = OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	svc.Store = s
	svc.notify(context.Background(), m)
	if calls.Load() != 2 {
		t.Fatal("duplicate after restart")
	}
	m.Used = 40
	svc.notify(context.Background(), m)
	if calls.Load() != 3 {
		t.Fatal("recovery missing")
	}
	m.Used = 90
	m.ResetsAt = nil
	mode = "timeout"
	svc.notify(context.Background(), m)
	if calls.Load() != 4 {
		t.Fatal("timeout not attempted")
	}
	s.Close()
	s, e = OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	svc.Store = s
	svc.notify(context.Background(), m)
	if calls.Load() != 4 {
		t.Fatal("uncertain delivery repeated immediately")
	}
	s.Close()
}

func TestRateLimitCooldownSurvivesRestart(t *testing.T) {
	path := filepath.Join(t.TempDir(), "db")
	s, e := OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	var calls atomic.Int32
	client := &http.Client{Transport: transportFunc(func(*http.Request) (*http.Response, error) {
		calls.Add(1)
		return &http.Response{StatusCode: 429, Header: http.Header{"Retry-After": []string{"3600"}}, Body: io.NopCloser(strings.NewReader(""))}, nil
	})}
	svc := Service{C: Config{Discord: "https://discord.com/api/webhooks/test", Threshold: 80, Interval: time.Minute}, Store: s, Client: client}
	m := Measurement{Account: "a", Provider: "codex", Source: "s", Bucket: "a", Window: "primary", Used: 90, CollectedAt: time.Now()}
	svc.notify(context.Background(), m)
	s.Close()
	s, e = OpenStore(path)
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	svc.Store = s
	m.Bucket = "other"
	svc.notify(context.Background(), m)
	if calls.Load() != 1 {
		t.Fatal("429 cooldown lost on restart")
	}
}

func TestProcessRejectsIdentityChangeDuringCollection(t *testing.T) {
	p := filepath.Join(t.TempDir(), "codex")
	script := `#!/bin/sh
read line
printf '%s\n' '{"id":1,"result":{}}'
read line
read line
printf '%s\n' '{"id":2,"result":{"account":{"type":"chatgpt","email":"fixture@example.invalid"},"workspaceRouting":{"chatgptAccountId":"first"}}}'
read line
printf '%s\n' '{"id":3,"result":` + fixture + `}'
read line
printf '%s\n' '{"id":4,"result":{"account":{"type":"chatgpt","email":"fixture@example.invalid"},"workspaceRouting":{"chatgptAccountId":"second"}}}'
`
	if e := os.WriteFile(p, []byte(script), 0700); e != nil {
		t.Fatal(e)
	}
	ctx, cancel := context.WithTimeout(context.Background(), time.Second)
	defer cancel()
	v, e := CollectCodex(ctx, p)
	if e == nil || len(v.Measurements) != 0 {
		t.Fatal("accepted changed workspace")
	}
}

func TestUncertainRetriesAreBounded(t *testing.T) {
	s, e := OpenStore(filepath.Join(t.TempDir(), "db"))
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	var calls atomic.Int32
	client := &http.Client{Transport: transportFunc(func(*http.Request) (*http.Response, error) { calls.Add(1); return nil, context.DeadlineExceeded })}
	svc := Service{C: Config{Discord: "https://discord.com/api/webhooks/test", Threshold: 80}, Store: s, Client: client}
	m := Measurement{Account: "synthetic", Provider: "codex", Bucket: "codex", Window: "primary", Used: 90, CollectedAt: time.Now()}
	for i := 0; i < 5; i++ {
		svc.notify(context.Background(), m)
		a, e := s.AlertState(key(m), "discord")
		if e != nil {
			t.Fatal(e)
		}
		a.PendingUntil = stamp(time.Now().Add(-time.Hour))
		if e = s.SetAlert(key(m), "discord", a); e != nil {
			t.Fatal(e)
		}
	}
	if calls.Load() != 3 {
		t.Fatalf("unexpected retry count: %d", calls.Load())
	}
}
