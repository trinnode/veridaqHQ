import assert from "node:assert/strict"
import { readFile } from "node:fs/promises"
import path from "node:path"
import { fileURLToPath } from "node:url"
import { buildPoseidon } from "circomlibjs"
import * as snarkjs from "snarkjs"

const here = path.dirname(fileURLToPath(import.meta.url))
const buildDir = path.join(here, "build")
const wasmPath = path.join(buildDir, "credential_js", "credential.wasm")
const zkeyPath = path.join(buildDir, "credential_final.zkey")
const vkeyPath = path.join(buildDir, "verification_key.json")

const poseidon = await buildPoseidon()
const field = poseidon.F
const values = {
  nameHash: "123",
  matricHash: "456",
  cgpa: "380",
  classification: "4",
  courseHash: "789",
  graduationYear: "2025",
  blindingFactor: "987654321",
  institutionKey: "123456789",
}

const commitment = field.toString(
  poseidon([
    values.nameHash,
    values.matricHash,
    values.cgpa,
    values.classification,
    values.courseHash,
    values.graduationYear,
    values.blindingFactor,
  ].map(BigInt))
)
const nullifier = field.toString(
  poseidon([BigInt(values.matricHash), BigInt(values.institutionKey)])
)

const validInput = {
  ...values,
  commitment,
  nullifier,
  claimType: "5",
  threshold: "350",
}

const verificationKey = JSON.parse(await readFile(vkeyPath, "utf8"))
const { proof, publicSignals } = await snarkjs.groth16.fullProve(
  validInput,
  wasmPath,
  zkeyPath
)

assert.equal(publicSignals.length, 4, "the circuit must expose exactly four public signals")
assert.equal(
  await snarkjs.groth16.verify(verificationKey, publicSignals, proof),
  true,
  "a valid CGPA proof must verify"
)

const tamperedThreshold = [...publicSignals]
tamperedThreshold[3] = "351"
assert.equal(
  await snarkjs.groth16.verify(verificationKey, tamperedThreshold, proof),
  false,
  "changing the public threshold must invalidate the proof"
)

const tamperedProof = JSON.parse(JSON.stringify(proof)) as typeof proof
tamperedProof.pi_a[0] = field.toString(BigInt(proof.pi_a[0]) + 1n)
const tamperedProofAccepted = await snarkjs.groth16
  .verify(verificationKey, publicSignals, tamperedProof)
  .catch(() => false)
assert.equal(
  tamperedProofAccepted,
  false,
  "changing a proof coordinate must invalidate the proof"
)

const tamperedCommitment = [...publicSignals]
tamperedCommitment[0] = field.toString(BigInt(publicSignals[0]) + 1n)
assert.equal(
  await snarkjs.groth16.verify(verificationKey, tamperedCommitment, proof),
  false,
  "changing the public commitment must invalidate the proof"
)

const wrongSignalCountAccepted = await snarkjs.groth16
  .verify(verificationKey, publicSignals.slice(0, 3), proof)
  .catch(() => false)
assert.equal(
  wrongSignalCountAccepted,
  false,
  "a proof with the wrong public-signal count must be rejected"
)

await assert.rejects(() =>
  snarkjs.groth16.fullProve(
    { ...validInput, claimType: "6" },
    wasmPath,
    zkeyPath
  )
)

const invalidClassValues = { ...values, classification: "2" }
const invalidCommitment = field.toString(
  poseidon([
    invalidClassValues.nameHash,
    invalidClassValues.matricHash,
    invalidClassValues.cgpa,
    invalidClassValues.classification,
    invalidClassValues.courseHash,
    invalidClassValues.graduationYear,
    invalidClassValues.blindingFactor,
  ].map(BigInt))
)
await assert.rejects(
  () =>
    snarkjs.groth16.fullProve(
      {
        ...invalidClassValues,
        commitment: invalidCommitment,
        nullifier,
        claimType: "4",
        threshold: "0",
      },
      wasmPath,
      zkeyPath
    )
)

console.info(
  "Groth16 circuit tests passed: valid proof accepted; tampered threshold, commitment and signal count rejected; unsatisfied claim rejected."
)
