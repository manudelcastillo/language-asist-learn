//! Ejecución aislada de código en contenedores.
//!
//! El código que se ejecuta aquí no es de fiar (ejercicios generados por un
//! modelo y lo que escribe el usuario), así que el aislamiento es el objetivo:
//! sin red al ejecutar, sin carpetas del equipo montadas, límites de recursos
//! y de tiempo, y ningún contenedor que sobreviva a la llamada.

mod docker;
#[cfg(any(test, feature = "test-util"))]
mod fake;

pub use crate::exercise_fs::RunFile;
pub use docker::DockerRuntime;
#[cfg(any(test, feature = "test-util"))]
pub use fake::{FakeCall, FakeRuntime, Scripted};

use async_trait::async_trait;
use serde::Serialize;
use std::fmt;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

/// Etiqueta que llevan todos los contenedores e imágenes de la app.
pub const LABEL_KEY: &str = "lal";
pub const LABEL_VALUE: &str = "1";
/// Prefijo de las imágenes de entorno de los ejercicios.
pub const ENV_IMAGE_PREFIX: &str = "lal-exercise-";
/// Salida conservada de una ejecución: los últimos 200 KB.
pub const MAX_OUTPUT_BYTES: usize = 200 * 1024;

/// Estado de Docker en este equipo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum DockerStatus {
    NotInstalled,
    NotRunning,
    PermissionDenied,
    Ready { version: String },
}

impl fmt::Display for DockerStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DockerStatus::NotInstalled => f.write_str("Docker no está instalado"),
            DockerStatus::NotRunning => f.write_str("el servicio de Docker no está en marcha"),
            DockerStatus::PermissionDenied => f.write_str("sin permiso para usar Docker"),
            DockerStatus::Ready { version } => write!(f, "Docker {version} listo"),
        }
    }
}

/// Estado de Docker con los comandos que lo arreglan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerReport {
    #[serde(flatten)]
    pub status: DockerStatus,
    pub commands: Vec<String>,
}

/// Cuántas imágenes de entorno de ejercicios hay y su espacio propio.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImagesUsage {
    pub count: u32,
    /// Suma de [`EnvImage::own_bytes`]: sin las imágenes base compartidas
    /// (diez ejercicios de Node no cuentan diez veces la imagen de Node).
    pub bytes: u64,
}

const ENABLE_SERVICE: &str = "sudo systemctl enable --now docker";
const JOIN_GROUP: &str = "sudo usermod -aG docker $USER";

/// Comandos que se le sugieren al usuario para dejar Docker listo.
/// `os_release` es el contenido de `/etc/os-release`.
pub fn help_commands(status: &DockerStatus, os_release: &str) -> Vec<String> {
    match status {
        DockerStatus::NotInstalled => match install_command(os_release) {
            Some(install) => vec![install.into(), ENABLE_SERVICE.into(), JOIN_GROUP.into()],
            None => Vec::new(),
        },
        DockerStatus::NotRunning => vec![ENABLE_SERVICE.into()],
        DockerStatus::PermissionDenied => vec![JOIN_GROUP.into()],
        DockerStatus::Ready { .. } => Vec::new(),
    }
}

/// El comando de instalación según `ID` y, si no se reconoce, `ID_LIKE`.
fn install_command(os_release: &str) -> Option<&'static str> {
    let field = |key: &str| {
        os_release.lines().find_map(|line| {
            let (k, v) = line.trim().split_once('=')?;
            (k.trim() == key).then(|| v.trim().trim_matches(['"', '\'']).to_ascii_lowercase())
        })
    };
    let id = field("ID").unwrap_or_default();
    let like = field("ID_LIKE").unwrap_or_default();
    std::iter::once(id.as_str())
        .chain(like.split_whitespace())
        .find_map(|token| match token {
            "debian" | "ubuntu" => Some("sudo apt install -y docker.io"),
            "fedora" | "rhel" => Some("sudo dnf install -y docker"),
            "arch" => Some("sudo pacman -S --needed docker"),
            t if t == "suse" || t.starts_with("opensuse") => Some("sudo zypper install -y docker"),
            _ => None,
        })
}

