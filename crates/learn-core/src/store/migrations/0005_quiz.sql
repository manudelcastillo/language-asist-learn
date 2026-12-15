ALTER TABLE sections ADD COLUMN code_exercises INTEGER NOT NULL DEFAULT 0;
-- Quien ya tenía ejercicios de código los sigue viendo.
UPDATE sections SET code_exercises = 1
    WHERE EXISTS (SELECT 1 FROM exercises e WHERE e.section_id = sections.id);

CREATE TABLE quiz_rounds (
    id TEXT PRIMARY KEY,
    section_id TEXT NOT NULL REFERENCES sections(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_quiz_rounds_section_id ON quiz_rounds(section_id);

CREATE TABLE quiz_questions (
    id TEXT PRIMARY KEY,
    round_id TEXT NOT NULL REFERENCES quiz_rounds(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    prompt TEXT NOT NULL,
    concept TEXT NOT NULL,
    options TEXT NOT NULL, -- JSON [{"text": …, "why": …}]
    best INTEGER NOT NULL
);
CREATE INDEX idx_quiz_questions_round_id ON quiz_questions(round_id);

CREATE TABLE quiz_attempts (
    id TEXT PRIMARY KEY,
    round_id TEXT NOT NULL REFERENCES quiz_rounds(id) ON DELETE CASCADE,
    answers TEXT NOT NULL, -- JSON [índice elegido por pregunta]
    correct INTEGER NOT NULL,
    total INTEGER NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_quiz_attempts_round_id ON quiz_attempts(round_id);
