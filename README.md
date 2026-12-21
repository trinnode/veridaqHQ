<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="frontend/public/logo-white.png">
    <source media="(prefers-color-scheme: light)" srcset="frontend/public/logo-black.png">
    <img alt="VERIDAQ" src="frontend/public/logo-black.png" width="180" style="max-width: 100%;">
  </picture>

  <h1 align="center" style="margin-top: 16px; margin-bottom: 4px; font-size: 2.5em; font-weight: 700; letter-spacing: -0.02em;">VERIDAQ</h1>

  <p align="center" style="font-size: 1.15em; color: #586069; max-width: 600px; margin: 8px auto 20px;">
    Privacy-Preserving Academic Credential Verification on Stellar Soroban
  </p>

  <p align="center">
    <a href="https://github.com/official-veridaq/veridaqHQ/blob/main/LICENSE">
      <img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="License">
    </a>
    <a href="https://www.typescriptlang.org/">
      <img src="https://img.shields.io/badge/language-TypeScript-blue" alt="TypeScript">
    </a>
    <a href="https://nextjs.org/">
      <img src="https://img.shields.io/badge/frontend-Next.js%2015-black" alt="Next.js 15">
    </a>
    <a href="https://fastify.dev/">
      <img src="https://img.shields.io/badge/backend-Fastify%205-ffffff" alt="Fastify 5">
    </a>
    <a href="https://soroban.stellar.org/">
      <img src="https://img.shields.io/badge/blockchain-Soroban-9cf" alt="Soroban">
    </a>
    <a href="https://docs.circom.io/">
      <img src="https://img.shields.io/badge/zkp-Circom%202-ff69b4" alt="Circom 2">
    </a>
  </p>

  <br>

  <p align="center" style="font-size: 1.05em; max-width: 720px; margin: 0 auto; line-height: 1.6;">
    <strong>VERIDAQ</strong> enables academic institutions to issue verifiable credentials and<br>
    employers to verify them — all without exposing any student personal data.<br>
    Built on <strong>Stellar Soroban</strong> with <strong>Groth16 Zero-Knowledge Proofs</strong>.
  </p>
</div>

<br>

---

## Table of Contents

