class ApiError(Exception):
    def __init__(self, status, code, message):
        super().__init__(message)
        self.status = status
        self.code = code

    def body(self):
        return {"v": 1, "ok": False, "error": {"code": self.code, "message": str(self)}}


def bad_request(message):
    return ApiError(400, "invalid_request", message)


def unauthorized():
    return ApiError(401, "unauthorized", "Credentials are invalid, expired, or revoked.")


def not_found():
    return ApiError(404, "not_found", "Resource does not exist.")
