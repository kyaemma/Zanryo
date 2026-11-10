package hub

import (
	"context"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"syscall"
	"testing"
	"time"
)

func TestManagedSourcesRestartAndIsolation(t *testing.T) {
	t.Setenv("OPENAI_API_KEY", "must-not-reach-child")
	dir := t.TempDir()
	db := filepath.Join(dir, "hub.db")
	s, err := OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	a, ka := newKey(t, s)
	b, kb := newKey(t, s)
	bin := filepath.Join(dir, "fake-codex")
	script := `#!/bin/sh
[ "$1" = app-server ] || exit 1
[ -z "$OPENAI_API_KEY" ] || exit 1
identity=$(cat "$CODEX_HOME/identity") || exit 1
read line; printf '%s\n' '{"id":1,"result":{}}'
read line; read line
printf '%s\n' "{\"id\":2,\"result\":{\"account\":{\"type\":\"chatgpt\",\"email\":\"$identity@example.invalid\"},\"workspaceRouting\":{\"chatgptAccountId\":\"$identity\"}}}"
read line; printf '%s\n' '{"id":3,"result":{"rateLimits":{"limitId":"codex","primary":{"usedPercent":25,"windowDurationMins":300}}}}'
read line
printf '%s\n' "{\"id\":4,\"result\":{\"account\":{\"type\":\"chatgpt\",\"email\":\"$identity@example.invalid\"},\"workspaceRouting\":{\"chatgptAccountId\":\"$identity\"}}}"
`
	if err = os.WriteFile(bin, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	c := Config{DB: db, CodexDataDir: filepath.Join(dir, "sessions"), CodexBinary: bin, Interval: time.Hour, Timeout: time.Second, Retention: 24 * time.Hour}
	ha, err := s.CreateManagedSource(c, a, "same", "A")
	if err != nil {
		t.Fatal(err)
	}
	hb, err := s.CreateManagedSource(c, b, "same", "B")
	if err != nil {
		t.Fatal(err)
	}
	hc, err := s.CreateManagedSource(c, a, "second", "C")
	if err != nil {
		t.Fatal(err)
	}
	if ha == hb || ha == hc || hb == hc {
		t.Fatal("homes shared")
	}
	for i, h := range []string{ha, hb, hc} {
		info, e := os.Stat(h)
		if e != nil || info.Mode().Perm() != 0700 {
			t.Fatal("insecure home", e)
		}
		if e = os.WriteFile(filepath.Join(h, "identity"), []byte([]string{"one", "two", "three"}[i]), 0600); e != nil {
			t.Fatal(e)
		}
	}
	if _, err = s.CreateManagedSource(c, a, "same", "duplicate"); err == nil {
		t.Fatal("duplicate accepted")
	}
	s.Close()
	s, err = OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	defer func() { s.Close() }()
	svc := &Service{C: c, Store: s}
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan struct{})
	go func() { defer close(done); svc.Run(ctx) }()
	deadline := time.Now().Add(5 * time.Second)
	for {
		rows, e := s.Latest(a, "", 2*time.Hour)
		other, e2 := s.Latest(b, "", 2*time.Hour)
		if e == nil && e2 == nil && len(rows) == 2 && len(other) == 1 && svc.isVerified(a, "same") && svc.isVerified(a, "second") && svc.isVerified(b, "same") {
			break
		}
		if time.Now().After(deadline) {
			cancel()
			<-done
			t.Fatal("autonomous collection did not run", e)
		}
		time.Sleep(10 * time.Millisecond)
	}
	cancel()
	<-done
	va, err := s.Latest(a, "", 2*time.Hour)
	if err != nil || len(va) != 2 {
		t.Fatal(va, err)
	}
	vb, err := s.Latest(b, "", 2*time.Hour)
	if err != nil || len(vb) != 1 {
		t.Fatal(vb, err)
	}
	if va[0].Account == va[1].Account || va[0].Account == vb[0].Account || va[1].Account == vb[0].Account {
		t.Fatal("identities not isolated")
	}
	for _, pair := range []struct {
		key   string
		count int
	}{{ka, 2}, {kb, 1}} {
		w := handlerCall(svc.Handler(), "GET", "/v1/latest", pair.key, nil)
		var rows []Status
		if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &rows) != nil || len(rows) != pair.count {
			t.Fatal(w.Code, w.Body.String())
		}
		for _, v := range rows {
			if v.Status != "ok" || v.Used != 25 {
				t.Fatal(v)
			}
		}
		if strings.Contains(w.Body.String(), dir) || strings.Contains(w.Body.String(), "@example") {
			t.Fatal("private data leaked")
		}
	}
	hist, err := s.History(a, "", 100)
	if err != nil || len(hist) != 2 {
		t.Fatal("history", err)
	}
	if err = s.Close(); err != nil {
		t.Fatal(err)
	}
	s, err = OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	svc = &Service{C: c, Store: s}
	w := handlerCall(svc.Handler(), "GET", "/v1/latest", ka, nil)
	var restarted []Status
	if json.Unmarshal(w.Body.Bytes(), &restarted) != nil || len(restarted) != 2 || restarted[0].Status != "stale" || restarted[1].Status != "stale" {
		t.Fatal("restart marked unverified data fresh", w.Body.String())
	}
	svc.pollManaged(context.Background())
	if err = os.WriteFile(filepath.Join(ha, "identity"), []byte("changed"), 0600); err != nil {
		t.Fatal(err)
	}
	x, err := s.managedSource(a, "same")
	if err != nil {
		t.Fatal(err)
	}
	svc.collectManaged(context.Background(), x)
	rows, err := s.Latest(a, "same", 2*time.Hour)
	if err != nil || len(rows) != 1 || rows[0].Status != "stale" || !strings.Contains(rows[0].Error, "identity changed") {
		t.Fatal(rows, err)
	}
	hist, err = s.History(a, "same", 100)
	if err != nil || len(hist) != 2 {
		t.Fatal("identity switch wrote history", err)
	}
	beforeRevoke, err := s.History(b, "", 100)
	if err != nil {
		t.Fatal(err)
	}
	if err = s.Revoke(b); err != nil {
		t.Fatal(err)
	}
	svc.pollManaged(context.Background())
	if w := handlerCall(svc.Handler(), "GET", "/v1/latest", kb, nil); w.Code != 401 {
		t.Fatal("revoked key accepted")
	}
	hist, err = s.History(b, "", 100)
	if err != nil || len(hist) != len(beforeRevoke) {
		t.Fatal("revoked space collected", len(hist), err)
	}
}

