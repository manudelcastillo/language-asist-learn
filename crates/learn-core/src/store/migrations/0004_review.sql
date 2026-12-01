CREATE TABLE concepts (
    id TEXT PRIMARY KEY,
    learning_id TEXT NOT NULL REFERENCES learnings(id) ON DELETE CASCADE,
    section_id TEXT REFERENCES sections(id) ON DELETE SET NULL,
    exercise_id TEXT REFERENCES exercises(id) ON DELETE SET NULL,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    note TEXT,
    status TEXT NOT NULL,
    source TEXT NOT NULL,
    reason TEXT,
    level INTEGER NOT NULL DEFAULT 0 CHECK (level BETWEEN 0 AND 5),
    due_on TEXT NOT NULL,
    reviewed_at TEXT,
    review_started_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_concepts_learning_id ON concepts(learning_id);
CREATE INDEX idx_concepts_section_id ON concepts(section_id);
-- Un concepto como mucho por ejercicio (la detección depende de ello).
CREATE UNIQUE INDEX idx_concepts_exercise_id ON concepts(exercise_id)
    WHERE exercise_id IS NOT NULL;
CREATE INDEX idx_concepts_due ON concepts(status, due_on);

CREATE TABLE concept_cards (
    id TEXT PRIMARY KEY,
    concept_id TEXT NOT NULL REFERENCES concepts(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    question TEXT NOT NULL,
    answer TEXT NOT NULL
);
CREATE INDEX idx_concept_cards_concept_id ON concept_cards(concept_id);

CREATE TABLE concept_reviews (
    id TEXT PRIMARY KEY,
    concept_id TEXT NOT NULL REFERENCES concepts(id) ON DELETE CASCADE,
    grade TEXT NOT NULL,
    level_before INTEGER NOT NULL,
    level_after INTEGER NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_concept_reviews_concept_id ON concept_reviews(concept_id);
