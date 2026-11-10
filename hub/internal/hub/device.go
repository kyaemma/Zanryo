package hub

import (
	"bufio"
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"syscall"
	"time"
)

const deviceURL = "https://auth.openai.com/codex/device"

var ansiSequence = regexp.MustCompile(`\x1b\[[0-9;]*m`)
var deviceCodePattern = regexp.MustCompile(`^[A-Z0-9]{4,10}-[A-Z0-9]{4,10}$`)

type deviceView struct {
	State     string `json:"state"`
	URL       string `json:"verification_url,omitempty"`
	Code      string `json:"user_code,omitempty"`
	ExpiresAt string `json:"expires_at,omitempty"`
	Error     string `json:"error,omitempty"`
}
type deviceAttempt struct {
	view   deviceView
	cancel context.CancelFunc
	active bool
}

type devicePrompt struct{ code string }

// The CLI prints its device instructions on stdout, with ANSI coloring. Accept
// only the known official URL and the documented numbered prompt sequence.
func readDevicePrompt(r io.Reader) (devicePrompt, error) {
	scanner := bufio.NewScanner(r)
	scanner.Buffer(make([]byte, 4096), 16384)
	step, bytesRead := 0, 0
	for scanner.Scan() {
		line := strings.TrimSpace(ansiSequence.ReplaceAllString(scanner.Text(), ""))
		bytesRead += len(line)
		if bytesRead > 65536 {
			return devicePrompt{}, errors.New("device prompt too large")
		}
		switch step {
		case 0:
			if line == "1. Open this link in your browser and sign in to your account" {
				step = 1
			}
		case 1:
			if line == deviceURL {
				step = 2
			} else if line != "" {
				return devicePrompt{}, errors.New("unexpected device URL")
			}
		case 2:
			if line == "2. Enter this one-time code (expires in 15 minutes)" {
				step = 3
			}
		case 3:
			if deviceCodePattern.MatchString(line) {
				return devicePrompt{line}, nil
			}
			if line != "" {
				return devicePrompt{}, errors.New("unexpected device code")
			}
		}
	}
	return devicePrompt{}, errors.New("device prompt unavailable")
}

func (s *Service) deviceState(space, id string) deviceView {
	s.deviceMu.Lock()
	defer s.deviceMu.Unlock()
	if a := s.devices[space+"/"+id]; a != nil {
		return a.view
	}
	return deviceView{State: "idle"}
}
func (s *Service) startDevice(space string, x managedSource) (deviceView, int) {
	if s.C.Enabled && s.C.CodexSpace == space && s.C.CodexSource == x.id {
		return deviceView{}, 409
	}
	key := space + "/" + x.id
	s.deviceMu.Lock()
	defer s.deviceMu.Unlock()
	if s.deviceClosed {
		return deviceView{}, 503
	}
	if a := s.devices[key]; a != nil && a.active {
		return deviceView{}, 409
	}
	now := time.Now()
	recent := s.deviceStarts[space][:0]
	for _, at := range s.deviceStarts[space] {
		if now.Sub(at) < 10*time.Minute {
			recent = append(recent, at)
		}
	}
	active := 0
	for k, a := range s.devices {
		if strings.HasPrefix(k, space+"/") && a.active {
			active++
		}
	}
	if len(recent) >= 10 || active >= 3 {
		s.deviceStarts[space] = recent
		return deviceView{}, 429
	}
	if s.devices == nil {
		s.devices = make(map[string]*deviceAttempt)
	}
	if s.deviceStarts == nil {
		s.deviceStarts = make(map[string][]time.Time)
	}
	s.deviceStarts[space] = append(recent, now)
	ttl := s.deviceTTL
	if ttl <= 0 {
		ttl = 15 * time.Minute
	}
	ctx, cancel := context.WithTimeout(context.Background(), ttl)
	a := &deviceAttempt{view: deviceView{State: "starting"}, cancel: cancel, active: true}
	s.devices[key] = a
	s.deviceWG.Add(1)
	go s.runDevice(ctx, space, x, a)
	return a.view, 202
}
func (s *Service) cancelDevice(space, id string) bool {
	s.deviceMu.Lock()
	defer s.deviceMu.Unlock()
	a := s.devices[space+"/"+id]
	if a == nil || !a.active || a.view.State == "finalizing" {
		return false
	}
	a.view = deviceView{State: "cancelling"}
	a.cancel()
	return true
}
func (s *Service) deviceFinish(a *deviceAttempt, state, msg string) {
	s.deviceMu.Lock()
	defer s.deviceMu.Unlock()
	if a.view.State == "cancelling" {
		state = "cancelled"
		msg = ""
	}
	a.view = deviceView{State: state, Error: msg}
	a.active = false
	a.cancel()
}

