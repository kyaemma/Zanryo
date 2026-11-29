package hub

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"net/url"
	"os"
	"os/exec"
	"regexp"
	"strings"
	"sync"
	"syscall"
	"time"
)

// Only transient user-facing authorization instructions are retained in memory.
type providerLoginView struct {
	State     string `json:"state"`
	Flow      string `json:"flow,omitempty"`
	URL       string `json:"verification_url,omitempty"`
	Code      string `json:"user_code,omitempty"`
	ExpiresAt string `json:"expires_at,omitempty"`
	ErrorCode string `json:"error_code,omitempty"`
	Message   string `json:"message,omitempty"`
}
type providerLoginAttempt struct {
	view         providerLoginView
	cancel       context.CancelFunc
	input        io.WriteCloser
	active       bool
	submitted    bool
	outputFailed bool
}

var providerLoginURL = regexp.MustCompile(`https://[^\s<>"'\x1b]+`)
var grokDeviceCode = regexp.MustCompile(`^[A-Z0-9]{4}-[A-Z0-9]{4}$`)

// Reject redirects, fragments, untrusted domains and unknown query parameters.
// Authorization URLs contain only provider-issued transaction data, never a token.
func validateProviderLoginURL(provider, raw string) (string, string, error) {
	if len(raw) > 8192 || strings.ContainsAny(raw, "\r\n\x00") {
		return "", "", errors.New("invalid URL")
	}
	u, err := url.Parse(raw)
	if err != nil || u.Scheme != "https" || u.User != nil || u.Fragment != "" || u.Port() != "" {
		return "", "", errors.New("invalid URL")
	}
	q, err := url.ParseQuery(u.RawQuery)
	if err != nil {
		return "", "", errors.New("invalid URL")
	}
	allowed := map[string]bool{}
	switch provider {
	case "grok":
		if u.Hostname() != "accounts.x.ai" || u.Path != "/oauth2/device" || len(q) != 1 || len(q["user_code"]) != 1 || !grokDeviceCode.MatchString(q.Get("user_code")) {
			return "", "", errors.New("invalid device URL")
		}
		return "https://accounts.x.ai/oauth2/device", q.Get("user_code"), nil
	case "antigravity":
		if u.Hostname() != "accounts.google.com" || u.Path != "/o/oauth2/auth" {
			return "", "", errors.New("invalid Google URL")
		}
		for _, k := range []string{"access_type", "client_id", "code_challenge", "code_challenge_method", "prompt", "redirect_uri", "response_type", "scope", "state"} {
			allowed[k] = true
		}
		redirect, e := url.Parse(q.Get("redirect_uri"))
		if e != nil || redirect.Scheme != "https" || redirect.Host != "antigravity.google" || redirect.Path != "/oauth-callback" || redirect.RawQuery != "" || redirect.Fragment != "" {
			return "", "", errors.New("invalid redirect")
		}
	case "claude":
		if u.Hostname() != "claude.com" || u.Path != "/cai/oauth/authorize" {
			return "", "", errors.New("invalid Claude URL")
		}
		for _, k := range []string{"client_id", "code", "code_challenge", "code_challenge_method", "redirect_uri", "response_type", "scope", "state"} {
			allowed[k] = true
		}
		redirect, e := url.Parse(q.Get("redirect_uri"))
		if e != nil || redirect.Scheme != "https" || redirect.Host != "platform.claude.com" || redirect.Path != "/oauth/code/callback" || redirect.RawQuery != "" || redirect.Fragment != "" {
			return "", "", errors.New("invalid redirect")
		}
		if q.Get("code") != "true" {
			return "", "", errors.New("invalid authorization parameters")
		}
	default:
		return "", "", errors.New("unsupported provider")
	}
	if q.Get("response_type") != "code" || q.Get("client_id") == "" || q.Get("state") == "" || q.Get("code_challenge") == "" || q.Get("code_challenge_method") != "S256" {
		return "", "", errors.New("invalid authorization parameters")
	}
	for key, values := range q {
		if !allowed[key] || len(values) != 1 {
			return "", "", errors.New("invalid authorization parameters")
		}
	}
	return raw, "", nil
}

func (s *Service) providerLoginState(space, id string) providerLoginView {
	s.providerLoginMu.Lock()
	defer s.providerLoginMu.Unlock()
	if a := s.providerLogins[space+"/"+id]; a != nil {
		return a.view
	}
	return providerLoginView{State: "idle"}
}

