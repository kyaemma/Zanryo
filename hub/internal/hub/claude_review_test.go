package hub

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"
)

func TestReviewClaudeRejectsInvalidPercents(t *testing.T) {
	now := time.Date(2026, 10, 30, 16, 30, 0, 0, time.UTC)
	for _, value := range []string{"58.5% used", "-1% used"} {
		t.Run(value, func(t *testing.T) {
			screen := strings.Replace(sampleClaudeScreen, "58% used", value, 1)
			ms, err := parseClaudeScreen(screen, now)
			if err == nil {
				t.Errorf("format %q accepted as %.0f%%; expected an explicit error", value, ms[1].Used)
			}
		})
	}
}

func TestReviewClaudeRejectsFailureScreens(t *testing.T) {
	now := time.Date(2026, 10, 30, 16, 30, 0, 0, time.UTC)
	for _, warning := range []string{"Could not refresh usage data", "Partial usage data (retry in 1 minute)"} {
		t.Run(warning, func(t *testing.T) {
			ms, err := parseClaudeScreen(sampleClaudeScreen+"\n"+warning, now)
			if err == nil {
				t.Errorf("warning %q accepted as %d fresh measurements", warning, len(ms))
			}
		})
	}
}

func reviewWrite(t *testing.T, path, content string, mode os.FileMode) {
	t.Helper()
	if err := os.WriteFile(path, []byte(content), mode); err != nil {
		t.Fatal(err)
	}
}

func reviewWaitFile(t *testing.T, path string) []byte {
	t.Helper()
	until := time.Now().Add(5 * time.Second)
	for time.Now().Before(until) {
		if b, err := os.ReadFile(path); err == nil && len(b) > 0 {
			return b
		}
		time.Sleep(10 * time.Millisecond)
	}
	t.Fatal("fixture did not become ready")
	return nil
}

func reviewPID(t *testing.T, path string) int {
	t.Helper()
	pid, err := strconv.Atoi(strings.TrimSpace(string(reviewWaitFile(t, path))))
	if err != nil || pid <= 1 {
		t.Fatal("invalid fixture PID", err)
	}
	return pid
}

