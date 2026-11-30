package hub

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func expectLoginDeadline(t *testing.T, value string, ttl time.Duration) {
	t.Helper()
	deadline, err := time.Parse(time.RFC3339Nano, value)
	if err != nil || time.Until(deadline) > ttl || time.Until(deadline) < ttl-10*time.Second {
		t.Fatalf("unexpected login deadline %q for %s: %v", value, ttl, err)
	}
}

func TestProviderLoginURLValidation(t *testing.T) {
	google := "https://accounts.google.com/o/oauth2/auth?client_id=fixture&code_challenge=challenge&code_challenge_method=S256&redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&response_type=code&state=fixture"
	claude := "https://claude.com/cai/oauth/authorize?client_id=fixture&code=true&code_challenge=challenge&code_challenge_method=S256&redirect_uri=https%3A%2F%2Fplatform.claude.com%2Foauth%2Fcode%2Fcallback&response_type=code&state=fixture"
	for _, v := range []struct{ provider, raw string }{{"antigravity", google}, {"claude", claude}, {"grok", "https://accounts.x.ai/oauth2/device?user_code=ABCD-EF12"}} {
		if _, _, err := validateProviderLoginURL(v.provider, v.raw); err != nil {
			t.Fatalf("valid %s: %v", v.provider, err)
		}
	}
	for _, v := range []struct{ provider, raw string }{{"antigravity", strings.Replace(google, "accounts.google.com", "accounts.google.com.evil.invalid", 1)}, {"antigravity", google + "&access_token=secret"}, {"claude", strings.Replace(claude, "platform.claude.com", "evil.invalid", 1)}, {"grok", "https://accounts.x.ai/oauth2/device?user_code=bad"}, {"grok", "https://accounts.x.ai:444/oauth2/device?user_code=ABCD-EF12"}} {
		if _, _, err := validateProviderLoginURL(v.provider, v.raw); err == nil {
			t.Fatalf("accepted invalid %s URL", v.provider)
		}
	}
	for _, code := range []string{"", "hello\nworld", "https://evil.invalid", " spaces ", strings.Repeat("x", 1025)} {
		if safeProviderLoginCode(code) {
			t.Fatalf("accepted invalid code")
		}
	}
}

