#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/circuits"

command -v curl >/dev/null 2>&1 || { echo "curl is required." >&2; exit 1; }
command -v openssl >/dev/null 2>&1 || { echo "OpenSSL is required." >&2; exit 1; }
[[ -f build/credential.r1cs ]] || bash compile.sh

PTAU_FILE="${PTAU_FILE:-build/powersOfTau28_hez_final_14.ptau}"
PTAU_URL="${PTAU_URL:-https://storage.googleapis.com/zkevm/ptau/powersOfTau28_hez_final_14.ptau}"

if [[ ! -f "$PTAU_FILE" ]]; then
  mkdir -p "$(dirname "$PTAU_FILE")"
  echo "Downloading the public Hermez powers-of-tau phase-2 file..."
  curl --fail --location --retry 3 --output "$PTAU_FILE" "$PTAU_URL"
fi

echo "Verifying the powers-of-tau file..."
pnpm exec snarkjs powersoftau verify "$PTAU_FILE"

echo "Creating the Groth16 proving key..."
pnpm exec snarkjs groth16 setup \
  build/credential.r1cs \
  "$PTAU_FILE" \
  build/credential_0000.zkey

echo "Contributing fresh local entropy to the testnet proving key..."
pnpm exec snarkjs zkey contribute \
  build/credential_0000.zkey \
  build/credential_final.zkey \
  --name="VERIDAQ local testnet setup" \
  -e="$(openssl rand -hex 32)"

echo "Exporting the verification key..."
pnpm exec snarkjs zkey export verificationkey \
  build/credential_final.zkey \
  build/verification_key.json

echo "Circuit setup complete:"
echo "  build/credential_final.zkey"
echo "  build/credential_js/credential.wasm"
echo "  build/verification_key.json"
echo
echo "This single-operator setup is for development/testnet only. Production requires a reviewed multi-party trusted setup."