func TestReviewClaudeIdentityCancellationBounded(t *testing.T) {
	dir := t.TempDir()
	bin := filepath.Join(dir, "fake-claude")
	pidfile := filepath.Join(dir, "child.pid")
	// A descendant retains the stdout pipe after CommandContext kills its parent.
	reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os, signal
pid = os.fork()
if pid == 0:
    with open(%q, "w") as f:
        f.write(str(os.getpid()))
    while True: signal.pause()
while True: signal.pause()
`, pidfile), 0700)
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { _, err := claudeIdentity(ctx, bin, dir); done <- err }()
	pid := reviewPID(t, pidfile)
	defer syscall.Kill(pid, syscall.SIGKILL)
	cancel()
	select {
	case <-done:
		// Expected: cancellation closes inherited pipes as well.
	case <-time.After(250 * time.Millisecond):
		t.Error("claudeIdentity still blocked 250ms after cancellation while descendant retains stdout")
		syscall.Kill(pid, syscall.SIGKILL)
		select {
		case <-done:
		case <-time.After(3 * time.Second):
			t.Fatal("fixture failed to unblock after child cleanup")
		}
	}
}

func TestReviewClaudeTmuxCancellationRemovesProcess(t *testing.T) {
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
	pidfile, sent := filepath.Join(dir, "pane.pid"), filepath.Join(dir, "sent")
	bin := filepath.Join(bindir, "fake-claude")
	reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os, signal, sys
if sys.argv[1:] == ["auth", "status"]:
    print('{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"pro","email":"review@example.invalid","orgId":"review-fixture"}')
    sys.exit(0)
signal.signal(signal.SIGHUP, signal.SIG_IGN)
with open(%q, "w") as f:
    f.write(str(os.getpid()))
print("❯", flush=True)
while True: signal.pause()
`, pidfile), 0700)
	// Marker confirms send-keys was reached and the production defer was registered.
	reviewWrite(t, filepath.Join(bindir, "tmux"), fmt.Sprintf(`#!/bin/sh
if [ "$5" = send-keys ]; then printf ready > %q; fi
exec /usr/bin/tmux "$@"
`, sent), 0700)
	t.Setenv("PATH", bindir+":/usr/bin:/bin")
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { _, err := collectClaude(ctx, bin, dir); done <- err }()
	pid := reviewPID(t, pidfile)
	defer syscall.Kill(pid, syscall.SIGKILL)
	reviewWaitFile(t, sent)
	cancel()
	select {
	case err := <-done:
		if err == nil {
			t.Fatal("unexpected collection success")
		}
	case <-time.After(3 * time.Second):
		t.Fatal("collector did not return")
	}
	// Allow asynchronous tmux shutdown to settle; a process still running after
	// this bounded wait is not just a transient between kill-server and exit.
	end := time.Now().Add(time.Second)
	for time.Now().Before(end) {
		stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
		if err != nil || strings.Fields(string(stat))[2] == "Z" {
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
	if err == nil {
		fields := strings.Fields(string(stat))
		if len(fields) > 3 && fields[2] != "Z" {
			t.Errorf("fake Claude remains alive after tmux cleanup: state=%s ppid=%s", fields[2], fields[3])
		}
	}
}

func TestReviewClaudeFailedRefreshBecomesFreshAPI(t *testing.T) {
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
printf '%s\n' '{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"pro","email":"review@example.invalid","orgId":"review-fixture"}'
`, 0700)
	now := time.Now().UTC()
	screen := fmt.Sprintf("Current session\n0%% used\nResets %s (UTC)\nCurrent week (all models)\n58%% used\nResets %s (UTC)\nUsage credits\nCould not refresh usage data\nEsc to cancel\n", now.Add(time.Hour).Format("3:04pm"), now.Add(24*time.Hour).Format("Jan 2, 3:04pm"))
	screenfile := filepath.Join(dir, "screen")
	reviewWrite(t, screenfile, screen, 0600)
	countfile := filepath.Join(dir, "captures")
	// This fake tmux presents startup -> Refreshing -> failure, without a CLI process.
	reviewWrite(t, filepath.Join(bindir, "tmux"), fmt.Sprintf(`#!/usr/bin/python3
import pathlib,sys
if len(sys.argv) > 5 and sys.argv[5] == "capture-pane":
    p=pathlib.Path(%q)
    n=int(p.read_text())+1 if p.exists() else 1
    p.write_text(str(n))
    if n==1: print("❯")
    elif n==2: print("Refreshing")
    else: print(pathlib.Path(%q).read_text())
`, countfile, screenfile), 0700)
	t.Setenv("PATH", bindir+":/usr/bin:/bin")
	store := newStore(t)
	space, key := newKey(t, store)
	calls := 0
	client := &http.Client{Transport: transportFunc(func(*http.Request) (*http.Response, error) {
		calls++
		return &http.Response{StatusCode: 204, Header: make(http.Header), Body: http.NoBody}, nil
	})}
	svc := Service{Store: store, Client: client, C: Config{ClaudeEnabled: true, ClaudeSpace: space, ClaudeSource: "review-claude", ClaudeLabel: "Review", ClaudeBinary: bin, ClaudeConfigDir: dir, Interval: 15 * time.Minute, Timeout: 3 * time.Second, Retention: 24 * time.Hour, AlertSpace: space, Discord: "https://discord.com/api/webhooks/review-fixture", Threshold: 50}}
	old := Measurement{Origin: "hub", Provider: "claude", Source: "review-claude", Kind: "subscription", Bucket: "claude", Window: "weekly", WindowMinutes: 10080, Unit: "percent", Used: 20, Remaining: 80, CollectedAt: now.Add(-time.Minute)}
	if _, _, err := store.SaveObservation(space, "review-claude", "Review", "claude", "hub", "old", old.CollectedAt, []Measurement{old}, []byte("fixture"), 24*time.Hour); err != nil {
		t.Fatal(err)
	}
	svc.pollClaude(context.Background())
	w := handlerCall(svc.Handler(), "GET", "/v1/latest", key, nil)
	var rows []Status
	if err := json.Unmarshal(w.Body.Bytes(), &rows); err != nil {
		t.Fatal(err)
	}
	for _, row := range rows {
		if row.Status == "ok" {
			t.Errorf("failed refresh became status=ok via API: window=%s used=%.0f collected=%s", row.Window, row.Used, row.CollectedAt.Format(time.RFC3339))
		}
	}
	if calls > 0 {
		t.Errorf("failed refresh triggered %d notification(s) via the fake HTTP transport", calls)
	}
	if len(rows) != 1 || rows[0].Used != 20 || rows[0].Status != "stale" || !rows[0].CollectedAt.Equal(old.CollectedAt) {
		t.Errorf("previous measurement not preserved stale: %+v", rows)
	}
}

func TestIndependentClaudeTmuxCancellationRemovesDescendant(t *testing.T) {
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
	pidfile, sent := filepath.Join(dir, "pane.pid"), filepath.Join(dir, "sent")
	bin := filepath.Join(bindir, "fake-claude")
	reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os, signal, sys
if sys.argv[1:] == ["auth", "status"]:
    print('{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"pro","email":"review@example.invalid","orgId":"review-fixture"}')
    sys.exit(0)
signal.signal(signal.SIGHUP, signal.SIG_IGN)
pid = os.fork()
if pid == 0:
    os.setpgid(0, 0)
    with open(%q, "w") as f:
        f.write(str(os.getpid()))
    while True: signal.pause()
print("❯", flush=True)
while True: signal.pause()
`, pidfile), 0700)
	// Marker confirms send-keys was reached and the production defer was registered.
	reviewWrite(t, filepath.Join(bindir, "tmux"), fmt.Sprintf(`#!/bin/sh
if [ "$5" = send-keys ]; then printf ready > %q; fi
exec /usr/bin/tmux "$@"
`, sent), 0700)
	t.Setenv("PATH", bindir+":/usr/bin:/bin")
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { _, err := collectClaude(ctx, bin, dir); done <- err }()
	pid := reviewPID(t, pidfile)
	defer syscall.Kill(pid, syscall.SIGKILL)
	reviewWaitFile(t, sent)
	cancel()
	select {
	case err := <-done:
		if err == nil {
			t.Fatal("unexpected collection success")
		}
	case <-time.After(3 * time.Second):
		t.Fatal("collector did not return")
	}
	// Allow asynchronous tmux shutdown to settle; a process still running after
	// this bounded wait is not just a transient between kill-server and exit.
	end := time.Now().Add(time.Second)
	for time.Now().Before(end) {
		stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
		if err != nil || strings.Fields(string(stat))[2] == "Z" {
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
	if err == nil {
		fields := strings.Fields(string(stat))
		if len(fields) > 3 && fields[2] != "Z" {
			t.Errorf("fake Claude remains alive after tmux cleanup: state=%s ppid=%s", fields[2], fields[3])
		}
	}
}

func TestIndependentClaudeIdentityCancellationRemovesDescendant(t *testing.T) {
	dir := t.TempDir()
	bin := filepath.Join(dir, "fake-claude")
	pidfile := filepath.Join(dir, "child.pid")
	// A descendant retains the stdout pipe after CommandContext kills its parent.
	reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os, signal
pid = os.fork()
if pid == 0:
    os.setpgid(0, 0)
    with open(%q, "w") as f:
        f.write(str(os.getpid()))
    while True: signal.pause()
while True: signal.pause()
`, pidfile), 0700)
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { _, err := claudeIdentity(ctx, bin, dir); done <- err }()
	pid := reviewPID(t, pidfile)
	defer syscall.Kill(pid, syscall.SIGKILL)
	cancel()
	select {
	case <-done:
		// Expected: cancellation closes inherited pipes as well.
	case <-time.After(250 * time.Millisecond):
		t.Error("claudeIdentity still blocked 250ms after cancellation while descendant retains stdout")
		syscall.Kill(pid, syscall.SIGKILL)
		select {
		case <-done:
		case <-time.After(3 * time.Second):
			t.Fatal("fixture failed to unblock after child cleanup")
		}
	}
	stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
	if err == nil && strings.Fields(string(stat))[2] != "Z" {
		t.Errorf("auth descendant still alive after cancellation returns: %s", strings.Fields(string(stat))[2])
	}

}

func TestIndependentClaudeUnknownStatusBeforeReset(t *testing.T) {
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
printf '%s\n' '{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"pro","email":"review@example.invalid","orgId":"review-fixture"}'
`, 0700)
	now := time.Now().UTC()
	screen := fmt.Sprintf("Current session\n0%% used\nResets %s (UTC)\nCurrent week (all models)\n58%% used\nRefresh status unknown\nResets %s (UTC)\nUsage credits\nEsc to cancel\n", now.Add(time.Hour).Format("3:04pm"), now.Add(24*time.Hour).Format("Jan 2, 3:04pm"))
	screenfile := filepath.Join(dir, "screen")
	reviewWrite(t, screenfile, screen, 0600)
	countfile := filepath.Join(dir, "captures")
	// This fake tmux presents startup -> Refreshing -> failure, without a CLI process.
	reviewWrite(t, filepath.Join(bindir, "tmux"), fmt.Sprintf(`#!/usr/bin/python3
import pathlib,sys
if len(sys.argv) > 5 and sys.argv[5] == "capture-pane":
    p=pathlib.Path(%q)
    n=int(p.read_text())+1 if p.exists() else 1
    p.write_text(str(n))
    if n==1: print("❯")
    elif n==2: print("Refreshing")
    else: print(pathlib.Path(%q).read_text())
`, countfile, screenfile), 0700)
	t.Setenv("PATH", bindir+":/usr/bin:/bin")
	store := newStore(t)
	space, key := newKey(t, store)
	calls := 0
	client := &http.Client{Transport: transportFunc(func(*http.Request) (*http.Response, error) {
		calls++
		return &http.Response{StatusCode: 204, Header: make(http.Header), Body: http.NoBody}, nil
	})}
	svc := Service{Store: store, Client: client, C: Config{ClaudeEnabled: true, ClaudeSpace: space, ClaudeSource: "review-claude", ClaudeLabel: "Review", ClaudeBinary: bin, ClaudeConfigDir: dir, Interval: 15 * time.Minute, Timeout: 3 * time.Second, Retention: 24 * time.Hour, AlertSpace: space, Discord: "https://discord.com/api/webhooks/review-fixture", Threshold: 50}}
	old := Measurement{Origin: "hub", Provider: "claude", Source: "review-claude", Kind: "subscription", Bucket: "claude", Window: "weekly", WindowMinutes: 10080, Unit: "percent", Used: 20, Remaining: 80, CollectedAt: now.Add(-time.Minute)}
	if _, _, err := store.SaveObservation(space, "review-claude", "Review", "claude", "hub", "old", old.CollectedAt, []Measurement{old}, []byte("fixture"), 24*time.Hour); err != nil {
		t.Fatal(err)
	}
	svc.pollClaude(context.Background())
	w := handlerCall(svc.Handler(), "GET", "/v1/latest", key, nil)
	var rows []Status
	if err := json.Unmarshal(w.Body.Bytes(), &rows); err != nil {
		t.Fatal(err)
	}
	for _, row := range rows {
		if row.Status == "ok" {
			t.Errorf("failed refresh became status=ok via API: window=%s used=%.0f collected=%s", row.Window, row.Used, row.CollectedAt.Format(time.RFC3339))
		}
	}
	if calls > 0 {
		t.Errorf("failed refresh triggered %d notification(s) via the fake HTTP transport", calls)
	}
	if len(rows) != 1 || rows[0].Used != 20 || rows[0].Status != "stale" || !rows[0].CollectedAt.Equal(old.CollectedAt) {
		t.Errorf("previous measurement not preserved stale: %+v", rows)
	}
}

