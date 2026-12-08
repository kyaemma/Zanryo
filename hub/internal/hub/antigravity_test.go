package hub

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"
)

const agyUsageFixture = `{"status":"SUCCESS","num_turns":0,"command":{"name":"usage","data":{"groups":[
	{"name":"Gemini Models","buckets":[
		{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.4,"reset_time":"2026-11-07T12:00:00Z"},
		{"id":"gemini-5h","window":"5h","remaining_fraction":0}]},
	{"name":"Claude and GPT models","buckets":[
		{"id":"3p-weekly","window":"weekly"},
		{"id":"3p-custom","window":"custom","remaining_fraction":0.25}]}
]}}}`

func TestParseAgyUsage(t *testing.T) {
	now := time.Date(2026, 11, 6, 0, 0, 0, 0, time.UTC)
	windows, err := parseAgyUsage([]byte(agyUsageFixture), now)
	if err != nil || len(windows) != 3 {
		t.Fatalf("windows=%+v err=%v", windows, err)
	}
	if w := windows[0]; w.Bucket != "gemini" || w.Window != "weekly" || w.WindowMinutes != 10080 || w.Used != 60 || w.ResetsAt == nil {
		t.Fatalf("weekly: %+v", w)
	}
	if w := windows[1]; w.Bucket != "gemini" || w.WindowMinutes != 300 || w.Used != 100 || w.Remaining != 0 {
		t.Fatalf("5h: %+v", w)
	}
	// The pool id is the metric identity (history, alert state, hidden windows, Desktop
	// collector): it stays "3p"; a readable name belongs to the app's display.
	if w := windows[2]; w.Bucket != "3p" || w.WindowMinutes != 0 || w.ResetsAt != nil {
		t.Fatalf("unknown window: %+v", w)
	}
	for name, fixture := range map[string]string{
		"agent turn":     strings.Replace(agyUsageFixture, `"num_turns":0`, `"num_turns":1`, 1),
		"wrong command":  strings.Replace(agyUsageFixture, `"name":"usage"`, `"name":"credits"`, 1),
		"invalid quota":  strings.Replace(agyUsageFixture, "0.4", "1.4", 1),
		"duplicate pool": strings.Replace(agyUsageFixture, `"id":"3p-custom","window":"custom"`, `"id":"gemini-5h","window":"5h"`, 1),
		"invalid reset":  strings.Replace(agyUsageFixture, "2026-11-07T12:00:00Z", "soon", 1),
	} {
		t.Run(name, func(t *testing.T) {
			if _, err := parseAgyUsage([]byte(fixture), now); err == nil {
				t.Fatal("accepted invalid response")
			}
		})
	}
	if _, err := parseAgyUsage([]byte(`{"status":"SUCCESS","num_turns":0,"command":{"name":"usage","data":{"groups":[]}}}`), now); !errors.Is(err, errAgyNoQuota) {
		t.Fatalf("empty quota: %v", err)
	}
	if _, err := parseAgyUsage([]byte(`{"status":"ERROR","error":"Please sign in"}`), now); !errors.Is(err, errAgyAuth) {
		t.Fatalf("missing auth: %v", err)
	}
}

func TestCollectAntigravityGuards(t *testing.T) {
	home := t.TempDir()
	settings := filepath.Join(home, ".gemini", "antigravity-cli", "settings.json")
	if err := os.MkdirAll(filepath.Dir(settings), 0700); err != nil {
		t.Fatal(err)
	}
	cli := filepath.Join(t.TempDir(), "agy")
	for _, tt := range []struct {
		name, version, settings, want string
	}{
		{"old version", "1.1.10", `{}`, "1.1.11"},
		{"unknown version", "1.1.11-preview", `{}`, "1.1.11"},
		{"new version", "1.5.3", `{}`, "1.5.2"},
		{"disabled slash commands", "1.4.0", `{"disableSlashCommands":true}`, "slash commands"},
		{"case variant", "1.4.0", `{"DISABLESLASHCOMMANDS":true}`, "slash commands"},
		{"invalid settings", "1.4.0", `{`, "settings invalid"},
		{"API settings", "1.4.0", `{"modelProvider":"gemini"}`, "Google account"},
		{"supported version", "1.5.2", `{"disableSlashCommands":false}`, ""},
	} {
		t.Run(tt.name, func(t *testing.T) {
			if err := os.WriteFile(settings, []byte(tt.settings), 0600); err != nil {
				t.Fatal(err)
			}
			script := "#!/bin/sh\n" +
				"[ \"${AGY_CLI_DISABLE_AUTO_UPDATE:-}\" = true ] || exit 4\n" +
				"if [ \"$1\" = --version ]; then printf '%s\\n' '" + tt.version + "'; exit 0; fi\n" +
				"[ \"$*\" = '-p /usage --output-format json' ] || exit 2\n" +
				"[ -z \"${GEMINI_API_KEY:-}\" ] || exit 3\n" +
				"printf '\\n' >> \"$HOME/usage-called\"\n" +
				"cat <<'JSON'\n" + agyUsageFixture + "\nJSON\n"
			if err := os.WriteFile(cli, []byte(script), 0700); err != nil {
				t.Fatal(err)
			}
			ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
			defer cancel()
			obs, err := collectAntigravity(ctx, cli, home)
			_, called := os.Stat(filepath.Join(home, "usage-called"))
			if tt.want != "" {
				if err == nil || !strings.Contains(err.Error(), tt.want) || !os.IsNotExist(called) {
					t.Fatalf("obs=%+v err=%v launched=%v", obs, err, called == nil)
				}
				return
			}
			if err != nil || len(obs.Measurements) != 3 || !strings.HasPrefix(obs.identity, "antigravity\x00") || called != nil {
				t.Fatalf("obs=%+v err=%v launched=%v", obs, err, called == nil)
			}
		})
	}
}