func (s *Service) startProviderLogin(x providerSource) (providerLoginView, int) {
	if x.alias != "" && x.Provider == "antigravity" {
		return providerLoginView{State: "failed", ErrorCode: "reauth_requires_new_source", Message: "L'identité du compte Antigravity ne peut pas être vérifiée. Créez une nouvelle source."}, http.StatusConflict
	}
	home, err := providerHome(s.C, x)
	if err != nil {
		return providerLoginView{}, http.StatusServiceUnavailable
	}
	unlock, err := lockProviderManagement(home)
	if err != nil {
		return providerLoginView{}, http.StatusConflict
	}
	current, err := s.Store.providerSource(x.space, x.ID)
	if err != nil || current.homeID != x.homeID {
		unlock()
		return providerLoginView{}, http.StatusConflict
	}
	if current.alias != "" && current.Provider == "antigravity" {
		unlock()
		return providerLoginView{State: "failed", ErrorCode: "reauth_requires_new_source", Message: "L'identité du compte Antigravity ne peut pas être vérifiée. Créez une nouvelle source."}, http.StatusConflict
	}
	x = current
	binary, err := s.providerExecutable(x.Provider)
	if err != nil {
		unlock()
		return providerLoginView{}, http.StatusServiceUnavailable
	}
	key := x.space + "/" + x.ID
	s.providerLoginMu.Lock()
	defer s.providerLoginMu.Unlock()
	if s.providerLoginClosed {
		unlock()
		return providerLoginView{}, http.StatusServiceUnavailable
	}
	if a := s.providerLogins[key]; a != nil && a.active {
		unlock()
		return providerLoginView{}, http.StatusConflict
	}
	now := time.Now()
	recent := s.providerLoginStarts[x.space][:0]
	for _, at := range s.providerLoginStarts[x.space] {
		if now.Sub(at) < 10*time.Minute {
			recent = append(recent, at)
		}
	}
	active := 0
	for k, a := range s.providerLogins {
		if strings.HasPrefix(k, x.space+"/") && a.active {
			active++
		}
	}
	if len(recent) >= 10 || active >= 3 {
		unlock()
		return providerLoginView{}, http.StatusTooManyRequests
	}
	if s.providerLogins == nil {
		s.providerLogins = map[string]*providerLoginAttempt{}
	}
	if s.providerLoginStarts == nil {
		s.providerLoginStarts = map[string][]time.Time{}
	}
	s.providerLoginStarts[x.space] = append(recent, now)
	ttl := 15 * time.Minute
	if x.Provider == "antigravity" {
		ttl = 10 * time.Minute
	}
	if x.Provider == "claude" {
		ttl = 10 * time.Minute
	}
	ctx, cancel := context.WithTimeout(context.Background(), ttl)
	deadline, _ := ctx.Deadline()
	flow := "code"
	if x.Provider == "grok" {
		flow = "device"
	}
	a := &providerLoginAttempt{view: providerLoginView{State: "starting", Flow: flow, ExpiresAt: deadline.UTC().Format(time.RFC3339Nano)}, cancel: cancel, active: true}
	if x.alias != "" {
		s.setManagedVerified(x.space, x.ID, false)
	}
	s.providerLogins[key] = a
	s.providerLoginWG.Add(1)
	go s.runProviderLogin(ctx, x, home, binary, a, unlock)
	return a.view, http.StatusAccepted
}

func (s *Service) finishProviderLogin(a *providerLoginAttempt, state, code, message string) {
	s.providerLoginMu.Lock()
	defer s.providerLoginMu.Unlock()
	if a.view.State == "cancelling" {
		state = "cancelled"
		code = ""
		message = ""
	}
	a.view = providerLoginView{State: state, Flow: a.view.Flow, ErrorCode: code, Message: message}
	a.active = false
	a.input = nil
	a.cancel()
}

// StopProviderLogins is called before closing the store.
func (s *Service) StopProviderLogins() {
	s.providerLoginMu.Lock()
	s.providerLoginClosed = true
	for _, a := range s.providerLogins {
		if a.active {
			a.view = providerLoginView{State: "cancelling", Flow: a.view.Flow, ExpiresAt: a.view.ExpiresAt}
			a.cancel()
		}
	}
	s.providerLoginMu.Unlock()
	s.providerLoginWG.Wait()
}

