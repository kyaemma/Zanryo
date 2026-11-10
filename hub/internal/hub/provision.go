package hub

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"sync"
	"syscall"
	"time"
)

var provisionProviders = [...]string{"codex", "claude", "antigravity", "grok"}

type providerInstallation struct {
	Provider    string `json:"provider"`
	Status      string `json:"status"`
	Version     string `json:"version,omitempty"`
	Installable bool   `json:"installable"`
	ErrorCode   string `json:"error_code,omitempty"`
}

type provisionState struct {
	mu       sync.Mutex
	wg       sync.WaitGroup
	cancel   context.CancelFunc
	closed   bool
	running  string
	failures map[string]provisionFailure
	digests  sync.Map
}

type provisionFailure struct {
	code  string
	retry time.Time
}

func provisionRoot(c Config, create bool) (string, error) {
	dir := c.ProviderToolsDir
	if dir == "" && c.DB != "" {
		dir = c.DB + ".tools"
	}
	if dir == "" {
		return "", errors.New("provider binary directory unavailable")
	}
	root, err := filepath.Abs(dir)
	if err != nil {
		return "", err
	}
	return root, privateDir(root, create)
}

func provisionAssetFor(provider string) (provisionAsset, bool) {
	if runtime.GOOS != "linux" || runtime.GOARCH != "amd64" {
		return provisionAsset{}, false
	}
	asset, ok := provisionAssetsAMD64[provider]
	return asset, ok
}

var errProvisionIntegrity = errors.New("managed provider executable failed integrity verification")

type provisionFileStamp struct {
	device, inode uint64
	size          int64
	modified      syscall.Timespec
	changed       syscall.Timespec
}

func provisionStamp(info os.FileInfo) (provisionFileStamp, error) {
	st, ok := info.Sys().(*syscall.Stat_t)
	if !ok || int(st.Uid) != os.Geteuid() || !info.Mode().IsRegular() || info.Mode().Perm() != 0500 {
		return provisionFileStamp{}, errProvisionIntegrity
	}
	return provisionFileStamp{st.Dev, st.Ino, st.Size, st.Mtim, st.Ctim}, nil
}

type provisionDigest struct {
	stamp    provisionFileStamp
	expected string
	valid    bool
}

func provisionedExecutable(c Config, asset provisionAsset) (string, error) {
	return verifyProvisionedExecutable(c, asset, nil)
}

func verifyProvisionedExecutable(c Config, asset provisionAsset, cache *sync.Map) (string, error) {
	root, err := provisionRoot(c, false)
	if err != nil {
		return "", err
	}
	dir := filepath.Join(root, asset.installDir())
	if err = privateDir(dir, false); err != nil {
		return "", err
	}
	binary := filepath.Join(dir, asset.executable)
	if parent := filepath.Dir(binary); parent != dir {
		if err = privateDir(parent, false); err != nil {
			return "", errProvisionIntegrity
		}
	}
	info, err := os.Lstat(binary)
	if err != nil {
		return "", errProvisionIntegrity
	}
	stamp, err := provisionStamp(info)
	expected, size := asset.executablePin()
	if err != nil || stamp.size != size {
		return "", errProvisionIntegrity
	}
	if cache != nil {
		if hit, ok := cache.Load(binary); ok {
			entry := hit.(provisionDigest)
			if entry.stamp == stamp && entry.expected == expected {
				if !entry.valid {
					return "", errProvisionIntegrity
				}
				return binary, nil
			}
		}
	}
	valid, stable := hashProvisionedExecutable(binary, stamp, expected)
	if cache != nil && stable {
		cache.Store(binary, provisionDigest{stamp, expected, valid})
	}
	if !valid {
		return "", errProvisionIntegrity
	}
	return binary, nil
}

func hashProvisionedExecutable(binary string, stamp provisionFileStamp, expected string) (valid, stable bool) {
	// Never follow a substituted symlink or block on a substituted FIFO.
	fd, err := syscall.Open(binary, syscall.O_RDONLY|syscall.O_NOFOLLOW|syscall.O_NONBLOCK|syscall.O_CLOEXEC, 0)
	if err != nil {
		return false, false
	}
	file := os.NewFile(uintptr(fd), binary)
	defer file.Close()
	matches := func(info os.FileInfo, err error) bool {
		if err != nil {
			return false
		}
		current, err := provisionStamp(info)
		return err == nil && current == stamp
	}
	if !matches(file.Stat()) {
		return false, false
	}
	sum := sha256.New()
	n, err := io.Copy(sum, io.LimitReader(file, stamp.size+1))
	if err != nil || !matches(file.Stat()) || !matches(os.Lstat(binary)) {
		return false, false
	}
	return n == stamp.size && hex.EncodeToString(sum.Sum(nil)) == expected, true
}

