package hub

import (
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"database/sql"
	"encoding/hex"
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
	if version > 2 {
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
	if version < 2 {
		tx, e := db.Begin()
		if e != nil {
			db.Close()
			return nil, e
		}
		_, e = tx.Exec(`CREATE TABLE hub_meta (name TEXT PRIMARY KEY, value BLOB NOT NULL); CREATE TABLE identities (digest BLOB PRIMARY KEY, alias TEXT UNIQUE NOT NULL); CREATE TABLE notification_cooldowns (destination TEXT PRIMARY KEY, until_at TEXT NOT NULL); ALTER TABLE alerts ADD COLUMN cycle TEXT NOT NULL DEFAULT ''; ALTER TABLE alerts ADD COLUMN pending_until TEXT NOT NULL DEFAULT ''; ALTER TABLE alerts ADD COLUMN event TEXT NOT NULL DEFAULT ''; ALTER TABLE alerts ADD COLUMN attempts INTEGER NOT NULL DEFAULT 0; PRAGMA user_version=2;`)
		if e == nil {
			secret := make([]byte, 32)
			_, e = rand.Read(secret)
			if e == nil {
				_, e = tx.Exec("INSERT INTO hub_meta(name,value) VALUES('identity_key',?)", secret)
			}
		}
		if e != nil {
			tx.Rollback()
			db.Close()
			return nil, e
		}
		if e = tx.Commit(); e != nil {
			db.Close()
			return nil, e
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
		if m.Account == "" || problem != "" || time.Since(m.CollectedAt) > stale || (at != "" && at != stamp(m.CollectedAt)) {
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

// IdentityAlias binds a pseudonymous digest to a random public alias. The raw identity never reaches SQLite.
func (s *Store) IdentityAlias(identity string) (string, error) {
	var secret []byte
	if err := s.db.QueryRow("SELECT value FROM hub_meta WHERE name='identity_key'").Scan(&secret); err != nil {
		return "", err
	}
	h := hmac.New(sha256.New, secret)
	h.Write([]byte(identity))
	digest := h.Sum(nil)
	var alias string
	err := s.db.QueryRow("SELECT alias FROM identities WHERE digest=?", digest).Scan(&alias)
	if err == nil {
		return alias, nil
	}
	if !errors.Is(err, sql.ErrNoRows) {
		return "", err
	}
	raw := make([]byte, 16)
	if _, err = rand.Read(raw); err != nil {
		return "", err
	}
	alias = hex.EncodeToString(raw)
	_, err = s.db.Exec("INSERT INTO identities(digest,alias) VALUES(?,?)", digest, alias)
	return alias, err
}

type alertState struct {
	High                       bool
	Cycle, PendingUntil, Event string
	Attempts                   int
}

func (s *Store) AlertState(k, d string) (alertState, error) {
	var a alertState
	var high int
	err := s.db.QueryRow("SELECT high,cycle,pending_until,event,attempts FROM alerts WHERE key=? AND destination=?", k, d).Scan(&high, &a.Cycle, &a.PendingUntil, &a.Event, &a.Attempts)
	if errors.Is(err, sql.ErrNoRows) {
		return a, nil
	}
	a.High = high != 0
	return a, err
}
func (s *Store) SetAlert(k, d string, a alertState) error {
	_, err := s.db.Exec(`INSERT INTO alerts(key,destination,high,cycle,pending_until,event,attempts) VALUES(?,?,?,?,?,?,?) ON CONFLICT(key,destination) DO UPDATE SET high=excluded.high,cycle=excluded.cycle,pending_until=excluded.pending_until,event=excluded.event,attempts=excluded.attempts`, k, d, a.High, a.Cycle, a.PendingUntil, a.Event, a.Attempts)
	return err
}
func (s *Store) Cooldown(destination string) (time.Time, error) {
	var value string
	err := s.db.QueryRow("SELECT until_at FROM notification_cooldowns WHERE destination=?", destination).Scan(&value)
	if errors.Is(err, sql.ErrNoRows) {
		return time.Time{}, nil
	}
	if err != nil {
		return time.Time{}, err
	}
	return time.Parse(time.RFC3339Nano, value)
}
func (s *Store) SetCooldown(destination string, until time.Time) error {
	_, err := s.db.Exec("INSERT INTO notification_cooldowns(destination,until_at) VALUES(?,?) ON CONFLICT(destination) DO UPDATE SET until_at=excluded.until_at", destination, stamp(until))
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
