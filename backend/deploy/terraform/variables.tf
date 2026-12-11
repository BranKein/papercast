variable "lambda_zip_path" {
  description = "Path to the packaged Lambda ZIP on the Terraform runner, relative to the stack root or absolute."
  type        = string
}

variable "bucket_name" {
  description = "Globally unique name of the private episode artifacts bucket."
  type        = string
}

variable "device_pepper_ssm_parameter_name" {
  description = "Name (starting with /) of the existing SSM SecureString parameter holding the device pepper. The API Lambda reads it at cold start; Terraform never reads the value."
  type        = string

  validation {
    condition     = startswith(var.device_pepper_ssm_parameter_name, "/")
    error_message = "The SSM parameter name must start with /, for example /papercast/device-pepper."
  }
}

variable "device_pepper_kms_key_arn" {
  description = "ARN of the customer managed KMS key encrypting the pepper parameter. Leave null for the default aws/ssm key."
  type        = string
  default     = null
}

variable "google_client_ids" {
  description = "Google OAuth client IDs accepted by the API."
  type        = list(string)

  validation {
    condition = length(var.google_client_ids) > 0 && alltrue([
      for id in var.google_client_ids : trimspace(id) != "" && !strcontains(id, ",")
    ])
    error_message = "Provide at least one non-empty Google OAuth client ID without commas."
  }
}

variable "audience" {
  type    = string
  default = "papercast"
}

variable "table_deletion_protection" {
  type    = bool
  default = true
}

variable "pending_upload_user_ids" {
  description = "Papercast user IDs whose staging prefixes get object expiration rules."
  type        = list(string)
  default     = []

  validation {
    condition = length(toset(var.pending_upload_user_ids)) <= 999 && alltrue([
      for id in var.pending_upload_user_ids : can(regex("^[A-Za-z0-9_-]{1,64}$", id))
    ])
    error_message = "At most 999 distinct user IDs are allowed, each 1–64 letters, digits, underscores, or hyphens."
  }
}

variable "cors_allowed_origins" {
  description = "Browser origins allowed to call the API and use presigned artifact URLs."
  type        = list(string)
  default     = []
}

variable "api_memory_mb" {
  type    = number
  default = 256
}

variable "api_timeout_seconds" {
  type    = number
  default = 10

  validation {
    condition     = var.api_timeout_seconds >= 1 && var.api_timeout_seconds <= 30
    error_message = "The API Lambda timeout must fit within the HTTP API integration limit of 30 seconds."
  }
}

variable "authorizer_memory_mb" {
  type    = number
  default = 128
}

variable "authorizer_timeout_seconds" {
  type    = number
  default = 3
}

variable "log_retention_days" {
  type    = number
  default = 30
}

variable "throttle_rate_limit" {
  type    = number
  default = 50
}

variable "throttle_burst_limit" {
  type    = number
  default = 100
}

variable "auth_throttle_rate_limit" {
  type    = number
  default = 2
}

variable "auth_throttle_burst_limit" {
  type    = number
  default = 5
}

variable "domain_name" {
  description = "Optional custom API host, without a URL scheme."
  type        = string
  default     = null
}

variable "certificate_arn" {
  description = "ARN of an existing ACM certificate for the API host in ap-northeast-2."
  type        = string
  default     = null
}
