//! Registro de operaciones en segundo plano y eventos para la UI.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod common;

use learn_core::ai::{AiError, Usage};
use learn_core::explore::ExploreProgress;
use learn_core::ops::{
    AppEvent, EventSink, NullSink, Operation, OperationKind, OperationStage, OperationStatus,
    OperationTarget, Operations,
};
use learn_core::{App, Error};
use serde_json::json;
use uuid::Uuid;

/// Sumidero de test: guarda cada evento emitido.
#[derive(Default)]
struct RecordingSink {
    events: Mutex<Vec<AppEvent>>,
}

impl RecordingSink {
    fn events(&self) -> Vec<AppEvent> {
        self.events.lock().unwrap().clone()
    }

    fn last_operation(&self) -> Operation {
        match self.events().last() {
            Some(AppEvent::Operation(op)) => op.clone(),
            other => panic!("se esperaba un evento de operación, llegó {other:?}"),
        }
    }
}

impl EventSink for RecordingSink {
    fn emit(&self, event: AppEvent) {
        self.events.lock().unwrap().push(event);
    }
}

/// Reloj de test que solo avanza cuando se le pide.
#[derive(Clone)]
struct FakeClock(Arc<Mutex<Instant>>);

impl FakeClock {
    fn new() -> FakeClock {
        FakeClock(Arc::new(Mutex::new(Instant::now())))
    }

    fn advance(&self, by: Duration) {
        *self.0.lock().unwrap() += by;
    }

    fn now(&self) -> Instant {
        *self.0.lock().unwrap()
    }
}

fn recording() -> (Arc<RecordingSink>, Operations) {
    let sink = Arc::new(RecordingSink::default());
    let ops = Operations::new(sink.clone());
    (sink, ops)
}

fn progress(steps: u32) -> ExploreProgress {
    ExploreProgress {
        steps,
        max_steps: 30,
        bytes_read: 1024,
        max_bytes: 200 * 1024,
        activity: Some("read_file src/main.rs".into()),
    }
}

#[test]
fn registry_starts_empty() {
    let (sink, ops) = recording();
    assert!(ops.list().is_empty());
    assert!(sink.events().is_empty());
}

#[test]
fn start_emits_running_operation() {
    let (sink, ops) = recording();
    let repo = Uuid::new_v4();
    let (id, token) = ops
        .start(OperationKind::Detect, Some(repo), None, None)
        .unwrap();
    assert!(!token.is_cancelled());

    let op = sink.last_operation();
    assert_eq!(op.id, id);
    assert_eq!(op.kind, OperationKind::Detect);
    assert_eq!(op.repo_id, Some(repo));
    assert_eq!(op.learning_id, None);
    assert_eq!(op.section_id, None);
    assert_eq!(op.status, OperationStatus::Running);
    assert_eq!(op.progress, None);
    assert_eq!(op.error, None);
    assert_eq!(op.usage, Usage::default());
    assert_eq!(ops.get(id), Some(op.clone()));
    assert_eq!(ops.list(), vec![op]);
}

#[test]
fn progress_and_usage_update_and_emit() {
    let (sink, ops) = recording();
    let (id, _) = ops
        .start(OperationKind::Explore, Some(Uuid::new_v4()), None, None)
        .unwrap();

    ops.progress(id, progress(3));
    assert_eq!(sink.last_operation().progress, Some(progress(3)));

    let usage = Usage {
        input_tokens: 100,
        cached_input_tokens: 50,
        output_tokens: 10,
    };
    ops.add_usage(id, usage);
    ops.add_usage(id, usage);
    let op = sink.last_operation();
    assert_eq!(
        op.usage,
        Usage {
            input_tokens: 200,
            cached_input_tokens: 100,
            output_tokens: 20,
        }
    );
    assert_eq!(op.progress, Some(progress(3)));
    assert_eq!(ops.get(id), Some(op));
    assert_eq!(sink.events().len(), 4);
}

#[test]
fn set_learning_updates_and_emits() {
    let (sink, ops) = recording();
    let (id, _) = ops
        .start(OperationKind::Explore, Some(Uuid::new_v4()), None, None)
        .unwrap();
    let learning = Uuid::new_v4();
    ops.set_learning(id, learning);
    assert_eq!(sink.last_operation().learning_id, Some(learning));
    assert_eq!(ops.get(id).unwrap().learning_id, Some(learning));
}

