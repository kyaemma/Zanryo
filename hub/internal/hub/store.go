package hub

import (
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"database/sql"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"errors"
	_ "modernc.org/sqlite"
	"os"
	"strings"
	"time"
)

type Store struct{ db *sql.DB }

var ErrConflict = errors.New("source or observation conflicts with existing data")
var ErrUnauthorized = errors.New("invalid or revoked key")
var ErrLimit = errors.New("source limit reached")

func stamp(t time.Time) string { return t.UTC().Format("2006-01-02T15:04:05.000000000Z07:00") }
func randomHex(n int) (string, error) {
	b := make([]byte, n)
	if _, e := rand.Read(b); e != nil {
		return "", e
	}
	return hex.EncodeToString(b), nil
}
func OpenStore(path string) (*Store, error) {
	if path == "" || strings.HasPrefix(path, "file:") {
		return nil, errors.New("HUB_DB must be a plain file path")
	}
	if path != ":memory:" {
		f, e := os.OpenFile(path, os.O_RDWR|os.O_CREATE|os.O_EXCL, 0600)
		if e == nil {
			if e = f.Close(); e != nil {
				return nil, e
			}
		} else if !errors.Is(e, os.ErrExist) {
			return nil, e
		}
	}
	db, e := sql.Open("sqlite", path)
	if e != nil {
		return nil, e
	}
	db.SetMaxOpenConns(1)
	fail := func(err error) (*Store, error) { db.Close(); return nil, err }
	if _, e = db.Exec("PRAGMA busy_timeout=5000"); e != nil {
		return fail(e)
	}
	var version, app, tables int
	if e = db.QueryRow("PRAGMA user_version").Scan(&version); e != nil {
		return fail(e)
	}
	if e = db.QueryRow("PRAGMA application_id").Scan(&app); e != nil {
		return fail(e)
	}
	if e = db.QueryRow("SELECT count(*) FROM sqlite_master WHERE name NOT LIKE 'sqlite_%'").Scan(&tables); e != nil {
		return fail(e)
	}
	const appID = 1514234447
	if !((version == 0 && app == 0 && tables == 0) || ((version >= 3 && version <= 10) && app == appID)) {
		return fail(errors.New("incompatible database schema; stop the hub and manually reset its database after backup if desired"))
	}
	if _, e = db.Exec("PRAGMA journal_mode=WAL"); e != nil {
		return fail(e)
	}
	if _, e = db.Exec("PRAGMA foreign_keys=ON"); e != nil {
		return fail(e)
	}
	if version == 0 {
		tx, e := db.Begin()
		if e != nil {
			return fail(e)
		}
		_, e = tx.Exec(`CREATE TABLE meta (name TEXT PRIMARY KEY, value BLOB NOT NULL);
CREATE TABLE spaces (id TEXT PRIMARY KEY, digest BLOB UNIQUE NOT NULL, label TEXT NOT NULL, created_at TEXT NOT NULL, revoked INTEGER NOT NULL DEFAULT 0);
CREATE TABLE sources (space TEXT NOT NULL, id TEXT NOT NULL, label TEXT NOT NULL, provider TEXT NOT NULL, origin TEXT NOT NULL, last_observed TEXT NOT NULL DEFAULT '', last_event TEXT NOT NULL DEFAULT '', last_attempt TEXT NOT NULL DEFAULT '', error TEXT NOT NULL DEFAULT '', PRIMARY KEY(space,id), FOREIGN KEY(space) REFERENCES spaces(id));
CREATE TABLE events (space TEXT NOT NULL, source TEXT NOT NULL, event TEXT NOT NULL, digest BLOB NOT NULL, PRIMARY KEY(space,source,event), FOREIGN KEY(space,source) REFERENCES sources(space,id));
CREATE TABLE measurements (id INTEGER PRIMARY KEY, space TEXT NOT NULL, source TEXT NOT NULL, event TEXT NOT NULL, metric TEXT NOT NULL, observed_at TEXT NOT NULL, data TEXT NOT NULL, UNIQUE(space,source,event,metric), FOREIGN KEY(space,source,event) REFERENCES events(space,source,event));
CREATE INDEX measurements_latest ON measurements(space,source,metric,observed_at DESC,id DESC);
CREATE TABLE alerts (space TEXT NOT NULL, metric TEXT NOT NULL, destination TEXT NOT NULL, high INTEGER NOT NULL, cycle TEXT NOT NULL, pending_until TEXT NOT NULL, event TEXT NOT NULL, attempts INTEGER NOT NULL, PRIMARY KEY(space,metric,destination), FOREIGN KEY(space) REFERENCES spaces(id));
CREATE TABLE cooldowns (space TEXT NOT NULL, destination TEXT NOT NULL, until_at TEXT NOT NULL, rate_count INTEGER NOT NULL, PRIMARY KEY(space,destination), FOREIGN KEY(space) REFERENCES spaces(id));
PRAGMA application_id=1514234447; PRAGMA user_version=3;`)
		if e == nil {
			secret := make([]byte, 32)
			_, e = rand.Read(secret)
			if e == nil {
				_, e = tx.Exec("INSERT INTO meta(name,value) VALUES('identity_key',?)", secret)
			}
		}
		if e != nil {
			tx.Rollback()
			return fail(e)
		}
		if e = tx.Commit(); e != nil {
			return fail(e)
		}
		version = 3
	}
	if version == 3 {
		tx, err := db.Begin()
		if err != nil {
			return fail(err)
		}
		_, err = tx.Exec(`CREATE TABLE managed_codex (space TEXT NOT NULL, source TEXT NOT NULL, home_id TEXT NOT NULL UNIQUE, identity_alias TEXT NOT NULL DEFAULT '', PRIMARY KEY(space,source), FOREIGN KEY(space,source) REFERENCES sources(space,id)); PRAGMA user_version=4;`)
		if err != nil {
			tx.Rollback()
			return fail(err)
		}
		if err = tx.Commit(); err != nil {
			return fail(err)
		}
		version = 4
	}
	if version == 4 {
		tx, err := db.Begin()
		if err != nil {
			return fail(err)
		}
		_, err = tx.Exec(`CREATE TABLE alert_settings (space TEXT PRIMARY KEY, ciphertext BLOB NOT NULL, FOREIGN KEY(space) REFERENCES spaces(id)); PRAGMA user_version=5;`)
		if err != nil {
			tx.Rollback()
			return fail(err)
		}
		if err = tx.Commit(); err != nil {
			return fail(err)
		}
		version = 5
	}
	if version == 5 {
		tx, err := db.Begin()
		if err != nil {
			return fail(err)
		}
		_, err = tx.Exec(`CREATE TABLE alert_test_limits (space TEXT NOT NULL, channel TEXT NOT NULL, until_at TEXT NOT NULL, PRIMARY KEY(space,channel), FOREIGN KEY(space) REFERENCES spaces(id)); PRAGMA user_version=6;`)
		if err != nil {
			tx.Rollback()
			return fail(err)
		}
		if err = tx.Commit(); err != nil {
			return fail(err)
		}
		version = 6
	}
	if version == 6 {
		tx, err := db.Begin()
		if err != nil {
			return fail(err)
		}
		// Existing high=100 observations were already covered by the legacy high alert.
		// If history is unavailable, conservatively suppress a retroactive exhaustion.
		_, err = tx.Exec(`ALTER TABLE alerts ADD COLUMN exhausted INTEGER NOT NULL DEFAULT 0;
UPDATE alerts SET exhausted=1 WHERE high=1 AND COALESCE((SELECT json_extract(m.data,'$.used') FROM measurements m WHERE m.space=alerts.space AND m.metric=alerts.metric ORDER BY m.observed_at DESC,m.id DESC LIMIT 1),100)>=100;
PRAGMA user_version=7;`)
		if err != nil {
			tx.Rollback()
			return fail(err)
		}
		if err = tx.Commit(); err != nil {
			return fail(err)
		}
		version = 7
	}
	if version == 7 {
		tx, err := db.Begin()
		if err != nil {
			return fail(err)
		}
		_, err = tx.Exec(`CREATE TABLE source_alert_rules (space TEXT NOT NULL, source TEXT NOT NULL, enabled INTEGER NOT NULL, threshold REAL NOT NULL CHECK(threshold>0 AND threshold<=100), PRIMARY KEY(space,source), FOREIGN KEY(space,source) REFERENCES sources(space,id) ON DELETE CASCADE);
CREATE TABLE activity_spaces (space TEXT PRIMARY KEY, started_at TEXT NOT NULL, FOREIGN KEY(space) REFERENCES spaces(id));
CREATE TABLE activity_events (id INTEGER PRIMARY KEY, space TEXT NOT NULL, at TEXT NOT NULL, data TEXT NOT NULL, FOREIGN KEY(space) REFERENCES spaces(id));
CREATE INDEX activity_recent ON activity_events(space,at DESC,id DESC);
CREATE TABLE activity_failures (space TEXT NOT NULL, source TEXT NOT NULL, failed_at TEXT NOT NULL, PRIMARY KEY(space,source), FOREIGN KEY(space,source) REFERENCES sources(space,id) ON DELETE CASCADE);
PRAGMA user_version=8;`)
		if err != nil {
			tx.Rollback()
			return fail(err)
		}
		if err = tx.Commit(); err != nil {
			return fail(err)
		}
		version = 8
	}
	if version == 8 {
		tx, err := db.Begin()
		if err != nil {
			return fail(err)
		}
		_, err = tx.Exec(`CREATE TABLE managed_providers (space TEXT NOT NULL, source TEXT NOT NULL, home_id TEXT NOT NULL UNIQUE, identity_alias TEXT NOT NULL DEFAULT '', enabled INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(space,source), FOREIGN KEY(space,source) REFERENCES sources(space,id)); CREATE UNIQUE INDEX managed_provider_identity ON managed_providers(space,identity_alias) WHERE identity_alias<>''; PRAGMA user_version=9;`)
		if err != nil {
			tx.Rollback()
			return fail(err)
		}
		if err = tx.Commit(); err != nil {
			return fail(err)
		}
	}
	if version <= 9 {
		tx, err := db.Begin()
		if err != nil {
			return fail(err)
		}
		if _, err = tx.Exec(`CREATE TABLE managed_source_settings (space TEXT NOT NULL, source TEXT NOT NULL, enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)), interval_minutes INTEGER NOT NULL DEFAULT 0 CHECK(interval_minutes=0 OR interval_minutes BETWEEN 5 AND 1440), PRIMARY KEY(space,source), FOREIGN KEY(space,source) REFERENCES sources(space,id)); PRAGMA user_version=10;`); err != nil {
			tx.Rollback()
			return fail(err)
		}
		if err = tx.Commit(); err != nil {
			return fail(err)
		}
	}
	// Fail closed on malformed or partially initialized databases as well as old versions.
	for _, q := range []string{
		"SELECT space,source,enabled,interval_minutes FROM managed_source_settings LIMIT 0",
		"SELECT name,value FROM meta LIMIT 0", "SELECT id,digest,label,created_at,revoked FROM spaces LIMIT 0",
		"SELECT space,id,label,provider,origin,last_observed,last_event,last_attempt,error FROM sources LIMIT 0",
		"SELECT space,source,event,digest FROM events LIMIT 0", "SELECT id,space,source,event,metric,observed_at,data FROM measurements LIMIT 0",
		"SELECT space,metric,destination,high,cycle,pending_until,event,attempts,exhausted FROM alerts LIMIT 0", "SELECT space,destination,until_at,rate_count FROM cooldowns LIMIT 0",
		"SELECT space,source,home_id,identity_alias FROM managed_codex LIMIT 0",
		"SELECT space,source,home_id,identity_alias,enabled FROM managed_providers LIMIT 0",
		"SELECT space,ciphertext FROM alert_settings LIMIT 0",
		"SELECT space,channel,until_at FROM alert_test_limits LIMIT 0",
		"SELECT space,source,enabled,threshold FROM source_alert_rules LIMIT 0",
		"SELECT space,started_at FROM activity_spaces LIMIT 0",
		"SELECT id,space,at,data FROM activity_events LIMIT 0",
		"SELECT space,source,failed_at FROM activity_failures LIMIT 0",
	} {
		rows, err := db.Query(q)
		if err != nil {
			return fail(errors.New("incompatible database schema; stop the hub and manually reset its database after backup if desired"))
		}
		rows.Close()
	}
	return &Store{db}, nil
}
func (s *Store) Close() error { return s.db.Close() }

