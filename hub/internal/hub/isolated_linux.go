//go:build linux

package hub

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"io"
	"math"
	"net"
	"os"
	"path/filepath"
	"sync"
	"sync/atomic"
	"syscall"
	"time"
)

const quotaRequest = "quota-v1\n"
const maxQuotaReply = 64 << 10

type quotaReply struct {
	Identity     string        `json:"identity,omitempty"`
	Measurements []Measurement `json:"measurements,omitempty"`
	Error        string        `json:"error,omitempty"`
}

// CollectIsolatedCodex accepts only a fixed quota operation from a separately owned daemon.
func CollectIsolatedCodex(ctx context.Context, socket string, helperUID int) (Observation, error) {
	if _, hasDeadline := ctx.Deadline(); !hasDeadline {
		var cancel context.CancelFunc
		ctx, cancel = context.WithTimeout(ctx, time.Minute)
		defer cancel()
	}
	if !filepath.IsAbs(socket) || helperUID < 1 || helperUID == os.Geteuid() {
		return Observation{}, errors.New("codex helper configuration invalid")
	}
	dir, err := os.Lstat(filepath.Dir(socket))
	if err != nil || !rootOwnedParents(filepath.Dir(socket)) || !dir.IsDir() || dir.Mode()&os.ModeSymlink != 0 || dir.Mode().Perm()&0022 != 0 || fileUID(dir) != helperUID {
		return Observation{}, errors.New("codex helper directory insecure")
	}
	info, err := os.Lstat(socket)
	if err != nil || info.Mode()&os.ModeSocket == 0 || info.Mode().Perm()&0007 != 0 || fileUID(info) != helperUID {
		return Observation{}, errors.New("codex helper socket unavailable or insecure")
	}
	d := net.Dialer{}
	conn, err := d.DialContext(ctx, "unix", socket)
	if err != nil {
		return Observation{}, errors.New("codex helper unavailable")
	}
	defer conn.Close()
	uid, err := peerUID(conn)
	if err != nil || uid != helperUID {
		return Observation{}, errors.New("codex helper peer mismatch")
	}
	if deadline, ok := ctx.Deadline(); ok {
		_ = conn.SetDeadline(deadline)
	}
	done := make(chan struct{})
	defer close(done)
	go func() {
		select {
		case <-ctx.Done():
			_ = conn.Close()
		case <-done:
		}
	}()
	if _, err = io.WriteString(conn, quotaRequest); err != nil {
		return Observation{}, errors.New("codex helper write failed")
	}
	payload, err := io.ReadAll(io.LimitReader(conn, maxQuotaReply+1))
	if err != nil {
		return Observation{}, errors.New("codex helper response failed")
	}
	if len(payload) > maxQuotaReply {
		return Observation{}, errors.New("codex helper response oversized")
	}
	var reply quotaReply
	if json.Unmarshal(payload, &reply) != nil {
		return Observation{}, errors.New("codex helper response invalid")
	}
	if reply.Error != "" {
		return Observation{}, errors.New("codex helper " + safeHelperError(reply.Error))
	}
	if err := validateQuotaReply(reply); err != nil {
		return Observation{}, err
	}
	return Observation{Measurements: reply.Measurements, identity: reply.Identity}, nil
}

func safeHelperError(s string) string {
	switch s {
	case "busy", "timeout", "canceled", "collection_failed":
		return s
	}
	return "failed"
}

func validateQuotaReply(r quotaReply) error {
	if r.Error != "" || len(r.Identity) == 0 || len(r.Identity) > 2048 || len(r.Measurements) == 0 || len(r.Measurements) > 32 {
		return errors.New("codex helper quota invalid")
	}
	seen := make(map[string]bool)
	for _, m := range r.Measurements {
		key := m.Bucket + "/" + m.Window
		if seen[key] || m.Provider != "codex" || m.Source != "codex-app-server" || m.Kind != "subscription" || m.Unit != "percent" || m.Provenance != "Codex app-server account/rateLimits/read" || m.Origin != "" || m.Account != "" || m.Instance != "" || !safeName(m.Bucket) || len(m.Bucket) > 128 || (m.Window != "primary" && m.Window != "secondary") || m.WindowMinutes < 1 || m.WindowMinutes > 5256000 || math.IsNaN(m.Used) || math.IsInf(m.Used, 0) || m.Used < 0 || m.Used > 100 || math.Abs(m.Remaining-(100-m.Used)) > 0.000001 || m.CollectedAt.IsZero() || m.CollectedAt.After(time.Now().Add(time.Minute)) {
			return errors.New("codex helper quota invalid")
		}
		seen[key] = true
	}
	return nil
}

