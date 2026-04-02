# ==============================================================================
# SafeNet: SQS Event Pipeline Module
#
# Two queues:
#   events-queue     agent activity events (high volume, processed by Lambda)
#   alerts-queue     high-severity alerts (low volume, processed immediately)
#
# Both queues have dead-letter queues for messages that fail processing.
# ==============================================================================

variable "name"        { type = string }
variable "environment" { type = string }

# ── Events queue (main) ───────────────────────────────────────────────────────

resource "aws_sqs_queue" "events_dlq" {
  name                      = "${var.name}-events-dlq"
  message_retention_seconds = 1_209_600  # 14 days
  tags                      = { Name = "${var.name}-events-dlq", Environment = var.environment }
}

resource "aws_sqs_queue" "events" {
  name                       = "${var.name}-events"
  visibility_timeout_seconds = 300       # 5 minutes; allow Lambda time to process
  message_retention_seconds  = 86_400    # 1 day
  receive_wait_time_seconds  = 20        # Long polling
  delay_seconds              = 0

  redrive_policy = jsonencode({
    deadLetterTargetArn = aws_sqs_queue.events_dlq.arn
    maxReceiveCount     = 3
  })

  tags = { Name = "${var.name}-events", Environment = var.environment }
}

# ── Alerts queue (low-latency path) ──────────────────────────────────────────

resource "aws_sqs_queue" "alerts_dlq" {
  name                      = "${var.name}-alerts-dlq"
  message_retention_seconds = 1_209_600
  tags                      = { Name = "${var.name}-alerts-dlq" }
}

resource "aws_sqs_queue" "alerts" {
  name                       = "${var.name}-alerts"
  visibility_timeout_seconds = 60
  message_retention_seconds  = 3_600     # 1 hour; alerts must be processed quickly
  receive_wait_time_seconds  = 0         # No long polling; alerts are urgent

  redrive_policy = jsonencode({
    deadLetterTargetArn = aws_sqs_queue.alerts_dlq.arn
    maxReceiveCount     = 2
  })

  tags = { Name = "${var.name}-alerts", Environment = var.environment }
}

# ── Queue policies (allow ECS tasks to send) ──────────────────────────────────

data "aws_iam_policy_document" "sqs_send" {
  statement {
    effect    = "Allow"
    actions   = ["sqs:SendMessage", "sqs:GetQueueAttributes"]
    resources = [aws_sqs_queue.events.arn, aws_sqs_queue.alerts.arn]
  }
}

resource "aws_iam_policy" "sqs_send" {
  name   = "${var.name}-sqs-send-policy"
  policy = data.aws_iam_policy_document.sqs_send.json
}

# ── Outputs ───────────────────────────────────────────────────────────────────

output "events_queue_url"  { value = aws_sqs_queue.events.url }
output "events_queue_arn"  { value = aws_sqs_queue.events.arn }
output "alerts_queue_url"  { value = aws_sqs_queue.alerts.url }
output "alerts_queue_arn"  { value = aws_sqs_queue.alerts.arn }
output "sqs_send_policy_arn" { value = aws_iam_policy.sqs_send.arn }