func TestIndependentClaudeTmuxPaneExitLeavesOrphan(t *testing.T) {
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
	pidfile, sent := filepath.Join(dir, "pane.pid"), filepath.Join(dir, "sent")
	bin := filepath.Join(bindir, "fake-claude")
	reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os, signal, sys
if sys.argv[1:] == ["auth", "status"]:
    print('{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"pro","email":"review@example.invalid","orgId":"review-fixture"}')
    sys.exit(0)
signal.signal(signal.SIGHUP, signal.SIG_IGN)
pid = os.fork()
if pid == 0:
    with open(%q, "w") as f:
        f.write(str(os.getpid()))
    while True: signal.pause()
print("❯", flush=True)
import time
while not os.path.exists(os.path.join(os.environ["HOME"], "sent")): time.sleep(0.01)
sys.exit(0)
`, pidfile), 0700)
	// Marker confirms send-keys was reached and the production defer was registered.
	reviewWrite(t, filepath.Join(bindir, "tmux"), fmt.Sprintf(`#!/bin/sh
if [ "$5" = send-keys ]; then
    /usr/bin/tmux "$@"
    printf ready > %q
    sleep 0.2
    exit 0
fi
exec /usr/bin/tmux "$@"
`, sent), 0700)
	t.Setenv("PATH", bindir+":/usr/bin:/bin")
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { _, err := collectClaude(ctx, bin, dir); done <- err }()
	pid := reviewPID(t, pidfile)
	defer syscall.Kill(pid, syscall.SIGKILL)
	reviewWaitFile(t, sent)
	select {
	case err := <-done:
		if err == nil {
			t.Fatal("unexpected collection success")
		}
	case <-time.After(3 * time.Second):
		t.Fatal("collector did not return")
	}
	// Allow asynchronous tmux shutdown to settle; a process still running after
	// this bounded wait is not just a transient between kill-server and exit.
	end := time.Now().Add(time.Second)
	for time.Now().Before(end) {
		stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
		if err != nil || strings.Fields(string(stat))[2] == "Z" {
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
	if err == nil {
		fields := strings.Fields(string(stat))
		if len(fields) > 3 && fields[2] != "Z" {
			t.Errorf("fake Claude remains alive after tmux cleanup: state=%s ppid=%s", fields[2], fields[3])
		}
	}
}

func TestIndependentClaudeAuthParentExitLeavesOrphan(t *testing.T) {
	dir := t.TempDir()
	bin := filepath.Join(dir, "fake-claude")
	pidfile := filepath.Join(dir, "child.pid")
	// A descendant retains the stdout pipe after CommandContext kills its parent.
	reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os, signal
pid = os.fork()
if pid == 0:
    os.setpgid(0, 0)
    with open(%q, "w") as f:
        f.write(str(os.getpid()))
    while True: signal.pause()
os._exit(0)
`, pidfile), 0700)
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { _, err := claudeIdentity(ctx, bin, dir); done <- err }()
	pid := reviewPID(t, pidfile)
	defer syscall.Kill(pid, syscall.SIGKILL)
	time.Sleep(100 * time.Millisecond)
	cancel()
	select {
	case <-done:
		// Expected: cancellation closes inherited pipes as well.
	case <-time.After(250 * time.Millisecond):
		t.Error("claudeIdentity still blocked 250ms after cancellation while descendant retains stdout")
		syscall.Kill(pid, syscall.SIGKILL)
		select {
		case <-done:
		case <-time.After(3 * time.Second):
			t.Fatal("fixture failed to unblock after child cleanup")
		}
	}
	stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
	if err == nil && strings.Fields(string(stat))[2] != "Z" {
		t.Errorf("auth descendant still alive after cancellation returns: %s", strings.Fields(string(stat))[2])
	}

}

