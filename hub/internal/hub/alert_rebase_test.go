package hub

import (
	"context"
	"encoding/json"
	"fmt"
	"strings"
	"testing"
	"time"
)

func setRebaseRule(t *testing.T, s *Service, key, source string, enabled bool, threshold float64) {
	t.Helper()
	w := handlerCall(s.Handler(), "PUT", "/v1/source-alert-rules/"+source, key, sourceAlertRule{source, enabled, threshold})
	if w.Code != 200 {
		t.Fatalf("rule: %d", w.Code)
	}
}

func TestAlertRuleRebaseStableThreshold(t *testing.T) {
	for _, global := range []bool{false, true} {
		for _, thresholds := range [][2]float64{{80, 95}, {95, 80}} {
			t.Run(fmt.Sprintf("global-%v/%g-to-%g", global, thresholds[0], thresholds[1]), func(t *testing.T) {
				s, space, key := newAlertTestService(t, nil)
				client, calls := imageWebhook(t)
				s.Client = client
				s.C.AlertSpace, s.C.Discord, s.C.Threshold = space, discordA, thresholds[0]
				ingestAlert(t, s, key, "baseline", 90)
				before := len(calls.snapshot())
				journal, err := s.Store.Activity(space)
				if err != nil {
					t.Fatal(err)
				}
				if global {
					alertPatch(t, s, key, map[string]any{"threshold": thresholds[1]})
				} else {
					setRebaseRule(t, s, key, "desktop", true, thresholds[1])
				}
				if len(calls.snapshot()) != before {
					t.Fatal("configuration sent a message")
				}
				reopenImageService(t, s)
				ingestAlert(t, s, key, "stable", 90)
				if len(calls.snapshot()) != before {
					t.Fatal("stable quota produced a configuration-only transition")
				}
				current, err := s.Store.Activity(space)
				if err != nil || len(current.Events) != len(journal.Events) {
					t.Fatal("configuration fabricated activity", err)
				}
				// A genuine decrease then increase must still recover and cross the new threshold.
				want := before
				ingestAlert(t, s, key, "low", 70)
				if thresholds[1] == 80 {
					want++
				}
				if len(calls.snapshot()) != want {
					t.Fatal("real recovery lost")
				}
				ingestAlert(t, s, key, "high", 96)
				want++
				if len(calls.snapshot()) != want {
					t.Fatal("real crossing lost")
				}
				ingestAlert(t, s, key, "almost", 99.99)
				if len(calls.snapshot()) != want {
					t.Fatal("rounded exhaustion")
				}
				ingestAlert(t, s, key, "full", 100)
				ingestAlert(t, s, key, "full-again", 100)
				if len(calls.snapshot()) != want+1 {
					t.Fatal("exhaustion or deduplication lost")
				}
				current, err = s.Store.Activity(space)
				if err != nil || current.Events[len(current.Events)-1].Kind != "exhausted" {
					t.Fatal("exhaustion journal", err)
				}
			})
		}
	}
}

