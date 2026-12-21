#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/circuits"

CIRCOM_BIN="$(command -v circom || command -v circom2 || true)"
if [[ -z "$CIRCOM_BIN" ]]; then
  echo "Circom 2 is required. Install Circom 2.0.8 or newer (the circom or circom2 command) and retry." >&2
  exit 1
fi

mkdir -p build
"$CIRCOM_BIN" credential.circom --r1cs --wasm --sym -o build

echo "Circuit compiled:"
echo "  build/credential.r1cs"
echo "  build/credential_js/credential.wasm"
