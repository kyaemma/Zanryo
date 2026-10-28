package hub

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"testing"
	"time"
)

func fakeDeviceBinary(t *testing.T) string {
	t.Helper()
	p := filepath.Join(t.TempDir(), "fake-codex")
	script := `#!/bin/sh
if [ "$1" = login ]; then
 [ "$2" = --device-auth ] || exit 3
 parent=$(dirname "$CODEX_HOME")
 echo $$ > "$parent/pid"
 printf '\n1. Open this link in your browser and sign in to your account\n   \033[34mhttps://auth.openai.com/codex/device\033[0m\n\n2. Enter this one-time code \033[90m(expires in 15 minutes)\033[0m\n   \033[34mABCD-EFGH\033[0m\n'
 while [ ! -f "$parent/approve" ] && [ ! -f "$parent/reject" ]; do sleep 0.03; done
 [ ! -f "$parent/reject" ] || exit 2
 umask 077
 cat "$parent/approve" > "$CODEX_HOME/auth.json"
 exit 0
fi
[ "$1" = app-server ] || exit 3
identity=$(cat "$CODEX_HOME/auth.json") || exit 1
read line; printf '%s\n' '{"id":1,"result":{}}'
read line; read line
printf '%s\n' "{\"id\":2,\"result\":{\"account\":{\"type\":\"chatgpt\",\"email\":\"$identity@example.invalid\"},\"workspaceRouting\":{\"chatgptAccountId\":\"$identity\"}}}"
read line; printf '%s\n' '{"id":3,"result":{"rateLimits":{"limitId":"codex","primary":{"usedPercent":25,"windowDurationMins":300}}}}'
read line
printf '%s\n' "{\"id\":4,\"result\":{\"account\":{\"type\":\"chatgpt\",\"email\":\"$identity@example.invalid\"},\"workspaceRouting\":{\"chatgptAccountId\":\"$identity\"}}}"
`
	if err := os.WriteFile(p, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	return p
}
func deviceWait(t *testing.T, svc *Service, key, id, state string) deviceView {
	t.Helper()
	deadline := time.Now().Add(4 * time.Second)
	for time.Now().Before(deadline) {
		w := handlerCall(svc.Handler(), "GET", "/v1/codex-sources/"+id+"/login", key, nil)
		var v deviceView
		if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &v) != nil {
			t.Fatalf("status %d %s", w.Code, w.Body.String())
		}
		if v.State == state {
			return v
		}
		time.Sleep(10 * time.Millisecond)
	}
	t.Fatalf("device state did not become %s: %+v", state, svc.deviceStateFromKeyForTest(t, key, id))
	return deviceView{}
}
func (s *Service) deviceStateFromKeyForTest(t *testing.T, key, id string) deviceView {
	t.Helper()
	space, e := s.Store.Authenticate(key)
	if e != nil {
		t.Fatal(e)
	}
	return s.deviceState(space, id)
}
func createDeviceSource(t *testing.T, svc *Service, key, id string) {
	t.Helper()
	w := handlerCall(svc.Handler(), "POST", "/v1/codex-sources", key, map[string]string{"id": id, "label": "test"})
	if w.Code != 201 || strings.Contains(w.Body.String(), svc.C.CodexDataDir) {
		t.Fatalf("create: %d %s", w.Code, w.Body.String())
	}
}
func startDeviceTest(t *testing.T, svc *Service, key, id string) {
	t.Helper()
	w := handlerCall(svc.Handler(), "POST", "/v1/codex-sources/"+id+"/login", key, nil)
	if w.Code != 202 || w.Header().Get("Cache-Control") != "no-store" {
		t.Fatalf("start %d %s", w.Code, w.Body.String())
	}
}
func homeForTest(t *testing.T, svc *Service, key, id string) string {
	t.Helper()
	space, e := svc.Store.Authenticate(key)
	if e != nil {
		t.Fatal(e)
	}
	x, e := svc.Store.managedSource(space, id)
	if e != nil {
		t.Fatal(e)
	}
	h, e := managedHome(svc.C, x)
	if e != nil {
		t.Fatal(e)
	}
	return h
}

