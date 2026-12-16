//! `ContainerRuntime` sobre la API de Docker Engine (`bollard`). Nunca invoca
//! el comando `docker`.
//!
//! Cada llamada crea su propio contenedor con un nombre único, lo mantiene
//! vivo con un proceso neutro que termina solo poco después del tiempo de la
//! llamada (`keepalive`), crea la carpeta de trabajo, sube
//! los archivos como un tar en memoria y ejecuta el comando con la API de
//! exec. El contenedor se elimina (forzado) siempre al terminar: con éxito,
//! error, tiempo agotado o cancelación; y si el futuro se abandona a medias,
//! `Container` lo elimina desde una tarea aparte al soltarse.

use super::*;
use bollard::Docker;
use bollard::body_full;
use bollard::container::LogOutput;
use bollard::errors::Error as BollardError;
use bollard::exec::{CreateExecOptions, StartExecResults};
use bollard::models::{ContainerConfig, ContainerCreateBody, HostConfig, ImageInspect};
use bollard::query_parameters::{
    CommitContainerOptionsBuilder, CreateContainerOptionsBuilder, CreateImageOptionsBuilder,
    ListContainersOptionsBuilder, ListImagesOptionsBuilder, RemoveContainerOptionsBuilder,
    RemoveImageOptionsBuilder, TagImageOptionsBuilder, UploadToContainerOptionsBuilder,
};
use futures::StreamExt;
use std::collections::{BTreeSet, HashMap};
use std::future::Future;
use std::sync::Mutex;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Tiempo máximo para saber el estado de Docker: un demonio colgado no debe
/// bloquear la UI.
const STATUS_TIMEOUT: Duration = Duration::from_secs(3);
/// Margen del proceso principal del contenedor sobre el tiempo del comando:
/// cubre crear la carpeta, subir los archivos y guardar la imagen.
const KEEPALIVE_GRACE: Duration = Duration::from_secs(30);
/// Tras terminar el proceso principal de un exec, lo que se espera a la
/// salida que ya iba de camino.
const DRAIN_GRACE: Duration = Duration::from_millis(200);
/// Socket de Docker si no hay `DOCKER_HOST`.
const DEFAULT_HOST: &str = "unix:///var/run/docker.sock";
/// Para los exec de servicio (crear el directorio, quitar ficheros).
const HOUSEKEEPING_TIMEOUT: Duration = Duration::from_secs(30);
const TRUNCATED_NOTICE: &str =
    "[se descartó la salida anterior: solo se conservan los últimos 200 KB]";

pub struct DockerRuntime {
    host: String,
    limits: Limits,
    /// Cliente con la versión de la API ya negociada; se crea la primera vez
    /// que Docker responde.
    client: Mutex<Option<Docker>>,
}

