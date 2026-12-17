//! Golden values de busca do contrato (seção 5) contra o seed real.

use adapters_memory::seed::{load_knowledge, load_products};
use adapters_memory::{HashingEmbedder, MemoryProductRepository, MemoryVectorStore};
use application::ports::{Embedder, ProductRepository, VectorStore};
use domain::product::{ProductQuery, ProductQueryInput, search};
use std::future::Future;
use std::path::PathBuf;
use std::task::{Context, Poll, Waker};

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = std::pin::pin!(f);
    match f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(v) => v,
        Poll::Pending => panic!("pending"),
    }
}

fn seed_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../data/seed")
}

#[test]
fn seed_loads() {
    let p = load_products(&seed_dir()).unwrap();
    let k = load_knowledge(&seed_dir()).unwrap();
    assert_eq!(p.len(), 500);
    assert_eq!(k.len(), 32);
    assert_eq!(p[0].id, "p-0001");
    assert_eq!(p[0].price_cents, 22290);
}

#[test]
fn search_products_golden() {
    let repo = MemoryProductRepository::new(load_products(&seed_dir()).unwrap());
    let q = ProductQuery::parse(ProductQueryInput {
        category: Some("outdoor".into()),
        max_price_cents: Some(50_000),
        limit: Some(3),
        ..Default::default()
    })
    .unwrap();
    let candidates = block_on(repo.list(q.category.as_deref())).unwrap();
    let r = search(candidates.iter().map(|p| p.as_ref()), &q);
    let ids: Vec<_> = r.items.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, vec!["p-0200", "p-0188", "p-0198"]);

    let q = ProductQuery::parse(ProductQueryInput {
        query: Some("zzzz".into()),
        ..Default::default()
    })
    .unwrap();
    let all = block_on(repo.list(None)).unwrap();
    let r = search(all.iter().map(|p| p.as_ref()), &q);
    assert!(r.items.is_empty());
    assert_eq!(r.total_matched, 0);
}

fn knowledge_ids(query: &str, k: u32) -> Vec<(String, f64)> {
    let store = MemoryVectorStore::from_docs(load_knowledge(&seed_dir()).unwrap());
    let v = block_on(HashingEmbedder.embed(query)).unwrap();
    block_on(store.query(v, k))
        .unwrap()
        .into_iter()
        .map(|h| (h.id, h.score))
        .collect()
}

#[test]
fn search_knowledge_golden() {
    let r = knowledge_ids("compost kitchen scraps", 3);
    let ids: Vec<_> = r.iter().map(|(i, _)| i.as_str()).collect();
    assert_eq!(ids, vec!["k-028", "k-016", "k-010"]);
    assert!((r[0].1 - 0.4352).abs() < 1e-4, "score {}", r[0].1);

    let r = knowledge_ids("how long does shipping take", 3);
    let ids: Vec<_> = r.iter().map(|(i, _)| i.as_str()).collect();
    assert_eq!(ids, vec!["k-001", "k-003", "k-006"]);
}
