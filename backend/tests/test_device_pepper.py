import boto3
import pytest

from papercast_backend.config import Services


def put_pepper(value):
    boto3.client("ssm").put_parameter(
        Name="/papercast/device-pepper", Value=value, Type="SecureString"
    )


def test_pepper_comes_from_ssm_and_overrides_plain_value(svc, monkeypatch):
    put_pepper("s" * 40)
    monkeypatch.setenv("DEVICE_PEPPER_SSM_PARAMETER", "/papercast/device-pepper")
    assert Services().device_pepper == b"s" * 40


def test_pepper_is_read_from_ssm_once_per_process(svc, monkeypatch):
    put_pepper("a" * 40)
    monkeypatch.setenv("DEVICE_PEPPER_SSM_PARAMETER", "/papercast/device-pepper")
    app = Services()
    assert app.device_pepper == b"a" * 40
    boto3.client("ssm").put_parameter(
        Name="/papercast/device-pepper", Value="b" * 40, Type="SecureString", Overwrite=True
    )
    assert app.device_pepper == b"a" * 40


def test_short_ssm_pepper_is_rejected(svc, monkeypatch):
    put_pepper("short")
    monkeypatch.setenv("DEVICE_PEPPER_SSM_PARAMETER", "/papercast/device-pepper")
    with pytest.raises(ValueError, match="32"):
        Services().device_pepper


def test_presigned_urls_use_the_regional_endpoint(monkeypatch):
    monkeypatch.setenv("AWS_REGION", "ap-northeast-2")
    monkeypatch.delenv("AWS_DEFAULT_REGION", raising=False)
    from papercast_backend.config import Services

    url = Services().s3.generate_presigned_url("get_object", Params={"Bucket": "b", "Key": "k"})
    assert "s3.ap-northeast-2.amazonaws.com" in url
