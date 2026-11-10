package hub

import (
	"archive/tar"
	"bytes"
	"compress/gzip"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"io"
	"net/http"
	"net/url"
	"os"
	"os/exec"
	"path"
	"path/filepath"
	"strings"
	"syscall"
	"time"

	"golang.org/x/sys/unix"
)

type provisionAsset struct {
	provider, version, url, sha256 string
	size                           int64
	executable, archiveMember      string
	packageArchive                 bool
	executableSHA256               string
	executableSize                 int64
}

func (a provisionAsset) installDir() string { return a.provider + "-" + a.version }
func (a provisionAsset) executablePin() (string, int64) {
	if a.executableSHA256 != "" {
		return a.executableSHA256, a.executableSize
	}
	return a.sha256, a.size
}

// Linux amd64 pins sourced from the vendors' official release locations.
// Archive sizes are exact. Runtime users cannot change a URL, version, or hash.
var provisionAssetsAMD64 = map[string]provisionAsset{
	"codex": {
		provider: "codex", version: "0.167.0",
		url:    "https://github.com/openai/codex/releases/download/rust-v0.167.0/codex-package-x86_64-unknown-linux-musl.tar.gz",
		sha256: "3bbf75e83de6b58aed28f2cf6e33ad423ec31fd4700a1457b94be557ea5a7c6e", size: 200178910,
		executable: "bin/codex", packageArchive: true,
		executableSHA256: "cdcb45aaa01d0f14e298985e09465aebccd47f64ecd298aea44814af7b62bbda", executableSize: 320575976,
	},
	"claude": {
		provider: "claude", version: "2.1.289",
		url:    "https://downloads.claude.ai/claude-code-releases/2.1.289/linux-x64/claude",
		sha256: "a186b99e4a9c88366cd49df2f7dad56c61fc306ef0140b19ee64b7c42a8d1348", size: 246107320,
		executable: "claude",
	},
	"antigravity": {
		provider: "antigravity", version: "1.5.2",
		url:    "https://storage.googleapis.com/antigravity-public/antigravity-cli/1.5.2-4951595792859136/linux-x64/cli_linux_x64.tar.gz",
		sha256: "da696a8dc6122a63d5ffbdd21b02c8a62d5361fba0ed7d3bc2d2619889e62711", size: 72934660,
		executable: "agy", archiveMember: "antigravity",
		executableSHA256: "da1751e7658469fa80bf36eda2c60ee61216d8e42b735a184382ba31d1f6b88e", executableSize: 244044176,
	},
	"grok": {
		provider: "grok", version: "1.0.41",
		url:    "https://storage.googleapis.com/grok-build-public-artifacts/cli/grok-1.0.41-linux-x86_64",
		sha256: "9ce03ed23e16ea01072b4496263d6213a27899e1e3e107f008d36edf82e70407", size: 165967424,
		executable: "grok",
	},
}

func validProvisionURL(u *url.URL) bool {
	if u.Scheme != "https" || u.User != nil || (u.Port() != "" && u.Port() != "443") {
		return false
	}
	switch u.Hostname() {
	case "github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com",
		"downloads.claude.ai", "storage.googleapis.com":
		return true
	}
	return false
}

func provisionHTTPClient() *http.Client {
	return &http.Client{
		CheckRedirect: func(req *http.Request, via []*http.Request) error {
			if len(via) >= 4 || !validProvisionURL(req.URL) {
				return errors.New("provider download redirect refused")
			}
			return nil
		},
	}
}

func fetchProviderAsset(ctx context.Context, client *http.Client, asset provisionAsset, target string) string {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, asset.url, nil)
	if err != nil || !validProvisionURL(req.URL) {
		return "download_failed"
	}
	res, err := client.Do(req)
	if err != nil {
		return "download_failed"
	}
	defer res.Body.Close()
	if res.StatusCode != http.StatusOK {
		return "download_failed"
	}
	if res.ContentLength >= 0 && res.ContentLength != asset.size {
		return "integrity_failed"
	}
	file, err := os.OpenFile(target, os.O_WRONLY|os.O_CREATE|os.O_EXCL, 0600)
	if err != nil {
		return "storage_unavailable"
	}
	sum := sha256.New()
	n, copyErr := io.Copy(io.MultiWriter(file, sum), io.LimitReader(res.Body, asset.size+1))
	closeErr := file.Close()
	if copyErr != nil {
		return "download_failed"
	}
	if closeErr != nil {
		return "storage_unavailable"
	}
	if n != asset.size || hex.EncodeToString(sum.Sum(nil)) != asset.sha256 {
		return "integrity_failed"
	}
	return ""
}

