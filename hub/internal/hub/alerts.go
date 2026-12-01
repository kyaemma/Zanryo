package hub

import (
	"context"
	"log"
	"net/http"
	"strconv"
	"strings"
	"time"
)

func quotaWindowEnded(m Measurement) bool {
	return m.ResetsAt != nil && !time.Now().Before(*m.ResetsAt)
}

func (s *Service) notify(ctx context.Context, space string, m Measurement) {
	s.notifyMu.Lock()
	defer s.notifyMu.Unlock()
	if !s.Store.Active(space) {
		return
	}
	if !s.Store.collectionEnabled(space, m.Source) {
		return
	}
	c, _, e := s.effectiveAlerts(space)
	if e != nil {
		log.Print("alert settings unavailable")
		return
	}
	enabled, threshold, e := s.Store.sourceAlertPolicy(space, m.Source, c.Threshold)
	if e != nil {
		log.Print("source alert rule unavailable")
		return
	}
	if !enabled {
		return
	}
	c.Threshold = threshold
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
			m = v.Measurement
			current = true
			break
		}
	}
	// Display grace keeps the previous numbers visible while collecting again.
	// An alert about those numbers stops being actionable at the reset itself.
	if !current || quotaWindowEnded(m) {
		return
	}
	for _, d := range alertDestinations(c) {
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
		// A possibly accepted send must finish its wait even if the latest value changes.
		if until, err := time.Parse(time.RFC3339Nano, a.PendingUntil); err == nil && now.Before(until) {
			continue
		}
		kind, newCycle := quotaTransition(a, m, c.Threshold)
		cycle := ""
		if m.ResetsAt != nil {
			cycle = stamp(*m.ResetsAt)
		}
		if kind == "" {
			if a.High && a.Cycle == "" {
				a.Cycle = cycle
			}
			a.Event, a.PendingUntil, a.Attempts = "", "", 0
			_ = s.Store.SetAlert(space, k, dest, a)
			continue
		}
		event := string(kind) + "/" + cycle
		// Keep retries stable across rounded resets, including legacy pending records.
		if a.Event != "" {
			oldKind, oldCycle, _ := strings.Cut(a.Event, "/")
			sameKind := oldKind == string(kind) || (oldKind == "true" && kind != alertRecovery) || (oldKind == "false" && kind == alertRecovery)
			if sameKind && !confirmedQuotaCycle(oldCycle, m) {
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
		text := s.quotaAlertText(space, m, c.Threshold, kind)
		var attachment []byte
		if d.kind == "discord" && c.DiscordFormat == "image" && kind != alertRecovery {
			attachment, e = s.renderQuotaAlert(ctx, space, m, c.Threshold, kind)
			if e != nil {
				log.Print("alert image unavailable; using text")
			}
		}
		if ctx.Err() != nil || quotaWindowEnded(m) {
			return
		}

		previousAttempts := a.Attempts
		a.Attempts++
		if len(attachment) > 0 {
			// Reserve the entire existing retry budget BEFORE the non-idempotent upload.
			// An ambiguous response or crash must never cause another image POST.
			a.Attempts = 3
		}
		a.PendingUntil = stamp(now.Add(6 * time.Hour))
		if e = s.Store.SetAlert(space, k, dest, a); e != nil {
			log.Print("alert state write failed")
			continue
		}
		result, e := s.deliverAutomaticAlert(ctx, space, d, text, attachment)
		if !result.accepted {
			if result.status == http.StatusTooManyRequests {
				rate++
				delay := result.delay(s.C.Interval, rate)
				until := time.Now().Add(delay)
				a.Attempts = previousAttempts // a rejected creation (429) can be retried safely
				a.PendingUntil = stamp(until)
				if e = s.Store.SetCooldown(space, dest, until, rate); e != nil {
					log.Print("alert cooldown write failed")
				}
				if e = s.Store.SetAlert(space, k, dest, a); e != nil {
					log.Print("alert state write failed")
				}
			}
			if e != nil {
				log.Printf("%s delivery uncertain", d.kind)
			} else {
				log.Printf("%s alert rejected (HTTP %d)", d.kind, result.status)
			}
			continue
		}
		if result.conversionIncomplete {
			log.Print("discord image accepted; components conversion unconfirmed; no new message will be sent")
		}
		if result.status == http.StatusTooManyRequests {
			rate++
			if e := s.Store.SetCooldown(space, dest, time.Now().Add(result.delay(s.C.Interval, rate)), rate); e != nil {
				log.Print("alert cooldown write failed")
			}
		}
		wasHigh := a.High
		a.High = kind != alertRecovery
		if kind == alertRecovery || newCycle {
			a.Exhausted = false
		}
		if kind == alertExhausted {
			a.Exhausted = true
		}
		// Do not slide the reference reset forward on an exhaustion or a rounded poll.
		if !wasHigh || !a.High || newCycle || a.Cycle == "" {
			a.Cycle = cycle
		}
		a.Event = ""
		a.PendingUntil = ""
		a.Attempts = 0
		if e = s.Store.SetAlert(space, k, dest, a); e != nil {
			log.Print("alert state write failed; delivery uncertain")
		}
		if result.status != http.StatusTooManyRequests {
			_ = s.Store.SetCooldown(space, dest, now, 0)
		}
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
