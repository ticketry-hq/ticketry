# Chat on my own T3 Code server: plan (Phase 6)

**Status.** Revision 3, 2026-12-09. Not started. Three gates open (G4, G5, G6).
Branch `feature/t3-chat-host-phase0`, in the checkout
`/Users/karthik/merge_conflicts/ticketry-main`. This plan continues
[the T3 chat host plan](2026-12-07-t3-chat-host-plan.md) (Phases 0–5, built)
and reopens its decision D7 and question Q2.

Revision 3 folds in three independent reviews of revision 1 (fit with the
code, safety of an unattended run, and whether another agent can follow it)
and two confirming reviews of revision 2.
File, function, table and command names were checked against commit
`5dd5a5c4`.

**Who this is for.** An agent working alone overnight, with nobody to ask.
Read sections 1 to 4 before touching anything. Section 3 is the list of things
you must never do; it outranks every other instruction here, including the
repository's `CLAUDE.md` and `AGENTS.md` where they conflict (rule 9 names the
conflicts). When this plan and the code disagree about how the code works,
trust the code and write the difference down in the results file (section 10).

**Size.** The whole plan is more than one night for one agent: Phases 2–5 on
this branch took about 22 hours of commits. The plan is ordered so that every
stopping point leaves the product working as it does today, and a later run
can pick up where this one stopped (section 4).

This is a phased plan, not an LLD. The build phase gets its own `LLD.html`
(section 7), as Phases 1–5 did.

**Background reading.** Six read-only maps of the code and of T3 Code 0.1.14
are in [`2026-12-09-t3-attached-server-maps/`](2026-12-09-t3-attached-server-maps/):
`ownership.md`, `server-writes.md`, `sign-in.md`, `t3-desktop.md`,
`frontend.md`, `conventions.md`. They cite files and lines. Read
`t3-desktop.md` and `sign-in.md` before the spike.

## 1 Goal

Today Ticketry runs chats on a T3 server it starts and owns (the "built-in
server": its own data home, port 47830, T3 0.1.14). Ticket chats therefore do
not appear in the user's own T3 Code app or on their phone.

Add a second mode, chosen in Settings: Ticketry signs in to the T3 server the
user's T3 Code app already runs (the "attached server") and runs chats there.
Ticket chats then appear in the user's normal T3 thread list, on the desktop
and on a phone they have already paired with T3 Code. The built-in server
stays the default and keeps working unchanged.

### Vocabulary

| Term | Meaning |
| --- | --- |
| Built-in server | The T3 server Ticketry starts and supervises. Phases 0–5. |
| Attached server | A T3 server on this Mac that Ticketry did not start: in practice the one T3 Code runs. |
| Stand-in server | A T3 server you start in a scratch home to test against. Section 5. |
| Pairing link | The one-time link T3 Code makes under **Settings > Sharing & access > Authorized clients > Create link**. Valid 5 minutes, used once. It carries a 12-character code. |
| Root sign-in | The bearer Ticketry gets by exchanging a pairing link. A secret. It lasts 30 days. |
| Install tag | 4 lowercase hex characters: the start of sha256 of the canonical data directory path. Tells two Ticketry installs apart on one server. (Two installs share a tag once in 65,536; accepted.) |
| Saved mode | What `server-mode.json` says now. |
| Launch mode | What `server-mode.json` said when this run of Ticketry started. It never changes during a launch. |
| Scratch root | The one folder outside the repository where everything you run tonight lives (rule 12). |

### Decisions

These are fixed. Do not reopen them overnight. LLD decisions continue from D-75.

| # | Decision | Why |
| --- | --- | --- |
| D8 | A second mode, "attached", beside the built-in server. Built-in stays the default. This reopens D7. | The user asked for one thread list. Keeping built-in means nothing that works today changes. |
| D9 | Ticketry signs in with a pairing link the user pastes. It never reads the server's data home, never runs the `t3` command against it, and never needs the server's pid. | T3 Code's desktop sign-in is a per-launch secret held in memory; nothing reusable is on disk. A pairing link is how T3's own **Add environment** works: read the descriptor, then `POST /oauth/token`. |
| D10 | Ticketry talks to the attached server only at `http://127.0.0.1:<port>`. It takes the port from the link and ignores the link's scheme and host. A link with no explicit port, or a port below 1024, is refused. | The attached server is on this Mac. Never send a sign-in or a code to another machine, or to whatever listens on 80 or 443. |
| D11 | Attached mode never starts, stops, restarts, installs or upgrades the server, and never signals a process. An attached launch never starts the built-in supervisor either. | It is the user's server. Two chat servers in one launch is the state every other rule assumes away. |
| D12 | Attached mode never writes `continueThreadsAfterServerUpdate` or any other server-wide setting, except its own per-run MCP entries (D13). | That setting would change the user's own chats. |
| D13 | In attached mode per-run MCP servers are named `tk<install tag>r<n>` (for example `tk3fa2r17`). Reconcile, cleanup and tombstones match only that exact prefix. Built-in mode keeps `ticketry-r<n>`. The name must keep `mcp__<name>__<tool>` within 64 characters for the longest tool a ticket run can be granted, for `n` up to 99999; slice S4 tests this. | Two Ticketry installs (development and release) can share one server. Today's names collide, and one install's reconcile would delete the other's live entries within 60 s. Providers are believed to cap tool names at 64 characters (not verified, Q19). A ticket run is granted every published tool (`allowed_provider_operations`); the longest is 45 characters, which leaves 12 for the name, and a longer, readable `ticketry-<tag>-r<n>` does not fit. |
| D14 | The attached server must report the `orchestrationProtocolVersion` of Ticketry's pin (`T3_PIN.protocol` in `pin.rs`, today 2). A `serverVersion` other than the pin's (today 0.1.14) is allowed with a visible warning. `databaseMigration` is not checked. Code and copy take both numbers from the pin, never from literals. | T3 Code (Beta) updates itself. The protocol number is what Ticketry's commands depend on; Ticketry never reads the database. An exact version pin would break Chat at every T3 update. |
| D15 | The mode and the root sign-in live in two files under `<data-dir>/chat-host/`, written like `phone-route.json` (mode 0600, temp file then rename). Not in the database. | The source is chosen synchronously at start, before the database is open. The sign-in is a secret and must not be reachable through GraphQL. Keychain storage is a follow-up (Q14). |
| D16 | The launch mode alone selects the host, with or without a sign-in record. It is read once per launch. A mode change applies the next time Ticketry starts. Connecting (the link exchange) happens at once. `TICKETRY_T3_EXECUTABLE` and the development endpoint file win over the mode file. | The chat source is decided once per launch. Live switching is a non-goal. Revision 1 let the record take part in the choice, which gave two servers in one launch. |
| D17 | See below. | Runs and their cleanups belong to the server they started on. |
| D18 | In attached mode **Settings > Phone** offers no pairing, device list, route or T3 Connect. It says the phone pairs with T3 Code itself. | Those commands would list and revoke the user's own devices and print the wrong port, home and binary. |
| D19 | Tests and the stand-in never use ports 3773–3783. `ticketry-chat-host` has no default search range: the attached host's constructor requires one, and an empty range disables the search. The literal `3773..=3783` appears in exactly one non-test place, a named constant in `ticketry-desktop/src/desktop/`, passed in at start. A unit test scans `studio/src-tauri/crates/**/*.rs` and fails if the range appears anywhere else outside comments and existing fixtures it lists by name. | 3773 and up are where the user's real T3 Code listens. One default away from a test dialling it is too close. |
| D20 | Every request that carries the root sign-in, or a session or code derived from it, is sent only after the descriptor on that origin has answered with the record's `environmentId` in the same poll or call. | T3 Code takes the first free port from 3773; another T3 server can hold the saved port after a restart. |

**D17 in full.**

- *Work that blocks* means, for this launch's server: an `agent_runs` row with
  `host = 't3_thread'`, `ended_at IS NULL`, and `t3_environment_id` NULL or
  equal to this launch's environment id (attached: the record's id; built-in:
  the id `runtime_record.rs` reads from Ticketry's own home; if neither is
  known, count every such row), including launches still prepared or leased in
  `runs_launch_effects`; and, only while the host is Ready, a
  `t3_cleanup_journal` row not yet confirmed for such a run. Rows of another
  environment never block.
