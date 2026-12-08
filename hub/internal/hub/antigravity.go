package hub

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"math"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"time"
)

const agyOutputLimit = 1 << 20

var (
	errAgyEligibility = errors.New("Access to Antigravity denied. Check the status of your Google account in the official Antigravity app, then retry collection.")
	errAgyAuth        = errors.New("Antigravity sign-in required; authenticate agy in the Hub profile")
	errAgyNoQuota     = errors.New("no Antigravity subscription quota available")
)

func checkAgySettings(home string) error {
	path := filepath.Join(home, ".gemini", "antigravity-cli", "settings.json")
	info, err := os.Lstat(path)
	if errors.Is(err, os.ErrNotExist) {
		return nil
	}
	if err != nil || !info.Mode().IsRegular() || info.Size() > agyOutputLimit {
		return errors.New("Antigravity settings unreadable")
	}
	file, err := os.Open(path)
	if err != nil {
		return errors.New("Antigravity settings unreadable")
	}
	defer file.Close()
	data, err := io.ReadAll(io.LimitReader(file, agyOutputLimit+1))
	if err != nil || len(data) > agyOutputLimit {
		return errors.New("Antigravity settings unreadable")
	}
	var settings map[string]json.RawMessage
	if json.Unmarshal(bytes.TrimPrefix(data, []byte("\xef\xbb\xbf")), &settings) != nil || settings == nil {
		return errors.New("Antigravity settings invalid")
	}
	for key, value := range settings {
		switch {
		case strings.EqualFold(key, "disableSlashCommands"):
			if key != "disableSlashCommands" || !bytes.Equal(value, []byte("false")) {
				return errors.New("Antigravity slash commands must be enabled for quota reads")
			}
		case strings.EqualFold(key, "modelProvider"):
			if key != "modelProvider" || !bytes.Equal(value, []byte(`""`)) {
				return errors.New("Antigravity quotas require a Google account")
			}
		}
	}
	return nil
}

func supportedAgyVersion(stdout []byte) bool {
	parts := strings.Split(strings.TrimPrefix(strings.TrimSpace(string(stdout)), "v"), ".")
	if len(parts) != 3 {
		return false
	}
	var version [3]uint64
	for i, part := range parts {
		value, err := strconv.ParseUint(part, 10, 32)
		if err != nil {
			return false
		}
		version[i] = value
	}
	return version[0] == 1 &&
		(version[1] > 1 || version[1] == 1 && version[2] >= 11) &&
		(version[1] < 5 || version[1] == 5 && version[2] <= 2)
}

func agyDiagnosis(text string) error {
	text = strings.ToLower(text)
	if strings.Contains(text, "eligibility check failed") || strings.Contains(text, "your current account is not eligible for antigravity") {
		return errAgyEligibility
	}
	for _, phrase := range []string{"please sign in", "not logged into", "authentication required", "login required", "credentials have expired"} {
		if strings.Contains(text, phrase) {
			return errAgyAuth
		}
	}
	if strings.Contains(text, "no quota summary") || strings.Contains(text, "do not have per-model quotas") {
		return errAgyNoQuota
	}
	return nil
}

func parseAgyUsage(data []byte, now time.Time) ([]Measurement, error) {
	var usage struct {
		Status   string
		NumTurns *int `json:"num_turns"`
		Error    string
		Response string
		Command  *struct {
			Name string
			Data struct {
				Groups []struct {
					Buckets []struct {
						ID        string
						Window    string
						Remaining *float64 `json:"remaining_fraction"`
						Reset     string   `json:"reset_time"`
					}
				}
			}
		}
	}
	if err := json.Unmarshal(data, &usage); err != nil {
		if diagnosis := agyDiagnosis(string(data)); diagnosis != nil {
			return nil, diagnosis
		}
		return nil, errors.New("invalid Antigravity quota response")
	}
	if usage.Status != "SUCCESS" {
		if diagnosis := agyDiagnosis(usage.Error + "\n" + usage.Response); diagnosis != nil {
			return nil, diagnosis
		}
		return nil, errors.New("Antigravity quota read refused")
	}
	if usage.NumTurns == nil || *usage.NumTurns != 0 || usage.Command == nil || usage.Command.Name != "usage" || usage.Command.Data.Groups == nil {
		if diagnosis := agyDiagnosis(usage.Response); diagnosis != nil {
			return nil, diagnosis
		}
		return nil, errors.New("unsupported Antigravity quota response")
	}
	var windows []Measurement
	seen := make(map[[2]string]bool)
	for _, group := range usage.Command.Data.Groups {
		for _, bucket := range group.Buckets {
			if bucket.Remaining == nil {
				continue
			}
			window := bucket.Window
			if window == "" {
				window = "period"
			}
			pool := strings.TrimSuffix(bucket.ID, "-"+window)
			remaining := *bucket.Remaining
			key := [2]string{pool, window}
			if !validID(bucket.ID) || !validID(pool) || !validID(window) ||
				math.IsNaN(remaining) || remaining < 0 || remaining > 1 || seen[key] || len(windows) >= 32 {
				return nil, errors.New("invalid or duplicate Antigravity quota window")
			}
			seen[key] = true
			m := Measurement{
				Provider: "antigravity", Kind: "subscription", Bucket: pool, Window: window,
				Unit: "percent", Used: (1 - remaining) * 100, Remaining: remaining * 100,
				CollectedAt: now.UTC(), Provenance: "Antigravity CLI /usage",
			}
			switch window {
			case "5h":
				m.WindowMinutes = 300
			case "weekly":
				m.WindowMinutes = 10080
			}
			if bucket.Reset != "" {
				reset, err := time.Parse(time.RFC3339Nano, bucket.Reset)
				if err != nil || reset.Before(now.Add(-365*24*time.Hour)) || reset.After(now.Add(3650*24*time.Hour)) {
					return nil, errors.New("invalid Antigravity quota reset")
				}
				reset = reset.UTC()
				m.ResetsAt = &reset
			}
			windows = append(windows, m)
		}
	}
	if len(windows) == 0 {
		return nil, errAgyNoQuota
	}
	return windows, nil
}

