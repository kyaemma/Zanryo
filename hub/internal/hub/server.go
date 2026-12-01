package hub

import (
	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"math"
	"math/rand/v2"
	"net"
	"net/http"
	"os"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"time"
	"unicode"
)

type Config struct {
	ProviderToolsDir                                                                                               string
	ProviderDataDir, AntigravityBinary, GrokBinary                                                                 string
	Listen, DB, CodexBinary, CodexSpace, CodexSource, CodexLabel, AlertSpace, Discord, TelegramToken, TelegramChat string
	CodexSocket                                                                                                    string
	CodexHelperUID                                                                                                 int
	CodexDataDir                                                                                                   string
	AlertNode, AlertRenderer                                                                                       string
	AlertKeyFile                                                                                                   string
	ClaudeBinary, ClaudeSpace, ClaudeSource, ClaudeLabel, ClaudeConfigDir                                          string
	ClaudeEnabled                                                                                                  bool
	Enabled                                                                                                        bool
	Interval, Timeout, Retention                                                                                   time.Duration
	Threshold                                                                                                      float64
}

func env(k, d string) string {
	if v := os.Getenv(k); v != "" {
		return v
	}
	return d
}
func duration(k string, d time.Duration) (time.Duration, error) {
	v := os.Getenv(k)
	if v == "" {
		return d, nil
	}
	x, e := time.ParseDuration(v)
	if e != nil {
		return 0, fmt.Errorf("invalid %s", k)
	}
	return x, nil
}
func validID(s string) bool {
	if len(s) < 1 || len(s) > 64 {
		return false
	}
	for _, r := range s {
		if !((r >= 'a' && r <= 'z') || (r >= 'A' && r <= 'Z') || (r >= '0' && r <= '9') || strings.ContainsRune("._-", r)) {
			return false
		}
	}
	return true
}
func validLabel(s string) bool {
	if len(s) < 1 || len(s) > 120 || strings.TrimSpace(s) != s {
		return false
	}
	for _, r := range s {
		if unicode.IsControl(r) {
			return false
		}
	}
	return true
}
func ConfigFromEnv() (Config, error) {
	c := Config{Listen: env("HUB_LISTEN", "127.0.0.1:7007"), DB: env("HUB_DB", "./zanryo.db"), CodexBinary: env("HUB_CODEX_BINARY", "codex"), CodexSpace: os.Getenv("HUB_CODEX_SPACE"), CodexSource: env("HUB_CODEX_SOURCE", "local-codex"), CodexLabel: env("HUB_CODEX_LABEL", "Codex local"), AlertSpace: os.Getenv("HUB_ALERT_SPACE"), Discord: os.Getenv("HUB_DISCORD_WEBHOOK"), TelegramToken: os.Getenv("HUB_TELEGRAM_TOKEN"), TelegramChat: os.Getenv("HUB_TELEGRAM_CHAT"), Interval: 15 * time.Minute, Timeout: 20 * time.Second, Retention: 90 * 24 * time.Hour, Threshold: 80}
	c.CodexDataDir = env("HUB_CODEX_DATA_DIR", c.DB+".codex")
	c.CodexSocket = os.Getenv("HUB_CODEX_HELPER_SOCKET")
	if c.CodexSocket != "" {
		uid, err := strconv.Atoi(os.Getenv("HUB_CODEX_HELPER_UID"))
		if err != nil || uid < 1 || uid == os.Geteuid() || !strings.HasPrefix(c.CodexSocket, "/") {
			return c, errors.New("invalid Codex helper socket or UID")
		}
		c.CodexHelperUID = uid
		if !c.Enabled && os.Getenv("HUB_CODEX_ENABLED") != "true" {
			return c, errors.New("Codex helper requires HUB_CODEX_ENABLED=true")
		}
	}
	c.AlertNode = env("HUB_ALERT_NODE", "node")
	c.AlertRenderer = os.Getenv("HUB_ALERT_RENDERER")
	c.AlertKeyFile = env("HUB_ALERT_KEY_FILE", c.DB+".alerts.key")
	c.ProviderDataDir = env("HUB_PROVIDER_DATA_DIR", c.DB+".providers")
	c.ProviderToolsDir = env("HUB_PROVIDER_TOOLS_DIR", c.DB+".tools")
	c.AntigravityBinary = env("HUB_ANTIGRAVITY_BINARY", "agy")
	c.GrokBinary = env("HUB_GROK_BINARY", "grok")
	c.ClaudeBinary = env("HUB_CLAUDE_BINARY", "claude")
	c.ClaudeSpace = os.Getenv("HUB_CLAUDE_SPACE")
	c.ClaudeSource = env("HUB_CLAUDE_SOURCE", "local-claude")
	c.ClaudeLabel = env("HUB_CLAUDE_LABEL", "Claude local")
	c.ClaudeConfigDir = os.Getenv("HUB_CLAUDE_CONFIG_DIR")
	switch os.Getenv("HUB_CLAUDE_ENABLED") {
	case "", "false":
	case "true":
		c.ClaudeEnabled = true
	default:
		return c, errors.New("HUB_CLAUDE_ENABLED must be true or false")
	}
	if c.ClaudeEnabled && (!validID(c.ClaudeSpace) || !validID(c.ClaudeSource) || !validLabel(c.ClaudeLabel) || c.ClaudeConfigDir == "") {
		return c, errors.New("invalid Claude configuration")
	}
	if os.Getenv("HUB_TOKEN") != "" {
		return c, errors.New("HUB_TOKEN is obsolete; create a private access key with key create")
	}
	var e error
	if c.Interval, e = duration("HUB_INTERVAL", c.Interval); e != nil {
		return c, e
	}
	if c.Timeout, e = duration("HUB_TIMEOUT", c.Timeout); e != nil {
		return c, e
	}
	if c.Retention, e = duration("HUB_RETENTION", c.Retention); e != nil {
		return c, e
	}
	if v := os.Getenv("HUB_THRESHOLD"); v != "" {
		c.Threshold, e = strconv.ParseFloat(v, 64)
		if e != nil || math.IsNaN(c.Threshold) || math.IsInf(c.Threshold, 0) || c.Threshold <= 0 || c.Threshold > 100 {
			return c, errors.New("HUB_THRESHOLD must be in (0,100]")
		}
	}
	switch os.Getenv("HUB_CODEX_ENABLED") {
	case "", "false":
	case "true":
		c.Enabled = true
	default:
		return c, errors.New("HUB_CODEX_ENABLED must be true or false")
	}
	if c.Interval < 5*time.Minute || c.Interval > 24*time.Hour || c.Timeout < time.Second || c.Timeout > time.Minute || c.Retention < 24*time.Hour || c.Retention > 3650*24*time.Hour {
		return c, errors.New("interval 5m..24h, timeout 1s..1m and retention 24h..87600h required")
	}
	_, port, e := net.SplitHostPort(c.Listen)
	if e != nil {
		return c, errors.New("invalid HUB_LISTEN")
	}
	n, e := strconv.Atoi(port)
	if e != nil || n < 1 || n > 65535 {
		return c, errors.New("HUB_LISTEN requires a port in 1..65535")
	}
	if !validID(c.CodexSource) || !validLabel(c.CodexLabel) {
		return c, errors.New("invalid Codex source or label")
	}
	if c.Enabled && !validID(c.CodexSpace) {
		return c, errors.New("HUB_CODEX_SPACE must identify an active key")
	}
	if c.Discord != "" && !validDiscord(c.Discord) {
		return c, errors.New("invalid Discord webhook URL")
	}
	if (c.TelegramToken != "" || c.TelegramChat != "") && !validTelegram(c.TelegramToken, c.TelegramChat) {
		return c, errors.New("invalid Telegram configuration")
	}
	if (c.Discord != "" || c.TelegramToken != "") && !validID(c.AlertSpace) {
		return c, errors.New("HUB_ALERT_SPACE must identify the one space receiving notifications")
	}
	return c, nil
}

