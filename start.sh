#!/usr/bin/env bash
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT"

log() { printf '\n[VERIDAQ] %s\n' "$1"; }
fail() { printf '\n[VERIDAQ] ERROR: %s\n' "$1" >&2; exit 1; }

command -v node >/dev/null 2>&1 || fail "Node.js 22 or newer is required."
command -v pnpm >/dev/null 2>&1 || fail "pnpm 9 or newer is required. Install it with: corepack enable && corepack prepare pnpm@9.15.0 --activate"
command -v docker >/dev/null 2>&1 || fail "Docker is required for local PostgreSQL and Redis."
command -v openssl >/dev/null 2>&1 || fail "OpenSSL is required to generate local development secrets."
docker compose version >/dev/null 2>&1 || fail "Docker Compose v2 is required."
node -e 'const major=Number(process.versions.node.split(".")[0]); if(major<22) process.exit(1)' || fail "Node.js 22 or newer is required."

if [[ ! -f .env ]]; then
  log "Creating .env from .env.example (local mock-chain mode)."
  cp .env.example .env
  sed -i 's/^USE_MOCK_BLOCKCHAIN=.*/USE_MOCK_BLOCKCHAIN=true/' .env
fi

replace_placeholder() {
  local key="$1" value="$2" marker="$3"
  if grep -qE "^$key=$marker" .env; then
    sed -i "s|^$key=.*|$key=$value|" .env
  fi
}

replace_placeholder JWT_SECRET "$(openssl rand -base64 48 | tr -d '\n')" "replace_this"
replace_placeholder REFRESH_SECRET "$(openssl rand -base64 48 | tr -d '\n')" "replace_this"
replace_placeholder ENCRYPTION_KEY "$(openssl rand -hex 32)" "replace_with"

log "Installing workspace dependencies."
pnpm install --frozen-lockfile

log "Starting PostgreSQL and Redis."
docker compose up -d --wait

log "Generating Prisma client and applying the local schema."
pnpm db:generate
pnpm db:push

log "Creating local demo accounts and sample configuration."
pnpm db:seed

log "Starting the backend and frontend."
log "Frontend: http://localhost:3000"
log "Institution portal: http://localhost:3000/institution/login"
log "Employer portal: http://localhost:3000/employer/login"
log "Admin portal: http://localhost:3000/admin/login"
log "Backend API: http://localhost:4000"
log "Swagger docs: http://localhost:4000/docs"
log "This is local mock mode. It does not submit real Stellar transactions."

exec pnpm dev