type KeyInfo struct {
	ID        string `json:"id"`
	Label     string `json:"label"`
	CreatedAt string `json:"created_at"`
	Revoked   bool   `json:"revoked"`
}

func (s *Store) CreateKey(label string) (KeyInfo, string, error) {
	if !validLabel(label) {
		return KeyInfo{}, "", errors.New("invalid label")
	}
	id, e := randomHex(16)
	if e != nil {
		return KeyInfo{}, "", e
	}
	raw := make([]byte, 32)
	if _, e = rand.Read(raw); e != nil {
		return KeyInfo{}, "", e
	}
	token := "zry_" + base64.RawURLEncoding.EncodeToString(raw)
	digest := sha256.Sum256([]byte(token))
	info := KeyInfo{ID: id, Label: label, CreatedAt: stamp(time.Now())}
	_, e = s.db.Exec("INSERT INTO spaces(id,digest,label,created_at) VALUES(?,?,?,?)", id, digest[:], label, info.CreatedAt)
	return info, token, e
}
func (s *Store) ListKeys() ([]KeyInfo, error) {
	rows, e := s.db.Query("SELECT id,label,created_at,revoked FROM spaces ORDER BY created_at,id")
	if e != nil {
		return nil, e
	}
	defer rows.Close()
	out := []KeyInfo{}
	for rows.Next() {
		var v KeyInfo
		if e = rows.Scan(&v.ID, &v.Label, &v.CreatedAt, &v.Revoked); e != nil {
			return nil, e
		}
		out = append(out, v)
	}
	return out, rows.Err()
}
func (s *Store) Revoke(id string) error {
	res, e := s.db.Exec("UPDATE spaces SET revoked=1 WHERE id=? AND revoked=0", id)
	if e != nil {
		return e
	}
	n, e := res.RowsAffected()
	if e != nil {
		return e
	}
	if n == 0 {
		return errors.New("key not found or already revoked")
	}
	return nil
}
func (s *Store) Active(id string) bool {
	var n int
	e := s.db.QueryRow("SELECT count(*) FROM spaces WHERE id=? AND revoked=0", id).Scan(&n)
	return e == nil && n == 1
}
func (s *Store) Authenticate(token string) (string, error) {
	if len(token) != 47 || token[:4] != "zry_" {
		return "", ErrUnauthorized
	}
	raw, e := base64.RawURLEncoding.DecodeString(token[4:])
	if e != nil || len(raw) != 32 || "zry_"+base64.RawURLEncoding.EncodeToString(raw) != token {
		return "", ErrUnauthorized
	}
	digest := sha256.Sum256([]byte(token))
	var id string
	var stored []byte
	e = s.db.QueryRow("SELECT id,digest FROM spaces WHERE digest=? AND revoked=0", digest[:]).Scan(&id, &stored)
	if e != nil || subtle.ConstantTimeCompare(digest[:], stored) != 1 {
		return "", ErrUnauthorized
	}
	return id, nil
}
func (s *Store) secretHash(parts ...string) (string, error) {
	var secret []byte
	if e := s.db.QueryRow("SELECT value FROM meta WHERE name='identity_key'").Scan(&secret); e != nil {
		return "", e
	}
	h := hmac.New(sha256.New, secret)
	b, _ := json.Marshal(parts)
	h.Write(b)
	return hex.EncodeToString(h.Sum(nil)), nil
}
func (s *Store) IdentityAlias(space, identity string) (string, error) {
	h, e := s.secretHash("identity", space, identity)
	if e != nil {
		return "", e
	}
	return h[:32], nil
}

