//! `ContainerRuntime` de mentira para tests: registra las llamadas y devuelve
//! resultados guionizados, por orden, para cada método.

use super::*;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

/// Una llamada recibida por el `FakeRuntime`.
#[derive(Debug, Clone, PartialEq)]
pub enum FakeCall {
    Status,
    EnsureImage(String),
    BuildEnv(BuildEnv),
    Run(RunRequest),
    RemoveImage(String),
    EnvImages,
    Sweep,
}

/// Lo que devuelve la siguiente llamada a un método.
pub enum Scripted<T> {
    Return(T),
    /// Se queda esperando hasta que se cancele y entonces da `Cancelled`.
    BlockUntilCancelled,
    /// Entra en pánico con este mensaje.
    Panic(&'static str),
    /// Espera a que se avise a `Notify` (sin atender la cancelación, como un
    /// `commit` de Docker que no se corta) y devuelve el valor.
    WaitFor(std::sync::Arc<tokio::sync::Notify>, T),
}

type Queue<T> = VecDeque<Scripted<Result<T, RunnerError>>>;

struct State {
    calls: Vec<FakeCall>,
    status: DockerStatus,
    ensure_image: Queue<()>,
    build_env: Queue<RunOutput>,
    run: Queue<RunOutput>,
    remove_image: Queue<()>,
    sweep: Queue<u32>,
    /// Imágenes existentes, su tamaño y lo suyo propio.
    images: BTreeMap<String, (u64, u64)>,
    /// Si lo hay, la siguiente llamada a `status` espera a que se avise.
    status_gate: Option<std::sync::Arc<tokio::sync::Notify>>,
    /// Llamadas guionizadas con `BlockUntilCancelled` que vieron la
    /// cancelación.
    cancellations: usize,
}

/// Sin guion: Docker listo, las descargas funcionan, `build_env`/`run`
/// salen con 0 sin salida y `sweep` no encuentra nada. `run` sobre una
/// imagen que no existe da `ImageNotFound`. Con un estado distinto de
/// `Ready`, `remove_image` y `env_images` dan `Unavailable`.
pub struct FakeRuntime {
    state: Mutex<State>,
}

impl Default for FakeRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeRuntime {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State {
                calls: Vec::new(),
                status: DockerStatus::Ready {
                    version: "29.0.0-fake".into(),
                },
                ensure_image: VecDeque::new(),
                build_env: VecDeque::new(),
                run: VecDeque::new(),
                remove_image: VecDeque::new(),
                sweep: VecDeque::new(),
                images: BTreeMap::new(),
                status_gate: None,
                cancellations: 0,
            }),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn set_status(&self, status: DockerStatus) {
        self.state().status = status;
    }

    /// La siguiente llamada a `status` espera a que se avise a `gate`.
    pub fn gate_status(&self, gate: std::sync::Arc<tokio::sync::Notify>) {
        self.state().status_gate = Some(gate);
    }

    pub fn push_ensure_image(&self, result: Scripted<Result<(), RunnerError>>) {
        self.state().ensure_image.push_back(result);
    }

    pub fn push_build_env(&self, result: Scripted<Result<RunOutput, RunnerError>>) {
        self.state().build_env.push_back(result);
    }

    pub fn push_run(&self, result: Scripted<Result<RunOutput, RunnerError>>) {
        self.state().run.push_back(result);
    }

    pub fn push_remove_image(&self, result: Scripted<Result<(), RunnerError>>) {
        self.state().remove_image.push_back(result);
    }

    pub fn push_sweep(&self, result: Scripted<Result<u32, RunnerError>>) {
        self.state().sweep.push_back(result);
    }

    /// Cuántas llamadas guionizadas con `BlockUntilCancelled` vieron la
    /// cancelación.
    pub fn cancellations_seen(&self) -> usize {
        self.state().cancellations
    }

    /// Da por existente una imagen.
    pub fn add_image(&self, tag: &str) {
        self.add_image_sized(tag, 0);
    }

    /// Da por existente una imagen de `size_bytes`, toda suya.
    pub fn add_image_sized(&self, tag: &str, size_bytes: u64) {
        self.add_image_with_own(tag, size_bytes, size_bytes);
    }

