package hub

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"image"
	"image/png"
	"io"
	"mime"
	"mime/multipart"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"
)

type capturedAlert struct {
	Text      string
	PNG       []byte
	Multipart bool
}
type alertCapture struct {
	sync.Mutex
	calls     []capturedAlert
	status    int
	malformed bool
	edits     int
}

func imageWebhook(t *testing.T) (*http.Client, *alertCapture) {
	t.Helper()
	c := &alertCapture{}
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		defer r.Body.Close()
		if r.Method == http.MethodPatch {
			if r.URL.Query().Get("with_components") != "true" || !strings.HasSuffix(r.URL.Path, "/messages/100000000000000003") {
				t.Error("invalid edit route")
			}
			var payload map[string]any
			if json.NewDecoder(r.Body).Decode(&payload) != nil {
				t.Error("invalid edit JSON")
			}
			if _, ok := payload["content"]; ok {
				t.Error("visible content in image edit")
			}
			if _, ok := payload["embeds"]; ok {
				t.Error("embeds in image edit")
			}
			components, _ := payload["components"].([]any)
			if payload["flags"] != float64(discordComponentsV2) || !discordImageTree(components) {
				t.Error("invalid image component tree")
			}
			attachments, _ := payload["attachments"].([]any)
			if len(attachments) != 1 || attachments[0].(map[string]any)["id"] != "200000000000000003" {
				t.Error("attachment not retained by real ID")
			}
			allowed, _ := payload["allowed_mentions"].(map[string]any)
			parse, ok := allowed["parse"].([]any)
			if !ok || len(parse) != 0 {
				t.Error("edit mentions not suppressed")
			}
			c.Lock()
			c.edits++
			c.Unlock()
			payload["id"] = "100000000000000003"
			json.NewEncoder(w).Encode(payload)
			return
		}
		call := capturedAlert{}
		var payload struct {
			Content string `json:"content"`
			Text    string `json:"text"`
			Allowed struct {
				Parse []string `json:"parse"`
			} `json:"allowed_mentions"`
			Attachments []struct {
				ID          int    `json:"id"`
				Filename    string `json:"filename"`
				Description string `json:"description"`
			} `json:"attachments"`
		}
		kind, params, err := mime.ParseMediaType(r.Header.Get("Content-Type"))
		if err != nil {
			t.Error(err)
			w.WriteHeader(400)
			return
		}
		if kind == "multipart/form-data" {
			call.Multipart = true
			if r.URL.Query().Get("wait") != "true" {
				t.Error("missing wait=true")
			}
			form, err := multipart.NewReader(io.LimitReader(r.Body, maxAlertPNG+65536), params["boundary"]).ReadForm(maxAlertPNG + 65536)
			if err != nil {
				t.Error(err)
				w.WriteHeader(400)
				return
			}
			defer form.RemoveAll()
			if len(form.Value["payload_json"]) != 1 || len(form.File["files[0]"]) != 1 || len(form.File) != 1 {
				t.Error("invalid multipart fields")
				w.WriteHeader(400)
				return
			}
			if err = json.Unmarshal([]byte(form.Value["payload_json"][0]), &payload); err != nil {
				t.Error(err)
			}
			var raw map[string]any
			json.Unmarshal([]byte(form.Value["payload_json"][0]), &raw)
			if _, ok := raw["content"]; ok {
				t.Error("visible content in image upload")
			}
			if _, ok := raw["embeds"]; ok {
				t.Error("embeds in image upload")
			}
			if _, ok := raw["flags"]; ok {
				t.Error("V2 must not be set while uploading")
			}
			if raw["username"] != "Zanryo" || raw["avatar_url"] != discordAvatar {
				t.Error("image alert not signed as Zanryo")
			}

			file := form.File["files[0]"][0]
			f, err := file.Open()
			if err != nil {
				t.Error(err)
				return
			}
			call.PNG, err = io.ReadAll(f)
			f.Close()
			if err != nil || !validAlertPNG(call.PNG) || file.Filename != "zanryo-accord.png" || len(payload.Attachments) != 1 || payload.Attachments[0].ID != 0 || payload.Attachments[0].Filename != file.Filename {
				t.Error("invalid attachment")
			}
		} else if err := json.NewDecoder(r.Body).Decode(&payload); err != nil {
			t.Error(err)
		}
		if strings.Contains(r.URL.Path, "webhooks") && (payload.Allowed.Parse == nil || len(payload.Allowed.Parse) != 0) {
			t.Error("mentions not disabled")
		}
		call.Text = payload.Content
		if call.Multipart && len(payload.Attachments) == 1 {
			call.Text = payload.Attachments[0].Description // accessible summary, never visible content
		}
		if call.Text == "" {
			call.Text = payload.Text
		}
		c.Lock()
		defer c.Unlock()
		c.calls = append(c.calls, call)
		if c.status != 0 {
			w.Header().Set("Retry-After", "120")
			w.WriteHeader(c.status)
		}
		if c.malformed {
			w.Write([]byte(`{"unexpected":true}`))
		} else {
			if call.Multipart {
				w.Write([]byte(`{"id":"100000000000000003","attachments":[{"id":"200000000000000003","filename":"zanryo-accord.png"}]}`))
			} else {
				w.Write([]byte(acceptedAlertJSON))
			}
		}
	}))
	t.Cleanup(server.Close)
	target, _ := url.Parse(server.URL)
	return &http.Client{Transport: transportFunc(func(r *http.Request) (*http.Response, error) {
		clone := r.Clone(r.Context())
		u := *r.URL
		u.Scheme = target.Scheme
		u.Host = target.Host
		clone.URL = &u
		clone.Host = target.Host
		return server.Client().Transport.RoundTrip(clone)
	})}, c
}
func (c *alertCapture) snapshot() []capturedAlert {
	c.Lock()
	defer c.Unlock()
	return append([]capturedAlert(nil), c.calls...)
}
func syntheticPNG(t *testing.T) []byte {
	t.Helper()
	var b bytes.Buffer
	if err := png.Encode(&b, image.NewNRGBA(image.Rect(0, 0, 1200, 640))); err != nil {
		t.Fatal(err)
	}
	return b.Bytes()
}
func imageObservation(t *testing.T, s *Service, key, id, source, provider string, used float64, reset *time.Time, minutes int, at time.Time) {
	t.Helper()
	o := input(id, source, provider, at, used)
	o.Label = "Équipe Atelier"
	o.Windows[0].ResetsAt = reset
	o.Windows[0].WindowMinutes = minutes
	if w := handlerCall(s.Handler(), "POST", "/v1/observations", key, o); w.Code != 200 {
		t.Fatalf("observation: %d %s", w.Code, w.Body.String())
	}
}
func reopenImageService(t *testing.T, s *Service) {
	t.Helper()
	s.Store.Close()
	st, err := OpenStore(s.C.DB)
	if err != nil {
		t.Fatal(err)
	}
	s.Store = st
	t.Cleanup(func() { st.Close() })
}
func TestAccordHTTPPipeline(t *testing.T) {
	for _, real := range []bool{false, true} {
		t.Run(fmt.Sprintf("real-runtime-%v", real), func(t *testing.T) {
			runtime := os.Getenv("ZANRYO_TEST_RENDERER")
			if real && runtime == "" {
				t.Skip("set ZANRYO_TEST_RENDERER to built dist/runtime.js for native integration")
			}
			s, _, key := newAlertTestService(t, nil)
			client, c := imageWebhook(t)
			s.Client = client
			var inputs []quotaRenderInput
			if real {
				s.C.AlertRenderer = runtime
			} else {
				png := syntheticPNG(t)
				s.RenderAlert = func(_ context.Context, b []byte) ([]byte, error) {
					var q quotaRenderInput
					if err := json.Unmarshal(b, &q); err != nil {
						t.Fatal(err)
					}
					inputs = append(inputs, q)
					return png, nil
				}
			}
			view := alertPatch(t, s, key, map[string]any{"discord_webhook": discordA, "discord_format": "image"})
			if view.DiscordFormat != "image" {
				t.Fatal(view)
			}
			reset := time.Now().UTC().Add(time.Hour).Truncate(time.Millisecond)
			send := func(id, src, provider string, used float64, minutes int) {
				imageObservation(t, s, key, id, src, provider, used, &reset, minutes, time.Now().UTC())
			}
			send("c91", "claude-work", "claude", 91, 300)
			send("c100", "claude-work", "claude", 100, 300)
			send("c100again", "claude-work", "claude", 100, 300)
			reopenImageService(t, s)
			send("restart", "claude-work", "claude", 100, 300)
			if len(c.snapshot()) != 2 {
				t.Fatal("threshold/exhaustion/restart duplicated", len(c.snapshot()))
			}
			send("codex", "codex-work", "codex", 91, 10080)
			imageObservation(t, s, key, "codex-full", "codex-work", "codex", 100, nil, 10080, time.Now().UTC())
			calls := c.snapshot()
			if len(calls) != 4 || c.edits != 4 {
				t.Fatal("missing Codex image or conversion")
			}
			for i, v := range calls {
				if !v.Multipart || !strings.Contains(v.Text, "Équipe Atelier") || !strings.Contains(v.Text, "source ") {
					t.Fatalf("message %d: missing PNG or summary", i)
				}
			}
			if !strings.Contains(calls[0].Text, "9 % restant") || !strings.Contains(calls[1].Text, "Quota épuisé") || !strings.Contains(calls[2].Text, "7 j") || !strings.Contains(calls[3].Text, "Réinitialisation inconnue") {
				t.Fatal("incorrect semantics")
			}
			if !real && (inputs[0].Provider != "claude" || inputs[2].Provider != "codex" || inputs[2].Window != "7 j" || inputs[3].Reset != nil || *inputs[0].Reset != reset.Format("2006-01-02T15:04:05.000Z")) {
				t.Fatal("incorrect renderer input", inputs)
			}
			alertPatch(t, s, key, map[string]any{"discord_format": "text"})
			send("format", "codex-work", "codex", 100, 10080)
			if len(c.snapshot()) != 4 {
				t.Fatal("format rearmed alert")
			}
			if real && os.Getenv("ZANRYO_TEST_EVIDENCE") != "" {
				dir := os.Getenv("ZANRYO_TEST_EVIDENCE")
				if err := os.MkdirAll(dir, 0700); err != nil {
					t.Fatal(err)
				}
				for i, v := range calls {
					if err := os.WriteFile(filepath.Join(dir, []string{"accord-claude-seuil.png", "accord-claude-epuise.png", "accord-codex-seuil.png", "accord-codex-epuise.png"}[i]), v.PNG, 0600); err != nil {
						t.Fatal(err)
					}
				}
				evidence := map[string]any{"transport": "httptest localhost only; destination redacted", "requests": 4, "fields": []string{"payload_json", "files[0]"}, "wait": true, "allowed_mentions": []string{}, "dimensions": "1200x640", "events": []string{"Claude threshold 91", "Claude exhausted 100", "Codex threshold 91, 7 days", "Codex exhausted 100, unknown reset"}, "repeated_poll_restart_format_change_requests": 0}
				b, _ := json.MarshalIndent(evidence, "", "  ")
				if err := os.WriteFile(filepath.Join(dir, "webhook-simulated.json"), b, 0600); err != nil {
					t.Fatal(err)
				}
			}
		})
	}
}
func TestQuotaTransitionsAndFreshnessHTTP(t *testing.T) {
	s, _, key := newAlertTestService(t, nil)
	client, c := imageWebhook(t)
	s.Client = client
	alertPatch(t, s, key, map[string]any{"discord_webhook": discordA})
	send := func(id, src string, used float64, reset *time.Time, at time.Time) {
		imageObservation(t, s, key, id, src, "claude", used, reset, 300, at)
	}
	now := time.Now().UTC()
	reset := now.Add(time.Hour)
	send("direct", "direct", 100, &reset, now)
	send("repeat", "direct", 100, &reset, time.Now().UTC())
	send("above-dip", "direct", 90, &reset, time.Now().UTC())
	send("above-full", "direct", 100, &reset, time.Now().UTC())
	if len(c.snapshot()) != 1 || !strings.Contains(c.snapshot()[0].Text, "Quota épuisé") {
		t.Fatal("direct 100 or exhausted latch")
	}
	send("low", "direct", 0, &reset, time.Now().UTC())
	send("again", "direct", 80, &reset, time.Now().UTC())
	send("full", "direct", 100, &reset, time.Now().UTC())
	if len(c.snapshot()) != 4 {
		t.Fatal("recovery/rearm", len(c.snapshot()))
	}
	alertPatch(t, s, key, map[string]any{"threshold": 100})
	send("100threshold", "other", 100, nil, time.Now().UTC())
	send("100repeat", "other", 100, nil, time.Now().UTC())
	if len(c.snapshot()) != 5 {
		t.Fatal("threshold100 duplicated")
	}
	send("stale", "stale", 100, nil, now.Add(-time.Hour))
	send("expired", "expired", 100, &now, time.Now().UTC())
	if len(c.snapshot()) != 5 {
		t.Fatal("stale or expired alerted")
	}
	alertPatch(t, s, key, map[string]any{"threshold": 80})
	send("precision", "precision", 99.99, nil, time.Now().UTC())
	send("precision-full", "precision", 100, nil, time.Now().UTC())
	if len(c.snapshot()) != 7 || strings.Contains(c.snapshot()[5].Text, "Quota épuisé") || !strings.Contains(c.snapshot()[6].Text, "Quota épuisé") {
		t.Fatal("precision lost")
	}
	old := time.Now().UTC().Add(-time.Minute)
	if _, err := s.Store.db.Exec("UPDATE alerts SET cycle=? WHERE high=1", stamp(old)); err != nil {
		t.Fatal(err)
	}
	rounded := old.Add(2 * time.Minute)
	send("rounded", "direct", 100, &rounded, time.Now().UTC())
	if len(c.snapshot()) != 7 {
		t.Fatal("minute rounding invented a cycle")
	}
	next := old.Add(5 * time.Hour)
	send("new-cycle", "direct", 100, &next, time.Now().UTC())
	send("new-repeat", "direct", 100, &next, time.Now().UTC())
	if len(c.snapshot()) != 8 {
		t.Fatal("confirmed new cycle", len(c.snapshot()))
	}
	for _, v := range c.snapshot() {
		if v.Multipart {
			t.Fatal("default must be text")
		}
	}
}
func TestImageFallbackAndAmbiguousHTTP(t *testing.T) {
	pngData := syntheticPNG(t)
	for _, mode := range []string{"absent", "error", "invalid", "too-large", "wrong-pixels", "blocked", "ambiguous", "429"} {
		t.Run(mode, func(t *testing.T) {
			s, _, key := newAlertTestService(t, nil)
			client, c := imageWebhook(t)
			s.Client = client
			alertPatch(t, s, key, map[string]any{"discord_webhook": discordA, "discord_format": "image"})
			if mode != "absent" {
				s.RenderAlert = func(ctx context.Context, _ []byte) ([]byte, error) {
					switch mode {
					case "error":
						return nil, errors.New("PRIVATE raw failure")
					case "invalid":
						return []byte("bad"), nil
					case "too-large":
						return make([]byte, maxAlertPNG+1), nil
					case "wrong-pixels":
						var b bytes.Buffer
						png.Encode(&b, image.NewNRGBA(image.Rect(0, 0, 1, 1)))
						return b.Bytes(), nil
					case "blocked":
						<-ctx.Done()
						return nil, ctx.Err()
					}
					return pngData, nil
				}
			}
			c.malformed = mode == "ambiguous"
			if mode == "429" {
				c.status = 429
			}
			ingestAlert(t, s, key, "first", 91)
			ingestAlert(t, s, key, "repeat", 91)
			calls := c.snapshot()
			if len(calls) != 1 {
				t.Fatal("fallback/uncertainty duplicated", len(calls))
			}
			wantImage := mode == "ambiguous" || mode == "429"
			if calls[0].Multipart != wantImage {
				t.Fatal("incorrect fallback")
			}
			if mode == "ambiguous" {
				ingestAlert(t, s, key, "full-while-uncertain", 100)
				reopenImageService(t, s)
				ingestAlert(t, s, key, "restart-uncertain", 100)
				if len(c.snapshot()) != 1 {
					t.Fatal("sent again during uncertainty")
				}
				for i := 0; i < 4; i++ {
					if _, err := s.Store.db.Exec("UPDATE alerts SET pending_until=''"); err != nil {
						t.Fatal(err)
					}
					ingestAlert(t, s, key, fmt.Sprintf("retry-%d", i), 91)
				}
				if len(c.snapshot()) != 1 {
					t.Fatal("possibly accepted image was posted again")
				}
			}
			if mode == "429" {
				reopenImageService(t, s)
				ingestAlert(t, s, key, "restart-rate", 100)
				if len(c.snapshot()) != 1 {
					t.Fatal("cooldown lost")
				}
				for _, query := range []string{"UPDATE alerts SET pending_until=''", "UPDATE cooldowns SET until_at='2000-01-01T00:00:00Z'"} {
					if _, err := s.Store.db.Exec(query); err != nil {
						t.Fatal(err)
					}
				}
				c.Lock()
				c.status = 0
				c.Unlock()
				ingestAlert(t, s, key, "retry-rate", 91)
				ingestAlert(t, s, key, "retry-rate-repeat", 91)
				if len(c.snapshot()) != 2 {
					t.Fatal("429 retry failed")
				}
			}
		})
	}
}
func TestFormatIsolationTelegramAndManualTest(t *testing.T) {
	s, _, key := newAlertTestService(t, nil)
	client, c := imageWebhook(t)
	s.Client = client
	_, other := newKey(t, s.Store)
	count := 0
	s.RenderAlert = func(context.Context, []byte) ([]byte, error) { count++; return syntheticPNG(t), nil }
	alertPatch(t, s, key, map[string]any{"discord_webhook": discordA, "discord_format": "image", "telegram": map[string]string{"token": telegramToken, "chat_id": "@chat_fixture"}})
	v := alertPatch(t, s, other, map[string]any{"discord_webhook": discordB})
	if v.DiscordFormat != "text" {
		t.Fatal("workspace format leak")
	}
	for _, bad := range []any{nil, "", true, "IMAGE", "svg", 0} {
		if w := handlerCall(s.Handler(), "PATCH", "/v1/alert-settings", key, map[string]any{"discord_format": bad}); w.Code != 400 {
			t.Fatalf("accepted format %v", bad)
		}
	}
	ingestAlert(t, s, key, "workspace-a", 91)
	ingestAlert(t, s, other, "workspace-b", 91)
	calls := c.snapshot()
	if len(calls) != 3 || count != 1 {
		t.Fatal("Telegram or text rendered")
	}
	images := 0
	for _, v := range calls {
		if v.Multipart {
			images++
		}
	}
	if images != 1 {
		t.Fatal("wrong image routing")
	}
	ingestAlert(t, s, key, "workspace-a-full", 100)
	calls = c.snapshot()
	if len(calls) != 5 || count != 2 || !strings.Contains(calls[3].Text, "Quota épuisé") || !strings.Contains(calls[4].Text, "Quota épuisé") || calls[3].Multipart == calls[4].Multipart {
		t.Fatal("Discord and Telegram exhaustion diverged")
	}
	s.Client = &http.Client{Transport: transportFunc(func(r *http.Request) (*http.Response, error) {
		decodeDiscordTest(t, r)
		return acceptedAlertResponse(), nil
	})}
	if w := explicitAlert(s, key, "discord"); w.Code != 200 {
		t.Fatal(w.Code)
	}
	if count != 2 {
		t.Fatal("manual test invoked renderer")
	}
}
func TestQuotaTransitionCycleUnit(t *testing.T) {
	now := time.Now().UTC()
	old := now.Add(-time.Minute)
	next := old.Add(5 * time.Hour)
	a := alertState{High: true, Exhausted: true, Cycle: stamp(old)}
	for _, v := range []struct {
		name    string
		at      time.Time
		reset   *time.Time
		minutes int
		want    quotaEvent
	}{
		{"new", now, &next, 300, alertExhausted}, {"stale-observation", old.Add(-time.Second), &next, 300, ""}, {"no-reset", now, nil, 300, ""}, {"unknown-window", now, &next, 0, ""},
	} {
		t.Run(v.name, func(t *testing.T) {
			kind, _ := quotaTransition(a, Measurement{Used: 100, CollectedAt: v.at, ResetsAt: v.reset, WindowMinutes: v.minutes}, 80)
			if kind != v.want {
				t.Fatal(kind)
			}
		})
	}
}

