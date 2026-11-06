package hub

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"time"
)

const claudeSupervisorArg = "--zanryo-internal-claude-supervisor-v1"
const claudeCleanupTimeout = 2 * time.Second

type claudeRequest struct {
	Operation string
	Binary    string
	Dir       string
	Timeout   time.Duration
}
type claudeResult struct {
	Measurements []Measurement
	Identity     string
	Problem      string
}

// Only a private reexecution enters this mode, before any Hub service starts.
// The Hub process never becomes a subreaper or waits on another collector's children.
func init() {
	if len(os.Args) == 2 && os.Args[1] == claudeSupervisorArg {
		os.Exit(runClaudeSupervisor())
	}
}

func runClaudeSupervisor() int {
	var result claudeResult
	config := os.NewFile(3, "claude-request")
	if config == nil {
		return 1
	}
	var request claudeRequest
	err := json.NewDecoder(io.LimitReader(config, 16384)).Decode(&request)
	config.Close()
	if err != nil || (request.Operation != "collect" && request.Operation != "identity" && request.Operation != "structured") || request.Timeout <= 0 || request.Timeout > time.Minute {
		return 1
	}
	// PR_SET_CHILD_SUBREAPER is process-local and does not require privileges.
	if _, _, errno := syscall.Syscall6(syscall.SYS_PRCTL, 36, 1, 0, 0, 0, 0); errno != 0 {
		return 1
	}
	// Keep the profile exclusively owned even when the Hub dies and closes its
	// control pipe. This lock is released only after this process drains children.
	if request.Operation == "collect" || request.Operation == "structured" {
		if !filepath.IsAbs(request.Dir) || privateDir(request.Dir, false) != nil {
			return 1
		}
		unlock, err := lockManagedHome(request.Dir)
		if err != nil {
			return 1
		}
		defer unlock()
	}
	ctx, cancel := context.WithTimeout(context.Background(), request.Timeout)
	defer cancel()
	// EOF also covers abrupt Hub death: only the Hub owns the writing end.
	go func() { _, _ = io.Copy(io.Discard, os.Stdin); cancel() }()
	signals := make(chan os.Signal, 1)
	signal.Notify(signals, syscall.SIGTERM, syscall.SIGINT, syscall.SIGHUP)
	defer signal.Stop(signals)
	go func() {
		select {
		case <-signals:
			cancel()
		case <-ctx.Done():
		}
	}()
	switch request.Operation {
	case "identity":
		result.Identity, err = claudeIdentityUnsupervised(ctx, request.Binary, request.Dir)
	case "structured":
		var obs Observation
		obs, err = collectClaudeStructuredUnsupervised(ctx, request.Binary, request.Dir)
		result.Measurements, result.Identity = obs.Measurements, obs.identity
	default:
		var obs Observation
		obs, err = collectClaudeUnsupervised(ctx, request.Binary, request.Dir)
		result.Measurements, result.Identity = obs.Measurements, obs.identity
	}
	cancelled := ctx.Err() != nil
	cancel()
	// No exec.Command waiters remain. The subreaper now exclusively owns/reaps
	// every remaining child, including double-forked daemons and setsid children.
	cleanupErr := drainClaudeChildren(claudeCleanupTimeout)
	if err != nil || cancelled || cleanupErr != nil {
		result = claudeResult{Problem: "Claude execution or cleanup failed"}
		if request.Operation == "structured" && err != nil && !cancelled && cleanupErr == nil {
			result.Problem = err.Error()
		}
	}
	if json.NewEncoder(os.Stdout).Encode(result) != nil {
		return 1
	}
	if cleanupErr != nil {
		return 1
	}
	return 0
}

// The kernel's direct-child lists are used only inside the isolated subreaper.
// This is not a global PID/ancestry scan. A child cannot leave this ownership by
// changing its group/session; killing a parent adopts its children on the next
// iteration. Do not reap between listing and signalling: even an exited child's
// PID remains reserved, so no unrelated process can reuse it in that interval.
func drainClaudeChildren(timeout time.Duration) error {
	deadline := time.Now().Add(timeout)
	for {
		for {
			pid, err := syscall.Wait4(-1, nil, syscall.WNOHANG, nil)
			if err == syscall.EINTR {
				continue
			}
			if err == syscall.ECHILD {
				return nil
			}
			if err != nil {
				return errors.New("child wait failed")
			}
			if pid == 0 {
				break
			}
		}
		threads, err := os.ReadDir("/proc/self/task")
		if err != nil {
			return errors.New("child ownership unavailable")
		}
		for _, thread := range threads {
			b, err := os.ReadFile(filepath.Join("/proc/self/task", thread.Name(), "children"))
			if errors.Is(err, os.ErrNotExist) {
				continue
			} // runtime thread exited
			if err != nil {
				return errors.New("child ownership unavailable")
			}
			for _, field := range strings.Fields(string(b)) {
				pid, err := strconv.Atoi(field)
				if err != nil || pid <= 1 {
					return errors.New("invalid child ownership")
				}
				if err := syscall.Kill(pid, syscall.SIGKILL); err != nil && err != syscall.ESRCH {
					return errors.New("child stop failed")
				}
			}
		}
		if !time.Now().Before(deadline) {
			return errors.New("child cleanup timeout")
		}
		time.Sleep(time.Millisecond)
	}
}

