package hub

import (
	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"syscall"
	"time"
)

func claudeIdentity(ctx context.Context, binary, dir string) (string, error) {
	cmd := exec.CommandContext(ctx, binary, "auth", "status")
	cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + dir, "CLAUDE_CONFIG_DIR=" + dir, "LANG=C.UTF-8", "TZ=UTC"}
	b, err := cmd.Output()
	if err != nil || len(b) > 16384 {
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

var claudePercent = regexp.MustCompile(`\b([0-9]{1,3})% used\b`)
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
func parseClaudeScreen(screen string, now time.Time) ([]Measurement, error) {
	if strings.Contains(screen, "Refreshing") || strings.Contains(screen, "could not refresh") || strings.Contains(screen, "last-known") || !strings.Contains(screen, "Esc to cancel") {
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
	if strings.Contains(b[1], "Current week (") {
		return nil, errors.New("additional window unsupported")
	}
	sections := []string{b[0], strings.SplitN(b[1], "Usage credits", 2)[0]}
	out := []Measurement{}
	for i, section := range sections {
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
	tmux := func(args ...string) ([]byte, error) {
		cmd := exec.CommandContext(ctx, "tmux", append([]string{"-S", sock, "-f", "/dev/null"}, args...)...)
		cmd.Dir = work
		cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + dir, "LANG=C.UTF-8", "TZ=UTC"}
		return cmd.Output()
	}
	if _, err = tmux("new-session", "-d", "-s", "collect", "-x", "100", "-y", "50", "env", "CLAUDE_CONFIG_DIR="+dir, "HOME="+dir, "TZ=UTC", "LANG=C.UTF-8", binary); err != nil {
		return Observation{}, errors.New("terminal unavailable")
	}
	defer func() { cmd := exec.Command("tmux", "-S", sock, "kill-server"); _ = cmd.Run() }()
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
		if strings.Contains(screen, "could not refresh") || strings.Contains(screen, "last-known") {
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