#[test]
fn finish_ok_is_done() {
    let (sink, ops) = recording();
    let (id, _) = ops
        .start(OperationKind::Detect, Some(Uuid::new_v4()), None, None)
        .unwrap();
    assert_eq!(ops.finish(id, Ok(())), Some(OperationStatus::Done));
    let op = sink.last_operation();
    assert_eq!(op.status, OperationStatus::Done);
    assert_eq!(op.error, None);
}

#[test]
fn finish_err_is_failed_with_kind() {
    let (sink, ops) = recording();
    let (id, _) = ops
        .start(OperationKind::Detect, Some(Uuid::new_v4()), None, None)
        .unwrap();
    let status = ops.finish(id, Err(Error::Ai(AiError::Auth)));
    assert_eq!(status, Some(OperationStatus::Failed));
    let op = sink.last_operation();
    assert_eq!(op.status, OperationStatus::Failed);
    let error = op.error.unwrap();
    assert_eq!(error.kind, "ai.auth");
    assert_eq!(error.message, Error::Ai(AiError::Auth).to_string());
}

#[test]
fn finish_cancelled_is_cancelled() {
    let (sink, ops) = recording();
    let (id, _) = ops
        .start(OperationKind::Detect, Some(Uuid::new_v4()), None, None)
        .unwrap();
    assert_eq!(
        ops.finish(id, Err(Error::Cancelled)),
        Some(OperationStatus::Cancelled)
    );
    let op = sink.last_operation();
    assert_eq!(op.status, OperationStatus::Cancelled);
    assert_eq!(op.error, None);
}

#[test]
fn finish_after_cancel_is_cancelled_even_if_ok() {
    let (sink, ops) = recording();
    let (id, _) = ops
        .start(OperationKind::Detect, Some(Uuid::new_v4()), None, None)
        .unwrap();
    ops.cancel(id).unwrap();
    assert_eq!(ops.finish(id, Ok(())), Some(OperationStatus::Cancelled));
    assert_eq!(sink.last_operation().status, OperationStatus::Cancelled);
}

#[test]
fn finish_twice_keeps_first_status_and_does_not_emit() {
    let (sink, ops) = recording();
    let (id, _) = ops
        .start(OperationKind::Detect, Some(Uuid::new_v4()), None, None)
        .unwrap();
    ops.finish(id, Ok(()));
    let events = sink.events().len();
    assert_eq!(
        ops.finish(id, Err(Error::Ai(AiError::Auth))),
        Some(OperationStatus::Done)
    );
    assert_eq!(sink.events().len(), events);
    assert_eq!(ops.get(id).unwrap().status, OperationStatus::Done);
}

#[test]
fn updates_on_unknown_or_finished_are_noops() {
    let (sink, ops) = recording();
    let unknown = Uuid::new_v4();
    ops.progress(unknown, progress(1));
    ops.add_usage(unknown, Usage::default());
    ops.section_delta(unknown, Uuid::new_v4(), "x");
    ops.set_learning(unknown, Uuid::new_v4());
    assert_eq!(ops.finish(unknown, Ok(())), None);
    assert!(sink.events().is_empty());

    let (id, _) = ops
        .start(OperationKind::Explore, Some(Uuid::new_v4()), None, None)
        .unwrap();
    ops.finish(id, Ok(()));
    let before = ops.get(id).unwrap();
    let events = sink.events().len();
    ops.progress(id, progress(1));
    ops.add_usage(
        id,
        Usage {
            input_tokens: 1,
            cached_input_tokens: 0,
            output_tokens: 1,
        },
    );
    ops.section_delta(id, Uuid::new_v4(), "x");
    ops.set_learning(id, Uuid::new_v4());
    assert_eq!(sink.events().len(), events);
    assert_eq!(ops.get(id), Some(before));
}

#[test]
fn duplicate_running_target_is_rejected() {
    let (_, ops) = recording();
    let repo = Some(Uuid::new_v4());
    let learning = Some(Uuid::new_v4());
    let section = Some(Uuid::new_v4());
    ops.start(OperationKind::Section, repo, learning, section)
        .unwrap();
    let err = ops
        .start(OperationKind::Section, repo, learning, section)
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");

    // Otro tipo u otro objetivo sí se permite.
    ops.start(OperationKind::Explore, repo, learning, section)
        .unwrap();
    ops.start(OperationKind::Section, repo, learning, Some(Uuid::new_v4()))
        .unwrap();
    assert_eq!(ops.list().len(), 3);
}