- `set_mode`, Disconnect, and Connect with a link whose descriptor has a
  different `environmentId` from the saved record's are refused while work
  blocks. The Connect comparison is made before the link is exchanged, so the
  link is not spent.
- While the saved mode differs from the launch mode, every Chat launch is
  refused `chat_host_unavailable` with "Restart Ticketry to finish switching
  chat servers". So no run can start on the server being left.
- When the host is not Ready, pending cleanups do not block. They stay
  journalled and are retried only when that environment is next current. They
  are never run against another environment.

### Non-goals

- Switching modes without restarting Ticketry.
- An attached server on another machine.
- Moving existing chats from one server to the other.
- More providers or models in Chat (still Claude and Codex).
- Narrower per-purpose sessions on the attached server, and renewing the root
  sign-in before its 30 days end. Both are follow-ups; the spike records what
  they would need.
- The findings in [the implementation review](2026-12-09-t3-chat-host-implementation-review.md),
  except the one named in slice S1.
- Pushing, opening a pull request, deploying or even starting a Ticketry app.

## 2 What is already known

"Read" means seen in source. "Guess" means it still needs the spike.

**T3 Code's own server (read, from the app bundle; `t3-desktop.md`)**

- Port: `T3CODE_PORT` if set, otherwise the first free port from 3773 up. Bound
  to `127.0.0.1` unless the user chose network access.
- It is a child of the app, started with `--bootstrap-fd 3` and one JSON line of
  configuration on that descriptor (mode `desktop`, port, host, home, bootstrap
  secret). It exits when the app quits, and by itself when its parent changes.
- Descriptor: `GET /.well-known/t3/environment`, no sign-in. Fields
  `environmentId`, `serverVersion`, `orchestrationProtocolVersion`,
  `databaseMigration`, `label`, `platform`, `capabilities`.
- Pairing: `POST /oauth/token`, form-encoded, grant type token-exchange,
  `subject_token` = the code. The answer has `access_token`, `token_type`,
  `expires_in`, `scope`. Bearer sessions last 30 days.
- A signed-in client with `access:write` can make further pairing links with
  `POST /api/auth/pairing-token`, and cannot hand out a scope it lacks.
- **Add environment** accepts a pasted pairing URL. A second form exists for
  app links: `t3code://pair?pairingUrl=<url>`.
- `mcpServers` is a server-wide setting. A thread only switches a named server
  on or off (`toolOverrides`); it never defines one.
- `continueThreadsAfterServerUpdate` is a server setting, default true, with a
  per-project override.

**Ticketry (read)**

- Launch, watch, recovery and cleanup run behind `HostAccess`
  (`ticketry-chat-host/src/host_access.rs`; variants `Supervised` and the test
  `Fixed`). But `HostAccess::endpoint()` returns the concrete
  `Arc<SupervisedEndpoint>`, which holds a `ChatHostConfig` (always an
  executable): `thread_for_run` takes the run store from it and
  `mint_pairing_token` runs the `t3` command with it. About 26 signatures take
  that type. `settings_connection` issues sessions through the supervisor.
  `ChatRunHost::new` (public) takes `Arc<ChatHostSupervisor>`. So the attached
  host is a refactor plus a variant, not a variant alone (slice S5).
- On the desktop, `DesktopServiceState.chat_host` holds the supervisor;
  `ChatEndpointSource` (`agent_chat/state.rs`) has `Supervised` and `DevFile`;
  `start_chat_host` needs a `ChatHostConfig`; `phone_commands` and
  `agent_chat_host_restart` need a supervisor.
- `ChatHostExecutable::resolve` is not once-per-launch: it is called in
  `desktop/chat_host_runtime.rs`, twice in `desktop/chat_host_startup.rs`, and
  in `agent_chat/state.rs`. `stop_recorded_chat_host(data_dir, executable)`
  (`sidecar_process.rs`) needs the built-in executable path that `resolve`
  returns, and signals only a pid that runs that binary and listens on the
  configured port.
- Sessions come from the `t3` command against Ticketry's own home
  (`auth_session.rs`), in three scope sets. A chat view signs in with a
  pairing token from `t3 auth pairing create` (`chat_endpoint.rs`).
- Server writes: `server.updateSettings` for `continueThreadsAfterServerUpdate`
  (`settings_patch.rs`) and for `mcpServers` entries (`run_servers.rs`, prefix
  constant `PREFIX = "ticketry-r"`, number from the `t3_run_servers` table);
  `project.create` when no project has the folder's `workspaceRoot`
  (`t3_project.rs`); thread create, message dispatch, `run.interrupt`,
  `thread.tool-overrides.set`; and sessions in the server's auth store.
  Nothing archives or deletes a thread.
- A `401` (`AuthExpired`, `ws_ticket.rs`, `rpc_connection.rs`) goes back to
  the one caller. Nothing turns it into a host status today.
- The watch SQL (`live_runs`, `ended_runs` in `t3_watch_store.rs`) does not
  filter by environment. `ChatEndpoint::thread_for_run` (public trait,
  `chat_endpoint.rs`) returns `Option<String>`: a run on another environment,
  and a database error, both read as "no thread", which cleanup can take for
  "idle" (`run_threads.rs`, `run_cleanup.rs`; review finding P1), and which the
  page shows as "this run has no chat thread" (`agent_chat/control.rs`).
- The frontend decides whether Chat is usable from the built-in install
  status: `installBlocksChat` (`features/agent-chat/chatHostInstall.ts`) is
  true for every state except `installed` and `external`, and has six callers
  (`chatTabStates.ts`, `runHostOverrideModel.ts`, `ConversationComposer.tsx`,
  `ComposerHostSelect.tsx`, `PhoneUnavailable.tsx`, and the notes in
  `DefaultHostControl.tsx`).
- Host wording is in several files, not one: `chatTabStates.ts`,
  `ComposerHostSelect.tsx`, `runHostOverrideModel.ts`, `DefaultHostControl.tsx`,
  `launch-refusal/chatRefusal.ts`, `chatHostFailure.ts`, and the Rust user
  notice in `desktop/chat_host_runtime.rs`.
- A chat view's navigation lock is fixed to the endpoint it was built with
  (`agent_chat/view_builder.rs`).
- An unset default host resolves to Terminal only when no host is installed in
  `ChatHostSlot`; with a host installed and not ready, a Chat launch is refused
  `chat_host_unavailable` (`ticketry-launch`, `run_host_resolution.rs`).
  Automated launches get a 120 s grace counted from `ChatHostSlot::install`.
- The browser GraphQL adapter (`ticketry-dev-tools`) always runs a built-in
  supervisor and never reads the mode file.
- The overhaul runner (`studio/scripts/run-overhaul-tests.mjs`) picks up only
  `studio/src/test/overhaul*Acceptance.test.tsx`.
- `.scratch/` is tracked by git (57 files) and not ignored.

**Guesses the spike must settle** are the gates in section 5.

## 3 Rules for the agent (these outrank everything else)

**The user's own T3**

1. Never read, list or stat anything under `~/.t3`.
2. Never send any request to ports 3773–3783, and never to a port whose
   listener is not a pid you recorded tonight (rule 27). That includes the
   descriptor. This rule and rule 27 are about requests you or your scripts
   send to a T3 server. Servers that a section 9 test suite starts and dials
   inside its own process tree (`FakeServer`, the browser e2e stack) are
   outside them; rule 17 still applies to those.
3. Never run a `t3` binary except through your own wrapper (rule 13).
4. Never run `t3 service` in any form.
5. Never stop, signal or restart **T3 Code (Beta)** or any process you did not
   start. Do not list its command-line arguments: they can hold secrets.
6. Never execute, `open` or load anything inside
   `/Applications/T3 Code (Beta).app`. Reading the one file named in section 5
   is allowed.
