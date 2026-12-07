package hub

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func TestDeleteSource(t *testing.T) {
	dir := t.TempDir()
	s := newStore(t)
	space, key := newKey(t, s)
	_, other := newKey(t, s)
	bin := filepath.Join(dir, "agy-stub")
	if err := os.WriteFile(bin, []byte("#!/bin/sh\nexit 1\n"), 0700); err != nil {
		t.Fatal(err)
	}
	c := Config{ProviderDataDir: filepath.Join(dir, "profiles"), AntigravityBinary: bin, Interval: time.Hour, Retention: time.Hour}
	svc := &Service{C: c, Store: s}
	defer svc.Close()
	h := svc.Handler()

	// A source pushed by a Desktop, with history.
	if w := handlerCall(h, "POST", "/v1/observations", key, input("obs-1", "desktop-pc", "codex", time.Now().Add(-time.Minute), 40)); w.Code != 200 {
		t.Fatal("ingest", w.Code, w.Body.String())
	}
	// A Hub-managed source with its private profile.
	x, err := s.createProvider(c, space, "agy-hub", "Agy", "antigravity")
	if err != nil {
		t.Fatal(err)
	}
	home, err := providerHome(c, x)
	if err != nil {
		t.Fatal(err)
	}

	if w := handlerCall(h, "DELETE", "/v1/sources/desktop-pc", "", nil); w.Code != 401 {
		t.Fatal("unauthenticated delete", w.Code)
	}
	if w := handlerCall(h, "DELETE", "/v1/sources/desktop-pc", other, nil); w.Code != 404 {
		t.Fatal("other space deleted a source", w.Code)
	}
	// While a collection or a login holds the profile, deletion waits.
	unlock, err := lockProviderManagement(home)
	if err != nil {
		t.Fatal(err)
	}
	if w := handlerCall(h, "DELETE", "/v1/sources/agy-hub", key, nil); w.Code != 409 {
		t.Fatal("busy profile deleted", w.Code)
	}
	unlock()

	for _, id := range []string{"desktop-pc", "agy-hub"} {
		if w := handlerCall(h, "DELETE", "/v1/sources/"+id, key, nil); w.Code != 200 || !strings.Contains(w.Body.String(), `"deleted":true`) {
			t.Fatal("delete", id, w.Code, w.Body.String())
		}
		if w := handlerCall(h, "DELETE", "/v1/sources/"+id, key, nil); w.Code != 404 {
			t.Fatal("deleted twice", id, w.Code)
		}
	}
	if w := handlerCall(h, "GET", "/v1/sources", key, nil); strings.Contains(w.Body.String(), "desktop-pc") || strings.Contains(w.Body.String(), "agy-hub") {
		t.Fatal("deleted sources still listed", w.Body.String())
	}
	if w := handlerCall(h, "GET", "/v1/history?source=desktop-pc", key, nil); w.Code != 200 || strings.Contains(w.Body.String(), "desktop-pc") {
		t.Fatal("history kept", w.Code, w.Body.String())
	}
	if _, err := os.Stat(home); !os.IsNotExist(err) {
		t.Fatal("provider profile kept", err)
	}
	// A Desktop that still synchronizes recreates its source, even with the same receipt.
	if w := handlerCall(h, "POST", "/v1/observations", key, input("obs-1", "desktop-pc", "codex", time.Now().Add(-time.Minute), 40)); w.Code != 200 || strings.Contains(w.Body.String(), `"duplicate":true`) {
		t.Fatal("re-ingest after delete", w.Code, w.Body.String())
	}

	// The operator's environment collector would recreate its source: refused.
	svc.C.Enabled, svc.C.CodexSpace, svc.C.CodexSource = true, space, "desktop-pc"
	if w := handlerCall(h, "DELETE", "/v1/sources/desktop-pc", key, nil); w.Code != 409 {
		t.Fatal("operator source deleted", w.Code)
	}
}

func TestDeleteSourceProfileFailureKeepsSourceForRetry(t *testing.T) {
	if os.Geteuid() == 0 {
		t.Skip("requires unprivileged filesystem permission checks")
	}
	dir := t.TempDir()
	s := newStore(t)
	space, key := newKey(t, s)
	c := Config{ProviderDataDir: filepath.Join(dir, "profiles"), AntigravityBinary: "unused"}
	x, err := s.createProvider(c, space, "agy", "Agy", "antigravity")
	if err != nil {
		t.Fatal(err)
	}
	home, err := providerHome(c, x)
	if err != nil {
		t.Fatal(err)
	}
	blocked := filepath.Join(home, "blocked")
	if err = os.Mkdir(blocked, 0700); err != nil {
		t.Fatal(err)
	}
	if err = os.WriteFile(filepath.Join(blocked, "synthetic-session"), []byte("fixture"), 0600); err != nil {
		t.Fatal(err)
	}
	if err = os.Chmod(blocked, 0500); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = os.Chmod(blocked, 0700) })
	svc := &Service{C: c, Store: s}
	defer svc.Close()
	h := svc.Handler()
	w := handlerCall(h, "DELETE", "/v1/sources/agy", key, nil)
	if w.Code != 500 {
		t.Fatalf("profile removal failure reported as success: %d", w.Code)
	}
	if _, err = s.providerSource(space, "agy"); err != nil {
		t.Fatal("source reference lost after failed cleanup", err)
	}
	if err = os.Chmod(blocked, 0700); err != nil {
		t.Fatal(err)
	}
	if w = handlerCall(h, "DELETE", "/v1/sources/agy", key, nil); w.Code != 200 {
		t.Fatalf("retry: %d", w.Code)
	}
	if _, err = os.Stat(home); !os.IsNotExist(err) {
		t.Fatal("profile remains after retry", err)
	}
}

