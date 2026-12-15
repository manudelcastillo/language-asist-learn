//! Contrato del IPC con la UI: nombres exactos de las claves JSON que espera
//! `ui/src/api/types.ts`. Si este test falla, hay que cambiar también la UI.

use learn_core::ai::{AiError, ModelInfo, Usage};
use learn_core::exercise_fs::{FileContent, FileNode, NodeKind};
use learn_core::exercises::{
    Attempt, AttemptKind, ChatMessage, Difficulty, Exercise, ExerciseDetail, ExerciseKind,
    ExerciseStatus, MessageRole, Review,
};
use learn_core::explore::ExploreProgress;
use learn_core::learnings::{
    Direction, Learning, LearningDetail, Section, StartLearning, StartedLearning,
};
use learn_core::ops::{
    AppEvent, Operation, OperationError, OperationKind, OperationStage, OperationStatus,
};
use learn_core::profile::{KnownLanguage, LearnerProfile, LearnerProfileInput, Level};
use learn_core::repos::{FileRead, Repo};
use learn_core::runner::{DockerReport, DockerStatus, ImagesUsage};
use learn_core::settings::{AiSettings, AppSettings, ProviderKind, UiLanguage};
use learn_core::technologies::{Confidence, TechKind, TechOrigin, TechStatus, Technology};
use learn_core::{ConnectionReport, Error};
use serde_json::json;
use uuid::Uuid;

#[test]
fn app_settings_keys_match_ui_types() {
    let settings = AppSettings {
        ui_language: UiLanguage::Es,
        content_language: Some(UiLanguage::En),
        ai: AiSettings {
            provider: ProviderKind::OpenAi,
            model: Some("gpt-x".into()),
            anthropic_base_url: "https://a.test".into(),
            openai_base_url: "https://o.test/v1".into(),
            ollama_base_url: "http://l.test:11434".into(),
        },
        workspace_dir: Some("~/estudio".into()),
    };
    assert_eq!(
        serde_json::to_value(&settings).unwrap(),
        json!({
            "uiLanguage": "es",
            "contentLanguage": "en",
            "ai": {
                "provider": "openai",
                "model": "gpt-x",
                "anthropicBaseUrl": "https://a.test",
                "openaiBaseUrl": "https://o.test/v1",
                "ollamaBaseUrl": "http://l.test:11434"
            },
            "workspaceDir": "~/estudio"
        })
    );
    let unset = AppSettings {
        content_language: None,
        ai: AiSettings {
            model: None,
            ..AiSettings::default()
        },
        ..AppSettings::default()
    };
    let value = serde_json::to_value(&unset).unwrap();
    assert_eq!(value["contentLanguage"], json!(null));
    assert_eq!(value["ai"]["model"], json!(null));
    for (kind, id) in [
        (ProviderKind::Anthropic, "anthropic"),
        (ProviderKind::OpenAi, "openai"),
        (ProviderKind::Ollama, "ollama"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(id));
    }
}

#[test]
fn learner_profile_keys_match_ui_types() {
    let id = Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap();
    let profile = LearnerProfile {
        id,
        data: LearnerProfileInput {
            known_languages: vec![KnownLanguage {
                name: "Rust".into(),
                level: Level::Expert,
            }],
            years_experience: Some(9),
            project_kinds: "pk".into(),
            learning_preferences: "lp".into(),
            notes: "n".into(),
        },
        updated_at: "2026-01-01T00:00:00Z".into(),
    };
    // La entrada va aplanada junto a `id` y `updatedAt`.
    assert_eq!(
        serde_json::to_value(&profile).unwrap(),
        json!({
            "id": "11111111-1111-4111-8111-111111111111",
            "knownLanguages": [{"name": "Rust", "level": "expert"}],
            "yearsExperience": 9,
            "projectKinds": "pk",
            "learningPreferences": "lp",
            "notes": "n",
            "updatedAt": "2026-01-01T00:00:00Z"
        })
    );
    for (level, id) in [
        (Level::Beginner, "beginner"),
        (Level::Intermediate, "intermediate"),
        (Level::Advanced, "advanced"),
        (Level::Expert, "expert"),
    ] {
        assert_eq!(serde_json::to_value(level).unwrap(), json!(id));
    }
}

