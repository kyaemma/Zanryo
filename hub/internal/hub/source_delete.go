package hub

import (
	"database/sql"
	"errors"
	"net/http"
	"os"
)

var (
	errSourceBusy     = errors.New("source busy")
	errSourceOperator = errors.New("source configured by the operator")
)

// deleteSource removes one source of a space: its history, its settings and,
// for a Hub-managed source, its private provider profile (the provider session
// goes with it). Event receipts go too, so a Desktop that still synchronizes
// this source recreates it with its next observation.
func (s *Service) deleteSource(space, id string) error {
	var origin string
	if err := s.Store.db.QueryRow("SELECT origin FROM sources WHERE space=? AND id=?", space, id).Scan(&origin); err != nil {
		return err
	}
	// The environment collectors would recreate their source at the next cycle.
	if (s.C.Enabled && space == s.C.CodexSpace && id == s.C.CodexSource) || (s.C.ClaudeEnabled && space == s.C.ClaudeSpace && id == s.C.ClaudeSource) {
		return errSourceOperator
	}
	key := space + "/" + id
	if s.loginActive(key) {
		return errSourceBusy
	}
	// Hold the profile lock so no collection, test or login runs during deletion.
	// A missing profile needs no cleanup. An unsafe or inaccessible profile
	// must be repaired before deletion, rather than silently orphaned.
	home := ""
	if x, err := s.Store.managedSource(space, id); err == nil {
		if dir, e := managedHome(s.C, x); e == nil {
			unlock, e := lockManagedHome(dir)
			if e != nil {
				return errSourceBusy
			}
			defer unlock()
			home = dir
		} else if !errors.Is(e, os.ErrNotExist) {
			return errors.New("provider profile unavailable or insecure")
		}
	} else if x, err := s.Store.providerSource(space, id); err == nil {
		if dir, e := providerHome(s.C, x); e == nil {
			unlock, e := lockProviderManagement(dir)
			if e != nil {
				return errSourceBusy
			}
			defer unlock()
			home = dir
		} else if !errors.Is(e, os.ErrNotExist) {
			return errors.New("provider profile unavailable or insecure")
		}
	}
	if s.loginActive(key) {
		return errSourceBusy
	}

	s.notifyMu.Lock()
	err := s.Store.removeSource(space, id, home)
	s.notifyMu.Unlock()
	if err != nil {
		return err
	}
	s.managedMu.Lock()
	delete(s.managedVerified, key)
	delete(s.managedPolled, key)
	s.managedMu.Unlock()
	s.providerLoginMu.Lock()
	delete(s.providerLogins, key)
	s.providerLoginMu.Unlock()
	s.deviceMu.Lock()
	delete(s.devices, key)
	s.deviceMu.Unlock()
	return nil
}

func (s *Service) loginActive(key string) bool {
	s.providerLoginMu.Lock()
	provider := s.providerLogins[key] != nil && s.providerLogins[key].active
	s.providerLoginMu.Unlock()
	s.deviceMu.Lock()
	device := s.devices[key] != nil && s.devices[key].active
	s.deviceMu.Unlock()
	return provider || device
}

func (s *Store) removeSource(space, id, home string) error {
	tx, err := s.db.Begin()
	if err != nil {
		return err
	}
	defer tx.Rollback()
	// Alert state is keyed by metric, whose JSON form starts with the source ID.
	prefix := `["` + id + `",`
	for _, q := range []string{
		"DELETE FROM measurements WHERE space=? AND source=?",
		"DELETE FROM events WHERE space=? AND source=?",
		"DELETE FROM managed_codex WHERE space=? AND source=?",
		"DELETE FROM managed_providers WHERE space=? AND source=?",
		"DELETE FROM managed_source_settings WHERE space=? AND source=?",
		"DELETE FROM source_alert_rules WHERE space=? AND source=?",
		"DELETE FROM activity_failures WHERE space=? AND source=?",
	} {
		if _, err = tx.Exec(q, space, id); err != nil {
			return err
		}
	}
	if _, err = tx.Exec("DELETE FROM alerts WHERE space=? AND substr(metric,1,?)=?", space, len(prefix), prefix); err != nil {
		return err
	}
	res, err := tx.Exec("DELETE FROM sources WHERE space=? AND id=?", space, id)
	if err != nil {
		return err
	}
	if n, _ := res.RowsAffected(); n != 1 {
		return sql.ErrNoRows
	}
	// Keep the source and its profile reference if cleanup fails, so the
	// operator can repair permissions and retry. Never report a kept session
	// as deleted. The transaction prevents collection from reading this source
	// while its profile lock file is being removed.
	if home != "" {
		if err = os.RemoveAll(home); err != nil {
			return errors.New("cannot remove provider profile")
		}
	}
	return tx.Commit()
}

func (s *Service) sourceDeleteRoutes(mux *http.ServeMux) {
	mux.HandleFunc("DELETE /v1/sources/{id}", func(w http.ResponseWriter, r *http.Request) {
		id := r.PathValue("id")
		if !validID(id) {
			http.Error(w, "invalid source", 400)
			return
		}
		err := s.deleteSource(r.Context().Value(contextKey{}).(string), id)
		switch {
		case err == nil:
			w.Header().Set("Content-Type", "application/json")
			w.Header().Set("Cache-Control", "no-store")
			_, _ = w.Write([]byte("{\"deleted\":true}\n"))
		case errors.Is(err, sql.ErrNoRows):
			http.Error(w, "source not found", 404)
		case errors.Is(err, errSourceBusy):
			http.Error(w, "source busy", 409)
		case errors.Is(err, errSourceOperator):
			http.Error(w, "source configured by the operator", 409)
		default:
			http.Error(w, "cannot delete source", 500)
		}
	})
}
