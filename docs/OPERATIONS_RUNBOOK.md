# VERIDAQ Operations Runbook

This runbook covers local development, a real Stellar testnet deployment, and the checks required before submitting the project to Stellar Hacks.

## 1. Local development

### Requirements

- Node.js 22
- pnpm 9
- Docker Engine and Docker Compose v2.20 or newer
- Bash (Linux, macOS, WSL or Git Bash on Windows)

### Start the application

From the repository root:

```bash
bash start.sh
```

The script creates a local `.env` when one does not exist, generates local-only secrets, starts PostgreSQL and Redis, applies the Prisma schema, seeds demo accounts, synchronises seeded claim types with the selected mock mode, and starts the backend and frontend.

The default one-command setup uses `USE_MOCK_BLOCKCHAIN=true`. Automated claim definitions are changed to manual review in this mode. It is a UI and workflow demo only: it does not generate Groth16 proofs or submit Stellar transactions.

Stop the local database services with:

```bash
docker compose down
```

Do not use the seeded accounts, local encryption key or mock mode in production.

## 2. Prepare a real testnet deployment

1. Copy `.env.example` to `.env` if you have not already.
2. Create or import a funded Stellar testnet account using the Stellar CLI.
3. Set `PLATFORM_ADMIN_SECRET_KEY`, `PLATFORM_ADMIN_PUBLIC_KEY` and `STELLAR_SOURCE_ACCOUNT` to the same account. The deployment script checks that the CLI identity and public key match.
4. Set `STELLAR_RPC_URL` and `STELLAR_NETWORK_PASSPHRASE` for Stellar testnet.
5. Set `USE_MOCK_BLOCKCHAIN=false`.
6. Keep `VERIFICATION_KEY_PATH=circuits/build/verification_key.json`, unless you deliberately use another generated verification key.

Never commit `.env`, expose the admin secret in logs, or send it in a chat.

## 3. Compile the circuit and create the test verification key

From the repository root:

```bash
pnpm install --frozen-lockfile
pnpm circuit:compile
pnpm circuit:setup
pnpm circuit:test
```

Install Circom 2.0.8 or newer and make sure either `circom --version` or `circom2 --version` works in your shell. On a system without the native compiler, the CI-compatible WASM build can be installed with `npm install --global circom2@0.2.23`. The setup script downloads the configured powers-of-tau file, checks its SHA-256 checksum, verifies it with SnarkJS, creates a Groth16 proving key with a local contribution, and exports the verification key.

The current ceremony setup is suitable for development and testnet demonstration. It is not a production multi-party trusted setup. Keep the generated proving key and verification key together and do not replace one without regenerating the other.

## 4. Deploy and initialise Soroban contracts

Run:

```bash
pnpm deploy:testnet
```

The script builds the three Rust contracts for `wasm32v1-none`, deploys the institution registry, Groth16 verifier and VERIDAQ core, registers the generated verification key, initialises the core with the contract addresses and XLM asset, and registers the optional initial institution from `INITIAL_INSTITUTION_*`.

Contract IDs and the verification-key hash are written to the local `.env`. The deployment marker is derived from the compiled WASM and verification-key hashes. Re-running the script with the same artifacts reuses the existing contracts and safely retries initialisation; changing the contract WASM or verification key creates a new contract set.

The script does not migrate data from previous contract IDs. If you change contract code or the circuit, deploy a new set and update the database and application environment before using it.

## 5. Prepare the backend for testnet

With `USE_MOCK_BLOCKCHAIN=false` and the deployed contract IDs in `.env`, run:

```bash
pnpm db:generate
pnpm db:push
pnpm db:seed
pnpm db:sync-claim-mode
```

The seed data is demonstration data. The first five claim types are configured for automatic proof verification in real-chain mode; course-specific claim code 6 remains manual-review only.

Start the local services:

```bash
pnpm dev
```

The backend must have a reachable PostgreSQL database, Redis, the deployed contract IDs, the matching verification-key hash and the encryption/JWT secrets. A successful frontend deployment alone does not provide these services.

## 6. Verify the testnet flow

Use a fresh testnet database and verify each step with real transaction references:

1. Confirm the initial institution is present in the Soroban institution registry.
2. Issue a small sample batch.
3. Confirm the batch is registered in Soroban. Uploads are split into transactions of up to 25 credentials; the batch page lists all transaction hashes.
4. Submit an automatic claim with a supported claim code and valid threshold.
5. Confirm the backend generates a Groth16 proof and the core contract verifies it against the stored commitment, institution, nullifier, claim and threshold.
6. Repeat with an unsatisfied claim and confirm it is rejected.
7. Revoke a credential and confirm a later verification is rejected.
8. Temporarily make the RPC unavailable and confirm the API returns an unavailable/error response, never a successful verification.
9. Check the XLM fee and institution balance flows with funded testnet accounts.

The supported automatic claims are: graduation-year range, minimum Lower Second classification, minimum Upper Second classification, First Class classification and minimum CGPA. Claim code 6 is manual review. The circuit does not prove institution accreditation or cumulative credits.

## 7. Vercel frontend deployment

The frontend project is configured to build from the repository's `frontend` directory. Its build command now runs Prisma generation, repository type-checking, linting and the frontend production build.

Set `NEXT_PUBLIC_BACKEND_URL` in the Vercel project's Preview and Production environments to the deployed backend's HTTPS URL. Do not point a public deployment at `localhost`. Configure any other public frontend variables required by the environment, then redeploy.

The current preview is protected by Vercel team authentication. It is a preview deployment, not a production-domain cutover. The backend, database, Redis and contract environment still need to be deployed and configured separately.

## 8. Keep Soroban storage alive

Soroban persistent entries expire unless their TTL is extended. The contracts extend active records on access and expose permissionless batch maintenance methods. A daily GitHub Actions workflow is included at `.github/workflows/ttl-maintenance.yml`.

After enabling GitHub Actions on the fork, add these repository secrets:

- `DATABASE_URL`
- `PLATFORM_ADMIN_SECRET_KEY`
- `CREDENTIAL_REGISTRY_ID`
- `INSTITUTION_REGISTRY_ID`
- `ZK_VERIFIER_ID`
- `VK_HASH`
- `STELLAR_RPC_URL`
- `STELLAR_NETWORK_PASSPHRASE`

Run **Soroban Storage TTL Maintenance** manually once to verify the secrets and network configuration. The scheduled workflow runs daily after it is available on the default branch. If it is disabled or misconfigured, long-idle records can expire.

## 9. Checks before the upstream PR

Do not open or merge the upstream PR until all of these checks are complete:

- [ ] GitHub Actions is enabled on the fork and the CI workflow passes.
- [ ] Backend tests pass against a seeded PostgreSQL database and Redis.
- [ ] Rust contract tests, Clippy and WASM builds pass.
- [ ] Circuit compilation, Groth16 setup and proof verification pass.
- [ ] Real testnet issuance, verification, failed-claim and revocation flows pass.
- [ ] The RPC outage path fails closed.
- [ ] Batch uploads spanning multiple transactions retain all transaction hashes and can be retried safely.
- [ ] The TTL maintenance workflow succeeds.
- [ ] The Vercel frontend is connected to a deployed backend and tested through institution, employer and admin roles.
- [ ] README and deployment documentation match the deployed contract IDs and current claim coverage.

When these checks pass, open a PR from `trinnode/veridaqHQ:codings/full-orbit-hardening` to `official-veridaq/veridaqHQ:main`. Do not push directly to the upstream `main` branch.
