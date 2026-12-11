// One clean pushed branch and a synthetic transcript. Uses the same RPC as T3's Move dialog.
import assert from "node:assert/strict";
import { randomUUID } from "node:crypto";
import { mkdir, realpath, writeFile } from "node:fs/promises";
import { join, sep } from "node:path";
import { exchange, openSocket, rpc, socketUrl, ticket } from "./t3-client.mjs";

const branch = "scratch-move";
const marker = "Ticketry scratch handoff marker";
const reply = "Synthetic reply";

function git(cwd, ...args) {
  const result = Bun.spawnSync(["/usr/bin/git", ...args], {
    cwd,
    env: {
      HOME: cwd,
      PATH: "/usr/bin:/bin",
      GIT_CONFIG_NOSYSTEM: "1",
      GIT_AUTHOR_NAME: "Scratch",
      GIT_AUTHOR_EMAIL: "scratch@example.invalid",
      GIT_COMMITTER_NAME: "Scratch",
      GIT_COMMITTER_EMAIL: "scratch@example.invalid",
    },
  });
  if (result.exitCode !== 0) throw new Error(`Scratch git ${args[0]} failed`);
  return result.stdout.toString().trim();
}

function gitObjects(repo) {
  return git(repo, "cat-file", "--batch-all-objects", "--batch-check=%(objectname) %(objecttype)")
    .split("\n")
    .map((line) => line.split(" "));
}

