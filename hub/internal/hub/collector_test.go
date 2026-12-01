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

const fixture = `{"rateLimitsByLimitId":{"codex":{"limitId":"codex","primary":{"usedPercent":25,"windowDurationMins":300,"resetsAt":1900000000}}}}`

// All responses are synthetic; the executable never accesses a provider session.
func quotaIdentityFixture(t *testing.T, accountField, finalWorkspace, finalEmail string) string {
	t.Helper()
	p := filepath.Join(t.TempDir(), "codex")
	script := `#!/bin/sh
read line
printf '%s\n' '{"id":1,"result":{}}'
read line
read line
printf '%s\n' '{"id":2,"result":{"account":{"type":"chatgpt","email":"fixture@example.invalid"},"workspaceRouting":{"chatgptAccountId":"first"}}}'
read line
printf '%s\n' '{"id":3,"result":{` + accountField + fixture[1:] + `}'
read line
printf '%s\n' '{"id":4,"result":{"account":{"type":"chatgpt","email":"fixture@example.invalid"},"workspaceRouting":{"chatgptAccountId":"first"}}}'
read line || exit 0
printf '%s\n' '{"id":5,"result":{"account":{"type":"chatgpt","email":"` + finalEmail + `"},"workspaceRouting":{"chatgptAccountId":"` + finalWorkspace + `"}}}'
`
	if err := os.WriteFile(p, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	return p
}

func TestCollectorQuotaIdentity(t *testing.T) {
	for _, tc := range []struct {
		name, field, workspace, email string
		wantError                     bool
	}{
		{"same", `"accountId":"first",`, "first", "fixture@example.invalid", false},
		{"contradictory", `"accountId":"second",`, "first", "fixture@example.invalid", true},
		{"absent", "", "first", "fixture@example.invalid", false},
		{"null", `"accountId":null,`, "first", "fixture@example.invalid", false},
		{"empty", `"accountId":"",`, "first", "fixture@example.invalid", true},
		{"workspace changed on final read", `"accountId":"second",`, "second", "fixture@example.invalid", true},
		{"email changed on final read", `"accountId":"first",`, "first", "other@example.invalid", true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			p := quotaIdentityFixture(t, tc.field, tc.workspace, tc.email)
			ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
			defer cancel()
			obs, err := CollectCodex(ctx, p)
			if tc.wantError {
				if err == nil || !strings.Contains(err.Error(), "identity unverified") {
					t.Fatalf("expected identity error, got %v", err)
				}
				if obs.identity != "" || len(obs.Measurements) != 0 {
					t.Fatal("failed collection returned an observation")
				}
			} else if err != nil || obs.identity == "" || len(obs.Measurements) != 1 || obs.Measurements[0].Used != 25 {
				t.Fatalf("expected valid observation, got %+v, %v", obs, err)
			}
		})
	}
}

func TestCollectorQuotaMismatchDoesNotPublish(t *testing.T) {
	for _, managed := range []bool{false, true} {
		t.Run(fmt.Sprintf("managed=%t", managed), func(t *testing.T) {
			s := newStore(t)
			space, key := newKey(t, s)
			svc := Service{C: Config{CodexSpace: space, CodexSource: "local", CodexLabel: "Local", CodexDataDir: filepath.Join(t.TempDir(), "homes"), Interval: time.Minute, Timeout: 2 * time.Second, Retention: 24 * time.Hour}, Store: s, Collect: CollectCodex}
			svc.C.Enabled = !managed
			if managed {
				if _, err := s.CreateManagedSource(svc.C, space, "local", "Local"); err != nil {
					t.Fatal(err)
				}
			}
			poll := func() {
				if managed {
					x, err := s.managedSource(space, "local")
					if err != nil {
						t.Fatal(err)
					}
					svc.collectManaged(context.Background(), x)
				} else {
					svc.poll(context.Background())
				}
			}
			svc.C.CodexBinary = quotaIdentityFixture(t, `"accountId":"first",`, "first", "fixture@example.invalid")
			poll()
			var before []Status
			w := handlerCall(svc.Handler(), "GET", "/v1/latest", key, nil)
			if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &before) != nil || len(before) != 1 || before[0].Status != "ok" {
				t.Fatal("initial collection failed", w.Body.String())
			}
			svc.C.CodexBinary = quotaIdentityFixture(t, `"accountId":"second",`, "first", "fixture@example.invalid")
			wantError := "identity unverified: quota workspace does not match active account"
			if managed {
				wantError = "Codex collection failed"
			}
			for i := 0; i < 2; i++ {
				poll()
				var after []Status
				w = handlerCall(svc.Handler(), "GET", "/v1/latest", key, nil)
				if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &after) != nil || len(after) != 1 || after[0].Status != "stale" || after[0].Error != wantError {
					t.Fatal("mismatch did not mark old measurement stale", w.Body.String())
				}
				if after[0].CollectedAt != before[0].CollectedAt || after[0].Used != before[0].Used || svc.isVerified(space, "local") {
					t.Fatal("mismatch published or verified a new measurement")
				}
				history, err := s.History(space, "local", 100)
				if err != nil || len(history) != 1 {
					t.Fatal("mismatch wrote history", len(history), err)
				}
			}
		})
	}
}

