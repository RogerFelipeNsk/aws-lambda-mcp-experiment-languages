// Package logging cria o logger JSON por linha no stdout (contrato seção 6).
package logging

import (
	"io"
	"log/slog"
	"strings"
	"time"
)

// New cria um slog.Logger JSON. A chave "time" vira "ts" (UTC, ms).
func New(w io.Writer, level string) *slog.Logger {
	var lv slog.Level
	switch strings.ToLower(level) {
	case "debug":
		lv = slog.LevelDebug
	case "warn":
		lv = slog.LevelWarn
	case "error":
		lv = slog.LevelError
	default:
		lv = slog.LevelInfo
	}
	h := slog.NewJSONHandler(w, &slog.HandlerOptions{
		Level: lv,
		ReplaceAttr: func(groups []string, a slog.Attr) slog.Attr {
			if len(groups) == 0 && a.Key == slog.TimeKey {
				return slog.String("ts", a.Value.Time().UTC().Format("2006-01-02T15:04:05.000Z"))
			}
			return a
		},
	})
	return slog.New(h).With("lang", "go")
}

// MS converte duração em ms com 3 casas.
func MS(d time.Duration) float64 {
	return float64(d.Microseconds()) / 1e3
}