func TestAlertRuleRebaseInheritanceMuteAndIsolation(t *testing.T) {
	s, space, key := newAlertTestService(t, nil)
	client, calls := imageWebhook(t)
	s.Client = client
	s.C.AlertSpace, s.C.Discord = space, discordA
	ingestAlert(t, s, key, "seed", 20)
	setRebaseRule(t, s, key, "desktop", false, 95)
	ingestAlert(t, s, key, "muted-high", 100)
	setRebaseRule(t, s, key, "desktop", true, 95)
	ingestAlert(t, s, key, "enabled-stable", 100)
	if len(calls.snapshot()) != 0 {
		t.Fatal("unmute replayed known exhaustion")
	}
	ingestAlert(t, s, key, "lower", 90)
	if len(calls.snapshot()) != 1 {
		t.Fatal("real recovery missing")
	}
	if w := handlerCall(s.Handler(), "DELETE", "/v1/source-alert-rules/desktop", key, nil); w.Code != 200 {
		t.Fatal(w.Code)
	}
	ingestAlert(t, s, key, "inherited-stable", 90)
	if len(calls.snapshot()) != 1 {
		t.Fatal("inheritance manufactured crossing")
	}
	imageObservation(t, s, key, "other-baseline", "explicit", "codex", 20, nil, 300, time.Now().UTC())
	setRebaseRule(t, s, key, "explicit", true, 80)
	imageObservation(t, s, key, "other-high", "explicit", "codex", 90, nil, 300, time.Now().UTC())
	alertPatch(t, s, key, map[string]any{"threshold": 95})
	ingestAlert(t, s, key, "global-stable", 90)
	imageObservation(t, s, key, "other-low", "explicit", "codex", 70, nil, 300, time.Now().UTC())
	if len(calls.snapshot()) != 3 {
		t.Fatal("global change affected explicit source")
	}
	// Same source ID in a separate workspace keeps its own high latch.
	_, otherKey := newKey(t, s.Store)
	alertPatch(t, s, otherKey, map[string]any{"discord_webhook": discordB, "threshold": 80})
	ingestAlert(t, s, otherKey, "foreign-high", 90)
	setRebaseRule(t, s, key, "desktop", true, 99)
	ingestAlert(t, s, otherKey, "foreign-low", 70)
	if len(calls.snapshot()) != 5 {
		t.Fatal("workspace isolation lost")
	}
}

func TestAlertRuleRebasePendingDestinationsAndReset(t *testing.T) {
	s, space, key := newAlertTestService(t, nil)
	client, calls := imageWebhook(t)
	s.Client = client
	alertPatch(t, s, key, map[string]any{"discord_webhook": discordA, "telegram": map[string]string{"token": telegramToken, "chat_id": "@chat_fixture"}})
	oldReset := time.Now().Add(-time.Minute).UTC()
	imageObservation(t, s, key, "baseline", "desktop", "codex", 90, &oldReset, 300, time.Now().Add(-2*time.Minute).UTC())
	latest, err := s.Store.Latest(space, "desktop", time.Hour)
	if err != nil || len(latest) != 1 {
		t.Fatal("baseline", err)
	}
	m := latest[0].Measurement
	c, _, err := s.effectiveAlerts(space)
	if err != nil {
		t.Fatal(err)
	}
	var destinations []string
	reserved := alertState{High: true, Exhausted: true, Cycle: stamp(oldReset), Event: "threshold/" + stamp(oldReset), Attempts: 2, PendingUntil: stamp(time.Now().Add(time.Hour))}
	until := time.Now().Add(2 * time.Hour).UTC()
	for _, d := range alertDestinations(c) {
		hash, err := s.Store.secretHash("destination", space, d.kind, d.identity)
		if err != nil {
			t.Fatal(err)
		}
		destinations = append(destinations, hash)
		if err := s.Store.SetAlert(space, metricKey(m), hash, reserved); err != nil {
			t.Fatal(err)
		}
		if err := s.Store.SetCooldown(space, hash, until, 2); err != nil {
			t.Fatal(err)
		}
	}
	setRebaseRule(t, s, key, "desktop", true, 95)
	reopenImageService(t, s)
	for _, d := range destinations {
		got, err := s.Store.AlertState(space, metricKey(m), d)
		want := reserved
		want.High = false
		want.Exhausted = false // Known below the new threshold, ready for a real future rise.
		if err != nil || got != want {
			t.Fatalf("reservation changed: %+v / %v", got, err)
		}
		at, rate, err := s.Store.Cooldown(space, d)
		if err != nil || !at.Equal(until) || rate != 2 {
			t.Fatal("cooldown changed", err)
		}
	}
	// A later genuine cycle remains blocked until the existing reservation/cooldown expires.
	nextReset := oldReset.Add(5 * time.Hour)
	imageObservation(t, s, key, "new-cycle-blocked", "desktop", "codex", 100, &nextReset, 300, time.Now().UTC())
	if len(calls.snapshot()) != 0 {
		t.Fatal("configuration bypassed send protection")
	}
	for _, d := range destinations {
		a, _ := s.Store.AlertState(space, metricKey(m), d)
		a.PendingUntil = stamp(time.Now().Add(-time.Minute))
		if err := s.Store.SetAlert(space, metricKey(m), d, a); err != nil {
			t.Fatal(err)
		}
		if err := s.Store.SetCooldown(space, d, time.Now().Add(-time.Minute), 2); err != nil {
			t.Fatal(err)
		}
	}
	imageObservation(t, s, key, "new-cycle", "desktop", "codex", 100, &nextReset, 300, time.Now().UTC())
	if len(calls.snapshot()) != 2 {
		t.Fatal("confirmed reset did not rearm both destinations")
	}
	reopenImageService(t, s)
	imageObservation(t, s, key, "stable-cycle", "desktop", "codex", 100, &nextReset, 300, time.Now().UTC())
	if len(calls.snapshot()) != 2 {
		t.Fatal("restart duplicated exhaustion")
	}
}

