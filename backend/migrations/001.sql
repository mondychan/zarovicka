CREATE TABLE customers (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(name) > 0),
    ico TEXT NOT NULL,
    address TEXT NOT NULL,
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0,1))
) STRICT;

CREATE TABLE settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    name TEXT NOT NULL DEFAULT '',
    ico TEXT NOT NULL DEFAULT '',
    address TEXT NOT NULL DEFAULT '',
    timezone TEXT NOT NULL DEFAULT 'Europe/Prague',
    last_customer_id INTEGER REFERENCES customers(id)
) STRICT;
INSERT INTO settings(id) VALUES (1);

CREATE TABLE customer_rates (
    id INTEGER PRIMARY KEY,
    customer_id INTEGER NOT NULL REFERENCES customers(id),
    applied_at INTEGER NOT NULL,
    rate INTEGER NOT NULL CHECK (rate BETWEEN 0 AND 1000000000)
) STRICT;
CREATE INDEX rates_at ON customer_rates(customer_id, applied_at DESC, id DESC);

CREATE TABLE work_entries (
    id INTEGER PRIMARY KEY,
    customer_id INTEGER NOT NULL REFERENCES customers(id),
    started_at INTEGER NOT NULL CHECK (started_at >= 0),
    ended_at INTEGER CHECK (ended_at > started_at),
    note TEXT NOT NULL,
    rate INTEGER NOT NULL CHECK (rate BETWEEN 0 AND 1000000000),
    cancelled INTEGER NOT NULL DEFAULT 0 CHECK (cancelled IN (0,1)),
    version INTEGER NOT NULL DEFAULT 1 CHECK (version > 0),
    CHECK (cancelled = 0 OR ended_at IS NOT NULL)
) STRICT;
CREATE UNIQUE INDEX active_customer ON work_entries(customer_id) WHERE ended_at IS NULL;
CREATE INDEX work_by_customer ON work_entries(customer_id, started_at DESC, id DESC);
CREATE INDEX work_by_date ON work_entries(started_at DESC, id DESC);
CREATE INDEX work_by_end ON work_entries(ended_at) WHERE cancelled = 0;

CREATE TABLE work_revisions (
    id INTEGER PRIMARY KEY,
    entry_id INTEGER NOT NULL REFERENCES work_entries(id),
    changed_at INTEGER NOT NULL,
    actor TEXT NOT NULL,
    previous_entry TEXT NOT NULL
) STRICT;
CREATE INDEX revisions_by_entry ON work_revisions(entry_id, id DESC);
