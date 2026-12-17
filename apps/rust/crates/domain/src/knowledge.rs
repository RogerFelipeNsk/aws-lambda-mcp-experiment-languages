//! Base de conhecimento (contrato 4.4): documento, hit, snippet, ordenação e validação.

use crate::error::DomainError;
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq)]
pub struct KnowledgeDoc {
    pub id: String,
    pub category: String,
    pub title: String,
    pub text: String,
}

impl KnowledgeDoc {
    /// texto embutido no vetor: `title + " " + text`
    pub fn embedding_text(&self) -> String {
        format!("{} {}", self.title, self.text)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct KnowledgeHit {
    pub id: String,
    pub title: String,
    pub category: String,
    pub score: f64,
    pub snippet: String,
}

pub const SNIPPET_CHARS: usize = 160;
pub const DEFAULT_TOP_K: u32 = 5;
pub const MAX_TOP_K: u32 = 10;
pub const MAX_QUERY_CHARS: usize = 500;

/// Primeiros 160 caracteres de `text`.
pub fn snippet(text: &str) -> String {
    match text.char_indices().nth(SNIPPET_CHARS) {
        Some((byte_idx, _)) => text[..byte_idx].to_owned(),
        None => text.to_owned(),
    }
}

/// score desc, id asc.
pub fn rank(hits: &mut [KnowledgeHit]) {
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });
}

#[derive(Debug, Clone, PartialEq)]
pub struct KnowledgeQuery {
    pub query: String,
    pub top_k: u32,
}

impl KnowledgeQuery {
    pub fn parse(query: Option<String>, top_k: Option<i64>) -> Result<Self, DomainError> {
        let query = query.ok_or_else(|| DomainError::invalid("query is required"))?;
        let n = query.chars().count();
        if n == 0 || n > MAX_QUERY_CHARS {
            return Err(DomainError::invalid(format!(
                "query must have 1 to {MAX_QUERY_CHARS} characters"
            )));
        }
        let top_k = top_k.unwrap_or(i64::from(DEFAULT_TOP_K));
        if !(1..=i64::from(MAX_TOP_K)).contains(&top_k) {
            return Err(DomainError::invalid(format!(
                "top_k must be between 1 and {MAX_TOP_K}"
            )));
        }
        Ok(Self {
            query,
            top_k: top_k as u32,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(id: &str, score: f64) -> KnowledgeHit {
        KnowledgeHit {
            id: id.into(),
            title: String::new(),
            category: String::new(),
            score,
            snippet: String::new(),
        }
    }

    #[test]
    fn snippet_cuts_at_160_chars() {
        let s = "x".repeat(200);
        assert_eq!(snippet(&s).len(), 160);
        assert_eq!(snippet("short"), "short");
        assert_eq!(snippet(&"y".repeat(160)).len(), 160);
    }

    #[test]
    fn rank_score_desc_then_id_asc() {
        let mut v = vec![hit("k-3", 0.5), hit("k-1", 0.9), hit("k-2", 0.5)];
        rank(&mut v);
        let ids: Vec<_> = v.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, vec!["k-1", "k-2", "k-3"]);
    }

    #[test]
    fn parse_validation() {
        assert!(KnowledgeQuery::parse(None, None).is_err());
        assert!(KnowledgeQuery::parse(Some(String::new()), None).is_err());
        assert!(KnowledgeQuery::parse(Some("x".repeat(501)), None).is_err());
        assert!(KnowledgeQuery::parse(Some("ok".into()), Some(11)).is_err());
        assert!(KnowledgeQuery::parse(Some("ok".into()), Some(0)).is_err());
        let q = KnowledgeQuery::parse(Some("ok".into()), None).unwrap();
        assert_eq!(q.top_k, 5);
    }
}
