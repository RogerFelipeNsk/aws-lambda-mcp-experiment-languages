# Spike Fase 0: o menor stack possível para provar o launcher Node + binário Go.
# Nada compartilhado com o experimento. make spike-destroy apaga tudo.
terraform {
  required_version = ">= 1.8.0"
  required_providers {
    aws    = { source = "hashicorp/aws", version = ">= 6.74.0" }
    random = { source = "hashicorp/random", version = ">= 3.6.0" }
  }
}

variable "aws_profile" {
  type    = string
  default = ""
}

variable "aws_region" {
  type    = string
  default = "us-east-1"
}

provider "aws" {
  region  = var.aws_region
  profile = var.aws_profile == "" ? null : var.aws_profile
  default_tags {
    tags = { Project = "mcp-lang-exp", Stack = "spike-launcher", ManagedBy = "opentofu" }
  }
}

locals {
  name     = "mcp-lang-exp-spike"
  zip_path = "${path.module}/../dist/spike.zip"
}

resource "random_id" "suffix" {
  byte_length = 3
}

resource "aws_s3_bucket" "code" {
  bucket        = "${local.name}-code-${random_id.suffix.hex}"
  force_destroy = true
}

resource "aws_s3_bucket_versioning" "code" {
  bucket = aws_s3_bucket.code.id
  versioning_configuration { status = "Enabled" }
}

resource "aws_s3_bucket_public_access_block" "code" {
  bucket                  = aws_s3_bucket.code.id
  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_s3_object" "zip" {
  bucket     = aws_s3_bucket.code.id
  key        = "spike.zip"
  source     = local.zip_path
  etag       = filemd5(local.zip_path)
  depends_on = [aws_s3_bucket_versioning.code]
}

data "aws_iam_policy_document" "code" {
  statement {
    principals {
      type        = "Service"
      identifiers = ["lambda.amazonaws.com"]
    }
    actions   = ["s3:GetObject", "s3:GetObjectVersion"]
    resources = ["${aws_s3_bucket.code.arn}/*"]
    condition {
      test     = "ArnLike"
      variable = "aws:SourceArn"
      values   = ["${aws_lambdaweb_function.spike.arn}/revision/*"]
    }
  }
}

resource "aws_s3_bucket_policy" "code" {
  bucket = aws_s3_bucket.code.id
  policy = data.aws_iam_policy_document.code.json
}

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

resource "aws_lambdaweb_function" "spike" {
  function_name = local.name
}

resource "aws_lambdaweb_function_revision" "spike" {
  function_name = aws_lambdaweb_function.spike.function_name
  description   = "spike launcher node + go"

  build_config {
    runtime_config { runtime = "nodejs24.x" }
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
    max_concurrency_per_environment = 128
    timeout_seconds                 = 30
    telemetry_config {
      logging_config {
        application_log_level = "INFO"
        system_log_level      = "INFO"
      }
    }
  }

  depends_on = [aws_s3_bucket_policy.code, aws_iam_role_policy_attachment.logs]
  lifecycle { create_before_destroy = true }
}

resource "aws_lambdaweb_function_endpoint" "spike" {
  function_name        = aws_lambdaweb_function.spike.function_name
  endpoint_name        = "public"
  endpoint_type        = "HomeRegion"
  auth_type            = "ApplicationManaged"
  auto_deployment_mode = "LatestRevision"
  scaling_config { max_environments = 2 }
  depends_on = [aws_lambdaweb_function_revision.spike]
}

locals {
  host = aws_lambdaweb_function_endpoint.spike.domain_name
}

output "endpoint_url" {
  value = startswith(local.host, "https://") ? local.host : "https://${local.host}"
}

output "function_name" {
  value = aws_lambdaweb_function.spike.function_name
}