func (s *Service) runProviderLogin(ctx context.Context, x providerSource, home, binary string, a *providerLoginAttempt, unlock func()) {
	defer s.providerLoginWG.Done()
	// The first quota read takes the same profile lock: release it once, early.
	release := sync.OnceFunc(unlock)
	defer release()
	finish := func(state, code, msg string) { s.finishProviderLogin(a, state, code, msg) }
	var args []string
	switch x.Provider {
	case "grok":
		args = []string{"login", "--device-auth"}
	case "claude":
		args = []string{"auth", "login", "--claudeai"}
	case "antigravity":
		args = []string{"acp", "--login"}
	default:
		finish("failed", "unsupported", "Fournisseur non pris en charge.")
		return
	}
	cmd := exec.CommandContext(ctx, binary, args...)
	cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + home, "GROK_HOME=" + home, "CLAUDE_CONFIG_DIR=" + home, "GROK_DISABLE_AUTOUPDATER=1", "AGY_CLI_DISABLE_AUTO_UPDATE=true", "DISABLE_AUTOUPDATER=1", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1", "BROWSER=/usr/bin/false", "LANG=C.UTF-8", "TERM=dumb", "SSH_CONNECTION=127.0.0.1 123 127.0.0.1 22"}
	cmd.Dir = home
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	cmd.WaitDelay = time.Second
	cmd.Cancel = func() error {
		if cmd.Process == nil {
			return os.ErrProcessDone
		}
		return syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL)
	}
	input, err := cmd.StdinPipe()
	if err != nil {
		finish("failed", "launch_failed", "Connexion indisponible.")
		return
	}
	r, w := io.Pipe()
	cmd.Stdout = w
	cmd.Stderr = w
	if err = cmd.Start(); err != nil {
		_ = r.Close()
		_ = w.Close()
		finish("failed", "launch_failed", "CLI indisponible.")
		return
	}
	s.providerLoginMu.Lock()
	a.input = input
	s.providerLoginMu.Unlock()
	readerDone := make(chan bool, 1)
	go func() {
		defer r.Close()
		scanner := bufio.NewScanner(r)
		scanner.Buffer(make([]byte, 4096), 16384)
		total := 0
		seen := false
		for scanner.Scan() {
			line := ansiSequence.ReplaceAllString(scanner.Text(), "")
			total += len(line)
			if total > 65536 {
				s.providerLoginMu.Lock()
				a.outputFailed = true
				s.providerLoginMu.Unlock()
				a.cancel()
				break
			}
			for _, candidate := range providerLoginURL.FindAllString(line, -1) {
				link, code, e := validateProviderLoginURL(x.Provider, candidate)
				if e != nil {
					continue
				}
				s.providerLoginMu.Lock()
				if a.active && a.view.State != "cancelling" && !seen {
					state := "awaiting_code"
					if x.Provider == "grok" {
						state = "pending"
					}
					a.view = providerLoginView{State: state, Flow: a.view.Flow, URL: link, Code: code, ExpiresAt: a.view.ExpiresAt}
					seen = true
				}
				s.providerLoginMu.Unlock()
			}
		}
		if scanner.Err() != nil {
			s.providerLoginMu.Lock()
			a.outputFailed = true
			s.providerLoginMu.Unlock()
			a.cancel()
		}
		readerDone <- seen
	}()
	err = cmd.Wait()
	_ = syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL)
	_ = w.Close()
	_ = input.Close()
	seen := <-readerDone
	s.providerLoginMu.Lock()
	outputFailed := a.outputFailed
	s.providerLoginMu.Unlock()
	if outputFailed {
		finish("failed", "output_invalid", "Réponse de la CLI invalide ou trop volumineuse.")
		return
	}
	if ctx.Err() != nil {
		state := "expired"
		if errors.Is(ctx.Err(), context.Canceled) {
			state = "cancelled"
		}
		finish(state, "", "")
		return
	}
	s.providerLoginMu.Lock()
	submitted := a.submitted
	s.providerLoginMu.Unlock()
	if err != nil || !seen || (x.Provider != "grok" && !submitted) {
		finish("failed", "login_failed", "La connexion n'a pas abouti.")
		return
	}
	if !s.Store.Active(x.space) {
		finish("failed", "space_inactive", "Espace indisponible.")
		return
	}
	if x.Provider == "claude" && !providerClaudeAuthenticated(ctx, binary, home) {
		finish("failed", "auth_unverified", "La connexion Claude n'a pas pu être vérifiée.")
		return
	}
	if x.alias != "" {
		var identity string
		switch x.Provider {
		case "claude":
			identity, err = claudeStructuredIdentity(ctx, binary, home, home)
		case "grok":
			identity, err = providerGrokIdentity(ctx, binary, home)
		default:
			err = errors.New("identity unavailable")
		}
		var alias string
		if err == nil {
			alias, err = s.Store.IdentityAlias(x.space, identity)
		}
		if err != nil || alias != x.alias {
			finish("failed", "identity_mismatch", "Identité du compte non vérifiée ou différente ; les anciennes mesures sont conservées.")
			return
		}
	}
	s.firstProviderRead(x, a, release)
	finish("succeeded", "", "")
}

