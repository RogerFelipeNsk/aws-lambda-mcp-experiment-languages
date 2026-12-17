//! `ProductRepository` sobre DynamoDB: GetItem, Query no GSI `category-index`, Scan paginado.

use crate::sdk_err;
use application::ports::{BoxFuture, PortResult, ProductRepository};
use aws_sdk_dynamodb::types::AttributeValue;
use domain::DomainError;
use domain::product::Product;
use std::collections::HashMap;
use std::sync::Arc;

pub type Item = HashMap<String, AttributeValue>;

pub const CATEGORY_INDEX: &str = "category-index";

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Page {
    pub items: Vec<Item>,
    pub last_evaluated_key: Option<Item>,
}

/// Fronteira com o SDK (fakes nos testes).
pub trait DynamoApi: Send + Sync {
    fn get_item<'a>(
        &'a self,
        table: &'a str,
        id: &'a str,
    ) -> BoxFuture<'a, Result<Option<Item>, String>>;
    fn query_category<'a>(
        &'a self,
        table: &'a str,
        index: &'a str,
        category: &'a str,
        start: Option<Item>,
    ) -> BoxFuture<'a, Result<Page, String>>;
    fn scan<'a>(
        &'a self,
        table: &'a str,
        start: Option<Item>,
    ) -> BoxFuture<'a, Result<Page, String>>;
}

pub struct SdkDynamo {
    client: aws_sdk_dynamodb::Client,
}

impl SdkDynamo {
    pub fn new(client: aws_sdk_dynamodb::Client) -> Self {
        Self { client }
    }
}

impl DynamoApi for SdkDynamo {
    fn get_item<'a>(
        &'a self,
        table: &'a str,
        id: &'a str,
    ) -> BoxFuture<'a, Result<Option<Item>, String>> {
        Box::pin(async move {
            let out = self
                .client
                .get_item()
                .table_name(table)
                .key("id", AttributeValue::S(id.to_owned()))
                .send()
                .await
                .map_err(|e| sdk_err("dynamodb GetItem", e))?;
            Ok(out.item)
        })
    }

    fn query_category<'a>(
        &'a self,
        table: &'a str,
        index: &'a str,
        category: &'a str,
        start: Option<Item>,
    ) -> BoxFuture<'a, Result<Page, String>> {
        Box::pin(async move {
            let out = self
                .client
                .query()
                .table_name(table)
                .index_name(index)
                .key_condition_expression("category = :c")
                .expression_attribute_values(":c", AttributeValue::S(category.to_owned()))
                .set_exclusive_start_key(start)
                .send()
                .await
                .map_err(|e| sdk_err("dynamodb Query", e))?;
            Ok(Page {
                items: out.items.unwrap_or_default(),
                last_evaluated_key: out.last_evaluated_key,
            })
        })
    }

    fn scan<'a>(
        &'a self,
        table: &'a str,
        start: Option<Item>,
    ) -> BoxFuture<'a, Result<Page, String>> {
        Box::pin(async move {
            let out = self
                .client
                .scan()
                .table_name(table)
                .set_exclusive_start_key(start)
                .send()
                .await
                .map_err(|e| sdk_err("dynamodb Scan", e))?;
            Ok(Page {
                items: out.items.unwrap_or_default(),
                last_evaluated_key: out.last_evaluated_key,
            })
        })
    }
}

pub struct DynamoProductRepository<A> {
    api: A,
    table: String,
}

impl<A: DynamoApi> DynamoProductRepository<A> {
    pub fn new(api: A, table: String) -> Self {
        Self { api, table }
    }

