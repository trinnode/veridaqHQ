import { PrismaClient } from "@prisma/client"
import { Keypair, Networks, contract } from "@stellar/stellar-sdk"

type Tx = { signAndSend: () => Promise<unknown> }

type CoreClient = {
  extend_instance_ttl: () => Promise<Tx>
  extend_credential_ttls: (args: { nullifiers: Buffer[] }) => Promise<Tx>
  extend_employer_ttls: (args: { employers: string[] }) => Promise<Tx>
  extend_inst_balance_ttls: (args: { institution_ids: Buffer[] }) => Promise<Tx>
}

type RegistryClient = {
  extend_instance_ttl: () => Promise<Tx>
  extend_institution_ttls: (args: { institution_ids: Buffer[] }) => Promise<Tx>
}

type VerifierClient = {
  extend_instance_ttl: () => Promise<Tx>
  extend_vk_ttls: (args: { vk_hashes: Buffer[] }) => Promise<Tx>
}

const required = (name: string): string => {
  const value = process.env[name]
  if (!value) throw new Error(`Missing environment variable: ${name}`)
  return value
}

const bytes32 = (value: string): Buffer => {
  const hex = value.replace(/^0x/i, "").padStart(64, "0")
  if (!/^[0-9a-fA-F]{64}$/.test(hex)) {
    throw new Error(`Expected a 32-byte hex value, received: ${value}`)
  }
  return Buffer.from(hex, "hex")
}

async function sendBatches<T>(
  values: T[],
  batchSize: number,
  send: (batch: T[]) => Promise<Tx>,
  label: string
) {
  let sent = 0
  for (let offset = 0; offset < values.length; offset += batchSize) {
    const batch = values.slice(offset, offset + batchSize)
    await (await send(batch)).signAndSend()
    sent += batch.length
    console.info(`Extended TTL for ${sent}/${values.length} ${label}`)
  }
}

async function main() {
  const prisma = new PrismaClient()
  try {
    const admin = Keypair.fromSecret(required("PLATFORM_ADMIN_SECRET_KEY"))
    const rpcUrl = process.env.STELLAR_RPC_URL ?? "https://soroban-testnet.stellar.org"
    const networkPassphrase =
      process.env.STELLAR_NETWORK_PASSPHRASE ?? Networks.TESTNET
    const { signTransaction } = contract.basicNodeSigner(admin, networkPassphrase)
    const clientOptions = {
      rpcUrl,
      networkPassphrase,
      publicKey: admin.publicKey(),
      signTransaction,
    }

    const core = await contract.Client.from<CoreClient>({
      contractId: required("CREDENTIAL_REGISTRY_ID"),
      ...clientOptions,
    })
    const registry = await contract.Client.from<RegistryClient>({
      contractId: required("INSTITUTION_REGISTRY_ID"),
      ...clientOptions,
    })
    const verifier = await contract.Client.from<VerifierClient>({
      contractId: required("ZK_VERIFIER_ID"),
      ...clientOptions,
    })

    const [credentials, employers, institutions] = await Promise.all([
      prisma.credential.findMany({ select: { nullifier: true } }),
      prisma.employer.findMany({
        where: { walletAddress: { not: null } },
        select: { walletAddress: true },
      }),
      prisma.institution.findMany({ select: { onChainId: true } }),
    ])

    const nullifiers = credentials.map((item) => bytes32(item.nullifier))
    const employerAddresses = [
      ...new Set(
        employers
          .map((item) => item.walletAddress)
          .filter((address): address is string => Boolean(address))
      ),
    ]
    const institutionIds = [
      ...new Set(institutions.map((item) => item.onChainId)),
    ].map(bytes32)
    const vkHash = bytes32(required("VK_HASH"))

    console.info("Extending contract instance TTLs...")
    await (await core.extend_instance_ttl()).signAndSend()
    await (await registry.extend_instance_ttl()).signAndSend()
    await (await verifier.extend_instance_ttl()).signAndSend()

    await sendBatches(
      nullifiers,
      25,
      (batch) => core.extend_credential_ttls({ nullifiers: batch }),
      "credential and revocation records"
    )
    await sendBatches(
      employerAddresses,
      25,
      (batch) => core.extend_employer_ttls({ employers: batch }),
      "employer records"
    )
    await sendBatches(
      institutionIds,
      25,
      (batch) => core.extend_inst_balance_ttls({ institution_ids: batch }),
      "institution balance records"
    )
    await sendBatches(
      institutionIds,
      25,
      (batch) => registry.extend_institution_ttls({ institution_ids: batch }),
      "institution registry records"
    )
    await (await verifier.extend_vk_ttls({ vk_hashes: [vkHash] })).signAndSend()

    console.info(
      `TTL maintenance complete: ${nullifiers.length} credentials, ${employerAddresses.length} employers, ${institutionIds.length} institutions.`
    )
  } finally {
    await prisma.$disconnect()
  }
}

main().catch((error: unknown) => {
  console.error("Soroban TTL maintenance failed:", error)
  process.exitCode = 1
})
