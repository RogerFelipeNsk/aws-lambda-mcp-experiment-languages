//go:build linux

package runtimeinfo

import (
	"bytes"
	"os"
	"strconv"
)

// RSSBytes lê o RSS atual de /proc/self/statm (páginas residentes × page size).
func RSSBytes() int64 {
	raw, err := os.ReadFile("/proc/self/statm")
	if err != nil {
		return 0
	}
	fields := bytes.Fields(raw)
	if len(fields) < 2 {
		return 0
	}
	pages, err := strconv.ParseInt(string(fields[1]), 10, 64)
	if err != nil {
		return 0
	}
	return pages * int64(os.Getpagesize())
}
