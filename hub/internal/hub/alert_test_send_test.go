package hub

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"log"
	"mime"
	"mime/multipart"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

func newAlertTestService(t *testing.T, transport http.RoundTripper) (*Service, string, string) {
	t.Helper()
	dir := t.TempDir()
	if err := os.Chmod(dir, 0700); err != nil {
		t.Fatal(err)
	}
	s, err := OpenStore(filepath.Join(dir, "hub.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { s.Close() })
	space, key := newKey(t, s)
	if transport == nil {
		transport = transportFunc(func(*http.Request) (*http.Response, error) {
			return nil, errors.New("unexpected test request")
		})
	}
	return &Service{C: Config{DB: filepath.Join(dir, "hub.db"), AlertKeyFile: filepath.Join(dir, "alerts.key"), Threshold: 80, Interval: time.Minute, Timeout: time.Second, Retention: 24 * time.Hour}, Store: s, Client: &http.Client{Transport: transport}}, space, key
}

func explicitAlert(svc *Service, key, channel string) *httptest.ResponseRecorder {
	return handlerCall(svc.Handler(), "POST", "/v1/alert-settings/test", key, map[string]string{"destination": channel})
}

// decodeDiscordTest checks the branded test embed: Zanryo pink accent, the Zanryo
// banner uploaded as an attachment, a fixed webhook name and no mentions.
func decodeDiscordTest(t *testing.T, r *http.Request) map[string]json.RawMessage {
	t.Helper()
	mediaType, params, err := mime.ParseMediaType(r.Header.Get("Content-Type"))
	if err != nil || mediaType != "multipart/form-data" {
		t.Fatalf("Discord test is not multipart: %q", r.Header.Get("Content-Type"))
	}
	form, err := multipart.NewReader(r.Body, params["boundary"]).ReadForm(1 << 20)
	if err != nil {
		t.Fatal("invalid multipart")
	}
	defer form.RemoveAll()
	if len(form.Value) != 1 || len(form.File) != 1 || len(form.Value["payload_json"]) != 1 || len(form.File["files[0]"]) != 1 {
		t.Fatal("unexpected multipart fields")
	}
	f, err := form.File["files[0]"][0].Open()
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	image, _ := io.ReadAll(f)
	if form.File["files[0]"][0].Filename != discordBannerName || !bytes.Equal(image, discordBanner) || !bytes.HasPrefix(image, []byte("\x89PNG")) {
		t.Error("banner attachment missing or altered")
	}
	var body map[string]json.RawMessage
	if json.Unmarshal([]byte(form.Value["payload_json"][0]), &body) != nil {
		t.Fatal("invalid payload_json")
	}
	var username, avatar string
	json.Unmarshal(body["username"], &username)
	json.Unmarshal(body["avatar_url"], &avatar)
	if username != "Zanryo" || avatar != discordAvatar || body["content"] != nil {
		t.Error("unexpected Discord identity or content")
	}
	var embeds []map[string]json.RawMessage
	if json.Unmarshal(body["embeds"], &embeds) != nil || len(embeds) != 1 {
		t.Fatal("expected exactly one embed")
	}
	embed := embeds[0]
	var color int
	json.Unmarshal(embed["color"], &color)
	if color != discordAccent || body["components"] != nil || body["flags"] != nil {
		t.Error("expected the Zanryo pink accent on a classic embed (no Components V2)")
	}
	var img struct{ URL string }
	json.Unmarshal(embed["image"], &img)
	if img.URL != "attachment://"+discordBannerName {
		t.Error("embed does not display the banner")
	}
	var title, description string
	json.Unmarshal(embed["title"], &title)
	json.Unmarshal(embed["description"], &description)
	if !strings.Contains(title, "Zanryo Hub") || !strings.Contains(description, "test") || !strings.Contains(description, "aucune alerte de quota") || strings.ContainsAny(description, "%0123456789") {
		t.Errorf("test embed text unclear or looks like a quota alert: %q / %q", title, description)
	}
	return body
}

func assertNoAlertState(t *testing.T, s *Store) {
	t.Helper()
	for _, table := range []string{"alerts", "cooldowns", "measurements", "events"} {
		var count int
		if err := s.db.QueryRow("SELECT count(*) FROM " + table).Scan(&count); err != nil || count != 0 {
			t.Fatalf("explicit test changed %s: count=%d err=%v", table, count, err)
		}
	}
}

func TestExplicitAlertContractAndIsolation(t *testing.T) {
	var requests []*http.Request
	var texts []string
	client := transportFunc(func(r *http.Request) (*http.Response, error) {
		requests = append(requests, r)
		if r.Method != "POST" || r.URL.Scheme != "https" {
			t.Error("invalid notification request")
		}
		var body map[string]json.RawMessage
		var text string
		if r.URL.Host == "discord.com" {
			if strings.HasPrefix(r.Header.Get("Content-Type"), "multipart/") {
				body = decodeDiscordTest(t, r)
			} else if r.Header.Get("Content-Type") != "application/json" || json.NewDecoder(r.Body).Decode(&body) != nil || body["embeds"] != nil {
				t.Fatal("automatic Discord alert must stay plain JSON text")
			}
			var username, avatar string
			json.Unmarshal(body["username"], &username)
			json.Unmarshal(body["avatar_url"], &avatar)
			if username != "Zanryo" || avatar != discordAvatar {
				t.Error("Discord message not signed as Zanryo")
			}
			if r.URL.RawQuery != "wait=true" {
				t.Error("Discord delivery was not confirmed")
			}
			var mentions struct {
				Parse []string `json:"parse"`
			}
			if json.Unmarshal(body["allowed_mentions"], &mentions) != nil || mentions.Parse == nil || len(mentions.Parse) != 0 {
				t.Error("Discord mentions not suppressed")
			}
			if body["content"] != nil {
				json.Unmarshal(body["content"], &text)
			} else {
				text = alertTestMessage // the embed text is checked by decodeDiscordTest
			}
		} else if r.URL.Host == "api.telegram.org" {
			if r.Header.Get("Content-Type") != "application/json" || json.NewDecoder(r.Body).Decode(&body) != nil {
				t.Fatal("invalid payload")
			}
			var chat string
			json.Unmarshal(body["chat_id"], &chat)
			if chat != "-100123456" || len(body) != 2 {
				t.Error("Telegram destination or plain text changed")
			}
			json.Unmarshal(body["text"], &text)
		} else {
			t.Fatal("request escaped provider allowlist")
		}
		texts = append(texts, text)
		return acceptedAlertResponse(), nil
	})
	svc, _, ka := newAlertTestService(t, client)
	b, kb := newKey(t, svc.Store)
	alertPatch(t, svc, ka, map[string]any{"discord_webhook": discordA, "telegram": map[string]string{"token": telegramToken, "chat_id": "-100123456"}})
	alertPatch(t, svc, kb, map[string]any{"discord_webhook": discordB})
	if w := handlerCall(svc.Handler(), "GET", "/v1/alert-settings", ka, nil); w.Code != 200 || len(requests) != 0 {
		t.Fatal("reading or saving settings sent a message")
	}
	for _, item := range []struct{ key, channel string }{{ka, "discord"}, {ka, "telegram"}, {kb, "discord"}} {
		w := explicitAlert(svc, item.key, item.channel)
		var response map[string]string
		if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &response) != nil || len(response) != 2 || response["destination"] != item.channel || response["status"] != "sent" || w.Header().Get("Cache-Control") != "no-store" {
			t.Fatalf("unexpected test response: HTTP %d", w.Code)
		}
	}
	if len(requests) != 3 || requests[0].URL.Path == requests[2].URL.Path {
		t.Fatal("test destinations crossed spaces")
	}
	for _, text := range texts {
		if text != alertTestMessage {
			t.Fatal("explicit test disclosed a measurement")
		}
	}
	assertNoAlertState(t, svc.Store)
	if w := explicitAlert(svc, ka, "discord"); w.Code != 429 || w.Header().Get("Retry-After") == "" {
		t.Fatal("missing independent test rate limit")
	}
	if w := explicitAlert(svc, kb, "telegram"); w.Code != 409 {
		t.Fatal("unconfigured destination accepted")
	}
	for _, key := range []string{"", "invalid"} {
		if w := explicitAlert(svc, key, "discord"); w.Code != 401 {
			t.Fatal("unauthorized test")
		}
	}
	if err := svc.Store.Revoke(b); err != nil {
		t.Fatal(err)
	}
	if w := explicitAlert(svc, kb, "discord"); w.Code != 401 || len(requests) != 3 {
		t.Fatal("revoked key sent a test")
	}
	// The test neither creates automatic alert state nor suppresses a real transition.
	ingestAlert(t, svc, ka, "high", 95)
	ingestAlert(t, svc, ka, "still-high", 99)
	if len(requests) != 5 {
		t.Fatal("test changed automatic deduplication")
	}
	ingestAlert(t, svc, ka, "recovered", 10)
	if len(requests) != 7 || !strings.Contains(texts[5], "source desktop") || !strings.Contains(texts[5], "below threshold") {
		t.Fatal("automatic recovery or source attribution changed")
	}
}

func TestExplicitAlertStrictRequest(t *testing.T) {
	var calls atomic.Int32
	svc, _, key := newAlertTestService(t, transportFunc(func(*http.Request) (*http.Response, error) {
		calls.Add(1)
		return acceptedAlertResponse(), nil
	}))
	alertPatch(t, svc, key, map[string]any{"discord_webhook": discordA})
	for _, raw := range []string{
		``, `null`, `[]`, `{}`, `{"destination":null}`, `{"destination":1}`,
		`{"destination":"all"}`, `{"destination":"Discord"}`, `{"destination":"discord","text":"custom"}`,
		`{"destination":"discord","space":"other"}`, `{"destination":"discord","url":"https://127.0.0.1/"}`,
		`{"destination":"telegram","destination":"discord"}`, `{"destination":"discord","destin\u0061tion":"discord"}`,
		`{"destination":"discord"} {}`, `{"destination":"discord"} false`, `{"destination":"discord"`,
		`{"destination":"discord","extra":"` + strings.Repeat("x", 1024) + `"}`,
	} {
		r := httptest.NewRequest("POST", "/v1/alert-settings/test", strings.NewReader(raw))
		r.Header.Set("Authorization", "Bearer "+key)
		w := httptest.NewRecorder()
		svc.Handler().ServeHTTP(w, r)
		if w.Code != 400 || w.Header().Get("Cache-Control") != "no-store" {
			t.Fatalf("invalid test body accepted: HTTP %d", w.Code)
		}
	}
	for _, method := range []string{"GET", "PATCH", "DELETE"} {
		if w := handlerCall(svc.Handler(), method, "/v1/alert-settings/test", key, nil); w.Code != 405 {
			t.Fatal("test accepts a method other than POST")
		}
	}
	if calls.Load() != 0 {
		t.Fatal("invalid request sent a notification")
	}
	if w := explicitAlert(svc, key, "discord"); w.Code != 200 {
		t.Fatal("invalid requests consumed test allowance")
	}
}

func TestExplicitAlertRateLimitConcurrentRestartAndReplacement(t *testing.T) {
	var calls, successes, limited atomic.Int32
	svc, _, key := newAlertTestService(t, transportFunc(func(*http.Request) (*http.Response, error) {
		calls.Add(1)
		return acceptedAlertResponse(), nil
	}))
	alertPatch(t, svc, key, map[string]any{"discord_webhook": discordA})
	var wg sync.WaitGroup
	// Separate service locks still share the atomic SQLite reservation.
	services := []*Service{svc, {C: svc.C, Store: svc.Store, Client: svc.Client}}
	for i := range 20 {
		candidate := services[i%len(services)]
		wg.Add(1)
		go func() {
			defer wg.Done()
			switch explicitAlert(candidate, key, "discord").Code {
			case 200:
				successes.Add(1)
			case 429:
				limited.Add(1)
			}
		}()
	}
	wg.Wait()
	if calls.Load() != 1 || successes.Load() != 1 || limited.Load() != 19 {
		t.Fatal("concurrent tests bypassed limit")
	}
	alertPatch(t, svc, key, map[string]any{"discord_webhook": discordB})
	if w := explicitAlert(svc, key, "discord"); w.Code != 429 || calls.Load() != 1 {
		t.Fatal("replacement bypassed channel limit")
	}
	if err := svc.Store.Close(); err != nil {
		t.Fatal(err)
	}
	s, err := OpenStore(svc.C.DB)
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	svc = &Service{C: svc.C, Store: s, Client: svc.Client}
	if w := explicitAlert(svc, key, "discord"); w.Code != 429 || calls.Load() != 1 {
		t.Fatal("restart bypassed limit")
	}
	if _, err := s.db.Exec("UPDATE alert_test_limits SET until_at=?", stamp(time.Now().Add(-time.Second))); err != nil {
		t.Fatal(err)
	}
	if w := explicitAlert(svc, key, "discord"); w.Code != 200 || calls.Load() != 2 {
		t.Fatal("expired test limit did not permit explicit retry")
	}
}

func TestAutomaticAlertMessagesDistinguishSources(t *testing.T) {
	var texts []string
	svc, space, key := newAlertTestService(t, transportFunc(func(r *http.Request) (*http.Response, error) {
		var body struct {
			Content string `json:"content"`
		}
		if json.NewDecoder(r.Body).Decode(&body) != nil {
			t.Fatal("invalid automatic alert payload")
		}
		texts = append(texts, body.Content)
		return acceptedAlertResponse(), nil
	}))
	alertPatch(t, svc, key, map[string]any{"discord_webhook": discordA})
	for _, source := range []string{"personal-source", "work-source"} {
		m := Measurement{Origin: "client", Source: source, Provider: "codex", Account: "PRIVATE_ACCOUNT_FIXTURE", Instance: "PRIVATE_INSTANCE_FIXTURE", Kind: "subscription", Bucket: "quota", Window: "primary", Used: 95, Remaining: 5, CollectedAt: time.Now()}
		if _, _, err := svc.Store.SaveObservation(space, source, "Private label", "codex", "client", source, m.CollectedAt, []Measurement{m}, []byte(source), 24*time.Hour); err != nil {
			t.Fatal(err)
		}
		svc.notify(context.Background(), space, m)
	}
	if len(texts) != 2 || texts[0] == texts[1] || !strings.Contains(texts[0], "source personal-source") || !strings.Contains(texts[1], "source work-source") {
		t.Fatal("same-provider source messages were indistinguishable")
	}
	for _, text := range texts {
		if strings.Contains(text, "PRIVATE_") {
			t.Fatal("account or instance identity escaped into notification")
		}
	}
}

func TestExplicitAlertProviderFailures(t *testing.T) {
	for _, item := range []struct {
		name, channel, body string
		status, want        int
	}{
		{"discord-success", "discord", `{"id":"123456"}`, 200, 200},
		{"discord-empty", "discord", ``, 204, 502},
		{"discord-missing-id", "discord", `{}`, 200, 502},
		{"discord-rejected", "discord", `{"message":"FIXTURE_SECRET"}`, 400, 502},
		{"discord-redirect", "discord", ``, 307, 502},
		{"telegram-success", "telegram", `{"ok":true,"result":{}}`, 200, 200},
		{"telegram-false", "telegram", `{"ok":false,"description":"FIXTURE_SECRET"}`, 200, 502},
		{"telegram-missing-ok", "telegram", `{"result":{}}`, 200, 502},
		{"telegram-empty", "telegram", ``, 204, 502},
		{"telegram-invalid-json", "telegram", `bad FIXTURE_SECRET`, 200, 502},
		{"telegram-contradictory", "telegram", `{"ok":true,"error_code":429,"parameters":{"retry_after":120}}`, 200, 429},
		{"oversized-response", "discord", strings.Repeat("x", 65537), 200, 502},
	} {
		t.Run(item.name, func(t *testing.T) {
			var calls atomic.Int32
			svc, _, key := newAlertTestService(t, transportFunc(func(*http.Request) (*http.Response, error) {
				calls.Add(1)
				return &http.Response{StatusCode: item.status, Header: http.Header{"Location": []string{"https://127.0.0.1/FIXTURE_SECRET"}}, Body: io.NopCloser(strings.NewReader(item.body))}, nil
			}))
			alertPatch(t, svc, key, map[string]any{"discord_webhook": discordA, "telegram": map[string]string{"token": telegramToken, "chat_id": "-100123456"}})
			w := explicitAlert(svc, key, item.channel)
			if w.Code != item.want || calls.Load() != 1 || strings.Contains(w.Body.String(), "FIXTURE_SECRET") {
				t.Fatalf("provider outcome incorrectly handled: HTTP %d", w.Code)
			}
			if w := explicitAlert(svc, key, item.channel); w.Code != 429 || calls.Load() != 1 {
				t.Fatal("provider failure was retried immediately")
			}
		})
	}
}

func TestExplicitAlertProviderCooldownSharedWithAutomatic(t *testing.T) {
	for _, first := range []string{"test", "automatic"} {
		t.Run(first, func(t *testing.T) {
			var calls atomic.Int32
			svc, space, key := newAlertTestService(t, transportFunc(func(*http.Request) (*http.Response, error) {
				calls.Add(1)
				return &http.Response{StatusCode: 429, Header: http.Header{"Retry-After": []string{"90"}}, Body: io.NopCloser(strings.NewReader(`{"ok":false,"error_code":429,"parameters":{"retry_after":120}}`))}, nil
			}))
			alertPatch(t, svc, key, map[string]any{"telegram": map[string]string{"token": telegramToken, "chat_id": "-100123456"}})
			if first == "test" {
				if w := explicitAlert(svc, key, "telegram"); w.Code != 429 {
					t.Fatal("provider test 429 not surfaced")
				}
				ingestAlert(t, svc, key, "automatic-after-test", 95)
			} else {
				ingestAlert(t, svc, key, "automatic-first", 95)
			}
			w := explicitAlert(svc, key, "telegram")
			retry, err := strconv.Atoi(w.Header().Get("Retry-After"))
			if w.Code != 429 || err != nil || retry < 119 || calls.Load() != 1 {
				t.Fatal("test and automatic alert ignored shared provider cooldown")
			}
			dest, err := svc.Store.secretHash("destination", space, "telegram", telegramToken+"/-100123456")
			if err != nil {
				t.Fatal(err)
			}
			until, rate, err := svc.Store.Cooldown(space, dest)
			if err != nil || rate != 1 || time.Until(until) < 119*time.Second {
				t.Fatal("Telegram body Retry-After not persisted")
			}
		})
	}
}

func TestExplicitAlertCancellationTimeoutAndSecrecy(t *testing.T) {
	var logs bytes.Buffer
	previous := log.Writer()
	log.SetOutput(&logs)
	defer log.SetOutput(previous)
	var calls atomic.Int32
	svc, _, key := newAlertTestService(t, transportFunc(func(r *http.Request) (*http.Response, error) {
		calls.Add(1)
		<-r.Context().Done()
		return nil, errors.New("FIXTURE_SECRET " + telegramToken + " " + discordA)
	}))
	svc.C.Timeout = 10 * time.Millisecond
	alertPatch(t, svc, key, map[string]any{"discord_webhook": discordA})
	start := time.Now()
	w := explicitAlert(svc, key, "discord")
	if w.Code != 502 || time.Since(start) > time.Second || calls.Load() != 1 {
		t.Fatal("uncertain timeout was not bounded")
	}
	if w := explicitAlert(svc, key, "discord"); w.Code != 429 || calls.Load() != 1 {
		t.Fatal("uncertain explicit delivery retried")
	}
	ingestAlert(t, svc, key, "auto-uncertain", 95)
	for _, secret := range []string{"FIXTURE_SECRET", discordA, telegramToken} {
		if strings.Contains(w.Body.String(), secret) || strings.Contains(logs.String(), secret) {
			t.Fatal("transport secret escaped sanitized response or log")
		}
	}
	// A cancelled request is never handed to the transport.
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	r := httptest.NewRequest("POST", "/v1/alert-settings/test", strings.NewReader(`{"destination":"discord"}`)).WithContext(ctx)
	r.Header.Set("Authorization", "Bearer "+key)
	if _, err := svc.Store.db.Exec("DELETE FROM alert_test_limits"); err != nil {
		t.Fatal(err)
	}
	w = httptest.NewRecorder()
	svc.Handler().ServeHTTP(w, r)
	if w.Code != 502 || calls.Load() != 2 {
		t.Fatal("cancelled test reached transport")
	}
}

func TestAlertSenderRejectsRedirectForAnyClient(t *testing.T) {
	for _, target := range []string{"http://127.0.0.1/private", "https://discord.com/api/webhooks/100000000000000002/FIXTURE_B", "https://api.telegram.org/"} {
		t.Run(target, func(t *testing.T) {
			var calls, redirects atomic.Int32
			svc, _, key := newAlertTestService(t, transportFunc(func(*http.Request) (*http.Response, error) {
				calls.Add(1)
				return &http.Response{StatusCode: 307, Header: http.Header{"Location": []string{target}}, Body: http.NoBody}, nil
			}))
			svc.Client.CheckRedirect = func(*http.Request, []*http.Request) error { redirects.Add(1); return nil }
			alertPatch(t, svc, key, map[string]any{"discord_webhook": discordA})
			if w := explicitAlert(svc, key, "discord"); w.Code != 502 || calls.Load() != 1 || redirects.Load() != 0 {
				t.Fatal("caller-provided client followed a redirect")
			}
			if svc.Client.CheckRedirect == nil {
				t.Fatal("sender mutated shared client")
			}
		})
	}
}

func TestAlertSenderRechecksRevocationAndDestination(t *testing.T) {
	var calls atomic.Int32
	svc, space, _ := newAlertTestService(t, transportFunc(func(*http.Request) (*http.Response, error) {
		calls.Add(1)
		return acceptedAlertResponse(), nil
	}))
	for _, destination := range []alertDestination{
		{kind: "discord", url: "http://127.0.0.1/", identity: discordA},
		{kind: "discord", url: discordA + "?wait=true", identity: "http://127.0.0.1/"},
		{kind: "telegram", url: "http://127.0.0.1/", chat: "1"},
		{kind: "unknown", url: "http://127.0.0.1/"},
	} {
		if _, err := svc.deliverAlert(context.Background(), space, destination, alertTestMessage); !errors.Is(err, errInvalidAlert) {
			t.Fatal("sender accepted invalid destination")
		}
	}
	if err := svc.Store.Revoke(space); err != nil {
		t.Fatal(err)
	}
	destination := alertDestinations(alertConfig{Discord: discordA})[0]
	if _, err := svc.deliverAlert(context.Background(), space, destination, alertTestMessage); !errors.Is(err, ErrUnauthorized) || calls.Load() != 0 {
		t.Fatal("sender did not recheck revocation")
	}
}
