package hub

import (
	"encoding/json"
	"net/http"
	"path/filepath"
	"testing"
	"time"
)

func experienceService(t *testing.T) (*Service, string, string) {
	t.Helper()
	store, err := OpenStore(filepath.Join(t.TempDir(), "hub.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { store.Close() })
	space, key := newKey(t, store)
	return &Service{Store: store, C: Config{Threshold: 80, Interval: 15 * time.Minute, Retention: 30 * 24 * time.Hour}}, space, key
}
func TestSourceRuleIsolationAndNoSideEffect(t *testing.T) {
	svc, _, key := experienceService(t)
	_, other := newKey(t, svc.Store)
	ingestAlert(t, svc, key, "one", 20)
	rule := map[string]any{"source_id": "desktop", "enabled": false, "threshold": 92}
	route := "/v1/source-alert-rules/desktop"
	if w := handlerCall(svc.Handler(), "PUT", route, other, rule); w.Code != 404 {
		t.Fatal("foreign rule", w.Code)
	}
	if w := handlerCall(svc.Handler(), "PUT", route, key, rule); w.Code != 200 {
		t.Fatal("rule failed", w.Code)
	}
	for _, threshold := range []any{0, 101, nil, "90"} {
		rule["threshold"] = threshold
		if w := handlerCall(svc.Handler(), "PUT", route, key, rule); w.Code != 400 {
			t.Fatal("invalid rule accepted", w.Code)
		}
	}
	rule["threshold"] = 92
	rule["enabled"] = nil
	if w := handlerCall(svc.Handler(), "PUT", route, key, rule); w.Code != 400 {
		t.Fatal("null enabled accepted")
	}
	var rules []sourceAlertRule
	w := handlerCall(svc.Handler(), "GET", "/v1/source-alert-rules", key, nil)
	if json.Unmarshal(w.Body.Bytes(), &rules) != nil || len(rules) != 1 || rules[0].Threshold != 92 || rules[0].Enabled {
		t.Fatal("stored rule missing")
	}
	if w := handlerCall(svc.Handler(), "DELETE", route, key, nil); w.Code != 200 {
		t.Fatal("delete failed")
	}
	w = handlerCall(svc.Handler(), "GET", "/v1/alert-settings", key, nil)
	var settings alertView
	if json.Unmarshal(w.Body.Bytes(), &settings) != nil || !settings.SourceRulesSupported || !settings.ActivitySupported || settings.DiscordFormat != "text" {
		t.Fatal("capabilities")
	}
	if w := handlerCall(svc.Handler(), "GET", "/v1/activity", "", nil); w.Code != http.StatusUnauthorized {
		t.Fatal("unauthenticated activity")
	}
}
func TestActivityTransitionsDeduplicationIsolationAndPersistence(t *testing.T) {
	svc, space, key := experienceService(t)
	_, other := newKey(t, svc.Store)
	for i, used := range []float64{20, 85, 85, 100, 100, 30} {
		ingestAlert(t, svc, key, string(rune('a'+i)), used)
	}
	events, err := svc.Store.Activity(space)
	if err != nil {
		t.Fatal(err)
	}
	if len(events.Events) != 3 || events.Events[0].Kind != "threshold" || events.Events[1].Kind != "exhausted" || events.Events[2].Kind != "recovery" {
		t.Fatalf("unexpected events: %+v", events.Events)
	}
	w := handlerCall(svc.Handler(), "GET", "/v1/activity", other, nil)
	var empty activityView
	if json.Unmarshal(w.Body.Bytes(), &empty) != nil || len(empty.Events) != 0 {
		t.Fatal("workspace leak")
	}
	if err := svc.Store.Failure(space, "desktop", "Synthetic", "codex", "client", "synthetic technical error"); err != nil {
		t.Fatal(err)
	}
	if err := svc.Store.Failure(space, "desktop", "Synthetic", "codex", "client", "another error"); err != nil {
		t.Fatal(err)
	}
	ingestAlert(t, svc, key, "restored", 30)
	events, err = svc.Store.Activity(space)
	if err != nil || len(events.Events) != 5 || events.Events[3].Kind != "collection_failed" || events.Events[4].Kind != "collection_restored" {
		t.Fatalf("collection transition: %+v %v", events, err)
	}
	var version int
	if err := svc.Store.db.QueryRow("PRAGMA user_version").Scan(&version); err != nil || version != 8 {
		t.Fatal("migration")
	}
	// Reopen the same actual database; no service or GUI owns the journal.
	var path string
	var seq int
	var name string
	if err := svc.Store.db.QueryRow("PRAGMA database_list").Scan(&seq, &name, &path); err != nil {
		t.Fatal(err)
	}
	svc.Store.Close()
	reopened, err := OpenStore(path)
	if err != nil {
		t.Fatal(err)
	}
	defer reopened.Close()
	saved, err := reopened.Activity(space)
	if err != nil || len(saved.Events) != 5 {
		t.Fatal("journal restart")
	}
}
func TestActivityDoesNotReplayDuplicateOrOldIngestAndBoundsRetention(t *testing.T) {
	svc, space, key := experienceService(t)
	observation := input("same", "desktop", "codex", time.Now().UTC(), 90)
	for i := 0; i < 2; i++ {
		if w := handlerCall(svc.Handler(), "POST", "/v1/observations", key, observation); w.Code != 200 {
			t.Fatal("ingest", w.Code)
		}
	}
	old := input("old", "desktop", "codex", time.Now().Add(-time.Hour).UTC(), 100)
	handlerCall(svc.Handler(), "POST", "/v1/observations", key, old)
	data, err := svc.Store.Activity(space)
	if err != nil || len(data.Events) != 1 {
		t.Fatal("replay")
	}
	tx, err := svc.Store.db.Begin()
	if err != nil {
		t.Fatal(err)
	}
	defer tx.Rollback()
	for i := 0; i < 550; i++ {
		if err := appendActivity(tx, space, activityEvent{SourceID: "desktop", Kind: "threshold", At: time.Now()}); err != nil {
			t.Fatal(err)
		}
	}
	if err := appendActivity(tx, space, activityEvent{SourceID: "desktop", Kind: "threshold", At: time.Now().Add(-31 * 24 * time.Hour)}); err != nil {
		t.Fatal(err)
	}
	if err := pruneActivity(tx, space); err != nil {
		t.Fatal(err)
	}
	if err := tx.Commit(); err != nil {
		t.Fatal(err)
	}
	data, err = svc.Store.Activity(space)
	if err != nil || len(data.Events) != 500 {
		t.Fatal("retention")
	}
}

func TestSourceRuleChangesOnlyItsAutomaticDeliveries(t *testing.T) {
	svc, space, key := experienceService(t)
	client, counts := fakeAlertServer(t)
	svc.Client = client
	svc.C.AlertSpace, svc.C.Discord = space, discordA
	path := "/api/webhooks/100000000000000001/FIXTURE_A"
	ingestAlert(t, svc, key, "seed", 20)
	put := func(enabled bool, threshold float64) {
		t.Helper()
		w := handlerCall(svc.Handler(), "PUT", "/v1/source-alert-rules/desktop", key, map[string]any{"source_id": "desktop", "enabled": enabled, "threshold": threshold})
		if w.Code != 200 {
			t.Fatal("rule", w.Code)
		}
	}
	put(true, 95)
	ingestAlert(t, svc, key, "under-custom", 90)
	if alertCount(counts, path) != 0 {
		t.Fatal("global threshold used instead of source rule")
	}
	w := handlerCall(svc.Handler(), "POST", "/v1/observations", key, input("other-high", "other-source", "codex", time.Now().UTC(), 90))
	if w.Code != 200 || alertCount(counts, path) != 1 {
		t.Fatal("other source affected")
	}
	ingestAlert(t, svc, key, "above-custom", 96)
	if alertCount(counts, path) != 2 {
		t.Fatal("source threshold ignored")
	}
	put(false, 95)
	ingestAlert(t, svc, key, "muted-full", 100)
	if alertCount(counts, path) != 2 {
		t.Fatal("muted source delivered")
	}
	journal, err := svc.Store.Activity(space)
	if err != nil || len(journal.Events) == 0 || journal.Events[len(journal.Events)-1].Kind != "exhausted" {
		t.Fatal("muting stopped observation journal")
	}
	put(true, 95)
	ingestAlert(t, svc, key, "unmuted-full", 100)
	ingestAlert(t, svc, key, "same-full", 100)
	if alertCount(counts, path) != 3 {
		t.Fatal("exhaustion delivery or deduplication")
	}
}
