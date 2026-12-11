locals {
  routes = [
    { key = "POST /auth/google", public = true },
    { key = "POST /auth/refresh", public = true },
    { key = "POST /auth/logout", public = false },
    { key = "POST /auth/device", public = true },
    { key = "GET /me", public = false },
    { key = "GET /devices", public = false },
    { key = "POST /devices", public = false },
    { key = "DELETE /devices/{id}", public = false },
    { key = "GET /episodes", public = false },
    { key = "GET /episodes/{id}", public = false },
    { key = "GET /episodes/{id}/audio", public = false },
    { key = "GET /episodes/{id}/script", public = false },
    { key = "GET /episodes/{id}/timings", public = false },
    { key = "GET /episodes/{id}/progress", public = false },
    { key = "PUT /episodes/{id}/progress", public = false },
    { key = "PUT /worker/episodes/{id}", public = false },
    { key = "POST /worker/episodes/{id}/artifacts", public = false },
    { key = "POST /worker/episodes/{id}/artifacts/{kind}/complete", public = false },
  ]
}

resource "aws_apigatewayv2_route" "backend" {
  for_each = { for route in local.routes : route.key => route.public }
  api_id   = aws_apigatewayv2_api.backend.id

  route_key          = each.key
  target             = "integrations/${aws_apigatewayv2_integration.backend.id}"
  authorization_type = each.value ? "NONE" : "CUSTOM"
  authorizer_id      = each.value ? null : aws_apigatewayv2_authorizer.backend.id
}