#[test]
fn connection_report_and_model_info_keys_match_ui_types() {
    let report = ConnectionReport {
        model_found: false,
        models_count: 4,
    };
    assert_eq!(
        serde_json::to_value(report).unwrap(),
        json!({"modelFound": false, "modelsCount": 4})
    );
    let models = vec![
        ModelInfo {
            id: "m-1".into(),
            display_name: Some("Modelo 1".into()),
        },
        ModelInfo {
            id: "m-2".into(),
            display_name: None,
        },
    ];
    assert_eq!(
        serde_json::to_value(&models).unwrap(),
        json!([
            {"id": "m-1", "displayName": "Modelo 1"},
            {"id": "m-2", "displayName": null}
        ])
    );
}

#[test]
fn usage_keys_match_ui_types() {
    let usage = Usage {
        input_tokens: 1,
        cached_input_tokens: 2,
        output_tokens: 3,
    };
    assert_eq!(
        serde_json::to_value(usage).unwrap(),
        json!({"inputTokens": 1, "cachedInputTokens": 2, "outputTokens": 3})
    );
    // Los usos guardados antes de existir la caché siguen leyéndose.
    let old: Usage = serde_json::from_value(json!({"inputTokens": 4, "outputTokens": 5})).unwrap();
    assert_eq!(
        old,
        Usage {
            input_tokens: 4,
            cached_input_tokens: 0,
            output_tokens: 5,
        }
    );
}

fn uuid(n: u8) -> Uuid {
    let digit = char::from(b'0' + n);
    let hex = |len: usize| digit.to_string().repeat(len);
    Uuid::parse_str(&format!(
        "{}-{}-4{}-8{}-{}",
        hex(8),
        hex(4),
        hex(3),
        hex(3),
        hex(12)
    ))
    .unwrap()
}

#[test]
fn repo_and_file_read_keys_match_ui_types() {
    let repo = Repo {
        id: uuid(1),
        path: "/home/ana/tienda".into(),
        name: "tienda".into(),
        permission_granted_at: None,
        exclusions: vec!["dist/".into()],
        updated_at: "2026-01-01T00:00:00Z".into(),
    };
    assert_eq!(
        serde_json::to_value(&repo).unwrap(),
        json!({
            "id": "11111111-1111-4111-8111-111111111111",
            "path": "/home/ana/tienda",
            "name": "tienda",
            "permissionGrantedAt": null,
            "exclusions": ["dist/"],
            "updatedAt": "2026-01-01T00:00:00Z"
        })
    );
    let read = FileRead {
        path: "src/main.rs".into(),
        operation: "read_file".into(),
        read_at: "2026-01-01T00:00:00Z".into(),
    };
    assert_eq!(
        serde_json::to_value(&read).unwrap(),
        json!({"path": "src/main.rs", "operation": "read_file", "readAt": "2026-01-01T00:00:00Z"})
    );
}

#[test]
fn technology_keys_match_ui_types() {
    let tech = Technology {
        id: uuid(1),
        repo_id: uuid(2),
        name: "React".into(),
        kind: TechKind::Framework,
        reason: "package.json".into(),
        evidence: vec!["package.json".into()],
        confidence: Confidence::Doubt,
        question: Some("¿Lo usas?".into()),
        origin: TechOrigin::Ai,
        status: TechStatus::Proposed,
    };
    assert_eq!(
        serde_json::to_value(&tech).unwrap(),
        json!({
            "id": "11111111-1111-4111-8111-111111111111",
            "repoId": "22222222-2222-4222-8222-222222222222",
            "name": "React",
            "kind": "framework",
            "reason": "package.json",
            "evidence": ["package.json"],
            "confidence": "doubt",
            "question": "¿Lo usas?",
            "origin": "ai",
            "status": "proposed"
        })
    );
    for (kind, id) in [
        (TechKind::Language, "language"),
        (TechKind::Framework, "framework"),
        (TechKind::Tool, "tool"),
        (TechKind::Concept, "concept"),
        (TechKind::Internal, "internal"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(id));
    }
    assert_eq!(
        serde_json::to_value(Confidence::High).unwrap(),
        json!("high")
    );
    assert_eq!(
        serde_json::to_value(TechOrigin::User).unwrap(),
        json!("user")
    );
    for (status, id) in [
        (TechStatus::Proposed, "proposed"),
        (TechStatus::Confirmed, "confirmed"),
        (TechStatus::Discarded, "discarded"),
    ] {
        assert_eq!(serde_json::to_value(status).unwrap(), json!(id));
    }
}