func TestRunAgyBounds(t *testing.T) {
	dir := t.TempDir()
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	if _, err := runAgy(ctx, "/bin/sh", dir, dir, "-c", "head -c 1048577 /dev/zero"); err == nil || !strings.Contains(err.Error(), "output too large") {
		t.Fatalf("oversized output: %v", err)
	}
	short, stop := context.WithTimeout(context.Background(), 50*time.Millisecond)
	defer stop()
	if _, err := runAgy(short, "/bin/sh", dir, dir, "-c", "sleep 10"); err == nil || !strings.Contains(err.Error(), "timed out") {
		t.Fatalf("deadline: %v", err)
	}
}

func TestAgyEligibilityFailure(t *testing.T) {
	for _, message := range []string{"Eligibility check failed", "Your current account is not eligible for Antigravity"} {
		t.Run(message, func(t *testing.T) {
			const extra = " private-cli-detail"
			reply := `{"status":"ERROR","error":` + strconv.Quote(message+extra) + `}`
			if _, err := parseAgyUsage([]byte(reply), time.Now()); err != errAgyEligibility {
				t.Fatalf("JSON refusal: %v", err)
			}
			dir := t.TempDir()
			ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
			defer cancel()
			for _, fd := range []string{"1", "2"} {
				if _, err := runAgy(ctx, "/bin/sh", dir, dir, "-c", `printf '%s\n' "$1" >&"$2"; exit 1`, "agy", message+extra, fd); err != errAgyEligibility {
					t.Fatalf("CLI failure on fd %s: %v", fd, err)
				}
			}
		})
	}
}

func TestAgyQuotaReadStopsOnLoginPrompt(t *testing.T) {
	dir := t.TempDir()
	bin := filepath.Join(dir, "agy")
	const script = "#!/bin/sh\nprintf '%s\\n' 'Authentication required. Please visit the URL to log in:' >&2\nsleep 10\n"
	if err := os.WriteFile(bin, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	start := time.Now()
	if _, err := runAgy(ctx, bin, dir, dir, "-p", "/usage", "--output-format", "json"); err != errAgyAuth || time.Since(start) >= 2*time.Second {
		t.Fatalf("expected immediate authentication error, got %v after %s", err, time.Since(start))
	}
}

func TestRunAgyStopsDescendantsAfterLeaderExit(t *testing.T) {
	for _, tt := range []struct {
		name, child string
		wantError   bool
	}{
		{"closed pipes", "sleep 10 </dev/null >/dev/null 2>&1", false},
		{"inherited pipes", "sleep 10", true},
	} {
		t.Run(tt.name, func(t *testing.T) {
			dir := t.TempDir()
			ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
			defer cancel()
			script := tt.child + ` & printf '%s' "$!" > child.pid`
			start := time.Now()
			_, err := runAgy(ctx, "/bin/sh", dir, dir, "-c", script)
			if (err != nil) != tt.wantError {
				t.Fatalf("unexpected result: %v", err)
			}
			if time.Since(start) >= 2*time.Second {
				t.Fatal("waiting on inherited pipes exceeded the cleanup bound")
			}
			data, err := os.ReadFile(filepath.Join(dir, "child.pid"))
			if err != nil {
				t.Fatal(err)
			}
			pid, err := strconv.Atoi(string(data))
			if err != nil || pid <= 0 {
				t.Fatalf("invalid child PID: %q", data)
			}
			stat := filepath.Join("/proc", strconv.Itoa(pid), "stat")
			deadline := time.Now().Add(time.Second)
			for {
				data, err := os.ReadFile(stat)
				// A killed orphan can remain a zombie until the host reaps it.
				_, state, found := strings.Cut(string(data), ") ")
				if os.IsNotExist(err) || errors.Is(err, syscall.ESRCH) || found && strings.HasPrefix(state, "Z ") {
					break
				}
				if err != nil || time.Now().After(deadline) {
					t.Fatalf("descendant still running: pid=%d err=%v", pid, err)
				}
				time.Sleep(10 * time.Millisecond)
			}
		})
	}
}