func TestAlertRuleRebaseStaleAccountsAndUnknown(t *testing.T) {
	s, space, key := newAlertTestService(t, nil)
	client, calls := imageWebhook(t)
	s.Client = client
	s.C.AlertSpace, s.C.Discord = space, discordA
	at := time.Now().Add(-time.Hour).UTC()
	observation := input("stale", "desktop", "codex", at, 90)
	ms, err := observation.Measurements(time.Now())
	if err != nil {
		t.Fatal(err)
	}
	a, b, secondary := ms[0], ms[0], ms[0]
	a.Account, b.Account, b.Used = "account-a", "account-b", 20
	secondary.Account, secondary.Window, secondary.Used = "account-a", "secondary", 99
	if _, _, err := s.Store.SaveObservation(space, "desktop", "desktop", "codex", "client", "stale", at, []Measurement{a, b, secondary}, []byte("synthetic"), s.C.Retention); err != nil {
		t.Fatal(err)
	}
	if err := s.Store.Failure(space, "desktop", "desktop", "codex", "client", "synthetic failure"); err != nil {
		t.Fatal(err)
	}
	setRebaseRule(t, s, key, "desktop", true, 95)
	dest, err := s.Store.secretHash("destination", space, "discord", discordA)
	if err != nil {
		t.Fatal(err)
	}
	for _, m := range []Measurement{a, b} {
		state, err := s.Store.AlertState(space, metricKey(m), dest)
		if err != nil || state.High {
			t.Fatal("stale data became zero or wrong account baseline", err)
		}
		s.notify(context.Background(), space, m)
	}
	secondaryState, err := s.Store.AlertState(space, metricKey(secondary), dest)
	if err != nil || !secondaryState.High {
		t.Fatal("separate window baseline lost", err)
	}
	setRebaseRule(t, s, key, "desktop", true, 80)
	aState, _ := s.Store.AlertState(space, metricKey(a), dest)
	bState, _ := s.Store.AlertState(space, metricKey(b), dest)
	if !aState.High || bState.High || len(calls.snapshot()) != 0 {
		t.Fatal("account baselines mixed or stale sent")
	}
	// A measurement without a used value must not silently become zero.
	var data map[string]any
	raw, _ := json.Marshal(a)
	if err := json.Unmarshal(raw, &data); err != nil {
		t.Fatal(err)
	}
	delete(data, "used")
	raw, _ = json.Marshal(data)
	if _, err := s.Store.db.Exec("UPDATE measurements SET data=? WHERE space=? AND metric=?", string(raw), space, metricKey(a)); err != nil {
		t.Fatal(err)
	}
	setRebaseRule(t, s, key, "desktop", true, 95)
	got, _ := s.Store.AlertState(space, metricKey(a), dest)
	if got != aState {
		t.Fatal("unknown data replaced known state")
	}
}

