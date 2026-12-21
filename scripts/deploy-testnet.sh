#!/usr/bin/env bash
set -Eeuo pipefail
umask 077

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

log() { printf '\n[VERIDAQ deploy] %s\n' "$1"; }
fail() { printf '\n[VERIDAQ deploy] ERROR: %s\n' "$1" >&2; exit 1; }

read_env() {
  local key="$1"
  if [[ -z "${!key:-}" && -f .env ]]; then
    local line
    line="$(grep -m1 "^$key=" .env || true)"
    if [[ -n "$line" ]]; then
      printf -v "$key" '%s' "${line#*=}"
      export "$key"
    fi
  fi
}

write_env() {
  local key="$1" value="$2" tmp
  tmp="$(mktemp)"
  if [[ -f .env ]]; then
    grep -v "^$key=" .env > "$tmp" || true
  fi
  printf '%s=%s\n' "$key" "$value" >> "$tmp"
  mv "$tmp" .env
  chmod 600 .env
  printf -v "$key" '%s' "$value"
  export "$key"
}

for key in PLATFORM_ADMIN_SECRET_KEY PLATFORM_ADMIN_PUBLIC_KEY STELLAR_SOURCE_ACCOUNT STELLAR_RPC_URL STELLAR_NETWORK_PASSPHRASE VERIFICATION_KEY_PATH INITIAL_INSTITUTION_ID INITIAL_INSTITUTION_NAME INITIAL_INSTITUTION_ADMIN_WALLET INSTITUTION_REGISTRY_ID CREDENTIAL_REGISTRY_ID ZK_VERIFIER_ID XLM_ASSET_ID VK_HASH CONTRACT_DEPLOYMENT_VERSION; do
  read_env "$key"
done

: "${STELLAR_SOURCE_ACCOUNT:=veridaq-admin}"
: "${STELLAR_RPC_URL:=https://soroban-testnet.stellar.org}"
: "${STELLAR_NETWORK_PASSPHRASE:=Test SDF Network ; September 2015}"
: "${VERIFICATION_KEY_PATH:=circuits/build/verification_key.json}"
: "${INITIAL_INSTITUTION_ID:=}"
: "${INITIAL_INSTITUTION_NAME:=}"
: "${INITIAL_INSTITUTION_ADMIN_WALLET:=}"
export VERIFICATION_KEY_PATH

[[ -n "${PLATFORM_ADMIN_SECRET_KEY:-}" ]] || fail "Set PLATFORM_ADMIN_SECRET_KEY in .env."
[[ -n "${PLATFORM_ADMIN_PUBLIC_KEY:-}" ]] || fail "Set PLATFORM_ADMIN_PUBLIC_KEY in .env."
[[ -f "$VERIFICATION_KEY_PATH" ]] || fail "Verification key not found at $VERIFICATION_KEY_PATH. Run pnpm circuit:setup first."

for tool in cargo rustup stellar node pnpm; do
  command -v "$tool" >/dev/null 2>&1 || fail "Required tool not found: $tool"
done

if ! rustup target list --installed | grep -qx 'wasm32v1-none'; then
  log "Installing Rust target wasm32v1-none."
  rustup target add wasm32v1-none
fi

CLI_ADDRESS="$(stellar keys address "$STELLAR_SOURCE_ACCOUNT" 2>/dev/null | grep -Eo 'G[A-Z2-7]{55}' | tail -n1)"
[[ "$CLI_ADDRESS" == "$PLATFORM_ADMIN_PUBLIC_KEY" ]] || fail "Stellar CLI identity '$STELLAR_SOURCE_ACCOUNT' does not match PLATFORM_ADMIN_PUBLIC_KEY. Generate/import the same account before deploying."

log "Building all three Soroban contracts for wasm32v1-none."
cargo build --manifest-path contracts/Cargo.toml --target wasm32v1-none --release --workspace

WASM_HASH="$(node -e 'const fs=require("node:fs");const c=require("node:crypto").createHash("sha256");for(const f of process.argv.slice(1))c.update(fs.readFileSync(f));process.stdout.write(c.digest("hex"))' \
  contracts/target/wasm32v1-none/release/institution_registry.wasm \
  contracts/target/wasm32v1-none/release/groth16_verifier.wasm \
  contracts/target/wasm32v1-none/release/veridaq_core.wasm)"
VK_HASH="$(node -e 'const fs=require("node:fs");const crypto=require("node:crypto");const v=JSON.parse(fs.readFileSync(process.env.VERIFICATION_KEY_PATH,"utf8"));process.stdout.write(crypto.createHash("sha256").update(JSON.stringify(v)).digest("hex"))')"
DEPLOYMENT_VERSION="veridaq-hardening-${WASM_HASH}-${VK_HASH}"

