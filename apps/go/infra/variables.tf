variable "aws_profile" {
  type        = string
  description = "Profile do AWS CLI (vem de TF_VAR_aws_profile no Makefile). Nunca coloque keys aqui."
  default     = ""
}

variable "aws_region" {
  type    = string
  default = "us-east-1"
}

variable "max_environments" {
  type        = number
  description = "Mínimo aceito pela plataforma é 2."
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
  type        = bool
  description = "Libera /fail?mode=panic|crash. Só durante o teste de falha."
  default     = false
}

variable "zip_path" {
  type        = string
  description = "Caminho do zip relativo a infra/ (gerado por make pack)."
  default     = "../dist/go.zip"
}