#[test]
fn technology_target_is_part_of_the_target() {
    let (_, ops) = recording();
    let repo = Some(Uuid::new_v4());
    let tech = Uuid::new_v4();
    let target = OperationTarget {
        repo_id: repo,
        technology_id: Some(tech),
        ..OperationTarget::default()
    };
    let (id, _) = ops.start_target(OperationKind::Explore, target).unwrap();
    assert_eq!(ops.get(id).unwrap().technology_id, Some(tech));
    assert_eq!(
        ops.running_for_technology(OperationKind::Explore, tech),
        Some(id)
    );
    assert_eq!(
        ops.running_for_technology(OperationKind::Section, tech),
        None
    );
    let err = ops
        .start_target(OperationKind::Explore, target)
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");

    // Otra tecnología del mismo repo sí se permite, y una terminada ya no
    // cuenta como en curso.
    let other = OperationTarget {
        technology_id: Some(Uuid::new_v4()),
        ..target
    };
    ops.start_target(OperationKind::Explore, other).unwrap();
    ops.finish(id, Ok(()));
    assert_eq!(
        ops.running_for_technology(OperationKind::Explore, tech),
        None
    );
}

#[test]
fn same_target_allowed_after_finish() {
    let (_, ops) = recording();
    let repo = Some(Uuid::new_v4());
    let (id, _) = ops.start(OperationKind::Detect, repo, None, None).unwrap();
    ops.finish(id, Err(Error::Cancelled));
    let (second, _) = ops.start(OperationKind::Detect, repo, None, None).unwrap();
    assert_ne!(id, second);
}

#[test]
fn cancel_triggers_token() {
    let (_, ops) = recording();
    let (id, token) = ops
        .start(OperationKind::Detect, Some(Uuid::new_v4()), None, None)
        .unwrap();
    ops.cancel(id).unwrap();
    assert!(token.is_cancelled());
}

#[test]
fn cancel_unknown_is_not_found() {
    let (_, ops) = recording();
    let err = ops.cancel(Uuid::new_v4()).unwrap_err();
    assert!(matches!(err, Error::NotFound(_)), "{err:?}");
}

#[test]
fn finished_operations_are_listed_for_ten_minutes() {
    let clock = FakeClock::new();
    let now = clock.clone();
    let ops = Operations::with_clock(Arc::new(NullSink), Arc::new(move || now.now()));
    let (running, _) = ops
        .start(OperationKind::Explore, Some(Uuid::new_v4()), None, None)
        .unwrap();
    let (done, _) = ops
        .start(OperationKind::Detect, Some(Uuid::new_v4()), None, None)
        .unwrap();
    ops.finish(done, Ok(()));

    clock.advance(Duration::from_secs(9 * 60));
    assert_eq!(ops.list().len(), 2);
    assert!(ops.get(done).is_some());

    clock.advance(Duration::from_secs(2 * 60));
    let ids: Vec<Uuid> = ops.list().iter().map(|op| op.id).collect();
    assert_eq!(ids, vec![running]);
    assert_eq!(ops.get(done), None);
    assert!(ops.get(running).is_some());
}

#[test]
fn section_delta_event_shape() {
    let (sink, ops) = recording();
    let section = Uuid::new_v4();
    let (id, _) = ops
        .start(
            OperationKind::Section,
            Some(Uuid::new_v4()),
            Some(Uuid::new_v4()),
            Some(section),
        )
        .unwrap();
    ops.section_delta(id, section, "ho");
    let event = sink.events().last().unwrap().clone();
    assert_eq!(
        serde_json::to_value(&event).unwrap(),
        json!({
            "type": "sectionDelta",
            "operationId": id.to_string(),
            "sectionId": section.to_string(),
            "delta": "ho",
        })
    );
}

#[test]
fn operation_event_shape() {
    let (sink, ops) = recording();
    let repo = Uuid::new_v4();
    let (id, _) = ops
        .start(OperationKind::Explore, Some(repo), None, None)
        .unwrap();
    ops.progress(id, progress(2));
    ops.add_usage(
        id,
        Usage {
            input_tokens: 5,
            cached_input_tokens: 1,
            output_tokens: 2,
        },
    );
    ops.finish(id, Err(Error::Ai(AiError::Auth)));
    let event = sink.events().last().unwrap().clone();
    assert_eq!(
        serde_json::to_value(&event).unwrap(),
        json!({
            "type": "operation",
            "id": id.to_string(),
            "kind": "explore",
            "repoId": repo.to_string(),
            "learningId": null,
            "sectionId": null,
            "technologyId": null,
            "exerciseId": null,
            "conceptId": null,
            "stage": null,
            "percent": null,
            "status": "failed",
            "progress": {
                "steps": 2,
                "maxSteps": 30,
                "bytesRead": 1024,
                "maxBytes": 204800,
                "activity": "read_file src/main.rs",
            },
            "error": {
                "kind": "ai.auth",
                "message": Error::Ai(AiError::Auth).to_string(),
            },
            "usage": {"inputTokens": 5, "cachedInputTokens": 1, "outputTokens": 2},
        })
    );
}

