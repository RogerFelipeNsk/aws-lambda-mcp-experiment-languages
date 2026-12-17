// Package domain contém as regras do contrato: entidades, tokenizer, filtro de
// produtos, embedder de hashing e simulação de preço. Só usa a stdlib.
package domain

import (
	"errors"
	"fmt"
)

// ErrNotFound é o erro de negócio para entidade inexistente.
var ErrNotFound = errors.New("not found")

// InvalidArgumentError indica argumento fora do contrato (vira -32602 / isError).
type InvalidArgumentError struct {
	Field  string
	Reason string
}

func (e *InvalidArgumentError) Error() string {
	return fmt.Sprintf("invalid argument %q: %s", e.Field, e.Reason)
}

func invalid(field, format string, args ...any) error {
	return &InvalidArgumentError{Field: field, Reason: fmt.Sprintf(format, args...)}
}