if [[ "${CONTRACT_DEPLOYMENT_VERSION:-}" != "$DEPLOYMENT_VERSION" ]]; then
  log "Contract WASM or verification key changed; starting a fresh contract set."
  INSTITUTION_REGISTRY_ID=""
  CREDENTIAL_REGISTRY_ID=""
  ZK_VERIFIER_ID=""
  write_env INSTITUTION_REGISTRY_ID ""
  write_env CREDENTIAL_REGISTRY_ID ""
  write_env ZK_VERIFIER_ID ""
  write_env CONTRACT_DEPLOYMENT_VERSION "$DEPLOYMENT_VERSION"
fi

deploy_contract() {
  local wasm="$1"
  [[ -f "$wasm" ]] || fail "Compiled WASM not found: $wasm"
  local output contract_id
  output="$(stellar contract deploy --wasm "$wasm" --source-account "$STELLAR_SOURCE_ACCOUNT" --rpc-url "$STELLAR_RPC_URL" --network-passphrase "$STELLAR_NETWORK_PASSPHRASE")"
  printf '%s\n' "$output" >&2
  contract_id="$(printf '%s\n' "$output" | grep -Eo 'C[A-Z2-7]{55}' | tail -n1 || true)"
  [[ -n "$contract_id" ]] || fail "Could not parse contract ID from deployment output for $wasm."
  printf '%s' "$contract_id"
}

if [[ -z "${INSTITUTION_REGISTRY_ID:-}" ]]; then
  log "Deploying institution registry."
  INSTITUTION_REGISTRY_ID="$(deploy_contract contracts/target/wasm32v1-none/release/institution_registry.wasm)"
  write_env INSTITUTION_REGISTRY_ID "$INSTITUTION_REGISTRY_ID"
fi

if [[ -z "${ZK_VERIFIER_ID:-}" ]]; then
  log "Deploying Groth16 verifier."
  ZK_VERIFIER_ID="$(deploy_contract contracts/target/wasm32v1-none/release/groth16_verifier.wasm)"
  write_env ZK_VERIFIER_ID "$ZK_VERIFIER_ID"
fi

if [[ -z "${CREDENTIAL_REGISTRY_ID:-}" ]]; then
  log "Deploying VERIDAQ core."
  CREDENTIAL_REGISTRY_ID="$(deploy_contract contracts/target/wasm32v1-none/release/veridaq_core.wasm)"
  write_env CREDENTIAL_REGISTRY_ID "$CREDENTIAL_REGISTRY_ID"
fi

if [[ -z "${XLM_ASSET_ID:-}" ]]; then
  log "Resolving the native XLM Stellar Asset Contract for testnet."
  XLM_ASSET_ID="$(stellar contract id asset --asset native --network testnet | grep -Eo 'C[A-Z2-7]{55}' | tail -n1)"
  [[ "$XLM_ASSET_ID" =~ ^C[A-Z2-7]{55}$ ]] || fail "Could not resolve the testnet XLM asset contract ID."
  write_env XLM_ASSET_ID "$XLM_ASSET_ID"
fi

export INSTITUTION_REGISTRY_ID ZK_VERIFIER_ID CREDENTIAL_REGISTRY_ID
export REVOCATION_REGISTRY_ID="$CREDENTIAL_REGISTRY_ID"
export XLM_ASSET_ID STELLAR_SOURCE_ACCOUNT STELLAR_RPC_URL STELLAR_NETWORK_PASSPHRASE
export VERIFICATION_KEY_PATH PLATFORM_ADMIN_SECRET_KEY PLATFORM_ADMIN_PUBLIC_KEY
export INITIAL_INSTITUTION_ID INITIAL_INSTITUTION_NAME INITIAL_INSTITUTION_ADMIN_WALLET

log "Initializing contracts and registering the verification key generated from the local circuit."
pnpm exec tsx scripts/initialize-testnet.ts

write_env REVOCATION_REGISTRY_ID "$REVOCATION_REGISTRY_ID"
write_env VK_HASH "$VK_HASH"
write_env PLATFORM_ADMIN_PUBLIC_KEY "$PLATFORM_ADMIN_PUBLIC_KEY"

log "Deployment complete. Contract IDs have been written to .env."
printf 'INSTITUTION_REGISTRY_ID=%s\n' "$INSTITUTION_REGISTRY_ID"
printf 'CREDENTIAL_REGISTRY_ID=%s\n' "$CREDENTIAL_REGISTRY_ID"
printf 'REVOCATION_REGISTRY_ID=%s\n' "$REVOCATION_REGISTRY_ID"
printf 'ZK_VERIFIER_ID=%s\n' "$ZK_VERIFIER_ID"
printf 'XLM_ASSET_ID=%s\n' "$XLM_ASSET_ID"
printf 'VK_HASH=%s\n' "$VK_HASH"
printf 'CONTRACT_DEPLOYMENT_VERSION=%s\n' "$CONTRACT_DEPLOYMENT_VERSION"
log "The initial institution is registered when INITIAL_INSTITUTION_ID is set. Add remaining institutions through the registry."
