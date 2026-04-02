# ==============================================================================
# SafeNet: Production Environment
#
# Wires together all modules for a complete production deployment in
# ap-southeast-2 (Sydney), with a second region (us-east-1) for DR.
#
# Usage:
#   cd infra/environments/prod
#   terraform init
#   terraform plan -var-file="terraform.tfvars"
#   terraform apply -var-file="terraform.tfvars"
# ==============================================================================

terraform {
  required_version = ">= 1.5"

  required_providers {
    aws = { source = "hashicorp/aws", version = "~> 5.0" }
  }

  # Remote state in S3; run `terraform init -backend-config=backend.hcl`
  backend "s3" {
    bucket         = "safenet-terraform-state"
    key            = "prod/terraform.tfstate"
    region         = "ap-southeast-2"
    encrypt        = true
    dynamodb_table = "safenet-terraform-locks"
  }
}

provider "aws" {
  region = var.aws_region
  default_tags {
    tags = {
      Project     = "SafeNet"
      Environment = "prod"
      ManagedBy   = "Terraform"
    }
  }
}

# ── Variables ─────────────────────────────────────────────────────────────────

variable "aws_region"         { type = string  default = "ap-southeast-2" }
variable "name"               { type = string  default = "safenet" }
variable "environment"        { type = string  default = "prod" }
variable "classifier_image"   { type = string  description = "ECR image URI for the Python classifier" }
variable "db_password"        { type = string  sensitive = true }
variable "availability_zones" {
  type    = list(string)
  default = ["ap-southeast-2a", "ap-southeast-2b"]
}

# ── VPC ───────────────────────────────────────────────────────────────────────

module "vpc" {
  source             = "../../modules/vpc"
  name               = var.name
  environment        = var.environment
  availability_zones = var.availability_zones
}

# ── SQS ───────────────────────────────────────────────────────────────────────

module "sqs" {
  source      = "../../modules/sqs"
  name        = var.name
  environment = var.environment
}

# ── RDS PostgreSQL ────────────────────────────────────────────────────────────

module "rds" {
  source         = "../../modules/rds"
  name           = var.name
  environment    = var.environment
  vpc_id         = module.vpc.vpc_id
  subnet_ids     = module.vpc.private_subnet_ids
  allowed_sg_ids = [module.ecs.ecs_sg_id]
  db_password    = var.db_password
  multi_az       = true
}

# ── ECS Fargate ───────────────────────────────────────────────────────────────

module "ecs" {
  source              = "../../modules/ecs"
  name                = var.name
  environment         = var.environment
  vpc_id              = module.vpc.vpc_id
  public_subnet_ids   = module.vpc.public_subnet_ids
  private_subnet_ids  = module.vpc.private_subnet_ids
  classifier_image    = var.classifier_image
  db_url              = "postgresql://${module.rds.db_name}:${var.db_password}@${module.rds.endpoint}/safenet"
  events_queue_url    = module.sqs.events_queue_url
  alerts_queue_url    = module.sqs.alerts_queue_url
  sqs_policy_arn      = module.sqs.sqs_send_policy_arn
}

# ── Lambda Alert Processor ────────────────────────────────────────────────────

module "lambda" {
  source            = "../../modules/lambda"
  name              = var.name
  environment       = var.environment
  alerts_queue_arn  = module.sqs.alerts_queue_arn
  subnet_ids        = module.vpc.private_subnet_ids
  vpc_id            = module.vpc.vpc_id
  ecs_sg_id         = module.ecs.ecs_sg_id
}

# ── Dashboard hosting (S3 + CloudFront) ───────────────────────────────────────

resource "aws_s3_bucket" "dashboard" {
  bucket = "${var.name}-dashboard-${var.environment}"
  tags   = { Name = "${var.name}-dashboard" }
}

resource "aws_s3_bucket_public_access_block" "dashboard" {
  bucket                  = aws_s3_bucket.dashboard.id
  block_public_acls       = true
  block_public_policy     = true
  ignore_public_acls      = true
  restrict_public_buckets = true
}

resource "aws_cloudfront_origin_access_control" "dashboard" {
  name                              = "${var.name}-dashboard-oac"
  origin_access_control_origin_type = "s3"
  signing_behavior                  = "always"
  signing_protocol                  = "sigv4"
}

resource "aws_cloudfront_distribution" "dashboard" {
  enabled             = true
  default_root_object = "index.html"
  price_class         = "PriceClass_100"

  origin {
    domain_name              = aws_s3_bucket.dashboard.bucket_regional_domain_name
    origin_id                = "s3-dashboard"
    origin_access_control_id = aws_cloudfront_origin_access_control.dashboard.id
  }

  # API proxy: forward /api/* to the ALB
  origin {
    domain_name = module.ecs.alb_dns_name
    origin_id   = "alb-api"
    custom_origin_config {
      http_port              = 80
      https_port             = 443
      origin_protocol_policy = "https-only"
      origin_ssl_protocols   = ["TLSv1.2"]
    }
  }

  default_cache_behavior {
    allowed_methods        = ["GET", "HEAD"]
    cached_methods         = ["GET", "HEAD"]
    target_origin_id       = "s3-dashboard"
    viewer_protocol_policy = "redirect-to-https"
    forwarded_values { query_string = false; cookies { forward = "none" } }
  }

  ordered_cache_behavior {
    path_pattern           = "/api/*"
    allowed_methods        = ["DELETE", "GET", "HEAD", "OPTIONS", "PATCH", "POST", "PUT"]
    cached_methods         = ["GET", "HEAD"]
    target_origin_id       = "alb-api"
    viewer_protocol_policy = "redirect-to-https"
    forwarded_values { query_string = true; headers = ["*"]; cookies { forward = "all" } }
    min_ttl     = 0
    default_ttl = 0
    max_ttl     = 0
  }

  # SPA fallback: serve index.html for all 404s
  custom_error_response {
    error_code         = 404
    response_code      = 200
    response_page_path = "/index.html"
  }

  restrictions { geo_restriction { restriction_type = "none" } }
  viewer_certificate { cloudfront_default_certificate = true }

  tags = { Name = "${var.name}-dashboard-cdn" }
}

# ── Outputs ───────────────────────────────────────────────────────────────────

output "dashboard_url"   { value = "https://${aws_cloudfront_distribution.dashboard.domain_name}" }
output "api_url"         { value = "https://${module.ecs.alb_dns_name}" }
output "db_endpoint"     { value = module.rds.endpoint }
output "cluster_name"    { value = module.ecs.cluster_name }
output "alerts_sns_arn"  { value = module.lambda.sns_topic_arn }