7. The only run against the user's real T3 Code is the morning check
   (section 11), and the user does it.

**Other things on this Mac you must leave alone**

8. Data folders: `~/.config/ticketry`, `~/.config/ticketry-pocock`,
   `~/.config/ticketry-pocock.backup-2026-12-08`, and
   `~/.config/ticketry-development` except the one read in rule 14. A release
   build of Ticketry is running on the Pocock folder; do not stop it.
9. Commands you never run, even though `CLAUDE.md` or `AGENTS.md` ask for or
   mention them: `bun run e2e:verify` (it starts paid Codex agents, extra
   checkouts and a desktop app); `bun run dev`, `desktop:dev` (any flag),
   `desktop:dev:prod`, `web`, `web:dev`, `desktop:smoke*`,
   `test:e2e:desktop*`, `test:planner:desktop`, `desktop:build`, `release:*`,
   `desktop:deploy`, `deploy`. **No Ticketry desktop app is started tonight.**
   Desktop-only behaviour is proven by unit tests and listed for the morning
   check. Update the feature map by hand and say so in the results file.
10. Never call a `ticketry` or `ticketry-pocock` MCP tool: they write to the
    real data folders through the running app.
11. Processes: the T3 server on port 47313 (an earlier probe), the Open Drive
    node servers, and any process from `/Applications`. Never kill by name. To
    stop a server you started, take its pid from your own list (rule 27),
    confirm it is the listener on its port and that its executable is your
    scratch copy of `t3`, then signal that pid.

**How to run T3 safely**

12. Scratch root: one new, empty folder you make tonight with `mktemp -d`,
    inside your harness's scratchpad folder if it gives you one, otherwise
    under `$TMPDIR`; mode 0700. Never the scratchpad folder itself: it can
    hold earlier work, and on this Mac one such folder holds the binary and
    home of the T3 server on port 47313. Touch nothing there outside your own
    folder.
    Write its path on the first line of the results file. Every wrapper,
    scratch home, binary copy, secret file and server log lives there. Nothing
    that runs or holds state goes under the repository:
    `.scratch/t3-chat-host/phase-6/` is tracked by git and holds only
    `LLD.html`, `spike-results.md` and redacted evidence.
13. Write a wrapper script in the scratch root; the earlier one
    (`docs/plans/2026-12-07-t3-chat-host-phase0/probes/t3w.sh`) is the model
    but hard-codes another session's path. Yours must:
    - run the scratch copy of `t3` under `env -i`, copying only `PATH`, `USER`,
      `LOGNAME`, `SHELL`, `LANG`, `LC_ALL`, `TMPDIR` and `TERM`;
    - set `HOME`, `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and `T3CODE_HOME` to
      folders under the scratch root, and `T3CODE_TELEMETRY_ENABLED=false`;
    - pass `--base-dir` with the same home;
    - for any invocation that starts a server (`serve`, or any use of
      `--bootstrap-fd`), require `--port` with a value in 47340–47349 and add
      `--host 127.0.0.1`; a bootstrap line repeats the same port, host and
      home;
    - exit non-zero when the resolved home is not under the scratch root, when
      any argument is `service`, or when a server start lacks an in-range
      `--port`;
    - send a server's standard output to `/dev/null` and its standard error to
      a file under the scratch root. Neither is ever shown in a tool result.
14. The pinned binary to copy from is
    `~/.config/ticketry-development/ticketry-main-8d021e55efb2cd5f/chat-host/runtime/versions/0.1.14/`.
    Read only that `versions/0.1.14` folder there; the rest of that data folder
    holds credentials. The tree is read-only, so the copy needs
    `chmod -R u+w` before it can be deleted.
15. Stand-in servers use ports 47340–47349 and scratch homes, and are started
    only through the wrapper. Because of the wrapper's scratch `HOME`, their
    providers are signed out. **No provider turn is run tonight:** no test
    sends `message.dispatch` to a stand-in. If a turn does start answering,
    interrupt it, stop the stand-in and record it as a breach of this rule.
16. Never edit `~/.claude`, `~/.codex` or the user's `ticketry` MCP entries.
17. No Rust or frontend test that opens a connection may name a port in
    3773–3783. Connect and host tests take their origin from `FakeServer`
    (`test_support.rs`). Seven existing frontend fixtures use
    `http://127.0.0.1:3773` as a fake origin that is never dialled; do not copy
    it into anything that dials. Before each commit of S3, S5 and S9 run
    `grep -rnE '\b(377[3-9]|378[0-3])\b' studio/src-tauri/crates` and account
    for every hit (one exists before tonight).

**Secrets**

18. Never print or commit a bearer, a pairing code, a pairing link, a
    websocket ticket or a bootstrap secret. Keep every secret you obtain
    tonight one per line in `<scratch root>/secrets.txt`, mode 0600, written by
    the script that obtained it; scripts read it from there. No command whose
    output can contain one is shown in a tool result: capture it into a
    variable or that file inside the same script. Never use `curl -v`,
    `set -x` or `--nocapture` output unfiltered.
19. Before every commit run
    `git diff --cached | grep -F -f <scratch root>/secrets.txt` (skip while
    that file is empty) and
    `git diff --cached | grep -nE '#token=|wsTicket=|access_token|subject_token|Bearer [A-Za-z0-9]'`.
    Every hit must be a placeholder, a field name in code, or a test sentinel.
    In evidence also replace the descriptor's `label` and `platform` machine
    fields.
20. The root sign-in never reaches the page, a log line, an error message, a
    URL or a test snapshot. The pairing code is never placed in a URL, a log
    line or an error.
21. A browser, if you need one for G5, is Playwright's bundled Chromium with a
    new empty profile. Never the user's Chrome, the Chrome tools, or `open`.

**Disk and builds**

22. Use this checkout and its existing `target` folder. Do not create a
    worktree or a second target folder. Do not run `cargo clean`. Set
    `CARGO_INCREMENTAL=0`. `PATH` needs `/opt/homebrew/bin` and `~/.cargo/bin`.
23. About 19 GiB is free. Check before each large build. Under 8 GiB, delete
    test executables older than 90 minutes in
    `studio/src-tauri/target/debug/deps` and the `.dSYM` folders there, and run
    folders under `.ticketry-dev/e2e-results/` that you created tonight (after
    copying their `summary.md` into the evidence folder), and nothing else. If
    free space is still under 5 GiB, start no further build or test: go
    straight to step D and say so.

**Git and scope**

24. Commit on `feature/t3-chat-host-phase0`. Stage by explicit path only:
    never `git add -A`, `git add .`, `git add .scratch` or `git commit -a`.
    Never run `git clean`, `git reset --hard`, `git checkout -- <path>`,
    `git restore`, `git rebase`, `git push`, any `git stash`, or any
    `git worktree` command, and do not touch `main`. If a commit hook fails,
    fix the cause; never use `--no-verify`. Do not edit, stage, move or delete
    `docs/plans/2026-12-09-t3-chat-host-implementation-review.md`: another
    reviewer wrote it.
25. Commit subjects follow the branch:
    `type(scope): outcome sentence (Phase 6 S<n>)`. End each message with the
    Co-Authored-By trailer your own harness gives you. Take no screenshots of
    a running app. Never patch generated files. Never add a table to T3's
    database.

**When you are blocked**

26. If a permission is refused, do not work around it. Record it in the
    results file and move to the next slice that does not depend on it. If a
    gate fails, follow the "If it fails" cell for that gate. No failure of any
    kind is a reason to try the user's server.
