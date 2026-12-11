output "api_endpoint" {
  value = aws_apigatewayv2_api.backend.api_endpoint
}

output "api_base_url" {
  value = local.api_base_url
}

output "table_name" {
  value = aws_dynamodb_table.backend.name
}

output "bucket_name" {
  value = aws_s3_bucket.artifacts.bucket
}

output "jwt_key_arn" {
  value = aws_kms_key.jwt.arn
}

output "jwt_key_alias" {
  value = aws_kms_alias.jwt.name
}

output "api_lambda_name" {
  value = aws_lambda_function.api.function_name
}

output "api_lambda_arn" {
  value = aws_lambda_function.api.arn
}

output "authorizer_lambda_name" {
  value = aws_lambda_function.authorizer.function_name
}

output "authorizer_lambda_arn" {
  value = aws_lambda_function.authorizer.arn
}

output "domain_target" {
  value = local.custom_domain_enabled ? aws_apigatewayv2_domain_name.backend[0].domain_name_configuration[0].target_domain_name : null
}
