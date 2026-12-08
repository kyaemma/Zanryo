package hub

import (
	"bytes"
	"context"
	_ "embed"
	"encoding/json"
	"errors"
	"io"
	"mime/multipart"
	"net/http"
	"net/textproto"
	"strconv"
	"strings"
	"time"
)

type alertDestination struct {
	kind, url, identity, chat string
}

func alertDestinations(c alertConfig) []alertDestination {
	var ds []alertDestination
	if c.Discord != "" {
		ds = append(ds, alertDestination{kind: "discord", url: c.Discord + "?wait=true", identity: c.Discord})
	}
	if c.TelegramToken != "" {
		ds = append(ds, alertDestination{kind: "telegram", url: "https://api.telegram.org/bot" + c.TelegramToken + "/sendMessage", identity: c.TelegramToken + "/" + c.TelegramChat, chat: c.TelegramChat})
	}
	return ds
}

type alertDelivery struct {
	accepted bool
	// The upload was accepted, but conversion of that same message was not confirmed.
	conversionIncomplete bool
	status               int
	retryAfter           string
	// Provider JSON retry_after may coexist with a Retry-After header.
	retrySeconds int64
}

func (d alertDelivery) delay(base time.Duration, count int) time.Duration {
	delay := retryDelay(d.retryAfter, base, count)
	if body := retryDelay(strconv.FormatInt(d.retrySeconds, 10), base, count); body > delay {
		delay = body
	}
	return delay
}

var errAlertDelivery = errors.New("alert delivery not confirmed")

// Automatic alerts and explicit tests share one bounded, non-redirecting sender.
// Provider payloads and transport errors can contain credentials: never return them.
func (s *Service) deliverAlert(ctx context.Context, space string, d alertDestination, text string) (alertDelivery, error) {
	return s.deliverAlertMessage(ctx, space, d, text, false)
}

func (s *Service) deliverAutomaticAlert(ctx context.Context, space string, d alertDestination, text string, png []byte) (alertDelivery, error) {
	return s.deliverAlertPayload(ctx, space, d, text, false, png)
}

// The explicit test keeps its fixed message and banner, regardless of automatic format.
func (s *Service) deliverAlertMessage(ctx context.Context, space string, d alertDestination, text string, test bool) (alertDelivery, error) {
	return s.deliverAlertPayload(ctx, space, d, text, test, nil)
}
func (s *Service) deliverAlertPayload(ctx context.Context, space string, d alertDestination, text string, test bool, png []byte) (alertDelivery, error) {
	var payload any
	contentType := "application/json"
	var attachment []byte
	filename := discordBannerName
	switch d.kind {
	case "discord":
		if !validDiscord(d.identity) || d.url != d.identity+"?wait=true" {
			return alertDelivery{}, errInvalidAlert
		}
		// An empty array explicitly suppresses everyone, role and user mentions.
		payload = map[string]any{"username": discordName, "avatar_url": discordAvatar, "content": text, "allowed_mentions": map[string]any{"parse": []string{}}}
		if len(png) > 0 && !test {
			if !validAlertPNG(png) {
				return alertDelivery{}, errAlertDelivery
			}
			filename = discordAccordName
			attachment = png
			payload = map[string]any{"username": discordName, "avatar_url": discordAvatar, "allowed_mentions": map[string]any{"parse": []string{}}, "attachments": []any{map[string]any{"id": 0, "filename": filename, "description": discordImageDescription(text)}}}
		}
		if test {
			payload = discordTestPayload()
			attachment = discordBanner
		}
	case "telegram":
		const prefix = "https://api.telegram.org/bot"
		token := strings.TrimSuffix(strings.TrimPrefix(d.url, prefix), "/sendMessage")
		if !validTelegram(token, d.chat) || d.url != prefix+token+"/sendMessage" || d.identity != token+"/"+d.chat {
			return alertDelivery{}, errInvalidAlert
		}
		payload = map[string]any{"chat_id": d.chat, "text": text}
	default:
		return alertDelivery{}, errInvalidAlert
	}
	body, err := json.Marshal(payload)
	if err != nil {
		return alertDelivery{}, errAlertDelivery
	}
	if attachment != nil {
		if body, contentType, err = discordMultipartFile(body, attachment, filename); err != nil {
			return alertDelivery{}, errAlertDelivery
		}
	}
	timeout := s.C.Timeout
	if timeout <= 0 || timeout > time.Minute {
		timeout = 20 * time.Second
	}
	ctx, cancel := context.WithTimeout(ctx, timeout)
	defer cancel()
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, d.url, bytes.NewReader(body))
	if err != nil {
		return alertDelivery{}, errInvalidAlert
	}
	req.Header.Set("Content-Type", contentType)
	client := http.Client{}
	if s.Client != nil {
		client = *s.Client
	}
	client.Jar = nil
	client.CheckRedirect = func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }
	if client.Timeout <= 0 || client.Timeout > timeout {
		client.Timeout = timeout
	}
	if ctx.Err() != nil {
		return alertDelivery{}, errAlertDelivery
	}
	if !s.Store.Active(space) {
		return alertDelivery{}, ErrUnauthorized
	}
	resp, err := client.Do(req)
	if err != nil {
		return alertDelivery{}, errAlertDelivery
	}
	defer resp.Body.Close()
	result := alertDelivery{status: resp.StatusCode, retryAfter: resp.Header.Get("Retry-After")}
	data, err := io.ReadAll(io.LimitReader(resp.Body, 65537))
	if err != nil || len(data) > 65536 {
		return result, errAlertDelivery
	}
	if d.kind == "telegram" {
		var response struct {
			OK         bool `json:"ok"`
			ErrorCode  int  `json:"error_code"`
			Parameters struct {
				RetryAfter int64 `json:"retry_after"`
			} `json:"parameters"`
		}
		if json.Unmarshal(data, &response) != nil {
			return result, errAlertDelivery
		}
		result.retrySeconds = response.Parameters.RetryAfter
		if response.ErrorCode == http.StatusTooManyRequests {
			result.status = http.StatusTooManyRequests
		}
		result.accepted = result.status >= 200 && result.status < 300 && response.OK && response.ErrorCode == 0
	} else {
		if len(png) > 0 && !test {
			result.discordRetryAfter(data)
		}
		var message discordImageMessage
		result.accepted = resp.StatusCode >= 200 && resp.StatusCode < 300 && json.Unmarshal(data, &message) == nil && alertDigits(message.ID)
		if result.accepted && len(png) > 0 && !test {
			// Creation is now final for deduplication, even if editing fails. Never POST again.
			resp.Body.Close()
			return s.convertDiscordImage(ctx, space, &client, d, message, text, result)
		}
	}
	return result, nil
}