// Close cancels active login processes and waits for them before the store closes.
func (s *Service) Close() {
	s.StopProviderLogins()
	s.closeProvisioning()
	s.deviceMu.Lock()
	s.deviceClosed = true
	for _, a := range s.devices {
		if a.active && a.view.State != "finalizing" {
			a.view = deviceView{State: "cancelling"}
			a.cancel()
		}
	}
	s.deviceMu.Unlock()
	s.deviceWG.Wait()
}

func (s *Service) runDevice(ctx context.Context, space string, x managedSource, a *deviceAttempt) {
	defer s.deviceWG.Done()
	finish := func(state, msg string) { s.deviceFinish(a, state, msg) }
	home, err := managedHome(s.C, x)
	if err != nil {
		finish("failed", "source storage unavailable")
		return
	}
	stage, err := os.MkdirTemp(home, ".device-")
	if err != nil {
		finish("failed", "source storage unavailable")
		return
	}
	defer os.RemoveAll(stage)
	binary, err := s.providerExecutable("codex")
	if err != nil {
		finish("failed", "Codex CLI unavailable")
		return
	}
	cmd := exec.CommandContext(ctx, binary, "login", "--device-auth", "-c", `cli_auth_credentials_store="file"`)
	cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + stage, "CODEX_HOME=" + stage, "LANG=C.UTF-8"}
	cmd.Stdin = nil
	cmd.Stderr = io.Discard
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	cmd.Cancel = func() error {
		if cmd.Process == nil {
			return os.ErrProcessDone
		}
		return syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL)
	}
	stdout, writer := io.Pipe()
	cmd.Stdout = writer
	if err = cmd.Start(); err != nil {
		stdout.Close()
		writer.Close()
		finish("failed", "cannot start login")
		return
	}
	promptCh := make(chan devicePrompt, 1)
	promptErr := make(chan error, 1)
	go func() {
		defer stdout.Close()
		p, e := readDevicePrompt(stdout)
		if e != nil {
			promptErr <- e
			return
		}
		promptCh <- p
		_, _ = io.Copy(io.Discard, stdout)
	}()
	exitCh := make(chan error, 1)
	go func() { e := cmd.Wait(); writer.Close(); exitCh <- e }()
	startup := s.deviceStartTimeout
	if startup <= 0 {
		startup = 30 * time.Second
	}
	timer := time.NewTimer(startup)
	defer timer.Stop()
	ticker := time.NewTicker(time.Second)
	defer ticker.Stop()
	var p devicePrompt
	exited := false