func TestV6ExhaustionMigrationNoReplay(t *testing.T) {
	s, space, key := newAlertTestService(t, nil)
	client, c := imageWebhook(t)
	s.Client = client
	alertPatch(t, s, key, map[string]any{"discord_webhook": discordA, "discord_format": "image"})
	s.RenderAlert = func(context.Context, []byte) ([]byte, error) { return syntheticPNG(t), nil }
	imageObservation(t, s, key, "full-old", "full", "claude", 100, nil, 300, time.Now().UTC())
	imageObservation(t, s, key, "threshold-old", "threshold", "codex", 91, nil, 300, time.Now().UTC())
	if len(c.snapshot()) != 2 {
		t.Fatal("initial delivery")
	}
	// Construct the exact prior schema, keeping encrypted settings, identities and high latches.
	if _, err := s.Store.db.Exec("DROP TABLE managed_source_settings; DROP TABLE managed_providers; DROP TABLE activity_failures; DROP TABLE activity_events; DROP TABLE activity_spaces; DROP TABLE source_alert_rules; ALTER TABLE alerts DROP COLUMN exhausted; PRAGMA user_version=6"); err != nil {
		t.Fatal(err)
	}
	reopenImageService(t, s)
	var version int
	if err := s.Store.db.QueryRow("PRAGMA user_version").Scan(&version); err != nil || version != 10 {
		t.Fatal("migration", version, err)
	}
	imageObservation(t, s, key, "full-fresh", "full", "claude", 100, nil, 300, time.Now().UTC())
	imageObservation(t, s, key, "threshold-fresh", "threshold", "codex", 91, nil, 300, time.Now().UTC())
	if len(c.snapshot()) != 2 {
		t.Fatal("migration replayed previous alerts")
	}
	imageObservation(t, s, key, "threshold-full", "threshold", "codex", 100, nil, 300, time.Now().UTC())
	if len(c.snapshot()) != 3 {
		t.Fatal("lost newly observed exhaustion")
	}
	reopenImageService(t, s)
	imageObservation(t, s, key, "restart-full", "threshold", "codex", 100, nil, 300, time.Now().UTC())
	if len(c.snapshot()) != 3 {
		t.Fatal("restart replay")
	}
	conf, _, err := s.effectiveAlerts(space)
	if err != nil || conf.DiscordFormat != "image" {
		t.Fatal("encrypted settings lost")
	}
}

