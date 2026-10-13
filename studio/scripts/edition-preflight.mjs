import { resolveEdition } from "./edition-build-policy.mjs";

// Bun runs `pre<script>` hooks, including native libghostty preparation,
// before the entry point that resolves and logs the edition. This check runs
// first in those hooks so an invalid TICKETRY_EDITION fails before anything
// downloads or compiles. It stays silent on success: the entry point logs the
// edition once.
try {
  resolveEdition();
} catch (error) {
  console.error(error.message);
  process.exit(1);
}