waitPrompt:
	for {
		select {
		case p = <-promptCh:
			break waitPrompt
		case <-promptErr:
			a.cancel()
			<-exitCh
			finish("failed", "unsupported or unavailable device prompt")
			return
		case <-timer.C:
			a.cancel()
			<-exitCh
			finish("failed", "device prompt timed out")
			return
		case <-ctx.Done():
			<-exitCh
			if errors.Is(ctx.Err(), context.DeadlineExceeded) {
				finish("expired", "")
			} else {
				finish("cancelled", "")
			}
			return
		case err = <-exitCh:
			exited = true
			select {
			case p = <-promptCh:
			case <-promptErr:
				finish("failed", "unsupported or unavailable device prompt")
				return
			}
			break waitPrompt
		case <-ticker.C:
			if !s.Store.Active(space) {
				a.cancel()
				<-exitCh
				finish("cancelled", "")
				return
			}
		}
	}
	s.deviceMu.Lock()
	if a.view.State != "cancelling" && ctx.Err() == nil {
		deadline, _ := ctx.Deadline()
		a.view = deviceView{State: "pending", URL: deviceURL, Code: p.code, ExpiresAt: stamp(deadline)}
	}
	s.deviceMu.Unlock()
	if exited {
		if err != nil {
			finish("failed", "device login failed")
			return
		}
		s.completeDevice(ctx, space, x, home, stage, a)
		return
	}
	// Stop promptly when the owning key is revoked, even without another HTTP request.
	for {
		select {
		case err = <-exitCh:
			if ctx.Err() != nil {
				if errors.Is(ctx.Err(), context.DeadlineExceeded) {
					finish("expired", "")
				} else {
					finish("cancelled", "")
				}
				return
			}
			if err != nil {
				finish("failed", "device login failed")
				return
			}
			s.completeDevice(ctx, space, x, home, stage, a)
			return
		case <-ctx.Done():
			<-exitCh
			if errors.Is(ctx.Err(), context.DeadlineExceeded) {
				finish("expired", "")
			} else {
				finish("cancelled", "")
			}
			return
		case <-ticker.C:
			if !s.Store.Active(space) {
				a.cancel()
				<-exitCh
				finish("cancelled", "")
				return
			}
		}
	}
}

func (s *Service) completeDevice(ctx context.Context, space string, x managedSource, home, stage string, a *deviceAttempt) {
	// Verify account/workspace and quotas in the staging home before touching the old session.
	verifyCtx, cancel := context.WithTimeout(ctx, s.C.Timeout)
	binary, err := s.providerExecutable("codex")
	var obs Observation
	if err == nil {
		obs, err = collectCodex(verifyCtx, binary, stage)
	}
	cancel()
	if ctx.Err() != nil {
		if errors.Is(ctx.Err(), context.DeadlineExceeded) {
			s.deviceFinish(a, "expired", "")
		} else {
			s.deviceFinish(a, "cancelled", "")
		}
		return
	}
	if err != nil || obs.identity == "" || len(obs.Measurements) == 0 {
		s.deviceFinish(a, "failed", "authenticated session could not be verified")
		return
	}
	alias, err := s.Store.IdentityAlias(space, obs.identity)
	if err != nil {
		s.deviceFinish(a, "failed", "identity unavailable")
		return
	}
	current, err := s.Store.managedSource(space, x.id)
	if err != nil || (current.alias != "" && current.alias != alias) {
		s.deviceFinish(a, "failed", "account or workspace changed; create a new source")
		return
	}
	// The provider writes the isolated file. Never read or return its contents.
	auth := filepath.Join(stage, "auth.json")
	info, err := os.Lstat(auth)
	if err != nil || !info.Mode().IsRegular() || info.Mode().Perm()&0077 != 0 {
		s.deviceFinish(a, "failed", "provider credentials unavailable or insecure")
		return
	}
	lockCtx, stopLock := context.WithTimeout(ctx, s.C.Timeout)
	defer stopLock()
	var unlock func()
	for {
		unlock, err = lockManagedHome(home)
		if err == nil {
			break
		}
		select {
		case <-lockCtx.Done():
			if ctx.Err() != nil {
				if errors.Is(ctx.Err(), context.DeadlineExceeded) {
					s.deviceFinish(a, "expired", "")
				} else {
					s.deviceFinish(a, "cancelled", "")
				}
			} else {
				s.deviceFinish(a, "failed", "source busy; retry login")
			}
			return
		case <-time.After(100 * time.Millisecond):
		}
	}
	s.deviceMu.Lock()
	if ctx.Err() != nil || a.view.State == "cancelling" || !s.Store.Active(space) {
		s.deviceMu.Unlock()
		unlock()
		s.deviceFinish(a, "cancelled", "")
		return
	}
	err = s.Store.pinManagedIdentity(current, alias)
	if err == nil {
		err = os.Rename(auth, filepath.Join(home, "auth.json"))
	}
	if err == nil {
		s.setManagedVerified(space, x.id, false)
		a.view = deviceView{State: "finalizing"}
	}
	s.deviceMu.Unlock()
	unlock()
	if err != nil {
		s.deviceFinish(a, "failed", "cannot save authenticated session")
		return
	}
	// Trigger collection without waiting for the regular interval.
	s.collectManaged(ctx, x)
	s.deviceFinish(a, "succeeded", "")
}

