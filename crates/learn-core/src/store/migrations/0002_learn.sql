CREATE TABLE repos (
    id TEXT PRIMARY KEY,
    path TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    permission_granted_at TEXT,
    exclusions TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE technologies (
    id TEXT PRIMARY KEY,
    repo_id TEXT NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    name_key TEXT NOT NULL,
    kind TEXT NOT NULL,
    reason TEXT NOT NULL,
    evidence TEXT NOT NULL DEFAULT '[]',
    confidence TEXT NOT NULL,
    question TEXT,
    origin TEXT NOT NULL,
    status TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (repo_id, name_key)
);
CREATE INDEX idx_technologies_repo_id ON technologies(repo_id);

CREATE TABLE learnings (
    id TEXT PRIMARY KEY,
    technology TEXT NOT NULL,
    technology_id TEXT REFERENCES technologies(id) ON DELETE SET NULL,
    repo_id TEXT REFERENCES repos(id) ON DELETE SET NULL,
    language TEXT NOT NULL,
    repo_notes TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_learnings_technology_id ON learnings(technology_id);
CREATE INDEX idx_learnings_repo_id ON learnings(repo_id);

CREATE TABLE sections (
    id TEXT PRIMARY KEY,
    learning_id TEXT NOT NULL REFERENCES learnings(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    title TEXT NOT NULL,
    goal TEXT NOT NULL,
    concepts TEXT NOT NULL DEFAULT '[]',
    content TEXT,
    done INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_sections_learning_id ON sections(learning_id);

CREATE TABLE file_reads (
    id TEXT PRIMARY KEY,
    repo_id TEXT NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    operation TEXT NOT NULL,
    read_at TEXT NOT NULL
);
CREATE INDEX idx_file_reads_repo_id ON file_reads(repo_id);

CREATE TABLE ai_usage (
    id TEXT PRIMARY KEY,
    learning_id TEXT,
    repo_id TEXT,
    operation TEXT NOT NULL,
    model TEXT NOT NULL,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    cached_input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_ai_usage_learning_id ON ai_usage(learning_id);
CREATE INDEX idx_ai_usage_repo_id ON ai_usage(repo_id);
