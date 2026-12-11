locals {
  stage_name            = "$default"
  custom_domain_enabled = var.domain_name != null && var.certificate_arn != null
  api_base_url          = local.custom_domain_enabled ? "https://${var.domain_name}" : aws_apigatewayv2_api.backend.api_endpoint
}

resource "aws_apigatewayv2_api" "backend" {
  name          = local.name
  protocol_type = "HTTP"

  dynamic "cors_configuration" {
    for_each = length(var.cors_allowed_origins) > 0 ? [var.cors_allowed_origins] : []
    content {
      allow_origins = cors_configuration.value
      allow_methods = ["GET", "POST", "PUT", "DELETE"]
      allow_headers = ["Authorization", "Content-Type"]
    }
  }
}

resource "aws_apigatewayv2_integration" "backend" {
  api_id                 = aws_apigatewayv2_api.backend.id
  integration_type       = "AWS_PROXY"
  integration_method     = "POST"
  integration_uri        = aws_lambda_function.api.invoke_arn
  payload_format_version = "2.0"
  timeout_milliseconds   = var.api_timeout_seconds * 1000
}

resource "aws_apigatewayv2_authorizer" "backend" {
  api_id                            = aws_apigatewayv2_api.backend.id
  name                              = local.function_names.authorizer
  authorizer_type                   = "REQUEST"
  authorizer_uri                    = aws_lambda_function.authorizer.invoke_arn
  authorizer_payload_format_version = "2.0"
  enable_simple_responses           = true
  identity_sources                  = []
  authorizer_result_ttl_in_seconds  = 0
}

resource "aws_lambda_permission" "api_gateway" {
  statement_id  = "AllowHttpApiDefaultStage"
  action        = "lambda:InvokeFunction"
  function_name = aws_lambda_function.api.function_name
  principal     = "apigateway.amazonaws.com"
  source_arn    = "${aws_apigatewayv2_api.backend.execution_arn}/${local.stage_name}/*/*"
}

resource "aws_lambda_permission" "authorizer" {
  statement_id  = "AllowHttpApiAuthorizer"
  action        = "lambda:InvokeFunction"
  function_name = aws_lambda_function.authorizer.function_name
  principal     = "apigateway.amazonaws.com"
  source_arn    = "${aws_apigatewayv2_api.backend.execution_arn}/authorizers/${aws_apigatewayv2_authorizer.backend.id}"
}

resource "aws_cloudwatch_log_group" "api_access" {
  name              = "/aws/apigateway/${local.name}"
  retention_in_days = var.log_retention_days
}

resource "aws_apigatewayv2_stage" "default" {
  api_id      = aws_apigatewayv2_api.backend.id
  name        = local.stage_name
  auto_deploy = true

  default_route_settings {
    throttling_rate_limit  = var.throttle_rate_limit
    throttling_burst_limit = var.throttle_burst_limit
  }

  dynamic "route_settings" {
    for_each = toset([for route in local.routes : route.key if startswith(route.key, "POST /auth/")])
    content {
      route_key              = route_settings.value
      throttling_rate_limit  = var.auth_throttle_rate_limit
      throttling_burst_limit = var.auth_throttle_burst_limit
    }
  }

  access_log_settings {
    destination_arn = aws_cloudwatch_log_group.api_access.arn
    format = jsonencode({
      requestId = "$context.requestId"
      route     = "$context.routeKey"
      status    = "$context.status"
      latency   = "$context.responseLatency"
      ip        = "$context.identity.sourceIp"
    })
  }

  depends_on = [
    aws_apigatewayv2_route.backend,
    aws_lambda_permission.api_gateway,
    aws_lambda_permission.authorizer,
  ]
}

resource "aws_apigatewayv2_domain_name" "backend" {
  count       = local.custom_domain_enabled ? 1 : 0
  domain_name = var.domain_name

  domain_name_configuration {
    certificate_arn = var.certificate_arn
    endpoint_type   = "REGIONAL"
    security_policy = "TLS_1_2"
  }
}

resource "aws_apigatewayv2_api_mapping" "backend" {
  count       = local.custom_domain_enabled ? 1 : 0
  api_id      = aws_apigatewayv2_api.backend.id
  domain_name = aws_apigatewayv2_domain_name.backend[0].id
  stage       = aws_apigatewayv2_stage.default.id
}
