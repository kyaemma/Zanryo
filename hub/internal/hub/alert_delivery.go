package hub

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"net/http"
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
	accepted   bool
	status     int
	retryAfter string
	// Telegram supplies retry_after in the JSON body, which may coexist with a header.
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
	var payload any
	switch d.kind {
	case "discord":
		if !validDiscord(d.identity) || d.url != d.identity+"?wait=true" {
			return alertDelivery{}, errInvalidAlert
		}
		// An empty array explicitly suppresses everyone, role and user mentions.
		payload = map[string]any{"content": text, "allowed_mentions": map[string]any{"parse": []string{}}}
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
	req.Header.Set("Content-Type", "application/json")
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
		var message struct {
			ID string `json:"id"`
		}
		result.accepted = resp.StatusCode >= 200 && resp.StatusCode < 300 && json.Unmarshal(data, &message) == nil && alertDigits(message.ID)
	}
	return result, nil
}