#[test]
fn learning_and_section_keys_match_ui_types() {
    let learning = Learning {
        id: uuid(1),
        technology: "React".into(),
        technology_id: Some(uuid(2)),
        repo_id: Some(uuid(3)),
        repo_name: Some("tienda".into()),
        language: UiLanguage::Es,
        has_repo_notes: true,
        sections_total: 5,
        sections_done: 1,
        updated_at: "2026-01-01T00:00:00Z".into(),
    };
    let learning_json = json!({
        "id": "11111111-1111-4111-8111-111111111111",
        "technology": "React",
        "technologyId": "22222222-2222-4222-8222-222222222222",
        "repoId": "33333333-3333-4333-8333-333333333333",
        "repoName": "tienda",
        "language": "es",
        "hasRepoNotes": true,
        "sectionsTotal": 5,
        "sectionsDone": 1,
        "updatedAt": "2026-01-01T00:00:00Z"
    });
    assert_eq!(serde_json::to_value(&learning).unwrap(), learning_json);

    let section = Section {
        id: uuid(4),
        learning_id: uuid(1),
        position: 1,
        title: "Hooks".into(),
        goal: "Usar useState".into(),
        concepts: vec!["useState".into()],
        content: None,
        done: false,
        code_exercises: false,
    };
    let section_json = json!({
        "id": "44444444-4444-4444-8444-444444444444",
        "learningId": "11111111-1111-4111-8111-111111111111",
        "position": 1,
        "title": "Hooks",
        "goal": "Usar useState",
        "concepts": ["useState"],
        "content": null,
        "done": false,
        "codeExercises": false
    });
    assert_eq!(serde_json::to_value(&section).unwrap(), section_json);

    // El detalle lleva el aprendizaje aplanado junto a secciones y uso.
    let detail = LearningDetail {
        learning,
        sections: vec![section],
        exercises: vec![exercise()],
        usage: Usage {
            input_tokens: 1,
            cached_input_tokens: 2,
            output_tokens: 3,
        },
        proposing_section_ids: vec![uuid(4)],
        quiz_proposing_section_ids: vec![uuid(5)],
    };
    let mut detail_json = learning_json;
    detail_json["sections"] = json!([section_json]);
    detail_json["exercises"] = json!([exercise_json()]);
    detail_json["usage"] = json!({"inputTokens": 1, "cachedInputTokens": 2, "outputTokens": 3});
    detail_json["proposingSectionIds"] = json!(["44444444-4444-4444-8444-444444444444"]);
    detail_json["quizProposingSectionIds"] = json!(["55555555-5555-4555-8555-555555555555"]);
    assert_eq!(serde_json::to_value(&detail).unwrap(), detail_json);

    assert_eq!(serde_json::to_value(Direction::Up).unwrap(), json!("up"));
    assert_eq!(
        serde_json::to_value(Direction::Down).unwrap(),
        json!("down")
    );
}

#[test]
fn start_learning_keys_match_ui_types() {
    // La UI manda solo la clave que usa; la otra falta.
    let by_keyword: StartLearning = serde_json::from_value(json!({"keyword": "Rust"})).unwrap();
    assert_eq!(
        by_keyword,
        StartLearning {
            technology_id: None,
            keyword: Some("Rust".into()),
        }
    );
    let by_tech: StartLearning =
        serde_json::from_value(json!({"technologyId": "11111111-1111-4111-8111-111111111111"}))
            .unwrap();
    assert_eq!(by_tech.technology_id, Some(uuid(1)));
    let started = StartedLearning {
        learning_id: None,
        operation_id: Some(uuid(2)),
    };
    assert_eq!(
        serde_json::to_value(started).unwrap(),
        json!({"learningId": null, "operationId": "22222222-2222-4222-8222-222222222222"})
    );
}

