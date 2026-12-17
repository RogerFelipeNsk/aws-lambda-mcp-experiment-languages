# /// script
# requires-python = ">=3.11"
# dependencies = ["boto3>=1.40"]
# ///
"""Carrega o seed na AWS: produtos no DynamoDB e embeddings Titan v2 no S3 Vectors.

Idempotente (put sobrescreve). Credenciais pela cadeia padrao (AWS_PROFILE / SSO).
Uso: make seed   (na raiz; le os nomes do tofu output de infra/shared)
"""
import argparse
import json
import os
import sys
import time
from decimal import Decimal
from pathlib import Path

import boto3

ROOT = Path(__file__).resolve().parents[2]
SEED = ROOT / "data" / "seed"


def embed(bedrock, model: str, dims: int, text: str) -> list[float]:
    body = json.dumps({"inputText": text, "dimensions": dims, "normalize": True})
    for attempt in range(6):
        try:
            resp = bedrock.invoke_model(modelId=model, body=body, contentType="application/json", accept="application/json")
            return json.loads(resp["body"].read())["embedding"]
        except bedrock.exceptions.ThrottlingException:
            time.sleep(0.5 * 2**attempt)
    raise RuntimeError("Bedrock throttling persistente")


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--table", required=True)
    ap.add_argument("--vector-bucket", required=True)
    ap.add_argument("--vector-index", required=True)
    ap.add_argument("--model", required=True)
    ap.add_argument("--dimensions", type=int, required=True)
    ap.add_argument("--region", default=os.environ.get("AWS_REGION", "us-east-1"))
    a = ap.parse_args()

    session = boto3.Session(region_name=a.region)
    ddb = session.resource("dynamodb").Table(a.table)
    bedrock = session.client("bedrock-runtime")
    s3v = session.client("s3vectors")

    products = json.loads((SEED / "products.json").read_text(), parse_float=Decimal)
    t0 = time.perf_counter()
    with ddb.batch_writer(overwrite_by_pkeys=["id"]) as bw:
        for p in products:
            bw.put_item(Item=p)
    print(f"dynamodb: {len(products)} produtos em {time.perf_counter() - t0:.1f}s -> {a.table}")

    docs = json.loads((SEED / "knowledge.json").read_text())
    t0 = time.perf_counter()
    vectors = []
    for d in docs:
        vec = embed(bedrock, a.model, a.dimensions, f"{d['title']} {d['text']}")
        assert len(vec) == a.dimensions, f"dimensao {len(vec)} != {a.dimensions}"
        vectors.append({
            "key": d["id"],
            "data": {"float32": vec},
            "metadata": {"title": d["title"], "category": d["category"], "snippet": d["text"][:160]},
        })
    for i in range(0, len(vectors), 100):
        s3v.put_vectors(vectorBucketName=a.vector_bucket, indexName=a.vector_index, vectors=vectors[i:i + 100])
    print(f"s3vectors: {len(vectors)} vetores ({a.dimensions} dims) em {time.perf_counter() - t0:.1f}s -> {a.vector_bucket}/{a.vector_index}")

    # verificacao rapida
    q = embed(bedrock, a.model, a.dimensions, "turn food waste into fertilizer")
    hits = s3v.query_vectors(vectorBucketName=a.vector_bucket, indexName=a.vector_index, queryVector={"float32": q},
                             topK=3, returnDistance=True, returnMetadata=True)["vectors"]
    print("check 'turn food waste into fertilizer':", [(h["key"], round(1 - h["distance"], 4)) for h in hits])
    count = ddb.scan(Select="COUNT")["Count"]
    print(f"check dynamodb count (1a pagina): {count}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