// firstProviderRead reads the quotas right after a successful login, like the
// Codex device flow, so collection never waits for a click in Desktop. The
// attempt stays "finalizing" (not cancellable) until the read is recorded; a
// failed read keeps the login successful and leaves its error on the source.
func (s *Service) firstProviderRead(x providerSource, a *providerLoginAttempt, release func()) {
	ctx, cancel := context.WithTimeout(context.Background(), 2*time.Minute)
	defer cancel()
	s.providerLoginMu.Lock()
	if s.providerLoginClosed || a.view.State == "cancelling" {
		s.providerLoginMu.Unlock()
		return
	}
	a.view = providerLoginView{State: "finalizing", Flow: a.view.Flow}
	stop := a.cancel
	a.cancel = func() { stop(); cancel() }
	s.providerLoginMu.Unlock()
	release()
	_ = s.collectProvider(ctx, x)
}

// Query only the CLI's own cached identity. No model session or quota call.
func providerGrokIdentity(ctx context.Context, binary, home string) (string, error) {
	ctx, cancel := context.WithTimeout(ctx, 10*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, binary, "agent", "--no-leader", "stdio")
	cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + home, "GROK_HOME=" + home, "GROK_DISABLE_AUTOUPDATER=1", "LANG=C.UTF-8"}
	cmd.Dir = home
	cmd.Stderr = io.Discard
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	cmd.WaitDelay = 200 * time.Millisecond
	in, err := cmd.StdinPipe()
	if err != nil {
		return "", err
	}
	out, err := cmd.StdoutPipe()
	if err != nil {
		return "", err
	}
	if err = cmd.Start(); err != nil {
		return "", err
	}
	done := make(chan struct{})
	go func() {
		select {
		case <-ctx.Done():
			_ = out.Close()
		case <-done:
		}
	}()
	defer func() {
		close(done)
		_ = in.Close()
		_ = syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL)
		_ = cmd.Process.Kill()
		_ = cmd.Wait()
	}()
	scanner := bufio.NewScanner(out)
	scanner.Buffer(make([]byte, 4096), 1048576)
	rpc := grokRPC{in: in, out: scanner}
	init, err := rpc.request(1, "initialize", map[string]any{"protocolVersion": 1, "clientCapabilities": map[string]any{"fs": map[string]bool{"readTextFile": false, "writeTextFile": false}, "terminal": false}})
	if err != nil {
		return "", err
	}
	var hello struct {
		Methods []struct {
			ID string `json:"id"`
		} `json:"authMethods"`
	}
	if json.Unmarshal(init, &hello) != nil {
		return "", errors.New("invalid Grok init")
	}
	cached := false
	for _, method := range hello.Methods {
		if method.ID == "cached_token" {
			cached = true
		}
	}
	if cached {
		if _, err = rpc.request(2, "authenticate", map[string]any{"methodId": "cached_token"}); err != nil {
			return "", err
		}
	}
	auth, err := rpc.request(3, "_x.ai/auth/info", map[string]any{})
	if err != nil {
		return "", err
	}
	return grokIdentity(auth)
}

func providerClaudeAuthenticated(ctx context.Context, binary, home string) bool {
	ctx, cancel := context.WithTimeout(ctx, 8*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, binary, "--safe-mode", "auth", "status", "--json")
	cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + home, "CLAUDE_CONFIG_DIR=" + home, "DISABLE_AUTOUPDATER=1", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1", "LANG=C.UTF-8"}
	cmd.Stderr = io.Discard
	var output claudeLimitedOutput
	cmd.Stdout = &output
	if cmd.Run() != nil || output.overflow {
		return false
	}
	var v struct {
		LoggedIn   bool   `json:"loggedIn"`
		AuthMethod string `json:"authMethod"`
	}
	return json.Unmarshal(output.Bytes(), &v) == nil && v.LoggedIn && v.AuthMethod == "claude.ai"
}

