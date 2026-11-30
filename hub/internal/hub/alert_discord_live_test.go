package hub

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"net/url"
	"os"
	"testing"
	"time"
)

// Explicit opt-in only. Sends ONE synthetic notification, then reads it back.
// Neither the webhook nor provider data is persisted in Hub settings or logs.
func TestDiscordComponentsV2Live(t *testing.T) {
	hook := os.Getenv("ZANRYO_DISCORD_TEST_WEBHOOK")
	if hook == "" {
		t.Skip("explicit opt-in: dedicated webhook and synthetic Accord PNG required")
	}
	if !validDiscord(hook) {
		t.Fatal("invalid dedicated test webhook (redacted)")
	}
	png, err := os.ReadFile(os.Getenv("ZANRYO_DISCORD_TEST_PNG"))
	if err != nil || !validAlertPNG(png) {
		t.Fatal("valid synthetic 1200x640 Accord PNG required")
	}
	s, space, _ := newAlertTestService(t, nil)
	s.C.Timeout = 20 * time.Second // use the production bound, not the fixture's one-second deadline
	wire := http.DefaultTransport.(*http.Transport).Clone()
	defer wire.CloseIdleConnections()
	posts, edits := 0, 0
	createdID := ""
	attachmentID := ""
	s.Client = &http.Client{Timeout: 20 * time.Second, CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }, Transport: transportFunc(func(r *http.Request) (*http.Response, error) {
		if r.Method == http.MethodPost {
			posts++
		}
		if r.Method == http.MethodPatch {
			edits++
		}
		resp, err := wire.RoundTrip(r)
		if err != nil {
			return nil, errors.New("test transport failed (redacted)")
		}
		if r.Method == http.MethodPost {
			data, readErr := io.ReadAll(io.LimitReader(resp.Body, 65537))
			resp.Body.Close()
			if readErr != nil || len(data) > 65536 {
				return nil, errors.New("test response uncertain (redacted)")
			}
			var created discordImageMessage
			if json.Unmarshal(data, &created) == nil {
				createdID = created.ID
				if len(created.Attachments) == 1 {
					attachmentID = created.Attachments[0].ID
				}
			}
			resp.Body = io.NopCloser(bytes.NewReader(data))
		}
		if r.Method == http.MethodPatch {
			data, readErr := io.ReadAll(io.LimitReader(resp.Body, 65537))
			resp.Body.Close()
			if readErr != nil || len(data) > 65536 {
				return nil, errors.New("test edit response uncertain (redacted)")
			}
			var edited discordImageMessage
			parsed := json.Unmarshal(data, &edited) == nil
			matches := false
			if discordImageTree(edited.Components) {
				media := edited.Components[0].(map[string]any)["components"].([]any)[0].(map[string]any)["items"].([]any)[0].(map[string]any)["media"].(map[string]any)
				matches = media["attachment_id"] == attachmentID || media["url"] == "attachment://"+discordAccordName
			}
			t.Logf("PATCH confirmation: parsed=%v same-ID=%v V2=%v empty-content=%v no-embeds=%v image-tree=%v attachment-reference=%v", parsed, edited.ID == createdID, edited.Flags&discordComponentsV2 != 0, edited.Content == "", len(edited.Embeds) == 0, discordImageTree(edited.Components), matches)
			resp.Body = io.NopCloser(bytes.NewReader(data))
		}
		return resp, nil
	})}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	result, err := s.deliverAutomaticAlert(ctx, space, alertDestination{kind: "discord", url: hook + "?wait=true", identity: hook}, "Demonstration fictive Go : Claude, fenetre 5 h, 91 % utilises, seuil 80 %, reinitialisation inconnue.", png)
	if err != nil || !result.accepted || result.conversionIncomplete || posts != 1 || edits != 1 || !alertDigits(createdID) {
		t.Fatalf("one-time Discord test not confirmed; no retry performed (HTTP %d, accepted=%v, incomplete=%v, POST=%d PATCH=%d)", result.status, result.accepted, result.conversionIncomplete, posts, edits)
	}
	// Read back the same message to confirm the edit persisted, not a second send.
	req, _ := http.NewRequestWithContext(ctx, http.MethodGet, hook+"/messages/"+createdID, nil)
	resp, err := s.Client.Do(req)
	if err != nil {
		t.Fatal("Discord readback failed (redacted)")
	}
	defer resp.Body.Close()
	data, err := io.ReadAll(io.LimitReader(resp.Body, 65537))
	var final discordImageMessage
	if err != nil || len(data) > 65536 || resp.StatusCode != 200 || json.Unmarshal(data, &final) != nil || final.ID != createdID || final.Flags&discordComponentsV2 == 0 || final.Content != "" || len(final.Embeds) != 0 || !discordImageTree(final.Components) {
		t.Fatal("Discord final message shape not confirmed")
	}
	media := final.Components[0].(map[string]any)["components"].([]any)[0].(map[string]any)["items"].([]any)[0].(map[string]any)["media"].(map[string]any)
	imageURL, _ := media["url"].(string)
	u, err := url.Parse(imageURL)
	if err != nil || u.Scheme != "https" || (u.Host != "cdn.discordapp.com" && u.Host != "media.discordapp.net") {
		t.Fatal("unexpected Discord media reference")
	}
	req, _ = http.NewRequestWithContext(ctx, http.MethodGet, imageURL, nil)
	resp, err = s.Client.Do(req)
	if err != nil {
		t.Fatal("Discord media download failed (redacted)")
	}
	defer resp.Body.Close()
	image, err := io.ReadAll(io.LimitReader(resp.Body, maxAlertPNG+1))
	if err != nil || resp.StatusCode != 200 || !bytes.Equal(image, png) {
		t.Fatal("Discord media differs from the synthetic Accord PNG")
	}
	t.Log("Live Discord verified: one POST, one PATCH, same message read back; V2 Container + MediaGallery only, no visible text or embeds; CDN PNG identical")
}
