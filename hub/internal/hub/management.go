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
	return s.queryManagedDetail(s.Store.db.QueryRow, space, id)
}

func (s *Service) queryManagedDetail(queryRow func(string, ...any) *sql.Row, space, id string) (managedDetail, error) {
	var d managedDetail
	var interval int
	var configured, authenticated bool
	err := queryRow(`SELECT src.id,src.label,src.provider,COALESCE(cfg.enabled,1),COALESCE(cfg.interval_minutes,0),src.last_observed,src.last_attempt,src.error,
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
	last, err := time.Parse(time.RFC3339Nano, d.LastAttempt)
	tried := s.lastTry(space, id)
	// Grace defers recording the attempt. Keep retries on their own cadence
	// until a read succeeds or publishes the failure after grace.
	retrying := !verified && d.LastObserved != "" && (s.inGrace(space, id) || tried.After(last))
	if retrying || s.resetPassed(space, id) {
		return tried.IsZero() || time.Since(tried) >= retryEvery
	}
	return err != nil || time.Since(last) >= time.Duration(d.IntervalMinutes)*time.Minute
}

func (s *Store) collectionEnabled(space, id string) bool {
	var enabled bool
	err := s.db.QueryRow("SELECT enabled FROM managed_source_settings WHERE space=? AND source=?", space, id).Scan(&enabled)
	return errors.Is(err, sql.ErrNoRows) || (err == nil && enabled)
}

var errManagedNotReady = errors.New("verify quotas before enabling")

func (s *Service) patchManagedSettings(space, id string, enabled *bool, interval *int) (managedDetail, error) {
	// Let any current notification finish before changing whether this source may send.
	s.notifyMu.Lock()
	defer s.notifyMu.Unlock()

	tx, err := s.Store.db.Begin()
	if err != nil {
		return managedDetail{}, err
	}
	defer tx.Rollback()
	current, err := s.queryManagedDetail(tx.QueryRow, space, id)
	if err != nil {
		return managedDetail{}, err
	}
	if enabled != nil && *enabled && !current.Ready {
		return managedDetail{}, errManagedNotReady
	}
	_, err = tx.Exec(`INSERT INTO managed_source_settings(space,source,enabled,interval_minutes)
		VALUES(?,?,COALESCE(?,1),COALESCE(?,0))
		ON CONFLICT(space,source) DO UPDATE SET enabled=COALESCE(?,managed_source_settings.enabled),
		interval_minutes=COALESCE(?,managed_source_settings.interval_minutes)`, space, id, enabled, interval, enabled, interval)
	if err != nil {
		return managedDetail{}, err
	}
	d, err := s.queryManagedDetail(tx.QueryRow, space, id)
	if err != nil {
		return managedDetail{}, err
	}
	return d, tx.Commit()
}

func (s *Service) managementRoutes(mux *http.ServeMux) {
	detail := func(w http.ResponseWriter, r *http.Request) {
		space := r.Context().Value(contextKey{}).(string)
		id := r.PathValue("id")
		var d managedDetail
		var err error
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
			d, err = s.patchManagedSettings(space, id, input.Enabled, input.Interval)
		} else {
			d, err = s.managedDetail(space, id)
		}
		if err != nil {
			switch {
			case errors.Is(err, sql.ErrNoRows):
				http.Error(w, "managed source unavailable", 404)
			case errors.Is(err, errManagedNotReady):
				http.Error(w, errManagedNotReady.Error(), 409)
			case r.Method == http.MethodPatch:
				http.Error(w, "cannot save collection settings", 500)
			default:
				http.Error(w, "managed source unavailable", 500)
			}
			return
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
			d, err = s.managedDetail(space, id)
			if err != nil {
				http.Error(w, "source unavailable", 503)
				return
			}
		}
		w.Header().Set("Content-Type", "application/json")
		w.Header().Set("Cache-Control", "no-store")
		_ = json.NewEncoder(w).Encode(d)
	}
	mux.HandleFunc("GET /v1/managed-sources/{id}", detail)
	mux.HandleFunc("PATCH /v1/managed-sources/{id}", detail)
	mux.HandleFunc("POST /v1/managed-sources/{id}/test", detail)
}
