-- Synthetic subset of the pre-upgrade Runs schema.
CREATE TABLE agent_runs (
  id TEXT PRIMARY KEY,
  host TEXT NOT NULL,
  closed_at TEXT,
  ended_at TEXT,
  t3_environment_id TEXT,
  conversation_title TEXT,
  t3_thread_id TEXT
);

INSERT INTO agent_runs VALUES
  ('eligible-ticket', 't3_thread', '2026-12-01T10:00:00Z', '2026-12-01T10:00:00Z', 'local-fixture', 'Fixture ticket', 'thread-ticket'),
  ('eligible-conversation', 't3_thread', '2026-12-02T10:00:00Z', '2026-12-02T10:00:00Z', 'local-fixture', 'Fixture conversation', 'thread-conversation'),
  ('closed-terminal', 'terminal', '2026-12-01T10:00:00Z', '2026-12-01T10:00:00Z', NULL, NULL, NULL),
  ('ended-open-chat', 't3_thread', NULL, '2026-12-01T10:00:00Z', 'local-fixture', 'Open chat', 'thread-open'),
  ('closed-without-thread', 't3_thread', '2026-12-01T10:00:00Z', '2026-12-01T10:00:00Z', 'local-fixture', 'Unassigned chat', NULL),
  ('closed-other-host', 't3_thread', '2026-12-01T10:00:00Z', '2026-12-01T10:00:00Z', 'remote-fixture', 'Remote chat', 'thread-remote'),
  ('closed-missing-host', 't3_thread', '2026-12-01T10:00:00Z', '2026-12-01T10:00:00Z', NULL, 'Unbound chat', 'thread-unbound');
