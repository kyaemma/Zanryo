package hub

import (
	"context"
	"os"
	"strings"
	"testing"
	"time"
)

const sampleClaudeScreen = `
  Current session
       0% used
  Resets 9:19pm (UTC)
  Current week (all models)
       58% used
  Resets Oct 31, 4:59pm (UTC)
  Usage credits
  Esc to cancel
`

func TestClaudeParse(t *testing.T) {
	now := time.Date(2026, 10, 30, 16, 30, 0, 0, time.UTC)
	m, err := parseClaudeScreen(sampleClaudeScreen, now)
	if err != nil || len(m) != 2 {
		t.Fatalf("parse: %v", err)
	}
	if m[0].Used != 0 || m[1].Used != 58 || m[0].ResetsAt.Format(time.RFC3339) != "2026-10-30T21:19:00Z" || m[1].ResetsAt.Format(time.RFC3339) != "2026-10-31T16:59:00Z" {
		t.Fatalf("wrong measurements: %+v", m)
	}
	for _, s := range []string{sampleClaudeScreen + "\nShowing last-known usage (could not refresh)", strings.Replace(sampleClaudeScreen, "58% used", "158% used", 1), strings.Replace(sampleClaudeScreen, "Resets Oct 31, 4:59pm (UTC)", "", 1), sampleClaudeScreen + "\nCurrent week (other)", strings.Replace(sampleClaudeScreen, "58% used", "58.5% used", 1), strings.Replace(sampleClaudeScreen, "58% used", "-1% used", 1), sampleClaudeScreen + "\nCould not refresh usage data", sampleClaudeScreen + "\nPartial usage data", sampleClaudeScreen + "\nUnexpected warning"} {
		if _, e := parseClaudeScreen(s, now); e == nil {
			t.Fatal("unsafe screen accepted")
		}
	}
}
func TestLiveClaude(t *testing.T) {
	dir := os.Getenv("ZANRYO_TEST_CLAUDE_DIR")
	if dir == "" {
		t.Skip("no isolated Claude profile")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	binary := os.Getenv("ZANRYO_TEST_CLAUDE_BINARY")
	if binary == "" {
		binary = "claude"
	}
	obs, err := collectClaude(ctx, binary, dir)
	if err != nil {
		t.Fatalf("live collection: %v", err)
	}
	if len(obs.Measurements) != 2 {
		t.Fatal("missing measurements")
	}
	for _, m := range obs.Measurements {
		t.Logf("%s: %.0f%% reset=%v", m.Window, m.Used, m.ResetsAt)
	}
}

func TestClaudeProfileBinding(t *testing.T) {
	store, err := OpenStore(":memory:")
	if err != nil {
		t.Fatal(err)
	}
	defer store.Close()
	a, _, err := store.CreateKey("a")
	if err != nil {
		t.Fatal(err)
	}
	b, _, err := store.CreateKey("b")
	if err != nil {
		t.Fatal(err)
	}
	dir := t.TempDir()
	if err = os.Chmod(dir, 0700); err != nil {
		t.Fatal(err)
	}
	svc := &Service{Store: store, C: Config{ClaudeConfigDir: dir, ClaudeSpace: a.ID, ClaudeSource: "one"}}
	if err = svc.bindClaudeProfile(); err != nil {
		t.Fatal(err)
	}
	if err = svc.bindClaudeProfile(); err != nil {
		t.Fatal(err)
	}
	svc.C.ClaudeSpace = b.ID
	if err = svc.bindClaudeProfile(); err == nil {
		t.Fatal("profile reused in another space")
	}
	svc.C.ClaudeSpace = a.ID
	svc.C.ClaudeSource = "two"
	if err = svc.bindClaudeProfile(); err == nil {
		t.Fatal("profile reused by another source")
	}
}