    /// Da por existente una imagen de `size_bytes` de la que solo
    /// `own_bytes` es suya (el resto, capas compartidas con su base).
    pub fn add_image_with_own(&self, tag: &str, size_bytes: u64, own_bytes: u64) {
        self.state()
            .images
            .insert(tag.to_owned(), (size_bytes, own_bytes));
    }

    pub fn has_image(&self, tag: &str) -> bool {
        self.state().images.contains_key(tag)
    }

    /// `Unavailable` si el estado guionizado no es `Ready`.
    fn require_ready(&self) -> Result<(), RunnerError> {
        match &self.state().status {
            DockerStatus::Ready { .. } => Ok(()),
            status => Err(RunnerError::Unavailable(status.clone())),
        }
    }

    /// Las llamadas recibidas, en orden.
    pub fn calls(&self) -> Vec<FakeCall> {
        self.state().calls.clone()
    }

    fn record(&self, call: FakeCall) {
        self.state().calls.push(call);
    }

    async fn play<T>(
        &self,
        script: Option<Scripted<Result<T, RunnerError>>>,
        default: impl FnOnce() -> T,
        cancel: &CancellationToken,
    ) -> Result<T, RunnerError> {
        match script {
            None => Ok(default()),
            Some(Scripted::Return(result)) => result,
            Some(Scripted::BlockUntilCancelled) => {
                cancel.cancelled().await;
                self.state().cancellations += 1;
                Err(RunnerError::Cancelled)
            }
            Some(Scripted::Panic(message)) => panic!("{message}"),
            Some(Scripted::WaitFor(gate, result)) => {
                gate.notified().await;
                result
            }
        }
    }
}

fn success() -> RunOutput {
    RunOutput {
        exit_code: Some(0),
        ..RunOutput::default()
    }
}

#[async_trait]
impl ContainerRuntime for FakeRuntime {
    async fn status(&self) -> DockerStatus {
        self.record(FakeCall::Status);
        let gate = self.state().status_gate.take();
        if let Some(gate) = gate {
            gate.notified().await;
        }
        self.state().status.clone()
    }

    async fn ensure_image(
        &self,
        image: &str,
        cancel: &CancellationToken,
        _on_progress: &(dyn Fn(PullProgress) + Send + Sync),
    ) -> Result<(), RunnerError> {
        self.record(FakeCall::EnsureImage(image.to_owned()));
        let script = self.state().ensure_image.pop_front();
        self.play(script, || (), cancel).await?;
        self.add_image(image);
        Ok(())
    }

    async fn build_env(
        &self,
        req: BuildEnv,
        cancel: &CancellationToken,
    ) -> Result<RunOutput, RunnerError> {
        let tag = req.tag.clone();
        self.record(FakeCall::BuildEnv(req));
        let script = self.state().build_env.pop_front();
        let output = self.play(script, success, cancel).await?;
        if output.exit_code == Some(0) {
            self.add_image(&tag);
        }
        Ok(output)
    }

    async fn run(
        &self,
        req: RunRequest,
        cancel: &CancellationToken,
    ) -> Result<RunOutput, RunnerError> {
        let image = req.image.clone();
        self.record(FakeCall::Run(req));
        if !self.has_image(&image) {
            return Err(RunnerError::ImageNotFound(image));
        }
        let script = self.state().run.pop_front();
        self.play(script, success, cancel).await
    }

    async fn remove_image(&self, tag: &str) -> Result<(), RunnerError> {
        self.record(FakeCall::RemoveImage(tag.to_owned()));
        self.require_ready()?;
        let script = self.state().remove_image.pop_front();
        self.play(script, || (), &CancellationToken::new()).await?;
        self.state().images.remove(tag);
        Ok(())
    }

    async fn env_images(&self) -> Result<Vec<EnvImage>, RunnerError> {
        self.record(FakeCall::EnvImages);
        self.require_ready()?;
        Ok(self
            .state()
            .images
            .iter()
            .filter(|(tag, _)| tag.starts_with(ENV_IMAGE_PREFIX))
            .map(|(tag, (size_bytes, own_bytes))| EnvImage {
                tag: tag.clone(),
                size_bytes: *size_bytes,
                own_bytes: *own_bytes,
            })
            .collect())
    }

    async fn sweep(&self) -> Result<u32, RunnerError> {
        self.record(FakeCall::Sweep);
        let script = self.state().sweep.pop_front();
        self.play(script, || 0, &CancellationToken::new()).await
    }
}
