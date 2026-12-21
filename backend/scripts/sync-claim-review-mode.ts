import "dotenv/config"
import { PrismaClient } from "@prisma/client"

const prisma = new PrismaClient()

async function main() {
  const reviewType = process.env.USE_MOCK_BLOCKCHAIN === "true" ? "MANUAL" : "AUTO"
  const where = {
    institution: { is: { email: "futminna@veridaq.xyz" } },
  }
  const result = await prisma.claimDefinition.updateMany({
    where: { ...where, claimCode: { in: [1, 2, 3, 4, 5] } },
    data: { reviewType },
  })
  await prisma.claimDefinition.updateMany({
    where: { ...where, claimCode: 1 },
    data: { label: "Graduation year in supported range", threshold: 0 },
  })
  console.info(
    `Updated ${result.count} seeded claim definitions to ${reviewType} review mode.`
  )
}

main()
  .catch((error: unknown) => {
    console.error("Failed to synchronise seeded claim review mode:", error)
    process.exitCode = 1
  })
  .finally(async () => prisma.$disconnect())
