package hub

import (
	"bytes"
	"context"
	"errors"
	"log"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
	"time"
)

// Antigravity stopped reporting its "3p" pool: the Hub kept the old windows, so the source
// stayed stale and the passed reset of a window never read again triggered a read every minute.
func TestHubSourceDropsWindowsNoLongerReported(t *testing.T) {
	s := newStore(t)
	space, _ := newKey(t, s)
	now := time.Now().UTC()
	earlier, passed, future := now.Add(-2*time.Hour), now.Add(-time.Minute), now.Add(4*time.Hour)
	window := func(bucket string, at time.Time, reset *time.Time) Measurement {
		// The legacy collector used here records its failures as codex.
		return Measurement{Provider: "codex", Bucket: bucket, Window: "5h", Kind: "subscription", WindowMinutes: 300, Unit: "percent", Used: 10, Remaining: 90, CollectedAt: at, ResetsAt: reset}
	}
	obs := Observation{identity: "synthetic", Measurements: []Measurement{window("gemini", earlier, &future), window("claude-gpt", earlier, &passed)}}
	var failure error
	svc := Service{C: Config{Enabled: true, CodexSpace: space, CodexSource: "agy", CodexLabel: "Antigravity", Interval: 15 * time.Minute, Timeout: time.Second, Retention: 24 * time.Hour}, Store: s,
		Collect: func(context.Context, string) (Observation, error) { return obs, failure }}
	svc.poll(context.Background())
	if !svc.resetPassed(space, "agy") {
		t.Fatal("a reset passed after the last read must be read again")
	}

	obs = Observation{identity: "synthetic", Measurements: []Measurement{window("gemini", now, &future)}}
	svc.poll(context.Background())
	rows, err := s.Latest(space, "agy", time.Hour)
	if err != nil || len(rows) != 1 || rows[0].Bucket != "gemini" || rows[0].Status != "ok" {
		t.Fatalf("vanished window still shown: %+v %v", rows, err)
	}
	if svc.resetPassed(space, "agy") {
		t.Fatal("a window no longer reported keeps asking for reads")
	}

	failure = errors.New("safe failure")
	svc.poll(context.Background())
	rows, err = s.Latest(space, "agy", time.Hour)
	if err != nil || len(rows) != 1 || rows[0].Bucket != "gemini" || rows[0].Status != "stale" || rows[0].Error == "" {
		t.Fatalf("failed read: %+v %v", rows, err)
	}
}

// Grok failed for a day after its weekly reset: the passed reset asked for a read every minute.
func TestResetRereadsStopAfterAWhile(t *testing.T) {
	s := newStore(t)
	space, _ := newKey(t, s)
	now := time.Now().UTC()
	reset := now.Add(-2 * time.Minute)
	svc := Service{C: Config{Enabled: true, CodexSpace: space, CodexSource: "grok", CodexLabel: "Grok", Interval: 15 * time.Minute, Timeout: time.Second, Retention: 24 * time.Hour}, Store: s,
		Collect: func(context.Context, string) (Observation, error) {
			return Observation{identity: "synthetic", Measurements: []Measurement{{Provider: "grok", Bucket: "grok_included", Window: "weekly", Kind: "subscription", WindowMinutes: 10080, Unit: "percent", Used: 40, Remaining: 60, CollectedAt: now.Add(-time.Hour), ResetsAt: &reset}}}, nil
		}}
	svc.poll(context.Background())
	if !svc.resetPassed(space, "grok") {
		t.Fatal("a reset just passed is read again")
	}
	reset = now.Add(-resetRetryFor - time.Minute)
	svc.poll(context.Background())
	if svc.resetPassed(space, "grok") {
		t.Fatal("a reset passed long ago still asks for a read every minute")
	}
}