type Service struct {
	provision                     provisionState
	providerLoginMu               sync.Mutex
	providerLogins                map[string]*providerLoginAttempt
	providerLoginStarts           map[string][]time.Time
	providerLoginWG               sync.WaitGroup
	providerLoginClosed           bool
	C                             Config
	Store                         *Store
	Client                        *http.Client
	RenderAlert                   func(context.Context, []byte) ([]byte, error)
	Collect                       func(context.Context, string) (Observation, error)
	verified                      atomic.Bool
	notifyMu                      sync.Mutex
	providerIdentityMu            sync.Mutex
	managedMu                     sync.RWMutex
	managedVerified               map[string]bool
	managedPolled                 map[string]bool
	managedUnverified             map[string]time.Time
	managedTried                  map[string]time.Time
	collectLog                    collectionLog
	started                       time.Time
	deviceMu                      sync.Mutex
	devices                       map[string]*deviceAttempt
	deviceStarts                  map[string][]time.Time
	deviceClosed                  bool
	deviceWG                      sync.WaitGroup
	deviceTTL, deviceStartTimeout time.Duration
}

func (s *Service) setManagedVerified(space, id string, verified bool) {
	s.managedMu.Lock()
	defer s.managedMu.Unlock()
	if s.managedVerified == nil {
		s.managedVerified = make(map[string]bool)
		s.managedUnverified = make(map[string]time.Time)
		s.managedTried = make(map[string]time.Time)
	}
	key := space + "/" + id
	s.managedVerified[key] = verified
	if verified {
		delete(s.managedUnverified, key)
		return
	}
	// A read starts or fails: keep the time it first stopped being verified.
	s.managedTried[key] = time.Now()
	if _, ok := s.managedUnverified[key]; !ok {
		s.managedUnverified[key] = time.Now()
	}
}
func (s *Service) isVerified(space, id string) bool {
	if s.C.Enabled && space == s.C.CodexSpace && id == s.C.CodexSource && !s.Store.IsManaged(space, id) {
		return s.verified.Load()
	}
	s.managedMu.RLock()
	defer s.managedMu.RUnlock()
	return s.managedVerified[space+"/"+id]
}

