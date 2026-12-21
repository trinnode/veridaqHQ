/**
 * Verification routes — employer submits credential verification requests.
 *
 * POST /api/verify/request       — create a new verification request
 * GET  /api/verify/request/:id   — poll status of a request
 * GET  /api/verify/history       — list all requests for the authenticated employer
 * GET  /api/verify/institutions  — list active institutions and their claim menus
 */

import type { FastifyPluginAsync } from "fastify"
import { z } from "zod"
import { ReportService } from "../services/report.service.js"
import { VerificationService } from "../services/verification.service.js"

const createRequestBody = z
  .object({
    institutionOnChainId: z.string().min(1),
    matricNumber: z.string().min(5).max(30),
    claimType: z.number().int().min(1).max(6),
    threshold: z.number().int().min(0).max(500).default(0),
    courseName: z.string().optional(),
  })
  .superRefine((value, ctx) => {
    if (value.claimType === 5 && value.threshold === 0) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["threshold"],
        message: "CGPA verification requires a threshold between 1 and 500",
      })
    }
    if (value.claimType !== 5 && value.threshold !== 0) {
      ctx.addIssue({
        code: z.ZodIssueCode.custom,
        path: ["threshold"],
        message: "Threshold must be zero for non-CGPA claims",
      })
    }
  })

export const verificationRoutes: FastifyPluginAsync = async (app) => {
  const verifySvc = new VerificationService(app.prisma)
  const reportSvc = new ReportService(app.prisma)

  // All verification routes require the caller to be an employer
  app.addHook("preHandler", app.requireEmployer)

  // ── Submit a request ────────────────────────────────────────────────────

  app.post("/request", async (req, rep) => {
    const { institutionOnChainId, matricNumber, claimType, threshold, courseName } =
      createRequestBody.parse(req.body)

    const employerId = req.jwtPayload.sub
    const payload = {
      employerId,
      institutionOnChainId,
      matricNumber,
      claimType,
      threshold,
      ...(courseName ? { courseName } : {}),
    }
    const result = await verifySvc.createRequest(payload)

    if (result.error === "INVALID_CLAIM") {
      return rep.code(400).send({ error: "Claim type or threshold is not supported" })
    }
    if (result.error === "EMPLOYER_INACTIVE") {
      return rep.code(403).send({ error: "Employer is not approved for verification" })
    }
    if (result.error === "REVOKED") return rep.code(409).send({ error: "Credential revoked" })
    if (result.error === "NOT_FOUND") return rep.code(404).send({ error: "Record not found" })
    if (result.error === "INSTITUTION_INACTIVE") {
      return rep.code(409).send({ error: "Institution is not approved for verification" })
    }
    if (result.error === "EMPLOYER_WALLET_MISSING") {
      return rep.code(422).send({ error: "Connect a Stellar wallet before automatic verification" })
    }
    if (result.error === "BLOCKCHAIN_UNAVAILABLE") {
      return rep.code(503).send({ error: "Stellar verification service is temporarily unavailable" })
    }
    if (result.error === "INSTITUTION_KEY_MISSING") {
      return rep.code(500).send({ error: "Institution key missing" })
    }
    if ("error" in result) {
      return rep.code(500).send({ error: "Verification request could not be created" })
    }
    return rep.code(202).send({ requestId: result.requestId, status: result.status })
  })

  // ── Poll status ─────────────────────────────────────────────────────────

  app.get("/request/:id", async (req, rep) => {
    const { id } = req.params as { id: string }
    const employerId = req.jwtPayload.sub

    const request = await verifySvc.getRequest(id, employerId)
    if (!request) return rep.code(404).send({ error: "Request not found" })

    return request
  })

  // ── History ─────────────────────────────────────────────────────────────

  app.get("/history", async (req) => {
    const employerId = req.jwtPayload.sub
    const query = req.query as { page?: string; limit?: string }
    const page = Math.max(1, Number(query.page ?? 1))
    const limit = Math.min(50, Math.max(1, Number(query.limit ?? 20)))

    return verifySvc.getHistory(employerId, page, limit)
  })

  // Report PDF

  app.get("/report/:id", async (req, rep) => {
    const { id } = req.params as { id: string }
    const employerId = req.jwtPayload.sub

    const result = await reportSvc.buildVerificationReport(id, employerId)
    if (result.error === "NOT_FOUND") return rep.code(404).send({ error: "Request not found" })
    if (result.error === "NOT_READY") return rep.code(409).send({ error: "Report not ready" })

    rep.header("content-type", "application/pdf")
    rep.header("content-disposition", `inline; filename="veridaq-report-${id}.pdf"`)
    return rep.send(result.buffer)
  })

  // ── Active institutions ─────────────────────────────────────────────────

  app.get("/institutions", async () => {
    return verifySvc.getActiveInstitutions()
  })
}
