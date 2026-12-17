# Nomes destes outputs são contrato (docs/plans/04-interface-app.md).

output "project_name" {
  value = var.project_name
}

output "aws_region" {
  value = var.aws_region
}

output "products_table_name" {
  value = aws_dynamodb_table.products.name
}

output "products_table_arn" {
  value = aws_dynamodb_table.products.arn
}

output "vector_bucket_name" {
  value = aws_s3vectors_vector_bucket.knowledge.vector_bucket_name
}

output "vector_index_name" {
  value = aws_s3vectors_index.knowledge.index_name
}

output "vector_index_arn" {
  value = aws_s3vectors_index.knowledge.index_arn
}

output "embedding_model_id" {
  value = var.embedding_model_id
}

output "embedding_model_arn" {
  value = local.embedding_model_arn
}

output "embedding_dimensions" {
  value = var.embedding_dimensions
}

output "mcp_api_token" {
  value     = random_password.mcp_token.result
  sensitive = true
}
