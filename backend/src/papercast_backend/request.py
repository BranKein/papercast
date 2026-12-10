import base64
import json
import re
from dataclasses import dataclass
from datetime import UTC, datetime
from decimal import Decimal

from .errors import bad_request

# Leaves room for the rest of an episode item within DynamoDB's 400 KiB limit.
MAX_BODY_BYTES = 64 * 1024
DATE_TIME = re.compile(
    r"\d{4}-\d\d-\d\d[Tt]\d\d:\d\d:\d\d(?:\.\d+)?"
    r"(?:[Zz]|[+-](?:[01]\d|2[0-3]):[0-5]\d)",
    re.ASCII,
)


def reject_constant(_):
    raise ValueError


@dataclass
class Request:
    event: dict
    service: object
    principal: dict

    @property
    def user(self):
        return self.principal["sub"]

    @property
    def ip(self):
        return self.event.get("requestContext", {}).get("http", {}).get("sourceIp")

    @property
    def query(self):
        return self.event.get("queryStringParameters") or {}

    @property
    def id(self):
        value = self.path("id")
        if (
            value in {".", ".."}
            or any(char in value for char in ("/", "\\"))
            or any(ord(char) < 32 or ord(char) == 127 for char in value)
        ):
            raise bad_request("ID must be a single path segment.")
        return value

    def path(self, name):
        return string((self.event.get("pathParameters") or {}).get(name), name, limit=512)

    def body(self, required, optional=(), *, allow_extra=False):
        try:
            body = self.event["body"]
            if self.event.get("isBase64Encoded"):
                if len(body) > 4 * ((MAX_BODY_BYTES + 2) // 3):
                    raise ValueError
                body = base64.b64decode(body, validate=True)
            elif isinstance(body, str):
                body = body.encode("utf-8")
            if not isinstance(body, bytes) or len(body) > MAX_BODY_BYTES:
                raise ValueError
            value = json.loads(
                body.decode("utf-8"), parse_float=Decimal, parse_constant=reject_constant
            )
        except (KeyError, ValueError, TypeError, ArithmeticError, RecursionError):
            raise bad_request("Body must be a JSON object no larger than 64 KiB.") from None
        if not isinstance(value, dict) or not set(required) <= value.keys():
            raise bad_request("JSON body is missing required fields.")
        allowed = set(required) | set(optional)
        if not allow_extra and value.keys() - allowed:
            raise bad_request("JSON body contains unexpected fields.")
        return {field: val for field, val in value.items() if field in allowed}


def string(value, field, *, empty=False, limit=MAX_BODY_BYTES):
    try:
        if isinstance(value, str) and (value or empty) and len(value.encode("utf-8")) <= limit:
            return value
    except UnicodeError:
        pass
    raise bad_request(f"{field} must be a valid string.")


def choice(value, field, choices):
    if not isinstance(value, str) or value not in choices:
        raise bad_request(f"{field} is invalid.")
    return value


def number(value, field, *, positive=False):
    if type(value) not in (int, Decimal):
        raise bad_request(f"{field} must be a finite number.")
    decimal = Decimal(value)
    if decimal.is_zero() and not positive:
        return 0
    if (
        not decimal.is_finite()
        or len(decimal.as_tuple().digits) > 38
        or not -128 <= decimal.adjusted() <= 125
        or decimal.as_tuple().exponent < -128
        or decimal < 0
        or (positive and decimal == 0)
    ):
        raise bad_request(f"{field} is out of range.")
    return value


def integer(value, field, *, minimum, maximum):
    if type(value) in (int, Decimal) and minimum <= value <= maximum:
        result = int(value)
        if result == value:
            return result
    raise bad_request(f"{field} must be an integer in the allowed range.")


def date_time(value, field):
    if isinstance(value, str) and DATE_TIME.fullmatch(value):
        try:
            return datetime.fromisoformat(value.upper()).astimezone(UTC)
        except (ValueError, OverflowError):
            pass
    raise bad_request(f"{field} must be a date-time with a timezone.")