    async fn collect(&self, category: Option<&str>) -> Result<Vec<Arc<Product>>, DomainError> {
        let mut out = Vec::new();
        let mut start: Option<Item> = None;
        loop {
            let page = match category {
                Some(c) => {
                    self.api
                        .query_category(&self.table, CATEGORY_INDEX, c, start.take())
                        .await
                }
                None => self.api.scan(&self.table, start.take()).await,
            }
            .map_err(DomainError::upstream)?;
            for item in &page.items {
                out.push(Arc::new(
                    item_to_product(item).map_err(DomainError::upstream)?,
                ));
            }
            match page.last_evaluated_key {
                Some(k) if !k.is_empty() => start = Some(k),
                _ => break,
            }
        }
        Ok(out)
    }
}

impl<A: DynamoApi> ProductRepository for DynamoProductRepository<A> {
    fn get<'a>(&'a self, id: &'a str) -> BoxFuture<'a, PortResult<Option<Arc<Product>>>> {
        Box::pin(async move {
            match self
                .api
                .get_item(&self.table, id)
                .await
                .map_err(DomainError::upstream)?
            {
                None => Ok(None),
                Some(item) => Ok(Some(Arc::new(
                    item_to_product(&item).map_err(DomainError::upstream)?,
                ))),
            }
        })
    }

    fn list<'a>(
        &'a self,
        category: Option<&'a str>,
    ) -> BoxFuture<'a, PortResult<Vec<Arc<Product>>>> {
        Box::pin(self.collect(category))
    }

    fn kind(&self) -> &'static str {
        "dynamodb"
    }
}

// ---------------------------------------------------------------- mapeamento

fn s(item: &Item, k: &str) -> Result<String, String> {
    match item.get(k) {
        Some(AttributeValue::S(v)) => Ok(v.clone()),
        _ => Err(format!("item attribute {k} missing or not S")),
    }
}

fn n<T: std::str::FromStr>(item: &Item, k: &str) -> Result<T, String> {
    match item.get(k) {
        Some(AttributeValue::N(v)) => v
            .parse()
            .map_err(|_| format!("item attribute {k} not a valid number: {v}")),
        _ => Err(format!("item attribute {k} missing or not N")),
    }
}

