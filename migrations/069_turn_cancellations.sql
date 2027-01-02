-- Migration 069: turn cancellations.
--
-- What the processes sharing this space agree on about one turn request, so
-- a cancel accepted in any of them reaches the turn wherever it runs. A
-- worker writes the row when it claims the request; `cancel_turn` writes it
-- when someone stops the turn. Both are single upserts, so a cancel lands
-- either before the claim (the turn never starts) or after it.
-- Rows unchanged for 7 days are deleted on the next write.
CREATE TABLE IF NOT EXISTS turn_cancellations (
    request_id  TEXT    PRIMARY KEY,
    claimed     INTEGER NOT NULL DEFAULT 0,  -- a worker started the turn
    finished    INTEGER NOT NULL DEFAULT 0,  -- that worker has let go of it
    cancelled   INTEGER NOT NULL DEFAULT 0,
    updated_at  INTEGER NOT NULL             -- Unix seconds
);

CREATE INDEX IF NOT EXISTS idx_turn_cancellations_updated
    ON turn_cancellations (updated_at);
