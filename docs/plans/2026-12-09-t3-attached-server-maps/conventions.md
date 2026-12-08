Abbreviations: PLAN = docs/plans/2026-12-07-t3-chat-host-plan.md; P0 = docs/plans/2026-12-07-t3-chat-host-phase0/README.md; ST = studio/src-tauri; CH = ST/crates/execution/ticketry-chat-host; LLD5 = .scratch/t3-chat-host/phase-5/LLD.html; SP = studio/package.json. Nothing was run, built or edited.

VERIFIED BY READING

(a) Outline of the existing plan
- Status header: revision, gate summary, branch, evidence link (PLAN:3-14). "Phased plan, not an LLD"; each build phase gets its own LLD.html (PLAN:20-22).
- Sections: 1 Goal with Decisions, Vocabulary, Non-goals (PLAN:24-56); 2 Shape (:66); 3 The three gates (:90); 4 Evidence (:102); 5 Phase 0, steps 0A/0B/0C, Exit, dated results (:170-395); 6 Phase 1 (:467); 7 Phase 2, subsections 7.1-7.6 plus Exit and "Size:" (:617-848); 8 Phase 3, with a dated status paragraph (:850, :929); 9 Chat tab interaction notes: what is there, state table, review checklist (:965-1040); 10 Phases 4 and 5 (:1056); 11 Open questions, Risks, Related work (:1088-1142); 12 and 13 "What changed in revision N" tables (:1149, :1169).
- Tables: decisions `# | Decision | Source`, D1-D7, no hyphen (PLAN:34-42). Gates `Gate | Question | Blocks | Status`, labels Passed/Changed/Split/Open (:96-100). Questions `# | Question | Default if unanswered`, answers added in bold with a date (:1092-1105).
- Slices S1-S7 are defined in each LLD's Build order as "S<n> <name> (~lines)" (LLD5:4362-4392), not in the plan. LLD decisions are hyphenated and cited as "Phase 3 LLD D-28" (PLAN:903).
- Acceptance ids: one row per case in studio/docs/overhaul-acceptance.md (:1041-1059); test names carry `[overhaul-938]` (studio/src/test/overhaulPhonePairingAcceptance.test.tsx:122); the runner globs `overhaul*Acceptance.test.tsx` (studio/scripts/run-overhaul-tests.mjs:7-9).
- LLDs: tracked in git at .scratch/t3-chat-host/phase-<n>/LLD.html with evidence/ beside. `lld-authority` is html and the title is "T3 chat host · Phase 5 · LLD" (LLD5:7-8); crumb "Ticketry · T3 chat host · Phase 5 · Packaging" (LLD5:559-560). Sections: File change plan, What changed in rev 2, Decisions and deviations, Facts checked, Interaction states, Reuse record, Scope and preserved boundaries, Build order, Acceptance, Open items (LLD5:257-537).

(b) Next free numbers
- D8 (PLAN:42), G4 (PLAN:100), Q13 (PLAN:1105), overhaul-939 (studio/docs/overhaul-acceptance.md:1059).
- LLD decisions reach D-74 in the phase-4 LLD; start at D-75.
- The new mode reopens D7 and Q2 (PLAN:42, :1095).

(c) Safety rules, verbatim. The plan has no single implementer-rules section; these are scattered.
- "Standing rule for the whole phase: **every** `t3` invocation, server and CLI alike, sets `T3CODE_HOME` to the scratch home. A CLI call without it talks to the user's real T3." (PLAN:176-178)
- "Stdout prints an admin sign-in credential (treat it as secret)." … "Pass `--base-dir` with `T3CODE_HOME` to every CLI call. Never run `t3 service install`." (PLAN:351-357)
- "**Stdout is secret.** It prints an admin sign-in URL. Log capture redacts it or drops stdout." (PLAN:641-642)
- "It must not log the rest of its environment." (PLAN:218)
- "They also write to it: Phase 0's Codex runs added a `trust_level = "trusted"` project entry for each run folder to the real `~/.codex/config.toml`, even with a scratch `T3CODE_HOME`" (PLAN:361-363)
- "Never add tables to T3's database." (PLAN:1140)
- "The wrapper must refuse any T3 home outside the scratch data directory." (CH/tests/live_sidecar.rs:9)
- "HOME must be scratch: the sidecar passes only HOME (not CLAUDE_CONFIG_DIR or CODEX_HOME) to t3 and its providers." (ST/tests/ticket_chat_acceptance_live.rs:14-15)
- Phase 0 practice: frames stored with bearer tokens, tickets and sign-in tokens replaced by placeholders (P0:23); identity records hold only a sha256 prefix of a credential (P0:26); `t3w.sh` exports the scratch home and exits 97 if it resolves under the real home (docs/plans/2026-12-07-t3-chat-host-phase0/probes/t3w.sh:2-5); spike leftovers were removed after the run (P0:601-603).