func TestRendererProcessBounds(t *testing.T) {
	node, err := exec.LookPath("node")
	if err != nil {
		t.Skip("Node not installed; process boundary tests require Node")
	}
	for _, v := range []struct {
		name, code string
		size       int
		timeout    time.Duration
	}{
		{"blocked", "setInterval(()=>{},1000)", 2, 150 * time.Millisecond},
		{"overflow", "process.stdout.write(Buffer.alloc(3*1024*1024))", 2, time.Second},
		{"input-limit", "process.stdout.write('must not run')", maxAlertInput + 1, time.Second},
		{"invalid-script", "throw new Error('private secret')", 2, time.Second},
	} {
		t.Run(v.name, func(t *testing.T) {
			script := filepath.Join(t.TempDir(), "runtime.mjs")
			if err := os.WriteFile(script, []byte(v.code), 0600); err != nil {
				t.Fatal(err)
			}
			ctx, cancel := context.WithTimeout(context.Background(), v.timeout)
			defer cancel()
			start := time.Now()
			data, err := runQuotaRenderer(ctx, node, script, make([]byte, v.size))
			if err == nil || len(data) != 0 || time.Since(start) > 2*time.Second {
				t.Fatal("process limit failed", err, len(data))
			}
		})
	}
	// The child never receives NODE_OPTIONS, credentials or the Hub environment.
	t.Setenv("HUB_PRIVATE_FIXTURE", "do-not-copy")
	t.Setenv("NODE_OPTIONS", "--invalid-fixture-option")
	script := filepath.Join(t.TempDir(), "env.mjs")
	if err := os.WriteFile(script, []byte("process.stdout.write(JSON.stringify(Object.keys(process.env).sort()))"), 0600); err != nil {
		t.Fatal(err)
	}
	data, err := runQuotaRenderer(context.Background(), node, script, []byte("{}"))
	if err != nil || string(data) != `["LANG","TZ"]` {
		t.Fatal("environment leaked", err, string(data))
	}
}

