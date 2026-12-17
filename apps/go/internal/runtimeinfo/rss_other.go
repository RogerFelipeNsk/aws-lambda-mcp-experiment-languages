//go:build !linux

package runtimeinfo

import "syscall"

// RSSBytes fora do Linux: melhor esforço com getrusage, que devolve o RSS
// MÁXIMO (não o atual). No macOS ru_maxrss já vem em bytes.
func RSSBytes() int64 {
	var ru syscall.Rusage
	if err := syscall.Getrusage(syscall.RUSAGE_SELF, &ru); err != nil {
		return 0
	}
	return ru.Maxrss
}
