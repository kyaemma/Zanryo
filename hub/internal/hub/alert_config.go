package hub

import (
	"crypto/aes"
	"crypto/cipher"
	"crypto/rand"
	"database/sql"
	"encoding/json"
	"errors"
	"io"
	"math"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"syscall"
)

type alertConfig struct {
	Threshold     float64 `json:"threshold"`
	Discord       string  `json:"discord"`
	TelegramToken string  `json:"telegram_token"`
	TelegramChat  string  `json:"telegram_chat"`
}
type alertView struct {
	Source             string  `json:"source"`
	Threshold          float64 `json:"threshold"`
	DiscordConfigured  bool    `json:"discord_configured"`
	TelegramConfigured bool    `json:"telegram_configured"`
}

func (c alertConfig) view(source string) alertView {
	return alertView{source, c.Threshold, c.Discord != "", c.TelegramToken != ""}
}
func (s *Service) defaultAlertConfig(space string) (alertConfig, string) {
	threshold := s.C.Threshold
	if threshold <= 0 || threshold > 100 || math.IsNaN(threshold) {
		threshold = 80
	}
	c := alertConfig{Threshold: threshold}
	if space == s.C.AlertSpace && (s.C.Discord != "" || s.C.TelegramToken != "") {
		c.Discord = s.C.Discord
		c.TelegramToken = s.C.TelegramToken
		c.TelegramChat = s.C.TelegramChat
		// Preserve historical thresholds for programmatic callers as well as environment configuration.
		c.Threshold = s.C.Threshold
		return c, "environment"
	}
	return c, "none"
}

