CREATE TABLE account (id TEXT PRIMARY KEY) STRICT;
INSERT INTO account (id) VALUES ('local');

CREATE TABLE workspace (
    account_id TEXT NOT NULL REFERENCES account (id) ON DELETE CASCADE,
    id         TEXT NOT NULL,
    path       TEXT NOT NULL,
    name       TEXT NOT NULL,
    opened_at  INTEGER NOT NULL,
    PRIMARY KEY (account_id, id),
    UNIQUE (account_id, path)
) STRICT;

CREATE TABLE thread (
    account_id       TEXT NOT NULL,
    workspace_id     TEXT NOT NULL,
    id               TEXT NOT NULL,
    title            TEXT NOT NULL,
    provider         TEXT NOT NULL,
    provider_session TEXT,
    status           TEXT NOT NULL CHECK (status IN ('running', 'done', 'failed', 'stopped')),
    updated_at       INTEGER NOT NULL,
    PRIMARY KEY (account_id, workspace_id, id),
    FOREIGN KEY (account_id, workspace_id) REFERENCES workspace (account_id, id) ON DELETE CASCADE
) STRICT;

CREATE TABLE message (
    account_id   TEXT NOT NULL,
    workspace_id TEXT NOT NULL,
    thread_id    TEXT NOT NULL,
    seq          INTEGER NOT NULL,
    role         TEXT NOT NULL CHECK (role IN ('user', 'agent', 'tool', 'error', 'usage')),
    body         TEXT NOT NULL,
    path         TEXT,
    at           INTEGER NOT NULL,
    PRIMARY KEY (account_id, workspace_id, thread_id, seq),
    FOREIGN KEY (account_id, workspace_id, thread_id)
        REFERENCES thread (account_id, workspace_id, id) ON DELETE CASCADE
) STRICT;