type Source struct {
	Enabled      *bool  `json:"enabled,omitempty"`
	ID           string `json:"id"`
	Label        string `json:"label"`
	Provider     string `json:"provider"`
	Origin       string `json:"origin"`
	LastObserved string `json:"last_observed,omitempty"`
	LastAttempt  string `json:"last_attempt,omitempty"`
	Error        string `json:"error,omitempty"`
}

func (s *Store) Sources(space string) ([]Source, error) {
	rows, e := s.db.Query("SELECT src.id,src.label,src.provider,src.origin,src.last_observed,src.last_attempt,src.error,cfg.enabled FROM sources src LEFT JOIN managed_source_settings cfg ON cfg.space=src.space AND cfg.source=src.id WHERE src.space=? ORDER BY src.id", space)
	if e != nil {
		return nil, e
	}
	defer rows.Close()
	out := []Source{}
	for rows.Next() {
		var x Source
		if e = rows.Scan(&x.ID, &x.Label, &x.Provider, &x.Origin, &x.LastObserved, &x.LastAttempt, &x.Error, &x.Enabled); e != nil {
			return nil, e
		}
		out = append(out, x)
	}
	return out, rows.Err()
}
func metricKey(m Measurement) string {
	b, _ := json.Marshal([]string{m.Source, m.Account, m.Kind, m.Bucket, m.Window})
	return string(b)
}