func TestProviderLoginFlowAndIsolation(t *testing.T) {
	dir := t.TempDir()
	s := newStore(t)
	space, key := newKey(t, s)
	_, other := newKey(t, s)
	bin := filepath.Join(dir, "agy-stub")
	script := `#!/bin/sh
printf '%s\n' 'https://accounts.google.com/o/oauth2/auth?client_id=fixture&code_challenge=challenge&code_challenge_method=S256&redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&response_type=code&state=fixture'
IFS= read -r code
[ "$code" = 'SYNTHETIC_CODE' ] || exit 1
exit 0
`
	if err := os.WriteFile(bin, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	c := Config{ProviderDataDir: filepath.Join(dir, "profiles"), AntigravityBinary: bin, Interval: time.Hour, Retention: time.Hour}
	svc := &Service{C: c, Store: s}
	defer svc.Close()
	if _, err := s.createProvider(c, space, "agy-test", "Agy", "antigravity"); err != nil {
		t.Fatal(err)
	}
	h := svc.Handler()
	route := "/v1/provider-sources/agy-test/login"
	if w := handlerCall(h, "POST", route, "", nil); w.Code != 401 {
		t.Fatal("missing auth accepted", w.Code)
	}
	if w := handlerCall(h, "GET", route, other, nil); w.Code != 404 {
		t.Fatal("other space accessed", w.Code)
	}
	w := handlerCall(h, "POST", route, key, nil)
	if w.Code != 202 {
		t.Fatal("start", w.Code, w.Body.String())
	}
	var started providerLoginView
	if err := json.Unmarshal(w.Body.Bytes(), &started); err != nil {
		t.Fatal(err)
	}
	expectLoginDeadline(t, started.ExpiresAt, 10*time.Minute)
	var v providerLoginView
	deadline := time.Now().Add(3 * time.Second)
	for time.Now().Before(deadline) {
		w := handlerCall(h, "GET", route, key, nil)
		_ = json.Unmarshal(w.Body.Bytes(), &v)
		if v.State == "awaiting_code" {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	if v.State != "awaiting_code" || !strings.HasPrefix(v.URL, "https://accounts.google.com/") {
		t.Fatalf("unexpected login state %+v", v)
	}
	if v.ExpiresAt != started.ExpiresAt {
		t.Fatal("deadline changed before code submission")
	}
	if w := handlerCall(h, "POST", route+"/complete", other, map[string]string{"code": "SYNTHETIC_CODE"}); w.Code != 404 {
		t.Fatal("cross-space complete", w.Code)
	}
	w = handlerCall(h, "POST", route+"/complete", key, map[string]string{"code": "SYNTHETIC_CODE"})
	if w.Code != 200 {
		t.Fatal("complete", w.Code, w.Body.String())
	}
	var finalizing providerLoginView
	if err := json.Unmarshal(w.Body.Bytes(), &finalizing); err != nil || finalizing.ExpiresAt != started.ExpiresAt {
		t.Fatalf("deadline changed during finalization: %+v %v", finalizing, err)
	}
	for time.Now().Before(deadline) {
		w := handlerCall(h, "GET", route, key, nil)
		v = providerLoginView{}
		_ = json.Unmarshal(w.Body.Bytes(), &v)
		if v.State == "succeeded" || v.State == "failed" {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	if v.State != "succeeded" || v.URL != "" || v.Code != "" {
		t.Fatalf("result %+v", v)
	}
	if v.ExpiresAt != "" {
		t.Fatal("terminal state retained a deadline")
	}
	x, err := s.providerSource(space, "agy-test")
	if err != nil || x.Enabled {
		t.Fatal("login improperly enabled collection", err)
	}
	// The first read runs before "succeeded", without waiting for Desktop. This
	// stub has no quota to give: the failure is recorded on the source instead.
	if d, err := svc.managedDetail(space, "agy-test"); err != nil || d.LastAttempt == "" || d.Error == "" || d.Ready {
		t.Fatalf("first read not recorded after login: %+v %v", d, err)
	}
	if _, err = s.createProvider(c, space, "cancel-test", "Agy cancel", "antigravity"); err != nil {
		t.Fatal(err)
	}
	cancelRoute := "/v1/provider-sources/cancel-test/login"
	if w := handlerCall(h, "POST", cancelRoute, key, nil); w.Code != 202 {
		t.Fatal("start cancel", w.Code)
	}
	for time.Now().Before(deadline) {
		w := handlerCall(h, "GET", cancelRoute, key, nil)
		v = providerLoginView{}
		_ = json.Unmarshal(w.Body.Bytes(), &v)
		if v.State == "awaiting_code" {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	if v.State != "awaiting_code" {
		t.Fatalf("cancel setup: %+v", v)
	}
	if w := handlerCall(h, "DELETE", cancelRoute, key, nil); w.Code != 200 {
		t.Fatal("cancel", w.Code)
	}
	for time.Now().Before(deadline) {
		w := handlerCall(h, "GET", cancelRoute, key, nil)
		v = providerLoginView{}
		_ = json.Unmarshal(w.Body.Bytes(), &v)
		if v.State == "cancelled" {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	if v.State != "cancelled" || v.URL != "" {
		t.Fatalf("cancel result %+v", v)
	}
}

func TestProviderLoginReauthRejectsChangedClaudeAccount(t *testing.T) {
	dir := t.TempDir()
	s := newStore(t)
	space, key := newKey(t, s)
	bin := filepath.Join(dir, "claude-stub")
	script := `#!/bin/sh
case "$1" in
  --safe-mode) printf '%s\n' '{"loggedIn":true,"authMethod":"claude.ai","email":"other@example.invalid","orgId":"org"}'; exit 0;;
esac
printf '%s\n' 'https://claude.com/cai/oauth/authorize?client_id=fixture&code=true&code_challenge=challenge&code_challenge_method=S256&redirect_uri=https%3A%2F%2Fplatform.claude.com%2Foauth%2Fcode%2Fcallback&response_type=code&state=fixture'
IFS= read -r code
[ "$code" = 'SYNTHETIC_CODE' ] || exit 1
`
	if err := os.WriteFile(bin, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	c := Config{ProviderDataDir: filepath.Join(dir, "profiles"), ClaudeBinary: bin, Interval: time.Hour, Retention: time.Hour}
	svc := &Service{C: c, Store: s}
	defer svc.Close()
	if _, err := s.createProvider(c, space, "claude-test", "Claude", "claude"); err != nil {
		t.Fatal(err)
	}
	identity, _ := json.Marshal([]string{"claude", "first@example.invalid", "org"})
	alias, err := s.IdentityAlias(space, string(identity))
	if err != nil {
		t.Fatal(err)
	}
	if _, err = s.db.Exec("UPDATE managed_providers SET identity_alias=? WHERE space=? AND source=?", alias, space, "claude-test"); err != nil {
		t.Fatal(err)
	}
	h := svc.Handler()
	route := "/v1/provider-sources/claude-test/login"
	w := handlerCall(h, "POST", route, key, nil)
	if w.Code != 202 {
		t.Fatal("start", w.Code, w.Body.String())
	}
	var started providerLoginView
	if err := json.Unmarshal(w.Body.Bytes(), &started); err != nil {
		t.Fatal(err)
	}
	expectLoginDeadline(t, started.ExpiresAt, 10*time.Minute)
	deadline := time.Now().Add(3 * time.Second)
	var v providerLoginView
	for time.Now().Before(deadline) {
		w := handlerCall(h, "GET", route, key, nil)
		v = providerLoginView{}
		_ = json.Unmarshal(w.Body.Bytes(), &v)
		if v.State == "awaiting_code" {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	if v.State != "awaiting_code" {
		t.Fatalf("state %+v", v)
	}
	if w := handlerCall(h, "POST", route+"/complete", key, map[string]string{"code": "SYNTHETIC_CODE"}); w.Code != 200 {
		t.Fatal("complete", w.Code, w.Body.String())
	}
	for time.Now().Before(deadline) {
		w := handlerCall(h, "GET", route, key, nil)
		v = providerLoginView{}
		_ = json.Unmarshal(w.Body.Bytes(), &v)
		if v.State == "failed" || v.State == "succeeded" {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	if v.State != "failed" || v.ErrorCode != "identity_mismatch" || v.URL != "" {
		t.Fatalf("unexpected reauth %+v", v)
	}
	x, err := s.providerSource(space, "claude-test")
	if err != nil || x.alias != alias {
		t.Fatal("pinned identity changed", err)
	}
}

func TestProviderLoginGrokDeviceAndCancellation(t *testing.T) {
	dir := t.TempDir()
	s := newStore(t)
	space, key := newKey(t, s)
	bin := filepath.Join(dir, "grok-stub")
	script := "#!/bin/sh\nprintf '%s\\n' 'https://accounts.x.ai/oauth2/device?user_code=ABCD-EF12' >&2\nprintf '%s\\n' 'DO_NOT_RETURN_THIS_DIAGNOSTIC' >&2\nsleep 20\n"
	if err := os.WriteFile(bin, []byte(script), 0700); err != nil {
		t.Fatal(err)
	}
	c := Config{ProviderDataDir: filepath.Join(dir, "profiles"), GrokBinary: bin, Interval: time.Hour, Retention: time.Hour}
	svc := &Service{C: c, Store: s}
	defer svc.Close()
	if _, err := s.createProvider(c, space, "grok-test", "Grok", "grok"); err != nil {
		t.Fatal(err)
	}
	h := svc.Handler()
	route := "/v1/provider-sources/grok-test/login"
	w := handlerCall(h, "POST", route, key, nil)
	if w.Code != 202 {
		t.Fatal(w.Code)
	}
	var started providerLoginView
	if err := json.Unmarshal(w.Body.Bytes(), &started); err != nil {
		t.Fatal(err)
	}
	expectLoginDeadline(t, started.ExpiresAt, 15*time.Minute)
	deadline := time.Now().Add(3 * time.Second)
	var v providerLoginView
	for time.Now().Before(deadline) {
		w := handlerCall(h, "GET", route, key, nil)
		if strings.Contains(w.Body.String(), "DO_NOT_RETURN") {
			t.Fatal("raw output leaked")
		}
		v = providerLoginView{}
		_ = json.Unmarshal(w.Body.Bytes(), &v)
		if v.State == "pending" {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	if v.State != "pending" || v.URL != "https://accounts.x.ai/oauth2/device" || v.Code != "ABCD-EF12" {
		t.Fatalf("unexpected state %+v", v)
	}
	if v.ExpiresAt != started.ExpiresAt {
		t.Fatal("device deadline changed")
	}
	if w := handlerCall(h, "POST", route+"/complete", key, map[string]string{"code": "ignored"}); w.Code != 409 {
		t.Fatal("device flow accepted code", w.Code)
	}
	if w := handlerCall(h, "DELETE", route, key, nil); w.Code != 200 {
		t.Fatal(w.Code)
	}
	for time.Now().Before(deadline) {
		w := handlerCall(h, "GET", route, key, nil)
		v = providerLoginView{}
		_ = json.Unmarshal(w.Body.Bytes(), &v)
		if v.State == "cancelled" {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	if v.State != "cancelled" || v.Code != "" || v.URL != "" {
		t.Fatalf("unexpected cancel %+v", v)
	}
}
