//go:build linux

package hub

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"
)

func TestQuotaInterface(t *testing.T) {
	home := t.TempDir()
	exe := filepath.Join(home, "codex")
	script := `#!/bin/sh
[ "$1" = app-server ] && [ "$2" = --listen ] && [ "$3" = stdio:// ] || exit 8
read line; case "$line" in *'"method":"initialize"'*) ;; *) exit 9;; esac
printf '%s\n' '{"id":1,"result":{}}'
read line; [ "$line" = '{"method":"initialized"}' ] || exit 10
read line; [ "$line" = '{"id":2,"method":"account/read","params":{"refreshToken":false}}' ] || exit 11
printf '%s\n' '{"id":2,"result":{"account":{"type":"chatgpt","email":"fake@example.invalid"},"workspaceRouting":{"chatgptAccountId":"fake-workspace"}}}'
read line; [ "$line" = '{"id":3,"method":"account/rateLimits/read"}' ] || exit 12
printf '%s\n' '{"id":3,"result":{"accountId":"fake-workspace","rateLimitsByLimitId":{"codex":{"limitId":"codex","primary":{"usedPercent":25,"windowDurationMins":300,"resetsAt":1900000000}}}}}'
read line; [ "$line" = '{"id":4,"method":"account/read","params":{"refreshToken":false}}' ] || exit 13
printf '%s\n' '{"id":4,"result":{"account":{"type":"chatgpt","email":"fake@example.invalid"},"workspaceRouting":{"chatgptAccountId":"fake-workspace"}}}'
read line; [ "$line" = '{"id":5,"method":"account/read","params":{"refreshToken":false}}' ] || exit 14
printf '%s\n' '{"id":5,"result":{"account":{"type":"chatgpt","email":"fake@example.invalid"},"workspaceRouting":{"chatgptAccountId":"fake-workspace"}}}'
`
	if err := os.WriteFile(exe, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	for _, tc := range []struct {
		name, request string
		good          bool
	}{
		{"quota", quotaRequest, true}, {"arbitrary_rpc", `{"method":"thread/start"}` + "\n", false}, {"prompt", `{"op":"prompt","text":"hello"}` + "\n", false}, {"oversize", strings.Repeat("x", 129) + "\n", false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			server, client := net.Pipe()
			done := make(chan struct{})
			go func() {
				defer close(done)
				defer server.Close()
				serveQuotaConnection(context.Background(), server, exe, home, time.Second, make(chan struct{}, 1), nil)
			}()
			_ = client.SetDeadline(time.Now().Add(2 * time.Second))
			go func() { _, _ = io.WriteString(client, tc.request) }()
			data, err := io.ReadAll(client)
			if err != nil {
				t.Fatal(err)
			}
			client.Close()
			<-done
			var r quotaReply
			if json.Unmarshal(data, &r) != nil {
				t.Fatalf("bad reply: %q", data)
			}
			if tc.good {
				if r.Error != "" || validateQuotaReply(r) != nil || r.Measurements[0].Used != 25 || r.Measurements[0].ResetsAt == nil {
					t.Fatalf("invalid quota reply: %+v", r)
				}
			} else if r.Error == "" || len(r.Measurements) != 0 || r.Identity != "" {
				t.Fatalf("operation accepted: %+v", r)
			}
		})
	}
}

func TestQuotaDisconnectSignalsRestart(t *testing.T) {
	home := t.TempDir()
	exe := filepath.Join(home, "slow")
	if err := os.WriteFile(exe, []byte("#!/bin/sh\nread line\nexec sleep 5\n"), 0700); err != nil {
		t.Fatal(err)
	}
	server, client := net.Pipe()
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	defer server.Close()
	fatal := make(chan struct{})
	var once sync.Once
	done := make(chan struct{})
	go func() {
		defer close(done)
		serveQuotaConnection(ctx, server, exe, home, 3*time.Second, make(chan struct{}, 1), func() { once.Do(func() { close(fatal) }) })
	}()
	if _, err := io.WriteString(client, quotaRequest); err != nil {
		t.Fatal(err)
	}
	client.Close()
	select {
	case <-fatal:
	case <-time.After(time.Second):
		t.Fatal("client disconnect did not request service restart")
	}
	select {
	case <-done:
	case <-time.After(2 * time.Second):
		t.Fatal("canceled collector did not finish")
	}
}

