//! `Embedder` sobre Bedrock Titan Text Embeddings v2 (`InvokeModel`).

use crate::{err, sdk_err};
use application::ports::{BoxFuture, Embedder, PortResult};
use aws_smithy_types::Blob;
use domain::DomainError;
use serde::{Deserialize, Serialize};

pub trait ModelInvoker: Send + Sync {
    fn invoke<'a>(
        &'a self,
        model_id: &'a str,
        body: Vec<u8>,
    ) -> BoxFuture<'a, Result<Vec<u8>, String>>;
}

pub struct SdkBedrock {
    client: aws_sdk_bedrockruntime::Client,
}

impl SdkBedrock {
    pub fn new(client: aws_sdk_bedrockruntime::Client) -> Self {
        Self { client }
    }
}

impl ModelInvoker for SdkBedrock {
    fn invoke<'a>(
        &'a self,
        model_id: &'a str,
        body: Vec<u8>,
    ) -> BoxFuture<'a, Result<Vec<u8>, String>> {
        Box::pin(async move {
            let out = self
                .client
                .invoke_model()
                .model_id(model_id)
                .content_type("application/json")
                .accept("application/json")
                .body(Blob::new(body))
                .send()
                .await
                .map_err(|e| sdk_err("bedrock InvokeModel", e))?;
            Ok(out.body.into_inner())
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TitanRequest<'a> {
    input_text: &'a str,
    dimensions: i32,
    normalize: bool,
}

#[derive(Deserialize)]
struct TitanResponse {
    embedding: Vec<f32>,
}

pub struct BedrockEmbedder<I> {
    invoker: I,
    model_id: String,
    dimensions: i32,
}

impl<I: ModelInvoker> BedrockEmbedder<I> {
    pub fn new(invoker: I, model_id: String, dimensions: i32) -> Self {
        Self {
            invoker,
            model_id,
            dimensions,
        }
    }

    /// `{"inputText": q, "dimensions": 256, "normalize": true}`
    pub fn request_body(&self, text: &str) -> Vec<u8> {
        serde_json::to_vec(&TitanRequest {
            input_text: text,
            dimensions: self.dimensions,
            normalize: true,
        })
        .expect("serializar struct simples não falha")
    }

    pub fn parse_response(&self, body: &[u8]) -> Result<Vec<f32>, String> {
        let r: TitanResponse =
            serde_json::from_slice(body).map_err(|e| err("bedrock response", e))?;
        if r.embedding.len() != self.dimensions as usize {
            return Err(format!(
                "bedrock returned {} dimensions, expected {}",
                r.embedding.len(),
                self.dimensions
            ));
        }
        Ok(r.embedding)
    }
}

impl<I: ModelInvoker> Embedder for BedrockEmbedder<I> {
    fn embed<'a>(&'a self, text: &'a str) -> BoxFuture<'a, PortResult<Vec<f32>>> {
        Box::pin(async move {
            let raw = self
                .invoker
                .invoke(&self.model_id, self.request_body(text))
                .await
                .map_err(DomainError::upstream)?;
            self.parse_response(&raw).map_err(DomainError::upstream)
        })
    }

    fn kind(&self) -> &'static str {
        "bedrock"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::sync::Mutex;

    struct Fake {
        seen: Mutex<Option<(String, Value)>>,
        reply: Vec<u8>,
    }

    impl ModelInvoker for Fake {
        fn invoke<'a>(
            &'a self,
            model_id: &'a str,
            body: Vec<u8>,
        ) -> BoxFuture<'a, Result<Vec<u8>, String>> {
            *self.seen.lock().unwrap() =
                Some((model_id.into(), serde_json::from_slice(&body).unwrap()));
            let r = self.reply.clone();
            Box::pin(async move { Ok(r) })
        }
    }

    fn embedder(reply: Value, dims: i32) -> BedrockEmbedder<Fake> {
        BedrockEmbedder::new(
            Fake {
                seen: Mutex::new(None),
                reply: serde_json::to_vec(&reply).unwrap(),
            },
            "amazon.titan-embed-text-v2:0".into(),
            dims,
        )
    }

    #[tokio::test]
    async fn titan_request_body_and_response() {
        let e = embedder(
            json!({"embedding": vec![0.5f32; 4], "inputTextTokenCount": 3}),
            4,
        );
        let v = e.embed("how long does shipping take").await.unwrap();
        assert_eq!(v, vec![0.5; 4]);
        let (model, body) = e.invoker.seen.lock().unwrap().clone().unwrap();
        assert_eq!(model, "amazon.titan-embed-text-v2:0");
        assert_eq!(
            body,
            json!({"inputText": "how long does shipping take", "dimensions": 4, "normalize": true})
        );
        assert_eq!(e.kind(), "bedrock");
    }

    #[tokio::test]
    async fn wrong_dimensions_is_upstream_error() {
        let e = embedder(json!({"embedding": [0.1, 0.2]}), 256);
        let err = e.embed("x").await.unwrap_err();
        assert!(matches!(err, DomainError::Upstream(m) if m.contains("expected 256")));
    }

    #[tokio::test]
    async fn malformed_response_is_upstream_error() {
        let e = embedder(json!({"nope": 1}), 256);
        assert!(matches!(
            e.embed("x").await.unwrap_err(),
            DomainError::Upstream(_)
        ));
    }
}
