// Command server sobe o MCP server: config → container → listen → shutdown.
package main

import (
	"context"
	"errors"
	"net"
	"net/http"
	"os"
	"os/signal"
	"syscall"
	"time"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/config"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/container"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/logging"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/runtimeinfo"
)

const drainTimeout = 800 * time.Millisecond

func main() {
	os.Exit(run())
}

func run() int {
	start := time.Now()
	stats := runtimeinfo.New(start)
	cfg, err := config.Load(os.Getenv)
	if err != nil {
		logging.New(os.Stdout, "info").Error("config", "boot_id", stats.BootID(), "error", err.Error())
		return 1
	}
	logger := logging.New(os.Stdout, cfg.LogLevel)

	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGTERM, syscall.SIGINT)
	defer stop()

	c, err := container.Build(ctx, cfg, stats, logger)
	if err != nil {
		logger.Error("container", "boot_id", stats.BootID(), "error", err.Error())
		return 1
	}

	ln, err := net.Listen("tcp", cfg.ListenAddr)
	if err != nil {
		logger.Error("listen", "boot_id", stats.BootID(), "listen", cfg.ListenAddr, "error", err.Error())
		return 1
	}
	srv := &http.Server{
		Handler:           c.Handler,
		ReadHeaderTimeout: 10 * time.Second,
		IdleTimeout:       120 * time.Second,
	}
	logger.Info("boot", "boot_id", stats.BootID(), "init_ms", stats.InitMS(), "listen", cfg.ListenAddr,
		"app_mode", cfg.AppMode, "startup_ms", logging.MS(time.Since(start)))

	serveErr := make(chan error, 1)
	go func() { serveErr <- srv.Serve(ln) }()

	select {
	case err := <-serveErr:
		logger.Error("serve", "boot_id", stats.BootID(), "error", err.Error())
		return 1
	case <-ctx.Done():
	}

	logger.Info("shutdown", "boot_id", stats.BootID(), "in_flight", stats.InFlight())
	sctx, cancel := context.WithTimeout(context.Background(), drainTimeout)
	defer cancel()
	if err := srv.Shutdown(sctx); err != nil && !errors.Is(err, context.DeadlineExceeded) {
		logger.Error("shutdown", "boot_id", stats.BootID(), "error", err.Error())
	}
	return 0
}
