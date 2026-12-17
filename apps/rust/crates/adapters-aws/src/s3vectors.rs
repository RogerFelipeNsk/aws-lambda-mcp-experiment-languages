//! `VectorStore` sobre S3 Vectors: QueryVectors com topK, metadados e distância (cosine).

use crate::sdk_err;
use application::ports::{BoxFuture, PortResult, VectorStore};
use aws_sdk_s3vectors::types::VectorData;
use aws_smithy_types::Document;
use domain::DomainError;
use domain::knowledge::KnowledgeHit;

#[derive(Debug, Clone, PartialEq)]
pub struct RawMatch {
    pub key: String,
    pub distance: Option<f32>,
    pub metadata: Option<Document>,
}

pub trait VectorQueryApi: Send + Sync {
    fn query<'a>(
        &'a self,
        bucket: &'a str,
        index: &'a str,
        vector: Vec<f32>,
        top_k: i32,
    ) -> BoxFuture<'a, Result<Vec<RawMatch>, String>>;
}

pub struct SdkS3Vectors {
    client: aws_sdk_s3vectors::Client,
}

impl SdkS3Vectors {
    pub fn new(client: aws_sdk_s3vectors::Client) -> Self {
        Self { client }
    }
}

impl VectorQueryApi for SdkS3Vectors {
    fn query<'a>(
        &'a self,
        bucket: &'a str,
        index: &'a str,
        vector: Vec<f32>,
        top_k: i32,
    ) -> BoxFuture<'a, Result<Vec<RawMatch>, String>> {
        Box::pin(async move {
            let out = self
                .client
                .query_vectors()
                .vector_bucket_name(bucket)
                .index_name(index)
                .top_k(top_k)
                .query_vector(VectorData::Float32(vector))
                .return_metadata(true)
                .return_distance(true)
                .send()
                .await
                .map_err(|e| sdk_err("s3vectors QueryVectors", e))?;
            Ok(out
                .vectors()
                .iter()
                .map(|v| RawMatch {
                    key: v.key().to_owned(),
                    distance: v.distance(),
                    metadata: v.metadata().cloned(),
                })
                .collect())
        })
    }
}

pub struct S3VectorStore<A> {
    api: A,
    bucket: String,
    index: String,
}

impl<A: VectorQueryApi> S3VectorStore<A> {
    pub fn new(api: A, bucket: String, index: String) -> Self {
        Self { api, bucket, index }
    }
}

fn meta_str(meta: Option<&Document>, k: &str) -> String {
    match meta {
        Some(Document::Object(m)) => match m.get(k) {
            Some(Document::String(s)) => s.clone(),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// Distância cosine do S3 Vectors -> score do contrato (`1 - distance`).
pub fn to_hit(m: &RawMatch) -> KnowledgeHit {
    let meta = m.metadata.as_ref();
    KnowledgeHit {
        id: m.key.clone(),
        title: meta_str(meta, "title"),
        category: meta_str(meta, "category"),
        score: m.distance.map(|d| 1.0 - f64::from(d)).unwrap_or(0.0),
        snippet: meta_str(meta, "snippet"),
    }
}

impl<A: VectorQueryApi> VectorStore for S3VectorStore<A> {
    fn query<'a>(
        &'a self,
        vector: Vec<f32>,
        top_k: u32,
    ) -> BoxFuture<'a, PortResult<Vec<KnowledgeHit>>> {
        Box::pin(async move {
            let top_k =
                i32::try_from(top_k).map_err(|_| DomainError::invalid("top_k too large"))?;
            let matches = self
                .api
                .query(&self.bucket, &self.index, vector, top_k)
                .await
                .map_err(DomainError::upstream)?;
            Ok(matches.iter().map(to_hit).collect())
        })
    }

    fn kind(&self) -> &'static str {
        "s3vectors"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    fn meta(title: &str, cat: &str) -> Document {
        Document::Object(HashMap::from([
            ("title".into(), Document::String(title.into())),
            ("category".into(), Document::String(cat.into())),
            ("snippet".into(), Document::String("snip".into())),
        ]))
    }

    #[derive(Default)]
    struct Fake {
        seen: Mutex<Option<(String, String, usize, i32)>>,
    }

    impl VectorQueryApi for Fake {
        fn query<'a>(
            &'a self,
            bucket: &'a str,
            index: &'a str,
            vector: Vec<f32>,
            top_k: i32,
        ) -> BoxFuture<'a, Result<Vec<RawMatch>, String>> {
            *self.seen.lock().unwrap() = Some((bucket.into(), index.into(), vector.len(), top_k));
            let v = vec![
                RawMatch {
                    key: "k-001".into(),
                    distance: Some(0.25),
                    metadata: Some(meta("Shipping", "shipping")),
                },
                RawMatch {
                    key: "k-002".into(),
                    distance: Some(0.5),
                    metadata: None,
                },
            ];
            Box::pin(async move { Ok(v) })
        }
    }

    #[tokio::test]
    async fn score_is_one_minus_distance_and_metadata_mapped() {
        let store = S3VectorStore::new(Fake::default(), "bkt".into(), "knowledge".into());
        let hits = store.query(vec![0.0; 256], 3).await.unwrap();
        assert_eq!(hits[0].id, "k-001");
        assert!((hits[0].score - 0.75).abs() < 1e-9);
        assert_eq!(
            (
                hits[0].title.as_str(),
                hits[0].category.as_str(),
                hits[0].snippet.as_str()
            ),
            ("Shipping", "shipping", "snip")
        );
        assert!((hits[1].score - 0.5).abs() < 1e-9);
        assert_eq!(hits[1].title, "");
        assert_eq!(
            *store.api.seen.lock().unwrap(),
            Some(("bkt".into(), "knowledge".into(), 256, 3))
        );
        assert_eq!(store.kind(), "s3vectors");
    }
}
