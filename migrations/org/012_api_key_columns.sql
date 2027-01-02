-- 002 created `api_keys` with `space_roles_json` and `scopes_json`, so the
-- `CREATE TABLE IF NOT EXISTS` of 003 did nothing, and the API key store
-- reads `space_roles` and `scopes`. Applied only where the old names are
-- still there.

ALTER TABLE api_keys RENAME COLUMN space_roles_json TO space_roles;
ALTER TABLE api_keys RENAME COLUMN scopes_json TO scopes;