/// Límites de cada contenedor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub cpus: f64,
    pub memory_bytes: u64,
    pub pids: i64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            cpus: 2.0,
            memory_bytes: 2 * 1024 * 1024 * 1024,
            pids: 512,
        }
    }
}

/// Preparar la imagen de entorno de un ejercicio (con red).
#[derive(Debug, Clone, PartialEq)]
pub struct BuildEnv {
    pub base_image: String,
    pub tag: String,
    pub workdir: String,
    pub files: Vec<RunFile>,
    pub install_command: Option<String>,
    pub timeout: Duration,
}

/// Ejecutar un comando en una imagen (sin red).
#[derive(Debug, Clone, PartialEq)]
pub struct RunRequest {
    pub image: String,
    pub workdir: String,
    pub files: Vec<RunFile>,
    pub command: String,
    pub timeout: Duration,
}

/// Resultado de una ejecución.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunOutput {
    /// `None` si se agotó el tiempo.
    pub exit_code: Option<i64>,
    /// stdout y stderr mezclados; solo los últimos 200 KB.
    pub output: String,
    pub duration_ms: u64,
    pub timed_out: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum RunnerError {
    #[error("Docker no está disponible: {0}")]
    Unavailable(DockerStatus),
    #[error("no existe la imagen {0}")]
    ImageNotFound(String),
    #[error("operación cancelada")]
    Cancelled,
    #[error("error de Docker: {0}")]
    Docker(String),
}

/// Progreso de una descarga de imagen; `percent` es `None` si Docker no da
/// tamaños.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullProgress {
    pub image: String,
    pub percent: Option<u8>,
}

/// Una imagen de entorno de ejercicio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvImage {
    pub tag: String,
    /// Tamaño total, con las capas de la imagen base.
    pub size_bytes: u64,
    /// Lo que solo es suyo (sin las capas que comparte con otras imágenes,
    /// p. ej. la base): lo que se libera al borrarla.
    pub own_bytes: u64,
}

#[async_trait]
pub trait ContainerRuntime: Send + Sync {
    async fn status(&self) -> DockerStatus;

    /// Descarga `image` si no está ya en el equipo.
    async fn ensure_image(
        &self,
        image: &str,
        cancel: &CancellationToken,
        on_progress: &(dyn Fn(PullProgress) + Send + Sync),
    ) -> Result<(), RunnerError>;

    /// Contenedor de `base_image` con red: copia `files` a `workdir`, ejecuta
    /// `install_command` (si hay) y, si sale con 0 (o no hay comando), guarda
    /// el contenedor como la imagen `tag`. Con otro código no crea imagen.
    async fn build_env(
        &self,
        req: BuildEnv,
        cancel: &CancellationToken,
    ) -> Result<RunOutput, RunnerError>;

    /// Contenedor de `image` sin red: copia `files` y ejecuta `command`.
    async fn run(
        &self,
        req: RunRequest,
        cancel: &CancellationToken,
    ) -> Result<RunOutput, RunnerError>;

    /// Quitar una imagen inexistente es `Ok`.
    async fn remove_image(&self, tag: &str) -> Result<(), RunnerError>;

    /// Las imágenes de entorno (`lal-exercise-*`).
    async fn env_images(&self) -> Result<Vec<EnvImage>, RunnerError>;

    /// Elimina los contenedores de la app que hayan quedado, y sus imágenes
    /// sin etiqueta; devuelve cuántos contenedores.
    async fn sweep(&self) -> Result<u32, RunnerError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const UBUNTU: &str = "NAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\nID=ubuntu\nID_LIKE=debian\n";
    const FEDORA: &str = "NAME=\"Fedora Linux\"\nID=fedora\nVERSION_ID=41\n";
    const ARCH: &str = "NAME=\"Arch Linux\"\nID=arch\nBUILD_ID=rolling\n";
    const OPENSUSE: &str =
        "NAME=\"openSUSE Tumbleweed\"\nID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"\n";
    const UNKNOWN: &str = "NAME=\"Rara\"\nID=rara\n";

    fn not_installed(os_release: &str) -> Vec<String> {
        help_commands(&DockerStatus::NotInstalled, os_release)
    }

