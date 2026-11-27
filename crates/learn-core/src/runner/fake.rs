//! `ContainerRuntime` de mentira para tests: registra las llamadas y devuelve
//! resultados guionizados, por orden, para cada método.

use super::*;
use std::collections::{BTreeSet, VecDeque};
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
}

type Queue<T> = VecDeque<Scripted<Result<T, RunnerError>>>;

struct State {
    calls: Vec<FakeCall>,
    status: DockerStatus,
    ensure_image: Queue<()>,
    build_env: Queue<RunOutput>,
    run: Queue<RunOutput>,
    images: BTreeSet<String>,
}

/// Sin guion: Docker listo, las descargas funcionan y `build_env`/`run`
/// salen con 0 sin salida. `run` sobre una imagen que no existe da
/// `ImageNotFound`.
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
                images: BTreeSet::new(),
            }),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    pub fn set_status(&self, status: DockerStatus) {
        self.state().status = status;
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

    /// Da por existente una imagen.
    pub fn add_image(&self, tag: &str) {
        self.state().images.insert(tag.to_owned());
    }

    pub fn has_image(&self, tag: &str) -> bool {
        self.state().images.contains(tag)
    }

    /// Las llamadas recibidas, en orden.
    pub fn calls(&self) -> Vec<FakeCall> {
        self.state().calls.clone()
    }

    fn record(&self, call: FakeCall) {
        self.state().calls.push(call);
    }
}

fn success() -> RunOutput {
    RunOutput {
        exit_code: Some(0),
        ..RunOutput::default()
    }
}

async fn play<T>(
    script: Option<Scripted<Result<T, RunnerError>>>,
    default: impl FnOnce() -> T,
    cancel: &CancellationToken,
) -> Result<T, RunnerError> {
    match script {
        None => Ok(default()),
        Some(Scripted::Return(result)) => result,
        Some(Scripted::BlockUntilCancelled) => {
            cancel.cancelled().await;
            Err(RunnerError::Cancelled)
        }
        Some(Scripted::Panic(message)) => panic!("{message}"),
    }
}

#[async_trait]
impl ContainerRuntime for FakeRuntime {
    async fn status(&self) -> DockerStatus {
        self.record(FakeCall::Status);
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
        play(script, || (), cancel).await?;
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
        let output = play(script, success, cancel).await?;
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
        play(script, success, cancel).await
    }

    async fn remove_image(&self, tag: &str) -> Result<(), RunnerError> {
        self.record(FakeCall::RemoveImage(tag.to_owned()));
        self.state().images.remove(tag);
        Ok(())
    }

    async fn env_images(&self) -> Result<Vec<EnvImage>, RunnerError> {
        self.record(FakeCall::EnvImages);
        Ok(self
            .state()
            .images
            .iter()
            .filter(|tag| tag.starts_with(ENV_IMAGE_PREFIX))
            .map(|tag| EnvImage {
                tag: tag.clone(),
                size_bytes: 0,
            })
            .collect())
    }

    async fn sweep(&self) -> Result<u32, RunnerError> {
        self.record(FakeCall::Sweep);
        Ok(0)
    }
}