func TestCollectorFixtures(t *testing.T) {
	ms, e := parseLimits([]byte(fixture), time.Now())
	if e != nil || len(ms) != 1 || ms[0].Remaining != 75 {
		t.Fatal("normalization")
	}
	for _, bad := range []string{`{}`, `{"rateLimits":{"primary":{"usedPercent":101,"windowDurationMins":5}}}`, `{"rateLimits":{"primary":{"windowDurationMins":5}}}`} {
		if _, e = parseLimits([]byte(bad), time.Now()); e == nil {
			t.Fatal("invalid fixture accepted")
		}
	}
	for _, suffix := range []string{"same", "changed"} {
		p := filepath.Join(t.TempDir(), "codex")
		after := "first"
		if suffix == "changed" {
			after = "second"
		}
		script := `#!/bin/sh
read line
printf '%s\n' '{"id":1,"result":{}}'
read line
read line
printf '%s\n' '{"id":2,"result":{"account":{"type":"chatgpt","email":"fixture@example.invalid"},"workspaceRouting":{"chatgptAccountId":"first"}}}'
read line
printf '%s\n' '{"id":3,"result":` + fixture + `}'
read line
printf '%s\n' '{"id":4,"result":{"account":{"type":"chatgpt","email":"fixture@example.invalid"},"workspaceRouting":{"chatgptAccountId":"` + after + `"}}}'
`
		if e = os.WriteFile(p, []byte(script), 0700); e != nil {
			t.Fatal(e)
		}
		ctx, cancel := context.WithTimeout(context.Background(), time.Second)
		v, e := CollectCodex(ctx, p)
		cancel()
		if (e == nil) != (suffix == "same") || suffix == "same" && len(v.Measurements) != 1 {
			t.Fatal("identity switch detection")
		}
	}
	p := filepath.Join(t.TempDir(), "slow")
	os.WriteFile(p, []byte("#!/bin/sh\nexec sleep 10\n"), 0700)
	ctx, cancel := context.WithTimeout(context.Background(), 50*time.Millisecond)
	defer cancel()
	if _, e = CollectCodex(ctx, p); e == nil {
		t.Fatal("timeout accepted")
	}
}

