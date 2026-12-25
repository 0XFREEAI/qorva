CREATE TABLE settings(
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    policy TEXT NOT NULL,
    clock INTEGER NOT NULL
) STRICT;
CREATE TABLE budgets(
    period INTEGER PRIMARY KEY,
    reserved INTEGER NOT NULL DEFAULT 0 CHECK(reserved >= 0),
    settled INTEGER NOT NULL DEFAULT 0 CHECK(settled >= 0),
    held_fees INTEGER NOT NULL DEFAULT 0 CHECK(held_fees >= 0),
    paid_fees INTEGER NOT NULL DEFAULT 0 CHECK(paid_fees >= 0)
) STRICT;
CREATE TABLE operations(
    number INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    body TEXT NOT NULL,
    closed INTEGER NOT NULL CHECK(closed IN (0,1))
) STRICT;
CREATE INDEX open_operations ON operations(closed,number);
CREATE TABLE nonces(nonce INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE) STRICT;
CREATE TABLE signatures(signature TEXT PRIMARY KEY, id TEXT NOT NULL UNIQUE) STRICT;
CREATE TABLE events(
    id TEXT NOT NULL REFERENCES operations(id),
    sequence INTEGER NOT NULL,
    at INTEGER NOT NULL,
    request TEXT NOT NULL,
    phase TEXT NOT NULL,
    PRIMARY KEY(id,sequence),
    UNIQUE(id,request)
) STRICT;