func TestIndependentClaudeAuthSetsidDescendant(t *testing.T) {
	dir := t.TempDir()
	bin := filepath.Join(dir, "fake-claude")
	pidfile := filepath.Join(dir, "child.pid")
	// A descendant retains the stdout pipe after CommandContext kills its parent.
	reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os, signal
pid = os.fork()
if pid == 0:
    os.setsid()
    with open(%q, "w") as f:
        f.write(str(os.getpid()))
    while True: signal.pause()
while True: signal.pause()
`, pidfile), 0700)
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { _, err := claudeIdentity(ctx, bin, dir); done <- err }()
	pid := reviewPID(t, pidfile)
	defer syscall.Kill(pid, syscall.SIGKILL)
	cancel()
	select {
	case <-done:
		// Expected: cancellation closes inherited pipes as well.
	case <-time.After(250 * time.Millisecond):
		t.Error("claudeIdentity still blocked 250ms after cancellation while descendant retains stdout")
		syscall.Kill(pid, syscall.SIGKILL)
		select {
		case <-done:
		case <-time.After(3 * time.Second):
			t.Fatal("fixture failed to unblock after child cleanup")
		}
	}
	stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
	if err == nil && strings.Fields(string(stat))[2] != "Z" {
		t.Errorf("auth descendant still alive after cancellation returns: %s", strings.Fields(string(stat))[2])
	}

}

func TestIndependentClaudeTmuxSetsidDescendant(t *testing.T) {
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
	pidfile, sent := filepath.Join(dir, "pane.pid"), filepath.Join(dir, "sent")
	bin := filepath.Join(bindir, "fake-claude")
	reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os, signal, sys
if sys.argv[1:] == ["auth", "status"]:
    print('{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"pro","email":"review@example.invalid","orgId":"review-fixture"}')
    sys.exit(0)
signal.signal(signal.SIGHUP, signal.SIG_IGN)
pid = os.fork()
if pid == 0:
    os.setsid()
    with open(%q, "w") as f:
        f.write(str(os.getpid()))
    while True: signal.pause()
print("❯", flush=True)
while True: signal.pause()
`, pidfile), 0700)
	// Marker confirms send-keys was reached and the production defer was registered.
	reviewWrite(t, filepath.Join(bindir, "tmux"), fmt.Sprintf(`#!/bin/sh
if [ "$5" = send-keys ]; then printf ready > %q; fi
exec /usr/bin/tmux "$@"
`, sent), 0700)
	t.Setenv("PATH", bindir+":/usr/bin:/bin")
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { _, err := collectClaude(ctx, bin, dir); done <- err }()
	pid := reviewPID(t, pidfile)
	defer syscall.Kill(pid, syscall.SIGKILL)
	reviewWaitFile(t, sent)
	cancel()
	select {
	case err := <-done:
		if err == nil {
			t.Fatal("unexpected collection success")
		}
	case <-time.After(3 * time.Second):
		t.Fatal("collector did not return")
	}
	// Allow asynchronous tmux shutdown to settle; a process still running after
	// this bounded wait is not just a transient between kill-server and exit.
	end := time.Now().Add(time.Second)
	for time.Now().Before(end) {
		stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
		if err != nil || strings.Fields(string(stat))[2] == "Z" {
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
	if err == nil {
		fields := strings.Fields(string(stat))
		if len(fields) > 3 && fields[2] != "Z" {
			t.Errorf("fake Claude remains alive after tmux cleanup: state=%s ppid=%s", fields[2], fields[3])
		}
	}
}

func TestIndependentClaudeCancelDuringNewSession(t *testing.T) {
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
	pidfile, sent := filepath.Join(dir, "pane.pid"), filepath.Join(dir, "sent")
	bin := filepath.Join(bindir, "fake-claude")
	reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os, signal, sys
if sys.argv[1:] == ["auth", "status"]:
    print('{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"pro","email":"review@example.invalid","orgId":"review-fixture"}')
    sys.exit(0)
signal.signal(signal.SIGHUP, signal.SIG_IGN)
pid = os.fork()
if pid == 0:
    with open(%q, "w") as f:
        f.write(str(os.getpid()))
    while True: signal.pause()
print("❯", flush=True)
import time
while not os.path.exists(os.path.join(os.environ["HOME"], "sent")): time.sleep(0.01)
sys.exit(0)
`, pidfile), 0700)
	// Marker confirms send-keys was reached and the production defer was registered.
	reviewWrite(t, filepath.Join(bindir, "tmux"), fmt.Sprintf(`#!/bin/sh
if [ "$5" = new-session ]; then
    /usr/bin/tmux "$@"
    printf ready > %q
    sleep 1
    exit 0
fi
exec /usr/bin/tmux "$@"
`, sent), 0700)
	t.Setenv("PATH", bindir+":/usr/bin:/bin")
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { _, err := collectClaude(ctx, bin, dir); done <- err }()
	pid := reviewPID(t, pidfile)
	defer syscall.Kill(pid, syscall.SIGKILL)
	reviewWaitFile(t, sent)
	time.Sleep(100 * time.Millisecond)
	cancel()
	select {
	case err := <-done:
		if err == nil {
			t.Fatal("unexpected collection success")
		}
	case <-time.After(3 * time.Second):
		t.Fatal("collector did not return")
	}
	// Allow asynchronous tmux shutdown to settle; a process still running after
	// this bounded wait is not just a transient between kill-server and exit.
	end := time.Now().Add(time.Second)
	for time.Now().Before(end) {
		stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
		if err != nil || strings.Fields(string(stat))[2] == "Z" {
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
	if err == nil {
		fields := strings.Fields(string(stat))
		if len(fields) > 3 && fields[2] != "Z" {
			t.Errorf("fake Claude remains alive after tmux cleanup: state=%s ppid=%s", fields[2], fields[3])
		}
	}
}

func TestIndependentClaudeAuthSetsidThenParentExit(t *testing.T) {
	dir := t.TempDir()
	bin := filepath.Join(dir, "fake-claude")
	pidfile := filepath.Join(dir, "child.pid")
	// A descendant retains the stdout pipe after CommandContext kills its parent.
	reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os, signal
pid = os.fork()
if pid == 0:
    os.setsid()
    with open(%q, "w") as f:
        f.write(str(os.getpid()))
    while True: signal.pause()
os._exit(0)
`, pidfile), 0700)
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { _, err := claudeIdentity(ctx, bin, dir); done <- err }()
	pid := reviewPID(t, pidfile)
	defer syscall.Kill(pid, syscall.SIGKILL)
	time.Sleep(100 * time.Millisecond)
	cancel()
	select {
	case <-done:
		// Expected: cancellation closes inherited pipes as well.
	case <-time.After(250 * time.Millisecond):
		t.Error("claudeIdentity still blocked 250ms after cancellation while descendant retains stdout")
		syscall.Kill(pid, syscall.SIGKILL)
		select {
		case <-done:
		case <-time.After(3 * time.Second):
			t.Fatal("fixture failed to unblock after child cleanup")
		}
	}
	stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
	if err == nil && strings.Fields(string(stat))[2] != "Z" {
		t.Errorf("auth descendant still alive after cancellation returns: %s", strings.Fields(string(stat))[2])
	}

}

