import { createHash } from "node:crypto"
import { readFileSync } from "node:fs"
import { Keypair, Networks, contract } from "@stellar/stellar-sdk"

type Tx = { signAndSend: () => Promise<unknown> }

type RegistryClient = {
  initialize: (args: { admin: string }) => Promise<Tx>
  register: (args: {
    caller: string
    id: Buffer
    name: string
    admin_wallet: string
  }) => Promise<Tx>
}

type VerifierClient = RegistryClient & {
  register_vk_raw: (args: {
    caller: string
    vk_hash: Buffer
    alpha: Buffer
    beta: Buffer
    gamma: Buffer
    delta: Buffer
    ic: Buffer[]
  }) => Promise<Tx>
}

type CoreClient = {
  initialize: (args: {
    admin: string
    institution_registry: string
    groth16_verifier: string
    verifier_vk_hash: Buffer
    xlm_asset: string
  }) => Promise<Tx>
}

type VKey = {
  protocol: string
  curve: string
  nPublic: number
  vk_alpha_1: string[]
  vk_beta_2: string[][]
  vk_gamma_2: string[][]
  vk_delta_2: string[][]
  IC: string[][]
}

const required = (key: string): string => {
  const value = process.env[key]
  if (!value) throw new Error(`Missing required environment variable: ${key}`)
  return value
}

const bytes32 = (value: string): Buffer => {
  const n = BigInt(value)
  if (n < 0n || n >= 1n << 256n) throw new Error("Verification key coordinate is outside 32-byte range")
  return Buffer.from(n.toString(16).padStart(64, "0"), "hex")
}

const g1 = (point: string[]): Buffer => {
  if (point.length < 2) throw new Error("Malformed G1 point in verification key")
  return Buffer.concat([bytes32(point[0]!), bytes32(point[1]!)])
}

const g2 = (point: string[][]): Buffer => {
  if (point.length < 2 || point[0]!.length < 2 || point[1]!.length < 2) {
    throw new Error("Malformed G2 point in verification key")
  }
  // SnarkJS stores real then imaginary; Soroban CAP-74 expects imaginary then real.
  return Buffer.concat([
    bytes32(point[0]![1]!),
    bytes32(point[0]![0]!),
    bytes32(point[1]![1]!),
    bytes32(point[1]![0]!),
  ])
}

async function main() {
  const secret = required("PLATFORM_ADMIN_SECRET_KEY")
  const admin = Keypair.fromSecret(secret)
  const expectedAdmin = process.env.PLATFORM_ADMIN_PUBLIC_KEY
  if (expectedAdmin && expectedAdmin !== admin.publicKey()) {
    throw new Error("PLATFORM_ADMIN_PUBLIC_KEY does not match PLATFORM_ADMIN_SECRET_KEY")
  }

  const rpcUrl = process.env.STELLAR_RPC_URL ?? "https://soroban-testnet.stellar.org"
  const networkPassphrase = process.env.STELLAR_NETWORK_PASSPHRASE ?? Networks.TESTNET
  const { signTransaction } = contract.basicNodeSigner(admin, networkPassphrase)
  const clientOptions = {
    rpcUrl,
    networkPassphrase,
    publicKey: admin.publicKey(),
    signTransaction,
  }

  const registryId = required("INSTITUTION_REGISTRY_ID")
  const verifierId = required("ZK_VERIFIER_ID")
  const coreId = required("CREDENTIAL_REGISTRY_ID")
  const xlmAssetId = required("XLM_ASSET_ID")
  const vkPath = process.env.VERIFICATION_KEY_PATH ?? "circuits/build/verification_key.json"
  const vkey = JSON.parse(readFileSync(vkPath, "utf8")) as VKey

  if (vkey.protocol !== "groth16" || vkey.curve !== "bn128" || vkey.nPublic !== 4 || vkey.IC.length !== 5) {
    throw new Error("The verification key must be Groth16 BN254 with exactly four public signals.")
  }

  const vkHash = createHash("sha256").update(JSON.stringify(vkey)).digest()
  const registry = await contract.Client.from<RegistryClient>({
    contractId: registryId,
    ...clientOptions,
  })
  const verifier = await contract.Client.from<VerifierClient>({
    contractId: verifierId,
    ...clientOptions,
  })
  const core = await contract.Client.from<CoreClient>({
    contractId: coreId,
    ...clientOptions,
  })

  console.log("Initializing institution registry...")
  await (await registry.initialize({ admin: admin.publicKey() })).signAndSend()

  console.log("Initializing Groth16 verifier...")
  await (await verifier.initialize({ admin: admin.publicKey() })).signAndSend()

  console.log("Registering the actual circuit verification key...")
  await (
    await verifier.register_vk_raw({
      caller: admin.publicKey(),
      vk_hash: vkHash,
      alpha: g1(vkey.vk_alpha_1),
      beta: g2(vkey.vk_beta_2),
      gamma: g2(vkey.vk_gamma_2),
      delta: g2(vkey.vk_delta_2),
      ic: vkey.IC.map(g1),
    })
  ).signAndSend()

  const initialInstitutionId = process.env.INITIAL_INSTITUTION_ID
  if (initialInstitutionId) {
    const idHex = initialInstitutionId.replace(/^0x/i, "").padStart(64, "0")
    if (!/^[0-9a-fA-F]{64}$/.test(idHex)) {
      throw new Error("INITIAL_INSTITUTION_ID must be a 32-byte hex value")
    }
    const institutionName = required("INITIAL_INSTITUTION_NAME")
    const institutionWallet = process.env.INITIAL_INSTITUTION_ADMIN_WALLET ?? admin.publicKey()
    console.log(`Registering initial institution: ${institutionName}`)
    await (
      await registry.register({
        caller: admin.publicKey(),
        id: Buffer.from(idHex, "hex"),
        name: institutionName,
        admin_wallet: institutionWallet,
      })
    ).signAndSend()
  }

  console.log("Initializing VERIDAQ core with the deployed contract IDs...")
  await (
    await core.initialize({
      admin: admin.publicKey(),
      institution_registry: registryId,
      groth16_verifier: verifierId,
      verifier_vk_hash: vkHash,
      xlm_asset: xlmAssetId,
    })
  ).signAndSend()

  console.log("Testnet contracts initialized.")
  console.log(`PLATFORM_ADMIN_PUBLIC_KEY=${admin.publicKey()}`)
  console.log(`VK_HASH=${vkHash.toString("hex")}`)
}

main().catch((error: unknown) => {
  console.error("Testnet contract initialization failed:", error)
  process.exitCode = 1
})