impl DockerRuntime {
    /// Socket local por defecto, respetando `DOCKER_HOST`. No falla: el
    /// estado se averigua en `status`.
    pub fn connect() -> Self {
        let host = std::env::var("DOCKER_HOST")
            .ok()
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| DEFAULT_HOST.to_owned());
        Self::with_host(&host)
    }

    fn with_host(host: &str) -> Self {
        Self {
            host: host.to_owned(),
            limits: Limits::default(),
            client: Mutex::new(None),
        }
    }

    async fn client(&self) -> Result<Docker, RunnerError> {
        if let Some(docker) = self.client.lock().unwrap().clone() {
            return Ok(docker);
        }
        let docker = Docker::connect_with_host(&self.host)?;
        let docker = tokio::time::timeout(STATUS_TIMEOUT, docker.negotiate_version())
            .await
            .map_err(|_| RunnerError::Unavailable(DockerStatus::NotRunning))??;
        *self.client.lock().unwrap() = Some(docker.clone());
        Ok(docker)
    }

    /// Configuración común de todo contenedor de la app. Su proceso
    /// principal no hace nada (solo lo mantiene vivo para subir archivos y
    /// ejecutar el comando) y termina solo tras `timeout` más
    /// [`KEEPALIVE_GRACE`]: si no se llega a eliminar, no queda en marcha.
    fn container_body(
        &self,
        image: &str,
        workdir: &str,
        network: Network,
        timeout: Duration,
    ) -> ContainerCreateBody {
        let memory = i64::try_from(self.limits.memory_bytes).unwrap_or(i64::MAX);
        let host_config = HostConfig {
            nano_cpus: Some((self.limits.cpus * 1e9) as i64),
            memory: Some(memory),
            // Igual que `memory`: sin swap adicional.
            memory_swap: Some(memory),
            pids_limit: Some(self.limits.pids),
            // Al ejecutar se retiran todas las capacidades. Al instalar se
            // conservan las de Docker por defecto porque los gestores de
            // paquetes (apt, npm como root…) necesitan CHOWN, SETUID,
            // DAC_OVERRIDE…; `no-new-privileges` se mantiene en ambos casos.
            cap_drop: match network {
                Network::None => Some(vec!["ALL".into()]),
                Network::Default => None,
            },
            security_opt: Some(vec!["no-new-privileges".into()]),
            privileged: Some(false),
            network_mode: match network {
                Network::None => Some("none".into()),
                Network::Default => None,
            },
            auto_remove: Some(false),
            binds: None,
            mounts: None,
            devices: None,
            ..Default::default()
        };
        ContainerCreateBody {
            image: Some(image.to_owned()),
            entrypoint: Some(keepalive(timeout)),
            working_dir: Some(workdir.to_owned()),
            labels: Some(app_labels()),
            network_disabled: Some(network == Network::None),
            host_config: Some(host_config),
            ..Default::default()
        }
    }

    /// Crea y arranca un contenedor, crea `workdir` y sube los archivos.
    async fn start_container(
        &self,
        docker: &Docker,
        body: ContainerCreateBody,
        workdir: &str,
        tar: Option<Vec<u8>>,
        cancel: &CancellationToken,
    ) -> Result<Container, RunnerError> {
        // El guardián existe antes de pedir el contenedor: si se cancela con
        // la petición en vuelo, se elimina igualmente por su nombre.
        let container = Container::new(docker.clone());
        match prepare(docker, &container.name, body, workdir, tar, cancel).await {
            Ok(()) => Ok(container),
            Err(e) => {
                container.remove().await;
                Err(e)
            }
        }
    }

    /// Guarda el contenedor como la imagen `tag`, con la etiqueta de la app y
    /// el Cmd/Entrypoint de la imagen base, y sustituye la anterior.
    async fn commit(
        &self,
        docker: &Docker,
        container: &Container,
        tag: &str,
        base: &ImageInspect,
        cancel: &CancellationToken,
    ) -> Result<(), RunnerError> {
        let previous = match or_cancel(cancel, docker.inspect_image(tag)).await? {
            Ok(image) => image.id,
            Err(e) if is_not_found(&e) => None,
            Err(e) => return Err(e.into()),
        };
        let base_config = base.config.clone().unwrap_or_default();
        let mut labels = base_config.labels.unwrap_or_default();
        labels.extend(app_labels());
        // Docker completa con la configuración del contenedor lo que vaya
        // vacío; `Entrypoint: []` explícito evita heredar el `KEEPALIVE`.
        let config = ContainerConfig {
            cmd: Some(base_config.cmd.unwrap_or_default()),
            entrypoint: Some(base_config.entrypoint.unwrap_or_default()),
            labels: Some(labels),
            ..Default::default()
        };
        let (repo, version) = split_tag(tag);
        let options = CommitContainerOptionsBuilder::new()
            .container(&container.name)
            .repo(repo)
            .tag(version)
            .pause(true)
            .build();
        // El commit no se corta a medias (dejaría la etiqueta en un estado
        // desconocido): se espera y, si mientras tanto se canceló, se deshace.
        let committed = docker.commit_container(options, config).await?;
        if cancel.is_cancelled() {
            let _ = docker
                .remove_image(&committed.id, None::<RemoveImageOptions>, None)
                .await;
            if let Some(previous) = previous {
                let options = TagImageOptionsBuilder::new()
                    .repo(repo)
                    .tag(version)
                    .build();
                let _ = docker.tag_image(&previous, Some(options)).await;
            }
            return Err(RunnerError::Cancelled);
        }
        if let Some(previous) = previous.filter(|p| *p != committed.id) {
            // Si algún contenedor la usa todavía, se queda (y `env_images` no
            // la lista porque ya no tiene etiqueta).
            let _ = docker
                .remove_image(&previous, None::<RemoveImageOptions>, None)
                .await;
        }
        Ok(())
    }
}

type RemoveImageOptions = bollard::query_parameters::RemoveImageOptions;

