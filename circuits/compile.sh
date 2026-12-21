#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/circuits"

command -v circom >/dev/null 2>&1 || {
  echo "Circom 2 is required. Install Circom 2.0.8 or newer and retry." >&2
  exit 1
}

mkdir -p build
circom credential.circom --r1cs --wasm --sym -o build

echo "Circuit compiled:"
echo "  build/credential.r1cs"
echo "  build/credential_js/credential.wasm"