    fn with_service(install: &str) -> Vec<String> {
        vec![install.into(), ENABLE_SERVICE.into(), JOIN_GROUP.into()]
    }

    #[test]
    fn help_commands_by_distro() {
        assert_eq!(
            not_installed(UBUNTU),
            with_service("sudo apt install -y docker.io")
        );
        assert_eq!(
            not_installed(FEDORA),
            with_service("sudo dnf install -y docker")
        );
        assert_eq!(
            not_installed(ARCH),
            with_service("sudo pacman -S --needed docker")
        );
        assert_eq!(
            not_installed(OPENSUSE),
            with_service("sudo zypper install -y docker")
        );
        assert!(not_installed(UNKNOWN).is_empty());
        assert!(not_installed("").is_empty());
    }

    #[test]
    fn help_commands_fall_back_to_id_like() {
        let mint = "ID=linuxmint\nID_LIKE=\"ubuntu debian\"\n";
        assert_eq!(
            not_installed(mint),
            with_service("sudo apt install -y docker.io")
        );
        let rocky = "ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"\n";
        assert_eq!(
            not_installed(rocky),
            with_service("sudo dnf install -y docker")
        );
    }

    #[test]
    fn help_for_not_running_and_permission() {
        assert_eq!(
            help_commands(&DockerStatus::NotRunning, UBUNTU),
            vec!["sudo systemctl enable --now docker".to_string()]
        );
        assert_eq!(
            help_commands(&DockerStatus::PermissionDenied, UBUNTU),
            vec!["sudo usermod -aG docker $USER".to_string()]
        );
        let ready = DockerStatus::Ready {
            version: "29.0.0".into(),
        };
        assert!(help_commands(&ready, UBUNTU).is_empty());
    }

    #[test]
    fn docker_status_json_shape() {
        let cases = [
            (DockerStatus::NotInstalled, json!({"state": "notInstalled"})),
            (DockerStatus::NotRunning, json!({"state": "notRunning"})),
            (
                DockerStatus::PermissionDenied,
                json!({"state": "permissionDenied"}),
            ),
            (
                DockerStatus::Ready {
                    version: "29.1".into(),
                },
                json!({"state": "ready", "version": "29.1"}),
            ),
        ];
        for (status, expected) in cases {
            assert_eq!(serde_json::to_value(&status).unwrap(), expected);
        }
        let report = DockerReport {
            status: DockerStatus::NotRunning,
            commands: vec!["x".into()],
        };
        assert_eq!(
            serde_json::to_value(&report).unwrap(),
            json!({"state": "notRunning", "commands": ["x"]})
        );
    }

    #[test]
    fn limits_default() {
        let limits = Limits::default();
        assert_eq!(limits.cpus, 2.0);
        assert_eq!(limits.memory_bytes, 2 * 1024 * 1024 * 1024);
        assert_eq!(limits.pids, 512);
    }

    fn run_request(image: &str, command: &str) -> RunRequest {
        RunRequest {
            image: image.into(),
            workdir: "/work".into(),
            files: vec![RunFile {
                path: "a.txt".into(),
                bytes: b"hola".to_vec(),
            }],
            command: command.into(),
            timeout: Duration::from_secs(5),
        }
    }

