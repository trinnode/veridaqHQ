import { describe, expect, it, vi } from "vitest"
import type { PrismaClient } from "@prisma/client"
import { VerificationService } from "../services/verification.service.js"
import { encrypt } from "../utils/crypto.js"
import { hashToField } from "../utils/field.js"

describe("VerificationService request validation", () => {
  it("rejects a CGPA request with no threshold before reading the database", async () => {
    const findUnique = vi.fn()
    const prisma = { institution: { findUnique } } as unknown as PrismaClient
    const service = new VerificationService(prisma, {} as never)

    const result = await service.createRequest({
      employerId: "employer-id",
      institutionOnChainId: "0x" + "1".repeat(64),
      matricNumber: "VERIDAQ-TEST-001",
      claimType: 5,
      threshold: 0,
    })

    expect(result).toEqual({ error: "INVALID_CLAIM" })
    expect(findUnique).not.toHaveBeenCalled()
  })
})

describe("VerificationService revocation availability", () => {
  it("does not create a verification request when the on-chain revocation check fails", async () => {
    const matricNumber = "VERIDAQ-TEST-001"
    const encrypted = encrypt(
      JSON.stringify({ matricHash: hashToField(matricNumber).toString() })
    )
    const institution = {
      id: "institution-id",
      onChainId: "0x" + "1".repeat(64),
      kycApproved: true,
      active: true,
      institutionKeyEncrypted: "encrypted-key",
      institutionKeyIv: "iv",
      institutionKeyTag: "tag",
    }
    const credential = {
      id: "credential-id",
      commitment: "0x" + "2".repeat(64),
      nullifier: "0x" + "3".repeat(64),
      encryptedData: encrypted.encryptedData,
      encryptedIv: encrypted.encryptedIv,
      encryptedTag: encrypted.encryptedTag,
      status: "ACTIVE",
    }
    const create = vi.fn()
    const prisma = {
      institution: { findUnique: vi.fn().mockResolvedValue(institution) },
      employer: {
        findUnique: vi.fn().mockResolvedValue({
          id: "employer-id",
          active: true,
          kycApproved: true,
        }),
      },
      credential: { findMany: vi.fn().mockResolvedValue([credential]) },
      verificationRequest: { create },
    } as unknown as PrismaClient
    const blockchain = {
      isRevoked: vi.fn().mockRejectedValue(new Error("Soroban RPC unavailable")),
    } as never

    const service = new VerificationService(prisma, blockchain)
    const result = await service.createRequest({
      employerId: "employer-id",
      institutionOnChainId: institution.onChainId,
      matricNumber,
      claimType: 5,
      threshold: 350,
    })

    expect(result).toEqual({ error: "BLOCKCHAIN_UNAVAILABLE" })
    expect(create).not.toHaveBeenCalled()
  })
})
