//! Leitura de `products.json` e `knowledge.json` (formato do seed do orquestrador).
//! O mapeamento JSON <-> entidade fica aqui, fora do domínio.

use domain::knowledge::KnowledgeDoc;
use domain::product::Product;
use serde::Deserialize;
use std::path::Path;

#[derive(Deserialize)]
struct ProductJson {
    id: String,
    name: String,
    category: String,
    description: String,
    #[serde(default)]
    tags: Vec<String>,
    price_cents: i64,
    currency: String,
    stock: i64,
    rating: f64,
}

impl From<ProductJson> for Product {
    fn from(p: ProductJson) -> Self {
        Product {
            id: p.id,
            name: p.name,
            category: p.category,
            description: p.description,
            tags: p.tags,
            price_cents: p.price_cents,
            currency: p.currency,
            stock: p.stock,
            rating: p.rating,
        }
    }
}

#[derive(Deserialize)]
struct KnowledgeJson {
    id: String,
    category: String,
    title: String,
    text: String,
}

#[derive(Debug)]
pub struct SeedError(pub String);

impl std::fmt::Display for SeedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for SeedError {}

fn read(path: &Path) -> Result<Vec<u8>, SeedError> {
    std::fs::read(path).map_err(|e| SeedError(format!("cannot read {}: {e}", path.display())))
}

pub fn load_products(dir: &Path) -> Result<Vec<Product>, SeedError> {
    let path = dir.join("products.json");
    let raw: Vec<ProductJson> = serde_json::from_slice(&read(&path)?)
        .map_err(|e| SeedError(format!("invalid {}: {e}", path.display())))?;
    Ok(raw.into_iter().map(Product::from).collect())
}

pub fn load_knowledge(dir: &Path) -> Result<Vec<KnowledgeDoc>, SeedError> {
    let path = dir.join("knowledge.json");
    let raw: Vec<KnowledgeJson> = serde_json::from_slice(&read(&path)?)
        .map_err(|e| SeedError(format!("invalid {}: {e}", path.display())))?;
    Ok(raw
        .into_iter()
        .map(|k| KnowledgeDoc {
            id: k.id,
            category: k.category,
            title: k.title,
            text: k.text,
        })
        .collect())
}
