package hub

import (
	"archive/tar"
	"bytes"
	"compress/gzip"
	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

type provisionRoundTripper func(*http.Request) (*http.Response, error)

func (f provisionRoundTripper) RoundTrip(r *http.Request) (*http.Response, error) { return f(r) }

func provisionFixtureClient(body []byte) *http.Client {
	return &http.Client{Transport: provisionRoundTripper(func(r *http.Request) (*http.Response, error) {
		return &http.Response{
			StatusCode: http.StatusOK, ContentLength: int64(len(body)),
			Body: io.NopCloser(bytes.NewReader(body)), Request: r,
		}, nil
	})}
}

func TestProviderArtifactInstallAndRestart(t *testing.T) {
	c := Config{ProviderToolsDir: filepath.Join(t.TempDir(), "bin")}
	payload := []byte("#!/bin/sh\n[ \"$1\" = --version ] || exit 1\nprintf 'grok 1.0.41 (fixture)\\n'\n")
	asset, ok := provisionAssetFor("grok")
	if !ok {
		t.Skip("managed downloads are pinned for Linux amd64")
	}
	asset.sha256 = fmt.Sprintf("%x", sha256.Sum256(payload))
	asset.size = int64(len(payload))
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	bad := append([]byte(nil), payload...)
	bad[0] = 'X'
	if code := installProviderAsset(ctx, c, asset, provisionFixtureClient(bad)); code != "integrity_failed" {
		t.Fatalf("bad checksum: %s", code)
	}
	if _, err := provisionedExecutable(c, asset); err == nil {
		t.Fatal("a failed install published a binary")
	}
	if code := installProviderAsset(ctx, c, asset, provisionFixtureClient(payload)); code != "" {
		t.Fatalf("install: %s", code)
	}
	// A new service finds the atomic install on disk without any in-memory job state.
	svc := &Service{C: c}
	binary, err := verifyProvisionedExecutable(c, asset, &svc.provision.digests)
	if err != nil || !strings.HasSuffix(binary, "/grok-1.0.41/grok") {
		t.Fatalf("ready binary not found: %q %v", binary, err)
	}
	info, err := os.Stat(binary)
	if err != nil {
		t.Fatal(err)
	}
	// Simulate an updater substituting an executable without changing its size or mtime.
	replacement := binary + ".new"
	if err := os.WriteFile(replacement, bad, 0500); err != nil {
		t.Fatal(err)
	}
	if err := os.Chtimes(replacement, info.ModTime(), info.ModTime()); err != nil {
		t.Fatal(err)
	}
	if err := os.Rename(replacement, binary); err != nil {
		t.Fatal(err)
	}
	if _, err := verifyProvisionedExecutable(c, asset, &svc.provision.digests); !errors.Is(err, errProvisionIntegrity) {
		t.Fatalf("modified executable accepted: %v", err)
	}
	if code := installProviderAsset(ctx, c, asset, provisionFixtureClient(payload)); code != "" {
		t.Fatalf("repair: %s", code)
	}
	if repaired, err := verifyProvisionedExecutable(c, asset, &svc.provision.digests); err != nil || repaired != binary {
		t.Fatalf("repaired executable not found: %q %v", repaired, err)
	}
	entries, err := os.ReadDir(c.ProviderToolsDir)
	if err != nil || len(entries) != 1 {
		t.Fatalf("temporary installer files left behind: %v %v", entries, err)
	}
}

func TestProviderArchiveRejectsLinkAndTraversal(t *testing.T) {
	for _, h := range []tar.Header{
		{Name: "../outside", Typeflag: tar.TypeReg, Mode: 0755},
		{Name: "antigravity", Typeflag: tar.TypeSymlink, Linkname: "../outside", Mode: 0755},
	} {
		t.Run(h.Name, func(t *testing.T) {
			dir := t.TempDir()
			var compressed bytes.Buffer
			gz := gzip.NewWriter(&compressed)
			tw := tar.NewWriter(gz)
			if err := tw.WriteHeader(&h); err != nil {
				t.Fatal(err)
			}
			if err := tw.Close(); err != nil {
				t.Fatal(err)
			}
			if err := gz.Close(); err != nil {
				t.Fatal(err)
			}
			download := filepath.Join(dir, "download")
			if err := os.WriteFile(download, compressed.Bytes(), 0600); err != nil {
				t.Fatal(err)
			}
			asset := provisionAssetsAMD64["antigravity"]
			if err := extractProviderAsset(context.Background(), asset, download, dir); err == nil {
				t.Fatal("accepted unsafe tar entry")
			}
		})
	}
}

func TestProviderInstallationRoutes(t *testing.T) {
	dir := t.TempDir()
	// Force a bounded storage failure before any test can access the network.
	storage := filepath.Join(dir, "file")
	if err := os.WriteFile(storage, nil, 0600); err != nil {
		t.Fatal(err)
	}
	store := newStore(t)
	_, token := newKey(t, store)
	svc := &Service{C: Config{ProviderToolsDir: storage}, Store: store}
	defer svc.closeProvisioning()
	handler := svc.Handler()
	call := func(method, path, body string) *httptest.ResponseRecorder {
		result := httptest.NewRecorder()
		req := httptest.NewRequest(method, path, strings.NewReader(body))
		req.Header.Set("Authorization", "Bearer "+token)
		handler.ServeHTTP(result, req)
		return result
	}
	const endpoint = "/v1/provider-installations"
	if w := handlerCall(handler, http.MethodPost, endpoint+"/grok", "", nil); w.Code != http.StatusUnauthorized {
		t.Fatalf("unauthenticated installation accepted: %d", w.Code)
	}
	if w := handlerCall(handler, http.MethodGet, endpoint, "", nil); w.Code != http.StatusUnauthorized {
		t.Fatalf("unauthenticated inventory accepted: %d", w.Code)
	}
	res := call(http.MethodGet, endpoint, "")
	var installations []providerInstallation
	if res.Code != http.StatusOK || json.Unmarshal(res.Body.Bytes(), &installations) != nil || len(installations) != len(provisionProviders) {
		t.Fatalf("unexpected inventory: %d %s", res.Code, res.Body.String())
	}
	for _, test := range []struct {
		provider, body string
		status         int
	}{
		{"other", "", http.StatusNotFound},
		{"grok", `{"url":"https://example.invalid"}`, http.StatusBadRequest},
	} {
		if res := call(http.MethodPost, endpoint+"/"+test.provider, test.body); res.Code != test.status {
			t.Fatalf("%s: unexpected status %d", test.provider, res.Code)
		}
	}
	if _, ok := provisionAssetFor("grok"); !ok {
		return
	}
	res = call(http.MethodPost, endpoint+"/grok", "")
	if res.Code != http.StatusAccepted {
		t.Fatalf("installation did not start: %d %s", res.Code, res.Body.String())
	}
	svc.provision.wg.Wait()
	res = call(http.MethodPost, endpoint+"/grok", "")
	var failure providerInstallation
	if res.Code != http.StatusTooManyRequests || json.Unmarshal(res.Body.Bytes(), &failure) != nil || failure.ErrorCode != "storage_unavailable" {
		t.Fatalf("expected cooldown and safe error: %d %s", res.Code, res.Body.String())
	}
}
