-- The file contains exactly one normal domain. The active marker must match
-- its identity at open; no file or request may supply a replacement identity.
PRAGMA user_version = 3;
CREATE TABLE domain (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    domain_id TEXT NOT NULL UNIQUE,
    restore_epoch INTEGER NOT NULL CHECK (restore_epoch >= 0),
    takeover_id TEXT NOT NULL UNIQUE,
    profile TEXT NOT NULL CHECK (profile = 'normal'),
    main_session TEXT NOT NULL UNIQUE,
    tx_head INTEGER NOT NULL DEFAULT 0 CHECK (tx_head >= 0),
    event_head INTEGER NOT NULL DEFAULT 0 CHECK (event_head >= 0),
    grant_revision INTEGER NOT NULL DEFAULT 1 CHECK (grant_revision > 0),
    visibility_epoch INTEGER NOT NULL DEFAULT 1 CHECK (visibility_epoch > 0),
    cursor_key BLOB NOT NULL DEFAULT (randomblob(32)) CHECK (length(cursor_key)=32)
) STRICT;

CREATE TABLE principals (
    principal TEXT PRIMARY KEY,
    domain_id TEXT NOT NULL REFERENCES domain(domain_id),
    credential_hash TEXT NOT NULL UNIQUE,
    capability TEXT NOT NULL CHECK (capability IN ('owner','manage_read','none','withdraw'))
) STRICT;

CREATE TABLE events (
    event_seq INTEGER PRIMARY KEY CHECK (event_seq > 0),
    tx_seq INTEGER NOT NULL CHECK (tx_seq > 0),
    stream TEXT NOT NULL CHECK (stream IN ('Main','Task','System')),
    task_id TEXT,
    execution_id TEXT,
    author TEXT NOT NULL DEFAULT 'Master' CHECK (author IN ('Master','Timer','Environment','Tool','Executor','Model')),
    corrects INTEGER REFERENCES events(event_seq) CHECK (corrects < event_seq),
    session_id TEXT NOT NULL REFERENCES domain(main_session),
    recorded_at TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('Append','Withdrawal','Call')),
    correlation_id TEXT NOT NULL CHECK(length(correlation_id)>0),
    source_id TEXT NOT NULL REFERENCES sources(source_id) DEFERRABLE INITIALLY DEFERRED,
    CHECK ((stream='Task' AND task_id IS NOT NULL AND length(task_id)>0)
        OR (stream!='Task' AND task_id IS NULL AND execution_id IS NULL)),
    CHECK (execution_id IS NULL OR length(execution_id)>0),
    UNIQUE (event_seq,tx_seq,source_id)
) STRICT;

