locals {
  host = aws_lambdaweb_function_endpoint.this.domain_name
  url  = startswith(local.host, "https://") ? local.host : "https://${local.host}"
}

output "endpoint_url" {
  description = "URL pública do endpoint (o app exige Bearer)."
  value       = local.url
}

output "function_name" {
  value = aws_lambdaweb_function.this.function_name
}

output "log_group" {
  value = "/aws/lambda/web/${aws_lambdaweb_function.this.function_name}"
}
