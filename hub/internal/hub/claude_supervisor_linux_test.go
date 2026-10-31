package hub

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"syscall"
	"testing"
	"time"
	"unsafe"
)

func requireReaped(t *testing.T, pid int) {
	t.Helper()
	if _, err := os.Stat(fmt.Sprintf("/proc/%d", pid)); !os.IsNotExist(err) {
		t.Errorf("owned process %d was not reaped: %v", pid, err)
	}
}

func TestClaudeSupervisorTimeoutAndIsolation(t *testing.T) {
	// A sibling process must survive cleanup; the Hub's own subreaper bit must
	// remain unchanged. Only each private reexecution may change its bit.
	getSubreaper := func() int32 {
		var v int32
		_, _, err := syscall.Syscall6(syscall.SYS_PRCTL, 37, uintptr(unsafe.Pointer(&v)), 0, 0, 0, 0)
		if err != 0 {
			t.Fatal(err)
		}
		return v
	}
	before := getSubreaper()
	foreign := exec.Command("/usr/bin/python3", "-c", "import signal; signal.pause()")
	if err := foreign.Start(); err != nil {
		t.Fatal(err)
	}
	defer func() { _ = foreign.Process.Kill(); _ = foreign.Wait() }()
	for _, mode := range []string{"cancel", "timeout"} {
		t.Run(mode, func(t *testing.T) {
			dir := t.TempDir()
			bin := filepath.Join(dir, "fake-claude")
			pidfile := filepath.Join(dir, "pid")
			reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os,signal
if os.fork()==0:
    os.setsid()
    with open(%q,"w") as f: f.write(str(os.getpid()))
    while True: signal.pause()
while True: signal.pause()
`, pidfile), 0700)
			var ctx context.Context
			var cancel context.CancelFunc
			if mode == "timeout" {
				ctx, cancel = context.WithTimeout(context.Background(), 500*time.Millisecond)
			} else {
				ctx, cancel = context.WithCancel(context.Background())
			}
			defer cancel()
			done := make(chan error, 1)
			go func() { _, err := claudeIdentity(ctx, bin, dir); done <- err }()
			pid := reviewPID(t, pidfile)
			start := time.Now()
			if mode == "cancel" {
				cancel()
			}
			select {
			case err := <-done:
				if err == nil {
					t.Error("unexpected success")
				}
			case <-time.After(3 * time.Second):
				t.Fatal("shutdown exceeded bound")
			}
			t.Logf("%s: shutdown in %s", mode, time.Since(start))
			requireReaped(t, pid)
			if err := foreign.Process.Signal(syscall.Signal(0)); err != nil {
				t.Fatalf("foreign process stopped: %v", err)
			}
		})
	}
	if after := getSubreaper(); after != before {
		t.Fatalf("Hub subreaper bit changed: %d -> %d", before, after)
	}
}

func TestClaudeSupervisorOwnerEOF(t *testing.T) {
	dir := t.TempDir()
	if err := os.Chmod(dir, 0700); err != nil {
		t.Fatal(err)
	}
	if err := os.Mkdir(filepath.Join(dir, "work"), 0700); err != nil {
		t.Fatal(err)
	}
	bin := filepath.Join(dir, "fake")
	pidfile := filepath.Join(dir, "pid")
	reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os,signal
if os.fork()==0:
    os.setsid()
    with open(%q,"w") as f: f.write(str(os.getpid()))
    while True: signal.pause()
os._exit(0)
`, pidfile), 0700)
	configR, configW, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	defer configR.Close()
	defer configW.Close()
	controlR, controlW, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	defer controlR.Close()
	defer controlW.Close()
	exe, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	cmd := exec.Command(exe, claudeSupervisorArg)
	cmd.ExtraFiles = []*os.File{configR}
	cmd.Stdin = controlR
	cmd.Env = []string{"PATH=/usr/bin:/bin", "GORACE=atexit_sleep_ms=0"}
	if err := cmd.Start(); err != nil {
		t.Fatal(err)
	}
	defer func() { _ = cmd.Process.Kill() }()
	configR.Close()
	controlR.Close()
	if err := json.NewEncoder(configW).Encode(claudeRequest{"collect", bin, dir, time.Second}); err != nil {
		t.Fatal(err)
	}
	configW.Close()
	pid := reviewPID(t, pidfile)
	if unlock, err := lockManagedHome(dir); err == nil {
		unlock()
		t.Fatal("supervisor does not own profile lock")
	}
	// Closing this pipe is exactly what also happens if the Hub dies abruptly.
	start := time.Now()
	controlW.Close()
	done := make(chan error, 1)
	go func() { done <- cmd.Wait() }()
	select {
	case <-done:
	case <-time.After(3 * time.Second):
		t.Fatal("owner EOF did not stop supervisor")
	}
	t.Logf("owner EOF: shutdown in %s", time.Since(start))
	requireReaped(t, pid)
	unlock, err := lockManagedHome(dir)
	if err != nil {
		t.Fatalf("profile lock not released after cleanup: %v", err)
	}
	unlock()
}

func TestClaudeSupervisorFailureDoesNotPublish(t *testing.T) {
	// A fake tmux renders a valid screen, then kills the dedicated supervisor.
	// Even valid quota text cannot authorize publishing without a clean helper exit.
	dir := t.TempDir()
	if err := os.Chmod(dir, 0700); err != nil {
		t.Fatal(err)
	}
	if err := os.Mkdir(filepath.Join(dir, "work"), 0700); err != nil {
		t.Fatal(err)
	}
	binDir := filepath.Join(dir, "bin")
	if err := os.Mkdir(binDir, 0700); err != nil {
		t.Fatal(err)
	}
	bin := filepath.Join(binDir, "fake-claude")
	reviewWrite(t, bin, `#!/bin/sh
printf '%s\n' '{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"pro","email":"review@example.invalid","orgId":"review-fixture"}'
`, 0700)
	now := time.Now().UTC()
	screen := fmt.Sprintf("Current session\n0%% used\nResets %s (UTC)\nCurrent week (all models)\n90%% used\nResets %s (UTC)\nUsage credits\nEsc to cancel\n", now.Add(time.Hour).Format("3:04pm"), now.Add(24*time.Hour).Format("Jan 2, 3:04pm"))
	countfile := filepath.Join(dir, "count")
	reviewWrite(t, filepath.Join(binDir, "tmux"), fmt.Sprintf(`#!/usr/bin/python3
import os,pathlib,signal,sys
if len(sys.argv)>5 and sys.argv[5]=="capture-pane":
    p=pathlib.Path(%q)
    n=int(p.read_text())+1 if p.exists() else 1
    p.write_text(str(n))
    if n==1: print("❯")
    elif n==2: print("Refreshing")
    else:
        print(%q,flush=True)
        os.kill(os.getppid(),signal.SIGKILL)
`, countfile, screen), 0700)
	t.Setenv("PATH", binDir+":/usr/bin:/bin")
	store := newStore(t)
	space, key := newKey(t, store)
	calls := 0
	svc := Service{Store: store, Client: &http.Client{Transport: transportFunc(func(*http.Request) (*http.Response, error) {
		calls++
		return &http.Response{StatusCode: 204, Header: make(http.Header), Body: http.NoBody}, nil
	})}, C: Config{ClaudeEnabled: true, ClaudeBinary: bin, ClaudeSpace: space, ClaudeSource: "review-claude", ClaudeLabel: "Review", ClaudeConfigDir: dir, Interval: time.Minute, Timeout: time.Second, Retention: 24 * time.Hour, AlertSpace: space, Discord: "https://discord.com/api/webhooks/fixture", Threshold: 50}}
	old := Measurement{Origin: "hub", Provider: "claude", Source: "review-claude", Kind: "subscription", Bucket: "claude", Window: "weekly", Unit: "percent", Used: 20, Remaining: 80, CollectedAt: now.Add(-time.Minute)}
	if _, _, err := store.SaveObservation(space, "review-claude", "Review", "claude", "hub", "old", old.CollectedAt, []Measurement{old}, []byte("fixture"), 24*time.Hour); err != nil {
		t.Fatal(err)
	}
	svc.pollClaude(context.Background())
	var rows []Status
	if err := json.Unmarshal(handlerCall(svc.Handler(), "GET", "/v1/latest", key, nil).Body.Bytes(), &rows); err != nil {
		t.Fatal(err)
	}
	if len(rows) != 1 || rows[0].Used != 20 || rows[0].Status != "stale" || !rows[0].CollectedAt.Equal(old.CollectedAt) {
		t.Fatalf("ambiguous execution published: %+v", rows)
	}
	svc.retryAlerts(context.Background())
	if calls != 0 {
		t.Fatal("ambiguous execution alerted")
	}
	if svc.isVerified(space, "review-claude") {
		t.Fatal("ambiguous source verified")
	}
	history, err := store.History(space, "review-claude", 100)
	if err != nil || len(history) != 1 {
		t.Fatalf("history changed: %d, %v", len(history), err)
	}
}
