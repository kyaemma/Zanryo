package hub

import (
	"database/sql"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"time"
)

// Collection settings affect managed sources only, never client observations or
// operator-configured legacy collectors. Disabling preserves profiles/history.
type managedDetail struct {
	ID              string `json:"id"`
	Label           string `json:"label"`
	Provider        string `json:"provider"`
	Enabled         bool   `json:"enabled"`
	Ready           bool   `json:"ready"`
	Paused          bool   `json:"paused"`
	IntervalMinutes int    `json:"interval_minutes"`
	LastObserved    string `json:"last_observed,omitempty"`
	LastAttempt     string `json:"last_attempt,omitempty"`
	Error           string `json:"error,omitempty"`
}

func (s *Service) managedDetail(space, id string) (managedDetail, error) {
	var d managedDetail
	var interval int
	var configured, authenticated bool
	err := s.Store.db.QueryRow(`SELECT src.id,src.label,src.provider,COALESCE(cfg.enabled,1),COALESCE(cfg.interval_minutes,0),src.last_observed,src.last_attempt,src.error,
      CASE WHEN src.provider='codex' THEN c.identity_alias<>'' ELSE p.enabled=1 END
      FROM sources src JOIN spaces sp ON sp.id=src.space
      LEFT JOIN managed_codex c ON c.space=src.space AND c.source=src.id
      LEFT JOIN managed_providers p ON p.space=src.space AND p.source=src.id
      LEFT JOIN managed_source_settings cfg ON cfg.space=src.space AND cfg.source=src.id
      WHERE src.space=? AND src.id=? AND sp.revoked=0 AND (c.source IS NOT NULL OR p.source IS NOT NULL)`, space, id).Scan(&d.ID, &d.Label, &d.Provider, &configured, &interval, &d.LastObserved, &d.LastAttempt, &d.Error, &authenticated)
	d.Ready = authenticated && d.LastObserved != ""
	d.Enabled = configured && d.Ready
	d.Paused = !configured
	d.IntervalMinutes = interval
	if interval == 0 {
		d.IntervalMinutes = int(s.C.Interval / time.Minute)
	}
	return d, err
}

func (s *Service) managedDue(space, id string) bool {
	d, err := s.managedDetail(space, id)
	if err != nil || !s.Store.collectionEnabled(space, id) {
		return false
	}
	s.managedMu.Lock()
	key := space + "/" + id
	if s.managedPolled == nil {
		s.managedPolled = map[string]bool{}
	}
	first := !s.managedPolled[key]
	verified := s.managedVerified[key]
	s.managedPolled[key] = true
	s.managedMu.Unlock()
	// Revalidate persisted profiles once after restart; threshold state still
	// prevents duplicate alerts. Later polls respect the configured cadence.
	if first && !verified {
		return true
	}
	// A failed read is retried every minute during its grace, and a window
	// whose reset has passed is read again to show the refilled quota.
	if (!verified && d.LastObserved != "" && s.inGrace(space, id)) || s.resetPassed(space, id) {
		if tried := s.lastTry(space, id); tried.IsZero() || time.Since(tried) >= retryEvery {
			return true
		}
	}
	last, err := time.Parse(time.RFC3339Nano, d.LastAttempt)
	return err != nil || time.Since(last) >= time.Duration(d.IntervalMinutes)*time.Minute
}

func (s *Store) collectionEnabled(space, id string) bool {
	var enabled bool
	err := s.db.QueryRow("SELECT enabled FROM managed_source_settings WHERE space=? AND source=?", space, id).Scan(&enabled)
	return errors.Is(err, sql.ErrNoRows) || (err == nil && enabled)
}

func (s *Service) managementRoutes(mux *http.ServeMux) {
	detail := func(w http.ResponseWriter, r *http.Request) {
		space := r.Context().Value(contextKey{}).(string)
		id := r.PathValue("id")
		d, err := s.managedDetail(space, id)
		if err != nil {
			status := 500
			if errors.Is(err, sql.ErrNoRows) {
				status = 404
			}
			http.Error(w, "managed source unavailable", status)
			return
		}
		if r.Method == http.MethodPatch {
			var input struct {
				Enabled  *bool `json:"enabled"`
				Interval *int  `json:"interval_minutes"`
			}
			dec := json.NewDecoder(http.MaxBytesReader(w, r.Body, 1024))
			dec.DisallowUnknownFields()
			if dec.Decode(&input) != nil || dec.Decode(&struct{}{}) != io.EOF || (input.Enabled == nil && input.Interval == nil) || (input.Interval != nil && (*input.Interval < 5 || *input.Interval > 1440)) {
				http.Error(w, "invalid collection settings", 400)
				return
			}
			if input.Enabled != nil && *input.Enabled && !d.Ready {
				http.Error(w, "verify quotas before enabling", 409)
				return
			}
			enabled := s.Store.collectionEnabled(space, id)
			interval := d.IntervalMinutes
			if input.Enabled != nil {
				enabled = *input.Enabled
			}
			if input.Interval != nil {
				interval = *input.Interval
			}
			// Return only once any currently sending notification has completed.
			s.notifyMu.Lock()
			_, err = s.Store.db.Exec(`INSERT INTO managed_source_settings(space,source,enabled,interval_minutes) VALUES(?,?,?,?) ON CONFLICT(space,source) DO UPDATE SET enabled=excluded.enabled,interval_minutes=excluded.interval_minutes`, space, id, enabled, interval)
			s.notifyMu.Unlock()
			if err != nil {
				http.Error(w, "cannot save collection settings", 500)
				return
			}
		}
		if r.Method == http.MethodPost {
			s.deviceMu.Lock()
			if s.deviceStarts == nil {
				s.deviceStarts = map[string][]time.Time{}
			}
			key := "provider-test/" + space + "/" + id
			recent := s.deviceStarts[key]
			if len(recent) > 0 && time.Since(recent[0]) < time.Minute {
				s.deviceMu.Unlock()
				http.Error(w, "retry later", 429)
				return
			}
			s.deviceStarts[key] = []time.Time{time.Now()}
			s.deviceMu.Unlock()
			if d.Provider == "codex" {
				x, e := s.Store.managedSource(space, id)
				if e != nil {
					http.Error(w, "source unavailable", 404)
					return
				}
				s.collectManaged(r.Context(), x)
			} else {
				x, e := s.Store.providerSource(space, id)
				if e != nil {
					http.Error(w, "source unavailable", 404)
					return
				}
				if e = s.collectProvider(r.Context(), x); e != nil {
					if errors.Is(e, errProviderBusy) {
						http.Error(w, "source busy", 409)
						return
					}
					if s.Store.failure(space, id, d.Label, d.Provider, "hub", e.Error(), true) != nil {
						http.Error(w, "quota read failed", 503)
						return
					}
				}
			}
		}
		d, err = s.managedDetail(space, id)
		if err != nil {
			http.Error(w, "source unavailable", 503)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		w.Header().Set("Cache-Control", "no-store")
		_ = json.NewEncoder(w).Encode(d)
	}
	mux.HandleFunc("GET /v1/managed-sources/{id}", detail)
	mux.HandleFunc("PATCH /v1/managed-sources/{id}", detail)
	mux.HandleFunc("POST /v1/managed-sources/{id}/test", detail)
}