func TestDeviceAPIIsolationLifecycleAndRestart(t *testing.T) {
	dir := t.TempDir()
	s, e := OpenStore(filepath.Join(dir, "db"))
	if e != nil {
		t.Fatal(e)
	}
	defer s.Close()
	a, ka := newKey(t, s)
	b, kb := newKey(t, s)
	cfg := Config{CodexDataDir: filepath.Join(dir, "homes"), CodexBinary: fakeDeviceBinary(t), Interval: time.Hour, Timeout: time.Second, Retention: 24 * time.Hour}
	svc := &Service{C: cfg, Store: s}
	defer func() { svc.Close() }()
	createDeviceSource(t, svc, ka, "same")
	createDeviceSource(t, svc, kb, "same")
	createDeviceSource(t, svc, ka, "private")
	if w := handlerCall(svc.Handler(), "GET", "/v1/codex-sources/private", kb, nil); w.Code != 404 {
		t.Fatal("cross-space access", w.Code)
	}
	if w := handlerCall(svc.Handler(), "POST", "/v1/codex-sources/private/login", kb, nil); w.Code != 404 {
		t.Fatal("cross-space launch", w.Code)
	}
	if w := handlerCall(svc.Handler(), "DELETE", "/v1/codex-sources/private/login", kb, nil); w.Code != 404 {
		t.Fatal("cross-space cancellation", w.Code)
	}
	if w := handlerCall(svc.Handler(), "POST", "/v1/codex-sources", "", nil); w.Code != 401 {
		t.Fatal("unauthenticated creation", w.Code)
	}
	if w := handlerCall(svc.Handler(), "POST", "/v1/codex-sources", ka, map[string]string{"id": "same", "label": "other"}); w.Code != 409 {
		t.Fatal("duplicate", w.Code)
	}
	if w := handlerCall(svc.Handler(), "POST", "/v1/codex-sources", ka, map[string]string{"id": "bad", "label": "x", "binary": "/tmp/evil"}); w.Code != 400 {
		t.Fatal("extra field", w.Code)
	}
	startDeviceTest(t, svc, ka, "same")
	startDeviceTest(t, svc, kb, "same")
	if w := handlerCall(svc.Handler(), "POST", "/v1/codex-sources/same/login", ka, nil); w.Code != 409 {
		t.Fatal("simultaneous accepted", w.Code)
	}
	for _, key := range []string{ka, kb} {
		v := deviceWait(t, svc, key, "same", "pending")
		if v.URL != deviceURL || v.Code != "ABCD-EFGH" || v.ExpiresAt == "" {
			t.Fatal(v)
		}
	}
	ha := homeForTest(t, svc, ka, "same")
	hb := homeForTest(t, svc, kb, "same")
	if ha == hb {
		t.Fatal("same session")
	}
	for h, value := range map[string]string{ha: "one", hb: "two"} {
		if e = os.WriteFile(filepath.Join(h, "approve"), []byte(value), 0600); e != nil {
			t.Fatal(e)
		}
	}
	deviceWait(t, svc, ka, "same", "succeeded")
	deviceWait(t, svc, kb, "same", "succeeded")
	for _, p := range []struct{ space, key string }{{a, ka}, {b, kb}} {
		rows, err := s.Latest(p.space, "same", 2*time.Hour)
		if err != nil || len(rows) != 1 || rows[0].Used != 25 {
			t.Fatal(rows, err)
		}
		w := handlerCall(svc.Handler(), "GET", "/v1/codex-sources/same", p.key, nil)
		if strings.Contains(w.Body.String(), dir) || strings.Contains(w.Body.String(), "ABCD-EFGH") || strings.Contains(w.Body.String(), "auth.json") {
			t.Fatal("secret leak", w.Body.String())
		}
	}
	// A failed reconnect preserves the previous credentials and observation.
	os.Remove(filepath.Join(ha, "approve"))
	os.WriteFile(filepath.Join(ha, "reject"), []byte("x"), 0600)
	startDeviceTest(t, svc, ka, "same")
	deviceWait(t, svc, ka, "same", "failed")
	content, err := os.ReadFile(filepath.Join(ha, "auth.json"))
	if err != nil || string(content) != "one" {
		t.Fatal("existing session changed", err)
	}
	// A different identity must not replace the previous session.
	os.Remove(filepath.Join(ha, "reject"))
	os.WriteFile(filepath.Join(ha, "approve"), []byte("different"), 0600)
	startDeviceTest(t, svc, ka, "same")
	v := deviceWait(t, svc, ka, "same", "failed")
	if !strings.Contains(v.Error, "changed") {
		t.Fatal(v)
	}
	content, err = os.ReadFile(filepath.Join(ha, "auth.json"))
	if err != nil || string(content) != "one" {
		t.Fatal("identity switch replaced session")
	}
	// A graceful restart cancels and reaps the child; state is not persisted.
	startDeviceTest(t, svc, ka, "private")
	deviceWait(t, svc, ka, "private", "pending")
	hp := homeForTest(t, svc, ka, "private")
	pidBytes, err := os.ReadFile(filepath.Join(hp, "pid"))
	if err != nil {
		t.Fatal(err)
	}
	var pid int
	fmt.Sscan(string(pidBytes), &pid)
	svc.Close()
	if err = syscall.Kill(pid, 0); !errorsIsNoProcess(err) {
		t.Fatalf("child still alive: %v", err)
	}
	svc = &Service{C: cfg, Store: s}
	if got := deviceWait(t, svc, ka, "private", "idle"); got.Code != "" {
		t.Fatal("code survived restart")
	}
	rows, err := s.Latest(a, "same", 2*time.Hour)
	if err != nil || len(rows) != 1 {
		t.Fatal("lost data on restart")
	}
	svc.pollManaged(context.Background())
	if !svc.isVerified(a, "same") || !svc.isVerified(b, "same") {
		t.Fatal("collection did not resume")
	}
}