func TestIndependentClaudeTmuxSetsidThenParentExit(t *testing.T) {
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
	pidfile, sent := filepath.Join(dir, "pane.pid"), filepath.Join(dir, "sent")
	bin := filepath.Join(bindir, "fake-claude")
	reviewWrite(t, bin, fmt.Sprintf(`#!/usr/bin/python3
import os, signal, sys
if sys.argv[1:] == ["auth", "status"]:
    print('{"loggedIn":true,"authMethod":"claude.ai","subscriptionType":"pro","email":"review@example.invalid","orgId":"review-fixture"}')
    sys.exit(0)
signal.signal(signal.SIGHUP, signal.SIG_IGN)
pid = os.fork()
if pid == 0:
    os.setsid()
    with open(%q, "w") as f:
        f.write(str(os.getpid()))
    while True: signal.pause()
print("❯", flush=True)
import time
while not os.path.exists(os.path.join(os.environ["HOME"], "sent")): time.sleep(0.01)
sys.exit(0)
`, pidfile), 0700)
	// Marker confirms send-keys was reached and the production defer was registered.
	reviewWrite(t, filepath.Join(bindir, "tmux"), fmt.Sprintf(`#!/bin/sh
if [ "$5" = send-keys ]; then
    /usr/bin/tmux "$@"
    printf ready > %q
    sleep 0.2
    exit 0
fi
exec /usr/bin/tmux "$@"
`, sent), 0700)
	t.Setenv("PATH", bindir+":/usr/bin:/bin")
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	done := make(chan error, 1)
	go func() { _, err := collectClaude(ctx, bin, dir); done <- err }()
	pid := reviewPID(t, pidfile)
	defer syscall.Kill(pid, syscall.SIGKILL)
	reviewWaitFile(t, sent)
	select {
	case err := <-done:
		if err == nil {
			t.Fatal("unexpected collection success")
		}
	case <-time.After(3 * time.Second):
		t.Fatal("collector did not return")
	}
	// Allow asynchronous tmux shutdown to settle; a process still running after
	// this bounded wait is not just a transient between kill-server and exit.
	end := time.Now().Add(time.Second)
	for time.Now().Before(end) {
		stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
		if err != nil || strings.Fields(string(stat))[2] == "Z" {
			return
		}
		time.Sleep(10 * time.Millisecond)
	}
	stat, err := os.ReadFile(fmt.Sprintf("/proc/%d/stat", pid))
	if err == nil {
		fields := strings.Fields(string(stat))
		if len(fields) > 3 && fields[2] != "Z" {
			t.Errorf("fake Claude remains alive after tmux cleanup: state=%s ppid=%s", fields[2], fields[3])
		}
	}
}
