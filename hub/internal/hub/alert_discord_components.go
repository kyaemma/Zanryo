package hub

import (
	"bytes"
	"context"
	"encoding/json"
	"io"
	"math"
	"net/http"
	"time"
	"unicode/utf16"
)

const discordComponentsV2 = 1 << 15
const discordContainerAccent = 0x151318
const discordAccordName = "zanryo-accord.png"

type discordImageMessage struct {
	ID          string            `json:"id"`
	Flags       int               `json:"flags"`
	Content     string            `json:"content"`
	Embeds      []json.RawMessage `json:"embeds"`
	Components  []any             `json:"components"`
	Attachments []struct {
		ID       string `json:"id"`
		Filename string `json:"filename"`
	} `json:"attachments"`
}

// Discord's alt text limit is 1024 UTF-16 units. The source label is user text;
// don't let an oversized accessible description reject an otherwise valid image.
func discordImageDescription(text string) string {
	units := 0
	var result []rune
	for _, r := range text {
		n := utf16.RuneLen(r)
		if units+n > 1024 {
			break
		}
		units += n
		result = append(result, r)
	}
	return string(result)
}

func discordImageComponents(description string) []any {
	return []any{map[string]any{
		"type": 17, "accent_color": discordContainerAccent,
		"components": []any{map[string]any{
			"type": 12,
			"items": []any{map[string]any{
				"media":       map[string]any{"url": "attachment://" + discordAccordName},
				"description": discordImageDescription(description),
			}},
		}},
	}}
}

// The initial image-only upload is a usable notification if conversion fails.
// PATCH is bounded by the original delivery deadline and never creates a message.
// See Discord's Execute Webhook / Edit Webhook Message documentation: files[n]
// cannot be uploaded alongside IS_COMPONENTS_V2 during creation.
func (s *Service) convertDiscordImage(ctx context.Context, space string, client *http.Client, d alertDestination, created discordImageMessage, description string, result alertDelivery) (alertDelivery, error) {
	result.conversionIncomplete = true
	if len(created.Attachments) != 1 || !alertDigits(created.Attachments[0].ID) || created.Attachments[0].Filename != discordAccordName {
		return result, errAlertDelivery
	}
	payload := map[string]any{
		"flags":            discordComponentsV2,
		"allowed_mentions": map[string]any{"parse": []string{}},
		"attachments":      []any{map[string]any{"id": created.Attachments[0].ID, "filename": discordAccordName}},
		"components":       discordImageComponents(description),
	}
	body, err := json.Marshal(payload)
	if err != nil || ctx.Err() != nil {
		return result, errAlertDelivery
	}
	if !s.Store.Active(space) {
		return result, ErrUnauthorized
	}
	// Both path identifiers were validated as decimal snowflakes; never use a URL
	// returned by Discord or any attachment CDN URL to construct the edit endpoint.
	req, err := http.NewRequestWithContext(ctx, http.MethodPatch, d.identity+"/messages/"+created.ID+"?with_components=true", bytes.NewReader(body))
	if err != nil {
		return result, errAlertDelivery
	}
	req.Header.Set("Content-Type", "application/json")
	resp, err := client.Do(req)
	if err != nil {
		return result, errAlertDelivery
	}
	defer resp.Body.Close()
	result.status = resp.StatusCode
	result.retryAfter = resp.Header.Get("Retry-After")
	data, err := io.ReadAll(io.LimitReader(resp.Body, 65537))
	if err != nil || len(data) > 65536 {
		return result, errAlertDelivery
	}
	result.discordRetryAfter(data)
	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		return result, errAlertDelivery
	}
	var edited discordImageMessage
	if json.Unmarshal(data, &edited) != nil || edited.ID != created.ID || edited.Flags&discordComponentsV2 == 0 || edited.Content != "" || len(edited.Embeds) != 0 {
		return result, errAlertDelivery
	}
	// Confirm the tree and attachment reference; referenced media can be absent from
	// the top-level attachments array in Discord's V2 response.
	if !discordImageTree(edited.Components) {
		return result, errAlertDelivery
	}
	media := edited.Components[0].(map[string]any)["components"].([]any)[0].(map[string]any)["items"].([]any)[0].(map[string]any)["media"].(map[string]any)
	if media["url"] != "attachment://"+discordAccordName && media["attachment_id"] != created.Attachments[0].ID {
		return result, errAlertDelivery
	}
	result.conversionIncomplete = false
	return result, nil
}

// Discord expands attachment:// references into CDN media objects on response.
func discordImageTree(components []any) bool {
	if len(components) != 1 {
		return false
	}
	container, ok := components[0].(map[string]any)
	if !ok || container["type"] != float64(17) || container["accent_color"] != float64(discordContainerAccent) {
		return false
	}
	children, ok := container["components"].([]any)
	if !ok || len(children) != 1 {
		return false
	}
	gallery, ok := children[0].(map[string]any)
	if !ok || gallery["type"] != float64(12) {
		return false
	}
	items, ok := gallery["items"].([]any)
	if !ok || len(items) != 1 {
		return false
	}
	item, ok := items[0].(map[string]any)
	if !ok {
		return false
	}
	media, ok := item["media"].(map[string]any)
	if !ok {
		return false
	}
	url, ok := media["url"].(string)
	return ok && url != ""
}

// Discord may supply fractional seconds in the JSON body. Keep the longer of
// that value and the HTTP header when the shared cooldown calculation runs.
func (d *alertDelivery) discordRetryAfter(data []byte) {
	if d.status != http.StatusTooManyRequests {
		return
	}
	var rate struct {
		RetryAfter float64 `json:"retry_after"`
	}
	if json.Unmarshal(data, &rate) == nil && rate.RetryAfter > 0 && !math.IsInf(rate.RetryAfter, 0) {
		d.retrySeconds = int64(math.Ceil(math.Min(rate.RetryAfter, float64(math.MaxInt64/int64(time.Second)))))
	}
}
