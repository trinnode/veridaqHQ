import "dotenv/config"
import { PrismaClient } from "@prisma/client"

const prisma = new PrismaClient()

async function main() {
  const reviewType = process.env.USE_MOCK_BLOCKCHAIN === "true" ? "MANUAL" : "AUTO"
  const result = await prisma.claimDefinition.updateMany({
    where: {
      institution: { is: { email: "futminna@veridaq.xyz" } },
      claimCode: { in: [1, 2, 3, 4, 5] },
    },
    data: { reviewType },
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
