//go:build linux

package hub

import (
	"context"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
	"time"
)

const claudeStructuredRows = `{"rate_limits_available":true,"rate_limits":{"limits":[
  {"kind":"session","group":"session","percent":0,"resets_at":null},
  {"kind":"weekly_all","group":"weekly","percent":31.25,"resets_at":"2026-11-10T11:23:00Z"},
  {"kind":"weekly_scoped","group":"weekly","percent":75,"scope":{"model":{"display_name":"Fable 5.1"}}},
  {"kind":"weekly_scoped","group":"weekly","percent":null,"scope":{"surface":{"display_name":"Cowork"}}},
  {"kind":"spend","group":"monthly","percent":100}
],"extra_usage":{"is_enabled":true,"utilization":99}}}`

func claudeStructuredFrame(body string) string {
	return `{"type":"system","subtype":"ui_invalidate"}` + "\n" +
		`{"type":"control_response","response":{"request_id":"quota","subtype":"success","response":` + strings.ReplaceAll(body, "\n", " ") + "}}\n"
}

func TestStructuredClaudeCommandKeepsUsageFetch(t *testing.T) {
	cmd := claudeStructuredCommand(context.Background(), "claude", "/profile", "/work")
	env := strings.Join(cmd.Env, "\n")
	if strings.Contains(env, "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC") {
		t.Fatal("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC blocks get_usage rate limits")
	}
	for _, want := range []string{"DISABLE_TELEMETRY=1", "DISABLE_ERROR_REPORTING=1", "DISABLE_AUTOUPDATER=1", "CLAUDE_CONFIG_DIR=/profile"} {
		if !strings.Contains(env, want) {
			t.Fatalf("missing %s in Claude subprocess environment", want)
		}
	}
}

func TestStructuredClaudeWindows(t *testing.T) {
	now := time.Date(2026, 11, 6, 0, 0, 0, 0, time.UTC)
	rows, err := parseClaudeUsageStream(strings.NewReader(claudeStructuredFrame(claudeStructuredRows)), now)
	if err != nil || len(rows) != 3 {
		t.Fatalf("expected three usable windows, got %d: %v", len(rows), err)
	}
	if a, b, c := rows[0], rows[1], rows[2]; a.WindowMinutes != 300 || a.Used != 0 || a.ResetsAt != nil ||
		b.WindowMinutes != 10080 || b.Used != 31.25 || b.Remaining != 68.75 || b.ResetsAt == nil ||
		c.WindowMinutes != 10080 || c.Bucket != "claude-model-fable-5-1" || c.Used != 75 {
		t.Fatalf("unexpected quota mapping: %+v", rows)
	}
}

func TestStructuredClaudeRejectsFallbackAndInvalidProtocol(t *testing.T) {
	now := time.Date(2026, 11, 6, 0, 0, 0, 0, time.UTC)
	for _, tc := range []struct{ name, stream string }{
		{"anonymous", claudeStructuredFrame(`{"rate_limits_available":false,"rate_limits":null}`)},
		{"provider unavailable", claudeStructuredFrame(`{"rate_limits_available":true,"rate_limits":null}`)},
		{"seeded fallback", claudeStructuredFrame(`{"rate_limits_available":true,"rate_limits":{"five_hour":{"utilization":20}}}`)},
		{"missing quota", claudeStructuredFrame(`{"rate_limits_available":true,"rate_limits":{"limits":[]}}`)},
		{"out of range", claudeStructuredFrame(strings.Replace(claudeStructuredRows, `31.25`, `101`, 1))},
		{"duplicate", claudeStructuredFrame(strings.Replace(claudeStructuredRows, `"kind":"spend","group":"monthly"`, `"kind":"weekly_all","group":"weekly"`, 1))},
		{"unreadable reset", claudeStructuredFrame(strings.Replace(claudeStructuredRows, `2026-11-10T11:23:00Z`, `unknown`, 1))},
		{"wrong request", strings.Replace(claudeStructuredFrame(claudeStructuredRows), `"quota"`, `"other"`, 1)},
		{"error response", `{"type":"control_response","response":{"request_id":"quota","subtype":"error","error":"unsupported"}}`},
		{"malformed", "plain text output\n"},
		{"overflow", claudeStructuredFrame(claudeStructuredRows) + strings.Repeat(" ", claudeUsageOutputLimit)},
	} {
		t.Run(tc.name, func(t *testing.T) {
			if _, err := parseClaudeUsageStream(strings.NewReader(tc.stream), now); err == nil {
				t.Fatal("accepted unverified Claude quota")
			}
		})
	}
}

func TestStructuredClaudeSupervisor(t *testing.T) {
	for _, scenario := range []string{"valid", "changed", "timeout"} {
		t.Run(scenario, func(t *testing.T) {
			profile := t.TempDir()
			if err := os.Chmod(profile, 0700); err != nil {
				t.Fatal(err)
			}
			bin := filepath.Join(t.TempDir(), "claude")
			script := `#!/bin/sh
set -eu
if [ "$1 $2 $3 $4" = "--safe-mode auth status --json" ]; then
  org=org-example
  if [ -f "$CLAUDE_CONFIG_DIR/changed" ]; then org=org-other; fi
  printf '{"loggedIn":true,"authMethod":"claude.ai","email":"fixture@example.invalid","orgId":"%s"}\n' "$org"
  exit 0
fi
[ "$1" = "--print" ]
test -z "${ANTHROPIC_API_KEY:-}"
IFS= read -r request
[ "$request" = '` + strings.TrimSpace(claudeUsageRequest) + `' ]
if [ "` + scenario + `" = "changed" ]; then touch "$CLAUDE_CONFIG_DIR/changed"; fi
if [ "` + scenario + `" = "timeout" ]; then
  sleep 30 &
  printf '%s' "$!" > "$CLAUDE_CONFIG_DIR/pid"
  wait
fi
cat <<'JSON'
` + claudeStructuredFrame(strings.ReplaceAll(claudeStructuredRows, `2026-11-10T11:23:00Z`, time.Now().UTC().Add(time.Hour).Format(time.RFC3339))) + `JSON
`
			if err := os.WriteFile(bin, []byte(script), 0700); err != nil {
				t.Fatal(err)
			}
			t.Setenv("ANTHROPIC_API_KEY", "fixture-do-not-forward")
			timeout := 5 * time.Second
			if scenario == "timeout" {
				timeout = 700 * time.Millisecond
			}
			ctx, cancel := context.WithTimeout(context.Background(), timeout)
			defer cancel()
			got, err := collectClaudeStructured(ctx, bin, profile)
			if scenario != "valid" {
				if err == nil || len(got.Measurements) != 0 {
					t.Fatalf("unverified run published a measure: %v", err)
				}
				if scenario == "changed" && err.Error() != "Claude identity changed during collection" {
					t.Fatalf("did not detect the account change: %v", err)
				}
				if scenario == "timeout" {
					data, err := os.ReadFile(filepath.Join(profile, "pid"))
					if err != nil {
						t.Fatalf("fixture did not reach the usage request: %v", err)
					}
					pid, err := strconv.Atoi(string(data))
					if err != nil || pid <= 0 {
						t.Fatalf("invalid fixture child PID: %v", err)
					}
					requireReaped(t, pid)
				}
				return
			}
			if err != nil || len(got.Measurements) != 3 || got.identity != `["claude","fixture@example.invalid","org-example"]` {
				t.Fatalf("verified collection failed: %v", err)
			}
		})
	}
}
