package domain

import "strings"

var stopwords = map[string]struct{}{}

func init() {
	for w := range strings.FieldsSeq("a an and are as at be by for from how in is it of on or the to with what do does can my i") {
		stopwords[w] = struct{}{}
	}
}

func isAlnum(b byte) bool { return (b >= 'a' && b <= 'z') || (b >= '0' && b <= '9') }

// Tokenize aplica o tokenizer do contrato (4.1): lowercase ASCII, separa em tudo
// fora de [a-z0-9], descarta tokens < 2 chars e stopwords; mantém ordem e duplicatas.
func Tokenize(text string) []string {
	lower := strings.ToLower(text)
	var out []string
	start := -1
	flush := func(end int) {
		if start < 0 {
			return
		}
		tok := lower[start:end]
		start = -1
		if len(tok) < 2 {
			return
		}
		if _, stop := stopwords[tok]; stop {
			return
		}
		out = append(out, tok)
	}
	for i := 0; i < len(lower); i++ {
		if isAlnum(lower[i]) {
			if start < 0 {
				start = i
			}
			continue
		}
		flush(i)
	}
	flush(len(lower))
	return out
}
