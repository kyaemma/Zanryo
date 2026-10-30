package hub

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"syscall"
	"time"
)

type claudeLimitedOutput struct {
	bytes.Buffer
	overflow bool
}

func (w *claudeLimitedOutput) Write(p []byte) (int, error) {
	n := len(p)
	remaining := 16384 - w.Len()
	if remaining < n {
		w.overflow = true
		if remaining > 0 {
			_, _ = w.Buffer.Write(p[:remaining])
		}
		return n, nil
	}
	return w.Buffer.Write(p)
}
func claudeIdentity(ctx context.Context, binary, dir string) (string, error) {
	cmd := exec.CommandContext(ctx, binary, "auth", "status")
	cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + dir, "CLAUDE_CONFIG_DIR=" + dir, "LANG=C.UTF-8", "TZ=UTC"}
	cmd.SysProcAttr = &syscall.SysProcAttr{Setsid: true}
	cmd.Cancel = func() error {
		killClaudeDescendants(cmd.Process.Pid)
		killClaudeSession(cmd.Process.Pid)
		return syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL)
	}
	cmd.WaitDelay = 200 * time.Millisecond
	var output claudeLimitedOutput
	cmd.Stdout = &output
	cmd.Stderr = io.Discard
	err := cmd.Run()
	if cmd.Process != nil {
		killClaudeSession(cmd.Process.Pid)
		_ = syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL)
	}
	b := output.Bytes()
	if err != nil || output.overflow {
		return "", errors.New("authentication unavailable")
	}
	var v struct {
		LoggedIn     bool   `json:"loggedIn"`
		AuthMethod   string `json:"authMethod"`
		Subscription string `json:"subscriptionType"`
		Email        string `json:"email"`
		Org          string `json:"orgId"`
	}
	if json.Unmarshal(b, &v) != nil || !v.LoggedIn || v.AuthMethod != "claude.ai" || (v.Subscription != "pro" && v.Subscription != "max") || v.Email == "" || v.Org == "" {
		return "", errors.New("subscription identity unavailable")
	}
	id, _ := json.Marshal([]string{v.Email, v.Org})
	return string(id), nil
}

// Bind a profile to one database, space and source; never permit reuse across spaces.
func (s *Service) bindClaudeProfile() error {
	c := s.C
	if !filepath.IsAbs(c.ClaudeConfigDir) || privateDir(c.ClaudeConfigDir, false) != nil {
		return errors.New("invalid profile")
	}
	binding, err := s.Store.IdentityAlias(c.ClaudeSpace, "claude-profile/"+c.ClaudeSource)
	if err != nil {
		return err
	}
	path := filepath.Join(c.ClaudeConfigDir, ".zanryo-binding")
	fd, err := syscall.Open(path, syscall.O_RDWR|syscall.O_CREAT|syscall.O_NOFOLLOW|syscall.O_CLOEXEC, 0600)
	if err != nil {
		return err
	}
	f := os.NewFile(uintptr(fd), "binding")
	defer f.Close()
	if err = syscall.Flock(fd, syscall.LOCK_EX|syscall.LOCK_NB); err != nil {
		return err
	}
	defer syscall.Flock(fd, syscall.LOCK_UN)
	info, err := f.Stat()
	if err != nil {
		return err
	}
	st, ok := info.Sys().(*syscall.Stat_t)
	if !ok || !info.Mode().IsRegular() || info.Mode().Perm()&0077 != 0 || st.Nlink != 1 || int(st.Uid) != os.Geteuid() || info.Size() > 256 {
		return errors.New("invalid profile binding")
	}
	if info.Size() == 0 {
		_, err = f.WriteString(binding)
		if err != nil {
			return err
		}
		return f.Sync()
	}
	b := make([]byte, info.Size())
	if _, err = f.Read(b); err != nil {
		return err
	}
	if string(b) != binding {
		return errors.New("profile already bound")
	}
	return nil
}

var claudePercent = regexp.MustCompile(`(?m)^\s*([0-9]{1,3})% used\s*$`)
var claudeReset = regexp.MustCompile(`(?m)^\s*Resets (.+) \(UTC\)\s*$`)