// SaveObservation performs isolation, immutable event deduplication, and source admission in one transaction.
func (s *Store) SaveObservation(space, source, label, provider, origin, event string, at time.Time, ms []Measurement, digest []byte, retention time.Duration, policies ...activityPolicy) (bool, bool, error) {
	tx, e := s.db.Begin()
	if e != nil {
		return false, false, e
	}
	defer tx.Rollback()
	var active int
	if e = tx.QueryRow("SELECT count(*) FROM spaces WHERE id=? AND revoked=0", space).Scan(&active); e != nil {
		return false, false, e
	}
	if active != 1 {
		return false, false, ErrUnauthorized
	}
	var existing []byte
	e = tx.QueryRow("SELECT digest FROM events WHERE space=? AND source=? AND event=?", space, source, event).Scan(&existing)
	if e == nil {
		if subtle.ConstantTimeCompare(existing, digest) != 1 {
			return false, false, ErrConflict
		}
		return false, false, tx.Commit()
	}
	if !errors.Is(e, sql.ErrNoRows) {
		return false, false, e
	}
	var p, o, last string
	e = tx.QueryRow("SELECT provider,origin,last_observed FROM sources WHERE space=? AND id=?", space, source).Scan(&p, &o, &last)
	if e == nil && (p != provider || o != origin) {
		return false, false, ErrConflict
	}
	if e != nil && !errors.Is(e, sql.ErrNoRows) {
		return false, false, e
	}
	if errors.Is(e, sql.ErrNoRows) {
		_, e = tx.Exec("INSERT INTO sources(space,id,label,provider,origin) VALUES(?,?,?,?,?)", space, source, label, provider, origin)
		if e != nil {
			return false, false, e
		}
	}
	_, e = tx.Exec("INSERT INTO events(space,source,event,digest) VALUES(?,?,?,?)", space, source, event, digest)
	if e != nil {
		return false, false, e
	}
	for _, m := range ms {
		b, e := json.Marshal(m)
		if e != nil {
			return false, false, e
		}
		_, e = tx.Exec("INSERT INTO measurements(space,source,event,metric,observed_at,data) VALUES(?,?,?,?,?,?)", space, source, event, metricKey(m), stamp(m.CollectedAt), string(b))
		if e != nil {
			return false, false, e
		}
	}
	latest := last == "" || !at.Before(mustTime(last))
	if latest {
		policy := activityPolicy{80, 30 * time.Minute}
		if len(policies) > 0 {
			policy = policies[0]
		}
		if e = recordActivity(tx, space, source, at, ms, policy); e != nil {
			return false, false, e
		}
		_, e = tx.Exec("UPDATE sources SET label=?,last_observed=?,last_event=?,last_attempt=?,error='' WHERE space=? AND id=?", label, stamp(at), event, stamp(time.Now()), space, source)
		if e != nil {
			return false, false, e
		}
	}
	// Retain the latest point per metric; event receipts stay for idempotency.
	_, e = tx.Exec(`DELETE FROM measurements WHERE space=? AND observed_at<? AND id NOT IN (SELECT m2.id FROM measurements m2 WHERE m2.space=? AND m2.id=(SELECT m3.id FROM measurements m3 WHERE m3.space=m2.space AND m3.source=m2.source AND m3.metric=m2.metric ORDER BY m3.observed_at DESC,m3.id DESC LIMIT 1))`, space, stamp(time.Now().Add(-retention)), space)
	if e != nil {
		return false, false, e
	}
	return true, latest, tx.Commit()
}
func mustTime(s string) time.Time { t, _ := time.Parse(time.RFC3339Nano, s); return t }