func TestCollectorDiagnostic(t *testing.T) {
	for _, tc := range []struct {
		name, script, want string
		timeout            time.Duration
	}{
		{"permission", "printf 'proc_permission\\n' >&3; exit 1", "phase=initialize adapter=proc_permission", time.Second},
		{"lock", "printf 'lock_busy\\n' >&3; exit 1", "adapter=lock_busy", time.Second},
		{"busy", "printf 'profile_busy\\n' >&3; exit 1", "adapter=profile_busy", time.Second},
		{"exec", "printf 'exec_attempt\\nexec\\n' >&3; exit 1", "adapter=exec", time.Second},
		{"exec_attempt", "printf 'exec_attempt\\n' >&3; read line; exit 1", "error=eof adapter=exec_attempt", time.Second},
		{"profile", "printf 'profile_check\\n' >&3; exit 1", "adapter=profile_check", time.Second},
		{"eof", "read line; echo 'secret-token' >&2; exit 1", "phase=initialize error=eof", time.Second},
		{"bad_response", "read line; echo 'secret-token'", "phase=initialize error=invalid_response", time.Second},
		{"flood", "read line; head -c 131072 /dev/zero >&3; exit 1", "phase=initialize error=eof", time.Second},
		{"invalid_code", "read line; printf 'proc_permission secret-token\\n' >&3; exit 1", "phase=initialize error=eof", time.Second},
		{"timeout", "read line; exec sleep 5", "phase=initialize error=context_deadline", 100 * time.Millisecond},
		{"scanner", "read line; head -c 1048577 /dev/zero | tr '\\000' x", "phase=initialize error=scanner_error", time.Second},
		{"phase", "read line; echo '{\"id\":1,\"result\":{}}'; read line; read line; exit 0", "phase=account_before error=eof", time.Second},
	} {
		t.Run(tc.name, func(t *testing.T) {
			path := filepath.Join(t.TempDir(), "fake")
			if err := os.WriteFile(path, []byte("#!/bin/sh\n"+tc.script+"\n"), 0700); err != nil {
				t.Fatal(err)
			}
			ctx, cancel := context.WithTimeout(context.Background(), tc.timeout)
			defer cancel()
			_, err := CollectCodex(ctx, path)
			if err == nil || !strings.Contains(err.Error(), tc.want) || strings.Contains(err.Error(), "secret-token") {
				t.Fatalf("expected %s, got %v", tc.want, err)
			}
		})
	}
}

func TestLegacyCodexInheritsOnlyItsOperatingEnvironment(t *testing.T) {
	t.Setenv("HOME", "/fixture/home")
	t.Setenv("CODEX_HOME", "/fixture/session")
	t.Setenv("https_proxy", "http://proxy.example.invalid:3128")
	t.Setenv("SSL_CERT_FILE", "/fixture/roots.pem")
	t.Setenv("LANG", "C.UTF-8")
	t.Setenv("ZANRYO_CODEX_DIAG_FD", "9")
	t.Setenv("HUB_DISCORD_WEBHOOK", "unused-fixture")
	t.Setenv("HUB_TELEGRAM_TOKEN", "unused-fixture")
	t.Setenv("OPENAI_API_KEY", "unused-fixture")
	t.Setenv("UNRELATED_ENV", "unused-fixture")
	path := filepath.Join(t.TempDir(), "codex-fixture")
	script := `#!/bin/sh
set -eu
[ "$HOME" = /fixture/home ]
[ "$CODEX_HOME" = /fixture/session ]
[ "$https_proxy" = http://proxy.example.invalid:3128 ]
[ "$SSL_CERT_FILE" = /fixture/roots.pem ]
[ "$LANG" = C.UTF-8 ]
[ "$ZANRYO_CODEX_DIAG_FD" = 3 ]
[ -z "${HUB_DISCORD_WEBHOOK+x}${HUB_TELEGRAM_TOKEN+x}${OPENAI_API_KEY+x}${UNRELATED_ENV+x}" ]
read line
printf '%s\n' '{"id":1,"result":{}}'
read line
read line
printf '%s\n' '{"id":2,"result":{"account":{"type":"chatgpt","email":"fixture@example.invalid"},"workspaceRouting":{"chatgptAccountId":"first"}}}'
read line
printf '%s\n' '{"id":3,"result":` + fixture + `}'
read line
printf '%s\n' '{"id":4,"result":{"account":{"type":"chatgpt","email":"fixture@example.invalid"},"workspaceRouting":{"chatgptAccountId":"first"}}}'
`
	if err := os.WriteFile(path, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithTimeout(context.Background(), time.Second)
	defer cancel()
	if obs, err := CollectCodex(ctx, path); err != nil || len(obs.Measurements) != 1 {
		t.Fatalf("legacy Codex did not receive the expected operating environment: %v", err)
	}
}