fn operation() -> Operation {
    Operation {
        id: uuid(1),
        kind: OperationKind::Explore,
        repo_id: Some(uuid(2)),
        learning_id: None,
        section_id: None,
        technology_id: Some(uuid(3)),
        exercise_id: Some(uuid(5)),
        concept_id: Some(uuid(6)),
        status: OperationStatus::Failed,
        progress: Some(ExploreProgress {
            steps: 9,
            max_steps: 30,
            bytes_read: 86016,
            max_bytes: 204800,
            activity: Some("read_file src/main.rs".into()),
        }),
        stage: Some(OperationStage::PullingImage),
        percent: Some(40),
        error: Some(OperationError {
            kind: "ai.toolsUnsupported".into(),
            message: "sin herramientas".into(),
        }),
        usage: Usage {
            input_tokens: 1,
            cached_input_tokens: 2,
            output_tokens: 3,
        },
    }
}

fn operation_json() -> serde_json::Value {
    json!({
        "id": "11111111-1111-4111-8111-111111111111",
        "kind": "explore",
        "repoId": "22222222-2222-4222-8222-222222222222",
        "learningId": null,
        "sectionId": null,
        "technologyId": "33333333-3333-4333-8333-333333333333",
        "exerciseId": "55555555-5555-4555-8555-555555555555",
        "conceptId": "66666666-6666-4666-8666-666666666666",
        "status": "failed",
        "progress": {
            "steps": 9,
            "maxSteps": 30,
            "bytesRead": 86016,
            "maxBytes": 204800,
            "activity": "read_file src/main.rs"
        },
        "stage": "pullingImage",
        "percent": 40,
        "error": {"kind": "ai.toolsUnsupported", "message": "sin herramientas"},
        "usage": {"inputTokens": 1, "cachedInputTokens": 2, "outputTokens": 3}
    })
}

#[test]
fn operation_keys_match_ui_types() {
    assert_eq!(serde_json::to_value(operation()).unwrap(), operation_json());
    for (kind, id) in [
        (OperationKind::Detect, "detect"),
        (OperationKind::Explore, "explore"),
        (OperationKind::Section, "section"),
        (OperationKind::Prepare, "prepare"),
        (OperationKind::Run, "run"),
        (OperationKind::Check, "check"),
        (OperationKind::Hint, "hint"),
        (OperationKind::Review, "review"),
        (OperationKind::Cards, "cards"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(id));
    }
    for (stage, id) in [
        (OperationStage::Generating, "generating"),
        (OperationStage::PullingImage, "pullingImage"),
        (OperationStage::Installing, "installing"),
        (OperationStage::Verifying, "verifying"),
        (OperationStage::Repairing, "repairing"),
        (OperationStage::Running, "running"),
    ] {
        assert_eq!(serde_json::to_value(stage).unwrap(), json!(id));
    }
    for (status, id) in [
        (OperationStatus::Running, "running"),
        (OperationStatus::Done, "done"),
        (OperationStatus::Failed, "failed"),
        (OperationStatus::Cancelled, "cancelled"),
    ] {
        assert_eq!(serde_json::to_value(status).unwrap(), json!(id));
    }
}

#[test]
fn app_events_match_ui_types() {
    // `operation`: los campos de la operación van aplanados junto a `type`.
    let mut expected = operation_json();
    expected["type"] = json!("operation");
    assert_eq!(
        serde_json::to_value(AppEvent::Operation(operation())).unwrap(),
        expected
    );
    let delta = AppEvent::SectionDelta {
        operation_id: uuid(1),
        section_id: uuid(4),
        delta: "# Hola".into(),
    };
    assert_eq!(
        serde_json::to_value(delta).unwrap(),
        json!({
            "type": "sectionDelta",
            "operationId": "11111111-1111-4111-8111-111111111111",
            "sectionId": "44444444-4444-4444-8444-444444444444",
            "delta": "# Hola"
        })
    );
}

