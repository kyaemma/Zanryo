package main

import (
	"context"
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
	if len(os.Args) == 2 && os.Args[1] == "healthcheck" {
		c := http.Client{Timeout: 3 * time.Second}
		listen := os.Getenv("HUB_LISTEN")
		if listen == "" {
			listen = "127.0.0.1:8080"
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
	c, err := hub.ConfigFromEnv()
	if err != nil {
		log.Fatal(err)
	}
	store, err := hub.OpenStore(c.DB)
	if err != nil {
		log.Fatal("open database: ", err)
	}
	defer store.Close()
	service := &hub.Service{C: c, Store: store, Client: &http.Client{Timeout: c.Timeout, CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}, Collect: hub.CollectCodex}
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	done := make(chan struct{})
	go func() { defer close(done); service.Run(ctx) }()
	server := &http.Server{Addr: c.Listen, Handler: service.Handler(), ReadHeaderTimeout: 5 * time.Second, IdleTimeout: 30 * time.Second}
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
	<-done
	if failed {
		os.Exit(1)
	}
}