async function registerProject(binary, side, repo, t3) {
  const child = t3(binary, side.home, ["project", "add", repo], { stdout: "pipe", timeout: 15000 });
  const output = await new Response(child.stdout).text();
  const id = output.match(/Added project ([\w-]+) \(/)?.[1];
  if (await child.exited || !id) throw new Error("Scratch project registration failed");
  return id;
}

async function connect(binary, side, pairingCode) {
  const session = await exchange(side.origin, await pairingCode(binary, side.home));
  const socket = await openSocket(socketUrl(side.origin, "/ws", await ticket(side.origin, session.token, "rpc")));
  let requestId = 0;
  return { call: (tag, payload) => rpc(socket, tag, payload, String(++requestId)), close: () => socket.close() };
}

export async function checkMove({ binary, root, source, destination, t3, pairingCode, existing, trackExisting }) {
  const origin = join(root, "origin.git");
  const seed = join(root, "seed");
  // The onboarding importer excludes project paths inside either T3 state directory.
  const sourceRepo = join(root, "source-repo");
  const destinationRepo = join(root, "destination-repo");
  const sourceWorktree = join(root, "source-worktree");
  git(root, "init", "--bare", "--initial-branch=main", origin);
  git(root, "init", "--initial-branch=main", seed);
  await writeFile(join(seed, "README.md"), "Disposable handoff fixture\n");
  git(seed, "add", "README.md");
  git(seed, "commit", "-m", "Seed scratch repository");
  git(seed, "branch", branch);
  git(seed, "push", origin, "main", branch);
  git(root, "clone", origin, sourceRepo);
  git(root, "clone", origin, destinationRepo);
  git(sourceRepo, "worktree", "add", "--track", "-b", branch, sourceWorktree, `origin/${branch}`);
  const head = git(sourceWorktree, "rev-parse", "HEAD");
  assert.equal(git(sourceWorktree, "rev-parse", "@{upstream}"), head);
  assert.equal(git(sourceWorktree, "status", "--porcelain=v1"), "");
  assert.equal(git(destinationRepo, "rev-parse", `origin/${branch}`), head);
  const existingCheckout = join(root, "destination-existing");
  if (existing) {
    git(destinationRepo, "worktree", "add", "--track", "-b", branch, existingCheckout, `origin/${branch}`);
    assert.equal(git(existingCheckout, "rev-parse", "HEAD"), head);
    assert.equal(git(existingCheckout, "status", "--porcelain=v1"), "");
  }
  const destinationBefore = git(destinationRepo, "worktree", "list", "--porcelain");
  assert.equal(destinationBefore.includes(`refs/heads/${branch}`), existing);

  const sessionId = randomUUID();
  const transcriptDir = join(source.home, "claude-fixture", "projects", "scratch");
  await mkdir(transcriptDir, { recursive: true, mode: 0o700 });
  const turns = [
    { type: "user", cwd: sourceWorktree, sessionId, message: { role: "user", content: marker } },
    { type: "assistant", sessionId, message: { role: "assistant", content: [{ type: "text", text: reply }] } },
  ];
  await writeFile(join(transcriptDir, `${sessionId}.jsonl`),
    turns.map((turn) => JSON.stringify({ ...turn, timestamp: new Date().toISOString() })).join("\n") + "\n",
    { mode: 0o600 });

  const sourceProject = await registerProject(binary, source, sourceRepo, t3);
  const destinationProject = await registerProject(binary, destination, destinationRepo, t3);
  const sourceRpc = await connect(binary, source, pairingCode);
  let destinationRpc;
  try {
    const scan = await sourceRpc.call("agentSessions.scan", {});
    const candidate = scan.candidates.find(({ projectId }) => projectId === sourceProject);
    console.log(JSON.stringify({
      phase: "scan", candidates: scan.candidates.length, sourceThreads: candidate?.threadCount ?? 0,
    }));
    assert.equal(candidate?.threadCount, 1);
    const imported = await sourceRpc.call("agentSessions.import", { projectId: sourceProject });
    console.log(JSON.stringify({ phase: "import", ...imported }));
    assert.equal(imported.importedCount, 1);
    const threadId = `import:claudeAgent:${sessionId}`;
    const read = (client, id) => client.call("orchestration.getThreadProjection", { threadId: id });
    const before = await read(sourceRpc, threadId);
    assert.equal(await realpath(before.thread.worktreePath), await realpath(sourceWorktree));
    assert.equal(before.thread.branch, branch);
    const messages = ({ messages }) => messages.slice(0, 2).map(({ role, text }) => ({ role, text }));
    assert.deepEqual(messages(before), [{ role: "user", text: marker }, { role: "assistant", text: reply }]);
    const destinationObjectsBefore = new Set(gitObjects(destinationRepo).map(([id]) => id));
    await sourceRpc.call("threadHandoff.start", {
      threadId,
      environmentId: destination.id,
      projectId: destinationProject,
    });
    const after = await read(sourceRpc, threadId);
    assert.equal(after.thread.handoff.state, "departed");
    assert.equal(after.thread.handoff.environmentId, destination.id);
    assert.deepEqual(messages(after), messages(before));
    assert.equal(git(sourceWorktree, "rev-parse", "HEAD"), head);
    assert.equal(git(sourceWorktree, "status", "--porcelain=v1"), "");

    // The destination client first connects after the source reports departure.
    destinationRpc = await connect(binary, destination, pairingCode);
    const landed = await read(destinationRpc, after.thread.handoff.threadId);
    assert.equal(landed.thread.projectId, destinationProject);
    assert.deepEqual(messages(landed), messages(before));
    assert.equal(landed.thread.branch, existing ? null : branch);
    const checkout = await realpath(landed.thread.worktreePath);
    const scratchRoot = await realpath(destination.home);
    assert.ok(checkout.startsWith(scratchRoot + sep));
    assert.notEqual(checkout, await realpath(destinationRepo));
    assert.ok(!destinationBefore.includes(`worktree ${checkout}\n`));
    assert.equal(git(checkout, "branch", "--show-current"), existing ? "" : branch);
    assert.equal(git(checkout, "rev-parse", "HEAD"), head);
    assert.equal(git(checkout, "status", "--porcelain=v1"), "");
    assert.ok(git(destinationRepo, "worktree", "list", "--porcelain").includes(`worktree ${checkout}\n`));
    if (existing) {
      assert.equal(git(existingCheckout, "branch", "--show-current"), branch);
      assert.equal(git(existingCheckout, "rev-parse", "HEAD"), head);
      assert.equal(git(existingCheckout, "status", "--porcelain=v1"), "");
    }
    const addedObjects = gitObjects(destinationRepo)
      .filter(([id]) => !destinationObjectsBefore.has(id));
    assert.deepEqual(addedObjects.map(([, type]) => type), ["commit"]);
    const [[snapshot]] = addedObjects;
    assert.equal(git(destinationRepo, "rev-parse", `${snapshot}^`), head);
    assert.equal(git(destinationRepo, "rev-parse", `${snapshot}^{tree}`),
      git(destinationRepo, "rev-parse", `${head}^{tree}`));
    console.log(JSON.stringify({
      newDestinationGitObjects: { commit: 1, tree: 0, blob: 0 },
      snapshotParentMatchesPushedHead: true, snapshotTreeUnchanged: true,
      existingDestinationWorktree: existing, destinationDetached: existing,
      sourceDeparted: true, originalMessagesPreserved: 2, destinationActionRequired: false,
      newDestinationWorktree: true, cleanMatchingHead: true, head, branch,
    }));
    if (trackExisting) {
      const destinationPath = await realpath(existingCheckout);
      await destinationRpc.call("orchestration.dispatchCommand", {
        type: "thread.metadata.update",
        commandId: randomUUID(),
        threadId: landed.thread.id,
        expectedBranch: null,
        expectedWorktreePath: landed.thread.worktreePath,
        branch,
        worktreePath: destinationPath,
      });
      const rebound = await read(destinationRpc, landed.thread.id);
      assert.deepEqual(messages(rebound), messages(before));
      assert.equal(rebound.thread.branch, branch);
      assert.equal(await realpath(rebound.thread.worktreePath), destinationPath);
      assert.equal(git(destinationPath, "rev-parse", "HEAD"), head);
      assert.equal(git(destinationPath, "status", "--porcelain=v1"), "");
      console.log(JSON.stringify({ phase: "tracked", threadIdentityPreserved: true, trackedCheckoutUsed: true, detachedCheckoutRetained: true }));
    }
  } finally {
    sourceRpc.close();
    destinationRpc?.close();
  }
}
