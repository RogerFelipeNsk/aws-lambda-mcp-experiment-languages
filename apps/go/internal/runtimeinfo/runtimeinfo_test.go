package runtimeinfo

import (
	"regexp"
	"sync"
	"testing"
	"time"
)

func TestBootIDIsUUIDv4(t *testing.T) {
	re := regexp.MustCompile(`^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$`)
	if id := New(time.Now()).BootID(); !re.MatchString(id) {
		t.Fatalf("boot id %q", id)
	}
}

func TestConcurrentInFlight(t *testing.T) {
	s := New(time.Now())
	var wg sync.WaitGroup
	start := make(chan struct{})
	for range 64 {
		wg.Go(func() {
			<-start
			s.Enter()
			time.Sleep(20 * time.Millisecond)
			s.Exit()
		})
	}
	close(start)
	wg.Wait()
	snap := s.Snapshot()
	if snap.InFlight != 0 || snap.PeakInFlight < 2 || snap.PeakInFlight > 64 {
		t.Fatalf("in_flight=%d peak=%d", snap.InFlight, snap.PeakInFlight)
	}
}