func TestQuotaSuccessSignalsRestart(t *testing.T) {
	exe := quotaIdentityFixture(t, `"accountId":"first",`, "first", "fixture@example.invalid")
	server, client := net.Pipe()
	defer client.Close()
	fatal := make(chan struct{})
	done := make(chan struct{})
	go func() {
		defer close(done)
		defer server.Close()
		serveQuotaConnection(context.Background(), server, exe, t.TempDir(), time.Second, make(chan struct{}, 1), func() { close(fatal) })
	}()
	_ = client.SetDeadline(time.Now().Add(2 * time.Second))
	if _, err := io.WriteString(client, quotaRequest); err != nil {
		t.Fatal(err)
	}
	data, err := io.ReadAll(client)
	if err != nil {
		t.Fatal(err)
	}
	<-done
	var reply quotaReply
	if json.Unmarshal(data, &reply) != nil || validateQuotaReply(reply) != nil {
		t.Fatalf("quota response invalid: %q", data)
	}
	select {
	case <-fatal:
	default:
		t.Fatal("successful read did not request service restart")
	}
}

func TestQuotaPostCollectionValidationSignalsRestart(t *testing.T) {
	exe := quotaIdentityFixture(t, `"accountId":"first",`, "first", "fixture@example.invalid")
	byID := make(map[string]any)
	for i := 0; i < 33; i++ {
		id := fmt.Sprintf("codex-%02d", i)
		byID[id] = map[string]any{"limitId": id, "primary": map[string]any{"usedPercent": 25, "windowDurationMins": 300}}
	}
	large, err := json.Marshal(map[string]any{"rateLimitsByLimitId": byID})
	if err != nil {
		t.Fatal(err)
	}
	script, err := os.ReadFile(exe)
	if err != nil {
		t.Fatal(err)
	}
	modified := strings.Replace(string(script), fixture[1:], string(large[1:]), 1)
	if modified == string(script) {
		t.Fatal("fixture replacement failed")
	}
	if err := os.WriteFile(exe, []byte(modified), 0700); err != nil {
		t.Fatal(err)
	}
	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
	defer cancel()
	obs, err := CollectCodex(ctx, exe)
	if err != nil || len(obs.Measurements) != 33 {
		t.Fatalf("fixture did not reach post-collection validation: %v, %d windows", err, len(obs.Measurements))
	}
	server, client := net.Pipe()
	defer client.Close()
	fatal := make(chan struct{})
	done := make(chan struct{})
	go func() {
		defer close(done)
		defer server.Close()
		serveQuotaConnection(context.Background(), server, exe, t.TempDir(), 2*time.Second, make(chan struct{}, 1), func() { close(fatal) })
	}()
	_ = client.SetDeadline(time.Now().Add(3 * time.Second))
	if _, err := io.WriteString(client, quotaRequest); err != nil {
		t.Fatal(err)
	}
	data, err := io.ReadAll(client)
	if err != nil {
		t.Fatal(err)
	}
	<-done
	var reply quotaReply
	if json.Unmarshal(data, &reply) != nil || reply.Error != "collection_failed" || len(reply.Measurements) != 0 || reply.Identity != "" {
		t.Fatalf("rejected quota became success: %q", data)
	}
	select {
	case <-fatal:
	default:
		t.Fatal("post-collection validation failure did not request restart")
	}
}

func TestQuotaInterfaceTimeoutAndCancel(t *testing.T) {
	home := t.TempDir()
	exe := filepath.Join(home, "slow")
	if err := os.WriteFile(exe, []byte("#!/bin/sh\nread line\nexec sleep 5\n"), 0700); err != nil {
		t.Fatal(err)
	}
	for _, mode := range []string{"timeout", "cancel"} {
		t.Run(mode, func(t *testing.T) {
			server, client := net.Pipe()
			defer client.Close()
			done := make(chan struct{})
			parent, cancel := context.WithCancel(context.Background())
			go func() {
				defer close(done)
				defer server.Close()
				serveQuotaConnection(parent, server, exe, home, time.Second, make(chan struct{}, 1), nil)
			}()
			_, _ = io.WriteString(client, quotaRequest)
			if mode == "cancel" {
				cancel()
			} else {
				defer cancel()
			}
			_ = client.SetReadDeadline(time.Now().Add(3 * time.Second))
			data, _ := io.ReadAll(client)
			<-done
			var r quotaReply
			_ = json.Unmarshal(data, &r)
			if r.Error == "" || len(r.Measurements) > 0 {
				t.Fatalf("false success: %q", data)
			}
		})
	}
}

// Invoked only by the disposable two-UID container proof.
func TestIsolatedClientExternal(t *testing.T) {
	socket := os.Getenv("ZANRYO_TEST_ISOLATED_SOCKET")
	if socket == "" {
		t.Skip("requires disposable two-UID fixture")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 3*time.Second)
	defer cancel()
	obs, err := CollectIsolatedCodex(ctx, socket, 2001)
	if err != nil || len(obs.Measurements) != 1 || obs.Measurements[0].Used != 27 || obs.identity != `["proof@example.invalid","proof-workspace"]` {
		t.Fatalf("isolated client failed: %v %+v", err, obs)
	}
}
