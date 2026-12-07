package hub

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"math"
	"os"
	"os/exec"
	"sort"
	"strings"
	"syscall"
	"time"
)

// Measurement is an observed subscription window, never an inferred API budget.
type Measurement struct {
	Origin        string     `json:"origin"`
	Account       string     `json:"account,omitempty"`
	Instance      string     `json:"instance"`
	Provider      string     `json:"provider"`
	Source        string     `json:"source"`
	Kind          string     `json:"kind"`
	Bucket        string     `json:"bucket"`
	Window        string     `json:"window"`
	WindowMinutes int        `json:"window_minutes,omitempty"`
	Unit          string     `json:"unit"`
	Used          float64    `json:"used"`
	Remaining     float64    `json:"remaining"`
	ResetsAt      *time.Time `json:"resets_at,omitempty"`
	CollectedAt   time.Time  `json:"collected_at"`
	Provenance    string     `json:"provenance"`
}

type window struct {
	Used    *float64 `json:"usedPercent"`
	Minutes *int     `json:"windowDurationMins"`
	Reset   *int64   `json:"resetsAt"`
}
type bucket struct {
	ID        string  `json:"limitId"`
	Primary   *window `json:"primary"`
	Secondary *window `json:"secondary"`
}
type limits struct {
	Single *bucket            `json:"rateLimits"`
	ByID   map[string]*bucket `json:"rateLimitsByLimitId"`
}