type contextKey struct{}

func (s *Service) Handler() http.Handler {
	mux := http.NewServeMux()
	s.providerRoutes(mux)
	s.provisionRoutes(mux)
	s.providerLoginRoutes(mux)
	s.managementRoutes(mux)
	s.sourceDeleteRoutes(mux)
	write := func(w http.ResponseWriter, v any) {
		w.Header().Set("Content-Type", "application/json")
		w.Header().Set("Cache-Control", "no-store")
		_ = json.NewEncoder(w).Encode(v)
	}
	space := func(r *http.Request) string { return r.Context().Value(contextKey{}).(string) }
	mux.HandleFunc("GET /health", func(w http.ResponseWriter, r *http.Request) {
		if s.Store.db.PingContext(r.Context()) != nil {
			http.Error(w, "database unavailable", 503)
			return
		}
		write(w, map[string]string{"status": "ok"})
	})
	sources := func(w http.ResponseWriter, r *http.Request) {
		v, e := s.Store.Sources(space(r))
		if e != nil {
			http.Error(w, "storage error", 500)
			return
		}
		w.Header().Set("Zanryo-Observation-Unknown-Duration", "1")
		write(w, v)
	}
	mux.HandleFunc("GET /v1/sources", sources)
	mux.HandleFunc("GET /v1/providers", sources)
	s.deviceRoutes(mux, space, write)
	s.alertRoutes(mux, space, write)
	s.sourceRuleRoutes(mux, space, write)
	s.activityRoutes(mux, space, write)
	mux.HandleFunc("GET /v1/latest", func(w http.ResponseWriter, r *http.Request) {
		filter := r.URL.Query().Get("source")
		if filter != "" && !validID(filter) {
			http.Error(w, "invalid source", 400)
			return
		}
		v, e := s.Store.Latest(space(r), filter, 2*s.C.Interval)
		if e != nil {
			http.Error(w, "storage error", 500)
			return
		}
		for i := range v {
			if v[i].Origin == "hub" && !s.isVerified(space(r), v[i].Source) && !s.inGrace(space(r), v[i].Source) {
				v[i].Status = "stale"
			}
		}
		write(w, v)
	})
	mux.HandleFunc("GET /v1/history", func(w http.ResponseWriter, r *http.Request) {
		n := 100
		if x := r.URL.Query().Get("limit"); x != "" {
			var e error
			n, e = strconv.Atoi(x)
			if e != nil || n < 1 || n > 500 {
				http.Error(w, "limit must be 1..500", 400)
				return
			}
		}
		filter := r.URL.Query().Get("source")
		if filter != "" && !validID(filter) {
			http.Error(w, "invalid source", 400)
			return
		}
		v, e := s.Store.History(space(r), filter, n)
		if e != nil {
			http.Error(w, "storage error", 500)
			return
		}
		write(w, v)
	})
	mux.HandleFunc("POST /v1/observations", func(w http.ResponseWriter, r *http.Request) {
		r.Body = http.MaxBytesReader(w, r.Body, 64<<10)
		dec := json.NewDecoder(r.Body)
		dec.DisallowUnknownFields()
		var input InputObservation
		if e := dec.Decode(&input); e != nil {
			http.Error(w, "invalid observation", 400)
			return
		}
		var extra any
		if e := dec.Decode(&extra); e != io.EOF {
			http.Error(w, "invalid observation", 400)
			return
		}
		ms, e := input.Measurements(time.Now())
		if e != nil {
			http.Error(w, "invalid observation", 400)
			return
		}
		data, _ := json.Marshal(input)
		hash := sha256.Sum256(data)
		created, latest, e := s.Store.SaveObservation(space(r), input.SourceID, input.Label, input.Provider, "client", input.ID, input.ObservedAt, ms, hash[:], s.C.Retention, s.activityPolicy(space(r)))
		if errors.Is(e, ErrConflict) {
			http.Error(w, "source or observation conflict", 409)
			return
		}
		if errors.Is(e, ErrUnauthorized) {
			http.Error(w, "unauthorized", 401)
			return
		}
		if e != nil {
			http.Error(w, "storage error", 500)
			return
		}
		if created && latest && time.Since(input.ObservedAt) <= 2*s.C.Interval {
			for _, m := range ms {
				s.notify(r.Context(), space(r), m)
			}
		}
		write(w, map[string]any{"accepted": true, "duplicate": !created})
	})
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.Header().Set("Cache-Control", "no-store")
		if r.URL.Path == "/health" {
			mux.ServeHTTP(w, r)
			return
		}
		header := r.Header.Get("Authorization")
		if !strings.HasPrefix(header, "Bearer ") {
			w.Header().Set("WWW-Authenticate", "Bearer")
			http.Error(w, "unauthorized", 401)
			return
		}
		id, e := s.Store.Authenticate(strings.TrimPrefix(header, "Bearer "))
		if e != nil {
			w.Header().Set("WWW-Authenticate", "Bearer")
			http.Error(w, "unauthorized", 401)
			return
		}
		mux.ServeHTTP(w, r.WithContext(context.WithValue(r.Context(), contextKey{}, id)))
	})
}