func claudeTime(value string, now time.Time, weekly bool) (*time.Time, error) {
	var t time.Time
	var err error
	if weekly {
		parts := strings.SplitN(value, ", ", 2)
		if len(parts) != 2 {
			return nil, errors.New("bad reset")
		}
		v := fmt.Sprintf("%s %d, %s", parts[0], now.Year(), parts[1])
		t, err = time.ParseInLocation("Jan 2 2006, 3:04pm", v, time.UTC)
		if err != nil {
			t, err = time.ParseInLocation("Jan 2 2006, 3pm", v, time.UTC)
		}
		if err == nil && t.Before(now.Add(-time.Minute)) {
			t = t.AddDate(1, 0, 0)
		}
		if err == nil && t.After(now.Add(8*24*time.Hour)) {
			err = errors.New("reset out of range")
		}
	} else {
		t, err = time.ParseInLocation("3:04pm", value, time.UTC)
		if err != nil {
			t, err = time.ParseInLocation("3pm", value, time.UTC)
		}
		if err == nil {
			t = time.Date(now.Year(), now.Month(), now.Day(), t.Hour(), t.Minute(), 0, 0, time.UTC)
			if t.Before(now.Add(-time.Minute)) {
				t = t.AddDate(0, 0, 1)
			}
			if t.After(now.Add(6 * time.Hour)) {
				err = errors.New("reset out of range")
			}
		}
	}
	if err != nil {
		return nil, err
	}
	return &t, nil
}
func claudeRefreshFailure(screen string) bool {
	lower := strings.ToLower(screen)
	for _, marker := range []string{"could not refresh", "last-known", "partial usage data", "per-model breakdown unavailable", "rate limited", "rate-limited", "refresh failed", "usage endpoint is", "unavailable", "failed", "failure", "error", "retry", "unable", "incomplete", "stale", "partial"} {
		if strings.Contains(lower, marker) {
			return true
		}
	}
	return false
}
func parseClaudeScreen(screen string, now time.Time) ([]Measurement, error) {
	if claudeRefreshFailure(screen) || strings.Contains(screen, "Refreshing") || !strings.Contains(screen, "Esc to cancel") {
		return nil, errors.New("usage unavailable")
	}
	a := strings.Split(screen, "Current session")
	if len(a) != 2 {
		return nil, errors.New("session missing")
	}
	b := strings.Split(a[1], "Current week (all models)")
	if len(b) != 2 {
		return nil, errors.New("week missing")
	}
	// The area after the weekly reset contains the refresh status. Accept only
	// the known idle footer; unknown status text cannot establish freshness.
	resetEnd := claudeReset.FindStringIndex(b[1])
	if resetEnd == nil {
		return nil, errors.New("reset missing")
	}
	for _, line := range strings.Split(b[1][resetEnd[1]:], "\n") {
		line = strings.TrimSpace(line)
		if line == "" || line == "Usage credits" || line == "Esc to cancel" || line == "Usage credits are off · /usage-credits to turn them on" {
			continue
		}
		return nil, errors.New("unrecognized usage status")
	}
	if strings.Contains(b[1], "Current week (") {
		return nil, errors.New("additional window unsupported")
	}
	sections := []string{b[0], strings.SplitN(b[1], "Usage credits", 2)[0]}
	out := []Measurement{}
	for i, section := range sections {
		for _, line := range strings.Split(section, "\n") {
			line = strings.TrimSpace(line)
			if line == "" || claudePercent.MatchString(line) || claudeReset.MatchString(line) {
				continue
			}
			bar := true
			for _, r := range line {
				if !strings.ContainsRune(" █▉▊▋▌▍▎▏░▒▓━─╸•·", r) {
					bar = false
					break
				}
			}
			if !bar {
				return nil, errors.New("unrecognized usage content")
			}
		}
		p := claudePercent.FindAllStringSubmatch(section, -1)
		if len(p) != 1 {
			return nil, errors.New("percentage invalid")
		}
		used, _ := strconv.Atoi(p[0][1])
		if used > 100 {
			return nil, errors.New("percentage invalid")
		}
		r := claudeReset.FindAllStringSubmatch(section, -1)
		if len(r) > 1 {
			return nil, errors.New("ambiguous reset")
		}
		var reset *time.Time
		var err error
		if len(r) == 1 {
			reset, err = claudeTime(r[0][1], now, i == 1)
			if err != nil {
				return nil, err
			}
		} else if i == 1 || used != 0 {
			return nil, errors.New("reset missing")
		}
		window, minutes := "session", 300
		if i == 1 {
			window, minutes = "weekly", 10080
		}
		out = append(out, Measurement{Provider: "claude", Kind: "subscription", Bucket: "claude", Window: window, WindowMinutes: minutes, Unit: "percent", Used: float64(used), Remaining: float64(100 - used), ResetsAt: reset, CollectedAt: now.UTC(), Provenance: "Claude Code /usage (rounded display)"})
	}
	return out, nil
}

