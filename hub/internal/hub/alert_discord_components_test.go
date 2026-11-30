package hub

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"strings"
	"testing"
	"time"
)

const createdDiscordImage = `{"id":"100000000000000003","attachments":[{"id":"200000000000000003","filename":"zanryo-accord.png"}]}`

func discordResponse(status int, body string) *http.Response {
	return &http.Response{StatusCode: status, Header: make(http.Header), Body: io.NopCloser(strings.NewReader(body))}
}

func TestDiscordImageConversionFailuresNeverCreateAgain(t *testing.T) {
	for _, mode := range []string{"ok", "create-400", "create-429", "create-500", "create-network", "create-malformed", "create-missing-attachment", "create-wrong-attachment", "edit-400", "edit-429", "edit-500", "edit-network", "edit-malformed", "edit-wrong-id", "edit-ignored", "edit-body-read", "edit-oversized", "cancel-after-create", "inactive-after-create", "edit-redirect"} {
		t.Run(mode, func(t *testing.T) {
			s, space, _ := newAlertTestService(t, nil)
			ctx, cancel := context.WithCancel(context.Background())
			defer cancel()
			posts, edits := 0, 0
			s.Client = &http.Client{Transport: transportFunc(func(r *http.Request) (*http.Response, error) {
				if r.Method == http.MethodPost {
					posts++
					switch mode {
					case "create-400":
						return discordResponse(400, `{}`), nil
					case "create-429":
						return discordResponse(429, `{"retry_after":900.5}`), nil
					case "create-500":
						return discordResponse(500, `{}`), nil
					case "create-network":
						return nil, errors.New("private credential-bearing transport error")
					case "create-malformed":
						return discordResponse(200, `{`), nil
					case "create-missing-attachment":
						return discordResponse(200, acceptedAlertJSON), nil
					case "create-wrong-attachment":
						return discordResponse(200, strings.ReplaceAll(createdDiscordImage, "zanryo-accord.png", "foreign.png")), nil
					case "cancel-after-create":
						cancel()
					case "inactive-after-create":
						if _, err := s.Store.db.Exec("UPDATE spaces SET revoked=1 WHERE id=?", space); err != nil {
							t.Fatal(err)
						}
					}
					return discordResponse(200, createdDiscordImage), nil
				}
				if r.Method != http.MethodPatch {
					t.Fatal("unexpected HTTP method")
				}
				edits++
				if r.URL.String() != discordA+"/messages/100000000000000003?with_components=true" {
					t.Fatal("wrong edit destination")
				}
				if _, ok := r.Context().Deadline(); !ok {
					t.Fatal("edit lost original deadline")
				}
				var payload map[string]any
				if json.NewDecoder(r.Body).Decode(&payload) != nil {
					t.Fatal("invalid edit JSON")
				}
				for _, key := range []string{"content", "embeds", "files", "poll"} {
					if _, ok := payload[key]; ok {
						t.Fatalf("unexpected visible/file field %s", key)
					}
				}
				if len(payload) != 4 {
					t.Fatal("unexpected edit fields")
				}
				attachments := payload["attachments"].([]any)
				if len(attachments) != 1 || attachments[0].(map[string]any)["id"] != "200000000000000003" {
					t.Fatal("incorrect retained attachment")
				}
				payload["id"] = "100000000000000003"
				switch mode {
				case "edit-400":
					return discordResponse(400, `{}`), nil
				case "edit-429":
					r := discordResponse(429, `{"retry_after":900.5}`)
					r.Header.Set("Retry-After", "240")
					return r, nil
				case "edit-500":
					return discordResponse(500, `{}`), nil
				case "edit-network":
					return nil, errors.New("private credential-bearing transport error")
				case "edit-malformed":
					return discordResponse(200, `{`), nil
				case "edit-wrong-id":
					payload["id"] = "100000000000000009"
				case "edit-ignored":
					delete(payload, "components")
				case "edit-body-read":
					r := discordResponse(200, "")
					r.Body = io.NopCloser(failingDiscordRead{})
					return r, nil
				case "edit-oversized":
					return discordResponse(200, strings.Repeat("x", 65537)), nil
				case "edit-redirect":
					r := discordResponse(307, `{}`)
					r.Header.Set("Location", "https://example.invalid/private")
					return r, nil
				}
				body, _ := json.Marshal(payload)
				return discordResponse(200, string(body)), nil
			})}
			d := alertDestination{kind: "discord", url: discordA + "?wait=true", identity: discordA}
			result, err := s.deliverAutomaticAlert(ctx, space, d, "Accessible synthetic quota summary", syntheticPNG(t))
			if posts != 1 || edits > 1 {
				t.Fatal("duplicate request")
			}
			created := !strings.HasPrefix(mode, "create-") || mode == "create-missing-attachment" || mode == "create-wrong-attachment"
			if result.accepted != created {
				t.Fatal("lost creation acceptance")
			}
			if created && result.conversionIncomplete != (mode != "ok") {
				t.Fatal("incorrect conversion status")
			}
			if mode == "ok" && (err != nil || edits != 1) {
				t.Fatal("normal conversion failed")
			}
			if (mode == "edit-429" || mode == "create-429") && (result.status != 429 || result.delay(time.Second, 1) != 901*time.Second) {
				t.Fatal("lost edit cooldown")
			}
			if err != nil && strings.Contains(err.Error(), "private") {
				t.Fatal("transport detail leaked")
			}
		})
	}
}

