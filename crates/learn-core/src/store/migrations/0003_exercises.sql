CREATE TABLE exercises (
    id TEXT PRIMARY KEY,
    learning_id TEXT NOT NULL REFERENCES learnings(id) ON DELETE CASCADE,
    section_id TEXT REFERENCES sections(id) ON DELETE SET NULL,
    position INTEGER NOT NULL,
    title TEXT NOT NULL,
    goal TEXT NOT NULL,
    difficulty TEXT NOT NULL,
    status TEXT NOT NULL,
    kind TEXT,
    note TEXT,
    statement TEXT,
    image TEXT,
    workdir TEXT,
    install_command TEXT,
    test_command TEXT,
    run_command TEXT,
    timeout_seconds INTEGER,
    workspace_path TEXT,
    env_ready INTEGER NOT NULL DEFAULT 0,
    solution_revealed INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_exercises_learning_id ON exercises(learning_id);
CREATE INDEX idx_exercises_section_id ON exercises(section_id);

CREATE TABLE exercise_attempts (
    id TEXT PRIMARY KEY,
    exercise_id TEXT NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    passed INTEGER,
    exit_code INTEGER,
    timed_out INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL,
    output TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_exercise_attempts_exercise_id ON exercise_attempts(exercise_id);

CREATE TABLE exercise_messages (
    id TEXT PRIMARY KEY,
    exercise_id TEXT NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_exercise_messages_exercise_id ON exercise_messages(exercise_id);

CREATE TABLE exercise_reviews (
    id TEXT PRIMARY KEY,
    exercise_id TEXT NOT NULL REFERENCES exercises(id) ON DELETE CASCADE,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_exercise_reviews_exercise_id ON exercise_reviews(exercise_id);
