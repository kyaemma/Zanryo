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
	DiscordFormat string  `json:"discord_format,omitempty"`
	Threshold     float64 `json:"threshold"`
	Discord       string  `json:"discord"`
	TelegramToken string  `json:"telegram_token"`
	TelegramChat  string  `json:"telegram_chat"`
}
type alertView struct {
	SourceRulesSupported bool    `json:"source_rules_supported"`
	ActivitySupported    bool    `json:"activity_supported"`
	DiscordFormat        string  `json:"discord_format"`
	Source               string  `json:"source"`
	Threshold            float64 `json:"threshold"`
	DiscordConfigured    bool    `json:"discord_configured"`
	TelegramConfigured   bool    `json:"telegram_configured"`
}

func (c alertConfig) view(source string) alertView {
	format := c.DiscordFormat
	if format == "" {
		format = "text"
	}
	return alertView{SourceRulesSupported: true, ActivitySupported: true, DiscordFormat: format, Source: source, Threshold: c.Threshold, DiscordConfigured: c.Discord != "", TelegramConfigured: c.TelegramToken != "" && c.TelegramChat != ""}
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
func (s *Service) readAlertConfig(space string) (alertConfig, string, error) {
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
func (s *Service) effectiveAlerts(space string) (alertConfig, string, error) {
	c, source, err := s.readAlertConfig(space)
	if err != nil {
		return alertConfig{}, "", err
	}
	if !validAlertConfig(c) {
		return alertConfig{}, "", errInvalidAlert
	}
	return c, source, nil
}
func validDiscord(v string) bool {
	if len(v) > 2048 {
		return false
	}
	u, e := url.Parse(v)
	if e != nil || u.Scheme != "https" || u.Host != "discord.com" || u.User != nil || u.Fragment != "" || u.RawQuery != "" || u.ForceQuery || u.RawPath != "" || strings.ContainsAny(v, "%#") || !strings.HasPrefix(u.Path, "/api/webhooks/") {
		return false
	}
	parts := strings.Split(strings.TrimPrefix(u.Path, "/api/webhooks/"), "/")
	return len(parts) == 2 && alertDigits(parts[0]) && len(parts[0]) <= 32 && alertToken(parts[1]) && len(parts[1]) <= 256
}
func validTelegram(token, chat string) bool {
	if len(token) == 0 || len(token) > 256 || len(chat) == 0 || len(chat) > 256 {
		return false
	}
	parts := strings.Split(token, ":")
	if len(parts) != 2 || !alertDigits(parts[0]) || len(parts[0]) > 32 || !alertToken(parts[1]) {
		return false
	}
	if strings.HasPrefix(chat, "@") {
		name := strings.TrimPrefix(chat, "@")
		if len(name) == 0 || len(name) > 64 {
			return false
		}
		for _, ch := range name {
			if !((ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') || ch == '_') {
				return false
			}
		}
		return true
	}
	id := strings.TrimPrefix(chat, "-")
	return len(id) <= 20 && alertDigits(id) && strings.Trim(id, "0") != ""
}
func alertDigits(v string) bool {
	if v == "" {
		return false
	}
	for _, ch := range v {
		if ch < '0' || ch > '9' {
			return false
		}
	}
	return true
}
func alertToken(v string) bool {
	if v == "" {
		return false
	}
	for _, ch := range v {
		if !((ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z') || (ch >= '0' && ch <= '9') || ch == '_' || ch == '-') {
			return false
		}
	}
	return true
}
func validAlertConfig(c alertConfig) bool {
	return (c.DiscordFormat == "" || c.DiscordFormat == "text" || c.DiscordFormat == "image") && c.Threshold > 0 && c.Threshold <= 100 && !math.IsNaN(c.Threshold) && !math.IsInf(c.Threshold, 0) && (c.Discord == "" || validDiscord(c.Discord)) && ((c.TelegramToken == "" && c.TelegramChat == "") || validTelegram(c.TelegramToken, c.TelegramChat))
}
func (s *Service) updateAlertConfig(space string, patch map[string]json.RawMessage) (alertView, error) {
	// Serializes configuration changes with notification delivery in this Hub process.
	s.notifyMu.Lock()
	defer s.notifyMu.Unlock()
	if !s.Store.Active(space) {
		return alertView{}, ErrUnauthorized
	}
	// Read legacy settings without using them for delivery, so PATCH can repair
	// a destination that was accepted by an older, weaker validator.
	c, _, err := s.readAlertConfig(space)
	if err != nil {
		return alertView{}, err
	}
	previous := c
	for field, raw := range patch {
		switch field {
		case "discord_format":
			if string(raw) == "null" {
				return alertView{}, errInvalidAlert
			}
			if json.Unmarshal(raw, &c.DiscordFormat) != nil || (c.DiscordFormat != "text" && c.DiscordFormat != "image") {
				return alertView{}, errInvalidAlert
			}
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
			tg, e := decodeAlertObject(strings.NewReader(string(raw)))
			var token, chat string
			if e != nil || len(tg) != 2 || json.Unmarshal(tg["token"], &token) != nil || json.Unmarshal(tg["chat_id"], &chat) != nil || !validTelegram(token, chat) {
				return alertView{}, errInvalidAlert
			}
			c.TelegramToken = token
			c.TelegramChat = chat
		default:
			return alertView{}, errInvalidAlert
		}
	}
	if len(patch) == 0 || !validAlertConfig(c) {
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
	var destinations []string
	if c.Threshold != previous.Threshold {
		// Newly configured destinations keep their normal first-observation behavior.
		destinations, err = s.Store.alertDestinationHashes(space, previous)
		if err != nil {
			return alertView{}, err
		}
	}
	tx, err := s.Store.db.Begin()
	if err != nil {
		return alertView{}, err
	}
	defer tx.Rollback()
	res, err := tx.Exec(`INSERT INTO alert_settings(space,ciphertext) SELECT id,? FROM spaces WHERE id=? AND revoked=0 ON CONFLICT(space) DO UPDATE SET ciphertext=excluded.ciphertext`, data, space)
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
	if c.Threshold != previous.Threshold {
		if err := rebaseAlerts(tx, space, "", previous.Threshold, c.Threshold, false, destinations); err != nil {
			return alertView{}, err
		}
	}
	if err := tx.Commit(); err != nil {
		return alertView{}, err
	}
	return c.view("space"), nil
}

var errInvalidAlert = errors.New("invalid alert settings")

// Reject duplicate members as well as trailing JSON, so a Desktop review and the
// stored configuration cannot disagree about which secret a request contains.
func decodeAlertObject(r io.Reader) (map[string]json.RawMessage, error) {
	dec := json.NewDecoder(r)
	start, err := dec.Token()
	if err != nil || start != json.Delim('{') {
		return nil, errInvalidAlert
	}
	out := make(map[string]json.RawMessage)
	for dec.More() {
		token, err := dec.Token()
		key, ok := token.(string)
		if err != nil || !ok || out[key] != nil {
			return nil, errInvalidAlert
		}
		var value json.RawMessage
		if dec.Decode(&value) != nil {
			return nil, errInvalidAlert
		}
		out[key] = value
	}
	if end, err := dec.Token(); err != nil || end != json.Delim('}') {
		return nil, errInvalidAlert
	}
	var extra any
	if dec.Decode(&extra) != io.EOF {
		return nil, errInvalidAlert
	}
	return out, nil
}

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
		patch, err := decodeAlertObject(r.Body)
		if err != nil {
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
	s.alertTestRoute(mux, space, write)
}
