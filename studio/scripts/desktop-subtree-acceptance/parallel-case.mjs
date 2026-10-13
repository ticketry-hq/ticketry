import {runParallelMergeCase} from "./parallel-merge-case.mjs";

/** Legacy parallel case now proves concurrency with the shipping run-worktree Merge pipeline. */
export async function runParallelCase(context) {
  return await runParallelMergeCase(context);
}
