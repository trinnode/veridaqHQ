#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT/circuits"

command -v curl >/dev/null 2>&1 || { echo "curl is required." >&2; exit 1; }
command -v openssl >/dev/null 2>&1 || { echo "OpenSSL is required." >&2; exit 1; }
[[ -f build/credential.r1cs ]] || bash compile.sh

PTAU_FILE="${PTAU_FILE:-build/powersOfTau28_hez_final_14.ptau}"
PTAU_URL="${PTAU_URL:-https://storage.googleapis.com/zkevm/ptau/powersOfTau28_hez_final_14.ptau}"
PTAU_SHA256="${PTAU_SHA256:-489be9e5ac65d524f7b1685baac8a183c6e77924fdb73d2b8105e335f277895d}"

if [[ ! -f "$PTAU_FILE" ]]; then
  mkdir -p "$(dirname "$PTAU_FILE")"
  echo "Downloading the public Hermez powers-of-tau phase-2 file..."
  curl --fail --location --retry 3 --output "$PTAU_FILE" "$PTAU_URL"
fi

echo "Checking the pinned powers-of-tau SHA-256 checksum..."
ACTUAL_PTAU_SHA256="$(node -e 'const fs=require("node:fs");const crypto=require("node:crypto");const h=crypto.createHash("sha256");fs.createReadStream(process.argv[1]).on("data",d=>h.update(d)).on("end",()=>process.stdout.write(h.digest("hex")))' "$PTAU_FILE")"
if [[ "$ACTUAL_PTAU_SHA256" != "$PTAU_SHA256" ]]; then
  rm -f "$PTAU_FILE"
  echo "Powers-of-tau checksum mismatch. Expected $PTAU_SHA256, got $ACTUAL_PTAU_SHA256." >&2
  exit 1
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
