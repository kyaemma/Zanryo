package hub

import (
	"context"
	"encoding/json"
	"errors"
	"net/http"
	"strconv"
	"time"
)

const alertTestInterval = time.Minute
const alertTestMessage = "Zanryo: notification test requested explicitly from your private Hub space."

var errAlertNotConfigured = errors.New("alert destination not configured")
var errAlertTestLimited = errors.New("alert test rate limited")

// Reserve before sending, including for uncertain outcomes. The separate table
// leaves automatic transition/deduplication state untouched and survives restarts.
// The channel key prevents destination replacement from bypassing this limit.
func (s *Store) reserveAlertTest(space, channel string, now time.Time) (time.Time, error) {
	until := now.Add(alertTestInterval)
	res, err := s.db.Exec(`INSERT INTO alert_test_limits(space,channel,until_at)
SELECT id,?,? FROM spaces WHERE id=? AND revoked=0
ON CONFLICT(space,channel) DO UPDATE SET until_at=excluded.until_at WHERE alert_test_limits.until_at<=?`, channel, stamp(until), space, stamp(now))
	if err != nil {
		return time.Time{}, err
	}
	n, err := res.RowsAffected()
	if err != nil {
		return time.Time{}, err
	}
	if n == 1 {
		return time.Time{}, nil
	}
	if !s.Active(space) {
		return time.Time{}, ErrUnauthorized
	}
	var at string
	if err = s.db.QueryRow("SELECT until_at FROM alert_test_limits WHERE space=? AND channel=?", space, channel).Scan(&at); err != nil {
		return time.Time{}, err
	}
	until, err = time.Parse(time.RFC3339Nano, at)
	if err != nil {
		return time.Time{}, err
	}
	return until, errAlertTestLimited
}

func (s *Service) testAlert(ctx context.Context, space, channel string) (time.Time, error) {
	s.notifyMu.Lock()
	defer s.notifyMu.Unlock()
	if !s.Store.Active(space) {
		return time.Time{}, ErrUnauthorized
	}
	c, _, err := s.effectiveAlerts(space)
	if err != nil {
		return time.Time{}, err
	}
	var destination *alertDestination
	for _, d := range alertDestinations(c) {
		if d.kind == channel {
			destination = &d
			break
		}
	}
	if destination == nil {
		return time.Time{}, errAlertNotConfigured
	}
	dest, err := s.Store.secretHash("destination", space, destination.kind, destination.identity)
	if err != nil {
		return time.Time{}, err
	}
	now := time.Now()
	cooldown, rate, err := s.Store.Cooldown(space, dest)
	if err != nil {
		return time.Time{}, err
	}
	if now.Before(cooldown) {
		return cooldown, errAlertTestLimited
	}
	if until, err := s.Store.reserveAlertTest(space, channel, now); err != nil {
		return until, err
	}
	result, err := s.deliverAlertMessage(ctx, space, *destination, alertTestMessage, true)
	if result.status == http.StatusTooManyRequests {
		rate++
		until := time.Now().Add(result.delay(s.C.Interval, rate))
		if err := s.Store.SetCooldown(space, dest, until, rate); err != nil {
			return time.Time{}, err
		}
		return until, errAlertTestLimited
	}
	if errors.Is(err, ErrUnauthorized) {
		return time.Time{}, ErrUnauthorized
	}
	if err != nil || !result.accepted {
		return time.Time{}, errAlertDelivery
	}
	return time.Time{}, nil
}

func (s *Service) alertTestRoute(mux *http.ServeMux, space func(*http.Request) string, write func(http.ResponseWriter, any)) {
	mux.HandleFunc("POST /v1/alert-settings/test", func(w http.ResponseWriter, r *http.Request) {
		r.Body = http.MaxBytesReader(w, r.Body, 1024)
		body, err := decodeAlertObject(r.Body)
		var channel string
		if err != nil || len(body) != 1 || json.Unmarshal(body["destination"], &channel) != nil || (channel != "discord" && channel != "telegram") {
			http.Error(w, "invalid alert test", http.StatusBadRequest)
			return
		}
		until, err := s.testAlert(r.Context(), space(r), channel)
		switch {
		case errors.Is(err, ErrUnauthorized):
			http.Error(w, "unauthorized", http.StatusUnauthorized)
		case errors.Is(err, errAlertNotConfigured):
			http.Error(w, "alert destination not configured", http.StatusConflict)
		case errors.Is(err, errAlertTestLimited):
			delay := time.Until(until)
			seconds := delay / time.Second
			if delay%time.Second != 0 {
				seconds++
			}
			if seconds < 1 {
				seconds = 1
			}
			w.Header().Set("Retry-After", strconv.FormatInt(int64(seconds), 10))
			http.Error(w, "alert test rate limited", http.StatusTooManyRequests)
		case errors.Is(err, errAlertDelivery):
			http.Error(w, "alert delivery not confirmed", http.StatusBadGateway)
		case err != nil:
			http.Error(w, "alert settings unavailable", http.StatusInternalServerError)
		default:
			write(w, map[string]string{"destination": channel, "status": "sent"})
		}
	})
}