func TestRealRuntimeTextFallbackHTTP(t *testing.T) {
	runtime := os.Getenv("ZANRYO_TEST_RENDERER")
	if runtime == "" {
		t.Skip("set ZANRYO_TEST_RENDERER for native fallback integration")
	}
	s, _, key := newAlertTestService(t, nil)
	client, c := imageWebhook(t)
	s.Client = client
	s.C.AlertRenderer = runtime
	alertPatch(t, s, key, map[string]any{"discord_webhook": discordA, "discord_format": "image"})
	for i, v := range []struct {
		provider, label string
		used            float64
	}{{"unknown", "Équipe", 91}, {"claude", "Équipe", 99.99}, {"codex", "源", 91}, {"claude", "Łódź", 91}} {
		o := input(fmt.Sprintf("fallback-%d", i), fmt.Sprintf("source-%d", i), v.provider, time.Now().UTC(), v.used)
		o.Label = v.label
		if w := handlerCall(s.Handler(), "POST", "/v1/observations", key, o); w.Code != 200 {
			t.Fatal(w.Code)
		}
	}
	calls := c.snapshot()
	if len(calls) != 4 {
		t.Fatal("missing text fallback")
	}
	for _, v := range calls {
		if v.Multipart {
			t.Fatal("unsupported value illustrated")
		}
	}
	if !strings.Contains(calls[1].Text, "99.99 % utilisés · 0.01 % restant") {
		t.Fatal("fallback lost precision")
	}
}

