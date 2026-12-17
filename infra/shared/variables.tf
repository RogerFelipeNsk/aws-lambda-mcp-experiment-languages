variable "aws_profile" {
  type        = string
  description = "Profile do AWS CLI. Vazio usa a cadeia padrão. Nunca coloque keys aqui."
  default     = ""
}

variable "aws_region" {
  type        = string
  description = "Região com Lambda Web Functions, S3 Vectors e Bedrock Titan v2."
  default     = "us-east-1"
}

variable "project_name" {
  type        = string
  description = "Prefixo de todos os recursos do experimento."
  default     = "mcp-lang-exp"
}

variable "embedding_model_id" {
  type    = string
  default = "amazon.titan-embed-text-v2:0"
}

variable "embedding_dimensions" {
  type        = number
  description = "Titan v2 aceita 256, 512 ou 1024. O contrato usa 256."
  default     = 256
}