/// Crea y arranca el contenedor `name`, crea `workdir` y sube el tar.
async fn prepare(
    docker: &Docker,
    name: &str,
    body: ContainerCreateBody,
    workdir: &str,
    tar: Option<Vec<u8>>,
    cancel: &CancellationToken,
) -> Result<(), RunnerError> {
    let image = body.image.clone().unwrap_or_default();
    let options = CreateContainerOptionsBuilder::new().name(name).build();
    match or_cancel(cancel, docker.create_container(Some(options), body)).await? {
        Err(e) if is_not_found(&e) => return Err(RunnerError::ImageNotFound(image)),
        other => other?,
    };
    cancellable(cancel, docker.start_container(name, None)).await?;
    let mkdir = vec!["mkdir".into(), "-p".into(), workdir.to_owned()];
    let made = exec(docker, name, mkdir, None, HOUSEKEEPING_TIMEOUT, cancel).await?;
    if made.exit_code != Some(0) {
        return Err(RunnerError::Docker(format!(
            "no se pudo crear la carpeta de trabajo {workdir}: {}",
            made.output.trim()
        )));
    }
    if let Some(tar) = tar {
        let options = UploadToContainerOptionsBuilder::new().path(workdir).build();
        let upload = docker.upload_to_container(name, Some(options), body_full(tar.into()));
        cancellable(cancel, upload).await?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Network {
    /// Sin red: ejecución de código y tests.
    None,
    /// La red por defecto de Docker: solo para instalar dependencias.
    Default,
}

/// `sleep <timeout + gracia>` en segundos, redondeando hacia arriba. `sleep`
/// existe en alpine y en debian.
fn keepalive(timeout: Duration) -> Vec<String> {
    let lifetime = timeout + KEEPALIVE_GRACE;
    let secs = lifetime.as_secs() + u64::from(lifetime.subsec_nanos() > 0);
    vec!["sleep".into(), secs.to_string()]
}

fn app_labels() -> HashMap<String, String> {
    HashMap::from([(LABEL_KEY.to_owned(), LABEL_VALUE.to_owned())])
}

fn label_filter() -> HashMap<String, Vec<String>> {
    HashMap::from([(
        "label".to_owned(),
        vec![format!("{LABEL_KEY}={LABEL_VALUE}")],
    )])
}

/// `repo:tag` → (`repo`, `tag`); sin etiqueta, `latest`.
fn split_tag(image: &str) -> (&str, &str) {
    match image.rsplit_once(':') {
        Some((repo, tag)) if !tag.contains('/') => (repo, tag),
        _ => (image, "latest"),
    }
}

/// Un contenedor de la app. Se elimina con `remove`; si se suelta sin
/// eliminarlo (futuro abandonado), lo elimina una tarea aparte.
struct Container {
    docker: Docker,
    name: String,
    removed: bool,
}

impl Container {
    fn new(docker: Docker) -> Self {
        Self {
            docker,
            name: format!("lal-{}", uuid::Uuid::new_v4().simple()),
            removed: false,
        }
    }

    async fn remove(mut self) {
        self.removed = true;
        remove_container(&self.docker, &self.name).await;
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        if self.removed {
            return;
        }
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let docker = self.docker.clone();
            let name = std::mem::take(&mut self.name);
            handle.spawn(async move { remove_container(&docker, &name).await });
        }
    }
}

/// Elimina (forzado, con sus volúmenes anónimos) un contenedor. Si no existe
/// o ya se está eliminando, no hay nada que hacer; lo que quede lo recoge
/// `sweep`.
async fn remove_container(docker: &Docker, name: &str) -> bool {
    let options = RemoveContainerOptionsBuilder::new()
        .force(true)
        .v(true)
        .build();
    docker.remove_container(name, Some(options)).await.is_ok()
}

impl From<BollardError> for RunnerError {
    fn from(e: BollardError) -> Self {
        match connection_status(&e) {
            Some(status) => RunnerError::Unavailable(status),
            None => RunnerError::Docker(e.to_string()),
        }
    }
}

/// Estado de Docker si el error es de conexión con el demonio.
fn connection_status(e: &BollardError) -> Option<DockerStatus> {
    match e {
        BollardError::SocketNotFoundError(_) => Some(DockerStatus::NotInstalled),
        BollardError::RequestTimeoutError => Some(DockerStatus::NotRunning),
        BollardError::IOError { err } => Some(io_status(err)),
        BollardError::HyperLegacyError { err } if err.is_connect() => {
            let mut source = std::error::Error::source(err);
            while let Some(inner) = source {
                if let Some(io) = inner.downcast_ref::<std::io::Error>() {
                    return Some(io_status(io));
                }
                source = inner.source();
            }
            Some(DockerStatus::NotRunning)
        }
        _ => None,
    }
}

fn io_status(e: &std::io::Error) -> DockerStatus {
    match e.kind() {
        std::io::ErrorKind::NotFound => DockerStatus::NotInstalled,
        std::io::ErrorKind::PermissionDenied => DockerStatus::PermissionDenied,
        _ => DockerStatus::NotRunning,
    }
}

fn is_not_found(e: &BollardError) -> bool {
    matches!(
        e,
        BollardError::DockerResponseServerError {
            status_code: 404,
            ..
        }
    )
}

/// Lo propio de una imagen: su tamaño menos lo compartido con otras. Sin el
/// dato de lo compartido (`-1`), todo su tamaño.
fn own_size(size: i64, shared: i64) -> u64 {
    let size = u64::try_from(size).unwrap_or(0);
    match u64::try_from(shared) {
        Ok(shared) => size.saturating_sub(shared),
        Err(_) => size,
    }
}

/// Un fallo de descarga que dice que la etiqueta (el manifiesto) no existe:
/// un 404 del daemon o, si llega dentro del flujo de la descarga, un error
/// con «manifest unknown» o «manifest for … not found». Otros fallos (red,
/// límite de descargas, daemon) no lo son.
fn is_missing_manifest(e: &BollardError) -> bool {
    match e {
        BollardError::DockerStreamError { error } => {
            let error = error.to_ascii_lowercase();
            error.contains("manifest unknown")
                || (error.contains("manifest for") && error.contains("not found"))
        }
        other => is_not_found(other),
    }
}

/// `Err(Cancelled)` si se cancela antes de que `fut` termine; si no, su
/// resultado tal cual. Si ambas cosas están listas a la vez, gana la
/// cancelación.
async fn or_cancel<F: Future>(
    cancel: &CancellationToken,
    fut: F,
) -> Result<F::Output, RunnerError> {
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(RunnerError::Cancelled),
        output = fut => Ok(output),
    }
}

/// Como `or_cancel`, convirtiendo el error de Docker.
async fn cancellable<T, E: Into<RunnerError>>(
    cancel: &CancellationToken,
    fut: impl Future<Output = Result<T, E>>,
) -> Result<T, RunnerError> {
    or_cancel(cancel, fut).await?.map_err(Into::into)
}

