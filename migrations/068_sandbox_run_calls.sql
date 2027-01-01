-- Completed nested tool calls of a sandboxed code run, kept so a failed run
-- can be resumed without repeating them.
--
-- `seq` counts a run's calls from 1. A run that passed the size limit is left
-- with one marker row (`seq` 0, no call) so that it cannot be resumed.
-- `created_at` is fixed-width UTC text, so it orders as a string.

CREATE TABLE sandbox_run_calls (
    run_id          TEXT    NOT NULL,
    seq             INTEGER NOT NULL,
    conversation_id TEXT    NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    agent_id        TEXT    NOT NULL,
    user_id         TEXT    NOT NULL,
    tool            TEXT,
    arguments       TEXT,
    result          TEXT,
    created_at      TEXT    NOT NULL,
    PRIMARY KEY (run_id, seq)
);

CREATE INDEX idx_sandbox_run_calls_conversation ON sandbox_run_calls (conversation_id);
