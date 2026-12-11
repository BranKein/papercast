import os
from functools import cache, cached_property

import boto3
from botocore.config import Config

from .storage import Store
from .tokens import Tokens


class Services:
    @cached_property
    def aws(self):
        return boto3.Session()

    @cached_property
    def store(self):
        return Store(self.aws.resource("dynamodb").Table(os.environ["TABLE_NAME"]))

    @cached_property
    def s3(self):
        # Regional endpoint: the global one answers PUTs on new buckets with a 307 redirect.
        region = os.environ.get("AWS_REGION") or self.aws.region_name
        return self.aws.client(
            "s3",
            region_name=region,
            config=Config(signature_version="s3v4", s3={"addressing_style": "virtual"}),
        )

    @cached_property
    def bucket(self):
        return os.environ["BUCKET_NAME"]

    @cached_property
    def tokens(self):
        return Tokens(
            kms=self.aws.client("kms"),
            key_id=os.environ["JWT_KMS_KEY_ID"],
            issuer=os.environ["ISSUER"],
            audience=os.getenv("AUDIENCE", "papercast"),
        )

    @cached_property
    def google_client_ids(self):
        ids = tuple(
            part.strip() for part in os.environ["GOOGLE_CLIENT_IDS"].split(",") if part.strip()
        )
        if not ids:
            raise ValueError("GOOGLE_CLIENT_IDS must contain at least one client ID")
        return ids

    @cached_property
    def device_pepper(self):
        # DEVICE_PEPPER (plain value) is only a test/local fallback; deployments pass the SSM name.
        name = os.environ.get("DEVICE_PEPPER_SSM_PARAMETER")
        if name:
            value = self.aws.client("ssm").get_parameter(Name=name, WithDecryption=True)[
                "Parameter"
            ]["Value"]
        else:
            value = os.environ["DEVICE_PEPPER"]
        pepper = value.encode()
        if len(pepper) < 32:
            raise ValueError("The device pepper must be at least 32 UTF-8 bytes")
        return pepper


@cache
def services():
    return Services()
