//! Ayudas compartidas por los tests de integración.

#![allow(dead_code)]

use std::collections::VecDeque;
use std::sync::Mutex;

use async_trait::async_trait;
use futures::stream::BoxStream;
use learn_core::ai::{
    AiError, AiProvider, ChatRequest, ChatResponse, ModelInfo, StreamEvent, ToolCall, ToolRequest,
    ToolResponse, Usage,
};
use learn_core::settings::ProviderKind;

/// Proveedor de test para bucles con herramientas: devuelve en orden las
/// respuestas preparadas y guarda cada petición recibida.
pub struct ScriptedToolProvider {
    kind: ProviderKind,
    script: Mutex<VecDeque<Result<ToolResponse, AiError>>>,
    requests: Mutex<Vec<ToolRequest>>,
}

impl ScriptedToolProvider {
    pub fn new(script: Vec<Result<ToolResponse, AiError>>) -> Self {
        Self::with_kind(ProviderKind::Anthropic, script)
    }

    pub fn with_kind(kind: ProviderKind, script: Vec<Result<ToolResponse, AiError>>) -> Self {
        Self {
            kind,
            script: Mutex::new(script.into()),
            requests: Mutex::new(Vec::new()),
        }
    }

    /// Las peticiones recibidas hasta ahora, en orden.
    pub fn requests(&self) -> Vec<ToolRequest> {
        self.requests.lock().unwrap().clone()
    }

    /// Respuestas del guion que no se han llegado a pedir.
    pub fn remaining(&self) -> usize {
        self.script.lock().unwrap().len()
    }
}

/// Uso de cada respuesta preparada por defecto.
pub const TURN_USAGE: Usage = Usage {
    input_tokens: 100,
    cached_input_tokens: 0,
    output_tokens: 10,
};

/// Un turno del modelo con llamadas `(id, nombre, entrada)`.
pub fn calls(list: &[(&str, &str, serde_json::Value)]) -> Result<ToolResponse, AiError> {
    Ok(ToolResponse {
        text: String::new(),
        tool_calls: list
            .iter()
            .map(|(id, name, input)| ToolCall {
                id: (*id).to_owned(),
                name: (*name).to_owned(),
                input: input.clone(),
            })
            .collect(),
        raw: None,
        usage: TURN_USAGE,
        truncated: false,
    })
}

/// Un turno del modelo con una sola llamada.
pub fn call(id: &str, name: &str, input: serde_json::Value) -> Result<ToolResponse, AiError> {
    calls(&[(id, name, input)])
}

/// Un turno del modelo solo con texto.
pub fn text(text: &str) -> Result<ToolResponse, AiError> {
    Ok(ToolResponse {
        text: text.to_owned(),
        tool_calls: Vec::new(),
        raw: None,
        usage: TURN_USAGE,
        truncated: false,
    })
}

/// Cambia el uso de un turno preparado.
pub fn with_usage(
    turn: Result<ToolResponse, AiError>,
    usage: Usage,
) -> Result<ToolResponse, AiError> {
    turn.map(|mut resp| {
        resp.usage = usage;
        resp
    })
}

#[async_trait]
impl AiProvider for ScriptedToolProvider {
    fn kind(&self) -> ProviderKind {
        self.kind
    }

    async fn list_models(&self) -> Result<Vec<ModelInfo>, AiError> {
        Ok(Vec::new())
    }

    async fn complete(&self, _req: ChatRequest) -> Result<ChatResponse, AiError> {
        unimplemented!("ScriptedToolProvider solo responde a complete_with_tools")
    }

    async fn stream(
        &self,
        _req: ChatRequest,
    ) -> Result<BoxStream<'static, Result<StreamEvent, AiError>>, AiError> {
        unimplemented!("ScriptedToolProvider solo responde a complete_with_tools")
    }

    async fn complete_with_tools(&self, req: ToolRequest) -> Result<ToolResponse, AiError> {
        self.requests.lock().unwrap().push(req);
        self.script
            .lock()
            .unwrap()
            .pop_front()
            .expect("el guion del proveedor se ha agotado")
    }
}

/// Sumidero de test: guarda cada evento emitido.
#[derive(Default)]
pub struct RecordingSink {
    events: Mutex<Vec<learn_core::ops::AppEvent>>,
}

impl RecordingSink {
    pub fn events(&self) -> Vec<learn_core::ops::AppEvent> {
        self.events.lock().unwrap().clone()
    }
}

impl learn_core::ops::EventSink for RecordingSink {
    fn emit(&self, event: learn_core::ops::AppEvent) {
        self.events.lock().unwrap().push(event);
    }
}

/// `App` de test sobre una base en memoria, llavero en memoria, un
/// `FakeRuntime` y una carpeta de datos temporal (que vive lo que viva el
/// valor devuelto).
pub struct TestApp {
    pub app: learn_core::App,
    pub sink: std::sync::Arc<RecordingSink>,
    pub runtime: std::sync::Arc<learn_core::runner::FakeRuntime>,
    pub paths: learn_core::paths::AppPaths,
    pub dir: tempfile::TempDir,
}

pub fn test_app() -> TestApp {
    let dir = tempfile::tempdir().unwrap();
    let paths = learn_core::paths::AppPaths::at(dir.path().join("data"));
    paths.ensure_dirs().unwrap();
    let store = learn_core::store::Store::open(&paths.db_path).unwrap();
    let sink = std::sync::Arc::new(RecordingSink::default());
    let runtime = std::sync::Arc::new(learn_core::runner::FakeRuntime::new());
    let app = learn_core::App::with_runtime(
        store,
        std::sync::Arc::new(learn_core::secrets::MemorySecretStore::default()),
        sink.clone(),
        runtime.clone(),
        paths.clone(),
    );
    TestApp {
        app,
        sink,
        runtime,
        paths,
        dir,
    }
}
