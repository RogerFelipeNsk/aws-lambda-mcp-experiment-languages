// Package httpapi é o adapter de entrada HTTP: roteamento, middleware
// (instrumentação, log, recover, auth) e os endpoints fora do MCP.
package httpapi

import (
	"crypto/subtle"
	"encoding/json"
	"log/slog"
	"net/http"
	"os"
	"strconv"
	"strings"
	"time"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/application"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/logging"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/runtimeinfo"
)

// Deps são as dependências do adapter HTTP, injetadas pelo container.
type Deps struct {
	App                 *application.App
	Stats               *runtimeinfo.Stats
	Logger              *slog.Logger
	Token               string
	AllowFaultInjection bool
	MCP                 http.Handler
	// Exit é chamado em /fail?mode=crash (os.Exit em produção; trocável em teste).
	Exit func(code int)
}

// NewRouter monta o http.Handler completo.
func NewRouter(d Deps) http.Handler {
	if d.Exit == nil {
		d.Exit = os.Exit
	}
	auth := bearer(d.Token)
	mux := http.NewServeMux()
	mux.Handle("/mcp", auth(d.MCP))
	mux.HandleFunc("GET /healthz", func(w http.ResponseWriter, _ *http.Request) {
		writeJSON(w, http.StatusOK, map[string]bool{"ok": true})
	})
	mux.HandleFunc("GET /meta", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, http.StatusOK, d.App.RuntimeInfo.Execute(r.Context()))
	})
	mux.Handle("GET /busy", auth(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		ms := 200
		if raw := r.URL.Query().Get("ms"); raw != "" {
			v, err := strconv.Atoi(raw)
			if err != nil || v < 0 || v > 10000 {
				writeJSON(w, http.StatusBadRequest, errBody("ms must be an integer between 0 and 10000"))
				return
			}
			ms = v
		}
		t := time.NewTimer(time.Duration(ms) * time.Millisecond)
		defer t.Stop()
		select {
		case <-t.C:
		case <-r.Context().Done():
			return
		}
		writeJSON(w, http.StatusOK, map[string]any{
			"boot_id": d.Stats.BootID(), "in_flight": d.Stats.InFlight(), "slept_ms": ms,
		})
	})))
	mux.Handle("GET /fail", auth(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch mode := r.URL.Query().Get("mode"); mode {
		case "http500":
			writeJSON(w, http.StatusInternalServerError, errBody("injected http500"))
		case "panic", "crash":
			if !d.AllowFaultInjection {
				writeJSON(w, http.StatusForbidden, errBody("fault injection disabled"))
				return
			}
			if mode == "crash" {
				d.Logger.Error("injected crash", "boot_id", d.Stats.BootID())
				d.Exit(1)
				return
			}
			panic("injected panic")
		default:
			writeJSON(w, http.StatusBadRequest, errBody("mode must be http500, panic or crash"))
		}
	})))
	mux.HandleFunc("/", func(w http.ResponseWriter, _ *http.Request) {
		writeJSON(w, http.StatusNotFound, errBody("not found"))
	})
	return instrument(d, mux)
}

func errBody(msg string) map[string]string { return map[string]string{"error": msg} }

func writeJSON(w http.ResponseWriter, status int, v any) {
	w.Header().Set("Content-Type", "application/json")
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(v)
}

// bearer valida Authorization: Bearer <token> em tempo constante.
func bearer(token string) func(http.Handler) http.Handler {
	want := []byte(token)
	return func(next http.Handler) http.Handler {
		return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			got, ok := strings.CutPrefix(r.Header.Get("Authorization"), "Bearer ")
			if !ok || subtle.ConstantTimeCompare([]byte(got), want) != 1 {
				w.Header().Set("WWW-Authenticate", `Bearer`)
				writeJSON(w, http.StatusUnauthorized, errBody("unauthorized"))
				return
			}
			next.ServeHTTP(w, r)
		})
	}
}

// statusWriter guarda o status e se o cabeçalho já saiu.
type statusWriter struct {
	http.ResponseWriter
	status int
	wrote  bool
}

func (s *statusWriter) WriteHeader(code int) {
	if !s.wrote {
		s.status, s.wrote = code, true
	}
	s.ResponseWriter.WriteHeader(code)
}

func (s *statusWriter) Write(b []byte) (int, error) {
	if !s.wrote {
		s.status, s.wrote = http.StatusOK, true
	}
	return s.ResponseWriter.Write(b)
}

func (s *statusWriter) Flush() {
	if f, ok := s.ResponseWriter.(http.Flusher); ok {
		s.wrote = true
		f.Flush()
	}
}

func (s *statusWriter) Unwrap() http.ResponseWriter { return s.ResponseWriter }

// instrument é o middleware mais externo: in_flight, headers x-*, recover e log.
func instrument(d Deps, next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		start := time.Now()
		inFlight, peak := d.Stats.Enter()
		h := w.Header()
		h.Set("x-lang", "go")
		h.Set("x-boot-id", d.Stats.BootID())
		h.Set("x-in-flight", strconv.FormatInt(inFlight, 10))
		h.Set("x-peak-in-flight", strconv.FormatInt(peak, 10))
		sw := &statusWriter{ResponseWriter: w}
		defer func() {
			rec := recover()
			if rec == http.ErrAbortHandler {
				d.Stats.Exit()
				panic(rec) // aborto intencional: deixa o net/http fechar a conexão
			}
			if rec != nil {
				d.Logger.Error("panic recovered", "boot_id", d.Stats.BootID(), "path", r.URL.Path, "panic", rec)
				if !sw.wrote {
					writeJSON(sw, http.StatusInternalServerError, errBody("internal error"))
				}
			}
			d.Stats.Exit()
			d.Logger.Info("http", "boot_id", d.Stats.BootID(), "method", r.Method, "path", r.URL.Path,
				"status", sw.status, "duration_ms", logging.MS(time.Since(start)),
				"in_flight", inFlight, "rss_bytes", runtimeinfo.RSSBytes())
		}()
		next.ServeHTTP(sw, r)
	})
}