type failingDiscordRead struct{}

func (failingDiscordRead) Read([]byte) (int, error) { return 0, errors.New("private read failure") }

func TestDiscordComponentsAccessibilityLimit(t *testing.T) {
	text := strings.Repeat("🦀", 600)
	if got := discordImageDescription(text); len([]rune(got)) != 512 || !bytes.Equal([]byte(got), []byte(strings.Repeat("🦀", 512))) {
		t.Fatal("invalid UTF-16 description bound")
	}
}

func TestDiscordImagePersistentNoRepostAfterUncertaintyOrPartialEdit(t *testing.T) {
	for _, mode := range []string{"lost-create", "lost-edit", "edit-429", "crash-after-post"} {
		t.Run(mode, func(t *testing.T) {
			s, space, key := newAlertTestService(t, nil)
			alertPatch(t, s, key, map[string]any{"discord_webhook": discordA, "discord_format": "image"})
			s.RenderAlert = func(context.Context, []byte) ([]byte, error) { return syntheticPNG(t), nil }
			posts, edits := 0, 0
			s.Client = &http.Client{Transport: transportFunc(func(r *http.Request) (*http.Response, error) {
				if r.Method == http.MethodPost {
					posts++
					var attempts int
					if s.Store.db.QueryRow("SELECT attempts FROM alerts WHERE space=?", space).Scan(&attempts) != nil || attempts != 3 {
						t.Fatal("upload not durably reserved")
					}
					if mode == "crash-after-post" {
						panic("simulated process interruption")
					}
					if mode == "lost-create" {
						return nil, errors.New("lost response")
					}
					return discordResponse(200, createdDiscordImage), nil
				}
				edits++
				if mode == "edit-429" {
					r := discordResponse(429, `{}`)
					r.Header.Set("Retry-After", "240")
					return r, nil
				}
				return nil, errors.New("lost response")
			})}
			func() {
				defer func() {
					if p := recover(); p != nil && mode != "crash-after-post" {
						panic(p)
					}
				}()
				ingestAlert(t, s, key, "first", 91)
			}()
			if mode == "edit-429" {
				var until string
				if s.Store.db.QueryRow("SELECT until_at FROM cooldowns WHERE space=?", space).Scan(&until) != nil {
					t.Fatal("edit cooldown not persisted")
				}
				at, err := time.Parse(time.RFC3339Nano, until)
				if err != nil || time.Until(at) < 230*time.Second {
					t.Fatal("incorrect edit cooldown")
				}
			}
			// Expire both waits, then restart. A new observation of the same event must
			// not re-upload even if conversion or the entire first response was lost.
			if _, err := s.Store.db.Exec("UPDATE alerts SET pending_until='2000-01-01T00:00:00Z'; UPDATE cooldowns SET until_at='2000-01-01T00:00:00Z'"); err != nil {
				t.Fatal(err)
			}
			reopenImageService(t, s)
			ingestAlert(t, s, key, "after-restart", 91)
			if posts != 1 || edits > 1 {
				t.Fatal("possibly accepted image was reposted")
			}
		})
	}
}
