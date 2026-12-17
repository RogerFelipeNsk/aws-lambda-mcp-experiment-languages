//! Produto, filtro e ordenação (contrato 4.2 e 4.3).

use crate::error::DomainError;
use crate::text::tokenize;
use std::cmp::Ordering;

#[derive(Debug, Clone, PartialEq)]
pub struct Product {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub tags: Vec<String>,
    pub price_cents: i64,
    pub currency: String,
    pub stock: i64,
    pub rating: f64,
}

impl Product {
    /// `name + " " + description + " " + tags.join(" ") + " " + category`, lowercase.
    pub fn haystack(&self) -> String {
        format!(
            "{} {} {} {}",
            self.name,
            self.description,
            self.tags.join(" "),
            self.category
        )
        .to_lowercase()
    }

    pub fn summary(&self) -> ProductSummary {
        ProductSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            category: self.category.clone(),
            price_cents: self.price_cents,
            currency: self.currency.clone(),
            stock: self.stock,
            rating: self.rating,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProductSummary {
    pub id: String,
    pub name: String,
    pub category: String,
    pub price_cents: i64,
    pub currency: String,
    pub stock: i64,
    pub rating: f64,
}

pub const DEFAULT_LIMIT: u32 = 10;
pub const MAX_LIMIT: u32 = 50;

/// Critérios de busca já validados.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProductQuery {
    pub tokens: Vec<String>,
    pub category: Option<String>,
    pub min_price_cents: Option<i64>,
    pub max_price_cents: Option<i64>,
    pub in_stock_only: bool,
    pub limit: u32,
}

/// Entrada crua, como vem do adapter (antes de validar).
#[derive(Debug, Clone, Default)]
pub struct ProductQueryInput {
    pub query: Option<String>,
    pub category: Option<String>,
    pub min_price_cents: Option<i64>,
    pub max_price_cents: Option<i64>,
    pub in_stock_only: Option<bool>,
    pub limit: Option<i64>,
}

impl ProductQuery {
    pub fn parse(input: ProductQueryInput) -> Result<Self, DomainError> {
        let limit = input.limit.unwrap_or(i64::from(DEFAULT_LIMIT));
        if !(1..=i64::from(MAX_LIMIT)).contains(&limit) {
            return Err(DomainError::invalid(format!(
                "limit must be between 1 and {MAX_LIMIT}"
            )));
        }
        for (name, v) in [
            ("min_price_cents", input.min_price_cents),
            ("max_price_cents", input.max_price_cents),
        ] {
            if matches!(v, Some(x) if x < 0) {
                return Err(DomainError::invalid(format!("{name} must be >= 0")));
            }
        }
        Ok(Self {
            tokens: input.query.as_deref().map(tokenize).unwrap_or_default(),
            // string vazia é tratada como ausente, igual à referência (`if (args.category && ...)`)
            category: input.category.filter(|c| !c.is_empty()),
            min_price_cents: input.min_price_cents,
            max_price_cents: input.max_price_cents,
            in_stock_only: input.in_stock_only.unwrap_or(false),
            limit: limit as u32,
        })
    }