func TestAlertRuleRebaseNoopAndApplicablePendingRetry(t *testing.T) {
	s, space, key := newAlertTestService(t, nil)
	client, calls := imageWebhook(t)
	s.Client = client
	s.C.AlertSpace, s.C.Discord = space, discordA
	calls.malformed = true
	ingestAlert(t, s, key, "uncertain", 90)
	latest, err := s.Store.Latest(space, "desktop", time.Hour)
	if err != nil || len(latest) != 1 {
		t.Fatal(err)
	}
	d, _ := s.Store.secretHash("destination", space, "discord", discordA)
	k := metricKey(latest[0].Measurement)
	before, _ := s.Store.AlertState(space, k, d)
	setRebaseRule(t, s, key, "desktop", true, 80)
	setRebaseRule(t, s, key, "desktop", true, 80)
	if w := handlerCall(s.Handler(), "DELETE", "/v1/source-alert-rules/desktop", key, nil); w.Code != 200 {
		t.Fatal(w.Code)
	}
	alertPatch(t, s, key, map[string]any{"threshold": 80, "discord_format": "text"})
	// Still above both thresholds: this remains the same uncertain delivery,
	// even across a real policy edit or a mute/unmute round trip.
	setRebaseRule(t, s, key, "desktop", true, 85)
	setRebaseRule(t, s, key, "desktop", false, 85)
	setRebaseRule(t, s, key, "desktop", true, 85)
	if w := handlerCall(s.Handler(), "DELETE", "/v1/source-alert-rules/desktop", key, nil); w.Code != 200 {
		t.Fatal(w.Code)
	}
	alertPatch(t, s, key, map[string]any{"threshold": 85})
	after, _ := s.Store.AlertState(space, k, d)
	if before != after || !strings.HasPrefix(after.Event, "threshold/") || after.Attempts != 1 {
		t.Fatal("no-op erased retry")
	}
	after.PendingUntil = stamp(time.Now().Add(-time.Minute))
	if err := s.Store.SetAlert(space, k, d, after); err != nil {
		t.Fatal(err)
	}
	calls.Lock()
	calls.malformed = false
	calls.Unlock()
	reopenImageService(t, s)
	ingestAlert(t, s, key, "retry", 90)
	if len(calls.snapshot()) != 2 {
		t.Fatal("pending retry lost")
	}
}

func TestV7ToV8AlertRuleRebaseMigration(t *testing.T) {
	s, space, key := newAlertTestService(t, nil)
	client, calls := imageWebhook(t)
	s.Client = client
	alertPatch(t, s, key, map[string]any{"discord_webhook": discordA})
	ingestAlert(t, s, key, "old-high", 90)
	// Only this test's disposable SQLite database is downgraded to a V7 fixture.
	if _, err := s.Store.db.Exec("DROP TABLE managed_source_settings; DROP TABLE managed_providers; DROP TABLE activity_failures; DROP TABLE activity_events; DROP TABLE activity_spaces; DROP TABLE source_alert_rules; PRAGMA user_version=7"); err != nil {
		t.Fatal(err)
	}
	reopenImageService(t, s)
	var version int
	if err := s.Store.db.QueryRow("PRAGMA user_version").Scan(&version); err != nil || version != 10 {
		t.Fatal("migration", version, err)
	}
	setRebaseRule(t, s, key, "desktop", true, 95)
	ingestAlert(t, s, key, "migrated-stable", 90)
	if len(calls.snapshot()) != 1 {
		t.Fatal("migration or policy update replayed")
	}
	w := handlerCall(s.Handler(), "GET", "/v1/alert-settings", key, nil)
	var view alertView
	if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &view) != nil || !view.SourceRulesSupported || !view.ActivitySupported || !view.DiscordConfigured {
		t.Fatal("Desktop-Hub capabilities changed")
	}
	rules, err := s.Store.SourceAlertRules(space)
	if err != nil || len(rules) != 1 || rules[0].Threshold != 95 {
		t.Fatal("V8 rules", err)
	}
}

