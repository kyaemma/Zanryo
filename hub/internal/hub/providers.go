package hub

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"syscall"
	"time"
)

var errProviderBusy = errors.New("provider profile busy")

// Serialize account claims with the legacy Claude collector. Its historical
// identity encoding must remain unchanged; managed Claude uses a namespace.
func (s *Service) pinProviderIdentity(x providerSource, identity, alias string) error {
	s.providerIdentityMu.Lock()
	defer s.providerIdentityMu.Unlock()
	if x.Provider == "claude" {
		var parts []string
		if json.Unmarshal([]byte(identity), &parts) != nil || len(parts) != 3 || parts[0] != "claude" {
			return errors.New("invalid Claude identity")
		}
		old, _ := json.Marshal(parts[1:])
		legacyAlias, err := s.Store.IdentityAlias(x.space, string(old))
		if err != nil {
			return err
		}
		var count int
		err = s.Store.db.QueryRow(`SELECT count(*) FROM meta m JOIN sources src ON m.name='claude_identity/'||src.space||'/'||src.id WHERE src.space=? AND src.provider='claude' AND m.value=?`, x.space, legacyAlias).Scan(&count)
		if err != nil {
			return err
		}
		if count > 0 {
			return errors.New("account already tracked by legacy Claude source")
		}
	}
	var count int
	err := s.Store.db.QueryRow(`SELECT count(*) FROM managed_providers m JOIN sources src ON src.space=m.space AND src.id=m.source WHERE m.space=? AND m.source<>? AND src.provider=? AND m.identity_alias=?`, x.space, x.ID, x.Provider, alias).Scan(&count)
	if err != nil {
		return err
	}
	if count > 0 {
		return errors.New("account already tracked by another Hub source")
	}
	_, err = s.Store.db.Exec("UPDATE managed_providers SET identity_alias=? WHERE space=? AND source=?", alias, x.space, x.ID)
	return err
}

func (s *Service) pinLegacyClaudeIdentity(identity, alias string) error {
	s.providerIdentityMu.Lock()
	defer s.providerIdentityMu.Unlock()
	var parts []string
	if json.Unmarshal([]byte(identity), &parts) != nil || len(parts) != 2 {
		return errors.New("invalid Claude identity")
	}
	modern, _ := json.Marshal(append([]string{"claude"}, parts...))
	modernAlias, err := s.Store.IdentityAlias(s.C.ClaudeSpace, string(modern))
	if err != nil {
		return err
	}
	var count int
	err = s.Store.db.QueryRow(`SELECT count(*) FROM managed_providers m JOIN sources src ON src.space=m.space AND src.id=m.source WHERE m.space=? AND src.provider='claude' AND m.identity_alias=?`, s.C.ClaudeSpace, modernAlias).Scan(&count)
	if err != nil {
		return err
	}
	if count > 0 {
		return errors.New("account already tracked by managed Claude source")
	}
	pin := "claude_identity/" + s.C.ClaudeSpace + "/" + s.C.ClaudeSource
	result, err := s.Store.db.Exec(`INSERT INTO meta(name,value) VALUES(?,?) ON CONFLICT(name) DO UPDATE SET value=excluded.value WHERE value=excluded.value`, pin, alias)
	if err != nil {
		return err
	}
	n, err := result.RowsAffected()
	if err == nil && n != 1 {
		return errors.New("Claude identity changed")
	}
	return err
}

// Explicit adapters, not executable names supplied by API clients.
func providerBinary(c Config, provider string) string {
	switch provider {
	case "claude":
		return c.ClaudeBinary
	case "antigravity":
		return c.AntigravityBinary
	case "grok":
		return c.GrokBinary
	}
	return ""
}

type providerSource struct {
	ID                   string `json:"id"`
	Label                string `json:"label"`
	Provider             string `json:"provider"`
	Enabled              bool   `json:"enabled"`
	LoginCommand         string `json:"login_command"`
	Error                string `json:"error,omitempty"`
	space, homeID, alias string
}

