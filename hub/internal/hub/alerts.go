package hub

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"log"
	"net/http"
	"strconv"
	"strings"
	"time"
)

func (s *Service) notify(ctx context.Context, space string, m Measurement) {
	s.notifyMu.Lock()
	defer s.notifyMu.Unlock()
	if !s.Store.Active(space) {
		return
	}
	c, _, e := s.effectiveAlerts(space)
	if e != nil {
		log.Print("alert settings unavailable")
		return
	}
	if c.Discord == "" && c.TelegramToken == "" {
		return
	}
	// Concurrent or delayed ingests must not alert on an observation superseded in SQLite.
	latest, e := s.Store.Latest(space, m.Source, 2*s.C.Interval)
	if e != nil {
		return
	}
	current := false
	for _, v := range latest {
		if metricKey(v.Measurement) == metricKey(m) && v.CollectedAt.Equal(m.CollectedAt) && v.Used == m.Used && v.Status == "ok" {
			current = true
			break
		}
	}
	if !current {
		return
	}
	type destination struct {
		kind, url, identity string
		payload             any
	}
	text := fmt.Sprintf("Zanryo (%s): %s %s %s %.1f%% used (threshold %.1f%%)", m.Origin, m.Provider, m.Bucket, m.Window, m.Used, c.Threshold)
	ds := []destination{}
	if c.Discord != "" {
		ds = append(ds, destination{"discord", c.Discord, c.Discord, map[string]string{"content": text}})
	}
	if c.TelegramToken != "" {
		ds = append(ds, destination{"telegram", "https://api.telegram.org/bot" + c.TelegramToken + "/sendMessage", c.TelegramToken + "/" + c.TelegramChat, map[string]string{"chat_id": c.TelegramChat, "text": text}})
	}
	for _, d := range ds {
		dest, e := s.Store.secretHash("destination", space, d.kind, d.identity)
		if e != nil {
			log.Print("alert destination unavailable")
			continue
		}
		now := time.Now()
		cooldown, rate, e := s.Store.Cooldown(space, dest)
		if e != nil || now.Before(cooldown) {
			continue
		}
		k := metricKey(m)
		a, e := s.Store.AlertState(space, k, dest)
		if e != nil {
			log.Print("alert state unavailable")
			continue
		}
		high := m.Used >= c.Threshold
		cycle := ""
		if m.ResetsAt != nil {
			cycle = stamp(*m.ResetsAt)
		}
		newCycle := false
		if high && a.High && a.Cycle != "" && cycle != "" {
			previous, e1 := time.Parse(time.RFC3339Nano, a.Cycle)
			next, e2 := time.Parse(time.RFC3339Nano, cycle)
			newCycle = e1 == nil && e2 == nil && next.After(previous) && !m.CollectedAt.Before(previous)
		}
		if a.High == high && !newCycle {
			if high && a.Cycle == "" && cycle != "" {
				a.Cycle = cycle
			}
			if a.Event != "" {
				a.Event = ""
				a.PendingUntil = ""
				a.Attempts = 0
			}
			_ = s.Store.SetAlert(space, k, dest, a)
			continue
		}
		event := fmt.Sprintf("%t/%s", high, cycle)
		prefix := fmt.Sprintf("%t/", high)
		if a.Event != "" && strings.HasPrefix(a.Event, prefix) && a.Event != event {
			old := strings.TrimPrefix(a.Event, prefix)
			previous, e1 := time.Parse(time.RFC3339Nano, old)
			next, e2 := time.Parse(time.RFC3339Nano, cycle)
			if e1 != nil || e2 != nil || m.CollectedAt.Before(previous) || !next.After(previous) {
				event = a.Event
			}
		}
		if a.Event != event {
			a.Event = event
			a.Attempts = 0
			a.PendingUntil = ""
		}
		if a.Attempts >= 3 {
			continue
		}
		if until, e := time.Parse(time.RFC3339Nano, a.PendingUntil); e == nil && now.Before(until) {
			continue
		}
		if !high {
			text = fmt.Sprintf("Zanryo (%s): %s %s %s below threshold: %.1f%% used", m.Origin, m.Provider, m.Bucket, m.Window, m.Used)
			if d.kind == "discord" {
				d.payload = map[string]string{"content": text}
			} else {
				d.payload = map[string]string{"chat_id": c.TelegramChat, "text": text}
			}
		}
		a.Attempts++
		a.PendingUntil = stamp(now.Add(6 * time.Hour))
		if e = s.Store.SetAlert(space, k, dest, a); e != nil {
			log.Print("alert state write failed")
			continue
		}
		body, _ := json.Marshal(d.payload)
		req, e := http.NewRequestWithContext(ctx, "POST", d.url, bytes.NewReader(body))
		if e != nil {
			log.Print("alert configuration invalid")
			continue
		}
		req.Header.Set("Content-Type", "application/json")
		resp, e := s.Client.Do(req)
		if e != nil {
			log.Printf("%s delivery uncertain", d.kind)
			continue
		}
		io.Copy(io.Discard, io.LimitReader(resp.Body, 4096))
		resp.Body.Close()
		if resp.StatusCode < 200 || resp.StatusCode >= 300 {
			if resp.StatusCode == 429 {
				rate++
				delay := retryDelay(resp.Header.Get("Retry-After"), s.C.Interval, rate)
				until := now.Add(delay)
				a.Attempts--
				a.PendingUntil = stamp(until)
				if e = s.Store.SetCooldown(space, dest, until, rate); e != nil {
					log.Print("alert cooldown write failed")
				}
				if e = s.Store.SetAlert(space, k, dest, a); e != nil {
					log.Print("alert state write failed")
				}
			}
			log.Printf("%s alert rejected (HTTP %d)", d.kind, resp.StatusCode)
			continue
		}
		a.High = high
		a.Cycle = cycle
		a.Event = ""
		a.PendingUntil = ""
		a.Attempts = 0
		if e = s.Store.SetAlert(space, k, dest, a); e != nil {
			log.Print("alert state write failed; delivery uncertain")
		}
		_ = s.Store.SetCooldown(space, dest, now, 0)
	}
}

// Exponential backoff is bounded; a larger valid Retry-After is never shortened.
func retryDelay(value string, base time.Duration, count int) time.Duration {
	if base <= 0 {
		base = time.Minute
	}
	delay := base
	for i := 1; i < count && delay < 24*time.Hour; i++ {
		if delay > 12*time.Hour {
			delay = 24 * time.Hour
		} else {
			delay *= 2
		}
	}
	if delay > 24*time.Hour {
		delay = 24 * time.Hour
	}
	if seconds, e := strconv.ParseInt(strings.TrimSpace(value), 10, 64); e == nil && seconds >= 0 {
		if seconds > int64((1<<63-1)/int64(time.Second)) {
			return time.Duration(1<<63 - 1)
		}
		if x := time.Duration(seconds) * time.Second; x > delay {
			delay = x
		}
	} else if at, e := http.ParseTime(value); e == nil {
		if x := time.Until(at); x > delay {
			delay = x
		}
	}
	return delay
}
