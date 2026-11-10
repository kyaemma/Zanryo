package hub

import (
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

func cleanAlertEnv(t *testing.T) {
	t.Helper()
	for _, key := range []string{
		"HUB_TOKEN", "HUB_CODEX_ENABLED", "HUB_CLAUDE_ENABLED", "HUB_INTERVAL", "HUB_TIMEOUT", "HUB_RETENTION", "HUB_THRESHOLD",
		"HUB_LISTEN", "HUB_CODEX_SOURCE", "HUB_CODEX_LABEL", "HUB_DISCORD_WEBHOOK", "HUB_TELEGRAM_TOKEN", "HUB_TELEGRAM_CHAT",
	} {
		t.Setenv(key, "")
	}
	t.Setenv("HUB_ALERT_SPACE", "synthetic-space")
}

func TestAlertValidationEnvironmentAndAPIMatch(t *testing.T) {
	for _, item := range []struct {
		name, discord, token, chat string
		valid                      bool
	}{
		{name: "discord", discord: discordA, valid: true},
		{name: "telegram-private", token: telegramToken, chat: "123456", valid: true},
		{name: "telegram-group", token: telegramToken, chat: "-100123456", valid: true},
		{name: "telegram-channel", token: telegramToken, chat: "@channel_fixture", valid: true},
		{name: "http", discord: "http://discord.com/api/webhooks/1/FIXTURE"},
		{name: "local", discord: "https://127.0.0.1/api/webhooks/1/FIXTURE"},
		{name: "private-ipv6", discord: "https://[::1]/api/webhooks/1/FIXTURE"},
		{name: "suffix-host", discord: "https://discord.com.evil.invalid/api/webhooks/1/FIXTURE"},
		{name: "userinfo", discord: "https://secret@discord.com/api/webhooks/1/FIXTURE"},
		{name: "port", discord: "https://discord.com:443/api/webhooks/1/FIXTURE"},
		{name: "query", discord: discordA + "?wait=true"},
		{name: "empty-query", discord: discordA + "?"},
		{name: "fragment", discord: discordA + "#secret"},
		{name: "empty-fragment", discord: discordA + "#"},
		{name: "encoded-slash", discord: "https://discord.com/api/webhooks/1/FIXTURE%2ftoken"},
		{name: "encoded-host", discord: "https://discor%64.com/api/webhooks/1/FIXTURE"},
		{name: "dot-segment", discord: "https://discord.com/api/webhooks/1/../other"},
		{name: "missing-token", discord: "https://discord.com/api/webhooks/1"},
		{name: "extra-path", discord: discordA + "/messages/123"},
		{name: "nonnumeric-id", discord: "https://discord.com/api/webhooks/fixture/FIXTURE"},
		{name: "oversized-webhook", discord: discordA + strings.Repeat("X", 2048)},
		{name: "token-path", token: "123456:FIXTURE/sendMessage", chat: "1"},
		{name: "token-missing-id", token: "FIXTURE", chat: "1"},
		{name: "token-query", token: "123456:FIXTURE?", chat: "1"},
		{name: "token-colons", token: "123456:FIXTURE:MORE", chat: "1"},
		{name: "token-whitespace", token: "123456:FIXTURE ", chat: "1"},
		{name: "token-oversized", token: "123456:" + strings.Repeat("x", 257), chat: "1"},
		{name: "unpaired-token", token: telegramToken},
		{name: "unpaired-chat", chat: "1"},
		{name: "chat-legacy-name", token: telegramToken, chat: "fixture_chat"},
		{name: "chat-zero", token: telegramToken, chat: "0"},
		{name: "chat-link", token: telegramToken, chat: "https://example.invalid"},
		{name: "chat-at-only", token: telegramToken, chat: "@"},
		{name: "chat-control", token: telegramToken, chat: "@fixture\n"},
		{name: "chat-nonascii", token: telegramToken, chat: "@tést"},
	} {
		t.Run(item.name, func(t *testing.T) {
			cleanAlertEnv(t)
			t.Setenv("HUB_DISCORD_WEBHOOK", item.discord)
			t.Setenv("HUB_TELEGRAM_TOKEN", item.token)
			t.Setenv("HUB_TELEGRAM_CHAT", item.chat)
			_, err := ConfigFromEnv()
			if (err == nil) != item.valid {
				t.Fatal("environment validation differs from expected result")
			}
			svc, _, key := newAlertTestService(t, nil)
			var patch any = map[string]string{"discord_webhook": item.discord}
			if item.token != "" || item.chat != "" {
				patch = map[string]any{"telegram": map[string]string{"token": item.token, "chat_id": item.chat}}
			}
			w := handlerCall(svc.Handler(), "PATCH", "/v1/alert-settings", key, patch)
			if (w.Code == 200) != item.valid || (!item.valid && w.Code != 400) {
				t.Fatalf("API/environment validation differs: HTTP %d", w.Code)
			}
		})
	}
}

func TestAlertSettingsStrictJSON(t *testing.T) {
	svc, _, key := newAlertTestService(t, nil)
	alertPatch(t, svc, key, map[string]any{"discord_webhook": discordA})
	for _, raw := range []string{
		`{"threshold":60,"threshold":70}`, `{"threshold":60,"thresh\u006fld":70}`,
		`{"telegram":{"token":"123456:FIXTURE","token":"123456:OTHER","chat_id":"1"}}`,
		`{"telegram":{"token":"123456:FIXTURE","chat_id":"1","extra":null}}`,
		`{"threshold":null}`, `{"threshold":1e309}`, `{"threshold":-1}`, `{"discord_webhook":""}`,
		`{"discord_webhook":null} {}`, `null`, `[]`, `{}`,
		`{"unknown":"` + strings.Repeat("x", 8192) + `"}`,
	} {
		r := httptest.NewRequest("PATCH", "/v1/alert-settings", strings.NewReader(raw))
		r.Header.Set("Authorization", "Bearer "+key)
		w := httptest.NewRecorder()
		svc.Handler().ServeHTTP(w, r)
		if w.Code != 400 {
			t.Fatalf("ambiguous settings accepted: HTTP %d", w.Code)
		}
	}
	w := handlerCall(svc.Handler(), "GET", "/v1/alert-settings", key, nil)
	var view alertView
	if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &view) != nil || !view.DiscordConfigured || view.Threshold != 80 {
		t.Fatal("invalid patch changed stored configuration")
	}
}