func fileUID(info os.FileInfo) int {
	st, ok := info.Sys().(*syscall.Stat_t)
	if !ok {
		return -1
	}
	return int(st.Uid)
}
func fileGID(info os.FileInfo) int {
	st, ok := info.Sys().(*syscall.Stat_t)
	if !ok {
		return -1
	}
	return int(st.Gid)
}

// Every ancestor must be root-owned and immutable to ordinary users. The
// final profile or socket directory is checked separately for its service UID.
func rootOwnedParents(path string) bool {
	path = filepath.Clean(filepath.Dir(path))
	for {
		info, err := os.Lstat(path)
		if err != nil || !info.IsDir() || info.Mode()&os.ModeSymlink != 0 || info.Mode().Perm()&0022 != 0 || fileUID(info) != 0 {
			return false
		}
		if path == "/" {
			return true
		}
		path = filepath.Dir(path)
	}
}
func peerUID(c net.Conn) (int, error) {
	u, ok := c.(*net.UnixConn)
	if !ok {
		return -1, errors.New("not unix")
	}
	raw, err := u.SyscallConn()
	if err != nil {
		return -1, err
	}
	uid := -1
	err = raw.Control(func(fd uintptr) {
		cred, e := syscall.GetsockoptUcred(int(fd), syscall.SOL_SOCKET, syscall.SO_PEERCRED)
		if e == nil {
			uid = int(cred.Uid)
		}
	})
	if err != nil || uid < 0 {
		return -1, errors.New("peer credential unavailable")
	}
	return uid, nil
}

// ServeIsolatedCodex runs under a dedicated, non-login UID with a private profile.
func ServeIsolatedCodex(ctx context.Context, socket, binary, home string, hubUID, hubGID int, timeout time.Duration) error {
	uid := os.Geteuid()
	if uid == 0 || uid == hubUID || hubUID < 1 || hubGID < 1 || timeout < time.Second || timeout > time.Minute || !filepath.IsAbs(socket) || !filepath.IsAbs(binary) || !filepath.IsAbs(home) {
		return errors.New("codex helper configuration invalid")
	}
	profile, err := os.Lstat(home)
	if err != nil || !rootOwnedParents(home) || !profile.IsDir() || profile.Mode()&os.ModeSymlink != 0 || profile.Mode().Perm() != 0700 || fileUID(profile) != uid {
		return errors.New("codex helper profile insecure")
	}
	exe, err := os.Lstat(binary)
	if err != nil || !rootOwnedParents(binary) || !exe.Mode().IsRegular() || exe.Mode().Perm()&0022 != 0 || fileUID(exe) != 0 {
		return errors.New("codex helper executable insecure")
	}
	dir, err := os.Lstat(filepath.Dir(socket))
	if err != nil || !rootOwnedParents(filepath.Dir(socket)) || !dir.IsDir() || dir.Mode()&os.ModeSymlink != 0 || dir.Mode().Perm() != 0750 || fileUID(dir) != uid || fileGID(dir) != hubGID {
		return errors.New("codex helper socket directory insecure")
	}
	unlock, err := lockManagedHome(home)
	if err != nil {
		return errors.New("codex helper already running or profile busy")
	}
	defer unlock()
	if info, err := os.Lstat(socket); err == nil {
		if info.Mode()&os.ModeSocket == 0 || fileUID(info) != uid {
			return errors.New("codex helper socket path occupied")
		}
		c, e := net.DialTimeout("unix", socket, 100*time.Millisecond)
		if e == nil {
			c.Close()
			return errors.New("codex helper already listening")
		}
		if e = os.Remove(socket); e != nil {
			return errors.New("codex helper stale socket removal failed")
		}
	} else if !errors.Is(err, os.ErrNotExist) {
		return errors.New("codex helper socket path unavailable")
	}
	listener, err := net.Listen("unix", socket)
	if err != nil {
		return errors.New("codex helper listen failed")
	}
	defer listener.Close()
	defer os.Remove(socket)
	if err = os.Chown(socket, -1, hubGID); err != nil {
		return errors.New("codex helper socket group failed")
	}
	if err = os.Chmod(socket, 0660); err != nil {
		return errors.New("codex helper socket permission failed")
	}
	var wg sync.WaitGroup
	runCtx, stop := context.WithCancel(ctx)
	defer stop()
	fatal := make(chan struct{})
	var fatalOnce sync.Once
	fail := func() { fatalOnce.Do(func() { close(fatal) }) }
	go func() {
		select {
		case <-ctx.Done():
		case <-fatal:
		}
		stop()
		listener.Close()
	}()
	sem := make(chan struct{}, 1)
	for {
		c, e := listener.Accept()
		if e != nil {
			if ctx.Err() != nil {
				wg.Wait()
				return nil
			}
			select {
			case <-fatal:
				return errors.New("codex helper restarting after collection")
			default:
			}
			return errors.New("codex helper accept failed")
		}
		if uid, e := peerUID(c); e != nil || uid != hubUID {
			c.Close()
			continue
		}
		wg.Add(1)
		go func() {
			defer wg.Done()
			defer c.Close()
			serveQuotaConnection(runCtx, c, binary, home, timeout, sem, fail)
		}()
	}
}

