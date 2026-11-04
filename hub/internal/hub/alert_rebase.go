package hub

import (
	"database/sql"
	"encoding/json"
	"math"
	"time"
)

// Resolve hashes before opening a transaction: Store uses a single connection.
func (s *Store) alertDestinationHashes(space string, c alertConfig) ([]string, error) {
	var hashes []string
	for _, d := range alertDestinations(c) {
		hash, err := s.secretHash("destination", space, d.kind, d.identity)
		if err != nil {
			return nil, err
		}
		hashes = append(hashes, hash)
	}
	return hashes, nil
}

// rebaseAlerts runs in the configuration transaction, under notifyMu. An empty
// source selects only inherited policies. Historical values establish a baseline,
// never freshness or delivery eligibility; notify still checks Store.Latest.
func rebaseAlerts(tx *sql.Tx, space, source string, oldThreshold, threshold float64, enabledChanged bool, destinations []string) error {
	rows, err := tx.Query(`SELECT m.source,m.metric,m.data FROM measurements m
WHERE m.space=? AND ((?<>'' AND m.source=?) OR (?='' AND NOT EXISTS
 (SELECT 1 FROM source_alert_rules r WHERE r.space=m.space AND r.source=m.source)))
AND m.id=(SELECT m2.id FROM measurements m2 WHERE m2.space=m.space AND m2.source=m.source
 AND m2.metric=m.metric ORDER BY m2.observed_at DESC,m2.id DESC LIMIT 1)`, space, source, source, source)
	if err != nil {
		return err
	}
	defer rows.Close()
	var baselines []Measurement
	for rows.Next() {
		var src, metric string
		var data []byte
		if err := rows.Scan(&src, &metric, &data); err != nil {
			return err
		}
		// Presence matters: JSON null or an absent used value is not a zero quota.
		var value struct {
			Used *float64 `json:"used"`
		}
		var m Measurement
		if json.Unmarshal(data, &value) != nil || value.Used == nil || json.Unmarshal(data, &m) != nil ||
			math.IsNaN(m.Used) || math.IsInf(m.Used, 0) || m.Used < 0 || m.Used > 100 ||
			m.Source != src || metricKey(m) != metric || m.Unit != "percent" || m.Kind != "subscription" ||
			m.WindowMinutes <= 0 || m.CollectedAt.IsZero() || m.CollectedAt.After(time.Now().Add(2*time.Minute)) {
			continue
		}
		baselines = append(baselines, m)
	}
	if err := rows.Err(); err != nil {
		return err
	}
	if err := rows.Close(); err != nil {
		return err
	}
	for _, m := range baselines {
		metric, high, exhausted := metricKey(m), m.Used >= threshold, m.Used == 100
		// Preserve send reservations, attempts and cycle anchors, including retired
		// destinations. Keep exhaustion latched while high; a known below-threshold
		// baseline rearms a later real rise, as in the Desktop rebase. No cooldown writes.
		crossed := (m.Used >= oldThreshold) != high
		if crossed || enabledChanged {
			// A threshold change that leaves the known value on the same side must
			// not acknowledge an uncertain send. Muting/unmuting also preserves such
			// pending deliveries; only a policy crossing makes them obsolete.
			if _, err := tx.Exec("UPDATE alerts SET high=?,exhausted=(? OR (? AND exhausted)) WHERE space=? AND metric=? AND (event='' OR ?)", high, exhausted, high, space, metric, crossed); err != nil {
				return err
			}
		}
		if enabledChanged && m.ResetsAt != nil {
			// A confirmed cycle already observed while muted is part of the new
			// baseline, not a backlog to announce on unmute. Never slide an anchor
			// for mere reset jitter, or alter an unresolved delivery's cycle.
			rows, err := tx.Query("SELECT destination,cycle FROM alerts WHERE space=? AND metric=? AND event=''", space, metric)
			if err != nil {
				return err
			}
			var advanced []string
			for rows.Next() {
				var destination, cycle string
				if err := rows.Scan(&destination, &cycle); err != nil {
					rows.Close()
					return err
				}
				if confirmedQuotaCycle(cycle, m) {
					advanced = append(advanced, destination)
				}
			}
			err = rows.Err()
			rows.Close()
			if err != nil {
				return err
			}
			for _, destination := range advanced {
				if _, err := tx.Exec("UPDATE alerts SET cycle=?,exhausted=? WHERE space=? AND metric=? AND destination=?", stamp(*m.ResetsAt), exhausted, space, metric, destination); err != nil {
					return err
				}
			}
		}
		cycle := ""
		if m.ResetsAt != nil {
			cycle = stamp(*m.ResetsAt)
		}
		for _, destination := range destinations {
			// A source first observed while muted may have no delivery state yet.
			if _, err := tx.Exec(`INSERT INTO alerts(space,metric,destination,high,exhausted,cycle,pending_until,event,attempts)
VALUES(?,?,?,?,?,?,'','',0) ON CONFLICT(space,metric,destination) DO NOTHING`, space, metric, destination, high, exhausted, cycle); err != nil {
				return err
			}
		}
	}
	return nil
}