func TestAlertSettingsLegacyInvalidDestinationCanBeRepaired(t *testing.T) {
	for _, item := range []struct {
		name string
		c    alertConfig
		fix  map[string]any
	}{
		{"discord-query", alertConfig{Threshold: 80, Discord: discordA + "?wait=true"}, map[string]any{"discord_webhook": nil}},
		{"discord-port", alertConfig{Threshold: 80, Discord: "https://discord.com:443/api/webhooks/1/FIXTURE"}, map[string]any{"discord_webhook": discordB}},
		{"telegram-legacy", alertConfig{Threshold: 80, TelegramToken: "legacy-token", TelegramChat: "legacy-chat"}, map[string]any{"telegram": nil}},
	} {
		t.Run(item.name, func(t *testing.T) {
			var calls atomic.Int32
			svc, space, token := newAlertTestService(t, transportFunc(func(*http.Request) (*http.Response, error) {
				calls.Add(1)
				return acceptedAlertResponse(), nil
			}))
			alertPatch(t, svc, token, map[string]any{"threshold": 80})
			key, err := svc.alertKey(false)
			if err != nil {
				t.Fatal(err)
			}
			data, err := encryptAlert(key, space, item.c)
			if err != nil {
				t.Fatal(err)
			}
			if _, err := svc.Store.db.Exec("UPDATE alert_settings SET ciphertext=? WHERE space=?", data, space); err != nil {
				t.Fatal(err)
			}
			// An invalid persisted destination must not fall back to the environment.
			svc.C.AlertSpace, svc.C.Discord = space, discordA
			if w := handlerCall(svc.Handler(), "GET", "/v1/alert-settings", token, nil); w.Code != 500 {
				t.Fatal("invalid legacy destination was exposed")
			}
			for _, channel := range []string{"discord", "telegram"} {
				if w := explicitAlert(svc, token, channel); w.Code != 500 {
					t.Fatal("invalid legacy settings were used for delivery")
				}
			}
			ingestAlert(t, svc, token, "invalid-destination", 95)
			if w := handlerCall(svc.Handler(), "PATCH", "/v1/alert-settings", token, map[string]any{"threshold": 70}); w.Code != 400 {
				t.Fatal("partially repaired settings were saved")
			}
			view := alertPatch(t, svc, token, item.fix)
			if view.Source != "space" || calls.Load() != 0 {
				t.Fatal("repair sent a notification or used environment fallback")
			}
			if w := handlerCall(svc.Handler(), "GET", "/v1/alert-settings", token, nil); w.Code != 200 {
				t.Fatal("legacy destination was not repairable")
			}
			if item.name == "discord-query" && view.DiscordConfigured {
				t.Fatal("cleared destination reverted to environment")
			}
		})
	}
}

func TestAlertSettingsV5MigrationPreservesConfigurationAndState(t *testing.T) {
	svc, space, key := newAlertTestService(t, nil)
	alertPatch(t, svc, key, map[string]any{"discord_webhook": discordA, "threshold": 72})
	state := alertState{High: true, Cycle: "synthetic-cycle", Attempts: 2}
	if err := svc.Store.SetAlert(space, "synthetic-metric", "synthetic-hmac", state); err != nil {
		t.Fatal(err)
	}
	if _, err := svc.Store.db.Exec("DROP TABLE managed_source_settings; DROP TABLE managed_providers; DROP TABLE activity_failures; DROP TABLE activity_events; DROP TABLE activity_spaces; DROP TABLE source_alert_rules; ALTER TABLE alerts DROP COLUMN exhausted; DROP TABLE alert_test_limits; PRAGMA user_version=5"); err != nil {
		t.Fatal(err)
	}
	if err := svc.Store.Close(); err != nil {
		t.Fatal(err)
	}
	s, err := OpenStore(svc.C.DB)
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	svc.Store = s
	w := handlerCall(svc.Handler(), "GET", "/v1/alert-settings", key, nil)
	var view alertView
	if w.Code != 200 || json.Unmarshal(w.Body.Bytes(), &view) != nil || view.Threshold != 72 || !view.DiscordConfigured {
		t.Fatal("V5 settings lost during additive migration")
	}
	got, err := s.AlertState(space, "synthetic-metric", "synthetic-hmac")
	state.Exhausted = true
	if err != nil || got != state {
		t.Fatal("V5 automatic alert state changed during migration")
	}
	var version int
	if err := s.db.QueryRow("PRAGMA user_version").Scan(&version); err != nil || version != 10 {
		t.Fatal("test limiter migration was not recorded")
	}
	if _, err := s.reserveAlertTest(space, "discord", time.Now()); err != nil {
		t.Fatal("test limiter unavailable after V5 migration")
	}
}
