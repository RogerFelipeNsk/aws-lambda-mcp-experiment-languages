//! Adapters de saída em memória (`APP_MODE=local`): catálogo e vetores carregados do seed,
//! embedder de hashing do contrato.

pub mod seed;

use application::ports::{BoxFuture, Embedder, PortResult, ProductRepository, VectorStore};
use domain::embedding::{cosine, hash_embed_f32};
use domain::knowledge::{KnowledgeDoc, KnowledgeHit, snippet};
use domain::product::Product;
use std::collections::HashMap;
use std::sync::Arc;

/// Catálogo imutável em memória.
pub struct MemoryProductRepository {
    all: Vec<Arc<Product>>,
    by_id: HashMap<String, Arc<Product>>,
}

impl MemoryProductRepository {
    pub fn new(products: Vec<Product>) -> Self {
        let all: Vec<Arc<Product>> = products.into_iter().map(Arc::new).collect();
        let by_id = all.iter().map(|p| (p.id.clone(), p.clone())).collect();
        Self { all, by_id }
    }
    pub fn len(&self) -> usize {
        self.all.len()
    }
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
}

impl ProductRepository for MemoryProductRepository {
    fn get<'a>(&'a self, id: &'a str) -> BoxFuture<'a, PortResult<Option<Arc<Product>>>> {
        let found = self.by_id.get(id).cloned();
        Box::pin(async move { Ok(found) })
    }

    fn list<'a>(
        &'a self,
        category: Option<&'a str>,
    ) -> BoxFuture<'a, PortResult<Vec<Arc<Product>>>> {
        let v = match category {
            None => self.all.clone(),
            Some(c) => self
                .all
                .iter()
                .filter(|p| p.category == c)
                .cloned()
                .collect(),
        };
        Box::pin(async move { Ok(v) })
    }

    fn kind(&self) -> &'static str {
        "memory"
    }
}

/// Embedder de hashing determinístico (contrato 4.4).
#[derive(Default)]
pub struct HashingEmbedder;

impl Embedder for HashingEmbedder {
    fn embed<'a>(&'a self, text: &'a str) -> BoxFuture<'a, PortResult<Vec<f32>>> {
        let v = hash_embed_f32(text);
        Box::pin(async move { Ok(v) })
    }
    fn kind(&self) -> &'static str {
        "hashing"
    }
}

struct Indexed {
    id: String,
    title: String,
    category: String,
    snippet: String,
    vector: Vec<f32>,
}

/// Busca vetorial bruta por cosseno. Os vetores dos documentos são calculados uma vez,
/// na montagem, com o embedder de hashing (`title + " " + text`).
pub struct MemoryVectorStore {
    docs: Vec<Indexed>,
}

impl MemoryVectorStore {
    pub fn from_docs(docs: Vec<KnowledgeDoc>) -> Self {
        let docs = docs
            .into_iter()
            .map(|d| Indexed {
                vector: hash_embed_f32(&d.embedding_text()),
                snippet: snippet(&d.text),
                id: d.id,
                title: d.title,
                category: d.category,
            })
            .collect();
        Self { docs }
    }
    pub fn len(&self) -> usize {
        self.docs.len()
    }
    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }
}

impl VectorStore for MemoryVectorStore {
    fn query<'a>(
        &'a self,
        vector: Vec<f32>,
        top_k: u32,
    ) -> BoxFuture<'a, PortResult<Vec<KnowledgeHit>>> {
        let mut hits: Vec<KnowledgeHit> = self
            .docs
            .iter()
            .map(|d| KnowledgeHit {
                id: d.id.clone(),
                title: d.title.clone(),
                category: d.category.clone(),
                score: cosine(&vector, &d.vector),
                snippet: d.snippet.clone(),
            })
            .collect();
        domain::knowledge::rank(&mut hits);
        hits.truncate(top_k as usize);
        Box::pin(async move { Ok(hits) })
    }
    fn kind(&self) -> &'static str {
        "memory"
    }
}