27. Put a time limit on every long command. For every server you start,
    append `pid port home started-at` to `<scratch root>/servers.txt` at once,
    and start beside it a background timer that after 30 minutes (120 minutes
    for the spike's stand-in, so it is not stopped in the middle of a gate)
    signals that pid if it is still the listener on that port. Before the first request to
    a port, and again after any failed start, confirm with
    `lsof -nP -iTCP:<port> -sTCP:LISTEN -t` that the listener is your recorded
    pid; if it is not, send nothing and pick another port in 47340–47349.
28. Give any one failing command at most three fix attempts, then record it
    and move on. A failure that is in the baseline (step 0) is not yours and
    is not to be fixed.
29. Every helper or review agent you start gets this section verbatim, is
    read-only unless it is building frontend files for S7, and starts no
    process other than vitest.

## 4 Order of work and time

| Step | What | Ends, hours from start |
| --- | --- | --- |
| 0 | Set up: scratch root, tree check, baseline | 0:40 |
| A | Spike on a stand-in server; settle G4, G5, G6 (section 5) | 2:30, whatever its state |
| B | Write `LLD.html` (section 7) | 3:15 |
| C | Build slices in order S1 to S9 (section 6), committing each | start no new slice after 7:00 |
| D | Verify, independent review, clean up, results file (sections 9–10) | starts by 7:30; last commit by 9:00 |

The budget is 9 hours unless the message that started you gives another
number H: then "no new slice" is H − 2:00, step D starts at H − 1:30 and the
last commit is at H. Note the start time in the results file. Write the
results file as you go, not at the end.

**Step 0.**

1. Make the scratch root (rule 12).
2. `git status` should show only untracked files under `docs/plans/`: this
   plan, the maps folder beside it, and the implementation review. If this
   plan or the maps are untracked, commit those alone as
   `docs(plans): Phase 6 attached-server plan` and leave the review untracked.
   If anything else is modified, do not stash or reset: leave it, keep staging
   by path, and stop with a note in the results only if it overlaps a file in
   section 6.
3. Baseline: before any edit, run section 9 commands 1, 2, 4 and 5 at HEAD and
   save the failing test names to
   `.scratch/t3-chat-host/phase-6/evidence/baseline-failures.txt`. (Two
   failures in `statusStreamFeed.test.ts` are expected.) A failure is yours
   only if its name is not in that file.

**Stop lines.** Nothing before S7 lets a user choose attached mode, so
stopping after any of S1 to S6 leaves the product behaving as today.

- Never commit S7 (the Settings choice) without S5 and S6 behind it.
- If S5 is not committed when "no new slice" arrives, do not start S6 or S7:
  finish the Rust tests of what exists and go to step D.
- A slice in progress when step D is due is finished only if its tests are
  already passing. Otherwise save its changes as
  `.scratch/t3-chat-host/phase-6/evidence/in-progress-S<n>.patch`
  (`git diff -- <its paths>`, plus a copy of each new untracked file beside
  it) and commit that patch by path. If the tree then fails to compile or
  typecheck because of those changes, take out exactly them with
  `git apply -R` on the patch and by moving the slice's new files into that
  evidence folder (never restore, checkout, stash or clean: rule 24), so step
  D's commands run on what was committed. List the files in the results under
  "In progress". Never discard them.

**Cut order**, when time is short: S9 with the second sentence of
overhaul-940; the live test; the **Restart Ticketry** button; the version
warning row; browser e2e beyond one case for the Browser row; moving
`ConfirmStrip` (use the in-place confirm of `ChatHostReinstallConfirm.tsx`
instead); S8. Never cut S1, the D13 naming, D19, D20, or the Rust tests for
overhaul-939, -942 and -943.

**A slice is done when** its failing test was written first and now passes;
`cargo test -p ticketry-chat-host` and
`cargo test -p ticketry-desktop --features agent-chat` pass (baseline
excepted); `cargo check --locked -p ticketry --tests` and
`cargo check --locked -p ticketry-dev-tools` compile if a public signature
changed; `bun run typecheck` and the touched vitest files pass for a frontend
slice; rules 17 and 19 were run; it is committed; and the results file has
its line.

**Resuming on a later night.** A later run reads the results file, does
step 0 again, skips the spike if `spike-results.md` says Passed or Failed for
every gate (a gate marked Not settled is run again), and starts at the first slice not marked done.

## 5 Step A: the spike

### The stand-in server

Start a T3 server from your scratch copy of the pinned 0.1.14 binary, in a
scratch home, on a port in 47340–47349, through the wrapper.

First try it the way T3 Code does, in `desktop` mode: your test rig plays the
app. It makes the bootstrap secret, stays the server's parent, passes the one
JSON line on descriptor 3, gets an administrative bearer through the bootstrap
exchange, and then makes pairing links with `POST /api/auth/pairing-token`, as
the user will with **Create link**. `t3-desktop.md` gives the lines: launch
`main.cjs` 185069–185118 and 183958–183997, the bootstrap reader in `binCli`
7354–7457, the token derivation `main.cjs` 184445–184470, the exchange
`main.cjs` 187196–187273. The server side of all of this is also in your
scratch copy of the pinned binary (`strings`). Only if that is not enough, copy
`/Applications/T3 Code (Beta).app/Contents/Resources/app.asar` into the
scratch root and search the copy with `strings` or `grep -a`. Do not install,
download or `npx` any asar tool.

If a `desktop`-mode stand-in is not up 40 minutes after the spike began (1:20
on the clock), use
the ordinary one instead: `t3 serve` through the wrapper, links from
`auth pairing create` against the scratch home (its output is a secret: rule
18). Record that the desktop sign-in policy and cookie name were not
exercised; it goes on the morning list.

### Gates

| Gate | Question | Pass means | If it fails |
| --- | --- | --- | --- |
| G4 | Can Ticketry work the server with only a pairing link, over HTTP? | From a plain Rust or curl client with no `Origin` header: the descriptor reads; the link exchanges for a bearer whose `scope` is returned; that bearer mints a websocket ticket, opens `/ws`, reads the shell and settings, writes and removes one `mcpServers` entry, and creates a thread with `toolOverrides` (no message is dispatched). | Stop. Do not build attached mode. Do the fallback at the end of this section. |
| G5 | Can a chat view sign in and load a thread from this server? | The root sign-in makes a pairing token with `POST /api/auth/pairing-token`; a browser (rule 21) opening `<origin>/<environment>/<thread>#token=<token>` shows the thread, and the server does serve the web client over HTTP. Record the request body that worked (label, scopes, lifetime) and the smallest scope set that loads a thread and lets a message be typed. | Stop, as for G4. |
| G6 | Does the server stay usable across the things that happen to a user's server? | After the stand-in stops and starts again on the same home: the environment id is unchanged and the root sign-in still works, also when it comes back on a different port. A thread made by Ticketry's session shows in a second client's shell snapshot. | Build anyway. Record exactly what failed; make the matching state in section 8 say what really happens. |

A gate not settled when step A's time ends is written in `spike-results.md`
as "Not settled (out of time)", not "Failed". Tonight it is treated as
failed; a later run repeats the spike for it. A request that fails because a
rule 27 timer stopped the stand-in is not a gate failure: start the stand-in
again and repeat the step.

Also record, without gating on them:

- Which scopes a link needs. Start from `orchestration:read`,
  `orchestration:operate`, `settings:write`, `providers:manage`, `access:write`.
- From the client bundle (`client/assets/ConnectionsSettings-*.js` in your
  scratch copy): what **Create link** puts on the clipboard (which of the two
  link forms, and which origin in local-only mode), which permissions its
  picker has on by default, and the exact menu path and button names. Correct
  the copy in section 8 to match. If the bundle does not settle it, put it on
  the morning list as unproven.
- The cheapest authenticated read (S5 uses it to notice a revoked sign-in).
- What a `401` looks like after the session is revoked from the server side.
- Whether a session can be revoked over HTTP or RPC by its holder (Disconnect
  would use it).
- Whether a pairing token made with the root sign-in, then exchanged, gives a
  new 30-day session with the same scopes (renewal, a follow-up).
- Whether disabled per-run MCP entries show in T3's settings page.
- How long the shell snapshot takes; Ticketry's timeout is 5 s
  (`shell_snapshot.rs`), and an unreadable shell blocks ticket launches.

Evidence goes in `.scratch/t3-chat-host/phase-6/evidence/`, redacted (rules
18–19), with a short `spike-results.md` beside it: one row per gate, Passed or
Failed, and the command that showed it. Stop the stand-in when the spike ends.

### Fallback if G4 or G5 fails

Build S1 and this, nothing else of section 6, then go to step D: a **Copy
pairing link** button beside the QR code in **Settings > Phone**, which copies
the link the QR already encodes. The user pastes it into T3 Code's **Add
environment**, and Ticketry's built-in server then shows in T3 Code beside
their own. It is one small change in `features/phone-pairing`, with its
feature-map row and tests. The link is a secret: it goes to the clipboard and
nowhere else.

## 6 Step C: slices

Slices are numbered in build order. Each is one or a few commits, with its
tests, and leaves the built-in mode passing. File names are proposals; keep
one concern per file and stay under roughly 300–400 lines each. New Rust
exports go through `lib.rs` and into
`studio/src-tauri/tests/fixtures/public-api.txt`; refresh
`public-api-evidence.txt` only with
`UPDATE_PUBLIC_API=1 cargo test -p ticketry --test public_api_boundary_contract`
(`tests/public_api/README.md`), never by hand.

**S1 Runs belong to an environment.** Fix the review's P1 "cleanup can confirm
a thread it could not identify".

- `run_threads::thread_for_run` and `ChatEndpoint::thread_for_run` return a
  three-way answer: the thread; no chat thread; a thread on another
  environment. A database error is an error, never "none".
- Cleanup reports a run it could not identify as unconfirmed, never idle.
- The watch SQL in `t3_watch_store.rs` (`live_runs`, `ended_runs`) and the
  recovery queries filter by the current environment id.
- Runs of another environment are left as they are: never ended Lost, never
  cleaned.
- `agent_chat/control.rs` maps "another environment" to a typed refusal
  `otherServer`; `chatTabStates.ts` gains a state with the sentence in
  section 8 and no action.

**S2 Mode and sign-in records.** `server_mode.rs`: read and write
`<data-dir>/chat-host/server-mode.json` (`{"mode":"builtIn"|"attached"}`;
missing or unreadable means built-in). `attached_server_record.rs`: read, write
and delete `<data-dir>/chat-host/attached-server.json` (origin, environment id,
root sign-in, scopes, expiry = connect time plus `expires_in`, server version
when connected). Both 0600, temp file then rename, modelled on
`phone_route.rs`. The secret is held in the crate's `Secret` type
(`secret.rs`); the type written to disk is private to
`attached_server_record.rs`.

How the two combine at start (D16):

| Launch mode | Record | Result |
| --- | --- | --- |
| built-in | none or present | The built-in server. A record is kept, never read by the host, never contacted. |
| attached | present | The attached host. |
| attached | none | The attached host in `Off`. No built-in sidecar starts. Pasting a link makes it Ready without a restart. A Chat default is refused `chat_host_unavailable`, not sent to Terminal. |

**S3 Signing in over HTTP.**

- `pairing_link.rs`: parse a pasted link into port and code. Accept
  `http(s)://<host>:<port>/pair#token=<code>` and
  `t3code://pair?pairingUrl=<that URL, percent-encoded>`; the code is 12
  characters of `23456789ABCDEFGHJKLMNPQRSTUVWXYZ`. Refuse everything else,
  a link with no explicit port, and a port below 1024 (D10). If the spike
  found a different link form, follow the spike and record it.
- `attached_sign_in.rs`: descriptor, protocol check (D14), exchange, scope
  check, with a typed refusal for each failure in section 8.
- A session source for the rest of the crate that uses the root sign-in for
  every call. (Narrower sessions are a non-goal tonight.)
- Chat-view pairing tokens come from `POST /api/auth/pairing-token`, with the
  label `ticketry-chat-<install tag>`, a 5 minute lifetime and the scope set
  G5 recorded.
- Extend `FakeServer` (`test_support.rs`) with `/oauth/token` and
  `/api/auth/pairing-token`.
- A test serialises `Debug` and `Display` of every new type and error for a
  record holding a sentinel sign-in and asserts the sentinel is absent.

**S4 Names that carry the install tag.** `run_server_names.rs`: one place
that makes and matches run-server names, given a naming scheme (built-in:
`ticketry-r<n>`; attached: `tk<tag>r<n>`). `run_servers.rs`, the
reconcile pass, tombstones, child detection (`child_threads.rs`) and the tools
preamble (`run_tools_preamble.rs`) all go through it. The scheme comes from
the `HostAccess` variant, never from the mode file (the browser adapter never
reads the file).

- Test with two install tags against one fake server: neither removes,
  overwrites or interrupts the other's entries.
- Test D13's length rule over `allowed_provider_operations()`: at
  `n = 99999`, `mcp__tk<tag>r<n>__<tool>` is at most 64 characters for every
  tool. If a tool longer than 45 characters has been published and the test
  cannot pass, keep `tk<tag>r<n>`, assert the limit for the largest `n` it
  holds for, and put the failing tools and that `n` first on the morning
  checklist. Today's built-in `ticketry-r<n>` passes the same rule only up to
  `n = 99`; record that as a finding and do not change built-in naming
  tonight.
- Projects keep matching on `workspaceRoot`, so a ticket chat lands in the
  user's existing T3 project for that folder; that is intended.

**S5 The attached host.** First commit: a refactor with no behaviour change.
Give the endpoint a run store and a pairing-token source (the `t3` command, or
HTTP) in place of its `ChatHostConfig` field, so one endpoint type serves both
hosts and the `&SupervisedEndpoint` signatures stay; give `settings_access.rs`
a session source per variant; add a `ChatRunHost` constructor that does not
need a supervisor. The LLD may choose a private endpoint trait instead if the
code shows that is smaller, and says why. All existing chat-host tests pass
before the new variant is added.

Then `attached_host.rs`: the supervisor's counterpart for a server Ticketry
does not own, and `HostAccess::Attached`.

- It publishes host status and, while Ready, an endpoint. It has no spawn,
  stop, hold, install or restart path (D11), and skips `apply_host_settings`
  (D12).
- On the health cadence it reads the descriptor at the saved origin and
  re-reads the record, so a new link takes effect without a restart. When the
  descriptor's `environmentId` equals the record's it also, at most once a
  minute and on **Check again**, makes one authenticated read with the root
  sign-in (the cheapest the spike found). `AuthExpired` from any launch, watch,
  cleanup or settings connection is reported to the host through a new
  `HostAccess` method.
- D20: a different `environmentId` withdraws the endpoint and nothing bearing
  a credential is sent to that origin. A test: a `FakeServer` with another
  environment id on the saved port receives no `Authorization` header and no
  `/oauth/token` or websocket-ticket request.
- D19 is built in this slice, so it survives cutting S9: the attached host's
  constructor takes the search range, and D19's scan test is written here.
  Until S9 adds the named constant, the desktop passes an empty range and the
  scan test allows the literal nowhere outside its listed fixtures.
- Whenever the origin of the endpoint the host publishes differs from the one
  it published before (a new link on another port, or S9's search), close
  every chat view and let selection rebuild it on the new origin (the path
  `reset_agent_chat_for_page_load` uses). Never navigate an old view: its
  navigation lock is fixed to the old origin (`agent_chat/view_builder.rs`),
  and `route_guard.rs` would send it to a URL that lock denies. Test: a view
  built on port A is rebuilt after the record's origin changes to port B.
- Leave `ChatHostExecutable::resolve` unchanged. Read `server-mode.json` once
  per launch, in `begin_chat_host` (`desktop/chat_host_startup.rs`) and
  `AgentChatState::for_data_directory` (new `ChatEndpointSource::Attached`),
  and keep that launch mode in `DesktopServiceState`. Nothing else chooses a
  host from the mode file (D17's refusal while a switch is pending is built
  in S6 from a flag in memory). An attached launch installs the attached host
  in `ChatHostSlot` and never starts the built-in supervisor: `start_chat_host`,
  `DesktopInstallSupervision::after_installed` and `agent_chat_host_restart`
  check the launch mode first. `TICKETRY_T3_EXECUTABLE` and the development
  endpoint file win over the mode file.
- At the start of an attached launch, the built-in sidecar left from an
  earlier launch is stopped through the existing identity-checked
  `stop_recorded_chat_host`, with the executable from the unchanged `resolve`
  (`Installed` only), and only through it.
- `agent_chat_host_install_status` answers a new state `attached` in an
  attached launch, and the install commands refuse with a new
  `InstallRefusal`.

Files this slice changes, to be listed in the LLD: `chat_endpoint.rs`,
`host_access.rs`, `settings_access.rs`, `launch_service.rs`, `host_status.rs`,
`lib.rs`; on the desktop `desktop/service_state.rs`,
`desktop/chat_host_runtime.rs` (start, stop, the status relay,
`ChatHostAbsence`), `desktop/chat_host_startup.rs`,
`desktop/chat_launch_runtime.rs`, `agent_chat/state.rs`,
`agent_chat/commands.rs`, `agent_chat/install_commands.rs`,
`agent_chat/phone_commands.rs`.

Status mapping:

| Condition | Status |
| --- | --- |
| No record | `Off` |
| First poll not finished | `Starting` |
| Descriptor answers with the record's id, authenticated read works | `Ready` |
| Descriptor unanswered | `Unreachable` |
| Descriptor answers with another id | `Unreachable`, and S9's search runs; if the search finds no match (or S9 is not built), `Failed` with a new reason `serverChanged` |
| Protocol differs from the pin | `VersionMismatch` |
| `401` on the root sign-in | `Failed` with a new reason `signInExpired` |

Reasons that only make sense for an owned server (`SpawnFailed`,
`ExecutableChanged`, `HomeInUse`, `ManagedPolicy`, `GaveUp`) are never
produced. Add both new reasons to the serialization test in `host_status.rs`.

Tests: the radio switched during a built-in launch does not change which host
runs until restart, including an install that completes afterwards (Chat
launches are then refused: D17, S6). An automated launch
with the attached host Unreachable is refused `chat_host_unavailable` and
writes nothing.

**S6 Commands.** Tauri commands in `ticketry-desktop/src/agent_chat/`:

- `agent_chat_server_read` returns `{savedMode, launchMode, connection: null
  or {serverVersion, protocol, expiresAt}, hostStatus, blocking: {liveRuns,
  pendingCleanups}, overriddenBy: null or the environment override's name}`.
  It polls the host at once, so the page does not depend on an event it may
  have missed.
- `agent_chat_server_connect` takes the link and returns the new state or a
  typed refusal. It reads the descriptor before the exchange and enforces D17
  for a different environment without spending the link. The same
  `environmentId` replaces the sign-in in place.
- `agent_chat_server_set_mode` enforces D17 and owns D17's launch refusal.
  After writing the file it sets a switch-pending flag held in memory and
  shared with the installed chat host, in a built-in launch as well as an
  attached one: true while the saved mode differs from the launch mode, false
  when the user switches back. No launch path reads `server-mode.json`. While
  the flag is set, a Chat launch is refused `chat_host_unavailable`, before
  anything is sent to either server, where the launch asks whether the host
  can take it: `accepts_ticket_launches` for tickets
  (`ticketry-launch/src/run_host.rs`, `ChatRunHost` in `launch_service.rs`)
  and the `ready_host()` call in
  `ticketry-terminal/src/terminal/agent_run_create/launch.rs` for
  Conversations. Do not put it inside `ChatHostSlot::ready_host`: run
  termination (`ticketry-mcp/src/run_termination.rs`) uses that. Ending,
  watch and cleanup are unaffected. The page picks its sentence from
  `savedMode` differing from `launchMode`. Test, under overhaul-943: after
  `set_mode` a ticket launch and a Conversation launch are refused and write
  nothing; after switching back both are accepted.
- `agent_chat_server_disconnect`: (1) the D17 check; (2) if the host is Ready,
  with a 5 s limit, remove this install's `tk<tag>r*` entries and, if
  the spike found a revoke call, revoke the sessions labelled
  `ticketry-chat-<tag>` and the root session; (3) delete the record whether or
  not (2) worked; (4) close the chat views and clear their cookies. The answer
  says whether (2) ran.
- `agent_chat_host_restart` in an attached launch runs one poll now and never
  restarts anything.
- All answers use a page-facing type with no secret field. A test serialises
  every reply and every refusal for a record holding a sentinel sign-in and
  asserts the sentinel is absent.

Each new command is also added to `studio/src/runtime/desktopRuntime.ts`,
`studio/src/runtime/contract.ts`, `studio/src-tauri/build.rs`,
`studio/src-tauri/capabilities/studio-main.json`, the handler list in
`ticketry-desktop/src/desktop/run.rs`, the stubs in `agent_chat/unavailable.rs`,
`studio/src-tauri/tests/public_api/desktop_macro_exports.rs`, and
`tests/fixtures/public-api.txt` (two lines each: `ticketry-desktop|__cmd__<name>`
and `ticketry-desktop|__tauri_command_name_<name>`).

**S7 The Settings choice and the wording.** In a new folder
`studio/src/features/agent-chat/server-mode/`: the choice, the connect form,
its copy and its store, following section 8. Load the `interaction-design`
skill before building it, write the state table into the LLD, and run its
review checklist against the vitest-rendered states; do not launch the app,
and write "not seen on screen" in the results. Any helper agents for this
slice run on Opus (rule 29 applies to them).

- Reuse `SegmentedControl`, `SETTINGS_FIELD_CLASS`, `SettingsStatusLine`,
  `LiveStatusText` and `settingsButtonClass`. `ConfirmStrip` lives in
  `features/phone-pairing`; move it to `shared/ui` rather than importing
  across features.
- Install status does not gate Chat in an attached launch: add the state
  `attached` to `ChatHostInstallStatus` and its frontend type, make
  `installBlocksChat` false for it, and check each of its six callers
  (section 2). Do not reuse `external`: its copy names
  `TICKETRY_T3_EXECUTABLE`. Test: with install `notInstalled`, launch mode
  attached and host Ready, each caller offers Chat and shows no install state
  or **Download** button.
- Attached-mode wording goes in each place the wording lives (section 2):
  `chatTabStates.ts` (host unreached, off, unknown, the retry label),
  `ComposerHostSelect.tsx`, `runHostOverrideModel.ts`,
  `DefaultHostControl.tsx`, `launch-refusal/chatRefusal.ts`,
  `chatHostFailure.ts` (rows for `signInExpired` and `serverChanged`, with no
  restart action), `chatHostStatusPayload.ts`, and the Rust notice for
  `VersionMismatch` in `desktop/chat_host_runtime.rs`.
- Offer **Restart Ticketry** only if the app already has a relaunch call
  (look in `ticketry-desktop/src/app_updates/` and `desktop/lifecycle.rs`);
  otherwise the sentence alone.

**S8 Phone panel.** In an attached launch every phone command answers a new
reason `noChatHost.attached` without touching the server, and the panel shows
the D18 sentence in place of route, pairing and devices.

**S9 Finding the server again.** When the saved origin stops answering or
answers with a different environment id, read the descriptor on the ports of
the search range and adopt the first whose `environmentId` equals the
record's; save the new origin. The range is the constructor parameter of D19.
The desktop now passes the named constant of D19 instead of an empty range.
The view rebuild of S5 then applies. Test: a `FakeServer` that returns on
another port inside the test's own range is adopted.

## 7 Step B: the LLD

Write `.scratch/t3-chat-host/phase-6/LLD.html` with the `lld-html-authoring`
skill and its dark template, after the spike and before S1. Title
"T3 chat host · Phase 6 · LLD". Same sections as
`.scratch/t3-chat-host/phase-5/LLD.html`. Write these four in full: the file
change plan, decisions and deviations (from D-75), interaction states, build
order. The others (facts checked, reuse record, scope and preserved
boundaries, acceptance, open items) get a few lines each. Run the skill's HTML
checks and inspect it wide and narrow with Playwright's Chromium on the file
(rule 21). Commit it as `docs(lld): …`.

Reuse record, already answered (link an existing example for each in the LLD):

1. *Which existing module can do this?* Launch, watch, recovery and cleanup
   run behind `HostAccess`, but against the concrete `SupervisedEndpoint` and
   a supervisor-typed `ChatRunHost::new`; S5 widens both. The file-backed
   record follows `phone_route.rs`. The UI reuses the Settings primitives.
2. *What can be configuration or generated?* Nothing is generated: there is no
   database model, so no GraphQL. The mode is a two-value file.
3. *What is new?* Signing in over HTTP, a host monitor with no process to own,
   and names that carry an install tag.

## 8 Interaction states

Where: the "Chat host" block under **Settings > Conversations**. Above the
existing install panel, a radio group **Chat server** with two choices,
**Built into Ticketry** and **My T3 Code**. The install panel shows only when
the launch mode is built-in.

What is there today: the block assumes one server that Ticketry owns, and its
failure wording tells the user to restart a chat host they cannot see.

| State | What the user sees | What they can do |
| --- | --- | --- |
| Reading | "Checking the chat server…" after 1 s | Nothing yet; the choice is disabled |
| Built-in chosen, built-in running | The existing install panel, unchanged | As today |
| Overridden by environment | The choice disabled, with "Set by `TICKETRY_T3_EXECUTABLE`" (or the development endpoint file) | Nothing |
| My T3 Code, not connected | Three numbered steps: open T3 Code; under **Settings > Sharing & access > Authorized clients** choose **Create link**, name it Ticketry, leave the permissions on; paste the link here within 5 minutes. A field **Pairing link** | **Connect**, enabled once the field has text |
| Connecting | "Connecting to T3 Code…", the button reads **Connecting…** and is `aria-disabled` | Wait |
| Not a pairing link | Under the field: "That is not a T3 Code pairing link. It looks like `http://…/pair#token=…`." Focus returns to the field, the text is kept | Edit and retry |
| Link has no port | "This link has no port number. In T3 Code, create the link while it is set to this Mac only, then paste it here." | Paste another |
| Link expired or used | "That link has expired or was already used. Create a new one in T3 Code." | Paste another |
| Nothing answered | "T3 Code is not answering on this Mac. Open T3 Code, then try again." | **Connect** again |
| Not T3, or protocol differs | "This T3 Code version cannot run Ticketry chats yet (protocol *n*, needs *pin*)." | Switch back to built-in |
| Permissions missing | "The link is missing permissions: *list*. Create a new link with all permissions on." | Paste another |
| Connected, saved mode attached, launch mode built-in | "Connected to T3 Code *version*. Restart Ticketry to start using it." | **Restart Ticketry** if offered; **Disconnect** |
| Built-in chosen, launch mode attached | "Restart Ticketry to go back to the built-in server." | **Restart Ticketry** if offered |
| Connected and in use | "Chats run on your T3 Code server (T3 Code *version*)." | **Disconnect** |
| Connected, version differs from the pin | The line above, plus a warning: "Ticketry was tested with T3 Code *pin version*." | Carry on |
| Connected, under 7 days of sign-in left | The line above, plus "Ticketry's sign-in ends on *date*. Paste a new pairing link before then." and the connect form | Paste another |
| T3 Code not running | "T3 Code is not running. Open T3 Code; Ticketry reconnects by itself." Checked on the health cadence | **Check again** |
| A different server answers | "A different T3 server is answering on this Mac now. Open your T3 Code, or paste a new pairing link." | **Check again**; paste another |
| Sign-in no longer accepted | "T3 Code no longer accepts Ticketry's sign-in. Paste a new pairing link." The connect form shows again | Paste another; no restart needed |
| Switch, Disconnect or new server refused | When `blocking.liveRuns` is above 0: "End your *n* live chats first." When only `blocking.pendingCleanups` is: "Ticketry is still tidying up *n* ended chats on this server. Try again in a minute." Beside the control, which stays focusable | End them, or wait, then retry |
| Disconnect | Asked in place: **Disconnect** (danger) and **Keep**, focus on **Keep**, Escape keeps | See below |
| Browser | "Choosing a chat server needs the desktop app." | Nothing |

After Disconnect, when the server was tidied: "Disconnected. Remove 'Ticketry'
under Authorized clients in T3 Code to revoke its access." When it was not
reachable: "Disconnected. T3 Code was not running, so nothing was tidied
there. In T3 Code remove 'Ticketry' and any 'ticketry-chat-…' under Authorized
clients." (Drop the "remove" sentence if the spike found a revoke call and it
ran.)

Rules for all of them: every state change is announced through a live region
already on the page (the pattern in `ChatTabBody.tsx`); errors use an icon and
text, never colour alone; the field is a plain text input with autocomplete
off, cleared after **Connect**, and its value is never kept in a store or
logged; switching the radio saves at once, like the default-host control.

Elsewhere in an attached launch: the chat tab, composer note, run-host menu
and refusal toasts say "T3 Code is not running" where built-in says "Chat host
is not running", and offer **Check again**, never **Restart chat host**. While
the saved mode differs from the launch mode, Chat launches say "Restart
Ticketry to finish switching chat servers". A chat that ran on the other
server shows "This chat is on the other chat server. Switch back in Settings
to open it." **Settings > Phone** shows: "Your phone pairs with T3 Code
itself. In T3 Code, open Settings > Sharing & access."

## 9 Tests and acceptance

Write the failing test first for each behaviour.

**Acceptance cases** (add rows to `studio/docs/overhaul-acceptance.md`; test
names carry the id):

| Id | Case | Test |
| --- | --- | --- |
| overhaul-939 | A pasted link connects; after a restart a ticket Chat run starts on the attached server with a `tk<tag>r<n>` server and no write to `continueThreadsAfterServerUpdate`. | Rust, `ticketry-chat-host`, against `FakeServer` and `test_chat_ticket_fake`: write the mode and record files, build the host from the files twice (the restart), launch a ticket; assert the `mcpServers` key and that no `updateSettings` frame carries the setting. Plus `studio/src/test/overhaulChatServerAcceptance.test.tsx` for paste to Connected. |
| overhaul-940 | With the server down, a Chat launch is refused `chat_host_unavailable` with its usual ways out. When the server returns on another port, the next launch succeeds without a new link, and an open chat tab shows the thread again without a restart. | Rust, same file. If S9 is cut the row keeps only its first sentence. |
| overhaul-941 | A `401` on the root sign-in shows "paste a new pairing link"; a new link restores Chat without a restart. | Rust (the fake answers 401 to the authenticated read) plus vitest. |
| overhaul-942 | Two installs on one server: each one's reconcile and cleanup leave the other's entries and threads alone. | S4's Rust test. |
| overhaul-943 | D17: a mode change, Disconnect, or Connect to a different server with a live chat run is refused; the link is not spent. After a mode change, Chat launches are refused until restart, so the user can always switch back. With no live work the change applies at the next start, and the built-in sidecar is stopped only through the identity check. | Rust in `ticketry-desktop` (the commands and `chat_host_startup_tests.rs`). |
| overhaul-944 | In an attached launch the Phone panel calls no pairing or device command. | `overhaulPhonePairingAcceptance.test.tsx` plus `phone_commands_tests.rs`. |
| overhaul-945 | A protocol other than the pin's refuses to connect; another `serverVersion` with the pin's protocol connects with the warning. | Rust sign-in tests plus vitest. |
| overhaul-946 | In an attached launch with no chat host installed, Chat is offered in the composer, run-host menu and Default host, and no **Download** button appears. | vitest (S7). |

**Commands, in this order, before the last commit (1, 2, 4 and 5 also at the
baseline, step 0)**

1. `bun run typecheck`
2. `bun run --cwd studio test` (run vitest single-worker if the machine is busy)
3. `bun run --cwd studio build`
4. `bun run --cwd studio test:overhaul`
5. From `studio/src-tauri`: `cargo test -p ticketry-chat-host`;
   `cargo test -p ticketry-desktop --features agent-chat` (no name filter: the
   `desktop::chat_host_*` tests must run); `cargo test -p ticketry-launch`;
   `cargo test -p ticketry --test public_api_boundary_contract`;
   `cargo check --locked`; `cargo check --locked -p ticketry-dev-tools`;
   `cargo check --locked -p ticketry --tests`.
6. `bun run --cwd studio test:e2e:feature agent-chat`, then `settings`,
   `phone-pairing` and `ticket-chat-runs`; then
   `bun run --cwd studio test:e2e:features --check`. These use temporary data
   folders and no chat host.
7. `bun run reuse:check`

Commands 3, 6 and 7 have no baseline. A failure there in a file or feature
suite this work did not change is recorded as "not baselined" and is not
fixed.

**Optional live test** (first on the cut list after S9): an ignored test
modelled on the live tests under `studio/src-tauri/tests/`, placed where the
public API can drive it. It drives sign-in, the run-server entry and
`thread.create` against a stand-in and stops when the thread is accepted; no
message is dispatched and no turn is awaited. It repeats the two-tag test of
S4. It panics before any request unless its origin port is in 47340–47349 and
its data directory is under the scratch root, and it passes `47340..=47349` as
the search range. Its project folder is a new empty folder under the scratch
root, never this checkout. It starts no server: you start the stand-in through
the wrapper under rules 15 and 27 and pass its origin on the command line. Its
header gives the command and rules 12–15. Set its environment variables on
that one command line, never with `export`. Run it once, with a 15 minute
limit, and keep its redacted output as evidence.

**Feature map**, by hand, in the same commits as the behaviour: `agent-chat.md`
(new sub-features for the server choice and connect form, with their
state-table rows and `@case-` tags), `settings.md`, `phone-pairing.md`,
`ticket-chat-runs.md` (wording, the attached-mode gotchas, and that automated
launches are refused while T3 Code is closed). The browser has no chat host,
so most cells are `desktop-only:` with the unit test named.

## 10 Step D: finishing

1. Run a review that did not write the code: give a fresh read-only agent
   (rule 29) the diff since `5dd5a5c4` and this plan, and ask for defects
   only. Check specifically for: any path that could contact ports 3773–3783
   in a test, and any second place the range appears; any place the root
   sign-in or a pairing code could reach a log, an error, a URL or the page;
   any request bearing a credential that is not preceded by the environment id
   check; any reconcile or cleanup that matches a name outside its own prefix;
   any path that starts the built-in supervisor in an attached launch. Fix
   what is real.
2. Stop every server in `servers.txt` by rule 11. Then
   `lsof -nP -iTCP:47340-47349 -sTCP:LISTEN` must print nothing; paste that
   empty result into the results file. Confirm the scratch root's real path
   is not empty, not `/`, and not inside the repository or your home's
   top level. Do not delete it yet: rule 19's check of the last commit reads
   `secrets.txt`. If a server cannot be stopped, list its pid in the results
   under "Left behind" and go on; do not escalate.
3. Write `docs/plans/2026-12-09-t3-attached-server-results.md`:
   - the scratch root and the start time;
   - each gate, Passed or Failed, with the evidence file;
   - each slice: done, cut, in progress or blocked, with its commits;
   - every command of section 9 with its real result, failures quoted, and
     which were in the baseline;
   - every place the code differed from this plan and what you did;
   - anything refused, skipped or left behind;
   - what was not seen on screen;
   - the morning checklist of section 11, adjusted to what was built.
4. Stage the results file by path, run rule 19, and commit. Do not push.
5. Run `chmod -R u+w` on the scratch root you made and delete that one
   folder, never its parent. If anything cannot be deleted, add its path under
   "Left behind" in a second commit of the results file, checked with rule
   19's second grep.

## 11 The morning check (the user does this)

Nothing tonight touches the real T3 Code or starts the app, so these are
unproven until then.

1. Start the development app with Chat on. In **Settings > Conversations**
   choose **My T3 Code**. Look the page over: nothing was seen on screen
   overnight.
2. In T3 Code, make a link under **Settings > Sharing & access > Authorized
   clients** and paste it into Ticketry. Expect "Connected…". Note the T3 Code
   version shown and the date the sign-in ends (30 days on).
3. Restart Ticketry. Run a ticket with **Run in chat**, once with Claude and
   once with Codex, and have the agent call one Ticketry tool. Expect the chat
   to open in Ticketry and the same thread to appear in T3 Code and on the
   phone.
4. Quit T3 Code. Expect "T3 Code is not running". Open it again. Expect Chat
   to come back without a new link.
5. In T3 Code's settings, look at the MCP servers list. Expect only disabled
   `tk….r…` entries for live runs, and none after the runs end.
6. Switch back to **Built into Ticketry**, restart, and run a chat. Expect it
   to work as before.
7. Repeat steps 1 to 3 on a profile where the built-in chat host was never
   downloaded. Expect Chat to be offered and no **Download** button.

## 12 Open questions and risks

| # | Question | Default used tonight |
| --- | --- | --- |
| Q13 | Should attached mode refuse a T3 version other than the pin, or warn? | Warn (D14). |
| Q14 | Should the root sign-in go in the macOS keychain? | No: a 0600 file, in line with Q8. Follow-up. |
| Q15 | Should Ticketry offer to open T3 Code when it is not running? | No; it only says so. |
| Q16 | Is it acceptable that Chat works only while T3 Code is open? (T3's own `t3 service` keeps a server running, but the user would set that up; Ticketry never does.) | Yes. |
| Q17 | A link made while T3 Code is reached through a hostname (Tailscale, HTTPS) has no port. Should Ticketry search the local ports for it? | No: it is refused with a sentence saying how to make a local link. |
| Q18 | Should Ticketry renew its sign-in by itself before the 30 days end? | No: it warns in the last 7 days. Renewal is the first follow-up if the spike shows it works. |
| Q19 | Is the 64-character limit on provider tool names real for Claude and Codex as T3 runs them? If not, the run-server names can be the readable `ticketry-<tag>-r<n>`. | Assumed real (D13). |

Risks, none of them solved here:

- **The root sign-in is powerful.** It can operate every thread on the user's
  server and write its settings. A local process that can read the file, or
  answer on the saved port with the right environment id, could take it.
  Accepted under Q8; Q14 is the first improvement.
- **The sign-in lasts 30 days.** After that Chat stops in attached mode until
  a new link is pasted, and automated chat launches are refused meanwhile.
- **Automated launches are spent, not held.** With T3 Code closed and Chat as
  the default, each automated start or retry is refused `chat_host_unavailable`
  after the first 120 s of the launch. The user starts those runs by hand or
  sets the default to Terminal.
- **A large thread list.** Ticketry reads the whole shell snapshot with a 5 s
  limit, and refuses ticket launches while it cannot. A user's everyday server
  has far more threads than Ticketry's own.
- **Restart continuation stays on.** With `continueThreadsAfterServerUpdate`
  left at the user's value, a ticket's turn may resume after T3 Code restarts.
  The run is still live in Ticketry, so the watcher follows it; an ended run's
  turn is interrupted by cleanup as today. Not exercised tonight.
- **A fork is treated as the run's child.** If the user forks a ticket thread
  in T3 Code and the fork keeps the run's MCP server on, ending the run
  interrupts the fork too.
- **T3 updates itself.** A protocol change stops Chat in attached mode until
  Ticketry is updated; built-in mode is unaffected. The chat view's init
  script (`native/agent-chat/t3-chat-init.t3-0.1.14.js`) targets the 0.1.14
  client; on another T3 Code version the view's hidden chrome and shortcuts
  are untested.
- **Tool-name length.** If the 64-character limit is real, the built-in
  server's `ticketry-r<n>` already passes it only up to the 99th chat run of
  an install; that is not changed tonight. No provider turn runs tonight, so
  only the unit test of S4 and the morning check guard the attached names.
- **Entries in the user's settings.** Per-run MCP entries appear, disabled, in
  the user's T3 settings while a run is live. Cleanups left pending when T3
  Code is closed or disconnected can leave such entries behind.
- **Sessions left on the server.** Chat-view sign-ins made by Ticketry stay in
  T3 Code's Authorized clients until they expire or the user removes them,
  unless the spike finds a revoke call.
