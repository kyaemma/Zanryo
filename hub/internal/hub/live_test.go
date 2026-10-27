package hub

import (
	"context"
	"encoding/json"
	"net/http"
	"os"
	"sync/atomic"
	"testing"
	"time"
)

// Explicit opt-in: reads the existing Codex session and uses only a local fake transport for alerts.
func TestLiveCodexToPrivateAPI(t *testing.T) {
	if os.Getenv("HUB_LIVE_TEST") != "1" {
		t.Skip("requires explicit live quota-read opt-in")
	}
	s := newStore(t)
	space, key := newKey(t, s)
	_, other := newKey(t, s)
	var calls atomic.Int32
	client := &http.Client{Transport: transportFunc(func(*http.Request) (*http.Response, error) {
		calls.Add(1)
		return &http.Response{StatusCode: 204, Header: make(http.Header), Body: http.NoBody}, nil
	})}
	svc := Service{C: Config{Enabled: true, CodexBinary: "codex", CodexSpace: space, CodexSource: "local", CodexLabel: "local", AlertSpace: space, Discord: "https://discord.com/api/webhooks/fixture", Interval: 15 * time.Minute, Timeout: 30 * time.Second, Retention: 24 * time.Hour, Threshold: 0}, Store: s, Client: client, Collect: CollectCodex}
	svc.poll(context.Background())
	w := handlerCall(svc.Handler(), "GET", "/v1/latest", key, nil)
	var v []Status
	if json.Unmarshal(w.Body.Bytes(), &v) != nil || len(v) == 0 {
		t.Fatal("live Codex collection failed or unavailable")
	}
	for _, m := range v {
		if m.Status != "ok" || m.Origin != "hub" || m.Account == "" {
			t.Fatal("live state not fresh")
		}
	}
	w = handlerCall(svc.Handler(), "GET", "/v1/history", key, nil)
	var history []json.RawMessage
	if json.Unmarshal(w.Body.Bytes(), &history) != nil || len(history) != len(v) {
		t.Fatal("live history mismatch")
	}
	w = handlerCall(svc.Handler(), "GET", "/v1/latest", other, nil)
	var isolated []Status
	json.Unmarshal(w.Body.Bytes(), &isolated)
	if len(isolated) != 0 {
		t.Fatal("live data leaked")
	}
	if calls.Load() != int32(len(v)) {
		t.Fatal("local fake notification mismatch")
	}
	t.Logf("live Codex: fresh windows=%d, history=%d, local fake alerts=%d, other space empty", len(v), len(history), calls.Load())
}
