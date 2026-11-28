//go:build linux

package hub

import (
	"bufio"
	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"math"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"
)

const claudeUsageRequest = `{"type":"control_request","request_id":"quota","request":{"subtype":"get_usage","skip_behaviors":true}}` + "\n"
const claudeUsageOutputLimit = 1 << 20

func collectClaudeStructured(ctx context.Context, binary, dir string) (Observation, error) {
	result, err := superviseClaude(ctx, "structured", binary, dir)
	if err != nil {
		return Observation{}, err
	}
	return Observation{Measurements: result.Measurements, identity: result.Identity}, nil
}

func claudeStructuredCommand(ctx context.Context, binary, profile, work string, args ...string) *exec.Cmd {
	cmd := exec.CommandContext(ctx, binary, args...)
	cmd.Dir = work
	cmd.Env = []string{
		"PATH=" + os.Getenv("PATH"), "HOME=" + profile, "CLAUDE_CONFIG_DIR=" + profile,
		"LANG=C.UTF-8", "TZ=UTC", "DISABLE_AUTOUPDATER=1",
		// Targeted opt-outs only: CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC also
		// blocks the usage fetch, so get_usage returns `rate_limits: null`.
		"DISABLE_TELEMETRY=1", "DISABLE_ERROR_REPORTING=1",
	}
	cmd.Stderr = io.Discard
	cmd.WaitDelay = 200 * time.Millisecond
	return cmd
}

func claudeStructuredIdentity(ctx context.Context, binary, profile, work string) (string, error) {
	cmd := claudeStructuredCommand(ctx, binary, profile, work, "--safe-mode", "auth", "status", "--json")
	var output claudeLimitedOutput
	cmd.Stdout = struct{ io.Writer }{&output}
	runErr := cmd.Run()
	var auth struct {
		LoggedIn   bool   `json:"loggedIn"`
		AuthMethod string `json:"authMethod"`
		Email      string `json:"email"`
		Org        string `json:"orgId"`
	}
	if output.overflow || json.Unmarshal(output.Bytes(), &auth) != nil {
		return "", errors.New("Claude authentication status unavailable")
	}
	if !auth.LoggedIn || auth.AuthMethod != "claude.ai" {
		return "", errors.New("Claude subscription session missing or expired")
	}
	if runErr != nil || strings.TrimSpace(auth.Email) == "" || strings.TrimSpace(auth.Org) == "" {
		return "", errors.New("Claude subscription identity unavailable")
	}
	id, _ := json.Marshal([]string{"claude", auth.Email, auth.Org})
	return string(id), nil
}