#[test]
fn unset_exercise_keys_are_null_and_text_delta_shape() {
    let mut op = operation();
    op.exercise_id = None;
    op.stage = None;
    op.percent = None;
    let json = serde_json::to_value(op).unwrap();
    assert_eq!(json["exerciseId"], json!(null));
    assert_eq!(json["stage"], json!(null));
    assert_eq!(json["percent"], json!(null));
    let delta = AppEvent::TextDelta {
        operation_id: uuid(1),
        delta: "pista".into(),
    };
    assert_eq!(
        serde_json::to_value(delta).unwrap(),
        json!({
            "type": "textDelta",
            "operationId": "11111111-1111-4111-8111-111111111111",
            "delta": "pista"
        })
    );
}

fn exercise() -> Exercise {
    Exercise {
        id: uuid(5),
        learning_id: uuid(1),
        section_id: Some(uuid(4)),
        position: 2,
        title: "Suma".into(),
        goal: "Sumar".into(),
        difficulty: Difficulty::Medium,
        status: ExerciseStatus::Ready,
        kind: Some(ExerciseKind::ReviewOnly),
        note: Some("sin tests".into()),
        statement: Some("# Suma".into()),
        can_run: true,
        workspace_path: Some("/home/ana/language-asist-learn/python/01-a/02-suma".into()),
        env_ready: false,
        solution_revealed: true,
        updated_at: "2026-01-01T00:00:00Z".into(),
    }
}

fn exercise_json() -> serde_json::Value {
    json!({
        "id": "55555555-5555-4555-8555-555555555555",
        "learningId": "11111111-1111-4111-8111-111111111111",
        "sectionId": "44444444-4444-4444-8444-444444444444",
        "position": 2,
        "title": "Suma",
        "goal": "Sumar",
        "difficulty": "medium",
        "status": "ready",
        "kind": "reviewOnly",
        "note": "sin tests",
        "statement": "# Suma",
        "canRun": true,
        "workspacePath": "/home/ana/language-asist-learn/python/01-a/02-suma",
        "envReady": false,
        "solutionRevealed": true,
        "updatedAt": "2026-01-01T00:00:00Z"
    })
}

#[test]
fn exercise_keys_match_ui_types() {
    assert_eq!(serde_json::to_value(exercise()).unwrap(), exercise_json());
    for (difficulty, id) in [
        (Difficulty::Easy, "easy"),
        (Difficulty::Medium, "medium"),
        (Difficulty::Hard, "hard"),
    ] {
        assert_eq!(serde_json::to_value(difficulty).unwrap(), json!(id));
    }
    for (status, id) in [
        (ExerciseStatus::Outlined, "outlined"),
        (ExerciseStatus::Ready, "ready"),
        (ExerciseStatus::Passed, "passed"),
        (ExerciseStatus::Failed, "failed"),
    ] {
        assert_eq!(serde_json::to_value(status).unwrap(), json!(id));
    }
    assert_eq!(
        serde_json::to_value(ExerciseKind::Tested).unwrap(),
        json!("tested")
    );
}

