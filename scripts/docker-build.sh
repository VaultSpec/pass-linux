#!/usr/bin/env bash
# Builds the .deb, .rpm and AppImage in Docker, for this machine's architecture (arm64 on Apple silicon).
# Output: src-tauri/target/linux-bundle/{deb,rpm,appimage}/
set -euo pipefail
cd "$(dirname "$0")/.."
docker build -t vaultspec-pass-linux-build -f scripts/linux.Dockerfile scripts
# node_modules and target stay in Docker volumes, apart from the host's (which are for the host's OS).
docker run --rm \
  -v "$PWD":/src \
  -v vaultspec-pass-linux-node_modules:/src/node_modules \
  -v vaultspec-pass-linux-target:/src/src-tauri/target-linux \
  -e CARGO_TARGET_DIR=/src/src-tauri/target-linux \
  vaultspec-pass-linux-build \
  bash -c 'npm ci --no-fund --no-audit && npx tauri build "$@" && rm -rf src-tauri/target/linux-bundle && mkdir -p src-tauri/target/linux-bundle && cp -r src-tauri/target-linux/release/bundle/. src-tauri/target/linux-bundle/' -- "$@"
echo "Packages: src-tauri/target/linux-bundle/"
