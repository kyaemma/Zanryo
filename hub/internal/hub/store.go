package hub

import (
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	_ "modernc.org/sqlite"
	"time"
)

type Store struct{ db *sql.DB }

func OpenStore(path string) (*Store, error) {
	db, err := sql.Open("sqlite", path)
	if err != nil {
		return nil, err
	}
	db.SetMaxOpenConns(1)
	for _, q := range []string{"PRAGMA busy_timeout=5000", "PRAGMA journal_mode=WAL", "PRAGMA foreign_keys=ON"} {
		if _, err = db.Exec(q); err != nil {
			db.Close()
			return nil, err
		}
	}
	var version int
	if err = db.QueryRow("PRAGMA user_version").Scan(&version); err != nil {
		db.Close()
		return nil, err
	}
	if version > 1 {
		db.Close()
		return nil, errors.New("database schema newer than this hub")
	}
	if version == 0 {
		_, err = db.Exec(`BEGIN; CREATE TABLE measurements (id INTEGER PRIMARY KEY, key TEXT NOT NULL, collected_at TEXT NOT NULL, data TEXT NOT NULL, UNIQUE(key,collected_at)); CREATE INDEX history_key ON measurements(key,id DESC); CREATE TABLE attempts (source TEXT PRIMARY KEY, at TEXT NOT NULL, error TEXT NOT NULL); CREATE TABLE alerts (key TEXT NOT NULL, destination TEXT NOT NULL, high INTEGER NOT NULL, PRIMARY KEY(key,destination)); PRAGMA user_version=1; COMMIT;`)
		if err != nil {
			db.Close()
			return nil, err
		}
	}
	return &Store{db}, nil
}
func (s *Store) Close() error  { return s.db.Close() }
func stamp(t time.Time) string { return t.UTC().Format(time.RFC3339Nano) }
func (s *Store) Save(ms []Measurement, at time.Time, problem string, retention time.Duration) error {
	tx, err := s.db.Begin()
	if err != nil {
		return err
	}
	defer tx.Rollback()
	for _, m := range ms {
		b, e := json.Marshal(m)
		if e != nil {
			return e
		}
		if _, e = tx.Exec("INSERT OR IGNORE INTO measurements(key,collected_at,data) VALUES(?,?,?)", key(m), stamp(m.CollectedAt), string(b)); e != nil {
			return e
		}
	}
	if _, err = tx.Exec("INSERT INTO attempts(source,at,error) VALUES('codex-app-server',?,?) ON CONFLICT(source) DO UPDATE SET at=excluded.at,error=excluded.error", stamp(at), problem); err != nil {
		return err
	}
	// Always retain the latest valid observation for each window.
	_, err = tx.Exec("DELETE FROM measurements WHERE collected_at < ? AND id NOT IN (SELECT MAX(id) FROM measurements GROUP BY key)", stamp(at.Add(-retention)))
	if err != nil {
		return err
	}
	return tx.Commit()
}

type Status struct {
	Measurement
	Status      string `json:"status"`
	Error       string `json:"error,omitempty"`
	LastAttempt string `json:"last_attempt,omitempty"`
}

func (s *Store) Latest(stale time.Duration) ([]Status, error) {
	rows, err := s.db.Query(`SELECT m.data, COALESCE(a.at,''), COALESCE(a.error,'') FROM measurements m LEFT JOIN attempts a ON a.source='codex-app-server' WHERE m.id IN (SELECT MAX(id) FROM measurements GROUP BY key) ORDER BY m.key`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	result := []Status{}
	for rows.Next() {
		var data, at, problem string
		if err = rows.Scan(&data, &at, &problem); err != nil {
			return nil, err
		}
		var m Measurement
		if err = json.Unmarshal([]byte(data), &m); err != nil {
			return nil, err
		}
		status := "ok"
		if problem != "" || time.Since(m.CollectedAt) > stale || (at != "" && at != stamp(m.CollectedAt)) {
			status = "stale"
		}
		result = append(result, Status{m, status, problem, at})
	}
	return result, rows.Err()
}
func (s *Store) History(limit int, before int64) ([]json.RawMessage, error) {
	q := "SELECT data FROM measurements"
	args := []any{}
	if before > 0 {
		q += " WHERE id < ?"
		args = append(args, before)
	}
	q += " ORDER BY id DESC LIMIT ?"
	args = append(args, limit)
	rows, err := s.db.Query(q, args...)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	out := []json.RawMessage{}
	for rows.Next() {
		var data string
		if err = rows.Scan(&data); err != nil {
			return nil, err
		}
		out = append(out, json.RawMessage(data))
	}
	return out, rows.Err()
}
func (s *Store) AlertState(k, d string) (bool, error) {
	var high int
	err := s.db.QueryRow("SELECT high FROM alerts WHERE key=? AND destination=?", k, d).Scan(&high)
	if errors.Is(err, sql.ErrNoRows) {
		return false, nil
	}
	return high != 0, err
}
func (s *Store) SetAlert(k, d string, high bool) error {
	_, err := s.db.Exec("INSERT INTO alerts(key,destination,high) VALUES(?,?,?) ON CONFLICT(key,destination) DO UPDATE SET high=excluded.high", k, d, high)
	return err
}
func (s *Store) Diagnostic() (map[string]string, error) {
	var at, problem string
	err := s.db.QueryRow("SELECT at,error FROM attempts WHERE source='codex-app-server'").Scan(&at, &problem)
	if errors.Is(err, sql.ErrNoRows) {
		return map[string]string{}, nil
	}
	if err != nil {
		return nil, fmt.Errorf("read diagnostic: %w", err)
	}
	return map[string]string{"last_attempt": at, "error": problem}, nil
}