/// Ejecuta `cmd` en el contenedor (sin shell de por medio) y recoge stdout y
/// stderr mezclados. Al agotar `timeout` devuelve `timed_out` con la salida
/// recogida hasta entonces; quien llama elimina el contenedor, y con él el
/// proceso.
async fn exec(
    docker: &Docker,
    container: &str,
    cmd: Vec<String>,
    workdir: Option<&str>,
    timeout: Duration,
    cancel: &CancellationToken,
) -> Result<RunOutput, RunnerError> {
    let options = CreateExecOptions {
        attach_stdout: Some(true),
        attach_stderr: Some(true),
        tty: Some(false),
        cmd: Some(cmd),
        working_dir: workdir.map(str::to_owned),
        ..Default::default()
    };
    let created = cancellable(cancel, docker.create_exec(container, options)).await?;
    let started = Instant::now();
    let mut buffer = OutputBuffer::new(MAX_OUTPUT_BYTES);
    let finished = {
        let collect = async {
            let StartExecResults::Attached { mut output, .. } =
                docker.start_exec(&created.id, None).await?
            else {
                return Err(RunnerError::Docker("exec sin salida adjunta".into()));
            };
            let mut push = |chunk: LogOutput| match chunk {
                LogOutput::StdOut { message }
                | LogOutput::StdErr { message }
                | LogOutput::Console { message } => buffer.push(&message),
                LogOutput::StdIn { .. } => {}
            };
            // Se lee la salida y, a la vez, se sondea el estado del exec: un
            // hijo en segundo plano (`servidor & tests`) puede mantener la
            // salida abierta cuando el proceso principal ya terminó. El
            // sondeo avanza junto a la lectura, sin pararla: Docker puede
            // retener la respuesta mientras espera a que se lea la salida.
            let exited = async {
                let mut backoff = Backoff::new();
                loop {
                    tokio::time::sleep(backoff.next()).await;
                    if let Some(code) = exec_exit(docker, &created.id).await? {
                        return Ok::<_, RunnerError>(code);
                    }
                }
            };
            tokio::pin!(exited);
            loop {
                tokio::select! {
                    chunk = output.next() => match chunk {
                        Some(chunk) => push(chunk?),
                        None => break,
                    },
                    code = &mut exited => {
                        let code = code?;
                        // Lo que ya iba de camino, sin esperar al hijo.
                        let drain = async {
                            while let Some(Ok(chunk)) = output.next().await {
                                push(chunk);
                            }
                        };
                        let _ = tokio::time::timeout(DRAIN_GRACE, drain).await;
                        return Ok(code);
                    }
                }
            }
            exit_code(docker, &created.id).await
        };
        or_cancel(cancel, tokio::time::timeout(timeout, collect)).await?
    };
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let (exit_code, timed_out) = match finished {
        Ok(code) => (code?, false),
        Err(_elapsed) => (None, true),
    };
    Ok(RunOutput {
        exit_code,
        output: buffer.finish(),
        duration_ms,
        timed_out,
    })
}

/// `sh -c command` con stderr redirigido a stdout desde el principio: Docker
/// entrega cada flujo por separado y no conserva el orden entre ellos.
fn shell(command: &str) -> Vec<String> {
    vec!["sh".into(), "-c".into(), format!("exec 2>&1\n{command}")]
}

/// Intervalos crecientes para sondear el estado de un exec: rápido al
/// principio, sin cargar a Docker si el comando tarda.
struct Backoff {
    next: Duration,
}

impl Backoff {
    const FIRST: Duration = Duration::from_millis(20);
    const MAX: Duration = Duration::from_millis(250);

    fn new() -> Self {
        Self { next: Self::FIRST }
    }

    fn next(&mut self) -> Duration {
        let current = self.next;
        self.next = (current * 2).min(Self::MAX);
        current
    }
}

/// `Some(código)` si el proceso principal del exec ya terminó.
async fn exec_exit(docker: &Docker, exec_id: &str) -> Result<Option<Option<i64>>, RunnerError> {
    let inspect = docker.inspect_exec(exec_id).await?;
    Ok((inspect.running != Some(true)).then_some(inspect.exit_code))
}

/// Código de salida de un exec cuya salida ya terminó. El comando puede
/// haber cerrado su salida y seguir en marcha: se espera sin tope propio, que
/// ya lo pone el tiempo de la ejecución.
async fn exit_code(docker: &Docker, exec_id: &str) -> Result<Option<i64>, RunnerError> {
    let mut backoff = Backoff::new();
    loop {
        if let Some(code) = exec_exit(docker, exec_id).await? {
            return Ok(code);
        }
        tokio::time::sleep(backoff.next()).await;
    }
}

/// Guarda solo los últimos `limit` bytes de la salida, sin retener nunca más
/// del doble aunque el comando escriba gigas.
struct OutputBuffer {
    bytes: Vec<u8>,
    limit: usize,
    total: u64,
}

impl OutputBuffer {
    fn new(limit: usize) -> Self {
        Self {
            bytes: Vec::new(),
            limit,
            total: 0,
        }
    }

    fn push(&mut self, chunk: &[u8]) {
        self.total += chunk.len() as u64;
        if chunk.len() >= self.limit {
            self.bytes.clear();
            self.bytes
                .extend_from_slice(&chunk[chunk.len() - self.limit..]);
            return;
        }
        self.bytes.extend_from_slice(chunk);
        // Se recorta por tandas para no mover el búfer en cada trozo.
        if self.bytes.len() > 2 * self.limit {
            let excess = self.bytes.len() - self.limit;
            self.bytes.drain(..excess);
        }
    }