// lastWindows lists the windows of a source's latest observation ("bucket/window", sorted),
// or nothing when unknown: only used to log changes.
func (s *Store) lastWindows(space, source string) []string {
	rows, err := s.db.Query("SELECT m.data FROM measurements m JOIN sources s ON s.space=m.space AND s.id=m.source AND s.last_event=m.event WHERE m.space=? AND m.source=?", space, source)
	if err != nil {
		return nil
	}
	defer rows.Close()
	var ms []Measurement
	for rows.Next() {
		var data string
		var m Measurement
		if rows.Scan(&data) != nil || json.Unmarshal([]byte(data), &m) != nil {
			return nil
		}
		ms = append(ms, m)
	}
	if rows.Err() != nil {
		return nil
	}
	return windowNames(ms)
}
func (s *Store) Failure(space, source, label, provider, origin, problem string) error {
	return s.failure(space, source, label, provider, origin, problem, false)
}

func (s *Store) failure(space, source, label, provider, origin, problem string, existing bool) error {
	if !s.Active(space) {
		return ErrUnauthorized
	}
	tx, e := s.db.Begin()
	if e != nil {
		return e
	}
	defer tx.Rollback()
	// Managed collection can finish after deletion. Only legacy collectors may
	// create a source while reporting failure; managed paths must not resurrect it.
	if existing {
		var present int
		if e = tx.QueryRow("SELECT 1 FROM sources WHERE space=? AND id=? AND provider=? AND origin=?", space, source, provider, origin).Scan(&present); e != nil {
			return e
		}
	}
	now := time.Now()
	res, e := tx.Exec(`INSERT INTO sources(space,id,label,provider,origin,last_attempt,error) VALUES(?,?,?,?,?,?,?) ON CONFLICT(space,id) DO UPDATE SET last_attempt=excluded.last_attempt,error=excluded.error WHERE sources.provider=excluded.provider AND sources.origin=excluded.origin`, space, source, label, provider, origin, stamp(now), problem)
	if e != nil {
		return e
	}
	n, e := res.RowsAffected()
	if e != nil {
		return e
	}
	if n != 1 {
		return ErrConflict
	}
	if e = activityStart(tx, space); e != nil {
		return e
	}
	res, e = tx.Exec("INSERT INTO activity_failures(space,source,failed_at) VALUES(?,?,?) ON CONFLICT(space,source) DO NOTHING", space, source, stamp(now))
	if e != nil {
		return e
	}
	n, e = res.RowsAffected()
	if e != nil {
		return e
	}
	if n == 1 {
		if e = appendActivity(tx, space, activityEvent{SourceID: source, At: now, Kind: "collection_failed"}); e != nil {
			return e
		}
	}
	if e = pruneActivity(tx, space); e != nil {
		return e
	}
	return tx.Commit()
}

