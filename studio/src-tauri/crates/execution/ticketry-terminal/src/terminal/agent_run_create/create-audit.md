## AgentRun / agent_run_create

- Generated capability attempted: Seaography rc.9 AgentRuns generated create (`agent_runs_create_one`), kept private by `register_entity!(…, mutation: false)`.
- Exact missing behavior: a chat run exists only as the result of a launch. Creating it means resolving provider, model and folder through launch authority; writing the AgentRun, its launch effect, its private `terminal_launch_material` row and the chat host's own rows (thread identity and the journaled `launch_thread` command) in one IMMEDIATE transaction; leasing the effect; and handing it to the chat host to send. A repeated `clientRequestId` must return the same run without writing, leasing or sending anything.
- Why `.graphql` selection/alias/adapter is insufficient: a caller cannot run authority, preparation or the lease, and must never supply a host, folder or identity.
- Why `ColumnOptions`, skips, guards, or `entity_filter` are insufficient: they shape one table's insert. The create spans four tables in one transaction and a send to another process.
- Why a database constraint/default and SeaORM lifecycle hooks are insufficient: hooks run per model and cannot resolve authority, compose the chat host's participant into the preparation transaction or lease the effect.
- Create-one safety: generated create stays private; the restricted create accepts only `clientRequestId`, `projectId`, `moduleId`, `provider`, `model` and `prompt`.
- Create-batch safety: private.
- Update safety: unchanged; `update_agent_run` remains the only public update.
- Delete safety: private.
- Smallest custom seam: `agent_run_create(input: AgentRunCreateInput!): AgentRuns!`. It is chat-only: there is no host field and no terminal branch. Terminal Conversations keep `terminal_session_create`, so terminal AgentRuns gain no second public create seam.
- SeaORM transaction/domain module used: `TerminalLaunchService::prepare_with_participant` (the one writer of `terminal_launch_material`) with the installed chat host's `LaunchPreparationParticipant`; the lease is claimed as a terminal launch claims it; `RunHost::start` on the composed `ChatHostSlot` sends and settles.
- Protected fields excluded: run identity, issue ownership, scope, host, status, lifecycle, timestamps, provider session, T3 environment and thread identities, folder and every launch-material field other than the resolved provider, model and prompt.
- Identity/scope binding: project and module are validated against the Work Item graph as an Instant launch is; the folder is the module's usable linked folder or the create is refused.
- Refusals: `chat_host_unavailable` ("Chat host is not running") when no chat host is installed or Ready, before anything is written; `invalid_input` for an empty prompt or a missing module; `chat_launch_rejected` with T3's message when T3 refuses the thread. A lost reply returns the run; chat-host recovery settles it.
- Why it returns the model: the generated `AgentRuns` output is the authoritative changed entity; no projection type is added.
- Drift/regression test: `tests/agent_run_create_graphql.rs` (host `t3_thread` in all three tables with one material row, reuse, empty slot, not Ready, empty prompt, refused thread); ticketry-chat-host's participant and recovery tests cover the journal and send.
- Registry entry, if this is genuinely non-CRUD: none; this is restricted AgentRun model CRUD, recorded in the terminal aggregate custom mutation audit.
