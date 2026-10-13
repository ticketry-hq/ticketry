import { verifyArea } from './verification.mjs';

const args = process.argv.slice(2);
if (args.length !== 2 || args[0] !== '--feature' || !/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(args[1]) || !process.env.TICKETRY_E2E_ARTIFACT_DIR) {
  console.error('Usage: node scripts/e2e-verify/run-area-suite.mjs --feature <id>; set private TICKETRY_E2E_FRONTEND_PORT, TICKETRY_E2E_ADAPTER_PORT and TICKETRY_E2E_ARTIFACT_DIR');
  process.exitCode = 2;
} else {
  try {
    const result = await verifyArea({ repoDir: process.cwd(), area: { id: args[1] }, env: process.env, artifactDir: process.env.TICKETRY_E2E_ARTIFACT_DIR });
    console.log(JSON.stringify(result, null, 2));
    process.exitCode = result.exitCode;
  } catch (error) {
    console.error(error.message);
    process.exitCode = 2;
  }
}
