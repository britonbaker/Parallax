-- Built-in Dioxus web GUI (ADR 0019): listener settings on `server`,
-- the `gui` rule kind in `grant_rules`, and local admin authentication tables
-- (`gui_users`, `gui_sessions`). Sessions are cleared on backup restore and
-- excluded from backup snapshots.

ALTER TABLE server ADD COLUMN gui_enabled BOOLEAN NOT NULL DEFAULT 1;
ALTER TABLE server ADD COLUMN gui_listen TEXT NOT NULL DEFAULT '127.0.0.1';
ALTER TABLE server ADD COLUMN gui_port INTEGER NOT NULL DEFAULT 20568;

-- Rebuild grant_rules so its CHECK constraint permits kind = 'gui'.
CREATE TABLE grant_rules_new (
    grant_id INTEGER NOT NULL REFERENCES grants (id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    kind TEXT NOT NULL,
    network_id INTEGER REFERENCES networks (id),
    service_id INTEGER REFERENCES services (id),
    host TEXT,
    PRIMARY KEY (grant_id, position),
    CHECK (
        (kind IN ('all_networks', 'internet', 'public_dns', 'gui')
            AND network_id IS NULL AND service_id IS NULL AND host IS NULL)
        OR (kind = 'network'
            AND network_id IS NOT NULL AND service_id IS NULL AND host IS NULL)
        OR (kind = 'service'
            AND network_id IS NULL AND service_id IS NOT NULL AND host IS NULL)
        OR (kind = 'host'
            AND network_id IS NULL AND service_id IS NULL AND host IS NOT NULL)
    )
);
INSERT INTO grant_rules_new (grant_id, position, kind, network_id, service_id, host)
    SELECT grant_id, position, kind, network_id, service_id, host FROM grant_rules;
DROP TABLE grant_rules;
ALTER TABLE grant_rules_new RENAME TO grant_rules;

CREATE TABLE gui_users (
    id INTEGER PRIMARY KEY,
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    password_gen INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE gui_sessions (
    token_hash TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES gui_users (id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);
CREATE INDEX gui_sessions_expires ON gui_sessions (expires_at);