CREATE TABLE sources (
    source_id TEXT PRIMARY KEY,
    origin INTEGER NOT NULL UNIQUE REFERENCES events(event_seq),
    actor TEXT NOT NULL REFERENCES principals(principal),
    content_revision INTEGER NOT NULL CHECK (content_revision = 1),
    visibility TEXT NOT NULL CHECK (visibility IN ('Available','Withdrawn')),
    withdrawal INTEGER UNIQUE REFERENCES events(event_seq),
    revision INTEGER NOT NULL DEFAULT 1 CHECK(revision>0),
    CHECK ((visibility='Available')=(withdrawal IS NULL))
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

CREATE INDEX events_correlation ON events(correlation_id, event_seq);
CREATE INDEX events_time ON events(recorded_at, event_seq);
CREATE INDEX events_stream ON events(stream,task_id,execution_id,event_seq);
CREATE INDEX events_source ON events(source_id,event_seq);
CREATE INDEX events_tx ON events(tx_seq,event_seq);
CREATE TABLE event_causes (
    event_seq INTEGER NOT NULL REFERENCES events(event_seq),
    cause INTEGER NOT NULL REFERENCES events(event_seq) CHECK (cause < event_seq),
    ordinal INTEGER NOT NULL,
    PRIMARY KEY (event_seq,cause), UNIQUE(event_seq,ordinal)
) STRICT;
CREATE TABLE source_dependencies (
    source_id TEXT NOT NULL REFERENCES sources(source_id),
    ordinal INTEGER NOT NULL,
    upstream TEXT NOT NULL REFERENCES sources(source_id) CHECK(source_id != upstream),
    rev INTEGER NOT NULL CHECK (rev>0),
    first_byte INTEGER NOT NULL CHECK(first_byte>=0),
    end_byte INTEGER NOT NULL CHECK(end_byte>first_byte),
    PRIMARY KEY(source_id,ordinal)
) STRICT;
CREATE INDEX dependencies_target ON source_dependencies(upstream);
CREATE TABLE stream_grants (
    scope TEXT PRIMARY KEY,
    allowed INTEGER NOT NULL CHECK (allowed IN (0,1))
) STRICT;
CREATE TABLE withdraw_grants (
    principal TEXT NOT NULL REFERENCES principals(principal),
    source_id TEXT NOT NULL REFERENCES sources(source_id),
    allowed INTEGER NOT NULL CHECK (allowed IN (0,1)),
    PRIMARY KEY(principal,source_id)
) STRICT;
CREATE TABLE withdraw_receipts (
    principal TEXT NOT NULL REFERENCES principals(principal),
    command_id TEXT NOT NULL CHECK(length(command_id)>0),
    source_id TEXT NOT NULL UNIQUE,
    reason TEXT NOT NULL CHECK(length(reason)>0),
    expected_rev INTEGER NOT NULL CHECK(expected_rev>0),
    tx_seq INTEGER NOT NULL UNIQUE,
    event_seq INTEGER NOT NULL UNIQUE,
    intent_digest TEXT NOT NULL CHECK(length(intent_digest)=64),
    PRIMARY KEY(principal,command_id),
    FOREIGN KEY(event_seq,tx_seq,source_id) REFERENCES events(event_seq,tx_seq,source_id)
) STRICT;

-- Each mutation is one canonical command, event and log receipt. Turns are
-- rebuilt from the ordered commands. A candidate is scoped to this turn.
CREATE TABLE turn_events (
    tx_seq INTEGER PRIMARY KEY REFERENCES receipts(tx_seq) DEFERRABLE INITIALLY DEFERRED,
    owner TEXT NOT NULL REFERENCES sources(source_id),
    revision INTEGER NOT NULL CHECK(revision>0),
    candidate TEXT UNIQUE,
    registration BLOB CHECK(registration IS NULL OR revision=1),
    proof TEXT NOT NULL CHECK(length(proof)=64),
    CHECK ((revision=1)=(candidate IS NOT NULL)),
    UNIQUE(owner,revision)
) STRICT;

-- Immutable call transitions. Each transition is the command receipt for one
-- transaction and points at its event and original input. No restart can
-- create a send capability from these rows.
CREATE TABLE call_receipts (
    tx_seq INTEGER PRIMARY KEY CHECK (tx_seq>0),
    event_seq INTEGER NOT NULL UNIQUE,
    source_id TEXT NOT NULL REFERENCES sources(source_id),
    ordinal INTEGER NOT NULL CHECK(ordinal>=0),
    generation INTEGER NOT NULL CHECK(generation>=0),
    principal TEXT NOT NULL REFERENCES principals(principal),
    command_id TEXT NOT NULL CHECK(length(command_id)>0),
    action TEXT NOT NULL CHECK(action IN ('prepare','begin','finish')),
    subject TEXT NOT NULL,
    body BLOB NOT NULL,
    proof TEXT NOT NULL CHECK(length(proof)=64),
    UNIQUE(principal, command_id),
    UNIQUE(action, subject),
    FOREIGN KEY(event_seq,tx_seq,source_id) REFERENCES events(event_seq,tx_seq,source_id)
) STRICT;
-- WP05 inputs own ordinal zero. Turn-backed calls share an input. Validate the
-- full, typed slot including role and ordinal against the receipt as well.
CREATE UNIQUE INDEX call_prepared ON call_receipts(source_id,ordinal,generation) WHERE action='prepare';
CREATE INDEX call_history ON call_receipts(source_id,ordinal,generation,tx_seq);

-- Distinct from object_refs: a log attachment, preview or ordinary backup read
-- must never confer read access to a protocol frame or a request checkpoint.
CREATE TABLE call_refs (
    tx_seq INTEGER NOT NULL REFERENCES call_receipts(tx_seq),
    role TEXT NOT NULL CHECK(role IN ('checkpoint','inspection','tools','wire','frames','output')),
    digest TEXT NOT NULL CHECK(length(digest)=64),
    length INTEGER NOT NULL CHECK(length>=0),
    format TEXT NOT NULL CHECK(format IN ('json','sse','utf8')),
    version INTEGER NOT NULL CHECK(version=1),
    PRIMARY KEY(tx_seq,role)
) STRICT;
CREATE INDEX call_object_usage ON call_refs(digest);
CREATE TABLE call_sources (
    tx_seq INTEGER NOT NULL REFERENCES call_receipts(tx_seq),
    ordinal INTEGER NOT NULL CHECK(ordinal>=0),
    upstream TEXT NOT NULL REFERENCES sources(source_id),
    rev INTEGER NOT NULL CHECK(rev>0),
    first_byte INTEGER NOT NULL CHECK(first_byte>=0),
    end_byte INTEGER NOT NULL CHECK(end_byte>first_byte),
    PRIMARY KEY(tx_seq,ordinal)
) STRICT;
CREATE INDEX call_source_usage ON call_sources(upstream);