func TestCollectionLog(t *testing.T) {
	var out bytes.Buffer
	writer, flags := log.Writer(), log.Flags()
	log.SetOutput(&out)
	log.SetFlags(0)
	defer func() { log.SetOutput(writer); log.SetFlags(flags) }()
	var c collectionLog
	start := time.Date(2026, 11, 30, 13, 22, 0, 0, time.UTC)
	c.failed("s", "39f5bc2a-882e", "grok", "Grok Build 2", "grok quota unavailable", true, start)
	c.failed("s", "39f5bc2a-882e", "grok", "Grok Build 2", "grok quota unavailable", false, start.Add(15*time.Minute))
	c.failed("s", "39f5bc2a-882e", "grok", "Grok Build 2", "grok quota unavailable", false, start.Add(time.Hour+time.Minute))
	c.failed("s", "39f5bc2a-882e", "grok", "Grok Build 2", "provider CLI unavailable", false, start.Add(2*time.Hour))
	c.succeeded("s", "39f5bc2a-882e", "grok", "Grok Build 2", start.Add(22*time.Hour))
	c.succeeded("s", "39f5bc2a-882e", "grok", "Grok Build 2", start.Add(23*time.Hour))
	windowsChanged("0ce5ed01-91b3", "antigravity", "Antigravity", []string{"3p/5h", "gemini/5h"}, []string{"gemini/5h"})
	windowsChanged("0ce5ed01-91b3", "antigravity", "Antigravity", []string{"gemini/5h"}, []string{"gemini/5h"})
	windowsChanged("0ce5ed01-91b3", "antigravity", "Antigravity", nil, []string{"gemini/5h"})
	want := []string{
		`collection: grok "Grok Build 2" (39f5bc2a) read failed (last values kept, retrying): grok quota unavailable`,
		`collection: grok "Grok Build 2" (39f5bc2a) still failing for 1h1m0s: grok quota unavailable`,
		`collection: grok "Grok Build 2" (39f5bc2a) still failing for 2h0m0s, new error: provider CLI unavailable`,
		`collection: grok "Grok Build 2" (39f5bc2a) read again after 22h0m0s of failures`,
		`collection: antigravity "Antigravity" (0ce5ed01) windows changed: no longer reported 3p/5h`,
	}
	if got := strings.Split(strings.TrimSpace(out.String()), "\n"); strings.Join(got, "\n") != strings.Join(want, "\n") {
		t.Fatalf("log:\n%s", out.String())
	}
}

// A read that cannot start (CLI missing) used to return before reportFailure: nothing was
// recorded on the source nor logged, and pollProviders ignores the returned error.
func TestProviderPreparationFailureIsReported(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("private profile permissions require Unix")
	}
	dir := t.TempDir()
	s, err := OpenStore(filepath.Join(dir, "hub.db"))
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	space, key := newKey(t, s)
	c := Config{ProviderDataDir: filepath.Join(dir, "profiles"), ProviderToolsDir: filepath.Join(dir, "tools"), GrokBinary: filepath.Join(dir, "missing-grok"), Timeout: time.Second, Interval: time.Hour, Retention: 24 * time.Hour}
	svc := &Service{C: c, Store: s}
	if w := handlerCall(svc.Handler(), "POST", "/v1/provider-sources", key, map[string]string{"id": "grok-a", "label": "Grok", "provider": "grok"}); w.Code != 201 {
		t.Fatalf("create: %d %s", w.Code, w.Body.String())
	}
	x, err := s.providerSource(space, "grok-a")
	if err != nil {
		t.Fatal(err)
	}
	var out bytes.Buffer
	writer, flags := log.Writer(), log.Flags()
	log.SetOutput(&out)
	log.SetFlags(0)
	defer func() { log.SetOutput(writer); log.SetFlags(flags) }()
	if err = svc.collectProvider(scheduled(context.Background()), x); err == nil || err.Error() != "provider CLI unavailable" {
		t.Fatalf("missing CLI: %v", err)
	}
	x, err = s.providerSource(space, "grok-a")
	if err != nil || x.Error != "provider CLI unavailable" || svc.isVerified(space, "grok-a") {
		t.Fatalf("failure not recorded: %+v %v", x, err)
	}
	if !strings.Contains(out.String(), `collection: grok "Grok" (grok-a) read failed: provider CLI unavailable`) {
		t.Fatalf("failure not logged: %q", out.String())
	}
}