- [Overview](#overview)
- [Architecture](#architecture)
- [How It Works](#how-it-works)
- [Repository Layout](#repository-layout)
- [Tech Stack](#tech-stack)
- [Getting Started](#getting-started)
  - [Prerequisites](#prerequisites)
  - [Environment Setup](#environment-setup)
  - [Database Setup](#database-setup)
  - [Smart Contract Setup](#smart-contract-setup)
  - [Circuit Setup](#circuit-setup)
- [Running the Application](#running-the-application)
  - [Start the Backend](#start-the-backend)
  - [Start the Frontend](#start-the-frontend)
  - [Default Login Credentials](#default-login-credentials)
- [Testing](#testing)
- [Deployment](#deployment)
- [License](#license)

---

## Overview

VERIDAQ solves a fundamental problem in credential verification: how can an employer verify an applicant's academic claims without the applicant surrendering their personal data and without the institution manually responding to every verification request?

The answer is Zero-Knowledge Proofs. Institutions register cryptographic commitments on Stellar. When an employer needs to verify a claim, the backend generates a Groth16 proof that the credential meets a supported criterion without sending the student's raw academic values to the employer or storing them in the proof. The core contract checks the proof signals against the stored credential and revocation state before asking the verifier to check the pairing.

**Privacy boundary:** the backend currently decrypts the credential to generate the proof. This protects the student record from employers and public on-chain disclosure, but it does not provide end-to-end confidentiality from the VERIDAQ platform operator or a compromised backend.

**Relayer and fee boundary:** the current backend submits verification requests using the platform admin account as the Soroban caller. The employer wallet address is used for attribution and credit tracking, but the employer does not sign the on-chain request in this backend flow. Once free credits are exhausted, the platform relayer account is the on-chain fee payer. Do not describe this as direct employer-paid XLM until an employer-signed transaction or an explicit off-chain billing flow is implemented.

---

## Architecture

The platform consists of four main components:

**Smart Contracts (Soroban)**
Three Rust contracts work together: the institution registry stores institution identities and wallet authority; the VERIDAQ core registry stores credential commitments, revocations, verification requests and fee accounting; and the Groth16 verifier stores the verification key and checks proofs with four public signals: commitment, nullifier, claim type and threshold. The core contract binds those public signals to the stored credential before it invokes the verifier.

**Zero-Knowledge Circuit (Circom)**
A Circom 2 circuit that supports five automatic claim codes: graduation-year range, minimum Lower Second classification, minimum Upper Second classification, First Class classification, and minimum CGPA. Course-specific claim code 6 is manual-review only and has no automatic circuit predicate. The circuit does not currently prove institution accreditation or cumulative credits. The circuit uses Poseidon hashing and produces Groth16 proofs via SnarkJS.

**Backend (Fastify)**
A Node.js API built with Fastify 5 that orchestrates the entire verification flow. It handles institution and employer management, batch credential uploads, proof generation, on-chain verification, and billing. Uses Prisma ORM with PostgreSQL and BullMQ for background job processing.

**Frontend (Next.js)**
Three separate portals for institutions, employers, and platform administrators. Built with Next.js 15 App Router, Tailwind CSS, and shadcn/ui. Features include batch upload for institutions, one-click verification for employers, and platform management for admins.

---

## Current Claim Coverage

The claim labels shown by the application must not be interpreted as broader proofs than the circuit implements. The circuit does not prove degree completion from a graduation year alone, institution accreditation or accumulated credits. Course-specific claim code 6 is routed to manual institution review and is rejected by the automatic on-chain verification entrypoint. These limitations distinguish implemented cryptographic guarantees from planned functionality.

---

## How It Works

### Credential Issuance

1. Institution admin uploads an XLSX file containing student credentials (name, matriculation number, CGPA, degree class, graduation year, course of study)
2. Backend processes each row through a BullMQ worker
3. Each credential is encrypted with AES-256-GCM using the institution's secret key
4. A Poseidon hash commitment (matricHash, secret, nullifier) is computed and stored on Stellar
5. The encrypted credential is stored in PostgreSQL
6. The plaintext data is immediately discarded from memory

### Credential Verification

1. Employer submits a verification request (institution, matriculation number, claim type, threshold value)
2. Backend looks up the credential by matriculation number
3. Decrypts the credential data using the institution's stored secret key
4. Generates a Groth16 proof via SnarkJS fullProve using the circuit
5. Checks that the Groth16 public signals match the credential and requested claim
6. Submits the proof through the Soroban core registry, which checks the stored credential, institution, revocation state and verifier result
7. Stores the result, transaction hash and completion status for the employer

---

## Repository Layout

```text
veridaqHQ/
  contracts/            Soroban Rust workspace
  circuits/             Circom 2 circuit and proving scripts
  backend/              Fastify API, Prisma schema and tests
  frontend/             Next.js App Router
  extension/            Chrome extension
  scripts/              Testnet deployment and initialization
  docker-compose.yml
  package.json
  start.sh
```

---

## Tech Stack---

## Tech Stack

| Layer                | Technology              |
| -------------------- | ----------------------- |
| Blockchain           | Stellar Soroban Testnet |
| Smart Contract       | Rust, Soroban SDK       |
| Zero-Knowledge Proof | Circom 2, SnarkJS       |
| Commitment Hash      | Poseidon (circomlib)    |
| Backend              | Fastify 5, TypeScript   |
| ORM                  | Prisma 6                |
| Database             | PostgreSQL 16           |
| Queue                | Redis, BullMQ           |
| Blockchain Client    | @stellar/stellar-sdk    |
| Frontend             | Next.js 15, React 19    |
| Styling              | Tailwind CSS, shadcn/ui |
| Package Manager      | pnpm                    |
| Infrastructure       | Docker Compose          |

---

## Getting Started

For local startup, testnet deployment, storage maintenance and the release checklist, see the [Operations Runbook](docs/OPERATIONS_RUNBOOK.md).

### Prerequisites

| Tool           | Version       | Purpose                              |
| -------------- | ------------- | ------------------------------------ |
| Node.js        | 22+           | Runtime                              |
| pnpm           | 9+            | Package manager                      |
| Docker Desktop | Latest        | PostgreSQL 16 + Redis 7              |
| Rust + wasm32  | Latest stable | Soroban contract compilation         |
| stellar CLI    | Latest        | Contract deployment & invocation     |
| Circom 2       | 2.0.8+        | ZKP circuit compilation (optimistic) |
| Freighter      | Latest        | Stellar wallet browser extension     |

### Quick Start (Local Development — One Command)

Requirements: Node.js 22+, pnpm 9+, Docker Engine/Desktop with Docker Compose v2.

```bash
git clone https://github.com/official-veridaq/veridaqHQ.git
cd veridaqHQ
bash start.sh
```

The script creates a local `.env` if needed, generates local-only secrets, starts PostgreSQL and Redis, installs dependencies, generates Prisma, applies the schema, seeds demo accounts, and starts both the backend and frontend. It does not overwrite an existing `.env`.

**Important:** the one-command path uses `USE_MOCK_BLOCKCHAIN=true`. It starts only PostgreSQL and Redis, then runs the backend and frontend locally. It does not create Stellar transactions. Seeded automated claim types are set to manual review in mock mode, so the demo does not falsely report a cryptographic proof as verified. To test real Groth16 proofs and Soroban transactions, follow the circuit and testnet deployment steps below.

To start the services manually instead, use the commands below:

### Full Setup (Real Stellar Testnet — With On-Chain Transactions)

#### Step 1 — Clone & Install

```bash
git clone https://github.com/official-veridaq/veridaqHQ.git
cd veridaqHQ
pnpm install
```

#### Step 2 — Start Infrastructure

```bash
docker compose up -d
docker compose ps          # Both postgres + redis should show "healthy"
```

#### Step 3 — Configure Environment

```bash
cp .env.example .env
```

Set the required application secrets and the testnet signer in `.env`:

| Variable | Value |
| --- | --- |
| `JWT_SECRET` | `openssl rand -base64 64` |
| `REFRESH_SECRET` | `openssl rand -base64 64` |
| `ENCRYPTION_KEY` | `openssl rand -hex 32` |
| `USE_MOCK_BLOCKCHAIN` | `false` |
| `PLATFORM_ADMIN_SECRET_KEY` | Testnet Stellar secret key |
| `PLATFORM_ADMIN_PUBLIC_KEY` | Matching public key |
| `STELLAR_SOURCE_ACCOUNT` | Stellar CLI identity name, default `veridaq-admin` |

Create a funded testnet identity:

```bash
stellar keys generate veridaq-admin --network testnet --fund
stellar keys address veridaq-admin
stellar keys secret veridaq-admin
```

Copy the secret and public key into `.env`. The deploy script checks that the CLI identity and the configured secret belong to the same account. Keep the secret key out of Git and chat.

#### Step 4 — Run Database Migrations

```bash
pnpm db:migrate
pnpm db:seed
```

The seed script creates three test accounts and prints confirmation lines.

#### Step 5 — Compile the Circuit

The proving and verification artifacts are generated locally and are not committed:

```bash
pnpm circuit:compile
pnpm circuit:setup
```

The setup creates the proving key, witness generator and `circuits/build/verification_key.json`. The deployment script requires the verification key and registers that exact key on-chain. The current circuit must expose exactly four public signals.

#### Step 6 — Deploy Fresh Soroban Contracts

**Do not reuse the contract IDs from older README versions.** The hardening branch changes the core contract interface and storage behaviour. The old IDs and the old placeholder verification-key hash do not represent this source.

After creating the testnet identity and generating the circuit artifacts, run:

```bash
pnpm deploy:testnet
```

The script:

1. Builds the three Rust contracts for `wasm32v1-none`.
2. Deploys the institution registry, Groth16 verifier and VERIDAQ core.
3. Resolves the testnet native XLM Stellar Asset Contract.
4. Initializes all three contracts with the configured administrator.
5. Registers the actual Groth16 verification key from `VERIFICATION_KEY_PATH`.
6. Writes the new contract IDs and matching `VK_HASH` into `.env`.

The script deploys new contracts; it does not migrate state from the previous contract IDs. If the optional `INITIAL_INSTITUTION_*` values are set, it also registers that initial institution. Add any other institutions through the registry and synchronise their on-chain IDs and admin wallets with the corresponding database records before testing batch issuance. Keep the deployment output and transaction hashes as evidence.

The core contract ID is used for both `CREDENTIAL_REGISTRY_ID` and `REVOCATION_REGISTRY_ID`.

### Soroban Storage TTL Maintenance

Soroban persistent entries expire unless their TTL is extended. Contract reads and writes extend active entries, but long-idle credentials, institutions, employer credit records and verification keys also need a periodic refresh. The repository includes a permissionless batch refresh entrypoint and a daily GitHub Actions workflow.

Before enabling the workflow, add these GitHub Actions repository secrets:

- `DATABASE_URL`
- `PLATFORM_ADMIN_SECRET_KEY`
- `CREDENTIAL_REGISTRY_ID`
- `INSTITUTION_REGISTRY_ID`
- `ZK_VERIFIER_ID`
- `VK_HASH`
- `STELLAR_RPC_URL`
- `STELLAR_NETWORK_PASSPHRASE`

Enable GitHub Actions on the fork, then run **Soroban Storage TTL Maintenance** manually once. After the branch is merged, the scheduled workflow refreshes the on-chain records daily. If the workflow is disabled or its secrets are missing, long-idle persistent entries can expire; do not treat the deployment as production-ready without this maintenance.

---

## Running the Application---

## Running the Application

### Start the Backend

```bash
pnpm dev:backend
```

The backend starts on port 4000 by default.  
Swagger UI (all routes documented): http://localhost:4000/docs

### Start the Frontend

```bash
pnpm dev:frontend
```

The frontend starts on port 3000. Three portals available:

| Portal      | URL                                     |
| ----------- | --------------------------------------- |
| Institution | http://localhost:3000/institution/login |
| Employer    | http://localhost:3000/employer/login    |
| Admin       | http://localhost:3000/admin/login       |

### Default Login Credentials

These are development seed accounts for a local or isolated test database only. The seed script refuses to create them in production unless `ALLOW_DEMO_SEED=true` is explicitly set. Never reuse these passwords for a live deployment.

| Portal | Email | Password |
| --- | --- | --- |
| Institution | futminna@veridaq.xyz | Inst@2026! |
| Employer | firstbank@veridaq.xyz | Emp@2026! |
| Admin | admin@veridaq.xyz | Admin@2026! |

### Testing the Batch Upload Flow (Real On-Chain)

1. Login as **institution** (`futminna@veridaq.xyz` / `Inst@2026!`)
2. Go to **Batches** → **Upload**
3. Download the template, fill in student rows, upload
4. The worker validates each row, creates credential commitments and registers records through the Soroban core contract.
5. Large uploads are split into transactions of up to 25 credentials. The batch page lists every transaction hash.
6. Open each transaction on [Stellar Expert Testnet](https://stellar.expert/explorer/testnet).

### Testing the Verification Flow

1. Login as **employer** (`firstbank@veridaq.xyz` / `Emp@2026!`)
2. Go to **Verify** — submit institution, matric number, claim type and threshold
3. The backend checks revocation status, generates a Groth16 proof and submits it through the Soroban core contract.
4. The core binds the public signals to the stored commitment, institution, claim and threshold, checks revocation and calls the Groth16 verifier.
5. Result shows **VERIFIED** or **CLAIM_NOT_SATISFIED**. RPC failures are reported as unavailable, never as successful verification.
6. Click **Download PDF report** to get the verification certificate.

### Testing the Credits Purchase Flow

1. Login as **employer**
2. Click **Buy Credits** on the dashboard
3. Select a credit pack
4. Connect Freighter wallet (or use the fiat/card option)
5. Credits are applied immediately after payment is recorded

---

## Testing

```bash
pnpm lint           # ESLint — checks all TypeScript/TSX files
pnpm typecheck      # TypeScript checks — both backend + frontend tsconfig
pnpm test:backend   # Backend unit and integration tests
pnpm test:contracts # Rust Soroban contract tests
pnpm build:backend  # Production backend build (tsc)
pnpm build:frontend # Production frontend build (next build)
```

---

## Deployment

1. Deploy the Soroban contract to Stellar testnet or mainnet
2. Build and deploy the backend to your hosting provider
3. Build and deploy the frontend to Vercel or your hosting provider
4. Update .env with production values
5. Run database migrations on the production database

---

---

## Troubleshooting

### "Port 4000 already in use"

```bash
fuser -k 4000/tcp
pnpm dev:backend
```

### Backend crashes with "ENOENT: no such file or directory"

The backend resolves paths relative to the source file location. If you moved files or are running from a different directory, ensure these exist:

- `backend/src/assets/fonts/Orbitron-Variable.ttf`
- `frontend/public/logo-white.png`
- `frontend/public/logo-black.png`
- `/usr/share/fonts/truetype/msttcorefonts/CAMBRIA.TTC` (install `msttcorefonts` if missing)

### "Soroban simulation error" / on-chain call fails

1. Check that all contract IDs in `.env` match deployed contracts
2. Ensure the admin keypair (`PLATFORM_ADMIN_SECRET_KEY`) owns the contracts or has permissions
3. Verify the account has enough testnet XLM:
   ```bash
   curl "https://horizon-testnet.stellar.org/accounts/$PLATFORM_ADMIN_PUBLIC_KEY"
   ```
4. Re-register the test institution on-chain if using a new admin key:
   ```bash
   stellar contract invoke --id $INST_REG --source veridaq-admin --network testnet -- \
     register --caller $ADMIN --id $INST_ID \
     --name "Federal University of Technology Minna" --admin_wallet $ADMIN
   ```

### "Transaction Failed" when buying credits

The frontend sends XLM amounts like `"0.01"` which caused a `BigInt` parse error in earlier versions. Ensure you're running the latest code from this branch.

### "Batch validation fails — GraduationYear error"

The XLSX template expects 6 columns in this order:

1. MatricNumber
2. StudentName
3. CGPA
4. Classification
5. CourseName
6. GraduationYear

Download the template from the institution Batches page for the correct format.

### Docker not working / Docker Hub unreachable

Docker is only needed for PostgreSQL and Redis. If Docker is unavailable:

```bash
# Use local Postgres + Redis instead
# Install postgresql and redis-server on your system, then:
createdb veridaq
redis-server &

# Update .env:
# DATABASE_URL=postgresql://localhost:5432/veridaq
# REDIS_URL=redis://localhost:6379
```

The backend and frontend run natively with `pnpm dev:backend` / `pnpm dev:frontend`.

---

## License

MIT