// alertKey is kept outside SQLite, so a database export alone does not disclose destinations.
// The parent directory must be owned by the Hub user and not group/world writable.
func (s *Service) alertKey(create bool) ([]byte, error) {
	path := s.C.AlertKeyFile
	if path == "" && s.C.DB != "" && s.C.DB != ":memory:" {
		path = s.C.DB + ".alerts.key"
	}
	if path == "" {
		return nil, errors.New("alert key path unavailable")
	}
	parent := filepath.Dir(path)
	info, err := os.Lstat(parent)
	if err != nil {
		return nil, errors.New("alert key directory unavailable")
	}
	st, ok := info.Sys().(*syscall.Stat_t)
	if !ok || !info.IsDir() || info.Mode()&os.ModeSymlink != 0 || info.Mode().Perm()&0022 != 0 || int(st.Uid) != os.Geteuid() {
		return nil, errors.New("alert key directory insecure")
	}
	open := func() (int, error) {
		return syscall.Open(path, syscall.O_RDONLY|syscall.O_NOFOLLOW|syscall.O_CLOEXEC, 0)
	}
	fd, err := open()
	if errors.Is(err, syscall.ENOENT) && create {
		var count int
		if err = s.Store.db.QueryRow("SELECT count(*) FROM alert_settings").Scan(&count); err != nil {
			return nil, err
		}
		if count != 0 {
			return nil, errors.New("alert key missing")
		}
		data := make([]byte, 32)
		if _, err = rand.Read(data); err != nil {
			return nil, err
		}
		fd, err = syscall.Open(path, syscall.O_WRONLY|syscall.O_CREAT|syscall.O_EXCL|syscall.O_NOFOLLOW|syscall.O_CLOEXEC, 0600)
		if err == nil {
			f := os.NewFile(uintptr(fd), "alert-key")
			_, err = f.Write(data)
			if err == nil {
				err = f.Sync()
			}
			if e := f.Close(); err == nil {
				err = e
			}
			if err != nil {
				_ = os.Remove(path)
				return nil, err
			}
			dir, e := os.Open(parent)
			if e != nil {
				return nil, e
			}
			e = dir.Sync()
			_ = dir.Close()
			if e != nil {
				return nil, e
			}
			fd, err = open()
		} else if errors.Is(err, syscall.EEXIST) {
			fd, err = open()
		}
	}
	if err != nil {
		return nil, err
	}
	f := os.NewFile(uintptr(fd), "alert-key")
	defer f.Close()
	info, err = f.Stat()
	if err != nil {
		return nil, err
	}
	st, ok = info.Sys().(*syscall.Stat_t)
	if !ok || !info.Mode().IsRegular() || info.Mode().Perm() != 0600 || int(st.Uid) != os.Geteuid() || st.Nlink != 1 || info.Size() != 32 {
		return nil, errors.New("alert key insecure")
	}
	data, err := io.ReadAll(io.LimitReader(f, 33))
	if err != nil || len(data) != 32 {
		return nil, errors.New("alert key unavailable")
	}
	return data, nil
}
func alertCipher(key []byte) (cipher.AEAD, error) {
	b, e := aes.NewCipher(key)
	if e != nil {
		return nil, e
	}
	return cipher.NewGCM(b)
}
func encryptAlert(key []byte, space string, c alertConfig) ([]byte, error) {
	a, e := alertCipher(key)
	if e != nil {
		return nil, e
	}
	plain, e := json.Marshal(c)
	if e != nil {
		return nil, e
	}
	nonce := make([]byte, a.NonceSize())
	if _, e = rand.Read(nonce); e != nil {
		return nil, e
	}
	return a.Seal(nonce, nonce, plain, []byte("zanryo-alert-v1:"+space)), nil
}
func decryptAlert(key []byte, space string, data []byte) (alertConfig, error) {
	var c alertConfig
	a, e := alertCipher(key)
	if e != nil {
		return c, e
	}
	if len(data) < a.NonceSize()+a.Overhead() {
		return c, errors.New("invalid alert settings")
	}
	plain, e := a.Open(nil, data[:a.NonceSize()], data[a.NonceSize():], []byte("zanryo-alert-v1:"+space))
	if e != nil {
		return c, e
	}
	e = json.Unmarshal(plain, &c)
	return c, e
}
func (s *Service) effectiveAlerts(space string) (alertConfig, string, error) {
	c, source := s.defaultAlertConfig(space)
	var data []byte
	err := s.Store.db.QueryRow("SELECT ciphertext FROM alert_settings WHERE space=?", space).Scan(&data)
	if errors.Is(err, sql.ErrNoRows) {
		return c, source, nil
	}
	if err != nil {
		return alertConfig{}, "", err
	}
	key, err := s.alertKey(false)
	if err != nil {
		return alertConfig{}, "", err
	}
	c, err = decryptAlert(key, space, data)
	if err != nil {
		return alertConfig{}, "", err
	}
	return c, "space", nil
}
func validDiscord(v string) bool {
	if len(v) > 2048 {
		return false
	}
	u, e := url.Parse(v)
	return e == nil && u.Scheme == "https" && u.Host == "discord.com" && u.User == nil && u.Fragment == "" && strings.HasPrefix(u.Path, "/api/webhooks/") && len(strings.TrimPrefix(u.Path, "/api/webhooks/")) > 0
}
func validTelegram(token, chat string) bool {
	if len(token) == 0 || len(token) > 256 || len(chat) == 0 || len(chat) > 256 {
		return false
	}
	for _, ch := range token {
		if !((ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') || strings.ContainsRune(":_-", ch)) {
			return false
		}
	}
	for _, ch := range chat {
		if !((ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') || strings.ContainsRune("@_-", ch)) {
			return false
		}
	}
	return true
}
func (s *Service) updateAlertConfig(space string, patch map[string]json.RawMessage) (alertView, error) {
	// Serializes configuration changes with notification delivery in this Hub process.
	s.notifyMu.Lock()
	defer s.notifyMu.Unlock()
	if !s.Store.Active(space) {
		return alertView{}, ErrUnauthorized
	}
	c, _, err := s.effectiveAlerts(space)
	if err != nil {
		return alertView{}, err
	}
	for field, raw := range patch {
		switch field {
		case "threshold":
			if string(raw) == "null" || json.Unmarshal(raw, &c.Threshold) != nil || math.IsNaN(c.Threshold) || math.IsInf(c.Threshold, 0) || c.Threshold <= 0 || c.Threshold > 100 {
				return alertView{}, errInvalidAlert
			}
		case "discord_webhook":
			if string(raw) == "null" {
				c.Discord = ""
			} else if json.Unmarshal(raw, &c.Discord) != nil || !validDiscord(c.Discord) {
				return alertView{}, errInvalidAlert
			}
		case "telegram":
			if string(raw) == "null" {
				c.TelegramToken = ""
				c.TelegramChat = ""
				break
			}
			var tg struct {
				Token  string `json:"token"`
				ChatID string `json:"chat_id"`
			}
			dec := json.NewDecoder(strings.NewReader(string(raw)))
			dec.DisallowUnknownFields()
			if dec.Decode(&tg) != nil || !validTelegram(tg.Token, tg.ChatID) {
				return alertView{}, errInvalidAlert
			}
			c.TelegramToken = tg.Token
			c.TelegramChat = tg.ChatID
		default:
			return alertView{}, errInvalidAlert
		}
	}
	if len(patch) == 0 {
		return alertView{}, errInvalidAlert
	}
	key, err := s.alertKey(true)
	if err != nil {
		return alertView{}, err
	}
	data, err := encryptAlert(key, space, c)
	if err != nil {
		return alertView{}, err
	}
	res, err := s.Store.db.Exec(`INSERT INTO alert_settings(space,ciphertext) SELECT id,? FROM spaces WHERE id=? AND revoked=0 ON CONFLICT(space) DO UPDATE SET ciphertext=excluded.ciphertext`, data, space)
	if err != nil {
		return alertView{}, err
	}
	n, err := res.RowsAffected()
	if err != nil {
		return alertView{}, err
	}
	if n != 1 {
		return alertView{}, ErrUnauthorized
	}
	return c.view("space"), nil
}

var errInvalidAlert = errors.New("invalid alert settings")

func (s *Store) alertSpaces() (map[string]bool, error) {
	rows, err := s.db.Query(`SELECT a.space FROM alert_settings a JOIN spaces s ON s.id=a.space WHERE s.revoked=0`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	spaces := make(map[string]bool)
	for rows.Next() {
		var space string
		if err = rows.Scan(&space); err != nil {
			return nil, err
		}
		spaces[space] = true
	}
	return spaces, rows.Err()
}
func (s *Service) alertRoutes(mux *http.ServeMux, space func(*http.Request) string, write func(http.ResponseWriter, any)) {
	mux.HandleFunc("GET /v1/alert-settings", func(w http.ResponseWriter, r *http.Request) {
		c, source, err := s.effectiveAlerts(space(r))
		if err != nil {
			http.Error(w, "alert settings unavailable", 500)
			return
		}
		write(w, c.view(source))
	})
	mux.HandleFunc("PATCH /v1/alert-settings", func(w http.ResponseWriter, r *http.Request) {
		r.Body = http.MaxBytesReader(w, r.Body, 8192)
		dec := json.NewDecoder(r.Body)
		var patch map[string]json.RawMessage
		if dec.Decode(&patch) != nil || patch == nil {
			http.Error(w, "invalid alert settings", 400)
			return
		}
		var extra any
		if dec.Decode(&extra) != io.EOF {
			http.Error(w, "invalid alert settings", 400)
			return
		}
		v, err := s.updateAlertConfig(space(r), patch)
		if errors.Is(err, errInvalidAlert) {
			http.Error(w, "invalid alert settings", 400)
			return
		}
		if errors.Is(err, ErrUnauthorized) {
			http.Error(w, "unauthorized", 401)
			return
		}
		if err != nil {
			http.Error(w, "alert settings unavailable", 500)
			return
		}
		write(w, v)
	})
}
