package httpapi_test

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/adapters/inbound/httpapi"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/config"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/container"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/logging"
	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/runtimeinfo"
)

const token = "test-token"

func newServer(t *testing.T, fault bool) *httptest.Server {
	t.Helper()
	env := map[string]string{"MCP_API_TOKEN": token, "SEED_DIR": "../../../../../../data/seed"}
	if fault {
		env["ALLOW_FAULT_INJECTION"] = "1"
	}
	cfg, err := config.Load(func(k string) string { return env[k] })
	if err != nil {
		t.Fatal(err)
	}
	c, err := container.Build(t.Context(), cfg, runtimeinfo.New(time.Now()), logging.New(io.Discard, "error"))
	if err != nil {
		t.Fatal(err)
	}
	srv := httptest.NewServer(c.Handler)
	t.Cleanup(srv.Close)
	return srv
}

func do(t *testing.T, method, url string, auth bool, body string) *http.Response {
	t.Helper()
	var rd io.Reader
	if body != "" {
		rd = strings.NewReader(body)
	}
	req, _ := http.NewRequestWithContext(t.Context(), method, url, rd)
	if auth {
		req.Header.Set("Authorization", "Bearer "+token)
	}
	if body != "" {
		req.Header.Set("Content-Type", "application/json")
		req.Header.Set("Accept", "application/json, text/event-stream")
	}
	res, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { res.Body.Close() })
	return res
}

func checkInstr(t *testing.T, res *http.Response) {
	t.Helper()
	for _, h := range []string{"x-lang", "x-boot-id", "x-in-flight", "x-peak-in-flight"} {
		if res.Header.Get(h) == "" {
			t.Errorf("%s %d: header %s ausente", res.Request.URL.Path, res.StatusCode, h)
		}
	}
}

func TestStatusAndHeaders(t *testing.T) {
	srv := newServer(t, false)
	cases := []struct {
		method, path string
		auth         bool
		want         int
	}{
		{"GET", "/healthz", false, 200},
		{"GET", "/meta", false, 200},
		{"POST", "/mcp", false, 401},
		{"GET", "/busy?ms=0", false, 401},
		{"GET", "/nope", false, 404},
		{"GET", "/mcp", true, 405},
		{"DELETE", "/mcp", true, 405},
		{"GET", "/busy?ms=10001", true, 400},
		{"GET", "/busy?ms=abc", true, 400},
		{"GET", "/fail?mode=http500", true, 500},
		{"GET", "/fail?mode=panic", true, 403},
		{"GET", "/fail?mode=crash", true, 403},
	}
	for _, c := range cases {
		res := do(t, c.method, srv.URL+c.path, c.auth, "")
		if res.StatusCode != c.want {
			t.Errorf("%s %s = %d, want %d", c.method, c.path, res.StatusCode, c.want)
		}
		checkInstr(t, res)
		if c.want == 401 && res.Header.Get("WWW-Authenticate") != "Bearer" {
			t.Errorf("%s: WWW-Authenticate ausente", c.path)
		}
	}
}

func TestPanicRecoveredSameBoot(t *testing.T) {
	srv := newServer(t, true)
	boot := do(t, "GET", srv.URL+"/healthz", false, "").Header.Get("x-boot-id")
	res := do(t, "GET", srv.URL+"/fail?mode=panic", true, "")
	body, _ := io.ReadAll(res.Body)
	if res.StatusCode != 500 || !strings.Contains(string(body), "internal error") {
		t.Fatalf("panic: %d %s", res.StatusCode, body)
	}
	after := do(t, "GET", srv.URL+"/healthz", false, "")
	if after.Header.Get("x-boot-id") != boot || after.Header.Get("x-in-flight") != "1" {
		t.Fatalf("boot %s -> %s, in_flight %s", boot, after.Header.Get("x-boot-id"), after.Header.Get("x-in-flight"))
	}
}

func TestBusyStacks(t *testing.T) {
	srv := newServer(t, false)
	start := time.Now()
	var wg sync.WaitGroup
	var maxSeen atomic.Int64
	for range 20 {
		wg.Go(func() {
			res := do(t, "GET", srv.URL+"/busy?ms=300", true, "")
			var n int64
			fmt.Sscan(res.Header.Get("x-in-flight"), &n)
			for {
				m := maxSeen.Load()
				if n <= m || maxSeen.CompareAndSwap(m, n) {
					break
				}
			}
			if res.StatusCode != 200 {
				t.Errorf("busy status %d", res.StatusCode)
			}
		})
	}
	wg.Wait()
	if wall := time.Since(start); wall > 1500*time.Millisecond {
		t.Fatalf("20x300ms levou %v (serializou?)", wall)
	}
	if maxSeen.Load() < 2 {
		t.Fatalf("x-in-flight max = %d", maxSeen.Load())
	}
}

