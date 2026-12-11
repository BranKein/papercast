data "aws_ssm_parameter" "device_pepper" {
  name            = var.device_pepper_ssm_parameter_name
  with_decryption = true

  lifecycle {
    postcondition {
      condition     = self.type == "SecureString"
      error_message = "The device pepper SSM parameter must be a SecureString."
    }
  }
}

locals {
  function_names = {
    api        = local.name
    authorizer = "${local.name}-authorizer"
  }
  lambda_source_hash = filebase64sha256(var.lambda_zip_path)
  common_environment = {
    TABLE_NAME     = aws_dynamodb_table.backend.name
    JWT_KMS_KEY_ID = aws_kms_key.jwt.arn
    ISSUER         = local.api_base_url
    AUDIENCE       = var.audience
  }
}

resource "aws_cloudwatch_log_group" "lambda" {
  for_each          = local.function_names
  name              = "/aws/lambda/${each.value}"
  retention_in_days = var.log_retention_days
}

resource "aws_lambda_function" "api" {
  function_name    = local.function_names.api
  role             = aws_iam_role.lambda["api"].arn
  runtime          = "python3.12"
  architectures    = ["arm64"]
  handler          = "papercast_backend.handler.handler"
  filename         = var.lambda_zip_path
  source_code_hash = local.lambda_source_hash
  memory_size      = var.api_memory_mb
  timeout          = var.api_timeout_seconds

  environment {
    variables = merge(local.common_environment, {
      BUCKET_NAME       = aws_s3_bucket.artifacts.bucket
      GOOGLE_CLIENT_IDS = join(",", var.google_client_ids)
      DEVICE_PEPPER     = sensitive(data.aws_ssm_parameter.device_pepper.value)
    })
  }

  depends_on = [
    aws_iam_role_policy.api,
    aws_iam_role_policy.logging["api"],
    aws_s3_bucket_versioning.artifacts,
  ]
}

resource "aws_lambda_function" "authorizer" {
  function_name    = local.function_names.authorizer
  role             = aws_iam_role.lambda["authorizer"].arn
  runtime          = "python3.12"
  architectures    = ["arm64"]
  handler          = "papercast_backend.authorizer.handler"
  filename         = var.lambda_zip_path
  source_code_hash = local.lambda_source_hash
  memory_size      = var.authorizer_memory_mb
  timeout          = var.authorizer_timeout_seconds

  environment {
    variables = local.common_environment
  }

  depends_on = [
    aws_iam_role_policy.authorizer,
    aws_iam_role_policy.logging["authorizer"],
  ]
}