//go:embed assets/zanryo-banner.png
var discordBanner []byte

const discordBannerName = "zanryo-banner.png"

// Every Discord message is signed as Zanryo, with its logo, whatever the webhook is called. Discord
// fetches the avatar itself from this public address; the Hub never downloads it.
const (
	discordName   = "Zanryo"
	discordAvatar = "https://raw.githubusercontent.com/kyaemma/Zanryo/main/branding/discord/zanryo-avatar.png"
)

// The explicit destination test keeps its existing classic banner embed.
const discordAccent = 0xB06880

func discordTestPayload() map[string]any {
	return map[string]any{
		"username":   discordName,
		"avatar_url": discordAvatar,
		"embeds": []any{map[string]any{
			"color":       discordAccent,
			"title":       "Test de notification Zanryo Hub",
			"description": "Ce message confirme que ce salon Discord peut recevoir les notifications de votre Hub Zanryo.\n\nIl s'agit d'un test demandé manuellement : aucune alerte de quota n'est en cours.",
			"image":       map[string]any{"url": "attachment://" + discordBannerName},
			"footer":      map[string]any{"text": "Zanryo Hub · test manuel"},
		}},
		"attachments":      []any{map[string]any{"id": 0, "filename": discordBannerName}},
		"allowed_mentions": map[string]any{"parse": []string{}},
	}
}

func discordMultipart(payload, banner []byte) ([]byte, string, error) {
	return discordMultipartFile(payload, banner, discordBannerName)
}
func discordMultipartFile(payload, banner []byte, filename string) ([]byte, string, error) {
	var buf bytes.Buffer
	w := multipart.NewWriter(&buf)
	part, err := w.CreateFormField("payload_json")
	if err != nil {
		return nil, "", err
	}
	if _, err = part.Write(payload); err != nil {
		return nil, "", err
	}
	h := textproto.MIMEHeader{}
	h.Set("Content-Disposition", `form-data; name="files[0]"; filename="`+filename+`"`)
	h.Set("Content-Type", "image/png")
	if part, err = w.CreatePart(h); err != nil {
		return nil, "", err
	}
	if _, err = part.Write(banner); err != nil {
		return nil, "", err
	}
	if err = w.Close(); err != nil {
		return nil, "", err
	}
	return buf.Bytes(), w.FormDataContentType(), nil
}
