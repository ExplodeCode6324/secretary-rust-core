-- The file contains exactly one normal domain. The active marker must match
-- its identity at open; no file or request may supply a replacement identity.
PRAGMA user_version = 1;
CREATE TABLE domain (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    domain_id TEXT NOT NULL UNIQUE,
    restore_epoch INTEGER NOT NULL CHECK (restore_epoch >= 0),
    takeover_id TEXT NOT NULL UNIQUE,
    profile TEXT NOT NULL CHECK (profile = 'normal'),
    main_session TEXT NOT NULL UNIQUE,
    tx_head INTEGER NOT NULL DEFAULT 0 CHECK (tx_head >= 0),
    event_head INTEGER NOT NULL DEFAULT 0 CHECK (event_head >= 0),
    grant_revision INTEGER NOT NULL DEFAULT 1 CHECK (grant_revision > 0)
) STRICT;

CREATE TABLE principals (
    principal TEXT PRIMARY KEY,
    domain_id TEXT NOT NULL REFERENCES domain(domain_id),
    credential_hash TEXT NOT NULL UNIQUE,
    capability TEXT NOT NULL CHECK (capability IN ('owner','manage_read','none'))
) STRICT;

CREATE TABLE events (
    event_seq INTEGER PRIMARY KEY CHECK (event_seq > 0),
    tx_seq INTEGER NOT NULL CHECK (tx_seq > 0),
    stream TEXT NOT NULL CHECK (stream = 'Main'),
    session_id TEXT NOT NULL REFERENCES domain(main_session),
    recorded_at TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind = 'Append'),
    correlation_id TEXT NOT NULL UNIQUE,
    source_id TEXT NOT NULL REFERENCES sources(source_id) DEFERRABLE INITIALLY DEFERRED,
    UNIQUE (event_seq,tx_seq,source_id)
) STRICT;

CREATE TABLE sources (
    source_id TEXT PRIMARY KEY,
    origin INTEGER NOT NULL UNIQUE REFERENCES events(event_seq),
    actor TEXT NOT NULL REFERENCES principals(principal),
    content_revision INTEGER NOT NULL CHECK (content_revision = 1),
    visibility TEXT NOT NULL CHECK (visibility = 'Available')
) STRICT;

CREATE TABLE object_refs (
    source_id TEXT NOT NULL REFERENCES sources(source_id),
    role TEXT NOT NULL CHECK (role IN ('text','attachment')),
    digest TEXT NOT NULL CHECK (length(digest) = 64),
    length INTEGER NOT NULL CHECK (length >= 0),
    format TEXT NOT NULL CHECK (format IN ('utf8','binary')),
    version INTEGER NOT NULL CHECK (version = 1),
    PRIMARY KEY (source_id,role)
) STRICT;

CREATE TABLE read_grants (
    source_id TEXT PRIMARY KEY REFERENCES sources(source_id),
    principal TEXT NOT NULL REFERENCES principals(principal),
    revision INTEGER NOT NULL CHECK (revision > 0),
    allowed INTEGER NOT NULL CHECK (allowed IN (0,1))
) STRICT;

-- The synchronous receipt and its immutable command share one row. This
-- route only creates sources. Its success subject is the source itself.
CREATE TABLE receipts (
    principal TEXT NOT NULL REFERENCES principals(principal),
    command_id TEXT NOT NULL CHECK (command_id != ''),
    domain_id TEXT NOT NULL REFERENCES domain(domain_id),
    restore_epoch INTEGER NOT NULL,
    takeover_id TEXT NOT NULL,
    op TEXT NOT NULL CHECK (op = 'log.append'),
    args BLOB NOT NULL,
    intent_digest TEXT NOT NULL CHECK (length(intent_digest) = 64),
    tx_seq INTEGER NOT NULL UNIQUE,
    event_seq INTEGER NOT NULL,
    source_id TEXT NOT NULL UNIQUE,
    outcome TEXT NOT NULL CHECK (outcome = 'Committed'),
    PRIMARY KEY (principal,command_id),
    FOREIGN KEY (event_seq,tx_seq,source_id)
        REFERENCES events(event_seq,tx_seq,source_id)
) STRICT;
