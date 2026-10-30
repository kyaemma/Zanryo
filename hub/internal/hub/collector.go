package hub

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"io"
	"math"
	"os"
	"os/exec"
	"sort"
	"strings"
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
	WindowMinutes int        `json:"window_minutes"`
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

func collectCodex(ctx context.Context, binary, home string) (Observation, error) {
	cmd := exec.CommandContext(ctx, binary, "app-server", "--listen", "stdio://")
	if home != "" {
		cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + home, "CODEX_HOME=" + home, "LANG=C.UTF-8"}
	}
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
	defer func() {
		in.Close()
		if cmd.Process != nil {
			_ = cmd.Process.Kill()
		}
		_ = cmd.Wait()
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
				return nil, errors.New("invalid codex protocol response")
			}
			if msg.ID == nil || *msg.ID != id {
				continue
			}
			if len(msg.Error) > 0 && string(msg.Error) != "null" {
				return nil, errors.New("codex RPC failed (authentication, rate limit or protocol)")
			}
			if len(msg.Result) == 0 || string(msg.Result) == "null" {
				return nil, errors.New("empty codex RPC response")
			}
			return msg.Result, nil
		}
		return nil, errors.New("codex process ended or timed out")
	}
	if err = request(`{"id":1,"method":"initialize","params":{"clientInfo":{"name":"zanryo_hub","title":"Zanryo Hub","version":"1.0"},"capabilities":{"experimentalApi":true}}}`); err != nil {
		return Observation{}, errors.New("codex write failed")
	}
	if _, err = read(1); err != nil {
		return Observation{}, err
	}
	if err = request(`{"method":"initialized"}`); err != nil {
		return Observation{}, errors.New("codex write failed")
	}
	if err = request(`{"id":2,"method":"account/read","params":{"refreshToken":false}}`); err != nil {
		return Observation{}, errors.New("codex write failed")
	}
	before, err := read(2)
	if err != nil {
		return Observation{}, err
	}
	identity, err := accountIdentity(before)
	if err != nil {
		return Observation{}, err
	}
	if err = request(`{"id":3,"method":"account/rateLimits/read"}`); err != nil {
		return Observation{}, errors.New("codex write failed")
	}
	result, err := read(3)
	if err != nil {
		return Observation{}, err
	}
	ms, err := parseLimits(result, time.Now())
	if err != nil {
		return Observation{}, err
	}
	if err = request(`{"id":4,"method":"account/read","params":{"refreshToken":false}}`); err != nil {
		return Observation{}, errors.New("codex write failed")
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
		if err = request(`{"id":5,"method":"account/read","params":{"refreshToken":false}}`); err != nil {
			return Observation{}, errors.New("codex write failed")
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