func TestDeleteSourceUnsafeProfileIsNotForgotten(t *testing.T) {
	s := newStore(t)
	space, key := newKey(t, s)
	c := Config{ProviderDataDir: filepath.Join(t.TempDir(), "profiles"), AntigravityBinary: "unused"}
	x, err := s.createProvider(c, space, "agy", "Agy", "antigravity")
	if err != nil {
		t.Fatal(err)
	}
	home, err := providerHome(c, x)
	if err != nil {
		t.Fatal(err)
	}
	if err = os.Chmod(home, 0755); err != nil {
		t.Fatal(err)
	}
	svc := &Service{C: c, Store: s}
	defer svc.Close()
	h := svc.Handler()
	if w := handlerCall(h, "DELETE", "/v1/sources/agy", key, nil); w.Code != 500 {
		t.Fatalf("unsafe profile forgotten: %d", w.Code)
	}
	if _, err = s.providerSource(space, "agy"); err != nil {
		t.Fatal("source reference lost", err)
	}
	if err = os.Chmod(home, 0700); err != nil {
		t.Fatal(err)
	}
	// A profile already gone is safe to forget, including a retry after partial cleanup.
	if err = os.RemoveAll(home); err != nil {
		t.Fatal(err)
	}
	if w := handlerCall(h, "DELETE", "/v1/sources/agy", key, nil); w.Code != 200 {
		t.Fatalf("missing profile: %d", w.Code)
	}
}

func TestDeletedManagedSourceIsNotRecreatedByLateFailure(t *testing.T) {
	s := newStore(t)
	space, key := newKey(t, s)
	c := Config{CodexDataDir: filepath.Join(t.TempDir(), "codex"), Timeout: time.Second}
	if _, err := s.CreateManagedSource(c, space, "codex", "Codex"); err != nil {
		t.Fatal(err)
	}
	// A scheduler may have captured the source just before the delete request.
	x, err := s.managedSource(space, "codex")
	if err != nil {
		t.Fatal(err)
	}
	svc := &Service{C: c, Store: s}
	defer svc.Close()
	if w := handlerCall(svc.Handler(), "DELETE", "/v1/sources/codex", key, nil); w.Code != 200 {
		t.Fatalf("delete: %d", w.Code)
	}
	svc.collectManaged(context.Background(), x)
	sources, err := s.Sources(space)
	if err != nil || len(sources) != 0 {
		t.Fatalf("late failure recreated deleted source: count=%d err=%v", len(sources), err)
	}
}

func TestRemoveSourcePreservesRevokedSpace(t *testing.T) {
	store := newStore(t)
	space, _ := newKey(t, store)
	other, _ := newKey(t, store)
	const id = "same-source"
	c := Config{CodexDataDir: filepath.Join(t.TempDir(), "profiles")}
	prepare := func(space string) (sourceDeletionTarget, string) {
		t.Helper()
		home, err := store.CreateManagedSource(c, space, id, "Synthetic")
		if err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(home, "fixture"), []byte("synthetic profile"), 0600); err != nil {
			t.Fatal(err)
		}
		now := time.Now().UTC()
		fixture := input("fixture", id, "codex", now, 35)
		ms, err := fixture.Measurements(now)
		if err != nil {
			t.Fatal(err)
		}
		if _, _, err := store.SaveObservation(space, id, fixture.Label, fixture.Provider, "hub", fixture.ID, now, ms, []byte("fixture-digest"), time.Hour); err != nil {
			t.Fatal(err)
		}
		target, err := readSourceDeletionTarget(store.db.QueryRow, space, id)
		if err != nil {
			t.Fatal(err)
		}
		return target, home
	}
	target, home := prepare(space)
	otherTarget, otherHome := prepare(other)

	// The initial target lookup was allowed. The transaction must still check
	// the space state before mutating either SQLite or the profile directory.
	if err := store.Revoke(space); err != nil {
		t.Fatal(err)
	}
	if err := store.removeSource(space, id, target, home); !errors.Is(err, ErrUnauthorized) {
		t.Fatalf("delete on revoked space: %v", err)
	}
	if err := store.removeSource(other, id, otherTarget, otherHome); err != nil {
		t.Fatalf("delete on independent active space: %v", err)
	}
	if _, err := os.Stat(otherHome); !os.IsNotExist(err) {
		t.Fatalf("active profile still present: %v", err)
	}
	history, err := store.History(space, id, 100)
	if err != nil || len(history) != 1 {
		t.Fatalf("revoked history not preserved: %d rows, %v", len(history), err)
	}
	var homeID string
	if err := store.db.QueryRow("SELECT home_id FROM managed_codex WHERE space=? AND source=?", space, id).Scan(&homeID); err != nil || homeID != target.codexHome.String {
		t.Fatalf("revoked profile reference not preserved: %v", err)
	}
	if data, err := os.ReadFile(filepath.Join(home, "fixture")); err != nil || string(data) != "synthetic profile" {
		t.Fatalf("revoked profile files not preserved: %v", err)
	}
}
