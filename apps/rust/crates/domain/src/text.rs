//! Tokenizer do contrato (seção 4.1).

pub const STOPWORDS: [&str; 26] = [
    "a", "an", "and", "are", "as", "at", "be", "by", "for", "from", "how", "in", "is", "it", "of",
    "on", "or", "the", "to", "with", "what", "do", "does", "can", "my", "i",
];

fn is_stopword(t: &str) -> bool {
    STOPWORDS.contains(&t)
}

/// lowercase ASCII, separa em tudo fora de `[a-z0-9]`, descarta tokens com < 2
/// caracteres e stopwords. Ordem e duplicatas preservadas.
pub fn tokenize(text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    lower
        .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
        .filter(|t| t.len() >= 2 && !is_stopword(t))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_example() {
        assert_eq!(
            tokenize("How do I return Wireless-Earbuds, 2x?"),
            vec!["return", "wireless", "earbuds", "2x"]
        );
    }

    #[test]
    fn empty_string() {
        assert!(tokenize("").is_empty());
    }

    #[test]
    fn only_stopwords() {
        assert!(tokenize("the a of AND with I my").is_empty());
    }

    #[test]
    fn digits_are_tokens() {
        assert_eq!(tokenize("model 2024 x9 7"), vec!["model", "2024", "x9"]);
    }

    #[test]
    fn glued_punctuation() {
        assert_eq!(
            tokenize("tent,stove;lamp...(pro)/max"),
            vec!["tent", "stove", "lamp", "pro", "max"]
        );
    }

    #[test]
    fn keeps_duplicates_and_order() {
        assert_eq!(tokenize("Tent tent TENT"), vec!["tent", "tent", "tent"]);
    }

    #[test]
    fn non_ascii_splits() {
        // caracteres fora de [a-z0-9] (inclusive não-ASCII) separam tokens
        assert_eq!(tokenize("café latte"), vec!["caf", "latte"]);
    }
}