// killClaudeDescendants only targets processes that are descendants of the
// private tmux pane. Children may create their own process groups.
func killClaudeDescendants(root int) {
	entries, err := os.ReadDir("/proc")
	if err != nil {
		return
	}
	children := make(map[int][]int)
	for _, entry := range entries {
		pid, err := strconv.Atoi(entry.Name())
		if err != nil || pid <= 1 {
			continue
		}
		b, err := os.ReadFile(filepath.Join("/proc", entry.Name(), "stat"))
		if err != nil {
			continue
		}
		end := strings.LastIndexByte(string(b), ')')
		if end < 0 {
			continue
		}
		fields := strings.Fields(string(b[end+1:]))
		if len(fields) < 2 {
			continue
		}
		parent, err := strconv.Atoi(fields[1])
		if err == nil {
			children[parent] = append(children[parent], pid)
		}
	}
	var killChildren func(int)
	killChildren = func(parent int) {
		for _, pid := range children[parent] {
			killChildren(pid)
			_ = syscall.Kill(pid, syscall.SIGKILL)
		}
	}
	killChildren(root)
}

// Session membership survives a parent's exit and is isolated from the Hub.
func killClaudeSession(session int) {
	if session <= 1 {
		return
	}
	entries, err := os.ReadDir("/proc")
	if err != nil {
		return
	}
	for _, entry := range entries {
		pid, err := strconv.Atoi(entry.Name())
		if err != nil || pid <= 1 {
			continue
		}
		b, err := os.ReadFile(filepath.Join("/proc", entry.Name(), "stat"))
		if err != nil {
			continue
		}
		end := strings.LastIndexByte(string(b), ')')
		if end < 0 {
			continue
		}
		fields := strings.Fields(string(b[end+1:]))
		if len(fields) < 4 {
			continue
		}
		sid, err := strconv.Atoi(fields[3])
		if err == nil && sid == session {
			_ = syscall.Kill(pid, syscall.SIGKILL)
		}
	}
}

