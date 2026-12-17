package domain

import "math"

// EmbedDims é a dimensão do embedder de hashing (e do Titan v2 configurado).
const EmbedDims = 256

// FNV1a32 calcula FNV-1a de 32 bits sobre os bytes do token.
func FNV1a32(token string) uint32 {
	h := uint32(0x811c9dc5)
	for i := 0; i < len(token); i++ {
		h ^= uint32(token[i])
		h *= 0x01000193
	}
	return h
}

// HashEmbed devolve o vetor de contagens com sinal (contrato 4.4) como float32.
// Os valores são inteiros pequenos, então float32 os representa exatamente.
func HashEmbed(text string) []float32 {
	v := make([]float32, EmbedDims)
	for _, t := range Tokenize(text) {
		h := FNV1a32(t)
		idx := h % EmbedDims
		if h>>31 == 1 {
			v[idx]--
		} else {
			v[idx]++
		}
	}
	return v
}

// Cosine calcula a similaridade de cosseno em float64; norma zero devolve 0.
func Cosine(a, b []float32) float64 {
	var dot, na, nb float64
	for i := range min(len(a), len(b)) {
		x, y := float64(a[i]), float64(b[i])
		dot += x * y
		na += x * x
		nb += y * y
	}
	if na == 0 || nb == 0 {
		return 0
	}
	return dot / (math.Sqrt(na) * math.Sqrt(nb))
}
