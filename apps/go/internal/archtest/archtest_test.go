// Package archtest impõe as regras da arquitetura hexagonal que o compilador
// Go não impõe: domain só usa stdlib; ports só stdlib + domain; application só
// stdlib + domain + ports; nenhum pacote do núcleo importa adapters.
package archtest

import (
	"go/build"
	"path/filepath"
	"strings"
	"testing"
)

const module = "github.com/rogerfelipe/mcp-lang-exp/apps/go"

func isStdlib(path string) bool {
	first, _, _ := strings.Cut(path, "/")
	return !strings.Contains(first, ".")
}

func imports(t *testing.T, rel string) []string {
	t.Helper()
	pkg, err := build.Default.ImportDir(filepath.Join("..", rel), 0)
	if err != nil {
		t.Fatalf("import %s: %v", rel, err)
	}
	return pkg.Imports // só código de produção; imports de teste ficam fora
}

func TestLayering(t *testing.T) {
	rules := map[string][]string{
		"domain":      {},
		"ports":       {module + "/internal/domain"},
		"application": {module + "/internal/domain", module + "/internal/ports"},
	}
	for pkg, allowed := range rules {
		for _, imp := range imports(t, pkg) {
			if isStdlib(imp) {
				continue
			}
			ok := false
			for _, a := range allowed {
				ok = ok || imp == a
			}
			if !ok {
				t.Errorf("internal/%s imports forbidden package %q", pkg, imp)
			}
		}
	}
}

func TestDomainHasNoIOPackages(t *testing.T) {
	forbidden := []string{"net", "net/http", "os", "encoding/json", "database/sql", "log/slog"}
	for _, imp := range imports(t, "domain") {
		for _, f := range forbidden {
			if imp == f {
				t.Errorf("internal/domain imports I/O package %q", imp)
			}
		}
	}
}
