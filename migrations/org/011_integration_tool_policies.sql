-- What managers set per MCP tool of an integration, and the tools its server
-- last listed. Both are kept apart from `integrations` so a change never
-- touches `updated_at`, which closes open connections.
CREATE TABLE IF NOT EXISTS integration_tool_policies (
    integration_id  TEXT NOT NULL REFERENCES integrations(id) ON DELETE CASCADE,
    -- NULL is the integration's own setting; otherwise a space's tightening.
    space_id        TEXT REFERENCES spaces(id) ON DELETE CASCADE,
    tool_name       TEXT NOT NULL,
    policy          TEXT NOT NULL CHECK (policy IN ('allow', 'ask', 'block')),
    updated_at      DATETIME NOT NULL,
    -- A space can only tighten.
    CHECK (space_id IS NULL OR policy <> 'allow')
);

-- COALESCE so NULL space ids still collide.
CREATE UNIQUE INDEX IF NOT EXISTS idx_integration_tool_policies_tool
    ON integration_tool_policies(integration_id, COALESCE(space_id, ''), tool_name);
CREATE INDEX IF NOT EXISTS idx_integration_tool_policies_space
    ON integration_tool_policies(space_id);

-- The last successful tool listing per credential subject.
CREATE TABLE IF NOT EXISTS integration_tools (
    integration_id   TEXT NOT NULL REFERENCES integrations(id) ON DELETE CASCADE,
    -- '' is the shared credential, or an integration that needs none.
    subject_key      TEXT NOT NULL,
    subject_user_id  TEXT REFERENCES users(id) ON DELETE CASCADE,
    tool_name        TEXT NOT NULL,
    description      TEXT,
    read_only        INTEGER NOT NULL CHECK (read_only IN (0, 1)),
    seen_at          DATETIME NOT NULL,
    PRIMARY KEY (integration_id, subject_key, tool_name)
);
