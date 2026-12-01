package hub

import (
	"context"
	"encoding/json"
	"path/filepath"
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

func TestManagedGraceSchedulesFinalAttemptAtRetryCadence(t *testing.T) {
	for _, tc := range []struct {
		name, previousError string
		cadence             time.Duration
	}{
		{name: "regular cadence already due", cadence: 5 * time.Minute},
		{name: "daily cadence", cadence: 24 * time.Hour},
		{name: "daily cadence with previous failure", cadence: 24 * time.Hour, previousError: "previous failure"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			s := newStore(t)
			space, _ := newKey(t, s)
			c := Config{CodexDataDir: filepath.Join(t.TempDir(), "profiles"), Interval: tc.cadence, Retention: 24 * time.Hour}
			const id = "codex-grace"
			if _, err := s.CreateManagedSource(c, space, id, "Codex"); err != nil {
				t.Fatal(err)
			}
			now := time.Now()
			at := now.Add(-10 * time.Minute)
			m := Measurement{Provider: "codex", Source: id, Kind: "subscription", Bucket: "codex", Window: "session", WindowMinutes: 300, Used: 30, Remaining: 70, CollectedAt: at}
			if _, _, err := s.SaveObservation(space, id, "Codex", "codex", "hub", "e1", at, []Measurement{m}, []byte("fixture"), c.Retention); err != nil {
				t.Fatal(err)
			}
			if _, err := s.db.Exec("UPDATE sources SET last_attempt=?,error=? WHERE space=? AND id=?", stamp(at), tc.previousError, space, id); err != nil {
				t.Fatal(err)
			}
			svc := &Service{C: c, Store: s, started: now}
			if !svc.managedDue(space, id) {
				t.Fatal("restart must immediately reverify a managed source")
			}
			svc.setManagedVerified(space, id, false)
			ctx := scheduled(context.Background())
			if err := svc.reportFailure(ctx, space, id, "Codex", "codex", "temporary failure"); err != nil {
				t.Fatal(err)
			}
			key := space + "/" + id
			svc.managedTried[key] = now.Add(-30 * time.Second)
			if svc.managedDue(space, id) {
				t.Error("scheduled a retry before its one-minute interval")
			}
			svc.managedTried[key] = now.Add(-2 * time.Minute)
			if !svc.managedDue(space, id) {
				t.Error("failed to schedule a retry after its one-minute interval")
			}
			svc.managedUnverified[key] = now.Add(-staleGrace - time.Second)
			if !svc.managedDue(space, id) {
				t.Error("failed to schedule the attempt that can make the error visible")
			}
			if err := svc.reportFailure(ctx, space, id, "Codex", "codex", "persistent failure"); err != nil {
				t.Fatal(err)
			}
			detail, err := svc.managedDetail(space, id)
			if err != nil || detail.Error != "persistent failure" {
				t.Fatalf("error not published after grace: %+v %v", detail, err)
			}
			if svc.managedDue(space, id) {
				t.Error("did not return to normal cadence after publishing the error")
			}
		})
	}
}