func parseLimits(data []byte, now time.Time) ([]Measurement, error) {
	var v limits
	if err := json.Unmarshal(data, &v); err != nil {
		return nil, errors.New("invalid rate limit response")
	}
	buckets := v.ByID
	// A present multi-bucket view is authoritative, even when empty.
	if buckets == nil && v.Single != nil && (v.Single.ID == "" || v.Single.ID == "codex") {
		buckets = map[string]*bucket{"codex": v.Single}
	}
	keys := make([]string, 0, len(buckets))
	for k := range buckets {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	var out []Measurement
	for _, id := range keys {
		b := buckets[id]
		if b == nil || id == "" || len(id) > 128 || !safeName(id) || (b.ID != "" && b.ID != id) {
			return nil, errors.New("invalid bucket identity")
		}
		for _, item := range []struct {
			name string
			w    *window
		}{{"primary", b.Primary}, {"secondary", b.Secondary}} {
			w := item.w
			if w == nil {
				continue
			}
			if w.Used == nil || math.IsNaN(*w.Used) || math.IsInf(*w.Used, 0) || *w.Used < 0 || *w.Used > 100 || w.Minutes == nil || *w.Minutes <= 0 || *w.Minutes > 5256000 {
				return nil, errors.New("invalid quota window")
			}
			m := Measurement{Provider: "codex", Source: "codex-app-server", Kind: "subscription", Bucket: id, Window: item.name, WindowMinutes: *w.Minutes, Unit: "percent", Used: *w.Used, Remaining: 100 - *w.Used, CollectedAt: now.UTC(), Provenance: "Codex app-server account/rateLimits/read"}
			if w.Reset != nil && *w.Reset > 0 {
				t := time.Unix(*w.Reset, 0).UTC()
				m.ResetsAt = &t
			}
			out = append(out, m)
		}
	}
	if len(out) == 0 {
		return nil, errors.New("no quota windows available")
	}
	return out, nil
}

// Observation carries sensitive identity only in memory; it is never serialized.
type Observation struct {
	Measurements []Measurement
	identity     string
}

func accountIdentity(data []byte) (string, error) {
	var v struct {
		Account *struct {
			Type  string  `json:"type"`
			Email *string `json:"email"`
		} `json:"account"`
		Routing *struct {
			ID string `json:"chatgptAccountId"`
		} `json:"workspaceRouting"`
	}
	if json.Unmarshal(data, &v) != nil || v.Account == nil || v.Account.Type != "chatgpt" || v.Account.Email == nil || strings.TrimSpace(*v.Account.Email) == "" || v.Routing == nil || strings.TrimSpace(v.Routing.ID) == "" {
		return "", errors.New("identity unverified: ChatGPT account and workspace required")
	}
	b, _ := json.Marshal([]string{*v.Account.Email, v.Routing.ID})
	return string(b), nil
}

// CollectCodex never logs RPC responses or persists raw account identifiers.
func CollectCodex(ctx context.Context, binary string) (Observation, error) {
	return collectCodex(ctx, binary, "")
}

func codexEnvironment(home string) []string {
	if home != "" {
		return []string{"PATH=" + os.Getenv("PATH"), "HOME=" + home, "CODEX_HOME=" + home, "LANG=C.UTF-8", "ZANRYO_CODEX_DIAG_FD=3"}
	}

	// The historical collector uses the operator's CLI profile. Pass its
	// operating settings without exposing other Hub integrations to the CLI.
	keys := []string{
		"PATH", "HOME", "CODEX_HOME", "TMPDIR", "TMP", "TEMP",
		"XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS",
		"HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "NO_PROXY", "http_proxy", "https_proxy", "all_proxy", "no_proxy",
		"SSL_CERT_FILE", "SSL_CERT_DIR", "CURL_CA_BUNDLE",
		"LANG", "LANGUAGE", "LC_ALL", "LC_CTYPE", "LC_MESSAGES", "LC_TIME", "TZ",
	}
	env := []string{"ZANRYO_CODEX_DIAG_FD=3"}
	for _, key := range keys {
		if value, ok := os.LookupEnv(key); ok {
			env = append(env, key+"="+value)
		}
	}
	return env
}

func collectCodex(ctx context.Context, binary, home string) (observation Observation, resultErr error) {
	// The adapter writes one fixed code to fd 3 and marks it close-on-exec.
	diagRead, diagWrite, err := os.Pipe()
	if err != nil {
		return Observation{}, errors.New("cannot open codex diagnostic pipe")
	}
	defer diagRead.Close()
	defer diagWrite.Close()
	diagnostic := make(chan string, 1)
	go func() {
		var buf [64]byte
		n, readErr := io.ReadFull(diagRead, buf[:])
		if readErr == nil {
			_, _ = io.Copy(io.Discard, diagRead)
			diagnostic <- ""
			return
		}
		switch string(buf[:n]) {
		case "proc_permission\n", "lock_busy\n", "profile_busy\n", "profile_check\n", "exec\n", "exec_attempt\n":
			diagnostic <- strings.TrimSuffix(string(buf[:n]), "\n")
		case "exec_attempt\nexec\n":
			diagnostic <- "exec"
		default:
			diagnostic <- ""
		}
	}()
	phase := "initialize"
	cmd := exec.CommandContext(ctx, binary, "app-server", "--listen", "stdio://")
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true, Pdeathsig: syscall.SIGKILL}
	cmd.ExtraFiles = []*os.File{diagWrite}
	cmd.Env = codexEnvironment(home)
	in, err := cmd.StdinPipe()
	if err != nil {
		return Observation{}, errors.New("cannot open codex stdin")
	}
	out, err := cmd.StdoutPipe()
	if err != nil {
		return Observation{}, errors.New("cannot open codex stdout")
	}
	cmd.Stderr = io.Discard
	if err = cmd.Start(); err != nil {
		return Observation{}, errors.New("cannot start codex app-server")
	}
	processDone := make(chan struct{})
	go func() {
		select {
		case <-ctx.Done():
			_ = syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL)
			_ = out.Close()
		case <-processDone:
		}
	}()
	diagWrite.Close()
	defer func() {
		close(processDone)
		in.Close()
		if cmd.Process != nil {
			_ = syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL)
		}
		_ = cmd.Wait()
		// Do not wait indefinitely if an unrelated descendant inherited the fd.
		select {
		case code := <-diagnostic:
			if resultErr != nil && code == "exec_attempt" {
				resultErr = fmt.Errorf("%v adapter=exec_attempt", resultErr)
			} else if resultErr != nil && code != "" {
				resultErr = fmt.Errorf("codex phase=%s adapter=%s", phase, code)
			}
		case <-time.After(100 * time.Millisecond):
			diagRead.Close()
		}
	}()
	scanner := bufio.NewScanner(out)
	scanner.Buffer(make([]byte, 4096), 1024*1024)
	request := func(s string) error { _, e := io.WriteString(in, s+"\n"); return e }
	read := func(id int) (json.RawMessage, error) {
		for scanner.Scan() {
			var msg struct {
				ID     *int            `json:"id"`
				Result json.RawMessage `json:"result"`
				Error  json.RawMessage `json:"error"`
			}
			if json.Unmarshal(scanner.Bytes(), &msg) != nil {
				return nil, fmt.Errorf("codex phase=%s error=invalid_response", phase)
			}
			if msg.ID == nil || *msg.ID != id {
				continue
			}
			if len(msg.Error) > 0 && string(msg.Error) != "null" {
				return nil, fmt.Errorf("codex phase=%s error=rpc_error", phase)
			}
			if len(msg.Result) == 0 || string(msg.Result) == "null" {
				return nil, fmt.Errorf("codex phase=%s error=empty_response", phase)
			}
			return msg.Result, nil
		}
		category := "eof"
		if ctx.Err() == context.DeadlineExceeded {
			category = "context_deadline"
		} else if ctx.Err() != nil {
			category = "context_canceled"
		} else if scanner.Err() != nil {
			category = "scanner_error"
		}
		return nil, fmt.Errorf("codex phase=%s error=%s", phase, category)
	}
	if err = request(`{"id":1,"method":"initialize","params":{"clientInfo":{"name":"zanryo_hub","title":"Zanryo Hub","version":"1.0"},"capabilities":{"experimentalApi":true}}}`); err != nil {
		return Observation{}, fmt.Errorf("codex phase=%s error=write_error", phase)
	}
	if _, err = read(1); err != nil {
		return Observation{}, err
	}
	if err = request(`{"method":"initialized"}`); err != nil {
		return Observation{}, fmt.Errorf("codex phase=%s error=write_error", phase)
	}
	phase = "account_before"
	if err = request(`{"id":2,"method":"account/read","params":{"refreshToken":false}}`); err != nil {
		return Observation{}, fmt.Errorf("codex phase=%s error=write_error", phase)
	}
	before, err := read(2)
	if err != nil {
		return Observation{}, err
	}
	identity, err := accountIdentity(before)
	if err != nil {
		return Observation{}, err
	}
	phase = "rate_limits"
	if err = request(`{"id":3,"method":"account/rateLimits/read"}`); err != nil {
		return Observation{}, fmt.Errorf("codex phase=%s error=write_error", phase)
	}
	result, err := read(3)
	if err != nil {
		return Observation{}, err
	}
	ms, err := parseLimits(result, time.Now())
	if err != nil {
		return Observation{}, err
	}
	phase = "account_after"
	if err = request(`{"id":4,"method":"account/read","params":{"refreshToken":false}}`); err != nil {
		return Observation{}, fmt.Errorf("codex phase=%s error=write_error", phase)
	}
	after, err := read(4)
	if err != nil {
		return Observation{}, err
	}
	identityAfter, err := accountIdentity(after)
	if err != nil || identityAfter != identity {
		return Observation{}, errors.New("identity unverified: account or workspace changed")
	}
	var quotaIdentity struct {
		AccountID *string `json:"accountId"`
	}
	if json.Unmarshal(result, &quotaIdentity) != nil {
		return Observation{}, errors.New("invalid rate limit response")
	}
	// Like the desktop collector, bind explicitly attributed quotas to a fresh
	// account read. Older CLIs may omit this optional workspace identifier.
	if quotaIdentity.AccountID != nil {
		phase = "account_verify"
		if err = request(`{"id":5,"method":"account/read","params":{"refreshToken":false}}`); err != nil {
			return Observation{}, fmt.Errorf("codex phase=%s error=write_error", phase)
		}
		current, err := read(5)
		if err != nil {
			return Observation{}, err
		}
		currentIdentity, err := accountIdentity(current)
		var account struct {
			Routing struct {
				ID string `json:"chatgptAccountId"`
			} `json:"workspaceRouting"`
		}
		if err != nil || currentIdentity != identity || json.Unmarshal(current, &account) != nil || account.Routing.ID != *quotaIdentity.AccountID {
			return Observation{}, errors.New("identity unverified: quota workspace does not match active account")
		}
	}
	return Observation{Measurements: ms, identity: identity}, nil
}

func safeName(s string) bool { return s != "" && !strings.ContainsAny(s, "\r\n") }