func superviseClaude(ctx context.Context, operation, binary, dir string) (claudeResult, error) {
	failure := errors.New("Claude supervisor failed")
	if ctx.Err() != nil {
		return claudeResult{}, ctx.Err()
	}
	duration := time.Minute
	if deadline, ok := ctx.Deadline(); ok && time.Until(deadline) < duration {
		duration = time.Until(deadline)
	}
	exe, err := os.Executable()
	if err != nil {
		return claudeResult{}, failure
	}
	configR, configW, err := os.Pipe()
	if err != nil {
		return claudeResult{}, failure
	}
	defer configR.Close()
	defer configW.Close()
	controlR, controlW, err := os.Pipe()
	if err != nil {
		return claudeResult{}, failure
	}
	defer controlR.Close()
	defer controlW.Close()
	cmd := exec.Command(exe, claudeSupervisorArg)
	cmd.ExtraFiles = []*os.File{configR}
	cmd.Stdin = controlR
	cmd.Env = []string{"PATH=" + os.Getenv("PATH"), "HOME=" + dir, "LANG=C.UTF-8", "TZ=UTC", "GORACE=atexit_sleep_ms=0"}
	cmd.WaitDelay = 200 * time.Millisecond
	var output claudeLimitedOutput
	cmd.Stdout, cmd.Stderr = &output, io.Discard
	if operation == "structured" {
		// Expose Write only so io.Copy cannot bypass the cap via Buffer.ReadFrom.
		cmd.Stdout = struct{ io.Writer }{&output}
	}
	if err := cmd.Start(); err != nil {
		return claudeResult{}, failure
	}
	configR.Close()
	controlR.Close()
	err = json.NewEncoder(configW).Encode(claudeRequest{operation, binary, dir, duration})
	configW.Close()
	done := make(chan error, 1)
	go func() { done <- cmd.Wait() }()
	if err != nil {
		controlW.Close()
	}
	timer := time.NewTimer(duration + claudeCleanupTimeout + time.Second)
	defer timer.Stop()
	select {
	case err = <-done:
	case <-ctx.Done():
		controlW.Close()
		select {
		case <-done:
		case <-time.After(claudeCleanupTimeout + time.Second):
			_ = cmd.Process.Kill()
			select {
			case <-done:
			case <-time.After(200 * time.Millisecond):
			}
		}
		return claudeResult{}, ctx.Err()
	case <-timer.C:
		controlW.Close()
		_ = cmd.Process.Kill()
		select {
		case <-done:
		case <-time.After(200 * time.Millisecond):
		}
		return claudeResult{}, failure
	}
	if err != nil || output.overflow || ctx.Err() != nil {
		return claudeResult{}, failure
	}
	var result claudeResult
	if json.Unmarshal(output.Bytes(), &result) != nil {
		return claudeResult{}, failure
	}
	if result.Problem != "" {
		if operation == "structured" {
			return claudeResult{}, errors.New(result.Problem)
		}
		return claudeResult{}, failure
	}
	if result.Identity == "" || (operation != "identity" && len(result.Measurements) == 0) {
		return claudeResult{}, failure
	}
	return result, nil
}

func claudeIdentity(ctx context.Context, binary, dir string) (string, error) {
	result, err := superviseClaude(ctx, "identity", binary, dir)
	return result.Identity, err
}

func collectClaude(ctx context.Context, binary, dir string) (Observation, error) {
	if !filepath.IsAbs(dir) || privateDir(dir, false) != nil {
		return Observation{}, errors.New("profile unavailable")
	}
	result, err := superviseClaude(ctx, "collect", binary, dir)
	if err != nil {
		return Observation{}, fmt.Errorf("Claude collection failed: %w", err)
	}
	return Observation{Measurements: result.Measurements, identity: result.Identity}, nil
}
