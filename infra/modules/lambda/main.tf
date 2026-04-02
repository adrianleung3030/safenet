# ==============================================================================
# SafeNet: Alert Processor Lambda
#
# Triggered by SQS alerts queue. Sends notifications (SNS to email/SMS/PagerDuty)
# for critical alerts that require immediate human attention.
#
# Trigger path:
#   Classifier API -> SQS alerts queue -> Lambda -> SNS topic -> staff
# ==============================================================================

variable "name"            { type = string }
variable "environment"     { type = string }
variable "alerts_queue_arn" { type = string }
variable "subnet_ids"      { type = list(string) }
variable "vpc_id"          { type = string }
variable "ecs_sg_id"       { type = string }

# ── Lambda execution role ─────────────────────────────────────────────────────

resource "aws_iam_role" "lambda" {
  name = "${var.name}-alert-processor-role"
  assume_role_policy = jsonencode({
    Version = "2012-10-17"
    Statement = [{
      Effect    = "Allow"
      Principal = { Service = "lambda.amazonaws.com" }
      Action    = "sts:AssumeRole"
    }]
  })
}

resource "aws_iam_role_policy_attachment" "lambda_basic" {
  role       = aws_iam_role.lambda.name
  policy_arn = "arn:aws:iam::aws:policy/service-role/AWSLambdaVPCAccessExecutionRole"
}

resource "aws_iam_role_policy" "lambda_sqs_sns" {
  name = "sqs-sns-policy"
  role = aws_iam_role.lambda.id
  policy = jsonencode({
    Version = "2012-10-17"
    Statement = [
      {
        Effect   = "Allow"
        Action   = ["sqs:ReceiveMessage", "sqs:DeleteMessage", "sqs:GetQueueAttributes"]
        Resource = var.alerts_queue_arn
      },
      {
        Effect   = "Allow"
        Action   = ["sns:Publish"]
        Resource = aws_sns_topic.alerts.arn
      }
    ]
  })
}

# ── SNS topic for alert notifications ────────────────────────────────────────

resource "aws_sns_topic" "alerts" {
  name         = "${var.name}-alerts"
  display_name = "SafeNet Critical Alerts"
  tags         = { Name = "${var.name}-alerts", Environment = var.environment }
}

# ── CloudWatch log group ──────────────────────────────────────────────────────

resource "aws_cloudwatch_log_group" "lambda" {
  name              = "/aws/lambda/${var.name}-alert-processor"
  retention_in_days = 14
}

# ── Lambda security group ─────────────────────────────────────────────────────

resource "aws_security_group" "lambda" {
  name        = "${var.name}-lambda-sg"
  description = "SafeNet alert processor Lambda"
  vpc_id      = var.vpc_id

  egress { from_port = 0, to_port = 0, protocol = "-1", cidr_blocks = ["0.0.0.0/0"] }

  tags = { Name = "${var.name}-lambda-sg" }
}

# ── Lambda function ───────────────────────────────────────────────────────────
# The deployment package is a Python zip built by the CI pipeline.
# For this reference, we use a placeholder archive stored in S3.

resource "aws_lambda_function" "alert_processor" {
  function_name = "${var.name}-alert-processor"
  role          = aws_iam_role.lambda.arn
  runtime       = "python3.12"
  handler       = "handler.lambda_handler"
  timeout       = 60
  memory_size   = 256

  # In production, use: filename = data.archive_file.lambda.output_path
  # For this reference we reference an S3 deployment package.
  s3_bucket = "${var.name}-lambda-packages"
  s3_key    = "alert-processor/latest.zip"

  environment {
    variables = {
      SNS_TOPIC_ARN = aws_sns_topic.alerts.arn
      ENVIRONMENT   = var.environment
    }
  }

  vpc_config {
    subnet_ids         = var.subnet_ids
    security_group_ids = [aws_security_group.lambda.id]
  }

  depends_on = [aws_cloudwatch_log_group.lambda]

  tags = { Name = "${var.name}-alert-processor", Environment = var.environment }
}

# ── SQS event source mapping ──────────────────────────────────────────────────

resource "aws_lambda_event_source_mapping" "alerts_sqs" {
  event_source_arn = var.alerts_queue_arn
  function_name    = aws_lambda_function.alert_processor.arn
  batch_size       = 10
  enabled          = true

  function_response_types = ["ReportBatchItemFailures"]
}

# ── Outputs ───────────────────────────────────────────────────────────────────

output "lambda_arn"        { value = aws_lambda_function.alert_processor.arn }
output "sns_topic_arn"     { value = aws_sns_topic.alerts.arn }