func TestAlertRuleRebaseWithoutDeliveryState(t *testing.T) {
	s, space, key := newAlertTestService(t, nil)
	client, calls := imageWebhook(t)
	s.Client = client
	// Observation while no destination exists, then muted before configuring one.
	ingestAlert(t, s, key, "known", 100)
	setRebaseRule(t, s, key, "desktop", false, 80)
	alertPatch(t, s, key, map[string]any{"discord_webhook": discordA})
	var states int
	if err := s.Store.db.QueryRow("SELECT count(*) FROM alerts WHERE space=?", space).Scan(&states); err != nil || states != 0 {
		t.Fatal("fixture unexpectedly has delivery state", states, err)
	}
	setRebaseRule(t, s, key, "desktop", true, 80)
	ingestAlert(t, s, key, "stable", 100)
	if len(calls.snapshot()) != 0 {
		t.Fatal("known quota replayed without a prior delivery state")
	}
	ingestAlert(t, s, key, "low", 70)
	ingestAlert(t, s, key, "full", 100)
	if len(calls.snapshot()) != 2 {
		t.Fatal("new observation transitions lost")
	}
}

func TestAlertRuleRebaseExhaustionLatchAndRearm(t *testing.T) {
	s, space, key := newAlertTestService(t, nil)
	client, calls := imageWebhook(t)
	s.Client = client
	s.C.AlertSpace, s.C.Discord = space, discordA
	ingestAlert(t, s, key, "full", 100)
	setRebaseRule(t, s, key, "desktop", true, 95)
	reopenImageService(t, s)
	ingestAlert(t, s, key, "same-full", 100)
	if len(calls.snapshot()) != 1 {
		t.Fatal("threshold change cleared exhaustion latch")
	}
	setRebaseRule(t, s, key, "desktop", false, 95)
	ingestAlert(t, s, key, "muted-low", 20)
	setRebaseRule(t, s, key, "desktop", true, 95)
	ingestAlert(t, s, key, "same-low", 20)
	if len(calls.snapshot()) != 1 {
		t.Fatal("unmute manufactured recovery")
	}
	ingestAlert(t, s, key, "real-high", 99.99)
	ingestAlert(t, s, key, "real-full", 100)
	if len(calls.snapshot()) != 3 {
		t.Fatal("known lower baseline did not rearm exhaustion")
	}
}

func TestAlertRuleRebaseKnownCycleWhileMuted(t *testing.T) {
	s, space, key := newAlertTestService(t, nil)
	client, calls := imageWebhook(t)
	s.Client = client
	s.C.AlertSpace, s.C.Discord = space, discordA
	ingestAlert(t, s, key, "full", 100)
	setRebaseRule(t, s, key, "desktop", false, 80)
	latest, err := s.Store.Latest(space, "desktop", time.Hour)
	if err != nil || len(latest) != 1 {
		t.Fatal(err)
	}
	dest, _ := s.Store.secretHash("destination", space, "discord", discordA)
	metric := metricKey(latest[0].Measurement)
	state, _ := s.Store.AlertState(space, metric, dest)
	// Represent a previously delivered cycle whose deadline has now passed.
	oldReset := time.Now().Add(-time.Minute).UTC()
	state.Cycle = stamp(oldReset)
	if err := s.Store.SetAlert(space, metric, dest, state); err != nil {
		t.Fatal(err)
	}
	nextReset := oldReset.Add(5 * time.Hour)
	imageObservation(t, s, key, "muted-next-cycle", "desktop", "codex", 90, &nextReset, 300, time.Now().UTC())
	setRebaseRule(t, s, key, "desktop", true, 80)
	imageObservation(t, s, key, "stable-next-cycle", "desktop", "codex", 90, &nextReset, 300, time.Now().UTC())
	if len(calls.snapshot()) != 1 {
		t.Fatal("unmute replayed a cycle already observed while muted")
	}
	state, err = s.Store.AlertState(space, metric, dest)
	if err != nil || state.Cycle != stamp(nextReset) || state.Exhausted {
		t.Fatal("confirmed baseline cycle not advanced", err)
	}
	imageObservation(t, s, key, "next-full", "desktop", "codex", 100, &nextReset, 300, time.Now().UTC())
	if len(calls.snapshot()) != 2 {
		t.Fatal("future exhaustion in confirmed cycle lost")
	}
}

