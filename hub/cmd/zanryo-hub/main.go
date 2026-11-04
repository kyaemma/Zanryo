package main

import (
	"context"
	"encoding/json"
	"flag"
	"fmt"
	"log"
	"net"
	"net/http"
	"os"
	"os/signal"
	"syscall"
	"time"

	"github.com/kyaemma/Zanryo/hub/internal/hub"
)

func main() {
	if len(os.Args) >= 2 && os.Args[1] == "codex-helper" {
		flags := flag.NewFlagSet("codex-helper", flag.ExitOnError)
		socket := flags.String("socket", "", "private Unix socket path")
		binary := flags.String("codex", "", "absolute Codex executable")
		home := flags.String("home", "", "private Codex profile")
		hubUID := flags.Int("hub-uid", -1, "authorized Hub UID")
		hubGID := flags.Int("hub-gid", -1, "authorized Hub group")
		_ = flags.Parse(os.Args[2:])
		if flags.NArg() != 0 {
			log.Fatal("unexpected helper argument")
		}
		ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
		defer stop()
		if err := hub.ServeIsolatedCodex(ctx, *socket, *binary, *home, *hubUID, *hubGID, time.Minute); err != nil {
			log.Fatal(err)
		}
		return
	}
	if len(os.Args) == 2 && os.Args[1] == "healthcheck" {
		c := http.Client{Timeout: 3 * time.Second}
		listen := os.Getenv("HUB_LISTEN")
		if listen == "" {
			listen = "127.0.0.1:7007"
		}
		host, port, e := net.SplitHostPort(listen)
		if e != nil {
			os.Exit(1)
		}
		if host == "" || host == "0.0.0.0" {
			host = "127.0.0.1"
		} else if host == "::" {
			host = "::1"
		}
		r, e := c.Get("http://" + net.JoinHostPort(host, port) + "/health")
		if e != nil {
			os.Exit(1)
		}
		r.Body.Close()
		if r.StatusCode != 200 {
			os.Exit(1)
		}
		return
	}
	if len(os.Args) >= 2 && os.Args[1] == "key" {
		if err := keyCommand(os.Args[2:]); err != nil {
			log.Fatal(err)
		}
		return
	}
	if len(os.Args) >= 2 && os.Args[1] == "source" {
		if err := sourceCommand(os.Args[2:]); err != nil {
			log.Fatal(err)
		}
		return
	}
	c, err := hub.ConfigFromEnv()
	if err != nil {
		log.Fatal(err)
	}
	store, err := hub.OpenStore(c.DB)
	if err != nil {
		log.Fatal("open database: ", err)
	}
	defer store.Close()
	if c.Enabled && !store.Active(c.CodexSpace) {
		log.Fatal("HUB_CODEX_SPACE is not an active key ID")
	}
	if (c.Discord != "" || c.TelegramToken != "") && !store.Active(c.AlertSpace) {
		log.Fatal("HUB_ALERT_SPACE is not an active key ID")
	}
	service := &hub.Service{C: c, Store: store, Client: &http.Client{Timeout: c.Timeout, CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}, Collect: hub.CollectCodex}
	if c.CodexSocket != "" {
		service.Collect = func(ctx context.Context, _ string) (hub.Observation, error) {
			return hub.CollectIsolatedCodex(ctx, c.CodexSocket, c.CodexHelperUID)
		}
	}
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	done := make(chan struct{})
	go func() { defer close(done); service.Run(ctx) }()
	server := &http.Server{Addr: c.Listen, Handler: service.Handler(), ReadHeaderTimeout: 5 * time.Second, ReadTimeout: 15 * time.Second, WriteTimeout: 2*c.Timeout + 15*time.Second, IdleTimeout: 30 * time.Second, MaxHeaderBytes: 16 << 10}
	errs := make(chan error, 1)
	go func() { errs <- server.ListenAndServe() }()
	log.Printf("hub listening on %s; codex enabled=%t", c.Listen, c.Enabled)
	failed := false
	select {
	case <-ctx.Done():
	case err = <-errs:
		if err != http.ErrServerClosed {
			log.Print("HTTP server stopped")
			failed = true
			stop()
		}
	}
	shutdown, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	server.Shutdown(shutdown)
	stop()
	service.Close()
	<-done
	if failed {
		os.Exit(1)
	}
}

func sourceCommand(args []string) error {
	if len(args) != 4 || args[0] != "create" {
		return fmt.Errorf("usage: source create <space-id> <source-id> <label>")
	}
	c, err := hub.ConfigFromEnv()
	if err != nil {
		return err
	}
	store, err := hub.OpenStore(c.DB)
	if err != nil {
		return err
	}
	defer store.Close()
	home, err := store.CreateManagedSource(c, args[1], args[2], args[3])
	if err != nil {
		return err
	}
	return json.NewEncoder(os.Stdout).Encode(map[string]string{"id": args[2], "label": args[3], "codex_home": home})
}

func keyCommand(args []string) error {
	if len(args) < 1 {
		return fmt.Errorf("usage: key create [label] | key list | key revoke <id>")
	}
	path := os.Getenv("HUB_DB")
	if path == "" {
		path = "./zanryo.db"
	}
	store, err := hub.OpenStore(path)
	if err != nil {
		return err
	}
	defer store.Close()
	enc := json.NewEncoder(os.Stdout)
	switch args[0] {
	case "create":
		if len(args) > 2 {
			return fmt.Errorf("usage: key create [label]")
		}
		label := "space"
		if len(args) == 2 {
			label = args[1]
		}
		info, key, err := store.CreateKey(label)
		if err != nil {
			return err
		}
		return enc.Encode(map[string]any{"id": info.ID, "label": info.Label, "key": key})
	case "list":
		if len(args) != 1 {
			return fmt.Errorf("usage: key list")
		}
		v, err := store.ListKeys()
		if err != nil {
			return err
		}
		return enc.Encode(v)
	case "revoke":
		if len(args) != 2 {
			return fmt.Errorf("usage: key revoke <id>")
		}
		if err := store.Revoke(args[1]); err != nil {
			return err
		}
		return enc.Encode(map[string]string{"id": args[1], "status": "revoked"})
	default:
		return fmt.Errorf("usage: key create [label] | key list | key revoke <id>")
	}
}