    fn finish(mut self) -> String {
        if self.bytes.len() > self.limit {
            let excess = self.bytes.len() - self.limit;
            self.bytes.drain(..excess);
        }
        if self.total <= self.limit as u64 {
            return String::from_utf8_lossy(&self.bytes).into_owned();
        }
        // El corte puede caer a mitad de un carácter: se saltan sus restos.
        let start = self
            .bytes
            .iter()
            .take(3)
            .take_while(|b| (**b & 0xC0) == 0x80)
            .count();
        format!(
            "{TRUNCATED_NOTICE}\n{}",
            String::from_utf8_lossy(&self.bytes[start..])
        )
    }
}

/// Rechaza rutas absolutas, con `..`, `.` o componentes vacíos. Ya se
/// validaron antes, pero aquí se copian a un contenedor: no se salta nada en
/// silencio.
fn check_path(path: &str) -> Result<(), RunnerError> {
    let bad = path.is_empty()
        || path.starts_with('/')
        || path.contains('\\')
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..");
    if bad {
        return Err(RunnerError::Docker(format!(
            "ruta no válida en los archivos a copiar: {path:?}"
        )));
    }
    Ok(())
}

/// Tar en memoria con los archivos (0644) y entradas explícitas para sus
/// carpetas (0755), para no depender de cómo las crea Docker al extraer.
fn build_tar(files: &[RunFile]) -> Result<Vec<u8>, RunnerError> {
    let mut dirs = BTreeSet::new();
    for file in files {
        check_path(&file.path)?;
        let mut prefix = String::new();
        let parts: Vec<&str> = file.path.split('/').collect();
        for part in &parts[..parts.len() - 1] {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(part);
            dirs.insert(prefix.clone());
        }
    }
    let mtime = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let header = |kind: tar::EntryType, mode: u32, size: u64| {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_mode(mode);
        header.set_size(size);
        header.set_mtime(mtime);
        header.set_uid(0);
        header.set_gid(0);
        header
    };
    let tar_error =
        |e: std::io::Error| RunnerError::Docker(format!("no se pudo preparar el tar: {e}"));
    let mut builder = tar::Builder::new(Vec::new());
    // `BTreeSet` ordena cada carpeta antes que las que contiene.
    for dir in &dirs {
        let mut header = header(tar::EntryType::Directory, 0o755, 0);
        builder
            .append_data(&mut header, format!("{dir}/"), std::io::empty())
            .map_err(tar_error)?;
    }
    for file in files {
        let mut header = header(tar::EntryType::Regular, 0o644, file.bytes.len() as u64);
        builder
            .append_data(&mut header, &file.path, file.bytes.as_slice())
            .map_err(tar_error)?;
    }
    builder.into_inner().map_err(tar_error)
}

#[async_trait]
impl ContainerRuntime for DockerRuntime {
    async fn status(&self) -> DockerStatus {
        let version = async {
            let docker = self.client().await?;
            Ok::<_, RunnerError>(docker.version().await?)
        };
        match tokio::time::timeout(STATUS_TIMEOUT, version).await {
            Ok(Ok(version)) => DockerStatus::Ready {
                version: version.version.unwrap_or_default(),
            },
            Ok(Err(RunnerError::Unavailable(status))) => status,
            Ok(Err(_)) | Err(_) => DockerStatus::NotRunning,
        }
    }

    async fn ensure_image(
        &self,
        image: &str,
        cancel: &CancellationToken,
        on_progress: &(dyn Fn(PullProgress) + Send + Sync),
    ) -> Result<(), RunnerError> {
        let docker = cancellable(cancel, self.client()).await?;
        match or_cancel(cancel, docker.inspect_image(image)).await? {
            Ok(_) => return Ok(()),
            Err(e) if is_not_found(&e) => {}
            Err(e) => return Err(e.into()),
        }
        let progress = |percent| {
            on_progress(PullProgress {
                image: image.to_owned(),
                percent,
            })
        };
        progress(None);
        let options = if image.contains('@') {
            CreateImageOptionsBuilder::new().from_image(image).build()
        } else {
            let (repo, tag) = split_tag(image);
            CreateImageOptionsBuilder::new()
                .from_image(repo)
                .tag(tag)
                .build()
        };
        let mut stream = docker.create_image(Some(options), None, None);
        let mut pull = PullTracker::default();
        while let Some(item) = or_cancel(cancel, stream.next()).await? {
            let info = match item {
                Ok(info) => info,
                Err(e) if is_missing_manifest(&e) => {
                    return Err(RunnerError::ImageNotFound(image.to_owned()));
                }
                Err(e) => return Err(e.into()),
            };
            let detail = info.progress_detail.unwrap_or_default();
            if let Some(percent) = pull.update(
                info.id.as_deref(),
                info.status.as_deref(),
                detail.current,
                detail.total,
            ) {
                progress(Some(percent));
            }
        }
        progress(Some(100));
        Ok(())
    }

