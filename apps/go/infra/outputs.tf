locals {
  endpoint_host = aws_lambdaweb_function_endpoint.this.domain_name
  endpoint_url  = startswith(local.endpoint_host, "https://") ? local.endpoint_host : "https://${local.endpoint_host}"
}

output "endpoint_url" {
  description = "URL pública do endpoint (não é segredo, mas não vai para o Git)."
  value       = local.endpoint_url
}

output "function_name" {
  value = aws_lambdaweb_function.this.function_name
}

output "log_group" {
  value = "/aws/lambda/web/${aws_lambdaweb_function.this.function_name}"
}

output "code_bucket" {
  value = aws_s3_bucket.code.bucket
}