func TestAlertRuleRebaseRejectsOldAndFailedObservations(t *testing.T) {
	s, space, key := newAlertTestService(t, nil)
	client, calls := imageWebhook(t)
	s.Client = client
	s.C.AlertSpace, s.C.Discord = space, discordA
	ingestAlert(t, s, key, "high", 90)
	// A late, lower historical observation must not replace the known 90% baseline.
	old := input("superseded", "desktop", "codex", time.Now().Add(-time.Hour), 20)
	if w := handlerCall(s.Handler(), "POST", "/v1/observations", key, old); w.Code != 200 {
		t.Fatal(w.Code)
	}
	if err := s.Store.Failure(space, "desktop", "desktop", "codex", "client", "synthetic failure"); err != nil {
		t.Fatal(err)
	}
	setRebaseRule(t, s, key, "desktop", true, 95)
	s.retryAlerts(context.Background())
	if len(calls.snapshot()) != 1 {
		t.Fatal("stale/failed observation delivered")
	}
	ingestAlert(t, s, key, "fresh-stable", 90)
	if len(calls.snapshot()) != 1 {
		t.Fatal("fresh stable observation fabricated recovery")
	}
	journal, err := s.Store.Activity(space)
	if err != nil {
		t.Fatal(err)
	}
	for _, event := range journal.Events {
		if event.Kind == "recovery" {
			t.Fatal("historical value or failure fabricated journal recovery")
		}
	}
	// Unknown source quota, including a failed first collection, has no zero baseline.
	if err := s.Store.Failure(space, "unknown", "unknown", "codex", "client", "synthetic failure"); err != nil {
		t.Fatal(err)
	}
	setRebaseRule(t, s, key, "unknown", true, 95)
	var states int
	if err := s.Store.db.QueryRow("SELECT count(*) FROM alerts WHERE space=? AND metric LIKE '%unknown%'", space).Scan(&states); err != nil || states != 0 {
		t.Fatal("unknown quota acquired state", err)
	}
}

func TestAlertRuleRebaseTransactionRollback(t *testing.T) {
	for _, global := range []bool{false, true} {
		t.Run(fmt.Sprintf("global-%v", global), func(t *testing.T) {
			s, space, key := newAlertTestService(t, nil)
			client, calls := imageWebhook(t)
			s.Client = client
			s.C.AlertSpace, s.C.Discord = space, discordA
			ingestAlert(t, s, key, "high", 90)
			// Fail after the configuration write, within the same transaction.
			if _, err := s.Store.db.Exec("CREATE TRIGGER reject_rebase BEFORE UPDATE ON alerts BEGIN SELECT RAISE(ABORT,'synthetic failure'); END"); err != nil {
				t.Fatal(err)
			}
			method, route := "PUT", "/v1/source-alert-rules/desktop"
			var body any = sourceAlertRule{"desktop", true, 95}
			if global {
				method, route, body = "PATCH", "/v1/alert-settings", map[string]any{"threshold": 95}
			}
			w := handlerCall(s.Handler(), method, route, key, body)
			if w.Code != 500 || strings.Contains(w.Body.String(), "synthetic") {
				t.Fatal("storage failure not sanitized", w.Code)
			}
			c, _, err := s.effectiveAlerts(space)
			if err != nil || c.Threshold != 80 {
				t.Fatal("configuration partially committed", err)
			}
			rules, err := s.Store.SourceAlertRules(space)
			if err != nil || len(rules) != 0 {
				t.Fatal("source rule partially committed", err)
			}
			if _, err := s.Store.db.Exec("DROP TRIGGER reject_rebase"); err != nil {
				t.Fatal(err)
			}
			ingestAlert(t, s, key, "real-low", 70)
			if len(calls.snapshot()) != 2 {
				t.Fatal("baseline partially committed")
			}
		})
	}
}