type Status struct {
	Measurement
	Status      string `json:"status"`
	Error       string `json:"error,omitempty"`
	LastAttempt string `json:"last_attempt,omitempty"`
}

func (s *Store) Latest(space, source string, stale time.Duration) ([]Status, error) {
	rows, e := s.db.Query(`SELECT m.data,s.origin,s.last_observed,s.last_attempt,s.error,m.event,s.last_event,COALESCE(cfg.interval_minutes,0),COALESCE(cfg.enabled,1) FROM measurements m JOIN sources s ON s.space=m.space AND s.id=m.source LEFT JOIN managed_source_settings cfg ON cfg.space=s.space AND cfg.source=s.id WHERE m.space=? AND (?='' OR m.source=?) AND m.id=(SELECT m2.id FROM measurements m2 WHERE m2.space=m.space AND m2.source=m.source AND m2.metric=m.metric ORDER BY m2.observed_at DESC,m2.id DESC LIMIT 1) ORDER BY m.source,m.metric`, space, source, source)
	if e != nil {
		return nil, e
	}
	defer rows.Close()
	out := []Status{}
	// The Hub reads its own sources whole: a window missing from its latest successful read
	// of the same account is no longer offered by the provider, not a late one. Showing it
	// would keep the source stale for good, even after a failed read. Windows of another
	// account (identity switch) and of pushed sources (which may send part of their windows)
	// stay, marked stale.
	var gone []int
	read := map[string]bool{}
	for rows.Next() {
		var data, origin, last, at, problem, event, lastEvent string
		var interval int
		var enabled bool
		if e = rows.Scan(&data, &origin, &last, &at, &problem, &event, &lastEvent, &interval, &enabled); e != nil {
			return nil, e
		}
		var m Measurement
		if e = json.Unmarshal([]byte(data), &m); e != nil {
			return nil, e
		}
		if origin == "hub" && event != lastEvent {
			gone = append(gone, len(out))
		} else if origin == "hub" {
			read[m.Source+"\x00"+m.Account] = true
		}
		status := "ok"
		// A reset just passed is read again by the Hub within a minute: the old
		// value only turns stale if that new read has not come back in time.
		freshFor := stale
		if interval > 0 {
			freshFor = 2 * time.Duration(interval) * time.Minute
		}
		if !enabled || problem != "" || event != lastEvent || time.Since(m.CollectedAt) > freshFor || !m.CollectedAt.Equal(mustTime(last)) || resetStale(m) {
			status = "stale"
		}
		out = append(out, Status{m, status, problem, at})
	}
	if e = rows.Err(); e != nil || len(gone) == 0 {
		return out, e
	}
	kept := out[:0]
	for i, j := 0, 0; i < len(out); i++ {
		if j < len(gone) && gone[j] == i {
			j++
			if read[out[i].Source+"\x00"+out[i].Account] {
				continue
			}
		}
		kept = append(kept, out[i])
	}
	return kept, nil
}

