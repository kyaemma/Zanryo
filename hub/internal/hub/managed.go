package hub

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"log"
	"os"
	"path/filepath"
	"syscall"
	"time"
)

type managedSource struct{ space, id, label, homeID, alias string }

// privateDir refuses symlinks, other owners, and group/world access.
func privateDir(path string, create bool) error {
	if create {
		if err := os.Mkdir(path, 0700); err != nil && !errors.Is(err, os.ErrExist) {
			return err
		}
	}
	info, err := os.Lstat(path)
	if err != nil {
		return err
	}
	st, ok := info.Sys().(*syscall.Stat_t)
	if !ok || !info.IsDir() || info.Mode()&os.ModeSymlink != 0 || info.Mode().Perm()&0077 != 0 || int(st.Uid) != os.Geteuid() {
		return errors.New("Codex data directory must be private, owned by the Hub user, and not a symlink")
	}
	return nil
}

func managedRoot(c Config) (string, error) {
	root, err := filepath.Abs(c.CodexDataDir)
	if err != nil || c.CodexDataDir == "" {
		return "", errors.New("invalid Codex data directory")
	}
	if err = privateDir(root, true); err != nil {
		return "", err
	}
	return root, nil
}

// CreateManagedSource is an operator-only local action. No credentials are copied.
func (s *Store) CreateManagedSource(c Config, space, id, label string) (string, error) {
	if !validID(space) || !validID(id) || !validLabel(label) || !s.Active(space) {
		return "", errors.New("invalid source or inactive space")
	}
	if c.Enabled && c.CodexSpace == space && c.CodexSource == id {
		return "", ErrConflict
	}
	root, err := managedRoot(c)
	if err != nil {
		return "", err
	}
	homeID, err := randomHex(24)
	if err != nil {
		return "", err
	}
	home := filepath.Join(root, homeID)
	if err = os.Mkdir(home, 0700); err != nil {
		return "", err
	}
	tx, err := s.db.Begin()
	if err != nil {
		os.Remove(home)
		return "", err
	}
	defer tx.Rollback()
	var active int
	err = tx.QueryRow("SELECT count(*) FROM spaces WHERE id=? AND revoked=0", space).Scan(&active)
	if err == nil && active != 1 {
		err = ErrUnauthorized
	}
	if err == nil {
		var count int
		err = tx.QueryRow("SELECT count(*) FROM sources WHERE space=? AND id=?", space, id).Scan(&count)
		if err == nil && count != 0 {
			err = ErrConflict
		}
	}
	if err == nil {
		var count int
		err = tx.QueryRow("SELECT count(*) FROM managed_codex WHERE space=?", space).Scan(&count)
		if err == nil && count >= 128 {
			err = ErrLimit
		}
	}
	if err == nil {
		_, err = tx.Exec("INSERT INTO sources(space,id,label,provider,origin) VALUES(?,?,?,'codex','hub')", space, id, label)
	}
	if err == nil {
		_, err = tx.Exec("INSERT INTO managed_codex(space,source,home_id) VALUES(?,?,?)", space, id, homeID)
	}
	if err == nil {
		err = tx.Commit()
	}
	if err != nil {
		os.Remove(home)
		return "", fmt.Errorf("cannot create managed source: %w", err)
	}
	return home, nil
}

func (s *Store) managedSource(space, id string) (managedSource, error) {
	var x managedSource
	err := s.db.QueryRow(`SELECT m.space,m.source,s.label,m.home_id,m.identity_alias FROM managed_codex m JOIN sources s ON s.space=m.space AND s.id=m.source JOIN spaces p ON p.id=m.space WHERE m.space=? AND m.source=? AND p.revoked=0`, space, id).Scan(&x.space, &x.id, &x.label, &x.homeID, &x.alias)
	return x, err
}

func managedHome(c Config, x managedSource) (string, error) {
	root, err := managedRoot(c)
	if err != nil {
		return "", err
	}
	if len(x.homeID) != 48 {
		return "", errors.New("invalid Codex home")
	}
	for _, ch := range x.homeID {
		if !((ch >= '0' && ch <= '9') || (ch >= 'a' && ch <= 'f')) {
			return "", errors.New("invalid Codex home")
		}
	}
	home := filepath.Join(root, x.homeID)
	if err = privateDir(home, false); err != nil {
		return "", err
	}
	return home, nil
}

