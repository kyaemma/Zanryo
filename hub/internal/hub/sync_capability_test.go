package hub

import (
	"encoding/json"
	"net/http"
	"testing"
	"time"
)

func TestHubAdvertisesUnknownWindowDuration(t *testing.T) {
	store := newStore(t)
	_, key := newKey(t, store)
	service := &Service{C: Config{Interval: 15 * time.Minute, Retention: 24 * time.Hour}, Store: store}
	t.Cleanup(service.Close)
	handler := service.Handler()
	const header = "Zanryo-Observation-Unknown-Duration"

	anonymous := handlerCall(handler, http.MethodGet, "/v1/sources", "", nil)
	if anonymous.Code != http.StatusUnauthorized || anonymous.Header().Get(header) != "" {
		t.Fatalf("unexpected unauthenticated capability response: %d", anonymous.Code)
	}
	advertised := handlerCall(handler, http.MethodGet, "/v1/sources", key, nil)
	var sources []json.RawMessage
	if advertised.Code != http.StatusOK || advertised.Header().Get(header) != "1" || json.Unmarshal(advertised.Body.Bytes(), &sources) != nil {
		t.Fatalf("authenticated sources must advertise support without changing the array response: %d", advertised.Code)
	}

	used := 50.0
	obs := input("mixed-periods", "desktop", "grok", time.Now().UTC(), used)
	obs.Windows = append(obs.Windows, InputWindow{Bucket: "quota", Window: "unknown", Kind: "subscription", Used: &used})
	created := handlerCall(handler, http.MethodPost, "/v1/observations", key, obs)
	if created.Code != http.StatusOK {
		t.Fatalf("supported mixed-duration observation refused: %d %s", created.Code, created.Body)
	}
	latest := handlerCall(handler, http.MethodGet, "/v1/latest", key, nil)
	var windows []Measurement
	if latest.Code != http.StatusOK || json.Unmarshal(latest.Body.Bytes(), &windows) != nil || len(windows) != 2 {
		t.Fatalf("mixed-duration ingestion did not preserve both windows: %d %s", latest.Code, latest.Body)
	}
	durations := make(map[string]int)
	for _, window := range windows {
		durations[window.Window] = window.WindowMinutes
	}
	if unknown, ok := durations["unknown"]; !ok || unknown != 0 || durations["primary"] != 300 {
		t.Fatalf("ingestion altered the declared durations: %v", durations)
	}
}
