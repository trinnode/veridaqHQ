import { PrismaClient } from "@prisma/client"
import pino from "pino"
import { decrypt } from "../utils/crypto.js"
import { hashToField, hexToField } from "../utils/field.js"
import { config } from "../config/index.js"
import { BlockchainService } from "./blockchain.service.js"
import { ProofService } from "./proof.service.js"

const log = pino({ name: "verification-service" })

type CreateRequestInput = {
  employerId: string
  institutionOnChainId: string
  matricNumber: string
  claimType: number
  threshold: number
  courseName?: string
  employerWalletAddress?: string
}

export class VerificationService {
  private proofSvc: ProofService | null = null
  private blockchainSvc: BlockchainService

  constructor(
    private prisma: PrismaClient,
    blockchainSvc?: BlockchainService
  ) {
    this.blockchainSvc = blockchainSvc ?? new BlockchainService()
  }

  private async findCredentialByMatric(institutionId: string, matricNumber: string) {
    const targetMatricHash = hashToField(matricNumber).toString()

    const credentials = await this.prisma.credential.findMany({
      where: { institutionId },
      orderBy: { createdAt: "desc" },
      select: {
        id: true,
        commitment: true,
        nullifier: true,
        encryptedData: true,
        encryptedIv: true,
        encryptedTag: true,
        status: true,
      },
    })

    for (const credential of credentials) {
      try {
        const plaintext = decrypt(
          credential.encryptedData,
          credential.encryptedIv,
          credential.encryptedTag
        )
        const attrs = JSON.parse(plaintext) as { matricHash?: string }
        if (attrs.matricHash === targetMatricHash) {
          return credential
        }
      } catch {
        // Skip malformed credential payloads and continue searching.
      }
    }

    return null
  }

  async createRequest(input: CreateRequestInput) {
    if (
      input.claimType < 1 ||
      input.claimType > 6 ||
      (input.claimType === 5 && (input.threshold < 1 || input.threshold > 500)) ||
      (input.claimType !== 5 && input.threshold !== 0)
    ) {
      return { error: "INVALID_CLAIM" as const }
    }

    const institution = await this.prisma.institution.findUnique({
      where: { onChainId: input.institutionOnChainId },
    })
    if (!institution) {
      return { error: "NOT_FOUND" as const }
    }
    if (!institution.active || !institution.kycApproved) {
      return { error: "INSTITUTION_INACTIVE" as const }
    }

    const employer = await this.prisma.employer.findUnique({
      where: { id: input.employerId },
    })
    if (!employer) return { error: "NOT_FOUND" as const }
    if (!employer.active || !employer.kycApproved) {
      return { error: "EMPLOYER_INACTIVE" as const }
    }

    const credential = await this.findCredentialByMatric(institution.id, input.matricNumber)
    if (!credential) return { error: "NOT_FOUND" as const }
    if (credential.status === "REVOKED") return { error: "REVOKED" as const }

    try {
      const revoked = await this.blockchainSvc.isRevoked(credential.nullifier)
      if (revoked) return { error: "REVOKED" as const }
    } catch (err) {
      // A failed RPC lookup is not evidence that a credential is valid.
      // Stop before creating a verification request or generating a proof.
      log.error({ err, credentialId: credential.id }, "On-chain revocation status unavailable")
      return { error: "BLOCKCHAIN_UNAVAILABLE" as const }
    }

    const claimDef = await this.prisma.claimDefinition.findFirst({
      where: {
        institutionId: institution.id,
        claimCode: input.claimType,
      },
    })
    const isManual = claimDef ? claimDef.reviewType === "MANUAL" : true

    // Validate all prerequisites before inserting a request so it cannot be
    // left permanently PROCESSING when an institution key or wallet is absent.
    let institutionKey: string | undefined
    if (!isManual) {
      if (!employer.walletAddress) return { error: "EMPLOYER_WALLET_MISSING" as const }
      if (
        !institution.institutionKeyEncrypted ||
        !institution.institutionKeyIv ||
        !institution.institutionKeyTag
      ) {
        return { error: "INSTITUTION_KEY_MISSING" as const }
      }
      const institutionKeyHex = decrypt(
        institution.institutionKeyEncrypted,
        institution.institutionKeyIv,
        institution.institutionKeyTag
      )
      institutionKey = hexToField(institutionKeyHex).toString()
    }

    const request = await this.prisma.verificationRequest.create({
      data: {
        employerId: input.employerId,
        institutionId: institution.id,
        credentialId: credential.id,
        matricNumber: input.matricNumber,
        claimType: input.claimType,
        threshold: input.threshold,
        status: isManual ? "AWAITING_INSTITUTION" : "PROCESSING",
      },
    })

    if (!isManual && institutionKey && employer.walletAddress) {
      const proofInput = { ...input, employerWalletAddress: employer.walletAddress }
      this.runProofGeneration(request.id, credential, institutionKey, proofInput).catch((err) => {
        log.error({ err, requestId: request.id }, "Proof generation failed")
      })
    }

    return { requestId: request.id, status: request.status }
  }