func configuredProvisionBinary(c Config, provider string) string {
	switch provider {
	case "codex":
		return c.CodexBinary
	case "claude":
		return c.ClaudeBinary
	case "antigravity":
		return c.AntigravityBinary
	case "grok":
		return c.GrokBinary
	default:
		return ""
	}
}

func (s *Service) resolveProviderExecutable(provider string) (path, version string, err error) {
	if configured := configuredProvisionBinary(s.C, provider); configured != "" {
		if path, err = exec.LookPath(configured); err == nil {
			path, err = filepath.Abs(path)
			return path, "", err
		}
	}
	asset, ok := provisionAssetFor(provider)
	if !ok {
		return "", "", errors.New("provider executable unavailable")
	}
	path, err = verifyProvisionedExecutable(s.C, asset, &s.provision.digests)
	return path, asset.version, err
}

// Used by managed profiles. Legacy collectors keep their explicit operator configuration.
func (s *Service) providerExecutable(provider string) (string, error) {
	path, _, err := s.resolveProviderExecutable(provider)
	return path, err
}

func (s *Service) installationLocked(provider string) providerInstallation {
	_, version, err := s.resolveProviderExecutable(provider)
	if err == nil {
		return providerInstallation{Provider: provider, Status: "ready", Version: version}
	}
	asset, ok := provisionAssetFor(provider)
	if !ok {
		return providerInstallation{Provider: provider, Status: "unsupported", ErrorCode: "unsupported_platform"}
	}
	v := providerInstallation{Provider: provider, Status: "absent", Version: asset.version, Installable: true}
	if s.provision.running == provider {
		v.Status = "installing"
	} else if failure, ok := s.provision.failures[provider]; ok {
		v.Status, v.ErrorCode = "failed", failure.code
	} else if errors.Is(err, errProvisionIntegrity) {
		v.Status, v.ErrorCode = "failed", "integrity_failed"
	}
	return v
}

func (s *Service) listProviderInstallations() []providerInstallation {
	s.provision.mu.Lock()
	defer s.provision.mu.Unlock()
	out := make([]providerInstallation, 0, len(provisionProviders))
	for _, provider := range provisionProviders {
		out = append(out, s.installationLocked(provider))
	}
	return out
}

func (s *Service) startProviderInstallation(provider string) (providerInstallation, int) {
	state := &s.provision
	state.mu.Lock()
	defer state.mu.Unlock()
	view := s.installationLocked(provider)
	switch view.Status {
	case "ready", "installing":
		return view, http.StatusAccepted
	case "unsupported":
		return view, http.StatusUnprocessableEntity
	}
	if state.closed {
		view.ErrorCode = "hub_shutting_down"
		return view, http.StatusServiceUnavailable
	}
	if state.running != "" {
		view.ErrorCode = "installation_busy"
		return view, http.StatusConflict
	}
	if failure, ok := state.failures[provider]; ok && time.Now().Before(failure.retry) {
		return view, http.StatusTooManyRequests
	}
	asset, _ := provisionAssetFor(provider)
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Minute)
	state.running, state.cancel = provider, cancel
	state.wg.Add(1)
	go func() {
		defer state.wg.Done()
		defer cancel()
		code := installProviderAsset(ctx, s.C, asset, provisionHTTPClient())
		state.mu.Lock()
		defer state.mu.Unlock()
		state.running, state.cancel = "", nil
		if code == "" {
			delete(state.failures, provider)
		} else {
			if state.failures == nil {
				state.failures = make(map[string]provisionFailure)
			}
			state.failures[provider] = provisionFailure{code, time.Now().Add(30 * time.Second)}
		}
	}()
	view.Status, view.ErrorCode = "installing", ""
	return view, http.StatusAccepted
}

func (s *Service) closeProvisioning() {
	state := &s.provision
	state.mu.Lock()
	state.closed = true
	if state.cancel != nil {
		state.cancel()
	}
	state.mu.Unlock()
	state.wg.Wait()
}

func (s *Service) provisionRoutes(mux *http.ServeMux) {
	write := func(w http.ResponseWriter, status int, value any) {
		w.Header().Set("Content-Type", "application/json")
		w.Header().Set("Cache-Control", "no-store")
		w.WriteHeader(status)
		_ = json.NewEncoder(w).Encode(value)
	}
	mux.HandleFunc("GET /v1/provider-installations", func(w http.ResponseWriter, r *http.Request) {
		write(w, http.StatusOK, s.listProviderInstallations())
	})
	mux.HandleFunc("POST /v1/provider-installations/{provider}", func(w http.ResponseWriter, r *http.Request) {
		provider := r.PathValue("provider")
		switch provider {
		case "codex", "claude", "antigravity", "grok":
		default:
			http.NotFound(w, r)
			return
		}
		if _, err := io.Copy(io.Discard, http.MaxBytesReader(w, r.Body, 0)); err != nil {
			http.Error(w, "installation request must have an empty body", http.StatusBadRequest)
			return
		}
		v, status := s.startProviderInstallation(provider)
		write(w, status, v)
	})
}