type provisionReader struct {
	ctx context.Context
	io.Reader
}

func (r provisionReader) Read(p []byte) (int, error) {
	if err := r.ctx.Err(); err != nil {
		return 0, err
	}
	return r.Reader.Read(p)
}

func extractProviderAsset(ctx context.Context, asset provisionAsset, download, dir string) error {
	if asset.archiveMember == "" && !asset.packageArchive {
		target := filepath.Join(dir, asset.executable)
		if err := os.Rename(download, target); err != nil {
			return err
		}
		return os.Chmod(target, 0500)
	}
	file, err := os.Open(download)
	if err != nil {
		return err
	}
	defer file.Close()
	gz, err := gzip.NewReader(provisionReader{ctx, file})
	if err != nil {
		return err
	}
	defer gz.Close()
	limit := &io.LimitedReader{R: gz, N: 1 << 30}
	archive := tar.NewReader(limit)
	executableFound := false
	for entries := 0; entries < 512; entries++ {
		header, err := archive.Next()
		if errors.Is(err, io.EOF) && executableFound && limit.N > 0 {
			return nil
		}
		if err != nil {
			break
		}
		name := strings.TrimSuffix(header.Name, "/")
		if name == "." || path.Clean(name) != name || !filepath.IsLocal(name) {
			break
		}
		if asset.packageArchive {
			top, _, _ := strings.Cut(name, "/")
			switch top {
			case "bin", "codex-path", "codex-resources", "codex-package.json":
			default:
				return errors.New("unexpected provider archive path")
			}
		} else if name == asset.archiveMember {
			name = asset.executable
		} else {
			break
		}
		target := filepath.Join(dir, name)
		switch header.Typeflag {
		case tar.TypeDir:
			if !asset.packageArchive {
				return errors.New("unexpected provider archive directory")
			}
			if err = os.MkdirAll(target, 0700); err != nil {
				return err
			}
		case tar.TypeReg:
			mode := os.FileMode(0400)
			if header.Mode&0100 != 0 {
				mode = 0500
			}
			if err = os.MkdirAll(filepath.Dir(target), 0700); err != nil {
				return err
			}
			if err = writeProvisionFile(target, archive, mode); err != nil {
				return err
			}
			if name == asset.executable && mode == 0500 {
				executableFound = true
			}
		default:
			return errors.New("unexpected provider archive entry")
		}
	}
	return errors.New("invalid provider archive")
}

func writeProvisionFile(target string, reader io.Reader, mode os.FileMode) error {
	file, err := os.OpenFile(target, os.O_WRONLY|os.O_CREATE|os.O_EXCL, mode)
	if err != nil {
		return err
	}
	_, copyErr := io.Copy(file, reader)
	return errors.Join(copyErr, file.Close())
}

type provisionVersionOutput struct{ data bytes.Buffer }

func (b *provisionVersionOutput) Write(p []byte) (int, error) {
	if len(p) > 4096-b.data.Len() {
		return 0, errors.New("provider version output too large")
	}
	return b.data.Write(p)
}