func (s *Store) providerSource(space, id string) (providerSource, error) {
	var x providerSource
	err := s.db.QueryRow(`SELECT s.id,s.label,s.provider,m.enabled,m.home_id,m.identity_alias,s.error FROM managed_providers m JOIN sources s ON s.space=m.space AND s.id=m.source JOIN spaces p ON p.id=m.space WHERE m.space=? AND m.source=? AND p.revoked=0`, space, id).Scan(&x.ID, &x.Label, &x.Provider, &x.Enabled, &x.homeID, &x.alias, &x.Error)
	x.space = space
	return x, err
}

func providerRoot(c Config, create bool) (string, error) {
	if c.ProviderDataDir == "" {
		return "", errors.New("provider profile storage not configured")
	}
	root, err := filepath.Abs(c.ProviderDataDir)
	if err != nil {
		return "", errors.New("invalid provider storage")
	}
	if err = privateDir(root, create); err != nil {
		return "", errors.New("provider storage unavailable or insecure")
	}
	return root, nil
}
func providerHome(c Config, x providerSource) (string, error) {
	root, err := providerRoot(c, false)
	if err != nil {
		return "", err
	}
	if len(x.homeID) != 48 || strings.Trim(x.homeID, "0123456789abcdef") != "" {
		return "", errors.New("invalid provider profile")
	}
	dir := filepath.Join(root, x.homeID)
	if err := privateDir(dir, false); err != nil {
		if errors.Is(err, os.ErrNotExist) {
			return "", os.ErrNotExist
		}
		return "", errors.New("provider profile unavailable or insecure")
	}
	return dir, nil
}
func shellQuote(value string) string { return "'" + strings.ReplaceAll(value, "'", "'\"'\"'") + "'" }

// Separate from the collector's own lock: Claude's supervisor owns .zanryo.lock
// until all descendants are reaped, while this lock serializes management tests.
func lockProviderManagement(dir string) (func(), error) {
	fd, err := syscall.Open(filepath.Join(dir, ".zanryo-management.lock"), syscall.O_CREAT|syscall.O_RDWR|syscall.O_NOFOLLOW|syscall.O_CLOEXEC, 0600)
	if err != nil {
		return nil, err
	}
	if err = syscall.Flock(fd, syscall.LOCK_EX|syscall.LOCK_NB); err != nil {
		syscall.Close(fd)
		return nil, err
	}
	return func() { _ = syscall.Flock(fd, syscall.LOCK_UN); _ = syscall.Close(fd) }, nil
}
func (s *Service) providerView(x providerSource) (providerSource, error) {
	dir, err := providerHome(s.C, x)
	if err != nil {
		return x, err
	}
	binary := shellQuote(providerBinary(s.C, x.Provider))
	switch x.Provider {
	case "claude":
		x.LoginCommand = "HOME=" + shellQuote(dir) + " CLAUDE_CONFIG_DIR=" + shellQuote(dir) + " " + binary + " auth login --claudeai"
	case "grok":
		x.LoginCommand = "GROK_HOME=" + shellQuote(dir) + " GROK_DISABLE_AUTOUPDATER=1 " + binary + " login --device-auth"
	case "antigravity":
		x.LoginCommand = "HOME=" + shellQuote(dir) + " " + binary
	}
	return x, nil
}

func (s *Store) createProvider(c Config, space, id, label, provider string) (providerSource, error) {
	if !validID(id) || !validLabel(label) || !s.Active(space) || providerBinary(c, provider) == "" {
		return providerSource{}, errors.New("invalid provider source")
	}
	if (c.ClaudeEnabled && space == c.ClaudeSpace && id == c.ClaudeSource) || (c.Enabled && space == c.CodexSpace && id == c.CodexSource) {
		return providerSource{}, ErrConflict
	}
	root, err := providerRoot(c, true)
	if err != nil {
		return providerSource{}, err
	}
	homeID, err := randomHex(24)
	if err != nil {
		return providerSource{}, err
	}
	dir := filepath.Join(root, homeID)
	if err = os.Mkdir(dir, 0700); err != nil {
		return providerSource{}, err
	}
	tx, err := s.db.Begin()
	if err != nil {
		_ = os.Remove(dir)
		return providerSource{}, err
	}
	defer tx.Rollback()
	var count int
	err = tx.QueryRow("SELECT count(*) FROM managed_providers WHERE space=?", space).Scan(&count)
	if err == nil && count >= 32 {
		err = ErrLimit
	}
	if err == nil {
		err = tx.QueryRow("SELECT count(*) FROM sources WHERE space=? AND id=?", space, id).Scan(&count)
		if err == nil && count != 0 {
			err = ErrConflict
		}
	}
	if err == nil {
		_, err = tx.Exec("INSERT INTO sources(space,id,label,provider,origin) VALUES(?,?,?,?,'hub')", space, id, label, provider)
	}
	if err == nil {
		_, err = tx.Exec("INSERT INTO managed_providers(space,source,home_id) VALUES(?,?,?)", space, id, homeID)
	}
	if err == nil {
		err = tx.Commit()
	}
	if err != nil {
		_ = os.Remove(dir)
		return providerSource{}, err
	}
	return s.providerSource(space, id)
}

