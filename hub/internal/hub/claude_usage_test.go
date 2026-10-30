package hub

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func TestClaudeInlineBarPercentage(t *testing.T) {
	now := time.Date(2026, 10, 30, 16, 30, 0, 0, time.UTC)
	for _, value := range []string{"0", "58", "100"} {
		screen := strings.Replace(sampleClaudeScreen, "58% used", "████▉          "+value+"% used", 1)
		ms, err := parseClaudeScreen(screen, now)
		if err != nil || len(ms) != 2 {
			t.Fatalf("inline %s: %v", value, err)
		}
		if fmt.Sprint(ms[1].Used) != value || ms[1].Used+ms[1].Remaining != 100 {
			t.Fatalf("wrong inline percentage: %+v", ms[1])
		}
	}
	// Each malformed value must reject the entire observation, including when
	// it follows a genuine bar; it must never be read as an integer suffix.
	for _, line := range []string{
		"████ 58.5% used", "████ -1% used", "████ +1% used", "████ 101% used",
		"████ 158% used", "████ 0058% used", "████ 58% used 59% used",
		"unknown 58% used", "████ 58% used warning", "████58% used",
		"████ 58% used\n59% used", "████ -\n1% used",
	} {
		t.Run(line, func(t *testing.T) {
			screen := strings.Replace(sampleClaudeScreen, "58% used", line, 1)
			if _, err := parseClaudeScreen(screen, now); err == nil {
				t.Fatal("ambiguous percentage accepted")
			}
		})
	}
}

func TestClaudeUsageTransitionAndFreshness(t *testing.T) {
	now := time.Now().UTC()
	// Synthetic UI only: no real Claude process, credentials or provider call.
	screen := fmt.Sprintf("Current session\n0%% used\nResets %s (UTC)\nCurrent week (all models)\n████▉     58%% used\nResets %s (UTC)\nUsage credits\nUsage credits are off · /usage-credits to turn them on\nEsc to cancel\n",
		now.Add(time.Hour).Format("3:04pm"), now.Add(24*time.Hour).Format("Jan 2, 3:04pm"))
	for _, tc := range []struct {
		name   string
		frames []string
		ok     bool
	}{
		{"startup diagnostic disappears", []string{"Background diagnostic: errors\n❯", "Refreshing", screen}, true},
		{"immediate usage", []string{"Refreshing", screen}, true},
		{"startup diagnostic persists", []string{"Background diagnostic: errors\n❯"}, false},
		{"cached screen without refresh", []string{screen}, false},
		{"refresh failed", []string{"Refreshing", screen + "Could not refresh usage data"}, false},
		{"error outside final panel", []string{"Refreshing", "Background diagnostic: errors\n" + screen}, false},
		{"unknown final footer", []string{"Refreshing", screen + "Unexpected warning"}, false},
		{"inline invalid value", []string{"Refreshing", strings.Replace(screen, "58% used", "-1% used", 1)}, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			dir := t.TempDir()
			if err := os.Chmod(dir, 0700); err != nil {
				t.Fatal(err)
			}
			if err := os.Mkdir(filepath.Join(dir, "work"), 0700); err != nil {
				t.Fatal(err)
			}
			bindir := filepath.Join(dir, "bin")
			if err := os.Mkdir(bindir, 0700); err != nil {
				t.Fatal(err)
			}
			bin := filepath.Join(bindir, "fake-claude")
			reviewWrite(t, bin, `#!/bin/sh
[ "$1" = auth ] && [ "$2" = status ] || exit 1
printf '%s\n' '{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"pro","email":"fixture@example.invalid","orgId":"usage-fixture"}'
`, 0700)
			frames, err := json.Marshal(tc.frames)
			if err != nil {
				t.Fatal(err)
			}
			reviewWrite(t, filepath.Join(bindir, "tmux"), fmt.Sprintf(`#!/usr/bin/python3
import pathlib,sys
operation=sys.argv[5]
if operation=="send-keys":
    if sys.argv[6:] != ["-t","collect","/usage","Enter"]: sys.exit(1)
elif operation=="capture-pane":
    p=pathlib.Path(%q)
    n=int(p.read_text())+1 if p.exists() else 1
    p.write_text(str(n))
    frames=%s
    print("❯" if n==1 else frames[min(n-2,len(frames)-1)])
elif operation!="new-session": sys.exit(1)
`, filepath.Join(dir, "captures"), frames), 0700)
			t.Setenv("PATH", bindir+":/usr/bin:/bin")
			ctx, cancel := context.WithTimeout(context.Background(), time.Second)
			defer cancel()
			obs, err := collectClaude(ctx, bin, dir)
			if tc.ok {
				if err != nil || len(obs.Measurements) != 2 || obs.identity == "" {
					t.Fatalf("fresh screen rejected: %v", err)
				}
			} else if err == nil || len(obs.Measurements) != 0 || obs.identity != "" {
				t.Fatal("failed or unrefreshed screen returned an observation")
			}
			unlock, err := lockManagedHome(dir)
			if err != nil {
				t.Fatalf("profile still locked after cleanup: %v", err)
			}
			unlock()
		})
	}
}