#[test]
fn enum_values_are_lowercase() {
    let kinds = [
        (OperationKind::Detect, "detect"),
        (OperationKind::Explore, "explore"),
        (OperationKind::Section, "section"),
    ];
    for (kind, text) in kinds {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(text));
    }
    let statuses = [
        (OperationStatus::Running, "running"),
        (OperationStatus::Done, "done"),
        (OperationStatus::Failed, "failed"),
        (OperationStatus::Cancelled, "cancelled"),
    ];
    for (status, text) in statuses {
        assert_eq!(serde_json::to_value(status).unwrap(), json!(text));
    }
}

#[test]
fn operations_is_usable_from_threads() {
    let (sink, ops) = recording();
    let ops = Arc::new(ops);
    let (id, _) = ops
        .start(OperationKind::Explore, Some(Uuid::new_v4()), None, None)
        .unwrap();
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let ops = ops.clone();
            std::thread::spawn(move || {
                ops.add_usage(
                    id,
                    Usage {
                        input_tokens: 1,
                        cached_input_tokens: 0,
                        output_tokens: 0,
                    },
                )
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(ops.get(id).unwrap().usage.input_tokens, 4);
    assert_eq!(sink.events().len(), 5);
}

#[test]
fn app_is_clone_send_sync() {
    fn assert_traits<T: Clone + Send + Sync + 'static>() {}
    assert_traits::<App>();
    fn assert_sink<T: Send + Sync>() {}
    assert_sink::<Operations>();
}

#[test]
fn app_lists_and_cancels_operations() {
    let dir = tempfile::tempdir().unwrap();
    let store = learn_core::store::Store::open(&dir.path().join("app.db")).unwrap();
    let secrets = Arc::new(learn_core::secrets::MemorySecretStore::default());
    let sink = Arc::new(RecordingSink::default());
    let app = App::with_runtime(
        store,
        secrets,
        sink.clone(),
        Arc::new(learn_core::runner::FakeRuntime::new()),
        learn_core::paths::AppPaths::at(dir.path().to_path_buf()),
    );
    assert!(app.operations().is_empty());
    let err = app.cancel_operation(Uuid::new_v4()).unwrap_err();
    assert!(matches!(err, Error::NotFound(_)), "{err:?}");
}

fn exercise(id: Uuid) -> OperationTarget {
    OperationTarget {
        exercise_id: Some(id),
        ..OperationTarget::default()
    }
}

#[test]
fn new_kinds_serialize_lowercase() {
    for (kind, id) in [
        (OperationKind::Prepare, "prepare"),
        (OperationKind::Run, "run"),
        (OperationKind::Check, "check"),
        (OperationKind::Hint, "hint"),
        (OperationKind::Review, "review"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(id));
    }
}

#[test]
fn stage_and_percent_are_emitted() {
    let (sink, ops) = recording();
    let ex = Uuid::new_v4();
    let (id, _) = ops
        .start_target(OperationKind::Prepare, exercise(ex))
        .unwrap();
    assert_eq!(sink.last_operation().exercise_id, Some(ex));
    assert_eq!(sink.last_operation().stage, None);

    ops.set_stage(id, OperationStage::PullingImage, Some(30));
    let op = sink.last_operation();
    assert_eq!(op.stage, Some(OperationStage::PullingImage));
    assert_eq!(op.percent, Some(30));

    ops.set_stage(id, OperationStage::Installing, Some(250));
    assert_eq!(sink.last_operation().percent, Some(100));

    ops.set_stage(id, OperationStage::Verifying, None);
    let op = sink.last_operation();
    assert_eq!(op.stage, Some(OperationStage::Verifying));
    assert_eq!(op.percent, None);
    assert_eq!(ops.get(id), Some(op));
}

#[test]
fn set_stage_and_text_delta_ignore_unknown_and_finished() {
    let (sink, ops) = recording();
    ops.set_stage(Uuid::new_v4(), OperationStage::Running, Some(1));
    ops.text_delta(Uuid::new_v4(), "x");
    assert!(sink.events().is_empty());

    let (id, _) = ops
        .start_target(OperationKind::Run, exercise(Uuid::new_v4()))
        .unwrap();
    ops.finish(id, Ok(()));
    let before = sink.events().len();
    ops.set_stage(id, OperationStage::Running, Some(1));
    ops.text_delta(id, "x");
    assert_eq!(sink.events().len(), before);
    assert_eq!(ops.get(id).unwrap().stage, None);
}

#[test]
fn text_delta_event_shape() {
    let (sink, ops) = recording();
    let (id, _) = ops
        .start_target(OperationKind::Hint, exercise(Uuid::new_v4()))
        .unwrap();
    ops.text_delta(id, "mira");
    assert_eq!(
        sink.events().last(),
        Some(&AppEvent::TextDelta {
            operation_id: id,
            delta: "mira".into()
        })
    );
}

#[test]
fn prepare_run_check_exclude_each_other_per_exercise() {
    let (_, ops) = recording();
    let ex = Uuid::new_v4();
    let kinds = [
        OperationKind::Prepare,
        OperationKind::Run,
        OperationKind::Check,
    ];
    for first in kinds {
        let (id, _) = ops.start_target(first, exercise(ex)).unwrap();
        for second in kinds {
            let err = ops.start_target(second, exercise(ex)).unwrap_err();
            assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
        }
        ops.finish(id, Ok(()));
    }
    ops.start_target(OperationKind::Run, exercise(ex)).unwrap();
}

#[test]
fn exercise_kinds_require_an_exercise_id() {
    let (sink, ops) = recording();
    for kind in [
        OperationKind::Prepare,
        OperationKind::Run,
        OperationKind::Check,
        OperationKind::Hint,
        OperationKind::Review,
    ] {
        let err = ops
            .start_target(kind, OperationTarget::default())
            .unwrap_err();
        assert!(matches!(err, Error::InvalidInput(_)), "{kind:?}: {err:?}");
    }
    assert!(ops.list().is_empty());
    assert!(sink.events().is_empty());
    // Los demás tipos siguen sin pedirlo.
    ops.start_target(OperationKind::Section, OperationTarget::default())
        .unwrap();
}

#[test]
fn hint_does_not_block_check() {
    let (_, ops) = recording();
    let ex = Uuid::new_v4();
    ops.start_target(OperationKind::Hint, exercise(ex)).unwrap();
    ops.start_target(OperationKind::Check, exercise(ex))
        .unwrap();
    ops.start_target(OperationKind::Review, exercise(ex))
        .unwrap();
    assert_eq!(ops.running_for_exercise(ex).len(), 3);
}

#[test]
fn two_hints_same_exercise_are_rejected() {
    let (_, ops) = recording();
    let ex = Uuid::new_v4();
    ops.start_target(OperationKind::Hint, exercise(ex)).unwrap();
    let err = ops
        .start_target(OperationKind::Hint, exercise(ex))
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
    ops.start_target(OperationKind::Review, exercise(ex))
        .unwrap();
    let err = ops
        .start_target(OperationKind::Review, exercise(ex))
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "{err:?}");
}

#[test]
fn different_exercises_do_not_block() {
    let (_, ops) = recording();
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    ops.start_target(OperationKind::Check, exercise(a)).unwrap();
    ops.start_target(OperationKind::Check, exercise(b)).unwrap();
    assert_eq!(ops.running_for_exercise(a).len(), 1);
    assert_eq!(ops.running_for_exercise(b).len(), 1);
}

#[test]
fn running_for_learning_lists_only_running_ones() {
    let (_, ops) = recording();
    let learning = Uuid::new_v4();
    let (done, _) = ops
        .start(
            OperationKind::Section,
            None,
            Some(learning),
            Some(Uuid::new_v4()),
        )
        .unwrap();
    let (running, _) = ops
        .start(
            OperationKind::Section,
            None,
            Some(learning),
            Some(Uuid::new_v4()),
        )
        .unwrap();
    ops.start(
        OperationKind::Section,
        None,
        Some(Uuid::new_v4()),
        Some(Uuid::new_v4()),
    )
    .unwrap();
    ops.finish(done, Ok(()));
    let ids: Vec<Uuid> = ops
        .running_for_learning(learning)
        .iter()
        .map(|op| op.id)
        .collect();
    assert_eq!(ids, vec![running]);
}

#[test]
fn app_with_runtime_exposes_shared_state() {
    let t = common::test_app();
    assert!(t.paths.data_dir.is_dir());
    assert!(t.app.operations().is_empty());
    assert!(t.sink.events().is_empty());
    assert!(t.runtime.calls().is_empty());
}
