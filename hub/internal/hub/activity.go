package hub

import (
	"database/sql"
	"encoding/json"
	"errors"
	"math"
	"net/http"
	"time"
)

// Events describe observations, never delivery receipts. No label, diagnostic or secret is persisted here.
type activityEvent struct {
	ID        string    `json:"id"`
	SourceID  string    `json:"source_id"`
	Account   *string   `json:"account"`
	At        time.Time `json:"at"`
	Kind      string    `json:"kind"`
	Bucket    *string   `json:"bucket"`
	Window    *string   `json:"window"`
	Minutes   *int      `json:"minutes"`
	Used      *float64  `json:"used"`
	Threshold *float64  `json:"threshold"`
}
type activityView struct {
	StartedAt *time.Time      `json:"started_at"`
	Events    []activityEvent `json:"events"`
}
type activityPolicy struct {
	threshold float64
	maxAge    time.Duration
}

func (s *Service) activityPolicy(space string) activityPolicy {
	c, _, err := s.effectiveAlerts(space)
	if err != nil {
		return activityPolicy{math.NaN(), 2 * s.C.Interval}
	}
	return activityPolicy{c.Threshold, 2 * s.C.Interval}
}
func appendActivity(tx *sql.Tx, space string, event activityEvent) error {
	id, err := randomHex(16)
	if err != nil {
		return err
	}
	event.ID = id
	b, err := json.Marshal(event)
	if err != nil {
		return err
	}
	_, err = tx.Exec("INSERT INTO activity_events(space,at,data) VALUES(?,?,?)", space, stamp(event.At), string(b))
	return err
}
func pruneActivity(tx *sql.Tx, space string) error {
	_, err := tx.Exec("DELETE FROM activity_events WHERE space=? AND (at<? OR id NOT IN (SELECT id FROM activity_events WHERE space=? ORDER BY at DESC,id DESC LIMIT 500))", space, stamp(time.Now().Add(-30*24*time.Hour)), space)
	return err
}
func activityStart(tx *sql.Tx, space string) error {
	_, err := tx.Exec("INSERT INTO activity_spaces(space,started_at) VALUES(?,?) ON CONFLICT(space) DO NOTHING", space, stamp(time.Now()))
	return err
}

// Called in the same transaction as the new observation, before replacing source.last_event.
func recordActivity(tx *sql.Tx, space, source string, at time.Time, ms []Measurement, policy activityPolicy) error {
	if err := activityStart(tx, space); err != nil {
		return err
	}
	if time.Since(at) > policy.maxAge || at.After(time.Now().Add(2*time.Minute)) {
		return pruneActivity(tx, space)
	}
	threshold := policy.threshold
	var override float64
	err := tx.QueryRow("SELECT threshold FROM source_alert_rules WHERE space=? AND source=?", space, source).Scan(&override)
	if err == nil {
		threshold = override
	} else if !errors.Is(err, sql.ErrNoRows) {
		return err
	}
	var failed string
	err = tx.QueryRow("SELECT failed_at FROM activity_failures WHERE space=? AND source=?", space, source).Scan(&failed)
	if err != nil && !errors.Is(err, sql.ErrNoRows) {
		return err
	}
	if failed != "" && !at.Before(mustTime(failed)) {
		if err := appendActivity(tx, space, activityEvent{SourceID: source, At: at, Kind: "collection_restored"}); err != nil {
			return err
		}
		if _, err := tx.Exec("DELETE FROM activity_failures WHERE space=? AND source=?", space, source); err != nil {
			return err
		}
	}
	for _, m := range ms {
		if math.IsNaN(threshold) || m.Kind != "subscription" || (m.ResetsAt != nil && !m.ResetsAt.After(m.CollectedAt)) {
			continue
		}
		var previous string
		err := tx.QueryRow("SELECT m.data FROM measurements m JOIN sources s ON s.space=m.space AND s.id=m.source AND s.last_event=m.event WHERE m.space=? AND m.source=? AND m.metric=? ORDER BY m.observed_at DESC,m.id DESC LIMIT 1", space, source, metricKey(m)).Scan(&previous)
		if err != nil && !errors.Is(err, sql.ErrNoRows) {
			return err
		}
		var old Measurement
		have := err == nil
		if have && json.Unmarshal([]byte(previous), &old) != nil {
			return errors.New("invalid activity baseline")
		}
		if have && !old.CollectedAt.Before(m.CollectedAt) {
			continue
		}
		if have && old.WindowMinutes != m.WindowMinutes {
			have = false
		}
		a := alertState{}
		if have {
			a.High = old.Used >= threshold
			a.Exhausted = old.Used == 100
			if old.ResetsAt != nil {
				a.Cycle = stamp(*old.ResetsAt)
			}
		}
		kind, _ := quotaTransition(a, m, threshold)
		if kind == "" {
			continue
		}
		var account *string
		if m.Account != "" {
			account = &m.Account
		}
		event := activityEvent{SourceID: source, Account: account, At: m.CollectedAt, Kind: string(kind), Bucket: &m.Bucket, Window: &m.Window, Minutes: &m.WindowMinutes, Used: &m.Used, Threshold: &threshold}
		if m.WindowMinutes == 0 {
			event.Minutes = nil
		}
		if err := appendActivity(tx, space, event); err != nil {
			return err
		}
	}
	return pruneActivity(tx, space)
}
func (s *Store) Activity(space string) (activityView, error) {
	out := activityView{Events: []activityEvent{}}
	var start string
	err := s.db.QueryRow("SELECT started_at FROM activity_spaces WHERE space=?", space).Scan(&start)
	if err != nil && !errors.Is(err, sql.ErrNoRows) {
		return out, err
	}
	if start != "" {
		t := mustTime(start)
		out.StartedAt = &t
	}
	rows, err := s.db.Query("SELECT data FROM activity_events WHERE space=? AND at>? ORDER BY at DESC,id DESC LIMIT 500", space, stamp(time.Now().Add(-30*24*time.Hour)))
	if err != nil {
		return out, err
	}
	defer rows.Close()
	for rows.Next() {
		var b string
		var event activityEvent
		if err := rows.Scan(&b); err != nil {
			return out, err
		}
		if err := json.Unmarshal([]byte(b), &event); err != nil {
			return out, err
		}
		out.Events = append(out.Events, event)
	}
	for i, j := 0, len(out.Events)-1; i < j; i, j = i+1, j-1 {
		out.Events[i], out.Events[j] = out.Events[j], out.Events[i]
	}
	return out, rows.Err()
}
func (s *Service) activityRoutes(mux *http.ServeMux, space func(*http.Request) string, write func(http.ResponseWriter, any)) {
	mux.HandleFunc("GET /v1/activity", func(w http.ResponseWriter, r *http.Request) {
		data, err := s.Store.Activity(space(r))
		if err != nil {
			http.Error(w, "activity unavailable", 500)
			return
		}
		write(w, data)
	})
}