func TestLegacyPendingResetJitterPreservesAttempts(t *testing.T) {
	s, _, key := newAlertTestService(t, nil)
	client, c := imageWebhook(t)
	s.Client = client
	alertPatch(t, s, key, map[string]any{"discord_webhook": discordA})
	imageObservation(t, s, key, "initial", "legacy", "claude", 100, nil, 300, time.Now().UTC())
	old := time.Now().UTC().Add(-time.Minute)
	// Legacy true/<reset> reserved before any confirmed acceptance; three ambiguous tries.
	if _, err := s.Store.db.Exec("UPDATE alerts SET high=0, event=?, cycle='', attempts=3, pending_until=?", "true/"+stamp(old), stamp(time.Now().Add(time.Hour))); err != nil {
		t.Fatal(err)
	}
	if _, err := s.Store.db.Exec("DROP TABLE managed_source_settings; DROP TABLE managed_providers; DROP TABLE activity_failures; DROP TABLE activity_events; DROP TABLE activity_spaces; DROP TABLE source_alert_rules; ALTER TABLE alerts DROP COLUMN exhausted; PRAGMA user_version=6"); err != nil {
		t.Fatal(err)
	}
	reopenImageService(t, s)
	rounded := old.Add(2 * time.Minute)
	imageObservation(t, s, key, "pending", "legacy", "claude", 100, &rounded, 300, time.Now().UTC())
	if _, err := s.Store.db.Exec("UPDATE alerts SET pending_until='2000-01-01T00:00:00Z'"); err != nil {
		t.Fatal(err)
	}
	imageObservation(t, s, key, "rounded", "legacy", "claude", 100, &rounded, 300, time.Now().UTC())
	reopenImageService(t, s)
	imageObservation(t, s, key, "rounded-restart", "legacy", "claude", 100, &rounded, 300, time.Now().UTC())
	if len(c.snapshot()) != 1 {
		t.Fatal("migration, jitter or restart reset attempt budget")
	}
	next := old.Add(5 * time.Hour)
	imageObservation(t, s, key, "confirmed-period", "legacy", "claude", 100, &next, 300, time.Now().UTC())
	if len(c.snapshot()) != 2 {
		t.Fatal("confirmed new period did not rearm exhausted attempt budget")
	}
}