type InputWindow struct {
	Bucket        string     `json:"bucket"`
	Window        string     `json:"window"`
	Kind          string     `json:"kind"`
	WindowMinutes int        `json:"window_minutes"`
	Used          *float64   `json:"used_percent"`
	ResetsAt      *time.Time `json:"resets_at,omitempty"`
}
type InputObservation struct {
	ID         string        `json:"id"`
	SourceID   string        `json:"source_id"`
	Label      string        `json:"label"`
	Provider   string        `json:"provider"`
	ObservedAt time.Time     `json:"observed_at"`
	Windows    []InputWindow `json:"windows"`
}

func (o InputObservation) Measurements(now time.Time) ([]Measurement, error) {
	if !validID(o.ID) || !validID(o.SourceID) || !validID(o.Provider) || !validLabel(o.Label) || o.ObservedAt.IsZero() || o.ObservedAt.After(now.Add(2*time.Minute)) || o.ObservedAt.Before(now.Add(-365*24*time.Hour)) || len(o.Windows) == 0 || len(o.Windows) > 32 {
		return nil, errors.New("invalid observation")
	}
	seen := map[string]bool{}
	out := make([]Measurement, 0, len(o.Windows))
	for _, w := range o.Windows {
		if !validID(w.Bucket) || !validID(w.Window) || (w.Kind != "subscription" && w.Kind != "api" && w.Kind != "estimate") || w.WindowMinutes < 0 || (w.WindowMinutes == 0 && o.Provider != "antigravity" && o.Provider != "grok" && o.Provider != "claude") || w.WindowMinutes > 5256000 || w.Used == nil || math.IsNaN(*w.Used) || math.IsInf(*w.Used, 0) || *w.Used < 0 || *w.Used > 100 {
			return nil, errors.New("invalid window")
		}
		k := w.Bucket + "/" + w.Window
		if seen[k] {
			return nil, errors.New("duplicate window")
		}
		seen[k] = true
		if w.ResetsAt != nil && (w.ResetsAt.IsZero() || w.ResetsAt.Before(now.Add(-365*24*time.Hour)) || w.ResetsAt.After(now.Add(10*365*24*time.Hour))) {
			return nil, errors.New("invalid reset")
		}
		out = append(out, Measurement{Origin: "client", Provider: o.Provider, Source: o.SourceID, Kind: w.Kind, Bucket: w.Bucket, Window: w.Window, WindowMinutes: w.WindowMinutes, Unit: "percent", Used: *w.Used, Remaining: 100 - *w.Used, ResetsAt: w.ResetsAt, CollectedAt: o.ObservedAt.UTC(), Provenance: "client-reported; not verified by hub"})
	}
	return out, nil
}
func (s *Service) Run(ctx context.Context) {
	s.managedMu.Lock()
	if s.started.IsZero() {
		s.started = time.Now()
	}
	s.managedMu.Unlock()
	var nextLegacy time.Time
	for {
		if !time.Now().Before(nextLegacy) {
			if s.C.Enabled {
				s.poll(ctx)
			}
			if s.C.ClaudeEnabled {
				s.pollClaude(ctx)
			}
			nextLegacy = time.Now().Add(s.C.Interval + time.Duration(rand.Int64N(max(1, int64(s.C.Interval/10)))))
		}
		s.pollManaged(ctx)
		s.pollProviders(ctx)
		s.retryAlerts(ctx)
		timer := time.NewTimer(30 * time.Second)
		select {
		case <-ctx.Done():
			timer.Stop()
			return
		case <-timer.C:
		}
	}
}