#[test]
fn exercise_detail_keys_match_ui_types() {
    let detail = ExerciseDetail {
        exercise: exercise(),
        attempts: vec![Attempt {
            id: uuid(6),
            kind: AttemptKind::Check,
            passed: Some(false),
            exit_code: None,
            timed_out: true,
            duration_ms: 120_000,
            output: "salida".into(),
            created_at: "2026-01-02T00:00:00Z".into(),
        }],
        messages: vec![ChatMessage {
            id: uuid(7),
            role: MessageRole::Assistant,
            content: "pista".into(),
            created_at: "2026-01-03T00:00:00Z".into(),
        }],
        review: Some(Review {
            id: uuid(8),
            content: "revisión".into(),
            created_at: "2026-01-04T00:00:00Z".into(),
        }),
    };
    // El ejercicio va aplanado junto a intentos, mensajes y revisión.
    let mut expected = exercise_json();
    expected["attempts"] = json!([{
        "id": "66666666-6666-4666-8666-666666666666",
        "kind": "check",
        "passed": false,
        "exitCode": null,
        "timedOut": true,
        "durationMs": 120000,
        "output": "salida",
        "createdAt": "2026-01-02T00:00:00Z"
    }]);
    expected["messages"] = json!([{
        "id": "77777777-7777-4777-8777-777777777777",
        "role": "assistant",
        "content": "pista",
        "createdAt": "2026-01-03T00:00:00Z"
    }]);
    expected["review"] = json!({
        "id": "88888888-8888-4888-8888-888888888888",
        "content": "revisión",
        "createdAt": "2026-01-04T00:00:00Z"
    });
    assert_eq!(serde_json::to_value(&detail).unwrap(), expected);
    let empty = ExerciseDetail {
        review: None,
        ..detail
    };
    assert_eq!(serde_json::to_value(&empty).unwrap()["review"], json!(null));
    assert_eq!(
        serde_json::to_value(AttemptKind::Run).unwrap(),
        json!("run")
    );
    assert_eq!(
        serde_json::to_value(MessageRole::User).unwrap(),
        json!("user")
    );
}

#[test]
fn file_keys_match_ui_types() {
    let nodes = vec![
        FileNode {
            path: "src".into(),
            kind: NodeKind::Dir,
            size: None,
            skipped: false,
        },
        FileNode {
            path: "src/main.py".into(),
            kind: NodeKind::File,
            size: Some(12),
            skipped: false,
        },
        FileNode {
            path: "node_modules".into(),
            kind: NodeKind::Dir,
            size: None,
            skipped: true,
        },
    ];
    assert_eq!(
        serde_json::to_value(&nodes).unwrap(),
        json!([
            {"path": "src", "kind": "dir", "size": null},
            {"path": "src/main.py", "kind": "file", "size": 12},
            {"path": "node_modules", "kind": "dir", "size": null, "skipped": true}
        ])
    );
    let content = FileContent {
        path: "src/main.py".into(),
        text: "print(1)".into(),
        modified_at: "2026-01-01T00:00:00.123Z".into(),
    };
    assert_eq!(
        serde_json::to_value(&content).unwrap(),
        json!({"path": "src/main.py", "text": "print(1)", "modifiedAt": "2026-01-01T00:00:00.123Z"})
    );
}

#[test]
fn docker_keys_match_ui_types() {
    let report = DockerReport {
        status: DockerStatus::Ready {
            version: "29.1".into(),
        },
        commands: vec![],
    };
    assert_eq!(
        serde_json::to_value(&report).unwrap(),
        json!({"state": "ready", "version": "29.1", "commands": []})
    );
    let report = DockerReport {
        status: DockerStatus::PermissionDenied,
        commands: vec!["sudo usermod -aG docker $USER".into()],
    };
    assert_eq!(
        serde_json::to_value(&report).unwrap(),
        json!({"state": "permissionDenied", "commands": ["sudo usermod -aG docker $USER"]})
    );
    for (status, state) in [
        (DockerStatus::NotInstalled, "notInstalled"),
        (DockerStatus::NotRunning, "notRunning"),
    ] {
        assert_eq!(
            serde_json::to_value(&status).unwrap(),
            json!({"state": state})
        );
    }
    let usage = ImagesUsage {
        count: 3,
        bytes: 5_000_000_000,
    };
    assert_eq!(
        serde_json::to_value(usage).unwrap(),
        json!({"count": 3, "bytes": 5_000_000_000u64})
    );
}

#[test]
fn practice_error_kinds_match_ui_types() {
    let cases = [
        (Error::DockerUnavailable("x".into()), "dockerUnavailable"),
        (Error::Docker("x".into()), "docker"),
        (
            Error::ExerciseUnverifiable("x".into()),
            "exerciseUnverifiable",
        ),
        (Error::Ai(AiError::Truncated), "ai.truncated"),
    ];
    for (error, kind) in cases {
        let value = serde_json::to_value(&error).unwrap();
        assert_eq!(value["kind"], kind);
        let keys: Vec<&String> = value.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["kind", "message"]);
    }
}