// The caller is the isolated supervisor, which locks the profile and reaps
// descendants before publishing an observation.
func collectClaudeStructuredUnsupervised(ctx context.Context, binary, profile string) (Observation, error) {
	path, err := exec.LookPath(binary)
	if err != nil {
		return Observation{}, errors.New("Claude Code CLI unavailable")
	}
	path, err = filepath.Abs(path)
	if err != nil {
		return Observation{}, errors.New("Claude Code CLI path invalid")
	}
	work, err := os.MkdirTemp("", "zanryo-claude-structured-")
	if err != nil {
		return Observation{}, errors.New("Claude work directory unavailable")
	}
	defer os.RemoveAll(work)
	before, err := claudeStructuredIdentity(ctx, path, profile, work)
	if err != nil {
		return Observation{}, err
	}
	cmd := claudeStructuredCommand(ctx, path, profile, work, "--print", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--safe-mode", "--strict-mcp-config", "--mcp-config", `{"mcpServers":{}}`, "--no-session-persistence", "--no-chrome", "--model", "haiku")
	cmd.Stdin = strings.NewReader(claudeUsageRequest)
	stdout, err := cmd.StdoutPipe()
	if err != nil {
		return Observation{}, errors.New("Claude quota pipe unavailable")
	}
	if err = cmd.Start(); err != nil {
		stdout.Close()
		return Observation{}, errors.New("Claude Code CLI unavailable")
	}
	stop := context.AfterFunc(ctx, func() { _ = stdout.Close() })
	rows, err := parseClaudeUsageStream(stdout, time.Now().UTC())
	stop()
	// A supported one-shot control request exits after stdin closes. Discard
	// the observation if the process fails or cannot be confirmed to stop.
	if err != nil {
		_ = cmd.Process.Kill()
	}
	_ = stdout.Close()
	waitErr := cmd.Wait()
	if err != nil {
		return Observation{}, err
	}
	if waitErr != nil {
		return Observation{}, errors.New("Claude quota process failed")
	}
	after, err := claudeStructuredIdentity(ctx, path, profile, work)
	if err != nil || before != after {
		return Observation{}, errors.New("Claude identity changed during collection")
	}
	return Observation{Measurements: rows, identity: before}, nil
}

type claudeUsageScope struct {
	Name string `json:"display_name"`
}

type claudeUsageRow struct {
	Kind    string     `json:"kind"`
	Group   string     `json:"group"`
	Percent *float64   `json:"percent"`
	Reset   *time.Time `json:"resets_at"`
	Scope   *struct {
		Model   *claudeUsageScope `json:"model"`
		Surface *claudeUsageScope `json:"surface"`
	} `json:"scope"`
}

func parseClaudeUsageStream(r io.Reader, now time.Time) ([]Measurement, error) {
	output := &io.LimitedReader{R: r, N: claudeUsageOutputLimit + 1}
	s := bufio.NewScanner(output)
	s.Buffer(make([]byte, 4096), claudeUsageOutputLimit+1)
	var response json.RawMessage
	for s.Scan() {
		var event struct {
			Type     string `json:"type"`
			Response struct {
				Subtype string          `json:"subtype"`
				ID      string          `json:"request_id"`
				Data    json.RawMessage `json:"response"`
			} `json:"response"`
		}
		if json.Unmarshal(s.Bytes(), &event) != nil {
			return nil, errors.New("Claude quota protocol invalid")
		}
		if event.Type != "control_response" || event.Response.ID != "quota" {
			continue
		}
		if event.Response.Subtype != "success" || len(response) != 0 || len(event.Response.Data) == 0 {
			return nil, errors.New("Claude structured quota method unavailable")
		}
		response = event.Response.Data
	}
	if output.N == 0 {
		return nil, errors.New("Claude quota output too large")
	}
	if s.Err() != nil || len(response) == 0 {
		return nil, errors.New("Claude structured quota response missing or unreadable")
	}
	return parseClaudeUsageResponse(response, now)
}

func claudeScopedBucket(scopeType, name string) (string, error) {
	name = strings.TrimSpace(name)
	if name == "" || len(name) > 128 {
		return "", errors.New("Claude scoped quota identity invalid")
	}
	slug := strings.ToLower(strings.Join(strings.FieldsFunc(name, func(c rune) bool {
		return !(c >= 'a' && c <= 'z' || c >= 'A' && c <= 'Z' || c >= '0' && c <= '9')
	}), "-"))
	if slug == "" || len(slug) > 40 {
		hash := sha256.Sum256([]byte(name))
		slug = fmt.Sprintf("%x", hash[:8])
	}
	return "claude-" + scopeType + "-" + slug, nil
}

func parseClaudeUsageResponse(data []byte, now time.Time) ([]Measurement, error) {
	var body struct {
		Available bool `json:"rate_limits_available"`
		Limits    *struct {
			Rows []claudeUsageRow `json:"limits"`
		} `json:"rate_limits"`
	}
	if json.Unmarshal(data, &body) != nil {
		return nil, errors.New("Claude structured quota response invalid")
	}
	if !body.Available {
		return nil, errors.New("Claude subscription quota access unavailable for this profile")
	}
	if body.Limits == nil || len(body.Limits.Rows) == 0 {
		// Claude 2.1.289 strips limits[] when it seeds the response from
		// stale data. Legacy five_hour / seven_day fields have no such signal.
		return nil, errors.New("Claude current subscription quota rows unavailable")
	}
	if len(body.Limits.Rows) > 64 {
		return nil, errors.New("too many Claude quota rows")
	}
	var rows []Measurement
	seen := map[[2]string]bool{}
	for _, row := range body.Limits.Rows {
		if row.Percent == nil {
			continue
		}
		bucket, window, minutes := "claude", "weekly", 10080
		switch {
		case row.Kind == "session" && row.Group == "session":
			window, minutes = "session", 300
		case row.Kind == "weekly_all" && row.Group == "weekly":
		case row.Kind == "weekly_scoped" && row.Group == "weekly":
			if row.Scope == nil || (row.Scope.Model == nil) == (row.Scope.Surface == nil) {
				continue
			}
			var err error
			if row.Scope.Model != nil {
				bucket, err = claudeScopedBucket("model", row.Scope.Model.Name)
			} else {
				bucket, err = claudeScopedBucket("surface", row.Scope.Surface.Name)
			}
			if err != nil {
				return nil, err
			}
		default:
			continue
		}
		used := *row.Percent
		key := [2]string{bucket, window}
		if math.IsNaN(used) || used < 0 || used > 100 || seen[key] || len(rows) == 32 {
			return nil, errors.New("Claude quota row invalid or ambiguous")
		}
		seen[key] = true
		if row.Reset != nil && (row.Reset.Before(now.AddDate(-1, 0, 0)) || row.Reset.After(now.AddDate(10, 0, 0))) {
			return nil, errors.New("Claude quota reset out of range")
		}
		rows = append(rows, Measurement{
			Provider: "claude", Kind: "subscription", Bucket: bucket, Window: window,
			WindowMinutes: minutes, Unit: "percent", Used: used, Remaining: 100 - used,
			ResetsAt: row.Reset, CollectedAt: now, Provenance: "Claude Code get_usage (server quota rows)",
		})
	}
	if len(rows) == 0 {
		return nil, errors.New("no supported Claude subscription quota windows")
	}
	return rows, nil
}
