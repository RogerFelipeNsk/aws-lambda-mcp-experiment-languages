// Spike da Fase 0: um binario Go atras do launcher Node responde dentro de uma
// Lambda Web Function? Mede boot, in_flight e quanto tempo leva para escutar.
package main

import (
	"crypto/rand"
	"encoding/hex"
	"encoding/json"
	"log"
	"net/http"
	"os"
	"runtime"
	"strconv"
	"sync/atomic"
	"time"
)

var (
	started  = time.Now()
	bootID   = newID()
	inFlight atomic.Int64
	peak     atomic.Int64
)

func newID() string {
	b := make([]byte, 8)
	_, _ = rand.Read(b)
	return hex.EncodeToString(b)
}

func instrument(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		n := inFlight.Add(1)
		defer inFlight.Add(-1)
		for p := peak.Load(); n > p && !peak.CompareAndSwap(p, n); p = peak.Load() {
		}
		w.Header().Set("x-lang", "spike-go")
		w.Header().Set("x-boot-id", bootID)
		w.Header().Set("x-in-flight", strconv.FormatInt(n, 10))
		w.Header().Set("x-peak-in-flight", strconv.FormatInt(peak.Load(), 10))
		next.ServeHTTP(w, r)
	})
}

func rssBytes() int64 {
	b, err := os.ReadFile("/proc/self/statm")
	if err != nil {
		return 0
	}
	var size, rss int64
	for i, f := range splitFields(string(b)) {
		v, _ := strconv.ParseInt(f, 10, 64)
		if i == 0 {
			size = v
		} else if i == 1 {
			rss = v
			break
		}
	}
	_ = size
	return rss * int64(os.Getpagesize())
}

func splitFields(s string) []string {
	var out []string
	cur := ""
	for _, c := range s {
		if c == ' ' || c == '\n' {
			if cur != "" {
				out = append(out, cur)
				cur = ""
			}
			continue
		}
		cur += string(c)
	}
	return out
}

func writeJSON(w http.ResponseWriter, v any) {
	w.Header().Set("content-type", "application/json")
	_ = json.NewEncoder(w).Encode(v)
}

func main() {
	addr := os.Getenv("AWS_LAMBDA_HTTP_ENDPOINT")
	if addr == "" {
		addr = "127.0.0.1:8099"
	}
	mux := http.NewServeMux()
	mux.HandleFunc("GET /healthz", func(w http.ResponseWriter, r *http.Request) { writeJSON(w, map[string]any{"ok": true}) })
	mux.HandleFunc("GET /meta", func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, map[string]any{
			"boot_id": bootID, "pid": os.Getpid(), "ppid": os.Getppid(), "uptime_ms": time.Since(started).Milliseconds(),
			"in_flight": inFlight.Load(), "peak_in_flight": peak.Load(), "rss_bytes": rssBytes(),
			"gomaxprocs": runtime.GOMAXPROCS(0), "numcpu": runtime.NumCPU(), "go": runtime.Version(),
			"listen": addr, "aws_region": os.Getenv("AWS_REGION"),
		})
	})
	mux.HandleFunc("GET /busy", func(w http.ResponseWriter, r *http.Request) {
		ms, _ := strconv.Atoi(r.URL.Query().Get("ms"))
		time.Sleep(time.Duration(ms) * time.Millisecond)
		writeJSON(w, map[string]any{"boot_id": bootID, "in_flight": inFlight.Load(), "slept_ms": ms})
	})
	log.SetFlags(0)
	log.Printf(`{"msg":"boot","boot_id":%q,"listen":%q,"init_ms":%.3f}`, bootID, addr, float64(time.Since(started).Microseconds())/1000)
	srv := &http.Server{Addr: addr, Handler: instrument(mux), ReadHeaderTimeout: 10 * time.Second}
	log.Fatal(srv.ListenAndServe())
}