type agyOutput struct {
	data         bytes.Buffer
	stop         context.CancelFunc
	overflow     bool
	detectSignIn bool
	signInPrompt bool
}

func (b *agyOutput) Write(p []byte) (int, error) {
	if len(p) > agyOutputLimit-b.data.Len() {
		b.overflow = true
		b.stop()
		return 0, errors.New("Antigravity CLI output too large")
	}
	const prompt = "Authentication required. Please visit the URL to log in:"
	from := max(0, b.data.Len()-len(prompt)+1)
	n, err := b.data.Write(p)
	if b.detectSignIn && bytes.Contains(b.data.Bytes()[from:], []byte(prompt)) {
		b.signInPrompt = true
		b.stop()
	}
	return n, err
}

func runAgy(ctx context.Context, binary, home, dir string, args ...string) ([]byte, error) {
	runCtx, cancel := context.WithCancel(ctx)
	defer cancel()
	cmd := exec.CommandContext(runCtx, binary, args...)
	cmd.Dir = dir
	cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + home, "LANG=C.UTF-8", "TZ=UTC", "AGY_CLI_DISABLE_AUTO_UPDATE=true"}
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true, Pdeathsig: syscall.SIGKILL}
	killGroup := func() error {
		err := syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL)
		if errors.Is(err, syscall.ESRCH) {
			return os.ErrProcessDone
		}
		return err
	}
	cmd.Cancel = killGroup
	cmd.WaitDelay = 250 * time.Millisecond
	stdout := &agyOutput{stop: cancel}
	stderr := &agyOutput{stop: cancel, detectSignIn: len(args) > 0 && args[0] == "-p"}
	cmd.Stdout, cmd.Stderr = stdout, stderr
	err := cmd.Start()
	if err == nil {
		err = cmd.Wait()
		// WaitDelay bounds pipe draining when the CLI exits ahead of its descendants.
		_ = killGroup()
	}
	if stdout.overflow || stderr.overflow {
		return nil, errors.New("Antigravity CLI output too large")
	}
	if stderr.signInPrompt {
		return nil, errAgyAuth
	}
	if err != nil {
		if diagnosis := agyDiagnosis(stderr.data.String() + "\n" + stdout.data.String()); diagnosis != nil {
			return nil, diagnosis
		}
		if errors.Is(ctx.Err(), context.DeadlineExceeded) {
			return nil, errors.New("Antigravity quota read timed out")
		}
		if ctx.Err() != nil {
			return nil, errors.New("Antigravity quota read cancelled")
		}
		return nil, errors.New("Antigravity CLI failed")
	}
	return stdout.data.Bytes(), nil
}

func collectAntigravity(ctx context.Context, binary, profileDir string) (Observation, error) {
	if binary == "" || !filepath.IsAbs(profileDir) {
		return Observation{}, errors.New("Antigravity CLI or Hub profile not configured")
	}
	path, err := exec.LookPath(binary)
	if err != nil {
		return Observation{}, errors.New("Antigravity CLI missing")
	}
	path, err = filepath.Abs(path)
	if err != nil {
		return Observation{}, errors.New("Antigravity CLI path invalid")
	}
	home, err := filepath.EvalSymlinks(profileDir)
	if err != nil {
		return Observation{}, errors.New("Antigravity Hub profile unavailable")
	}
	if info, err := os.Stat(home); err != nil || !info.IsDir() {
		return Observation{}, errors.New("Antigravity Hub profile unavailable")
	}
	if _, ok := ctx.Deadline(); !ok {
		var cancel context.CancelFunc
		ctx, cancel = context.WithTimeout(ctx, 20*time.Second)
		defer cancel()
	}
	dir, err := os.MkdirTemp("", "zanryo-agy-")
	if err != nil {
		return Observation{}, errors.New("Antigravity working directory unavailable")
	}
	defer os.RemoveAll(dir)
	version, err := runAgy(ctx, path, home, dir, "--version")
	if err != nil {
		return Observation{}, err
	}
	if !supportedAgyVersion(version) {
		return Observation{}, errors.New("unsupported Antigravity CLI version; Zanryo supports agy 1.1.11 through 1.5.2")
	}
	if err := checkAgySettings(home); err != nil {
		return Observation{}, err
	}
	data, err := runAgy(ctx, path, home, dir, "-p", "/usage", "--output-format", "json")
	if err != nil {
		return Observation{}, err
	}
	windows, err := parseAgyUsage(data, time.Now())
	if err != nil {
		return Observation{}, err
	}
	// This identifies the profile, since the quota envelope does not expose an account.
	return Observation{Measurements: windows, identity: "antigravity\x00" + home}, nil
}
