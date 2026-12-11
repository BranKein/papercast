#!/usr/bin/env bash
set -euo pipefail

backend_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd -- "$backend_dir"

mkdir -p dist
build_dir="$(mktemp -d "$backend_dir/dist/.package.XXXXXXXX")"
trap 'rm -rf -- "$build_dir"' EXIT
staging="$build_dir/staging"
archive="$build_dir/papercast-backend.zip"

# Graviton costs less per GB-second and the locked dependencies have aarch64 wheels.
uv export --frozen --no-dev --no-emit-project |
    uv pip install --target "$staging" --python-platform aarch64-manylinux2014 \
        --python-version 3.12 --only-binary=:all: --require-hashes --no-deps --link-mode copy -r -
cp -R src/papercast_backend "$staging/"
find "$staging" -type d -name __pycache__ -prune -exec rm -rf {} +
find "$staging" -type f -path '*.dist-info/RECORD' -delete

(
    cd -- "$staging"
    export LC_ALL=C TZ=UTC
    unset ZIPOPT
    find . -type f -exec chmod 0644 {} + -exec touch -t 200001010000 {} +
    find . -type f -print | sort | zip -X -r -D -q "$archive" -@
)
mv -f -- "$archive" dist/papercast-backend.zip

size="$(wc -c < dist/papercast-backend.zip)"
printf 'dist/papercast-backend.zip (%d bytes)\n' "$size"
shasum -a 256 dist/papercast-backend.zip