    #[tokio::test]
    async fn fake_runtime_records_requests_in_order() {
        let fake = FakeRuntime::new();
        let cancel = CancellationToken::new();
        let build = BuildEnv {
            base_image: "alpine:3.20".into(),
            tag: "lal-exercise-1".into(),
            workdir: "/work".into(),
            files: Vec::new(),
            install_command: Some("true".into()),
            timeout: Duration::from_secs(5),
        };
        fake.push_run(Scripted::Return(Ok(RunOutput {
            exit_code: Some(3),
            output: "fallo".into(),
            ..RunOutput::default()
        })));

        assert!(matches!(fake.status().await, DockerStatus::Ready { .. }));
        fake.ensure_image("alpine:3.20", &cancel, &|_| {})
            .await
            .unwrap();
        let built = fake.build_env(build.clone(), &cancel).await.unwrap();
        assert_eq!(built.exit_code, Some(0));
        let ran = fake
            .run(run_request("lal-exercise-1", "make test"), &cancel)
            .await
            .unwrap();
        assert_eq!(ran.exit_code, Some(3));
        assert_eq!(ran.output, "fallo");
        // Sin guion: sale con 0.
        let ran = fake
            .run(run_request("lal-exercise-1", "ls"), &cancel)
            .await
            .unwrap();
        assert_eq!(ran.exit_code, Some(0));
        let images = fake.env_images().await.unwrap();
        assert_eq!(
            images,
            vec![EnvImage {
                tag: "lal-exercise-1".into(),
                size_bytes: 0,
                own_bytes: 0
            }]
        );
        fake.remove_image("lal-exercise-1").await.unwrap();
        assert!(matches!(
            fake.run(run_request("lal-exercise-1", "ls"), &cancel).await,
            Err(RunnerError::ImageNotFound(tag)) if tag == "lal-exercise-1"
        ));
        assert_eq!(fake.sweep().await.unwrap(), 0);

        assert_eq!(
            fake.calls(),
            vec![
                FakeCall::Status,
                FakeCall::EnsureImage("alpine:3.20".into()),
                FakeCall::BuildEnv(build),
                FakeCall::Run(run_request("lal-exercise-1", "make test")),
                FakeCall::Run(run_request("lal-exercise-1", "ls")),
                FakeCall::EnvImages,
                FakeCall::RemoveImage("lal-exercise-1".into()),
                FakeCall::Run(run_request("lal-exercise-1", "ls")),
                FakeCall::Sweep,
            ]
        );
    }

    #[tokio::test]
    async fn fake_runtime_scripted_status_and_failures() {
        let fake = FakeRuntime::new();
        fake.set_status(DockerStatus::PermissionDenied);
        assert_eq!(fake.status().await, DockerStatus::PermissionDenied);
        fake.push_ensure_image(Scripted::Return(Err(RunnerError::Docker("red".into()))));
        let cancel = CancellationToken::new();
        assert!(matches!(
            fake.ensure_image("alpine:3.20", &cancel, &|_| {}).await,
            Err(RunnerError::Docker(_))
        ));
        // Un build que no sale con 0 no crea imagen.
        fake.push_build_env(Scripted::Return(Ok(RunOutput {
            exit_code: Some(1),
            ..RunOutput::default()
        })));
        let build = BuildEnv {
            base_image: "alpine:3.20".into(),
            tag: "lal-exercise-2".into(),
            workdir: "/work".into(),
            files: Vec::new(),
            install_command: Some("false".into()),
            timeout: Duration::from_secs(5),
        };
        fake.build_env(build, &cancel).await.unwrap();
        assert!(!fake.has_image("lal-exercise-2"));
    }

    #[tokio::test]
    async fn fake_runtime_blocks_until_cancelled() {
        let fake = std::sync::Arc::new(FakeRuntime::new());
        fake.add_image("img");
        fake.push_run(Scripted::BlockUntilCancelled);
        let cancel = CancellationToken::new();
        let task = {
            let fake = fake.clone();
            let cancel = cancel.clone();
            tokio::spawn(async move { fake.run(run_request("img", "sleep 9"), &cancel).await })
        };
        tokio::task::yield_now().await;
        assert!(!task.is_finished());
        cancel.cancel();
        assert!(matches!(task.await.unwrap(), Err(RunnerError::Cancelled)));
    }

    #[test]
    fn runner_errors_map_to_error_kinds() {
        use crate::Error;
        let kind = |e: RunnerError| serde_json::to_value(Error::from(e)).unwrap();
        let value = kind(RunnerError::Unavailable(DockerStatus::NotRunning));
        assert_eq!(value["kind"], "dockerUnavailable");
        assert_eq!(
            value["message"],
            "Docker no está disponible: el servicio de Docker no está en marcha"
        );
        assert_eq!(kind(RunnerError::Docker("x".into()))["kind"], "docker");
        assert_eq!(
            kind(RunnerError::ImageNotFound("x".into()))["kind"],
            "docker"
        );
        assert_eq!(kind(RunnerError::Cancelled)["kind"], "cancelled");
    }
}
