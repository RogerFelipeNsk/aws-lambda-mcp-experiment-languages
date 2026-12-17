// Package runtimeinfo guarda a identidade do processo e os contadores atômicos
// de instrumentação (o único estado mutável global permitido).
package runtimeinfo

import (
	"crypto/rand"
	"encoding/hex"
	"math"
	"os"
	"runtime"
	"runtime/debug"
	"sync/atomic"
	"time"

	"github.com/rogerfelipe/mcp-lang-exp/apps/go/internal/ports"
)

// Stats implementa ports.RuntimeStats.
type Stats struct {
	bootID   string
	start    time.Time
	initNS   atomic.Int64
	inFlight atomic.Int64
	peak     atomic.Int64
}

// New gera o boot_id (UUID v4) e marca o início do processo.
func New(start time.Time) *Stats {
	return &Stats{bootID: newUUIDv4(), start: start}
}

func newUUIDv4() string {
	var b [16]byte
	_, _ = rand.Read(b[:]) // crypto/rand.Read nunca falha (Go 1.24+)
	b[6] = (b[6] & 0x0f) | 0x40
	b[8] = (b[8] & 0x3f) | 0x80
	h := hex.EncodeToString(b[:])
	return h[0:8] + "-" + h[8:12] + "-" + h[12:16] + "-" + h[16:20] + "-" + h[20:32]
}

// BootID devolve o identificador do processo.
func (s *Stats) BootID() string { return s.bootID }

// SetInit registra o tempo de montagem do container.
func (s *Stats) SetInit(d time.Duration) { s.initNS.Store(int64(d)) }

// InitMS devolve o tempo de montagem em ms com fração.
func (s *Stats) InitMS() float64 {
	return math.Round(float64(s.initNS.Load())/1e3) / 1e3
}

// Enter incrementa in_flight e atualiza o pico. Devolve (in_flight, peak).
func (s *Stats) Enter() (int64, int64) {
	cur := s.inFlight.Add(1)
	for {
		p := s.peak.Load()
		if cur <= p {
			return cur, p
		}
		if s.peak.CompareAndSwap(p, cur) {
			return cur, cur
		}
	}
}

// Exit decrementa in_flight.
func (s *Stats) Exit() { s.inFlight.Add(-1) }

// InFlight devolve o valor atual.
func (s *Stats) InFlight() int64 { return s.inFlight.Load() }

// Snapshot implementa ports.RuntimeStats.
func (s *Stats) Snapshot() ports.RuntimeSnapshot {
	return ports.RuntimeSnapshot{
		BootID:       s.bootID,
		PID:          os.Getpid(),
		UptimeMS:     time.Since(s.start).Milliseconds(),
		InitMS:       s.InitMS(),
		InFlight:     s.inFlight.Load(),
		PeakInFlight: s.peak.Load(),
		RSSBytes:     RSSBytes(),
		LangVersion:  runtime.Version(),
		GoMaxProcs:   runtime.GOMAXPROCS(0),
	}
}

// ModuleVersion devolve "path version" de uma dependência do binário.
func ModuleVersion(path string) string {
	if bi, ok := debug.ReadBuildInfo(); ok {
		for _, m := range bi.Deps {
			if m.Path == path {
				if m.Replace != nil {
					m = m.Replace
				}
				return m.Path + " " + m.Version
			}
		}
	}
	return path + " (unknown)"
}
