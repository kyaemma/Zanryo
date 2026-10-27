package hub

import (
	"context"
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

// Explicit opt-in: reads the existing Codex session and sends alerts only to a local fake.
func TestLiveCodexToAPIAndLocalAlerts(t *testing.T) {
	if os.Getenv("HUB_LIVE_TEST") != "1" {
		t.Skip("requires explicit live quota-read opt-in")
	}
	var messages atomic.Int32
	receiver := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) { messages.Add(1); w.WriteHeader(http.StatusNoContent) }))
	defer receiver.Close()
	client := receiver.Client()
	client.Transport = transportFunc(func(r *http.Request) (*http.Response, error) {
		r.URL.Scheme = "http"
		r.URL.Host = strings.TrimPrefix(receiver.URL, "http://")
		return http.DefaultTransport.RoundTrip(r)
	})
	store, e := OpenStore(filepath.Join(t.TempDir(), "live.db"))
	if e != nil {
		t.Fatal("temporary database unavailable")
	}
	defer store.Close()
	svc := Service{C: Config{Enabled: true, Instance: "live-test", CodexBinary: "codex", Timeout: 30 * time.Second, Interval: 15 * time.Minute, Retention: 24 * time.Hour, Threshold: 0, Discord: "https://discord.com/api/webhooks/test", TelegramToken: "test", TelegramChat: "test"}, Store: store, Client: client, Collect: CollectCodex}
	svc.poll(context.Background())
	diag, e := store.Diagnostic()
	if e != nil || diag["error"] != "" {
		t.Fatalf("live collection failed: %s", diag["error"])
	}
	w := httptest.NewRecorder()
	svc.Handler().ServeHTTP(w, httptest.NewRequest("GET", "/v1/latest", nil))
	var latest []Status
	if e = json.Unmarshal(w.Body.Bytes(), &latest); e != nil || w.Code != 200 || len(latest) == 0 {
		t.Fatal("live API returned no windows")
	}
	for _, v := range latest {
		if v.Status != "ok" || v.Account == "" {
			t.Fatal("live window not verified fresh")
		}
	}
	w = httptest.NewRecorder()
	svc.Handler().ServeHTTP(w, httptest.NewRequest("GET", "/v1/history", nil))
	var history []json.RawMessage
	if json.Unmarshal(w.Body.Bytes(), &history) != nil || len(history) != len(latest) {
		t.Fatal("live history mismatch")
	}
	if messages.Load() != int32(2*len(latest)) {
		t.Fatal("fake notification count mismatch")
	}
	for _, v := range latest {
		svc.notify(context.Background(), v.Measurement)
	}
	if messages.Load() != int32(2*len(latest)) {
		t.Fatal("live alert dedup failed")
	}
	t.Logf("live Codex: verified fresh windows=%d, history=%d, local fake deliveries=%d", len(latest), len(history), messages.Load())
}