func collectClaude(ctx context.Context, binary, dir string) (Observation, error) {
	if !filepath.IsAbs(dir) || privateDir(dir, false) != nil {
		return Observation{}, errors.New("profile unavailable")
	}
	unlock, err := lockManagedHome(dir)
	if err != nil {
		return Observation{}, errors.New("profile busy")
	}
	defer unlock()
	binary, err = exec.LookPath(binary)
	if err != nil {
		return Observation{}, errors.New("binary unavailable")
	}
	binary, err = filepath.Abs(binary)
	if err != nil {
		return Observation{}, err
	}
	before, err := claudeIdentity(ctx, binary, dir)
	if err != nil {
		return Observation{}, err
	}
	work := filepath.Join(dir, "work")
	if privateDir(work, false) != nil {
		return Observation{}, errors.New("work directory unavailable")
	}
	tmp, err := os.MkdirTemp("", "zanryo-claude-pty-")
	if err != nil {
		return Observation{}, err
	}
	defer os.RemoveAll(tmp)
	sock := filepath.Join(tmp, "socket")
	paneSession := 0
	defer func() {
		cleanupCtx, cancel := context.WithTimeout(context.Background(), time.Second)
		defer cancel()
		if paneSession > 1 {
			killClaudeDescendants(paneSession)
			killClaudeSession(paneSession)
		}
		pane := exec.CommandContext(cleanupCtx, "tmux", "-S", sock, "display-message", "-p", "-t", "collect", "#{pane_pid}")
		pane.WaitDelay = 100 * time.Millisecond
		b, e := pane.Output()
		if e == nil {
			pid, e := strconv.Atoi(strings.TrimSpace(string(b)))
			if e == nil && pid > 1 {
				pgid, e := syscall.Getpgid(pid)
				if e == nil && pgid == pid {
					killClaudeDescendants(pid)
					_ = syscall.Kill(-pgid, syscall.SIGKILL)
				}
			}
		}
		cmd := exec.CommandContext(cleanupCtx, "tmux", "-S", sock, "kill-server")
		cmd.WaitDelay = 100 * time.Millisecond
		_ = cmd.Run()
	}()
	tmux := func(args ...string) ([]byte, error) {
		cmd := exec.CommandContext(ctx, "tmux", append([]string{"-S", sock, "-f", "/dev/null"}, args...)...)
		cmd.Dir = work
		cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + dir, "LANG=C.UTF-8", "TZ=UTC"}
		cmd.WaitDelay = 200 * time.Millisecond
		return cmd.Output()
	}
	created, err := tmux("new-session", "-d", "-P", "-F", "#{pane_pid}", "-s", "collect", "-x", "100", "-y", "50", "env", "CLAUDE_CONFIG_DIR="+dir, "HOME="+dir, "TZ=UTC", "LANG=C.UTF-8", binary)
	paneSession, _ = strconv.Atoi(strings.TrimSpace(string(created)))
	if err != nil {
		return Observation{}, errors.New("terminal unavailable")
	}

	for {
		if ctx.Err() != nil {
			return Observation{}, errors.New("startup timeout")
		}
		b, e := tmux("capture-pane", "-p", "-t", "collect")
		if e != nil {
			return Observation{}, e
		}
		if strings.Contains(string(b), "❯") && !strings.Contains(string(b), "trust this folder") {
			break
		}
		time.Sleep(100 * time.Millisecond)
	}
	if _, err = tmux("send-keys", "-t", "collect", "/usage", "Enter"); err != nil {
		return Observation{}, err
	}
	refresh := false
	for {
		if ctx.Err() != nil {
			return Observation{}, errors.New("usage timeout")
		}
		b, e := tmux("capture-pane", "-p", "-t", "collect")
		if e != nil {
			return Observation{}, e
		}
		screen := string(b)
		if strings.Contains(screen, "Refreshing") {
			refresh = true
		}
		if claudeRefreshFailure(screen) {
			return Observation{}, errors.New("refresh failed")
		}
		if refresh && !strings.Contains(screen, "Refreshing") && strings.Contains(screen, "Esc to cancel") {
			ms, e := parseClaudeScreen(screen, time.Now().UTC())
			if e != nil {
				return Observation{}, e
			}
			after, e := claudeIdentity(ctx, binary, dir)
			if e != nil || before != after {
				return Observation{}, errors.New("identity changed")
			}
			return Observation{Measurements: ms, identity: before}, nil
		}
		time.Sleep(50 * time.Millisecond)
	}
}
func (s *Service) pollClaude(ctx context.Context) {
	c := s.C
	s.setManagedVerified(c.ClaudeSpace, c.ClaudeSource, false)
	if !s.Store.Active(c.ClaudeSpace) {
		return
	}
	fail := func() {
		_ = s.Store.Failure(c.ClaudeSpace, c.ClaudeSource, c.ClaudeLabel, "claude", "hub", "Claude collection failed")
	}
	if err := s.bindClaudeProfile(); err != nil {
		fail()
		return
	}
	cctx, cancel := context.WithTimeout(ctx, c.Timeout)
	defer cancel()
	obs, err := collectClaude(cctx, c.ClaudeBinary, c.ClaudeConfigDir)
	if err != nil {
		if ctx.Err() == nil {
			fail()
		}
		return
	}
	alias, err := s.Store.IdentityAlias(c.ClaudeSpace, obs.identity)
	if err != nil {
		fail()
		return
	}
	pin := "claude_identity/" + c.ClaudeSpace + "/" + c.ClaudeSource
	res, err := s.Store.db.Exec(`INSERT INTO meta(name,value) VALUES(?,?) ON CONFLICT(name) DO UPDATE SET value=excluded.value WHERE value=excluded.value`, pin, alias)
	if err != nil {
		fail()
		return
	}
	n, err := res.RowsAffected()
	if err != nil || n != 1 {
		fail()
		return
	}
	at := obs.Measurements[0].CollectedAt
	for i := range obs.Measurements {
		obs.Measurements[i].Account = alias
		obs.Measurements[i].Source = c.ClaudeSource
		obs.Measurements[i].Origin = "hub"
	}
	event, err := randomHex(16)
	if err != nil {
		fail()
		return
	}
	data, _ := json.Marshal(obs.Measurements)
	sum := sha256.Sum256(data)
	_, latest, err := s.Store.SaveObservation(c.ClaudeSpace, c.ClaudeSource, c.ClaudeLabel, "claude", "hub", event, at, obs.Measurements, sum[:], c.Retention)
	if err != nil {
		fail()
		return
	}
	s.setManagedVerified(c.ClaudeSpace, c.ClaudeSource, true)
	if latest {
		for _, m := range obs.Measurements {
			s.notify(ctx, c.ClaudeSpace, m)
		}
	}
}
