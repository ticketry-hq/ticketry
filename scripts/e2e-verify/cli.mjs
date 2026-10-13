import { runSweep } from './orchestrator.mjs';
const { exitCode } = await runSweep(process.argv.slice(2));
process.exitCode = exitCode;
