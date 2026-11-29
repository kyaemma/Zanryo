package hub

import (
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
