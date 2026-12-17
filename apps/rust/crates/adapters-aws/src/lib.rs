//! Adapters de saída para `APP_MODE=aws`: DynamoDB (produtos), S3 Vectors (busca vetorial)
//! e Bedrock Titan v2 (embedding).
//!
//! Cada adapter fala com o SDK por um trait fino (`DynamoApi`, `VectorQueryApi`,
//! `ModelInvoker`). A lógica que importa (mapeamento item <-> entidade, paginação,
//! `score = 1 - distance`, corpo do Titan) fica no adapter e é testada com fakes, sem AWS.

pub mod bedrock;
pub mod dynamo;
pub mod s3vectors;

use aws_config::{BehaviorVersion, Region};
use std::fmt::Display;

pub use bedrock::{BedrockEmbedder, SdkBedrock};
pub use dynamo::{DynamoProductRepository, SdkDynamo};
pub use s3vectors::{S3VectorStore, SdkS3Vectors};

/// Recursos AWS do app (vindos da config).
#[derive(Debug, Clone)]
pub struct AwsResources {
    pub products_table: String,
    pub vector_bucket: String,
    pub vector_index: String,
    pub embedding_model_id: String,
    pub embedding_dimensions: i32,
    pub region: Option<String>,
}

/// Os três adapters prontos, com os clientes do SDK criados UMA vez e compartilhando a
/// mesma `SdkConfig` (credenciais e pool HTTP).
pub struct AwsAdapters {
    pub products: DynamoProductRepository<SdkDynamo>,
    pub vectors: S3VectorStore<SdkS3Vectors>,
    pub embedder: BedrockEmbedder<SdkBedrock>,
}

pub async fn build(res: &AwsResources) -> AwsAdapters {
    let mut loader = aws_config::defaults(BehaviorVersion::latest());
    if let Some(r) = &res.region {
        loader = loader.region(Region::new(r.clone()));
    }
    let sdk = loader.load().await;
    AwsAdapters {
        products: DynamoProductRepository::new(
            SdkDynamo::new(aws_sdk_dynamodb::Client::new(&sdk)),
            res.products_table.clone(),
        ),
        vectors: S3VectorStore::new(
            SdkS3Vectors::new(aws_sdk_s3vectors::Client::new(&sdk)),
            res.vector_bucket.clone(),
            res.vector_index.clone(),
        ),
        embedder: BedrockEmbedder::new(
            SdkBedrock::new(aws_sdk_bedrockruntime::Client::new(&sdk)),
            res.embedding_model_id.clone(),
            res.embedding_dimensions,
        ),
    }
}

/// Erro do SDK com a cadeia completa de causas (o Display padrão do SDK é só "service error").
pub(crate) fn sdk_err<E: std::error::Error>(what: &str, e: E) -> String {
    format!(
        "{what}: {}",
        aws_smithy_types::error::display::DisplayErrorContext(e)
    )
}

pub(crate) fn err<E: Display>(what: &str, e: E) -> String {
    format!("{what}: {e}")
}