func (s *Service) collectProvider(ctx context.Context, x providerSource) error {
	if !s.Store.Active(x.space) {
		return ErrUnauthorized
	}
	// A read that cannot even start fails like any other: unverified, recorded on the source
	// and logged. reportFailure writes nothing for a source deleted meanwhile; a revoked space
	// (above) and a profile busy with another read stay silent.
	unprepared := func(err error) error {
		s.setManagedVerified(x.space, x.ID, false)
		_ = s.reportFailure(ctx, x.space, x.ID, x.Label, x.Provider, err.Error())
		return err
	}
	if (s.C.ClaudeEnabled && x.space == s.C.ClaudeSpace && x.ID == s.C.ClaudeSource) || (s.C.Enabled && x.space == s.C.CodexSpace && x.ID == s.C.CodexSource) {
		return unprepared(errors.New("source conflicts with legacy collector"))
	}
	dir, err := providerHome(s.C, x)
	if errors.Is(err, os.ErrNotExist) {
		err = errors.New("provider profile missing")
	}
	if err != nil {
		return unprepared(err)
	}
	unlock, err := lockProviderManagement(dir)
	if err != nil {
		return errProviderBusy
	}
	defer unlock()
	// Re-read after obtaining the profile lock: an earlier test may have pinned the account.
	x, err = s.Store.providerSource(x.space, x.ID)
	if err != nil {
		return err
	}
	s.setManagedVerified(x.space, x.ID, false)
	timeout := s.C.Timeout
	if timeout < time.Second || timeout > time.Minute {
		timeout = 20 * time.Second
	}
	cctx, cancel := context.WithTimeout(ctx, timeout)
	defer cancel()
	var obs Observation
	binary, err := s.providerExecutable(x.Provider)
	if err != nil {
		return unprepared(errors.New("provider CLI unavailable"))
	}
	switch x.Provider {
	case "claude":
		obs, err = collectClaudeStructured(cctx, binary, dir)
	case "grok":
		obs, err = collectGrok(cctx, binary, dir)
	case "antigravity":
		obs, err = collectAntigravity(cctx, binary, dir)
	default:
		err = errors.New("provider unsupported")
	}
	if err == nil && (obs.identity == "" || len(obs.Measurements) == 0) {
		err = errors.New("subscription identity or quota unavailable")
	}
	var alias string
	if err == nil {
		alias, err = s.Store.IdentityAlias(x.space, obs.identity)
	}
	if err == nil && x.alias != "" && x.alias != alias {
		err = errors.New("provider account changed; create a new source")
	}
	if err == nil {
		err = s.pinProviderIdentity(x, obs.identity, alias)
	}
	if err == nil {
		err = s.saveCollected(ctx, x.space, x.ID, x.Label, alias, obs)
	}
	if err == nil {
		_, err = s.Store.db.Exec("UPDATE managed_providers SET enabled=1 WHERE space=? AND source=?", x.space, x.ID)
	}
	if err != nil {
		_ = s.reportFailure(ctx, x.space, x.ID, x.Label, x.Provider, err.Error())
		return err
	}
	s.setManagedVerified(x.space, x.ID, true)
	s.collectLog.succeeded(x.space, x.ID, x.Provider, x.Label, time.Now())
	return nil
}