func safeProviderLoginCode(code string) bool {
	if len(code) < 1 || len(code) > 1024 || strings.Contains(code, "://") {
		return false
	}
	for _, c := range code {
		if c < 0x21 || c > 0x7e {
			return false
		}
	}
	return true
}

func (s *Service) providerLoginRoutes(mux *http.ServeMux) {
	write := func(w http.ResponseWriter, v providerLoginView) {
		w.Header().Set("Content-Type", "application/json")
		w.Header().Set("Cache-Control", "no-store")
		_ = json.NewEncoder(w).Encode(v)
	}
	lookup := func(w http.ResponseWriter, r *http.Request) (providerSource, bool) {
		x, e := s.Store.providerSource(r.Context().Value(contextKey{}).(string), r.PathValue("id"))
		if e != nil {
			http.NotFound(w, r)
			return x, false
		}
		return x, true
	}
	mux.HandleFunc("GET /v1/provider-sources/{id}/login", func(w http.ResponseWriter, r *http.Request) {
		x, ok := lookup(w, r)
		if ok {
			write(w, s.providerLoginState(x.space, x.ID))
		}
	})
	mux.HandleFunc("POST /v1/provider-sources/{id}/login", func(w http.ResponseWriter, r *http.Request) {
		x, ok := lookup(w, r)
		if !ok {
			return
		}
		body, e := io.ReadAll(io.LimitReader(r.Body, 1025))
		if e != nil || len(body) > 1024 || len(strings.TrimSpace(string(body))) != 0 {
			http.Error(w, "invalid request", 400)
			return
		}
		v, status := s.startProviderLogin(x)
		if status != 202 {
			if v.ErrorCode != "" {
				w.Header().Set("Content-Type", "application/json")
				w.WriteHeader(status)
				write(w, v)
			} else {
				http.Error(w, http.StatusText(status), status)
			}
			return
		}
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(status)
		write(w, v)
	})
	mux.HandleFunc("DELETE /v1/provider-sources/{id}/login", func(w http.ResponseWriter, r *http.Request) {
		x, ok := lookup(w, r)
		if !ok {
			return
		}
		s.providerLoginMu.Lock()
		a := s.providerLogins[x.space+"/"+x.ID]
		if a == nil || !a.active || a.view.State == "finalizing" {
			s.providerLoginMu.Unlock()
			http.Error(w, "no login in progress", 409)
			return
		}
		a.view = providerLoginView{State: "cancelling", Flow: a.view.Flow, ExpiresAt: a.view.ExpiresAt}
		a.cancel()
		v := a.view
		s.providerLoginMu.Unlock()
		write(w, v)
	})
	mux.HandleFunc("POST /v1/provider-sources/{id}/login/complete", func(w http.ResponseWriter, r *http.Request) {
		x, ok := lookup(w, r)
		if !ok {
			return
		}
		var in struct {
			Code string `json:"code"`
		}
		dec := json.NewDecoder(http.MaxBytesReader(w, r.Body, 2048))
		dec.DisallowUnknownFields()
		if dec.Decode(&in) != nil || dec.Decode(&struct{}{}) != io.EOF || !safeProviderLoginCode(in.Code) {
			http.Error(w, "invalid code", 400)
			return
		}
		s.providerLoginMu.Lock()
		a := s.providerLogins[x.space+"/"+x.ID]
		if a == nil || !a.active || a.view.State != "awaiting_code" || a.input == nil || a.submitted {
			s.providerLoginMu.Unlock()
			http.Error(w, "no code expected", 409)
			return
		}
		_, e := io.WriteString(a.input, in.Code+"\n")
		if e != nil {
			s.providerLoginMu.Unlock()
			http.Error(w, "login unavailable", 503)
			return
		}
		_ = a.input.Close()
		a.input = nil
		a.submitted = true
		a.view = providerLoginView{State: "finalizing", Flow: a.view.Flow, ExpiresAt: a.view.ExpiresAt}
		v := a.view
		s.providerLoginMu.Unlock()
		write(w, v)
	})
}
