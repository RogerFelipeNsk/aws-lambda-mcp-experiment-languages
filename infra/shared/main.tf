# Infra compartilhada pelos apps: dados (DynamoDB), vetores (S3 Vectors) e o token MCP.
# Cada app tem o próprio stack em apps/<lang>/infra e lê os outputs daqui.

resource "random_id" "suffix" {
  byte_length = 3
}

# ---------------------------------------------------------------- produtos
resource "aws_dynamodb_table" "products" {
  name         = "${var.project_name}-products"
  billing_mode = "PAY_PER_REQUEST"
  hash_key     = "id"

  attribute {
    name = "id"
    type = "S"
  }

  attribute {
    name = "category"
    type = "S"
  }

  attribute {
    name = "price_cents"
    type = "N"
  }

  global_secondary_index {
    name            = "category-index"
    projection_type = "ALL"

    key_schema {
      attribute_name = "category"
      key_type       = "HASH"
    }

    key_schema {
      attribute_name = "price_cents"
      key_type       = "RANGE"
    }
  }
}

# ---------------------------------------------------------------- vetores
resource "aws_s3vectors_vector_bucket" "knowledge" {
  vector_bucket_name = "${var.project_name}-vectors-${random_id.suffix.hex}"
  force_destroy      = true
}

resource "aws_s3vectors_index" "knowledge" {
  vector_bucket_name = aws_s3vectors_vector_bucket.knowledge.vector_bucket_name
  index_name         = "knowledge"
  data_type          = "float32"
  dimension          = var.embedding_dimensions
  distance_metric    = "cosine"

  metadata_configuration {
    non_filterable_metadata_keys = ["title", "snippet"]
  }
}

# ---------------------------------------------------------------- auth
# Token Bearer do MCP. Fica no state (gitignored) e no env das funções.
resource "random_password" "mcp_token" {
  length  = 40
  special = false
}

locals {
  embedding_model_arn = "arn:aws:bedrock:${var.aws_region}::foundation-model/${var.embedding_model_id}"
}
