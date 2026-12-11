import re
from pathlib import Path

import yaml

BACKEND = Path(__file__).resolve().parents[1]
TERRAFORM = BACKEND / "deploy" / "terraform"
HTTP_METHODS = {"get", "put", "post", "delete", "options", "head", "patch", "trace"}


def test_terraform_routes_and_auth_match_openapi():
    spec = yaml.safe_load((BACKEND / "openapi.yaml").read_text())
    expected = {
        f"{method.upper()} {path}": operation.get("security", spec.get("security")) == []
        for path, path_item in spec["paths"].items()
        for method, operation in path_item.items()
        if method in HTTP_METHODS
    }

    routes = re.findall(
        r'\{\s*key\s*=\s*"([^"]+)"\s*,\s*public\s*=\s*(true|false)\s*\}',
        (TERRAFORM / "routes.tf").read_text(),
    )
    actual = {key: public == "true" for key, public in routes}
    assert len(routes) == len(actual), "Duplicate Terraform routes"
    assert actual == expected


def test_lambda_config_declares_backend_environment_variables():
    config = (BACKEND / "src" / "papercast_backend" / "config.py").read_text()
    required = set(
        re.findall(r"""os\.(?:environ(?:\[|\.get\()|getenv\()\s*["']([A-Z_]+)["']""", config)
    )
    declared = set(
        re.findall(r"^\s*([A-Z_]+)\s*=", (TERRAFORM / "lambda.tf").read_text(), re.MULTILINE)
    )
    assert required
    optional = {
        "DEVICE_PEPPER",
        "AWS_REGION",
    }  # set by Lambda (AWS_REGION) or test-only fallbacks (DEVICE_PEPPER)
    assert (required - optional) <= declared
    assert "DEVICE_PEPPER" not in declared