func serveQuotaConnection(parent context.Context, c net.Conn, binary, home string, timeout time.Duration, sem chan struct{}, fail func()) {
	_ = c.SetDeadline(time.Now().Add(timeout + 2*time.Second))
	reader := bufio.NewReaderSize(io.LimitReader(c, 128), 128)
	line, err := reader.ReadString('\n')
	if err != nil || line != quotaRequest {
		writeQuotaReply(c, quotaReply{Error: "collection_failed"})
		return
	}
	ctx, cancel := context.WithTimeout(parent, timeout)
	defer cancel()
	select {
	case sem <- struct{}{}:
		defer func() { <-sem }()
	case <-ctx.Done():
		writeQuotaReply(c, quotaReply{Error: "busy"})
		return
	}
	var active atomic.Bool
	active.Store(true)
	go func() {
		var b [1]byte
		_, _ = c.Read(b[:])
		if active.Load() && parent.Err() == nil && fail != nil {
			fail()
		}
		cancel()
	}()
	go func() {
		<-ctx.Done()
		if active.Load() && parent.Err() == nil && fail != nil {
			fail()
		}
	}()
	obs, err := collectCodex(ctx, binary, home)
	active.Store(false)
	if err != nil {
		code := "collection_failed"
		if errors.Is(ctx.Err(), context.DeadlineExceeded) {
			code = "timeout"
		} else if ctx.Err() != nil {
			code = "canceled"
		}
		writeQuotaReply(c, quotaReply{Error: code})
		if fail != nil {
			fail()
		}
		return
	}
	reply := quotaReply{Identity: obs.identity, Measurements: obs.Measurements}
	if validateQuotaReply(reply) != nil {
		writeQuotaReply(c, quotaReply{Error: "collection_failed"})
		// Codex already ran; recycle the unit even when its parsed data is rejected.
		if fail != nil {
			fail()
		}
		return
	}
	writeQuotaReply(c, reply)
	// A successful CLI may leave a descendant outside its process group.
	// End this service instance so systemd clears its cgroup before the next read.
	if fail != nil {
		fail()
	}
}

func writeQuotaReply(c net.Conn, r quotaReply) {
	b, err := json.Marshal(r)
	if err != nil || len(b) > maxQuotaReply {
		b = []byte(`{"error":"collection_failed"}`)
	}
	_, _ = c.Write(b)
}