func checkProvisionVersion(ctx context.Context, asset provisionAsset, binary, home string) bool {
	ctx, cancel := context.WithTimeout(ctx, 15*time.Second)
	defer cancel()
	cmd := exec.CommandContext(ctx, binary, "--version")
	cmd.Dir = home
	cmd.Env = []string{
		"PATH=/usr/local/bin:/usr/bin:/bin", "HOME=" + home, "LANG=C.UTF-8",
		"CODEX_HOME=" + home, "CLAUDE_CONFIG_DIR=" + home, "GROK_HOME=" + home,
		"DISABLE_AUTOUPDATER=1", "GROK_DISABLE_AUTOUPDATER=1", "AGY_CLI_DISABLE_AUTO_UPDATE=true",
	}
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true, Pdeathsig: syscall.SIGKILL}
	killGroup := func() error { return syscall.Kill(-cmd.Process.Pid, syscall.SIGKILL) }
	cmd.Cancel, cmd.WaitDelay = killGroup, time.Second
	var out provisionVersionOutput
	cmd.Stdout = &out
	if err := cmd.Start(); err != nil {
		return false
	}
	err := cmd.Wait()
	_ = killGroup()
	if err != nil {
		return false
	}
	version := strings.TrimSpace(out.data.String())
	switch asset.provider {
	case "codex":
		return version == "codex-cli "+asset.version
	case "claude":
		return version == asset.version+" (Claude Code)"
	case "antigravity":
		return version == asset.version
	case "grok":
		return strings.HasPrefix(version, "grok "+asset.version+" (") && strings.HasSuffix(version, ")")
	}
	return false
}

func installProviderAsset(ctx context.Context, c Config, asset provisionAsset, client *http.Client) string {
	root, err := provisionRoot(c, true)
	if err != nil {
		return "storage_unavailable"
	}
	stage, err := os.MkdirTemp(root, ".install-")
	if err != nil {
		return "storage_unavailable"
	}
	defer os.RemoveAll(stage)
	download := filepath.Join(stage, "download")
	if code := fetchProviderAsset(ctx, client, asset, download); code != "" {
		return code
	}
	dir, home := filepath.Join(stage, "payload"), filepath.Join(stage, "home")
	if os.Mkdir(dir, 0700) != nil || os.Mkdir(home, 0700) != nil {
		return "storage_unavailable"
	}
	if err = extractProviderAsset(ctx, asset, download, dir); err != nil {
		return "payload_invalid"
	}
	binary := filepath.Join(dir, asset.executable)
	info, err := os.Lstat(binary)
	if err != nil {
		return "payload_invalid"
	}
	stamp, err := provisionStamp(info)
	expected, size := asset.executablePin()
	if err != nil || stamp.size != size {
		return "integrity_failed"
	}
	if valid, _ := hashProvisionedExecutable(binary, stamp, expected); !valid {
		return "integrity_failed"
	}
	if !checkProvisionVersion(ctx, asset, binary, home) {
		return "binary_invalid"
	}
	// A vendor probe must leave the pinned executable unchanged.
	if after, err := os.Lstat(binary); err != nil {
		return "integrity_failed"
	} else if next, err := provisionStamp(after); err != nil || next != stamp {
		return "integrity_failed"
	}
	if ctx.Err() != nil {
		return "installation_cancelled"
	}
	const marker = ".zanryo-managed"
	if err = writeProvisionFile(filepath.Join(dir, marker), strings.NewReader(asset.sha256), 0400); err != nil {
		return "storage_unavailable"
	}
	destination := filepath.Join(root, asset.installDir())
	if err = os.Rename(dir, destination); err != nil {
		// A different Hub using the same volume may already have published this pin.
		_, installed := provisionedExecutable(c, asset)
		if installed == nil {
			return ""
		}
		if !errors.Is(installed, errProvisionIntegrity) || !validProvisionMarker(destination, marker, asset.sha256) {
			return "storage_unavailable"
		}
		// Replace only a marked installer directory. The exchanged stale copy is
		// removed by the staging cleanup, outside profile or database storage.
		if err = unix.Renameat2(unix.AT_FDCWD, dir, unix.AT_FDCWD, destination, unix.RENAME_EXCHANGE); err != nil {
			return "storage_unavailable"
		}
	}
	return ""
}

func validProvisionMarker(dir, name, expected string) bool {
	fd, err := syscall.Open(filepath.Join(dir, name), syscall.O_RDONLY|syscall.O_NOFOLLOW|syscall.O_NONBLOCK|syscall.O_CLOEXEC, 0)
	if err != nil {
		return false
	}
	file := os.NewFile(uintptr(fd), name)
	defer file.Close()
	info, err := file.Stat()
	if err != nil || !info.Mode().IsRegular() || info.Mode().Perm() != 0400 || info.Size() != int64(len(expected)) {
		return false
	}
	content, err := io.ReadAll(io.LimitReader(file, int64(len(expected))+1))
	return err == nil && string(content) == expected
}