  async runProofGeneration(
    requestId: string,
    credential: {
      id: string
      commitment: string
      nullifier: string
      encryptedData: string
      encryptedIv: string
      encryptedTag: string
    },
    institutionKey: string,
    input: CreateRequestInput
  ) {
    try {
      // Load the large proving artifacts only when an automatic proof is needed.
      // Local mock mode and manual-review requests can start without circuit files.
      const proofService = this.proofSvc ?? (this.proofSvc = new ProofService())
      const { proof, publicSignals } = await proofService.generateProof(
        credential.encryptedData,
        credential.encryptedIv,
        credential.encryptedTag,
        institutionKey,
        {
          commitment: credential.commitment,
          nullifier: credential.nullifier,
          claimType: input.claimType,
          threshold: input.threshold,
        }
      )

      // Verify locally first, then submit through the core registry so its
      // credential binding, revocation checks, fee accounting and audit record run.
      const locallyVerified = await proofService.verifyProofLocally(
        proof,
        publicSignals,
        config.VERIFICATION_KEY_PATH
      )
      if (!locallyVerified) {
        await this.prisma.verificationRequest.update({
          where: { id: requestId },
          data: {
            status: "FAILED",
            result: "CLAIM_NOT_SATISFIED",
            completedAt: new Date(),
          },
        })
        return
      }

      if (publicSignals.length !== 4) {
        throw new Error(`Expected 4 public signals, got ${publicSignals.length}`)
      }

      const expectedSignals = [
        BigInt(credential.commitment),
        BigInt(credential.nullifier),
        BigInt(input.claimType),
        BigInt(input.threshold),
      ]
      const actualSignals = publicSignals.map((signal) => BigInt(signal))
      if (actualSignals.some((signal, index) => signal !== expectedSignals[index])) {
        throw new Error("Groth16 public signals do not match the requested credential and claim")
      }

      const toBytes32 = (value: string): Buffer => {
        const hex = BigInt(value).toString(16).padStart(64, "0")
        if (hex.length !== 64) throw new Error("Proof coordinate exceeds 32 bytes")
        return Buffer.from(hex, "hex")
      }
      const proofA = Buffer.concat([
        toBytes32(proof.pi_a[0]),
        toBytes32(proof.pi_a[1]),
      ])
      // Soroban BN254 G2 expects imaginary then real components (CAP-74/EIP-197).
      const proofB = Buffer.concat([
        toBytes32(proof.pi_b[0][1]),
        toBytes32(proof.pi_b[0][0]),
        toBytes32(proof.pi_b[1][1]),
        toBytes32(proof.pi_b[1][0]),
      ])
      const proofC = Buffer.concat([
        toBytes32(proof.pi_c[0]),
        toBytes32(proof.pi_c[1]),
      ])
      const signalAsBytes32 = (value: bigint) => "0x" + value.toString(16).padStart(64, "0")

      if (!input.employerWalletAddress) {
        throw new Error("Employer wallet address is required for on-chain verification")
      }
      const onChainResult = await this.blockchainSvc.requestVerification(
        input.employerWalletAddress,
        input.institutionOnChainId,
        credential.nullifier,
        input.claimType,
        input.threshold,
        "0x" + proofA.toString("hex"),
        "0x" + proofB.toString("hex"),
        "0x" + proofC.toString("hex"),
        credential.commitment,
        credential.nullifier,
        signalAsBytes32(expectedSignals[2]!),
        signalAsBytes32(expectedSignals[3]!)
      )

      await this.prisma.verificationRequest.update({
        where: { id: requestId },
        data: {
          status: onChainResult.verified ? "COMPLETED" : "FAILED",
          result: onChainResult.verified ? "VERIFIED" : "CLAIM_NOT_SATISFIED",
          proofJson: JSON.stringify({ proof, publicSignals }),
          txHash: onChainResult.txHash,
          completedAt: new Date(),
        },
      })
    } catch (err) {
      log.error({ err, requestId }, "Proof generation or on-chain verification failed")
      await this.prisma.verificationRequest.update({
        where: { id: requestId },
        data: {
          status: "FAILED",
          result: null,
          completedAt: new Date(),
        },
      })
    }
  }

  async getRequest(requestId: string, employerId: string) {
    return this.prisma.verificationRequest.findFirst({
      where: { id: requestId, employerId },
      select: {
        id: true,
        status: true,
        result: true,
        claimType: true,
        threshold: true,
        createdAt: true,
        completedAt: true,
        institution: {
          select: {
            name: true,
            active: true,
            deactivatedAt: true,
            deactivationReason: true,
          },
        },
      },
    })
  }

  async getHistory(employerId: string, page: number, limit: number) {
    const skip = (page - 1) * limit
    const total = await this.prisma.verificationRequest.count({ where: { employerId } })
    const items = await this.prisma.verificationRequest.findMany({
      where: { employerId },
      orderBy: { createdAt: "desc" },
      skip,
      take: limit,
      select: {
        id: true,
        status: true,
        result: true,
        claimType: true,
        createdAt: true,
        completedAt: true,
        institution: {
          select: {
            name: true,
            onChainId: true,
            active: true,
            deactivatedAt: true,
            deactivationReason: true,
          },
        },
      },
    })
    return { total, page, limit, items }
  }

  async getActiveInstitutions() {
    const insts = await this.prisma.institution.findMany({
      where: { active: true, kycApproved: true },
      select: {
        id: true,
        onChainId: true,
        name: true,
        tier: true,
        claims: {
          where: { active: true },
          select: { id: true, label: true, claimCode: true, threshold: true },
        },
      },
    })
    return insts
  }
}
