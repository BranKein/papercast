resource "aws_iam_role" "lambda" {
  for_each = local.function_names
  name     = each.value
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "lambda.amazonaws.com" }
      Action    = "sts:AssumeRole"
    }]
  })
}

resource "aws_iam_role_policy" "logging" {
  for_each = local.function_names
  name     = "write-function-logs"
  role     = aws_iam_role.lambda[each.key].id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect   = "Allow"
      Action   = ["logs:CreateLogStream", "logs:PutLogEvents"]
      Resource = "${aws_cloudwatch_log_group.lambda[each.key].arn}:log-stream:*"
    }]
  })
}

resource "aws_iam_role_policy" "api" {
  name = "backend-api"
  role = aws_iam_role.lambda["api"].id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Sid    = "TableItems"
        Effect = "Allow"
        Action = [
          "dynamodb:GetItem",
          "dynamodb:PutItem",
          "dynamodb:UpdateItem",
          "dynamodb:DeleteItem",
          "dynamodb:ConditionCheckItem",
        ]
        Resource = aws_dynamodb_table.backend.arn
      },
      {
        Sid      = "Query"
        Effect   = "Allow"
        Action   = "dynamodb:Query"
        Resource = [aws_dynamodb_table.backend.arn, "${aws_dynamodb_table.backend.arn}/index/GSI1", "${aws_dynamodb_table.backend.arn}/index/GSI2"]
      },
      {
        Sid      = "SignTokens"
        Effect   = "Allow"
        Action   = "kms:Sign"
        Resource = aws_kms_key.jwt.arn
      },
      {
        Sid      = "IdentifyMissingUploads"
        Effect   = "Allow"
        Action   = "s3:ListBucket"
        Resource = aws_s3_bucket.artifacts.arn
      },
      {
        Sid      = "StagingUploads"
        Effect   = "Allow"
        Action   = ["s3:PutObject", "s3:GetObject", "s3:GetObjectVersion", "s3:DeleteObjectVersion"]
        Resource = "${aws_s3_bucket.artifacts.arn}/u/*/uploads/episodes/*"
      },
      {
        Sid      = "PublishedArtifacts"
        Effect   = "Allow"
        Action   = ["s3:PutObject", "s3:GetObjectVersion"]
        Resource = "${aws_s3_bucket.artifacts.arn}/u/*/episodes/*"
      },
    ]
  })
}

resource "aws_iam_role_policy" "authorizer" {
  name = "backend-authorizer"
  role = aws_iam_role.lambda["authorizer"].id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Effect   = "Allow"
        Action   = "dynamodb:GetItem"
        Resource = aws_dynamodb_table.backend.arn
      },
      {
        Effect   = "Allow"
        Action   = "kms:Verify"
        Resource = aws_kms_key.jwt.arn
      },
    ]
  })
}