func (s *Service) pollProviders(ctx context.Context) {
	rows, err := s.Store.db.Query(`SELECT m.space,m.source FROM managed_providers m JOIN spaces p ON p.id=m.space WHERE m.enabled=1 AND p.revoked=0 ORDER BY m.space,m.source`)
	if err != nil {
		return
	}
	var ids [][2]string
	for rows.Next() {
		var id [2]string
		if rows.Scan(&id[0], &id[1]) != nil {
			rows.Close()
			return
		}
		ids = append(ids, id)
	}
	err = rows.Err()
	rows.Close()
	if err != nil {
		return
	}
	for _, id := range ids {
		if ctx.Err() != nil {
			return
		}
		if !s.managedDue(id[0], id[1]) {
			continue
		}
		if x, e := s.Store.providerSource(id[0], id[1]); e == nil {
			_ = s.collectProvider(scheduled(ctx), x)
		}
	}
}

func (s *Service) providerRoutes(mux *http.ServeMux) {
	write := func(w http.ResponseWriter, v any) {
		w.Header().Set("Content-Type", "application/json")
		w.Header().Set("Cache-Control", "no-store")
		_ = json.NewEncoder(w).Encode(v)
	}
	mux.HandleFunc("GET /v1/provider-capabilities", func(w http.ResponseWriter, r *http.Request) {
		type capability struct {
			Provider  string `json:"provider"`
			Available bool   `json:"available"`
			Setup     string `json:"setup"`
		}
		out := []capability{}
		for _, p := range []string{"claude", "antigravity", "grok"} {
			_, err := s.providerExecutable(p)
			out = append(out, capability{p, err == nil, "terminal"})
		}
		write(w, out)
	})
	mux.HandleFunc("POST /v1/provider-sources", func(w http.ResponseWriter, r *http.Request) {
		var input struct {
			ID       string `json:"id"`
			Label    string `json:"label"`
			Provider string `json:"provider"`
		}
		dec := json.NewDecoder(http.MaxBytesReader(w, r.Body, 2048))
		dec.DisallowUnknownFields()
		if dec.Decode(&input) != nil || dec.Decode(&struct{}{}) != io.EOF {
			http.Error(w, "invalid source", 400)
			return
		}
		x, err := s.Store.createProvider(s.C, r.Context().Value(contextKey{}).(string), input.ID, input.Label, input.Provider)
		if err != nil {
			status := 400
			if errors.Is(err, ErrConflict) {
				status = 409
			}
			if errors.Is(err, ErrLimit) {
				status = 429
			}
			http.Error(w, "cannot create provider source", status)
			return
		}
		x, err = s.providerView(x)
		if err != nil {
			http.Error(w, "profile unavailable", 503)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		w.Header().Set("Cache-Control", "no-store")
		w.WriteHeader(http.StatusCreated)
		write(w, x)
	})
	detail := func(w http.ResponseWriter, r *http.Request) {
		x, err := s.Store.providerSource(r.Context().Value(contextKey{}).(string), r.PathValue("id"))
		if err != nil {
			status := 500
			if errors.Is(err, sql.ErrNoRows) {
				status = 404
			}
			http.Error(w, "source unavailable", status)
			return
		}
		if r.Method == http.MethodPost {
			// At most one explicit test per minute and source; background work uses the profile lock.
			s.deviceMu.Lock()
			if s.deviceStarts == nil {
				s.deviceStarts = map[string][]time.Time{}
			}
			key := "provider-test/" + x.space + "/" + x.ID
			recent := s.deviceStarts[key]
			if len(recent) > 0 && time.Since(recent[0]) < time.Minute {
				s.deviceMu.Unlock()
				http.Error(w, "retry later", 429)
				return
			}
			s.deviceStarts[key] = []time.Time{time.Now()}
			s.deviceMu.Unlock()
			if testErr := s.collectProvider(r.Context(), x); testErr != nil {
				if errors.Is(testErr, errProviderBusy) {
					http.Error(w, "provider profile busy", 409)
					return
				}
				if err = s.Store.Failure(x.space, x.ID, x.Label, x.Provider, "hub", testErr.Error()); err != nil {
					http.Error(w, "provider test failed", 503)
					return
				}
			}
			x, err = s.Store.providerSource(x.space, x.ID)
		}
		if err == nil {
			x, err = s.providerView(x)
		}
		if err != nil {
			http.Error(w, "profile unavailable", 503)
			return
		}
		write(w, x)
	}
	mux.HandleFunc("GET /v1/provider-sources/{id}", detail)
	mux.HandleFunc("POST /v1/provider-sources/{id}/test", detail)
}