func rpc(t *testing.T, url, method string, params any) map[string]any {
	t.Helper()
	b, _ := json.Marshal(map[string]any{"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
	res := do(t, "POST", url+"/mcp", true, string(b))
	raw, _ := io.ReadAll(res.Body)
	if res.StatusCode != 200 {
		t.Fatalf("%s: %d %s", method, res.StatusCode, raw)
	}
	var out map[string]any
	if err := json.Unmarshal(raw, &out); err != nil {
		t.Fatalf("%s: %v %s", method, err, raw)
	}
	return out
}

func TestMCPStateless(t *testing.T) {
	srv := newServer(t, false)
	list := rpc(t, srv.URL, "tools/list", map[string]any{})
	tools := list["result"].(map[string]any)["tools"].([]any)
	if len(tools) != 5 {
		t.Fatalf("tools = %d", len(tools))
	}
	call := rpc(t, srv.URL, "tools/call", map[string]any{"name": "price_simulation",
		"arguments": map[string]any{"product_id": "p-0001", "iterations": 100000, "seed": 42}})
	sc := call["result"].(map[string]any)["structuredContent"].(map[string]any)
	if sc["checksum"] != "7aa70686f7b287ae" {
		t.Fatalf("checksum %v", sc["checksum"])
	}
	nf := rpc(t, srv.URL, "tools/call", map[string]any{"name": "get_product", "arguments": map[string]any{"id": "p-9999"}})
	r := nf["result"].(map[string]any)
	if r["isError"] != true || !strings.Contains(fmt.Sprint(r["content"]), "not found") {
		t.Fatalf("not found: %v", r)
	}
	for _, tl := range tools {
		if tl.(map[string]any)["outputSchema"] == nil {
			t.Errorf("%v sem outputSchema", tl.(map[string]any)["name"])
		}
	}
}

func TestInvalidJSON(t *testing.T) {
	srv := newServer(t, false)
	res := do(t, "POST", srv.URL+"/mcp", true, "{not json")
	raw, _ := io.ReadAll(res.Body)
	if res.StatusCode != 400 && !bytes.Contains(raw, []byte("-32700")) {
		t.Fatalf("%d %s", res.StatusCode, raw)
	}
}

// Plano Go, item 3: /healthz responde rápido com 8 simulações de 2M em curso.
func TestHealthzUnderCPU(t *testing.T) {
	srv := newServer(t, false)
	var wg sync.WaitGroup
	for i := range 8 {
		wg.Go(func() {
			rpc(t, srv.URL, "tools/call", map[string]any{"name": "price_simulation",
				"arguments": map[string]any{"product_id": "p-0001", "iterations": 2_000_000, "seed": i}})
		})
	}
	time.Sleep(30 * time.Millisecond)
	var worst time.Duration
	for range 5 {
		t0 := time.Now()
		do(t, "GET", srv.URL+"/healthz", false, "")
		worst = max(worst, time.Since(t0))
		time.Sleep(10 * time.Millisecond)
	}
	wg.Wait()
	// com -race tudo fica ~10x mais lento; o limite do plano (50 ms) vale sem -race
	limit := 50 * time.Millisecond
	if raceEnabled {
		limit = 250 * time.Millisecond
	}
	if worst > limit {
		t.Fatalf("/healthz pior caso %v > %v", worst, limit)
	}
	t.Logf("/healthz pior caso com 8x2M em curso: %v", worst)
}

func TestCrashCallsExit(t *testing.T) {
	var code atomic.Int64
	code.Store(-1)
	stats := runtimeinfo.New(time.Now())
	h := httpapi.NewRouter(httpapi.Deps{Stats: stats, Logger: logging.New(io.Discard, "error"), Token: token,
		AllowFaultInjection: true, MCP: http.NotFoundHandler(), Exit: func(c int) { code.Store(int64(c)) }})
	srv := httptest.NewServer(h)
	defer srv.Close()
	do(t, "GET", srv.URL+"/fail?mode=crash", true, "")
	if code.Load() != 1 {
		t.Fatalf("exit code = %d", code.Load())
	}
}
