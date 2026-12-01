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
	"path/filepath"
	"strings"
	"syscall"
	"time"
)

// grokIdentity is kept only in memory. The calling service pseudonymizes it.
func grokIdentity(data json.RawMessage) (string, error) {
	var v struct {
		Method    string `json:"methodId"`
		Principal string `json:"principalId"`
		Team      string `json:"teamId"`
	}
	if json.Unmarshal(data, &v) != nil {
		return "", errors.New("grok authentication response invalid")
	}
	if v.Method == "" {
		return "", errors.New("grok subscription session missing or expired")
	}
	if v.Method != "cached_token" {
		return "", errors.New("grok subscription session required; API or unknown authentication rejected")
	}
	if strings.TrimSpace(v.Principal) == "" || len(v.Principal) > 1024 || len(v.Team) > 1024 {
		return "", errors.New("grok subscription identity unavailable")
	}
	id, _ := json.Marshal([]string{"grok", v.Principal, v.Team})
	return string(id), nil
}

func parseGrokBilling(data json.RawMessage, now time.Time) ([]Measurement, error) {
	var v struct {
		Config *struct {
			Used   *float64 `json:"creditUsagePercent"`
			Period *struct {
				Type  string `json:"type"`
				Start string `json:"start"`
				End   string `json:"end"`
			} `json:"currentPeriod"`
		} `json:"config"`
	}
	if json.Unmarshal(data, &v) != nil || v.Config == nil {
		return nil, errors.New("grok quota unavailable")
	}
	// xAI omits a zero usage (a fresh period, nothing used yet): accept that only when the
	// response still describes the current period, so an empty config stays an error.
	used := 0.0
	if v.Config.Used != nil {
		used = *v.Config.Used
	} else if v.Config.Period == nil || v.Config.Period.End == "" {
		return nil, errors.New("grok quota unavailable")
	}
	if math.IsNaN(used) || math.IsInf(used, 0) || used < 0 || used > 100 {
		return nil, errors.New("grok quota unavailable")
	}
	m := Measurement{Provider: "grok", Kind: "subscription", Bucket: "grok_included", Window: "period", Unit: "percent", Used: used, Remaining: 100 - used, CollectedAt: now.UTC(), Provenance: "Grok ACP billing"}
	if p := v.Config.Period; p != nil {
		switch p.Type {
		case "USAGE_PERIOD_TYPE_WEEKLY":
			m.Window = "weekly"
		case "USAGE_PERIOD_TYPE_MONTHLY":
			m.Window = "monthly"
		}
		start, e1 := time.Parse(time.RFC3339Nano, p.Start)
		end, e2 := time.Parse(time.RFC3339Nano, p.End)
		if e2 == nil {
			end = end.UTC()
			if end.Before(now.AddDate(-1, 0, 0)) || end.After(now.AddDate(10, 0, 0)) {
				return nil, errors.New("invalid grok reset")
			}
			m.ResetsAt = &end
		}
		if e1 == nil && e2 == nil {
			d := end.Sub(start)
			if d > 0 && d%time.Minute == 0 && d/time.Minute <= 5256000 {
				m.WindowMinutes = int(d / time.Minute)
			}
		}
	}
	return []Measurement{m}, nil
}

type grokRPC struct {
	in  io.Writer
	out *bufio.Scanner
}

func (r *grokRPC) request(id int, method string, params any) (json.RawMessage, error) {
	data, _ := json.Marshal(map[string]any{"jsonrpc": "2.0", "id": id, "method": method, "params": params})
	if _, err := r.in.Write(append(data, '\n')); err != nil {
		return nil, errors.New("grok write failed")
	}
	for i := 0; i < 100 && r.out.Scan(); i++ {
		var response struct {
			ID     *int            `json:"id"`
			Result json.RawMessage `json:"result"`
			Error  *struct {
				Code int `json:"code"`
			} `json:"error"`
		}
		if json.Unmarshal(r.out.Bytes(), &response) != nil {
			return nil, errors.New("invalid grok protocol")
		}
		if response.ID == nil || *response.ID != id {
			continue
		}
		if response.Error != nil {
			if response.Error.Code == -32601 {
				return nil, errors.New("grok method unsupported")
			}
			return nil, errors.New("grok request refused")
		}
		if len(response.Result) == 0 || string(response.Result) == "null" {
			return nil, errors.New("empty grok response")
		}
		return response.Result, nil
	}
	return nil, errors.New("grok response unavailable or too large")
}

// collectGrok starts an ephemeral control client; it never invokes a model.
func collectGrok(ctx context.Context, binary, profileDir string) (Observation, error) {
	if binary == "" || !filepath.IsAbs(profileDir) {
		return Observation{}, errors.New("grok binary or profile invalid")
	}
	binary, err := exec.LookPath(binary)
	if err != nil {
		return Observation{}, errors.New("grok binary unavailable")
	}
	binary, err = filepath.Abs(binary)
	if err != nil {
		return Observation{}, errors.New("grok binary path invalid")
	}
	work, err := os.MkdirTemp("", "zanryo-grok-")
	if err != nil {
		return Observation{}, errors.New("grok work directory unavailable")
	}
	defer os.RemoveAll(work)
	ctx, cancel := context.WithTimeout(ctx, 60*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, binary, "agent", "--no-leader", "stdio")
	cmd.Dir = work
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + profileDir, "GROK_HOME=" + profileDir, "GROK_DISABLE_AUTOUPDATER=1", "LANG=C.UTF-8", "TZ=UTC"}
	cmd.Stderr = io.Discard
	cmd.WaitDelay = 200 * time.Millisecond
	in, err := cmd.StdinPipe()
	if err != nil {
		return Observation{}, errors.New("grok stdin unavailable")
	}
	out, err := cmd.StdoutPipe()
	if err != nil {
		return Observation{}, errors.New("grok stdout unavailable")
	}
	if err = cmd.Start(); err != nil {
		return Observation{}, errors.New("grok start failed")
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
	if _, err = rpc.request(1, "initialize", map[string]any{"protocolVersion": 1, "clientCapabilities": map[string]any{"fs": map[string]bool{"readTextFile": false, "writeTextFile": false}, "terminal": false}, "clientInfo": map[string]string{"name": "zanryo", "version": "0.1.0"}}); err != nil {
		return Observation{}, err
	}
	first, err := rpc.request(2, "_x.ai/auth/info", map[string]any{})
	if err != nil {
		return Observation{}, err
	}
	identity, err := grokIdentity(first)
	if err != nil {
		return Observation{}, err
	}
	data, err := rpc.request(3, "_x.ai/billing", map[string]any{})
	if err != nil {
		return Observation{}, err
	}
	last, err := rpc.request(4, "_x.ai/auth/info", map[string]any{})
	if err != nil {
		return Observation{}, err
	}
	after, err := grokIdentity(last)
	if err != nil || after != identity {
		return Observation{}, errors.New("grok identity changed")
	}
	measurements, err := parseGrokBilling(data, time.Now())
	if err != nil {
		return Observation{}, fmt.Errorf("grok quota: %w", err)
	}
	return Observation{Measurements: measurements, identity: identity}, nil
}