// A window whose reset passed before its read is unreliable at once; one whose
// reset passed after its read waits staleGrace for the Hub to read it again.
func resetStale(m Measurement) bool {
	if m.ResetsAt == nil || time.Now().Before(*m.ResetsAt) {
		return false
	}
	return !m.CollectedAt.Before(*m.ResetsAt) || time.Since(*m.ResetsAt) >= staleGrace
}

func (s *Store) History(space, source string, limit int) ([]json.RawMessage, error) {
	rows, e := s.db.Query("SELECT data FROM measurements WHERE space=? AND (?='' OR source=?) ORDER BY observed_at DESC,id DESC LIMIT ?", space, source, source, limit)
	if e != nil {
		return nil, e
	}
	defer rows.Close()
	out := []json.RawMessage{}
	for rows.Next() {
		var data string
		if e = rows.Scan(&data); e != nil {
			return nil, e
		}
		out = append(out, json.RawMessage(data))
	}
	return out, rows.Err()
}

type alertState struct {
	High                       bool
	Exhausted                  bool
	Cycle, PendingUntil, Event string
	Attempts                   int
}

func (s *Store) AlertState(space, k, d string) (alertState, error) {
	var a alertState
	e := s.db.QueryRow("SELECT high,cycle,pending_until,event,attempts,exhausted FROM alerts WHERE space=? AND metric=? AND destination=?", space, k, d).Scan(&a.High, &a.Cycle, &a.PendingUntil, &a.Event, &a.Attempts, &a.Exhausted)
	if errors.Is(e, sql.ErrNoRows) {
		return a, nil
	}
	return a, e
}
func (s *Store) SetAlert(space, k, d string, a alertState) error {
	_, e := s.db.Exec(`INSERT INTO alerts(space,metric,destination,high,cycle,pending_until,event,attempts,exhausted) VALUES(?,?,?,?,?,?,?,?,?) ON CONFLICT(space,metric,destination) DO UPDATE SET high=excluded.high,cycle=excluded.cycle,pending_until=excluded.pending_until,event=excluded.event,attempts=excluded.attempts,exhausted=excluded.exhausted`, space, k, d, a.High, a.Cycle, a.PendingUntil, a.Event, a.Attempts, a.Exhausted)
	return e
}
func (s *Store) Cooldown(space, d string) (time.Time, int, error) {
	var at string
	var count int
	e := s.db.QueryRow("SELECT until_at,rate_count FROM cooldowns WHERE space=? AND destination=?", space, d).Scan(&at, &count)
	if errors.Is(e, sql.ErrNoRows) {
		return time.Time{}, 0, nil
	}
	if e != nil {
		return time.Time{}, 0, e
	}
	t, e := time.Parse(time.RFC3339Nano, at)
	return t, count, e
}
func (s *Store) SetCooldown(space, d string, until time.Time, count int) error {
	_, e := s.db.Exec(`INSERT INTO cooldowns(space,destination,until_at,rate_count) VALUES(?,?,?,?) ON CONFLICT(space,destination) DO UPDATE SET until_at=excluded.until_at,rate_count=excluded.rate_count`, space, d, stamp(until), count)
	return e
}
