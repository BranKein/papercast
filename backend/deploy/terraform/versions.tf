terraform {
  required_version = "~> 1.16"

  required_providers {
    aws = {
      source  = "hashicorp/aws"
      version = "~> 6.68"
    }
  }

  # The vibe-infra workflow supplies the state bucket at init.
  backend "s3" {
    key          = "sites/vibe-papercast-api.tfstate"
    region       = "ap-northeast-2"
    use_lockfile = true
    encrypt      = true
  }
}

locals {
  region = "ap-northeast-2"
  name   = "vibe-papercast-api"
  tags = {
    ManagedBy = "vive-infra"
    Stack     = "sites/vibe-papercast-api"
  }
}

provider "aws" {
  region = local.region

  default_tags {
    tags = local.tags
  }
}
