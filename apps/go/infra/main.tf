# Stack do app Go: bucket de código, IAM, Web Function (launcher Node + binário Go).
# Lê o shared (DynamoDB, S3 Vectors, token) do state local de infra/shared.

data "terraform_remote_state" "shared" {
  backend = "local"
  config = {
    path = "${path.module}/../../../infra/shared/terraform.tfstate"
  }
}

locals {
  shared       = data.terraform_remote_state.shared.outputs
  project_name = "mcp-lang-exp"
  name         = "${local.project_name}-go"
  zip_file     = "${path.module}/${var.zip_path}"

  env = {
    APP_MODE              = "aws"
    MCP_API_TOKEN         = local.shared.mcp_api_token
    PRODUCTS_TABLE        = local.shared.products_table_name
    VECTOR_BUCKET         = local.shared.vector_bucket_name
    VECTOR_INDEX          = local.shared.vector_index_name
    EMBEDDING_MODEL_ID    = local.shared.embedding_model_id
    EMBEDDING_DIMENSIONS  = tostring(local.shared.embedding_dimensions)
    ALLOW_FAULT_INJECTION = var.allow_fault_injection ? "1" : "0"
    LOG_LEVEL             = "info"
  }
}

# ---------------------------------------------------------------- código
resource "random_id" "bucket" {
  byte_length = 4
}

resource "aws_s3_bucket" "code" {
  bucket        = "${local.name}-code-${random_id.bucket.hex}"
  force_destroy = true # versões antigas do zip não podem travar o destroy
}

resource "aws_s3_bucket_versioning" "code" {
  bucket = aws_s3_bucket.code.id
  versioning_configuration {
    status = "Enabled"
  }
}

resource "aws_s3_bucket_public_access_block" "code" {
  bucket                  = aws_s3_bucket.code.id
  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_s3_bucket_server_side_encryption_configuration" "code" {
  bucket = aws_s3_bucket.code.id
  rule {
    apply_server_side_encryption_by_default {
      sse_algorithm = "AES256"
    }
  }
}

data "aws_iam_policy_document" "code_bucket" {
  statement {
    sid    = "AllowLambdaWebFunctionCodeAccess"
    effect = "Allow"
    principals {
      type        = "Service"
      identifiers = ["lambda.amazonaws.com"]
    }
    actions   = ["s3:GetObject", "s3:GetObjectVersion"]
    resources = ["${aws_s3_bucket.code.arn}/*"]
    condition {
      test     = "ArnLike"
      variable = "aws:SourceArn"
      values   = ["${aws_lambdaweb_function.this.arn}/revision/*"]
    }
  }
}

resource "aws_s3_bucket_policy" "code" {
  bucket = aws_s3_bucket.code.id
  policy = data.aws_iam_policy_document.code_bucket.json

  depends_on = [aws_s3_bucket_public_access_block.code]
}

resource "aws_s3_object" "zip" {
  bucket = aws_s3_bucket.code.id
  key    = "go.zip"
  source = local.zip_file
  etag   = filemd5(local.zip_file)

  depends_on = [aws_s3_bucket_versioning.code]
}

# ---------------------------------------------------------------- IAM
data "aws_iam_policy_document" "assume" {
  statement {
    actions = ["sts:AssumeRole"]
    principals {
      type        = "Service"
      identifiers = ["lambda.amazonaws.com"]
    }
  }
}

resource "aws_iam_role" "fn" {
  name               = "${local.name}-fn"
  assume_role_policy = data.aws_iam_policy_document.assume.json
}

resource "aws_iam_role_policy_attachment" "logs" {
  role       = aws_iam_role.fn.name
  policy_arn = "arn:aws:iam::aws:policy/service-role/AWSLambdaBasicExecutionRole"
}

# Só leitura: produtos (tabela + GSI), vetores e o modelo de embedding.
data "aws_iam_policy_document" "fn" {
  statement {
    sid       = "ProductsRead"
    actions   = ["dynamodb:GetItem", "dynamodb:Query", "dynamodb:Scan"]
    resources = [local.shared.products_table_arn, "${local.shared.products_table_arn}/index/*"]
  }
  statement {
    sid       = "VectorsRead"
    actions   = ["s3vectors:QueryVectors", "s3vectors:GetVectors"]
    resources = [local.shared.vector_index_arn]
  }
  statement {
    sid       = "Embeddings"
    actions   = ["bedrock:InvokeModel"]
    resources = [local.shared.embedding_model_arn]
  }
}

resource "aws_iam_role_policy" "fn" {
  name   = "${local.name}-read"
  role   = aws_iam_role.fn.id
  policy = data.aws_iam_policy_document.fn.json
}

# ---------------------------------------------------------------- Web Function
resource "aws_lambdaweb_function" "this" {
  function_name = local.name
}

resource "aws_lambdaweb_function_revision" "this" {
  function_name = aws_lambdaweb_function.this.function_name
  description   = "mcp-products-go (launcher node + bin/server linux/arm64)"

  build_config {
    runtime_config {
      runtime = "nodejs24.x" # não há runtime de SO: o index.js sobe o binário Go
    }
    code_config {
      s3_object {
        bucket     = aws_s3_object.zip.bucket
        key        = aws_s3_object.zip.key
        version_id = aws_s3_object.zip.version_id
      }
    }
  }

  service_config {
    execution_role_arn              = aws_iam_role.fn.arn
    max_concurrency_per_environment = var.max_concurrency_per_environment
    timeout_seconds                 = var.timeout_seconds
    environment_variables           = local.env

    telemetry_config {
      logging_config {
        application_log_level = "INFO"
        system_log_level      = "INFO"
      }
    }
  }

  depends_on = [
    aws_s3_bucket_policy.code,
    aws_iam_role_policy.fn,
    aws_iam_role_policy_attachment.logs,
  ]

  lifecycle {
    create_before_destroy = true
  }
}

resource "aws_lambdaweb_function_endpoint" "this" {
  function_name        = aws_lambdaweb_function.this.function_name
  endpoint_name        = "public"
  endpoint_type        = "HomeRegion"
  auth_type            = "ApplicationManaged" # o app valida o Bearer
  auto_deployment_mode = "LatestRevision"

  scaling_config {
    max_environments = var.max_environments
  }

  depends_on = [aws_lambdaweb_function_revision.this]
}