    pub fn matches(&self, p: &Product) -> bool {
        if let Some(c) = &self.category
            && &p.category != c
        {
            return false;
        }
        if matches!(self.min_price_cents, Some(min) if p.price_cents < min) {
            return false;
        }
        if matches!(self.max_price_cents, Some(max) if p.price_cents > max) {
            return false;
        }
        if self.in_stock_only && p.stock <= 0 {
            return false;
        }
        if !self.tokens.is_empty() {
            let hay = p.haystack();
            if !self.tokens.iter().all(|t| hay.contains(t.as_str())) {
                return false;
            }
        }
        true
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProductSearchResult {
    pub items: Vec<ProductSummary>,
    pub total_matched: usize,
}

fn by_price_then_id(a: &&Product, b: &&Product) -> Ordering {
    a.price_cents
        .cmp(&b.price_cents)
        .then_with(|| a.id.cmp(&b.id))
}

/// Filtra, ordena (preço asc, id asc), conta antes do limit e corta.
pub fn search<'a, I>(products: I, q: &ProductQuery) -> ProductSearchResult
where
    I: IntoIterator<Item = &'a Product>,
{
    let mut matched: Vec<&Product> = products.into_iter().filter(|p| q.matches(p)).collect();
    matched.sort_by(by_price_then_id);
    let total_matched = matched.len();
    let items = matched
        .into_iter()
        .take(q.limit as usize)
        .map(Product::summary)
        .collect();
    ProductSearchResult {
        items,
        total_matched,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str, cat: &str, price: i64, stock: i64, name: &str, tags: &[&str]) -> Product {
        Product {
            id: id.into(),
            name: name.into(),
            category: cat.into(),
            description: format!("A nice {name}"),
            tags: tags.iter().map(|s| s.to_string()).collect(),
            price_cents: price,
            currency: "BRL".into(),
            stock,
            rating: 4.0,
        }
    }

    fn catalog() -> Vec<Product> {
        vec![
            p("p-3", "outdoor", 500, 0, "Orion Tent", &["camping"]),
            p(
                "p-1",
                "outdoor",
                500,
                3,
                "Delta Tent Pro",
                &["camping", "waterproof"],
            ),
            p("p-2", "audio", 100, 9, "Wireless Earbuds", &["portable"]),
            p(
                "p-4",
                "audio",
                900,
                1,
                "Studio Speaker",
                &["noise-cancelling"],
            ),
            p("p-5", "kitchen", 50, 2, "Kettle", &[]),
        ]
    }

    fn q(input: ProductQueryInput) -> ProductQuery {
        ProductQuery::parse(input).unwrap()
    }

    fn ids(r: &ProductSearchResult) -> Vec<&str> {
        r.items.iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn no_filters_sorts_by_price_then_id() {
        let c = catalog();
        let r = search(&c, &q(Default::default()));
        assert_eq!(ids(&r), vec!["p-5", "p-2", "p-1", "p-3", "p-4"]);
        assert_eq!(r.total_matched, 5);
    }

    #[test]
    fn category_filter() {
        let c = catalog();
        let r = search(
            &c,
            &q(ProductQueryInput {
                category: Some("audio".into()),
                ..Default::default()
            }),
        );
        assert_eq!(ids(&r), vec!["p-2", "p-4"]);
    }

    #[test]
    fn price_filters_are_inclusive() {
        let c = catalog();
        let r = search(
            &c,
            &q(ProductQueryInput {
                min_price_cents: Some(100),
                max_price_cents: Some(500),
                ..Default::default()
            }),
        );
        assert_eq!(ids(&r), vec!["p-2", "p-1", "p-3"]);
    }

    #[test]
    fn in_stock_only() {
        let c = catalog();
        let r = search(
            &c,
            &q(ProductQueryInput {
                in_stock_only: Some(true),
                ..Default::default()
            }),
        );
        assert!(!ids(&r).contains(&"p-3"));
        assert_eq!(r.total_matched, 4);
    }

    #[test]
    fn text_tokens_are_substrings_of_haystack() {
        let c = catalog();
        // "tent" e "camp" (substring de camping); "the" é stopword
        let r = search(
            &c,
            &q(ProductQueryInput {
                query: Some("the TENT camp".into()),
                ..Default::default()
            }),
        );
        assert_eq!(ids(&r), vec!["p-1", "p-3"]);
        // tag e categoria entram no haystack
        let r = search(
            &c,
            &q(ProductQueryInput {
                query: Some("noise-cancelling audio".into()),
                ..Default::default()
            }),
        );
        assert_eq!(ids(&r), vec!["p-4"]);
        let r = search(
            &c,
            &q(ProductQueryInput {
                query: Some("zzzz".into()),
                ..Default::default()
            }),
        );
        assert!(r.items.is_empty());
        assert_eq!(r.total_matched, 0);
    }

    #[test]
    fn combination() {
        let c = catalog();
        let r = search(
            &c,
            &q(ProductQueryInput {
                query: Some("tent".into()),
                category: Some("outdoor".into()),
                in_stock_only: Some(true),
                max_price_cents: Some(500),
                ..Default::default()
            }),
        );
        assert_eq!(ids(&r), vec!["p-1"]);
    }

    #[test]
    fn limit_cuts_after_counting() {
        let c = catalog();
        let r = search(
            &c,
            &q(ProductQueryInput {
                limit: Some(2),
                ..Default::default()
            }),
        );
        assert_eq!(ids(&r), vec!["p-5", "p-2"]);
        assert_eq!(r.total_matched, 5);
    }

    #[test]
    fn validation() {
        for bad in [0, 51, -1] {
            assert!(matches!(
                ProductQuery::parse(ProductQueryInput {
                    limit: Some(bad),
                    ..Default::default()
                }),
                Err(DomainError::InvalidArgument(_))
            ));
        }
        assert!(
            ProductQuery::parse(ProductQueryInput {
                min_price_cents: Some(-1),
                ..Default::default()
            })
            .is_err()
        );
        assert!(
            ProductQuery::parse(ProductQueryInput {
                limit: Some(50),
                ..Default::default()
            })
            .is_ok()
        );
        assert_eq!(q(Default::default()).limit, 10);
    }
}