func lockManagedHome(home string) (func(), error) {
	fd, err := syscall.Open(filepath.Join(home, ".zanryo.lock"), syscall.O_CREAT|syscall.O_RDWR|syscall.O_NOFOLLOW|syscall.O_CLOEXEC, 0600)
	if err != nil {
		return nil, err
	}
	if err = syscall.Flock(fd, syscall.LOCK_EX|syscall.LOCK_NB); err != nil {
		syscall.Close(fd)
		return nil, err
	}
	return func() { syscall.Flock(fd, syscall.LOCK_UN); syscall.Close(fd) }, nil
}

func (s *Store) managedSources() ([]managedSource, error) {
	rows, err := s.db.Query(`SELECT m.space,m.source,s.label,m.home_id,m.identity_alias FROM managed_codex m JOIN sources s ON s.space=m.space AND s.id=m.source JOIN spaces p ON p.id=m.space WHERE p.revoked=0 ORDER BY m.space,m.source`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []managedSource
	for rows.Next() {
		var x managedSource
		if err = rows.Scan(&x.space, &x.id, &x.label, &x.homeID, &x.alias); err != nil {
			return nil, err
		}
		out = append(out, x)
	}
	return out, rows.Err()
}

func (s *Store) pinManagedIdentity(x managedSource, alias string) error {
	res, err := s.db.Exec(`UPDATE managed_codex SET identity_alias=? WHERE space=? AND source=? AND (identity_alias='' OR identity_alias=?)`, alias, x.space, x.id, alias)
	if err != nil {
		return err
	}
	n, err := res.RowsAffected()
	if err != nil {
		return err
	}
	if n != 1 {
		return errors.New("Codex identity changed; create a new source")
	}
	return nil
}

func (s *Service) pollManaged(ctx context.Context) {
	rows, err := s.Store.managedSources()
	if err != nil {
		logManagedFailure()
		return
	}
	for _, x := range rows {
		if ctx.Err() != nil {
			return
		}
		if !s.managedDue(x.space, x.id) {
			continue
		}
		// The legacy collector owns its configured source, even after configuration changes.
		if s.C.Enabled && x.space == s.C.CodexSpace && x.id == s.C.CodexSource {
			s.managedFailure(ctx, x, errors.New("source conflicts with legacy collector"))
			continue
		}
		s.collectManaged(scheduled(ctx), x)
	}
}

func logManagedFailure() { log.Print("managed Codex source listing failed") }

func (s *Service) managedFailure(ctx context.Context, x managedSource, err error) {
	s.setManagedVerified(x.space, x.id, false)
	_ = s.reportFailure(ctx, x.space, x.id, x.label, "codex", err.Error())
}

func (s *Service) collectManaged(ctx context.Context, x managedSource) {
	s.setManagedVerified(x.space, x.id, false)
	if !s.Store.Active(x.space) {
		return
	}
	home, err := managedHome(s.C, x)
	if err != nil {
		s.managedFailure(ctx, x, errors.New("Codex home unavailable or insecure"))
		return
	}
	unlock, err := lockManagedHome(home)
	if err != nil {
		s.managedFailure(ctx, x, errors.New("Codex home busy"))
		return
	}
	defer unlock()
	cctx, cancel := context.WithTimeout(ctx, s.C.Timeout)
	binary, err := s.providerExecutable("codex")
	var obs Observation
	if err == nil {
		obs, err = collectCodex(cctx, binary, home)
	}
	cancel()
	if ctx.Err() != nil {
		return
	}
	if err != nil || obs.identity == "" || len(obs.Measurements) == 0 {
		// The stored error stays generic; the log keeps the cause for debugging.
		if err != nil {
			log.Printf("collection: %s cause: %v", sourceName(x.id, "codex", x.label), err)
		}
		s.managedFailure(ctx, x, errors.New("Codex collection failed"))
		return
	}
	alias, err := s.Store.IdentityAlias(x.space, obs.identity)
	if err != nil {
		s.managedFailure(ctx, x, errors.New("identity storage error"))
		return
	}
	if err = s.Store.pinManagedIdentity(x, alias); err != nil {
		s.managedFailure(ctx, x, errors.New("Codex identity changed or unavailable; create a new source"))
		return
	}
	if err = s.saveCollected(ctx, x.space, x.id, x.label, alias, obs); err != nil {
		s.managedFailure(ctx, x, errors.New("Codex storage failed"))
		return
	}
	s.setManagedVerified(x.space, x.id, true)
	s.collectLog.succeeded(x.space, x.id, "codex", x.label, time.Now())
}

func (s *Store) IsManaged(space, id string) bool {
	var n int
	err := s.db.QueryRow("SELECT 1 FROM managed_codex WHERE space=? AND source=?", space, id).Scan(&n)
	return err == nil || !errors.Is(err, sql.ErrNoRows)
}