    async fn build_env(
        &self,
        req: BuildEnv,
        cancel: &CancellationToken,
    ) -> Result<RunOutput, RunnerError> {
        let tar = (!req.files.is_empty())
            .then(|| build_tar(&req.files))
            .transpose()?;
        let docker = cancellable(cancel, self.client()).await?;
        let base = match or_cancel(cancel, docker.inspect_image(&req.base_image)).await? {
            Ok(base) => base,
            Err(e) if is_not_found(&e) => {
                return Err(RunnerError::ImageNotFound(req.base_image));
            }
            Err(e) => return Err(e.into()),
        };
        let body =
            self.container_body(&req.base_image, &req.workdir, Network::Default, req.timeout);
        let container = self
            .start_container(&docker, body, &req.workdir, tar, cancel)
            .await?;
        let result = async {
            let output = match &req.install_command {
                Some(command) => {
                    let cmd = shell(command);
                    exec(
                        &docker,
                        &container.name,
                        cmd,
                        Some(&req.workdir),
                        req.timeout,
                        cancel,
                    )
                    .await?
                }
                None => RunOutput {
                    exit_code: Some(0),
                    ..RunOutput::default()
                },
            };
            if output.exit_code == Some(0) {
                // Los ficheros subidos (código inicial y pruebas ocultas) no
                // se quedan en la imagen: `run` sube los actuales y no borra
                // nada, así que un fichero renombrado seguiría con su nombre
                // viejo. Lo que la instalación genera aparte (dependencias,
                // cachés) se conserva; si reescribió uno de estos ficheros
                // (un lockfile), `run` vuelve a subir la versión del usuario.
                if !req.files.is_empty() {
                    let mut rm = vec!["rm".to_owned(), "-f".into(), "--".into()];
                    rm.extend(req.files.iter().map(|f| f.path.clone()));
                    let removed = exec(
                        &docker,
                        &container.name,
                        rm,
                        Some(&req.workdir),
                        HOUSEKEEPING_TIMEOUT,
                        cancel,
                    )
                    .await?;
                    if removed.exit_code != Some(0) {
                        return Err(RunnerError::Docker(format!(
                            "no se pudieron quitar los ficheros subidos: {}",
                            removed.output
                        )));
                    }
                }
                if cancel.is_cancelled() {
                    return Err(RunnerError::Cancelled);
                }
                self.commit(&docker, &container, &req.tag, &base, cancel)
                    .await?;
            }
            Ok(output)
        }
        .await;
        container.remove().await;
        result
    }

    async fn run(
        &self,
        req: RunRequest,
        cancel: &CancellationToken,
    ) -> Result<RunOutput, RunnerError> {
        let tar = (!req.files.is_empty())
            .then(|| build_tar(&req.files))
            .transpose()?;
        let docker = cancellable(cancel, self.client()).await?;
        let body = self.container_body(&req.image, &req.workdir, Network::None, req.timeout);
        let container = self
            .start_container(&docker, body, &req.workdir, tar, cancel)
            .await?;
        let cmd = shell(&req.command);
        let result = exec(
            &docker,
            &container.name,
            cmd,
            Some(&req.workdir),
            req.timeout,
            cancel,
        )
        .await;
        container.remove().await;
        result
    }

