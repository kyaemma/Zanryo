package hub

import (
	"context"
	"encoding/json"
	"testing"
	"time"
)

func TestScheduledFailureKeepsLastStateDuringGrace(t *testing.T) {
	s := newStore(t)
	space, key := newKey(t, s)
	svc := &Service{C: Config{Interval: time.Hour, Retention: 24 * time.Hour}, Store: s, started: time.Now()}
	h := svc.Handler()
	at := time.Now().Add(-time.Minute)
	m := Measurement{Provider: "claude", Source: "hub-claude", Account: "a", Bucket: "claude", Window: "session", Kind: "subscription", WindowMinutes: 300, Unit: "percent", Used: 30, Remaining: 70, CollectedAt: at}
	if _, _, err := s.SaveObservation(space, "hub-claude", "Claude", "claude", "hub", "e1", at, []Measurement{m}, []byte("x"), 24*time.Hour); err != nil {
		t.Fatal(err)
	}
	svc.setManagedVerified(space, "hub-claude", true)
	status := func() (string, string) {
		var rows []Status
		_ = json.Unmarshal(handlerCall(h, "GET", "/v1/latest?source=hub-claude", key, nil).Body.Bytes(), &rows)
		sources, _ := s.Sources(space)
		return rows[0].Status, sources[0].Error
	}

	// A scheduled read starts and fails: the last state stays, nothing is reported yet.
	svc.setManagedVerified(space, "hub-claude", false)
	if err := svc.reportFailure(scheduled(context.Background()), space, "hub-claude", "Claude", "claude", "temporary"); err != nil {
		t.Fatal(err)
	}
	if st, problem := status(); st != "ok" || problem != "" {
		t.Fatalf("reported during grace: %s %q", st, problem)
	}
	// Still failing after the grace: the source turns stale with its error.
	svc.managedMu.Lock()
	svc.managedUnverified[space+"/hub-claude"] = time.Now().Add(-staleGrace - time.Second)
	svc.managedMu.Unlock()
	if err := svc.reportFailure(scheduled(context.Background()), space, "hub-claude", "Claude", "claude", "still failing"); err != nil {
		t.Fatal(err)
	}
	if st, problem := status(); st != "stale" || problem != "still failing" {
		t.Fatalf("not reported after grace: %s %q", st, problem)
	}
	// A read asked from Desktop reports at once, grace or not.
	svc.setManagedVerified(space, "hub-claude", true)
	svc.setManagedVerified(space, "hub-claude", false)
	if err := svc.reportFailure(context.Background(), space, "hub-claude", "Claude", "claude", "asked"); err != nil {
		t.Fatal(err)
	}
	if _, problem := status(); problem != "asked" {
		t.Fatalf("manual read not reported: %q", problem)
	}
}

func TestResetStaleWaitsForTheNextRead(t *testing.T) {
	now := time.Now()
	reset := func(ago time.Duration, readBefore bool) Measurement {
		r := now.Add(-ago)
		at := r.Add(time.Second)
		if readBefore {
			at = r.Add(-time.Hour)
		}
		return Measurement{CollectedAt: at, ResetsAt: &r}
	}
	if resetStale(reset(time.Minute, true)) {
		t.Fatal("a reset just passed is stale before the Hub reads it again")
	}
	if !resetStale(reset(staleGrace+time.Second, true)) {
		t.Fatal("a reset passed long ago is still fresh")
	}
	if !resetStale(reset(time.Minute, false)) {
		t.Fatal("a fresh read with a past reset is trusted")
	}
	future := now.Add(time.Hour)
	if resetStale(Measurement{CollectedAt: now, ResetsAt: &future}) {
		t.Fatal("future reset stale")
	}
}
