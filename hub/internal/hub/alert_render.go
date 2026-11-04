package hub

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"image/png"
	"io"
	"math"
	"os/exec"
	"path/filepath"
	"strconv"
	"strings"
	"time"
)

const maxAlertInput = 8192
const maxAlertPNG = 2 * 1024 * 1024

var errAlertRender = errors.New("alert rendering unavailable")

type quotaRenderInput struct {
	ID        string     `json:"id"`
	Provider  string     `json:"provider"`
	Source    string     `json:"source"`
	Window    string     `json:"window"`
	Used      float64    `json:"used"`
	Threshold float64    `json:"threshold"`
	Reset     *string    `json:"reset"`
	Event     quotaEvent `json:"event"`
}

func (s *Service) alertSourceLabel(space string, m Measurement) string {
	var label string
	// Labels are admitted/validated by the same workspace source store, never error text.
	err := s.Store.db.QueryRow("SELECT label FROM sources WHERE space=? AND id=? AND provider=?", space, m.Source, m.Provider).Scan(&label)
	if err == nil && validLabel(label) {
		return label
	}
	return m.Source
}
func quotaWindow(m Measurement) string {
	if m.WindowMinutes <= 0 {
		return m.Window
	}
	if m.WindowMinutes%1440 == 0 {
		return fmt.Sprintf("%d j", m.WindowMinutes/1440)
	}
	if m.WindowMinutes%60 == 0 {
		return fmt.Sprintf("%d h", m.WindowMinutes/60)
	}
	if m.WindowMinutes > 60 {
		return fmt.Sprintf("%d h %02d min", m.WindowMinutes/60, m.WindowMinutes%60)
	}
	return fmt.Sprintf("%d min", m.WindowMinutes)
}
func (s *Service) quotaInput(space string, m Measurement, threshold float64, event quotaEvent) quotaRenderInput {
	q := quotaRenderInput{ID: "alert", Provider: m.Provider, Source: s.alertSourceLabel(space, m), Window: quotaWindow(m), Used: m.Used, Threshold: threshold, Event: event}
	if m.ResetsAt != nil {
		value := m.ResetsAt.UTC().Format("2006-01-02T15:04:05.000Z")
		q.Reset = &value
	}
	return q
}
func (s *Service) quotaAlertText(space string, m Measurement, threshold float64, event quotaEvent) string {
	label := s.alertSourceLabel(space, m)
	state := "Seuil atteint/franchi"
	if event == alertExhausted {
		state = "Quota épuisé"
	}
	if event == alertRecovery {
		state = "Retour sous le seuil / below threshold"
	}
	number := func(v float64) string { return strconv.FormatFloat(v, 'f', -1, 64) }
	used := number(m.Used)
	decimals := 0
	if _, frac, ok := strings.Cut(used, "."); ok {
		decimals = len(frac)
	}
	remaining := strconv.FormatFloat(100-m.Used, 'f', decimals, 64)
	// Source IDs remain in the accessible summary to distinguish similarly named sources.
	text := fmt.Sprintf("Zanryo (%s) · %s\n%s · source %s — %s\n%s / %s · %s · %s %% utilisés · %s %% restant · seuil %s %%", m.Origin, state, m.Provider, m.Source, label, m.Bucket, m.Window, quotaWindow(m), used, remaining, number(threshold))
	if m.ResetsAt != nil {
		text += "\nRéinitialisation prévue : " + m.ResetsAt.UTC().Format(time.RFC3339)
	} else {
		text += "\nRéinitialisation inconnue"
	}
	return text
}
func validAlertPNG(data []byte) bool {
	if len(data) == 0 || len(data) > maxAlertPNG {
		return false
	}
	config, err := png.DecodeConfig(bytes.NewReader(data))
	if err != nil || config.Width != 1200 || config.Height != 640 {
		return false
	}
	// Bounds are checked before full decoding; malformed/truncated images also fail closed.
	_, err = png.Decode(bytes.NewReader(data))
	return err == nil
}

// boundedOutput aborts the child when stdout exceeds the contract, without retaining stderr.
type boundedOutput struct {
	buf    bytes.Buffer
	cancel context.CancelFunc
	limit  int
}

func (w *boundedOutput) Write(p []byte) (int, error) {
	if len(p) > w.limit-w.buf.Len() {
		w.cancel()
		return 0, errAlertRender
	}
	return w.buf.Write(p)
}

func (s *Service) renderQuotaAlert(ctx context.Context, space string, m Measurement, threshold float64, event quotaEvent) ([]byte, error) {
	if math.IsNaN(m.Used) || math.IsInf(m.Used, 0) || m.Used < 0 || m.Used > 100 {
		return nil, errAlertRender
	}
	input, err := json.Marshal(s.quotaInput(space, m, threshold, event))
	if err != nil || len(input) > maxAlertInput {
		return nil, errAlertRender
	}
	// The outer deadline also applies to an injected renderer in tests.
	child, cancel := context.WithTimeout(ctx, 5*time.Second)
	defer cancel()
	var data []byte
	if s.RenderAlert != nil {
		data, err = s.RenderAlert(child, input)
	} else {
		data, err = runQuotaRenderer(child, s.C.AlertNode, s.C.AlertRenderer, input)
	}
	if err != nil || child.Err() != nil || !validAlertPNG(data) {
		return nil, errAlertRender
	}
	return data, nil
}
func runQuotaRenderer(ctx context.Context, node, script string, input []byte) ([]byte, error) {
	if script == "" || !filepath.IsAbs(script) || len(input) > maxAlertInput {
		return nil, errAlertRender
	}
	if node == "" {
		node = "node"
	}
	child, cancel := context.WithCancel(ctx)
	defer cancel()
	// No shell, no user-controlled argument or path. Node flags and the deployment path
	// are administrator configuration. The child gets no Hub secrets or NODE_OPTIONS.
	cmd := exec.CommandContext(child, node, "--max-old-space-size=96", "--max-semi-space-size=8", "--disable-proto=throw", script)
	cmd.Env = []string{"LANG=C.UTF-8", "TZ=UTC"}
	cmd.Stdin = bytes.NewReader(input)
	out := &boundedOutput{cancel: cancel, limit: maxAlertPNG}
	cmd.Stdout = out
	cmd.Stderr = io.Discard
	cmd.WaitDelay = time.Second
	if err := cmd.Run(); err != nil || child.Err() != nil {
		return nil, errAlertRender
	}
	return out.buf.Bytes(), nil
}