func TestDeviceConcurrentStarts(t *testing.T) {
	s := newStore(t)
	_, key := newKey(t, s)
	dir := t.TempDir()
	svc := &Service{C: Config{CodexDataDir: filepath.Join(dir, "homes"), CodexBinary: fakeDeviceBinary(t), Timeout: time.Second}, Store: s}
	defer svc.Close()
	createDeviceSource(t, svc, key, "same")
	var wg sync.WaitGroup
	var accepted, conflicts, other atomic.Int32
	for i := 0; i < 12; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			w := handlerCall(svc.Handler(), "POST", "/v1/codex-sources/same/login", key, nil)
			switch w.Code {
			case 202:
				accepted.Add(1)
			case 409:
				conflicts.Add(1)
			default:
				other.Add(1)
			}
		}()
	}
	wg.Wait()
	if accepted.Load() != 1 || conflicts.Load() != 11 || other.Load() != 0 {
		t.Fatal("concurrent starts", accepted.Load(), conflicts.Load(), other.Load())
	}
	deviceWait(t, svc, key, "same", "pending")
}

func TestDeviceRevocationStopsLogin(t *testing.T) {
	s := newStore(t)
	space, key := newKey(t, s)
	svc := &Service{C: Config{CodexDataDir: filepath.Join(t.TempDir(), "homes"), CodexBinary: fakeDeviceBinary(t), Timeout: time.Second}, Store: s}
	defer svc.Close()
	createDeviceSource(t, svc, key, "source")
	startDeviceTest(t, svc, key, "source")
	deviceWait(t, svc, key, "source", "pending")
	home := homeForTest(t, svc, key, "source")
	pidBytes, err := os.ReadFile(filepath.Join(home, "pid"))
	if err != nil {
		t.Fatal(err)
	}
	var pid int
	if _, err = fmt.Sscan(string(pidBytes), &pid); err != nil || pid <= 0 {
		t.Fatal("invalid pid")
	}
	if err = s.Revoke(space); err != nil {
		t.Fatal(err)
	}
	deadline := time.Now().Add(4 * time.Second)
	for time.Now().Before(deadline) && !errorsIsNoProcess(syscall.Kill(pid, 0)) {
		time.Sleep(20 * time.Millisecond)
	}
	if err = syscall.Kill(pid, 0); !errorsIsNoProcess(err) {
		t.Fatal("revoked login still running", err)
	}
	if w := handlerCall(svc.Handler(), "GET", "/v1/codex-sources/source/login", key, nil); w.Code != 401 {
		t.Fatal("revoked key accepted", w.Code)
	}
}
func errorsIsNoProcess(e error) bool { return e == syscall.ESRCH }

func TestDeviceExpiryCancelAndPromptFailure(t *testing.T) {
	s := newStore(t)
	_, key := newKey(t, s)
	dir := t.TempDir()
	cfg := Config{CodexDataDir: filepath.Join(dir, "homes"), CodexBinary: fakeDeviceBinary(t), Timeout: time.Second, Interval: time.Hour, Retention: 24 * time.Hour}
	svc := &Service{C: cfg, Store: s, deviceTTL: 200 * time.Millisecond, deviceStartTimeout: time.Second}
	defer svc.Close()
	createDeviceSource(t, svc, key, "expire")
	startDeviceTest(t, svc, key, "expire")
	deviceWait(t, svc, key, "expire", "pending")
	v := deviceWait(t, svc, key, "expire", "expired")
	if v.Code != "" || v.URL != "" {
		t.Fatal("expired code exposed")
	}
	createDeviceSource(t, svc, key, "cancel")
	startDeviceTest(t, svc, key, "cancel")
	deviceWait(t, svc, key, "cancel", "pending")
	w := handlerCall(svc.Handler(), "DELETE", "/v1/codex-sources/cancel/login", key, nil)
	if w.Code != 200 {
		t.Fatal(w.Code)
	}
	deviceWait(t, svc, key, "cancel", "cancelled")
	if w = handlerCall(svc.Handler(), "DELETE", "/v1/codex-sources/cancel/login", key, nil); w.Code != 409 {
		t.Fatal(w.Code)
	}
	if _, err := readDevicePrompt(strings.NewReader("1. Open this link in your browser and sign in to your account\nhttps://evil.invalid\n")); err == nil {
		t.Fatal("unsafe URL accepted")
	}
}