func TestManagedMigrationAndInsecureHome(t *testing.T) {
	dir := t.TempDir()
	db := filepath.Join(dir, "db")
	s, err := OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	space, key := newKey(t, s)
	svcOld := Service{C: Config{Interval: time.Minute, Retention: 24 * time.Hour}, Store: s}
	if w := handlerCall(svcOld.Handler(), "POST", "/v1/observations", key, input("old", "old", "codex", time.Now().UTC(), 34)); w.Code != 200 {
		t.Fatal("failed to seed history", w.Code)
	}
	if _, err = s.db.Exec("DROP TABLE managed_source_settings; DROP TABLE managed_providers; DROP TABLE activity_failures; DROP TABLE activity_events; DROP TABLE activity_spaces; DROP TABLE source_alert_rules; ALTER TABLE alerts DROP COLUMN exhausted; DROP TABLE alert_test_limits; DROP TABLE alert_settings; DROP TABLE managed_codex; PRAGMA user_version=3"); err != nil {
		t.Fatal(err)
	}
	s.Close()
	s, err = OpenStore(db)
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	if id, err := s.Authenticate(key); err != nil || id != space {
		t.Fatal("migration lost key")
	}
	if h, err := s.History(space, "old", 10); err != nil || len(h) != 1 {
		t.Fatal("migration lost history", err)
	}
	c := Config{DB: db, CodexDataDir: filepath.Join(dir, "homes")}
	home, err := s.CreateManagedSource(c, space, "x", "X")
	if err != nil {
		t.Fatal(err)
	}
	if err = os.Chmod(home, 0755); err != nil {
		t.Fatal(err)
	}
	svc := &Service{C: c, Store: s}
	svc.pollManaged(context.Background())
	sources, err := s.Sources(space)
	if err != nil || len(sources) != 2 || !strings.Contains(sources[1].Error, "insecure") {
		t.Fatal(sources, err)
	}
}

func TestManagedLockAndSymlink(t *testing.T) {
	dir := t.TempDir()
	s := newStore(t)
	space, _ := newKey(t, s)
	c := Config{CodexDataDir: filepath.Join(dir, "homes"), Timeout: time.Second}
	home, err := s.CreateManagedSource(c, space, "x", "X")
	if err != nil {
		t.Fatal(err)
	}
	lock, err := os.OpenFile(filepath.Join(home, ".zanryo.lock"), os.O_CREATE|os.O_RDWR, 0600)
	if err != nil {
		t.Fatal(err)
	}
	defer lock.Close()
	if err = syscall.Flock(int(lock.Fd()), syscall.LOCK_EX|syscall.LOCK_NB); err != nil {
		t.Fatal(err)
	}
	svc := Service{C: c, Store: s}
	svc.pollManaged(context.Background())
	sources, err := s.Sources(space)
	if err != nil || len(sources) != 1 || sources[0].Error != "Codex home busy" {
		t.Fatal(sources, err)
	}
	if err = syscall.Flock(int(lock.Fd()), syscall.LOCK_UN); err != nil {
		t.Fatal(err)
	}
	link := filepath.Join(dir, "linked-root")
	if err = os.Symlink(c.CodexDataDir, link); err != nil {
		t.Fatal(err)
	}
	c.CodexDataDir = link
	if _, err = s.CreateManagedSource(c, space, "other", "Other"); err == nil {
		t.Fatal("symlink accepted")
	}
}
