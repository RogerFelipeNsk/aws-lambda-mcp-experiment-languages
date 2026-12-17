variable "aws_profile" {
  description = "Profile AWS local (vazio = cadeia padrão de credenciais)."
  type        = string
  default     = "roger-labs"
}

variable "aws_region" {
  type    = string
  default = "us-east-1"
}

variable "max_environments" {
  description = "Máximo de execution environments (mínimo aceito pela plataforma: 2)."
  type        = number
  default     = 2

  validation {
    condition     = var.max_environments >= 2
    error_message = "max_environments precisa ser >= 2 (1 é rejeitado pela plataforma)."
  }
}

variable "max_concurrency_per_environment" {
  type    = number
  default = 128
}

variable "timeout_seconds" {
  type    = number
  default = 30
}

variable "allow_fault_injection" {
  description = "Libera /fail?mode=panic|crash (só para os testes de falha)."
  type        = bool
  default     = false
}

variable "zip_path" {
  description = "Zip gerado por `make pack` (relativo a este diretório)."
  type        = string
  default     = "../dist/rust.zip"
}
