package hub

import (
	"bytes"
	"context"
	"crypto/subtle"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"math"
	"math/rand/v2"
	"net"
	"net/http"
	"net/url"
	"os"
	"strconv"
	"strings"
	"time"
)

type Config struct {
	Listen, Token, DB, Instance, CodexBinary, Discord, TelegramToken, TelegramChat string
	Enabled                                                                        bool
	Interval, Timeout, Retention                                                   time.Duration
	Threshold                                                                      float64
}

func ConfigFromEnv() (Config, error) {
	c := Config{Listen: env("HUB_LISTEN", "127.0.0.1:8080"), Token: os.Getenv("HUB_TOKEN"), DB: env("HUB_DB", "./zanryo.db"), Instance: env("HUB_INSTANCE", "default"), CodexBinary: env("HUB_CODEX_BINARY", "codex"), Discord: os.Getenv("HUB_DISCORD_WEBHOOK"), TelegramToken: os.Getenv("HUB_TELEGRAM_TOKEN"), TelegramChat: os.Getenv("HUB_TELEGRAM_CHAT"), Interval: 15 * time.Minute, Timeout: 20 * time.Second, Retention: 90 * 24 * time.Hour, Threshold: 80}
	var err error
	if !safeName(c.Instance) || len(c.Instance) > 64 || strings.Contains(c.Instance, "/") {
		return c, errors.New("invalid HUB_INSTANCE")
	}
	if c.Interval, err = duration("HUB_INTERVAL", c.Interval); err != nil {
		return c, err
	}
	if c.Timeout, err = duration("HUB_TIMEOUT", c.Timeout); err != nil {
		return c, err
	}
	if c.Retention, err = duration("HUB_RETENTION", c.Retention); err != nil {
		return c, err
	}
	if v := os.Getenv("HUB_THRESHOLD"); v != "" {
		c.Threshold, err = strconv.ParseFloat(v, 64)
		if err != nil || math.IsNaN(c.Threshold) || math.IsInf(c.Threshold, 0) || c.Threshold <= 0 || c.Threshold > 100 {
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
	host, _, err := net.SplitHostPort(c.Listen)
	if err != nil {
		return c, errors.New("invalid HUB_LISTEN")
	}
	ip := net.ParseIP(host)
	if host != "localhost" && (ip == nil || !ip.IsLoopback()) && len(c.Token) < 24 {
		return c, errors.New("non-loopback HUB_LISTEN requires HUB_TOKEN of at least 24 characters")
	}
	if c.Discord != "" {
		u, e := url.Parse(c.Discord)
		if e != nil || u.Scheme != "https" || u.Hostname() != "discord.com" || !strings.HasPrefix(u.Path, "/api/webhooks/") {
			return c, errors.New("invalid Discord webhook URL")
		}
	}
	if (c.TelegramToken == "") != (c.TelegramChat == "") || (c.TelegramToken != "" && (!safeName(c.TelegramToken) || !safeName(c.TelegramChat) || strings.ContainsAny(c.TelegramToken, "/?#"))) {
		return c, errors.New("invalid Telegram configuration")
	}
	return c, nil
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

type Service struct {
	C             Config
	Store         *Store
	Client        *http.Client
	Collect       func(context.Context, string) ([]Measurement, error)
	deliveryAfter map[string]time.Time
}

func (s *Service) Handler() http.Handler {
	mux := http.NewServeMux()
	write := func(w http.ResponseWriter, v any) {
		w.Header().Set("Content-Type", "application/json")
		w.Header().Set("Cache-Control", "no-store")
		_ = json.NewEncoder(w).Encode(v)
	}
	mux.HandleFunc("GET /health", func(w http.ResponseWriter, r *http.Request) {
		if err := s.Store.db.PingContext(r.Context()); err != nil {
			http.Error(w, "database unavailable", 503)
			return
		}
		write(w, map[string]string{"status": "ok"})
	})
	mux.HandleFunc("GET /v1/providers", func(w http.ResponseWriter, r *http.Request) {
		d, e := s.Store.Diagnostic()
		if e != nil {
			http.Error(w, "storage error", 500)
			return
		}
		status := "disabled"
		if s.C.Enabled {
			status = "configured"
			if d["error"] != "" {
				status = "error"
			}
		}
		write(w, []any{map[string]any{"provider": "codex", "source": "codex-app-server", "status": status, "diagnostic": d}})
	})
	mux.HandleFunc("GET /v1/latest", func(w http.ResponseWriter, r *http.Request) {
		v, e := s.Store.Latest(2 * s.C.Interval)
		if e != nil {
			http.Error(w, "storage error", 500)
			return
		}
		if !s.C.Enabled {
			for i := range v {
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
		v, e := s.Store.History(n, 0)
		if e != nil {
			http.Error(w, "storage error", 500)
			return
		}
		write(w, v)
	})
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.URL.Path != "/health" && s.C.Token != "" {
			header := r.Header.Get("Authorization")
			v := strings.TrimPrefix(header, "Bearer ")
			if !strings.HasPrefix(header, "Bearer ") || subtle.ConstantTimeCompare([]byte(v), []byte(s.C.Token)) != 1 {
				w.Header().Set("WWW-Authenticate", "Bearer")
				http.Error(w, "unauthorized", 401)
				return
			}
		}
		mux.ServeHTTP(w, r)
	})
}

func (s *Service) Run(ctx context.Context) {
	if !s.C.Enabled {
		return
	}
	for {
		s.poll(ctx)
		jitter := time.Duration(rand.Int64N(int64(s.C.Interval/10) + 1))
		timer := time.NewTimer(s.C.Interval + jitter)
		select {
		case <-ctx.Done():
			timer.Stop()
			return
		case <-timer.C:
		}
	}
}
func (s *Service) poll(ctx context.Context) {
	cctx, cancel := context.WithTimeout(ctx, s.C.Timeout)
	ms, err := s.Collect(cctx, s.C.CodexBinary)
	cancel()
	if ctx.Err() != nil {
		return
	}
	at := time.Now().UTC()
	if err == nil && len(ms) == 0 {
		err = errors.New("no quota windows available")
	}
	for i := range ms {
		ms[i].Instance = s.C.Instance
	}
	problem := ""
	if err != nil {
		problem = err.Error()
		log.Printf("collection failed: %s", problem)
	} else if len(ms) > 0 {
		at = ms[0].CollectedAt
	}
	if err = s.Store.Save(ms, at, problem, s.C.Retention); err != nil {
		log.Print("storage error saving collection")
		return
	}
	if problem != "" {
		return
	}
	for _, m := range ms {
		s.notify(ctx, m)
	}
}
func (s *Service) notify(ctx context.Context, m Measurement) {
	type dest struct {
		name, url string
		payload   any
	}
	text := fmt.Sprintf("Zanryo: %s %s %s %.1f%% used (threshold %.1f%%)", m.Provider, m.Bucket, m.Window, m.Used, s.C.Threshold)
	ds := []dest{}
	if s.C.Discord != "" {
		ds = append(ds, dest{"discord", s.C.Discord, map[string]string{"content": text}})
	}
	if s.C.TelegramToken != "" {
		ds = append(ds, dest{"telegram", "https://api.telegram.org/bot" + s.C.TelegramToken + "/sendMessage", map[string]string{"chat_id": s.C.TelegramChat, "text": text}})
	}
	for _, d := range ds {
		if time.Now().Before(s.deliveryAfter[d.name]) {
			continue
		}
		high := m.Used >= s.C.Threshold
		old, e := s.Store.AlertState(key(m), d.name)
		if e != nil {
			log.Print("alert state unavailable")
			continue
		}
		if old == high {
			continue
		}
		if !high {
			text = fmt.Sprintf("Zanryo: %s %s %s below threshold: %.1f%% used", m.Provider, m.Bucket, m.Window, m.Used)
			if d.name == "discord" {
				d.payload = map[string]string{"content": text}
			} else {
				d.payload = map[string]string{"chat_id": s.C.TelegramChat, "text": text}
			}
		}
		b, _ := json.Marshal(d.payload)
		req, e := http.NewRequestWithContext(ctx, "POST", d.url, bytes.NewReader(b))
		if e != nil {
			log.Printf("%s alert configuration invalid", d.name)
			continue
		}
		req.Header.Set("Content-Type", "application/json")
		resp, e := s.Client.Do(req)
		if e != nil {
			log.Printf("%s alert unreachable", d.name)
			continue
		}
		io.Copy(io.Discard, io.LimitReader(resp.Body, 4096))
		resp.Body.Close()
		if resp.StatusCode < 200 || resp.StatusCode >= 300 {
			if resp.StatusCode == http.StatusTooManyRequests {
				delay := retryDelay(resp.Header.Get("Retry-After"), s.C.Interval)
				if s.deliveryAfter == nil {
					s.deliveryAfter = make(map[string]time.Time)
				}
				s.deliveryAfter[d.name] = time.Now().Add(delay)
			}
			log.Printf("%s alert rejected (HTTP %d)", d.name, resp.StatusCode)
			continue
		}
		if e = s.Store.SetAlert(key(m), d.name, high); e != nil {
			log.Printf("%s alert state write failed", d.name)
		}
	}
}

// retryDelay honours standard Retry-After values, with a bounded cooldown.
func retryDelay(value string, fallback time.Duration) time.Duration {
	if fallback <= 0 {
		fallback = time.Minute
	}
	delay := fallback
	if seconds, err := strconv.ParseInt(strings.TrimSpace(value), 10, 64); err == nil && seconds >= 0 {
		if seconds > 86400 {
			seconds = 86400
		}
		delay = time.Duration(seconds) * time.Second
	} else if when, err := http.ParseTime(value); err == nil {
		delay = time.Until(when)
	}
	if delay < fallback {
		delay = fallback
	}
	if delay > 24*time.Hour {
		delay = 24 * time.Hour
	}
	return delay
}