// Retry only while the observation is fresh; no recovery is inferred from stale data.
func (s *Service) retryAlerts(ctx context.Context) {
	spaces, e := s.Store.alertSpaces()
	if e != nil {
		log.Print("alert spaces unavailable")
		return
	}
	if s.C.AlertSpace != "" {
		spaces[s.C.AlertSpace] = true
	}
	for space := range spaces {
		if ctx.Err() != nil {
			return
		}
		if !s.Store.Active(space) {
			continue
		}
		rows, e := s.Store.Latest(space, "", 2*s.C.Interval)
		if e != nil {
			continue
		}
		for _, v := range rows {
			if ctx.Err() != nil {
				return
			}
			if v.Status != "ok" || (v.Origin == "hub" && !s.isVerified(space, v.Source)) {
				continue
			}
			s.notify(ctx, space, v.Measurement)
		}
	}
}

func (s *Service) poll(ctx context.Context) {
	s.verified.Store(false)
	if s.Store.IsManaged(s.C.CodexSpace, s.C.CodexSource) {
		log.Print("Codex legacy source conflicts with managed source")
		return
	}
	if !s.Store.Active(s.C.CodexSpace) {
		log.Print("Codex space unavailable or revoked")
		return
	}
	cctx, cancel := context.WithTimeout(ctx, s.C.Timeout)
	obs, e := s.Collect(cctx, s.C.CodexBinary)
	cancel()
	if ctx.Err() != nil {
		return
	}
	if e == nil && (obs.identity == "" || len(obs.Measurements) == 0) {
		e = errors.New("identity or quota unavailable")
	}
	if e != nil {
		_ = s.Store.Failure(s.C.CodexSpace, s.C.CodexSource, s.C.CodexLabel, "codex", "hub", e.Error())
		log.Print("Codex collection failed")
		return
	}
	alias, e := s.Store.IdentityAlias(s.C.CodexSpace, obs.identity)
	if e != nil {
		log.Print("identity storage error")
		return
	}
	if e = s.saveCollected(ctx, s.C.CodexSpace, s.C.CodexSource, s.C.CodexLabel, alias, obs); e != nil {
		log.Print("Codex storage failed")
		return
	}
	s.verified.Store(true)
}

func (s *Service) saveCollected(ctx context.Context, space, source, label, alias string, obs Observation) error {
	at := obs.Measurements[0].CollectedAt
	for i := range obs.Measurements {
		m := &obs.Measurements[i]
		m.Account = alias
		m.Source = source
		m.Instance = ""
		m.Origin = "hub"
	}
	event, e := randomHex(16)
	if e != nil {
		return e
	}
	b, _ := json.Marshal(obs.Measurements)
	hash := sha256.Sum256(b)
	before := s.Store.lastWindows(space, source)
	_, latest, e := s.Store.SaveObservation(space, source, label, obs.Measurements[0].Provider, "hub", event, at, obs.Measurements, hash[:], s.C.Retention, s.activityPolicy(space))
	if e != nil {
		return e
	}
	if latest {
		windowsChanged(source, obs.Measurements[0].Provider, label, before, windowNames(obs.Measurements))
	}
	if latest {
		for _, m := range obs.Measurements {
			s.notify(ctx, space, m)
		}
	}
	return nil
}