func (s *Service) deviceRoutes(mux *http.ServeMux, space func(*http.Request) string, write func(http.ResponseWriter, any)) {
	mux.HandleFunc("POST /v1/codex-sources", func(w http.ResponseWriter, r *http.Request) {
		r.Body = http.MaxBytesReader(w, r.Body, 4096)
		d := json.NewDecoder(r.Body)
		d.DisallowUnknownFields()
		var in struct {
			ID    string `json:"id"`
			Label string `json:"label"`
		}
		if d.Decode(&in) != nil || !validID(in.ID) || in.ID == "." || in.ID == ".." || !validLabel(in.Label) {
			http.Error(w, "invalid source", 400)
			return
		}
		var extra any
		if d.Decode(&extra) != io.EOF {
			http.Error(w, "invalid source", 400)
			return
		}
		_, err := s.Store.CreateManagedSource(s.C, space(r), in.ID, in.Label)
		if errors.Is(err, ErrConflict) {
			http.Error(w, "source conflict", 409)
			return
		}
		if errors.Is(err, ErrUnauthorized) {
			http.Error(w, "unauthorized", 401)
			return
		}
		if errors.Is(err, ErrLimit) {
			http.Error(w, "source limit reached", 429)
			return
		}
		if err != nil {
			http.Error(w, "cannot create source", 500)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(http.StatusCreated)
		write(w, map[string]string{"id": in.ID, "label": in.Label, "provider": "codex", "origin": "hub"})
	})
	lookup := func(w http.ResponseWriter, r *http.Request) (managedSource, bool) {
		id := r.PathValue("id")
		if !validID(id) {
			http.Error(w, "invalid source", 400)
			return managedSource{}, false
		}
		x, err := s.Store.managedSource(space(r), id)
		if errors.Is(err, sql.ErrNoRows) {
			http.NotFound(w, r)
			return x, false
		}
		if err != nil {
			http.Error(w, "storage error", 500)
			return x, false
		}
		return x, true
	}
	mux.HandleFunc("GET /v1/codex-sources/{id}", func(w http.ResponseWriter, r *http.Request) {
		x, ok := lookup(w, r)
		if !ok {
			return
		}
		write(w, map[string]any{"id": x.id, "label": x.label, "provider": "codex", "origin": "hub", "login": s.deviceState(space(r), x.id)})
	})
	mux.HandleFunc("POST /v1/codex-sources/{id}/login", func(w http.ResponseWriter, r *http.Request) {
		x, ok := lookup(w, r)
		if !ok {
			return
		}
		body, err := io.ReadAll(io.LimitReader(r.Body, 1025))
		if err != nil || len(body) > 1024 || len(strings.TrimSpace(string(body))) != 0 {
			http.Error(w, "login body must be empty", 400)
			return
		}
		view, status := s.startDevice(space(r), x)
		if status != 202 {
			http.Error(w, http.StatusText(status), status)
			return
		}
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(status)
		write(w, view)
	})
	mux.HandleFunc("GET /v1/codex-sources/{id}/login", func(w http.ResponseWriter, r *http.Request) {
		x, ok := lookup(w, r)
		if !ok {
			return
		}
		write(w, s.deviceState(space(r), x.id))
	})
	mux.HandleFunc("DELETE /v1/codex-sources/{id}/login", func(w http.ResponseWriter, r *http.Request) {
		x, ok := lookup(w, r)
		if !ok {
			return
		}
		if !s.cancelDevice(space(r), x.id) {
			http.Error(w, "no login in progress", 409)
			return
		}
		write(w, s.deviceState(space(r), x.id))
	})
}