    async fn remove_image(&self, tag: &str) -> Result<(), RunnerError> {
        let docker = self.client().await?;
        let image = match docker.inspect_image(tag).await {
            Ok(image) => image,
            Err(e) if is_not_found(&e) => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let labels = image.config.and_then(|c| c.labels).unwrap_or_default();
        if labels.get(LABEL_KEY).map(String::as_str) != Some(LABEL_VALUE) {
            return Err(RunnerError::Docker(format!(
                "la imagen {tag} no es de la app"
            )));
        }
        let options = RemoveImageOptionsBuilder::new().force(true).build();
        match docker.remove_image(tag, Some(options), None).await {
            Ok(_) => Ok(()),
            Err(e) if is_not_found(&e) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }

    async fn env_images(&self) -> Result<Vec<EnvImage>, RunnerError> {
        let docker = self.client().await?;
        // Con `shared_size`, Docker calcula lo que cada imagen comparte con
        // otras (la base); lo propio es el resto.
        let options = ListImagesOptionsBuilder::new()
            .filters(&label_filter())
            .shared_size(true)
            .build();
        let mut images: Vec<EnvImage> = docker
            .list_images(Some(options))
            .await?
            .into_iter()
            .flat_map(|summary| {
                let size_bytes = u64::try_from(summary.size).unwrap_or(0);
                let own_bytes = own_size(summary.size, summary.shared_size);
                summary.repo_tags.into_iter().filter_map(move |tag| {
                    let tag = tag.strip_suffix(":latest").unwrap_or(&tag).to_owned();
                    tag.starts_with(ENV_IMAGE_PREFIX).then_some(EnvImage {
                        tag,
                        size_bytes,
                        own_bytes,
                    })
                })
            })
            .collect();
        images.sort_by(|a, b| a.tag.cmp(&b.tag));
        Ok(images)
    }

    /// Pensado para el arranque de la app: también elimina los contenedores
    /// de ejecuciones en curso. Después quita las imágenes de la app que
    /// quedaron sin etiqueta (una imagen de entorno sustituida mientras un
    /// contenedor la usaba); nunca una con etiqueta ni una ajena.
    async fn sweep(&self) -> Result<u32, RunnerError> {
        let docker = self.client().await?;
        let options = ListContainersOptionsBuilder::new()
            .all(true)
            .filters(&label_filter())
            .build();
        let mut removed = 0;
        for summary in docker.list_containers(Some(options)).await? {
            if let Some(id) = summary.id
                && remove_container(&docker, &id).await
            {
                removed += 1;
            }
        }
        let mut filters = label_filter();
        filters.insert("dangling".to_owned(), vec!["true".to_owned()]);
        let options = ListImagesOptionsBuilder::new().filters(&filters).build();
        for image in docker.list_images(Some(options)).await? {
            let labels = &image.labels;
            if image.repo_tags.is_empty()
                && labels.get(LABEL_KEY).map(String::as_str) == Some(LABEL_VALUE)
            {
                // Si algo la usa todavía, se queda para la próxima vez.
                let _ = docker
                    .remove_image(&image.id, None::<RemoveImageOptions>, None)
                    .await;
            }
        }
        Ok(removed)
    }
}

/// Convierte el progreso por capas de una descarga en un porcentaje global
/// que nunca retrocede.
#[derive(Default)]
struct PullTracker {
    layers: HashMap<String, (i64, i64)>,
    last: Option<u8>,
}

impl PullTracker {
    /// El nuevo porcentaje, si sube.
    fn update(
        &mut self,
        id: Option<&str>,
        status: Option<&str>,
        current: Option<i64>,
        total: Option<i64>,
    ) -> Option<u8> {
        let id = id?;
        match (status, current, total) {
            (Some("Downloading"), Some(current), Some(total)) if total > 0 => {
                self.layers
                    .insert(id.to_owned(), (current.clamp(0, total), total));
            }
            (Some("Download complete" | "Pull complete" | "Already exists"), _, _) => {
                if let Some(layer) = self.layers.get_mut(id) {
                    layer.0 = layer.1;
                }
            }
            _ => return None,
        }
        let (done, total) = self.layers.values().fold((0i128, 0i128), |(d, t), (c, l)| {
            (d + *c as i128, t + *l as i128)
        });
        if total == 0 {
            return None;
        }
        // El 100 se reserva para cuando termina la descarga entera.
        let percent = ((done * 100) / total).min(99) as u8;
        if self.last.is_some_and(|last| percent <= last) {
            return None;
        }
        self.last = Some(percent);
        Some(percent)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn file(path: &str, bytes: &[u8]) -> RunFile {
        RunFile {
            path: path.into(),
            bytes: bytes.to_vec(),
        }
    }

    #[test]
    fn own_size_subtracts_shared_layers() {
        assert_eq!(own_size(1_000, 900), 100);
        assert_eq!(own_size(1_000, -1), 1_000);
        assert_eq!(own_size(1_000, 2_000), 0);
        assert_eq!(own_size(-5, 0), 0);
    }

    #[test]
    fn missing_manifest_is_told_apart_from_other_pull_errors() {
        let stream = |error: &str| BollardError::DockerStreamError {
            error: error.to_owned(),
        };
        let server = |status_code: u16, message: &str| BollardError::DockerResponseServerError {
            status_code,
            message: message.to_owned(),
        };
        for missing in [
            stream("manifest for node:99 not found: manifest unknown: manifest unknown"),
            stream("manifest unknown"),
            server(404, "manifest for alpine:x not found"),
        ] {
            assert!(is_missing_manifest(&missing), "{missing:?}");
        }
        for other in [
            stream("toomanyrequests: You have reached your pull rate limit"),
            stream("Get \"https://registry-1.docker.io/v2/\": dial tcp: lookup failed"),
            server(
                500,
                "Get https://registry-1.docker.io/v2/: net/http: timeout",
            ),
        ] {
            assert!(!is_missing_manifest(&other), "{other:?}");
        }
    }

    #[test]
    fn tar_has_directories_before_files_with_modes() {
        let tar = build_tar(&[
            file("src/app/main.rs", b"fn main() {}"),
            file("a.txt", b"a"),
        ])
        .unwrap();
        let mut archive = tar::Archive::new(tar.as_slice());
        let mut entries = Vec::new();
        for entry in archive.entries().unwrap() {
            let mut entry = entry.unwrap();
            let path = entry.path().unwrap().to_string_lossy().into_owned();
            let mode = entry.header().mode().unwrap();
            let kind = entry.header().entry_type();
            let mut content = String::new();
            entry.read_to_string(&mut content).unwrap();
            entries.push((path, mode, kind.is_dir(), content));
        }
        assert_eq!(
            entries,
            vec![
                ("src/".into(), 0o755, true, String::new()),
                ("src/app/".into(), 0o755, true, String::new()),
                (
                    "src/app/main.rs".into(),
                    0o644,
                    false,
                    "fn main() {}".into()
                ),
                ("a.txt".into(), 0o644, false, "a".into()),
            ]
        );
    }

    #[test]
    fn tar_rejects_unsafe_paths() {
        for path in [
            "",
            "/etc/passwd",
            "../x",
            "a/../../x",
            "a//b",
            "./a",
            "a/",
            "a\\b",
        ] {
            match build_tar(&[file(path, b"x")]) {
                Err(RunnerError::Docker(msg)) => assert!(msg.contains("ruta no válida"), "{msg}"),
                other => panic!("{path:?}: {other:?}"),
            }
        }
    }

    #[test]
    fn output_buffer_keeps_everything_under_the_limit() {
        let mut buffer = OutputBuffer::new(10);
        buffer.push(b"hola ");
        buffer.push(b"mundo");
        assert_eq!(buffer.finish(), "hola mundo");
    }

    #[test]
    fn output_buffer_keeps_the_last_bytes_with_a_notice() {
        let mut buffer = OutputBuffer::new(4);
        for chunk in [b"abc".as_slice(), b"def", b"ghi", b"jk"] {
            buffer.push(chunk);
            assert!(buffer.bytes.len() <= 8);
        }
        assert_eq!(buffer.finish(), format!("{TRUNCATED_NOTICE}\nhijk"));

        let mut buffer = OutputBuffer::new(4);
        buffer.push(b"0123456789");
        assert_eq!(buffer.finish(), format!("{TRUNCATED_NOTICE}\n6789"));
    }

    #[test]
    fn output_buffer_skips_a_split_character() {
        let mut buffer = OutputBuffer::new(3);
        buffer.push("xñab".as_bytes()); // ñ = 2 bytes: se corta por la mitad.
        assert_eq!(buffer.finish(), format!("{TRUNCATED_NOTICE}\nab"));
    }

    #[test]
    fn output_buffer_stays_bounded_with_huge_output() {
        let mut buffer = OutputBuffer::new(MAX_OUTPUT_BYTES);
        let chunk = vec![b'x'; 8 * 1024];
        for _ in 0..2_000 {
            buffer.push(&chunk);
            assert!(buffer.bytes.len() <= 2 * MAX_OUTPUT_BYTES);
        }
        let output = buffer.finish();
        assert_eq!(output.len(), TRUNCATED_NOTICE.len() + 1 + MAX_OUTPUT_BYTES);
    }

    #[test]
    fn pull_progress_is_monotonic() {
        let mut pull = PullTracker::default();
        let mut step =
            |id: Option<&str>, status: &str, current: Option<i64>, total: Option<i64>| {
                pull.update(id, Some(status), current, total)
            };
        assert_eq!(step(None, "Pulling from library/alpine", None, None), None);
        assert_eq!(step(Some("a"), "Pulling fs layer", None, None), None);
        assert_eq!(
            step(Some("a"), "Downloading", Some(50), Some(100)),
            Some(50)
        );
        // Aparece otra capa: el total crece, pero el porcentaje no baja.
        assert_eq!(step(Some("b"), "Downloading", Some(0), Some(100)), None);
        assert_eq!(step(Some("a"), "Download complete", None, None), None);
        assert_eq!(
            step(Some("b"), "Downloading", Some(60), Some(100)),
            Some(80)
        );
        assert_eq!(step(Some("b"), "Pull complete", None, None), Some(99));
    }

    #[test]
    fn keepalive_lasts_the_timeout_plus_grace() {
        assert_eq!(keepalive(Duration::from_secs(60)), ["sleep", "90"]);
        assert_eq!(keepalive(Duration::from_millis(1_500)), ["sleep", "32"]);
    }

    #[test]
    fn backoff_grows_up_to_its_cap() {
        let mut backoff = Backoff::new();
        let steps: Vec<u128> = (0..6).map(|_| backoff.next().as_millis()).collect();
        assert_eq!(steps, [20, 40, 80, 160, 250, 250]);
    }

    #[test]
    fn split_tag_cases() {
        assert_eq!(split_tag("alpine:3.20"), ("alpine", "3.20"));
        assert_eq!(split_tag("lal-exercise-1"), ("lal-exercise-1", "latest"));
        assert_eq!(
            split_tag("localhost:5000/img"),
            ("localhost:5000/img", "latest")
        );
        assert_eq!(
            split_tag("mcr.microsoft.com/dotnet/sdk:8.0"),
            ("mcr.microsoft.com/dotnet/sdk", "8.0")
        );
    }

    #[test]
    fn connection_errors_map_to_status() {
        let io = |kind| BollardError::IOError {
            err: std::io::Error::from(kind),
        };
        use std::io::ErrorKind;
        assert_eq!(
            connection_status(&BollardError::SocketNotFoundError("/x".into())),
            Some(DockerStatus::NotInstalled)
        );
        assert_eq!(
            connection_status(&io(ErrorKind::PermissionDenied)),
            Some(DockerStatus::PermissionDenied)
        );
        assert_eq!(
            connection_status(&io(ErrorKind::ConnectionRefused)),
            Some(DockerStatus::NotRunning)
        );
        assert_eq!(
            connection_status(&BollardError::DockerResponseServerError {
                status_code: 500,
                message: "x".into()
            }),
            None
        );
    }

    #[tokio::test]
    async fn status_without_socket_is_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        let host = format!("unix://{}", dir.path().join("docker.sock").display());
        assert_eq!(
            DockerRuntime::with_host(&host).status().await,
            DockerStatus::NotInstalled
        );
    }

    #[tokio::test]
    async fn status_with_dead_socket_is_not_running() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("docker.sock");
        drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
        let host = format!("unix://{}", path.display());
        assert_eq!(
            DockerRuntime::with_host(&host).status().await,
            DockerStatus::NotRunning
        );
    }

    #[tokio::test]
    async fn status_with_forbidden_socket_is_permission_denied() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("docker.sock");
        let _listener = std::os::unix::net::UnixListener::bind(&path).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        let host = format!("unix://{}", path.display());
        assert_eq!(
            DockerRuntime::with_host(&host).status().await,
            DockerStatus::PermissionDenied
        );
    }

    #[tokio::test]
    async fn run_rejects_bad_paths_before_contacting_docker() {
        let dir = tempfile::tempdir().unwrap();
        let host = format!("unix://{}", dir.path().join("docker.sock").display());
        let req = RunRequest {
            image: "alpine:3.20".into(),
            workdir: "/work".into(),
            files: vec![file("../fuera", b"x")],
            command: "true".into(),
            timeout: Duration::from_secs(1),
        };
        let result = DockerRuntime::with_host(&host)
            .run(req, &CancellationToken::new())
            .await;
        assert!(matches!(result, Err(RunnerError::Docker(msg)) if msg.contains("ruta no válida")));
    }
}
