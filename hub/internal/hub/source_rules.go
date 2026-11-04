package hub

import (
	"database/sql"
	"encoding/json"
	"errors"
	"math"
	"net/http"
	"strings"
)

type sourceAlertRule struct {
	SourceID  string  `json:"source_id"`
	Enabled   bool    `json:"enabled"`
	Threshold float64 `json:"threshold"`
}

func (s *Store) SourceAlertRules(space string) ([]sourceAlertRule, error) {
	rows, err := s.db.Query("SELECT source,enabled,threshold FROM source_alert_rules WHERE space=? ORDER BY source", space)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	out := []sourceAlertRule{}
	for rows.Next() {
		var r sourceAlertRule
		if err := rows.Scan(&r.SourceID, &r.Enabled, &r.Threshold); err != nil {
			return nil, err
		}
		out = append(out, r)
	}
	return out, rows.Err()
}
func (s *Store) sourceAlertPolicy(space, source string, fallback float64) (bool, float64, error) {
	var enabled bool
	var threshold float64
	err := s.db.QueryRow("SELECT enabled,threshold FROM source_alert_rules WHERE space=? AND source=?", space, source).Scan(&enabled, &threshold)
	if errors.Is(err, sql.ErrNoRows) {
		return true, fallback, nil
	}
	return enabled, threshold, err
}
func (s *Service) sourceRuleRoutes(mux *http.ServeMux, space func(*http.Request) string, write func(http.ResponseWriter, any)) {
	mux.HandleFunc("GET /v1/source-alert-rules", func(w http.ResponseWriter, r *http.Request) {
		rules, err := s.Store.SourceAlertRules(space(r))
		if err != nil {
			http.Error(w, "rules unavailable", 500)
			return
		}
		write(w, rules)
	})
	update := func(w http.ResponseWriter, r *http.Request) {
		source := r.PathValue("source")
		if !validID(source) {
			http.Error(w, "invalid source", 400)
			return
		}
		var rule sourceAlertRule
		if r.Method == http.MethodPut {
			r.Body = http.MaxBytesReader(w, r.Body, 1024)
			fields, err := decodeAlertObject(r.Body)
			if err != nil || len(fields) != 3 || json.Unmarshal(fields["source_id"], &rule.SourceID) != nil || json.Unmarshal(fields["enabled"], &rule.Enabled) != nil || strings.TrimSpace(string(fields["enabled"])) == "null" || json.Unmarshal(fields["threshold"], &rule.Threshold) != nil || rule.SourceID != source || math.IsNaN(rule.Threshold) || math.IsInf(rule.Threshold, 0) || rule.Threshold <= 0 || rule.Threshold > 100 {
				http.Error(w, "invalid rule", 400)
				return
			}
		}
		s.notifyMu.Lock()
		defer s.notifyMu.Unlock()
		config, _, err := s.readAlertConfig(space(r))
		if err != nil {
			http.Error(w, "alert settings unavailable", 500)
			return
		}
		wasEnabled, oldThreshold, err := s.Store.sourceAlertPolicy(space(r), source, config.Threshold)
		if err != nil {
			http.Error(w, "rules unavailable", 500)
			return
		}
		enabled, threshold := rule.Enabled, rule.Threshold
		if r.Method == http.MethodDelete {
			enabled, threshold = true, config.Threshold
		}
		changed := wasEnabled != enabled || oldThreshold != threshold
		var destinations []string
		if changed {
			destinations, err = s.Store.alertDestinationHashes(space(r), config)
			if err != nil {
				http.Error(w, "alert settings unavailable", 500)
				return
			}
		}
		tx, err := s.Store.db.Begin()
		if err != nil {
			http.Error(w, "storage error", 500)
			return
		}
		defer tx.Rollback()
		var n int
		err = tx.QueryRow("SELECT count(*) FROM sources s JOIN spaces p ON p.id=s.space WHERE s.space=? AND s.id=? AND p.revoked=0", space(r), source).Scan(&n)
		if err != nil {
			http.Error(w, "storage error", 500)
			return
		}
		if n != 1 {
			http.Error(w, "source unavailable", 404)
			return
		}
		if r.Method == http.MethodDelete {
			_, err = tx.Exec("DELETE FROM source_alert_rules WHERE space=? AND source=?", space(r), source)
		} else {
			_, err = tx.Exec("INSERT INTO source_alert_rules(space,source,enabled,threshold) VALUES(?,?,?,?) ON CONFLICT(space,source) DO UPDATE SET enabled=excluded.enabled,threshold=excluded.threshold", space(r), source, rule.Enabled, rule.Threshold)
		}
		if err != nil {
			http.Error(w, "storage error", 500)
			return
		}
		if changed {
			if err := rebaseAlerts(tx, space(r), source, oldThreshold, threshold, wasEnabled != enabled, destinations); err != nil {
				http.Error(w, "storage error", 500)
				return
			}
		}
		if tx.Commit() != nil {
			http.Error(w, "storage error", 500)
			return
		}
		// Configuration and its baseline commit together, without any delivery.
		rules, err := s.Store.SourceAlertRules(space(r))
		if err != nil {
			http.Error(w, "rules unavailable", 500)
			return
		}
		write(w, rules)
	}
	mux.HandleFunc("PUT /v1/source-alert-rules/{source}", update)
	mux.HandleFunc("DELETE /v1/source-alert-rules/{source}", update)
}