Live opt-in tests (all `--ignored`, "CI never runs it", sidecar left running)
- CH/tests/live_sidecar.rs:4-6: `TICKETRY_T3_LIVE_EXECUTABLE`, `TICKETRY_T3_LIVE_DATA_DIR`, `TICKETRY_T3_LIVE_PORT`; `cargo test -p ticketry-chat-host --test live_sidecar -- --ignored --nocapture`.
- CH/tests/pinned_t3_recovery.rs:6-9: adds `TICKETRY_T3_LIVE_BINARY`, `--features test-checkpoints`, `--test-threads=1`; kills only the port's listener when it is that binary (:23-24).
- ST/tests/chat_watch_live.rs:5-7 and ST/tests/agent_run_create_live.rs:5-7: `cargo test -p ticketry --test <name> -- --ignored --nocapture`.
- ST/tests/chat_host_g1_live.rs:5-9: adds `TICKETRY_G1_HOOK`, `TICKETRY_G1_PROVIDER`, `TICKETRY_G1_EVIDENCE`, and `TICKETRY_G1_T3_BINARY` (:17); a Codex round restores `~/.codex/config.toml` (:18-21).
- ST/tests/ticket_chat_acceptance_live.rs:7-11: scratch `HOME`, ports 47331..47336.
- CH/src/runtime_record.rs:329-334: `TICKETRY_T3_LIVE_ADOPT_HOME`, adoption of a running server.

Fakes
- CH/src/test_support.rs: `FakeT3` is a shell-script t3 covering serve, session issue/revoke, pairing create, exit-78 and race modes, with argv and env recorded (:21-57). `FakeServer` covers environment, ws-ticket, thread, shell, projects and /ws, with version, unhealthy and refuse-ws switches (:169-199, :348-351). `write_runtime_record` writes a record for adoption (:154-155).
- CH/src/test_chat_fake.rs:1-5: launchThread, message.dispatch, run.interrupt; refusal, lost reply, lost command, unreadable thread.
- CH/src/test_chat_ticket_fake.rs:1-7: settings and mcpServers, thread.create dedupe, tool overrides, refusals.
- CH/src/test_phone_fake.rs:1-3: pairing and session list/revoke, connect status.

Public API boundary test
- ST/tests/public_api_boundary_contract.rs:23-80. Exports are listed one `crate|exported_name` per line, sorted, in ST/tests/fixtures/public-api.txt (:1-2; chat host :75-130).
- `UPDATE_PUBLIC_API` refreshes only after the names file already matches (:44-66). It asserts 24 library roots (:33-37).
- Tauri command sites: handler list ST/crates/app/ticketry-desktop/src/desktop/run.rs:72, allowlist ST/build.rs:60, TS union studio/src/runtime/desktopRuntime.ts:38, macro leaves ST/tests/public_api/desktop_macro_exports.rs:55-82.

Capability guide
- Setting row: one `app_settings` row, a typed view, a named operation, an `EditorDefinition`; generator `bun run --cwd studio graphql:generate` (docs/guides/how-to-add-a-capability.md:26).
- The table (:24-30) has no row for Tauri commands or the chat host.

(d) Per-change checklist
1. `bun run typecheck` (package.json:42)
2. `bun run --cwd studio test` (SP:40); focused file list in docs/feature-map/agent-chat.md:55
3. `bun run --cwd studio build` (SP:35)
4. `bun run --cwd studio test:overhaul` (SP:54; AGENTS.md:143)
5. From studio/src-tauri: `cargo test -p ticketry-chat-host`; `cargo test -p ticketry-desktop --features agent-chat agent_chat`; the same with `install` (docs/feature-map/agent-chat.md:55); `cargo check --locked --manifest-path studio/src-tauri/Cargo.toml` (README.md:199); CI crate set at README.md:211-213
6. `bun run --cwd studio test:e2e:feature <id>`, then `bun run --cwd studio test:e2e:features --check` (AGENTS.md:17-20); update the feature-map entry in the same change (AGENTS.md:145)
7. `bun run reuse:check` (package.json:55); for a setting, `bun run --cwd studio graphql:generate` and `graphql:drift` (SP:57-58)
8. Native: `bun run --cwd studio test:native-agent-chat-view-frame` (SP:29); `bun run --cwd studio test:e2e:desktop:agent-chat` (SP:46); `bun run --cwd studio desktop:dev:test` (SP:16)

(e) Commit wording (git log --oneline -25)
- Form: `type(scope): outcome sentence (Phase N Sx[, review])`, e.g. "feat(chat-ticket): ticket runs start on the default host (Phase 3 S5)".
- Types: feat, fix, test, docs. Scopes: chat-host, chat-ticket, chat-tab, chat-view, chat-frontend, phone, lld, feature-map, execution.
- Bodies give cause then fix in prose and end with a Co-Authored-By trailer (5dd5a5c4, e715811b).

INFERRED
- Every existing safety rule assumes a scratch home; none permits contact with the user's own server, so the new plan needs an explicit user-granted rule.
- `t3w.sh` hard-codes a session scratchpad path (t3w.sh:3,6); an overnight agent must write its own wrapper.
- A new crate would change the 24-root assertion.
- Feature ids likely touched: agent-chat, ticket-chat-runs, phone-pairing, settings, conversations, startup-and-service-health (files in docs/feature-map/).
- The user's memory index says cargo and bun need PATH=/opt/homebrew/bin.

Unknowns the plan must settle by experiment
- Whether the fakes' adoption path matches a server Ticketry never spawned.
- The user's server version against the 0.1.14 the fakes hard-code (CH/src/test_support.rs:192).
- Whether LLD D-32..D-34 are reused across the Phase 3 and Phase 5 LLDs.
- Which suites pass today on this branch.