/// Item do DynamoDB (gravado por `tools/seed/seed_aws.py` com boto3) -> entidade.
/// `tags` é L de S; aceita SS também, e ausência vira lista vazia.
pub fn item_to_product(item: &Item) -> Result<Product, String> {
    let tags = match item.get("tags") {
        None | Some(AttributeValue::Null(_)) => Vec::new(),
        Some(AttributeValue::L(l)) => l
            .iter()
            .map(|v| match v {
                AttributeValue::S(s) => Ok(s.clone()),
                _ => Err("item attribute tags must contain only S".to_owned()),
            })
            .collect::<Result<_, _>>()?,
        Some(AttributeValue::Ss(ss)) => ss.clone(),
        Some(_) => return Err("item attribute tags must be L or SS".into()),
    };
    Ok(Product {
        id: s(item, "id")?,
        name: s(item, "name")?,
        category: s(item, "category")?,
        description: s(item, "description")?,
        tags,
        price_cents: n(item, "price_cents")?,
        currency: s(item, "currency")?,
        stock: n(item, "stock")?,
        rating: n(item, "rating")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn item(id: &str, cat: &str, price: i64) -> Item {
        HashMap::from([
            ("id".into(), AttributeValue::S(id.into())),
            ("name".into(), AttributeValue::S(format!("Name {id}"))),
            ("category".into(), AttributeValue::S(cat.into())),
            ("description".into(), AttributeValue::S("desc".into())),
            (
                "tags".into(),
                AttributeValue::L(vec![
                    AttributeValue::S("a".into()),
                    AttributeValue::S("b".into()),
                ]),
            ),
            ("price_cents".into(), AttributeValue::N(price.to_string())),
            ("currency".into(), AttributeValue::S("BRL".into())),
            ("stock".into(), AttributeValue::N("7".into())),
            ("rating".into(), AttributeValue::N("3.8".into())),
        ])
    }

    fn key(id: &str) -> Item {
        HashMap::from([("id".into(), AttributeValue::S(id.into()))])
    }

    /// Fake com 2 páginas no Scan e 1 no Query; registra as chamadas.
    #[derive(Default)]
    struct Fake {
        calls: Mutex<Vec<String>>,
    }

    impl DynamoApi for Fake {
        fn get_item<'a>(
            &'a self,
            table: &'a str,
            id: &'a str,
        ) -> BoxFuture<'a, Result<Option<Item>, String>> {
            self.calls.lock().unwrap().push(format!("get {table} {id}"));
            let r = if id == "p-1" {
                Some(item("p-1", "audio", 100))
            } else {
                None
            };
            Box::pin(async move { Ok(r) })
        }
        fn query_category<'a>(
            &'a self,
            table: &'a str,
            index: &'a str,
            category: &'a str,
            start: Option<Item>,
        ) -> BoxFuture<'a, Result<Page, String>> {
            self.calls.lock().unwrap().push(format!(
                "query {table} {index} {category} {:?}",
                start.is_some()
            ));
            let page = Page {
                items: vec![item("p-9", category, 5)],
                last_evaluated_key: None,
            };
            Box::pin(async move { Ok(page) })
        }
        fn scan<'a>(
            &'a self,
            table: &'a str,
            start: Option<Item>,
        ) -> BoxFuture<'a, Result<Page, String>> {
            let page_no = if start.is_none() { 1 } else { 2 };
            self.calls
                .lock()
                .unwrap()
                .push(format!("scan {table} page{page_no}"));
            let page = if page_no == 1 {
                Page {
                    items: vec![item("p-1", "audio", 100), item("p-2", "audio", 50)],
                    last_evaluated_key: Some(key("p-2")),
                }
            } else {
                Page {
                    items: vec![item("p-3", "pet", 70)],
                    last_evaluated_key: None,
                }
            };
            Box::pin(async move { Ok(page) })
        }
    }

    #[test]
    fn maps_item_to_product() {
        let p = item_to_product(&item("p-1", "audio", 22290)).unwrap();
        assert_eq!(p.id, "p-1");
        assert_eq!(p.price_cents, 22290);
        assert_eq!(p.stock, 7);
        assert_eq!(p.rating, 3.8);
        assert_eq!(p.tags, vec!["a", "b"]);
        let mut bad = item("p-1", "audio", 1);
        bad.insert("price_cents".into(), AttributeValue::S("x".into()));
        assert!(item_to_product(&bad).unwrap_err().contains("price_cents"));
        let mut no_tags = item("p-1", "audio", 1);
        no_tags.remove("tags");
        assert!(item_to_product(&no_tags).unwrap().tags.is_empty());
    }

    #[tokio::test]
    async fn scan_follows_pagination() {
        let repo = DynamoProductRepository::new(Fake::default(), "tbl".into());
        let all = repo.list(None).await.unwrap();
        let ids: Vec<_> = all.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["p-1", "p-2", "p-3"]);
        assert_eq!(
            *repo.api.calls.lock().unwrap(),
            vec!["scan tbl page1", "scan tbl page2"]
        );
    }

    #[tokio::test]
    async fn category_uses_gsi_query() {
        let repo = DynamoProductRepository::new(Fake::default(), "tbl".into());
        let r = repo.list(Some("outdoor")).await.unwrap();
        assert_eq!(r[0].category, "outdoor");
        assert_eq!(
            *repo.api.calls.lock().unwrap(),
            vec!["query tbl category-index outdoor false"]
        );
    }

    #[tokio::test]
    async fn get_item_found_and_missing() {
        let repo = DynamoProductRepository::new(Fake::default(), "tbl".into());
        assert_eq!(repo.get("p-1").await.unwrap().unwrap().id, "p-1");
        assert!(repo.get("p-404").await.unwrap().is_none());
        assert_eq!(repo.kind(), "dynamodb");
    }
}
