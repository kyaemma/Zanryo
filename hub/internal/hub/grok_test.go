package hub

import (
	"context"
	"encoding/json"
	"os"
	"path/filepath"
	"runtime"
	"testing"
	"time"
)

func TestGrokBilling(t *testing.T) {
	now := time.Date(2026, 11, 6, 0, 0, 0, 0, time.UTC)
	data := json.RawMessage(`{"config":{"creditUsagePercent":25.5,"isUnifiedBillingUser":true,"currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","start":"2026-11-01T00:00:00Z","end":"2026-11-08T00:00:00Z"}}}`)
	out, err := parseGrokBilling(data, now)
	if err != nil || len(out) != 1 || out[0].Bucket != "grok_included" || out[0].Window != "weekly" || out[0].WindowMinutes != 10080 || out[0].Remaining != 74.5 {
		t.Fatalf("invalid result: %+v %v", out, err)
	}
	// Observed after a weekly reset: xAI drops creditUsagePercent while nothing is used yet.
	period := func(start, end string) json.RawMessage {
		return json.RawMessage(`{"config":{"currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","start":"` + start + `","end":"` + end + `"},"prepaidBalance":{"val":0},"isUnifiedBillingUser":true}}`)
	}
	reset := time.Date(2026, 11, 30, 13, 17, 22, 0, time.UTC)
	out, err = parseGrokBilling(period("2026-11-30T13:17:22.209+00:00", "2026-12-07T13:17:22.209+00:00"), reset.Add(time.Hour))
	if err != nil || len(out) != 1 || out[0].Used != 0 || out[0].Remaining != 100 || out[0].Window != "weekly" || out[0].ResetsAt == nil {
		t.Fatalf("fresh period without usage: %+v %v", out, err)
	}
	for name, input := range map[string]json.RawMessage{
		"invalid end":   period("2026-11-30T13:17:22Z", "invalid"),
		"invalid start": period("invalid", "2026-12-07T13:17:22Z"),
		"expired":       period("2026-11-23T13:17:22Z", "2026-11-30T13:17:22Z"),
		"not started":   period("2026-12-07T13:17:22Z", "2026-12-14T13:17:22Z"),
		"reversed":      period("2026-12-07T13:17:22Z", "2026-11-30T13:17:22Z"),
		"unknown type":  json.RawMessage(`{"config":{"currentPeriod":{"type":"USAGE_PERIOD_TYPE_DAILY","start":"2026-11-30T13:17:22Z","end":"2026-12-07T13:17:22Z"}}}`),
		"no end":        json.RawMessage(`{"config":{"currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","start":"2026-11-30T13:17:22Z"}}}`),
	} {
		if out, err := parseGrokBilling(input, reset.Add(time.Hour)); err == nil {
			t.Fatalf("%s accepted as 0 %%: %+v", name, out)
		}
	}
	for _, input := range []string{`{}`, `{"config":{}}`, `{"config":{"creditUsagePercent":101}}`, `{"config":{"creditUsagePercent":-1}}`} {
		if _, err := parseGrokBilling(json.RawMessage(input), now); err == nil {
			t.Fatalf("accepted %s", input)
		}
	}
	out, err = parseGrokBilling(json.RawMessage(`{"config":{"creditUsagePercent":0}}`), now)
	if err != nil || out[0].Used != 0 || out[0].WindowMinutes != 0 || out[0].ResetsAt != nil {
		t.Fatalf("unknown data invented: %+v %v", out, err)
	}
	if out[0].Bucket != "grok_included" {
		t.Fatal("pool identity changed when unified status was absent")
	}
}

func TestGrokIdentity(t *testing.T) {
	if _, err := grokIdentity(json.RawMessage(`{"methodId":null,"principalId":null}`)); err == nil || err.Error() != "grok subscription session missing or expired" {
		t.Fatalf("missing session reported as %v", err)
	}
	for _, s := range []string{`{"methodId":"cached_token"}`, `{"methodId":"xai.api_key","principalId":"p"}`} {
		if _, err := grokIdentity(json.RawMessage(s)); err == nil {
			t.Fatal("accepted unverified identity")
		}
	}
	a, _ := grokIdentity(json.RawMessage(`{"methodId":"cached_token","principalId":"p","teamId":"a"}`))
	b, _ := grokIdentity(json.RawMessage(`{"methodId":"cached_token","principalId":"p","teamId":"b"}`))
	if a == b {
		t.Fatal("team not included in identity")
	}
}

func TestGrokMockProcess(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("shell fixture on Linux")
	}
	dir := t.TempDir()
	path := filepath.Join(dir, "grok-mock")
	script := `#!/bin/sh
while IFS= read -r line; do
 case "$line" in
  *initialize*) printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{}}' ;;
  *'"id":2'*) printf '%s\n' '{"jsonrpc":"2.0","id":2,"result":{"methodId":"cached_token","principalId":"p"}}' ;;
  *'"id":3'*) printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"config":{"creditUsagePercent":50}}}' ;;
  *'"id":4'*) printf '%s\n' '{"jsonrpc":"2.0","id":4,"result":{"methodId":"cached_token","principalId":"p"}}' ;;
 esac
done
`
	if err := os.WriteFile(path, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
	defer cancel()
	obs, err := collectGrok(ctx, path, dir)
	if err != nil || len(obs.Measurements) != 1 || obs.Measurements[0].Used != 50 || obs.identity == "" {
		t.Fatalf("mock failed: %+v %v", obs, err)
	}
}

func TestGrokTimeout(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("shell fixture on Linux")
	}
	dir := t.TempDir()
	path := filepath.Join(dir, "grok-slow")
	if err := os.WriteFile(path, []byte("#!/bin/sh\nexec sleep 5\n"), 0700); err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 100*time.Millisecond)
	defer cancel()
	start := time.Now()
	if _, err := collectGrok(ctx, path, dir); err == nil || time.Since(start) > 2*time.Second {
		t.Fatalf("timeout did not stop collection: %v", err)
	}
}

func TestGrokTimeoutKillsDescendant(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("shell fixture on Linux")
	}
	dir := t.TempDir()
	path := filepath.Join(dir, "grok-tree")
	script := "#!/bin/sh\n(sleep 2; printf alive > \"$GROK_HOME/escaped\") &\nprintf started > \"$GROK_HOME/started\"\nwait\n"
	if err := os.WriteFile(path, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 300*time.Millisecond)
	defer cancel()
	if _, err := collectGrok(ctx, path, dir); err == nil {
		t.Fatal("expected timeout")
	}
	if _, err := os.Stat(filepath.Join(dir, "started")); err != nil {
		t.Fatal("child did not start", err)
	}
	time.Sleep(2300 * time.Millisecond)
	if _, err := os.Stat(filepath.Join(dir, "escaped")); !os.IsNotExist(err) {
		t.Fatal("descendant survived timeout", err)
	}
}
