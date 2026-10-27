package hub

import (
	"context"
	"os"
	"path/filepath"
	"testing"
	"time"
)

const fixture = `{"rateLimitsByLimitId":{"codex":{"limitId":"codex","primary":{"usedPercent":25,"windowDurationMins":300,"resetsAt":1900000000}}}}`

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
