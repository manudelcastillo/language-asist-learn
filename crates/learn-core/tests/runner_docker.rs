//! Tests contra el Docker real del equipo. Se ejecutan a mano:
//! `cargo test -p learn-core --test runner_docker -- --ignored --test-threads=1`
//!
//! Solo usan `alpine:3.20`, etiquetan todo con `lal=1` y no dejan nada atrás.
//! Varios comprueban que no queda ningún contenedor `lal=1`, así que no
//! deben ejecutarse en paralelo.

use bollard::Docker;
use bollard::models::{ContainerConfig, ContainerCreateBody, HostConfig};
use bollard::query_parameters::{
    CommitContainerOptionsBuilder, CreateContainerOptionsBuilder, ListContainersOptionsBuilder,
    ListImagesOptionsBuilder, RemoveContainerOptionsBuilder, RemoveImageOptions,
    RemoveImageOptionsBuilder,
};
use learn_core::runner::{
    BuildEnv, ContainerRuntime, DockerRuntime, DockerStatus, MAX_OUTPUT_BYTES, PullProgress,
    RunFile, RunOutput, RunRequest, RunnerError,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

const ALPINE: &str = "alpine:3.20";

fn runtime() -> DockerRuntime {
    DockerRuntime::connect()
}

fn docker() -> Docker {
    Docker::connect_with_defaults().expect("conexión con Docker")
}

async fn ensure_alpine(rt: &DockerRuntime) {
    rt.ensure_image(ALPINE, &CancellationToken::new(), &|_| {})
        .await
        .expect("alpine:3.20 disponible");
}

fn request(command: &str, timeout_secs: u64) -> RunRequest {
    RunRequest {
        image: ALPINE.into(),
        workdir: "/work".into(),
        files: Vec::new(),
        command: command.into(),
        timeout: Duration::from_secs(timeout_secs),
    }
}

async fn run(rt: &DockerRuntime, req: RunRequest) -> RunOutput {
    rt.run(req, &CancellationToken::new())
        .await
        .expect("ejecución")
}

async fn lal_containers() -> Vec<String> {
    let filters = HashMap::from([("label".to_string(), vec!["lal=1".to_string()])]);
    let options = ListContainersOptionsBuilder::default()
        .all(true)
        .filters(&filters)
        .build();
    docker()
        .list_containers(Some(options))
        .await
        .unwrap()
        .into_iter()
        .filter_map(|c| c.id)
        .collect()
}

async fn assert_no_lal_containers() {
    assert_eq!(lal_containers().await, Vec::<String>::new());
}

fn unique_tag() -> String {
    format!("lal-exercise-test-{}", uuid::Uuid::new_v4().simple())
}

/// Quita la imagen de prueba aunque el test haya fallado a medias.
async fn drop_test_image(tag: &str) {
    let options = RemoveImageOptionsBuilder::default().force(true).build();
    let _ = docker().remove_image(tag, Some(options), None).await;
}

#[tokio::test]
#[ignore]
async fn status_is_ready() {
    match runtime().status().await {
        DockerStatus::Ready { version } => assert!(!version.is_empty()),
        other => panic!("Docker no está listo: {other:?}"),
    }
}

#[tokio::test]
#[ignore]
async fn ensure_image_pulls_alpine() {
    let rt = runtime();
    let seen = Arc::new(Mutex::new(Vec::<PullProgress>::new()));
    let sink = seen.clone();
    rt.ensure_image(ALPINE, &CancellationToken::new(), &move |p| {
        sink.lock().unwrap().push(p)
    })
    .await
    .unwrap();
    docker()
        .inspect_image(ALPINE)
        .await
        .expect("imagen presente");
    let percents: Vec<u8> = seen
        .lock()
        .unwrap()
        .iter()
        .filter_map(|p| p.percent)
        .collect();
    assert!(percents.windows(2).all(|w| w[0] <= w[1]), "{percents:?}");
    assert!(percents.iter().all(|p| *p <= 100));
    // Ya presente: vuelve sin descargar nada.
    rt.ensure_image(ALPINE, &CancellationToken::new(), &|_| {})
        .await
        .unwrap();
}

#[tokio::test]
#[ignore]
async fn run_echo_captures_output_and_exit_code() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let out = run(&rt, request("echo hola; echo error >&2; pwd", 30)).await;
    assert_eq!(out.exit_code, Some(0));
    assert!(!out.timed_out);
    assert_eq!(out.output, "hola\nerror\n/work\n");
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn run_sees_uploaded_files() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let mut req = request("cat src/main.txt && cat raiz.txt && ls -ld src", 30);
    req.files = vec![
        RunFile {
            path: "src/main.txt".into(),
            bytes: b"dentro\n".to_vec(),
        },
        RunFile {
            path: "raiz.txt".into(),
            bytes: "ñandú\n".as_bytes().to_vec(),
        },
    ];
    let out = run(&rt, req).await;
    assert_eq!(out.exit_code, Some(0), "{}", out.output);
    assert!(
        out.output.starts_with("dentro\nñandú\ndr"),
        "{}",
        out.output
    );
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn run_rejects_unsafe_paths() {
    let rt = runtime();
    for path in ["../fuera.txt", "/etc/passwd", "a/../../b"] {
        let mut req = request("true", 30);
        req.files = vec![RunFile {
            path: path.into(),
            bytes: b"x".to_vec(),
        }];
        match rt.run(req, &CancellationToken::new()).await {
            Err(RunnerError::Docker(msg)) => assert!(msg.contains("ruta no válida"), "{msg}"),
            other => panic!("{path}: {other:?}"),
        }
    }
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn run_nonzero_exit_code() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let out = run(&rt, request("echo adios; exit 7", 30)).await;
    assert_eq!(out.exit_code, Some(7));
    assert_eq!(out.output, "adios\n");
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn run_missing_image_is_image_not_found() {
    let rt = runtime();
    let mut req = request("true", 30);
    req.image = "lal-exercise-no-existe-nunca".into();
    match rt.run(req, &CancellationToken::new()).await {
        Err(RunnerError::ImageNotFound(image)) => {
            assert_eq!(image, "lal-exercise-no-existe-nunca")
        }
        other => panic!("{other:?}"),
    }
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn run_has_no_network() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let out = run(&rt, request("wget -T 3 -q -O- http://1.1.1.1", 30)).await;
    assert!(!out.timed_out);
    assert_ne!(out.exit_code, Some(0), "{}", out.output);
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn run_drops_all_capabilities() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let out = run(
        &rt,
        request("grep -E 'CapEff|NoNewPrivs' /proc/self/status", 30),
    )
    .await;
    assert_eq!(out.output, "CapEff:\t0000000000000000\nNoNewPrivs:\t1\n");
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn run_has_resource_limits() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let command = "cd /sys/fs/cgroup && cat memory.max memory.swap.max pids.max cpu.max";
    let out = run(&rt, request(command, 30)).await;
    assert_eq!(out.output, "2147483648\n0\n512\n200000 100000\n");
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn run_times_out_and_container_is_gone() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let started = Instant::now();
    let out = run(&rt, request("echo empieza; sleep 30", 2)).await;
    assert!(out.timed_out);
    assert_eq!(out.exit_code, None);
    assert_eq!(out.output, "empieza\n");
    assert!(started.elapsed() < Duration::from_secs(15));
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn memory_hog_is_killed() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    // Duplica una cadena hasta pasar de 2 GB.
    let out = run(&rt, request("x=a; while :; do x=\"$x$x\"; done", 120)).await;
    assert!(!out.timed_out, "{}", out.output);
    assert_ne!(out.exit_code, Some(0), "{}", out.output);
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn command_that_closes_its_output_still_reports_exit_code() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let started = Instant::now();
    // Cierra su salida y sigue trabajando más de lo que el antiguo sondeo
    // (unos 2 s) esperaba.
    let out = run(
        &rt,
        request("echo antes; exec >&- 2>&-; sleep 4; exit 3", 30),
    )
    .await;
    assert_eq!(out.exit_code, Some(3), "{}", out.output);
    assert!(!out.timed_out);
    assert_eq!(out.output, "antes\n");
    assert!(started.elapsed() >= Duration::from_secs(4));
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn background_child_holding_output_does_not_time_out() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    // `servidor & tests`: el shell termina, el hijo mantiene la salida
    // abierta. No se espera al hijo: Docker 29 corta la salida 2 s después
    // de que salga el shell (y hasta entonces no responde al sondeo), así
    // que se pide terminar muy por debajo del tiempo de 20 s.
    let out = run(&rt, request("sleep 60 & echo hecho; exit 5", 20)).await;
    assert!(!out.timed_out, "{}", out.output);
    assert_eq!(out.exit_code, Some(5));
    assert_eq!(out.output, "hecho\n");
    assert!(out.duration_ms < 5_000, "{} ms", out.duration_ms);
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn keepalive_is_bounded_by_the_timeout() {
    let rt = Arc::new(runtime());
    ensure_alpine(&rt).await;
    let task = {
        let rt = rt.clone();
        tokio::spawn(async move { run(&rt, request("sleep 4", 7)).await })
    };
    let container = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if let Some(id) = lal_containers().await.into_iter().next() {
                return id;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("el contenedor no apareció");
    let config = docker()
        .inspect_container(&container, None)
        .await
        .unwrap()
        .config
        .unwrap();
    let mut command = config.entrypoint.unwrap_or_default();
    command.extend(config.cmd.unwrap_or_default());
    // El tiempo de la ejecución más 30 s de gracia.
    assert_eq!(command, ["sleep", "37"]);
    assert_eq!(task.await.unwrap().exit_code, Some(0));
    assert_no_lal_containers().await;
}

/// Las imágenes sin etiqueta, por id.
async fn dangling_images() -> Vec<String> {
    let filters = HashMap::from([("dangling".to_string(), vec!["true".to_string()])]);
    let options = ListImagesOptionsBuilder::default()
        .all(true)
        .filters(&filters)
        .build();
    docker()
        .list_images(Some(options))
        .await
        .unwrap()
        .into_iter()
        .map(|i| i.id)
        .collect()
}

#[tokio::test]
#[ignore]
async fn sweep_removes_dangling_app_images_only() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let docker = docker();
    let tag = unique_tag();
    let cancel = CancellationToken::new();
    rt.build_env(build_request(&tag, "echo uno > /opt/marca"), &cancel)
        .await
        .unwrap();
    let old_id = docker.inspect_image(&tag).await.unwrap().id.unwrap();
    // Un contenedor que la usa impide quitar la imagen anterior al rehacerla:
    // queda sin etiqueta.
    let body = ContainerCreateBody {
        image: Some(old_id.clone()),
        cmd: Some(vec!["true".into()]),
        labels: Some(HashMap::from([("lal".into(), "1".into())])),
        ..Default::default()
    };
    let name = format!("lal-test-sweep-{}", uuid::Uuid::new_v4().simple());
    let options = CreateContainerOptionsBuilder::default().name(&name).build();
    docker.create_container(Some(options), body).await.unwrap();
    rt.build_env(build_request(&tag, "echo dos > /opt/marca"), &cancel)
        .await
        .unwrap();
    let new_id = docker.inspect_image(&tag).await.unwrap().id.unwrap();
    assert_ne!(new_id, old_id);
    assert!(dangling_images().await.contains(&old_id));

    // Una imagen sin etiqueta que no es de la app no se toca.
    let foreign = ContainerCreateBody {
        image: Some(ALPINE.into()),
        cmd: Some(vec!["true".into()]),
        ..Default::default()
    };
    let foreign_name = format!("lal-test-ajeno-{}", uuid::Uuid::new_v4().simple());
    let options = CreateContainerOptionsBuilder::default()
        .name(&foreign_name)
        .build();
    docker
        .create_container(Some(options), foreign)
        .await
        .unwrap();
    let commit = CommitContainerOptionsBuilder::default()
        .container(&foreign_name)
        .build();
    let foreign_image = docker
        .commit_container(commit, ContainerConfig::default())
        .await
        .unwrap()
        .id;
    let _ = docker
        .remove_container(
            &foreign_name,
            Some(RemoveContainerOptionsBuilder::default().force(true).build()),
        )
        .await;

    assert_eq!(rt.sweep().await.unwrap(), 1);
    let dangling = dangling_images().await;
    assert!(!dangling.contains(&old_id), "{dangling:?}");
    assert!(dangling.contains(&foreign_image), "{dangling:?}");
    // La imagen con etiqueta sigue.
    assert_eq!(
        docker.inspect_image(&tag).await.unwrap().id.unwrap(),
        new_id
    );

    let _ = docker
        .remove_image(&foreign_image, None::<RemoveImageOptions>, None)
        .await;
    rt.remove_image(&tag).await.unwrap();
    drop_test_image(&tag).await;
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn failed_rebuild_keeps_the_previous_image() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let tag = unique_tag();
    let cancel = CancellationToken::new();
    rt.build_env(build_request(&tag, "echo buena > /opt/marca"), &cancel)
        .await
        .unwrap();
    let id = docker().inspect_image(&tag).await.unwrap().id;
    let out = rt
        .build_env(build_request(&tag, "echo rota; exit 4"), &cancel)
        .await
        .unwrap();
    assert_eq!(out.exit_code, Some(4));
    assert_eq!(docker().inspect_image(&tag).await.unwrap().id, id);
    let mut req = request("cat /opt/marca", 30);
    req.image = tag.clone();
    assert_eq!(run(&rt, req).await.output, "buena\n");
    rt.remove_image(&tag).await.unwrap();
    drop_test_image(&tag).await;
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn fork_bomb_is_contained() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let started = Instant::now();
    let out = run(&rt, request("f() { f | f & }; f; sleep 60", 10)).await;
    assert_ne!(out.exit_code, Some(0));
    assert!(
        started.elapsed() < Duration::from_secs(30),
        "{:?}",
        started.elapsed()
    );
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn cancel_removes_container() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(1500)).await;
        trigger.cancel();
    });
    let started = Instant::now();
    let result = rt.run(request("sleep 30", 60), &cancel).await;
    assert!(matches!(result, Err(RunnerError::Cancelled)), "{result:?}");
    assert!(started.elapsed() < Duration::from_secs(15));
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn dropped_run_removes_container() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let dropped = tokio::time::timeout(
        Duration::from_millis(1500),
        rt.run(request("sleep 30", 60), &CancellationToken::new()),
    )
    .await;
    assert!(dropped.is_err(), "la ejecución debía seguir en marcha");
    // La eliminación va en una tarea aparte: se le da un momento.
    for _ in 0..50 {
        if lal_containers().await.is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn sweep_removes_leftovers() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let docker = docker();
    let mut ids = Vec::new();
    for start in [false, true] {
        let body = ContainerCreateBody {
            image: Some(ALPINE.into()),
            cmd: Some(vec!["sleep".into(), "300".into()]),
            labels: Some(HashMap::from([("lal".into(), "1".into())])),
            host_config: Some(HostConfig {
                network_mode: Some("none".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let name = format!("lal-test-sweep-{}", uuid::Uuid::new_v4().simple());
        let options = CreateContainerOptionsBuilder::default().name(&name).build();
        let id = docker
            .create_container(Some(options), body)
            .await
            .unwrap()
            .id;
        if start {
            docker.start_container(&id, None).await.unwrap();
        }
        ids.push(id);
    }
    assert_eq!(lal_containers().await.len(), 2);
    assert_eq!(rt.sweep().await.unwrap(), 2);
    assert_no_lal_containers().await;
    assert_eq!(rt.sweep().await.unwrap(), 0);
}

fn build_request(tag: &str, install: &str) -> BuildEnv {
    BuildEnv {
        base_image: ALPINE.into(),
        tag: tag.into(),
        workdir: "/work".into(),
        files: vec![RunFile {
            path: "deps.txt".into(),
            bytes: b"dep\n".to_vec(),
        }],
        install_command: Some(install.into()),
        timeout: Duration::from_secs(120),
    }
}

#[tokio::test]
#[ignore]
async fn build_env_commits_image_and_run_uses_it() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let tag = unique_tag();
    let cancel = CancellationToken::new();
    let out = rt
        .build_env(
            build_request(&tag, "cat deps.txt; echo hecho > /opt/marca"),
            &cancel,
        )
        .await
        .unwrap();
    assert_eq!(out.exit_code, Some(0), "{}", out.output);
    assert_eq!(out.output, "dep\n");

    let inspect = docker().inspect_image(&tag).await.unwrap();
    let config = inspect.config.unwrap();
    assert_eq!(
        config
            .labels
            .unwrap_or_default()
            .get("lal")
            .map(String::as_str),
        Some("1")
    );
    assert_eq!(config.cmd, Some(vec!["/bin/sh".to_string()]));

    // Los ficheros subidos para instalar no quedan en la imagen: si no, un
    // fichero renombrado o una prueba oculta seguirían en cada ejecución.
    let mut req = request("cat /opt/marca; ls -A", 30);
    req.image = tag.clone();
    let ran = run(&rt, req).await;
    assert_eq!(ran.output, "hecho\n");
    assert_eq!(ran.exit_code, Some(0));

    let images = rt.env_images().await.unwrap();
    let image = images
        .iter()
        .find(|i| i.tag == tag)
        .expect("imagen listada");
    assert!(image.size_bytes > 0);
    // Lo propio es la capa de la instalación, no la base de alpine.
    assert!(image.own_bytes > 0, "{image:?}");
    assert!(image.own_bytes < image.size_bytes, "{image:?}");
    assert!(image.own_bytes < 1024 * 1024, "{image:?}");

    // Rehacerla sustituye la anterior sin dejarla colgando.
    let old_id = inspect.id.unwrap();
    rt.build_env(build_request(&tag, "echo otra > /opt/marca"), &cancel)
        .await
        .unwrap();
    assert!(docker().inspect_image(&old_id).await.is_err());

    rt.remove_image(&tag).await.unwrap();
    assert!(docker().inspect_image(&tag).await.is_err());
    assert!(!rt.env_images().await.unwrap().iter().any(|i| i.tag == tag));
    // Quitarla otra vez no es un error.
    rt.remove_image(&tag).await.unwrap();
    drop_test_image(&tag).await;
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn remove_image_refuses_images_without_label() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    assert!(matches!(
        rt.remove_image(ALPINE).await,
        Err(RunnerError::Docker(_))
    ));
    docker().inspect_image(ALPINE).await.expect("sigue ahí");
}

#[tokio::test]
#[ignore]
async fn build_env_failed_install_creates_no_image() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let tag = unique_tag();
    let out = rt
        .build_env(
            build_request(&tag, "echo roto; exit 3"),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(out.exit_code, Some(3));
    assert_eq!(out.output, "roto\n");
    assert!(docker().inspect_image(&tag).await.is_err());
    drop_test_image(&tag).await;
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn build_env_has_network() {
    use std::net::{TcpStream, ToSocketAddrs};
    let reachable = ("example.com", 80)
        .to_socket_addrs()
        .ok()
        .and_then(|mut addrs| addrs.next())
        .is_some_and(|addr| TcpStream::connect_timeout(&addr, Duration::from_secs(3)).is_ok());
    if !reachable {
        eprintln!("sin red en el equipo: se salta build_env_has_network");
        return;
    }
    let rt = runtime();
    ensure_alpine(&rt).await;
    let tag = unique_tag();
    let out = rt
        .build_env(
            build_request(&tag, "wget -q -O- http://example.com > /dev/null"),
            &CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(out.exit_code, Some(0), "{}", out.output);
    rt.remove_image(&tag).await.unwrap();
    drop_test_image(&tag).await;
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn output_is_capped_to_last_200kb() {
    let rt = runtime();
    ensure_alpine(&rt).await;
    let command = "i=0; while [ $i -lt 40000 ]; do \
                   echo \"linea $i ..............................\"; i=$((i+1)); done; echo FIN";
    let out = run(&rt, request(command, 60)).await;
    assert_eq!(out.exit_code, Some(0));
    assert!(
        out.output.len() <= MAX_OUTPUT_BYTES + 200,
        "{}",
        out.output.len()
    );
    assert!(out.output.len() > MAX_OUTPUT_BYTES - 100);
    assert!(
        out.output
            .ends_with("linea 39999 ..............................\nFIN\n")
    );
    assert!(!out.output.contains("linea 0 "));
    let first_line = out.output.lines().next().unwrap();
    assert!(first_line.contains("se descartó"), "{first_line}");
    assert_no_lal_containers().await;
}

#[tokio::test]
#[ignore]
async fn pulling_a_missing_tag_is_image_not_found() {
    let rt = runtime();
    let image = "alpine:this-tag-does-not-exist-123";
    let result = rt
        .ensure_image(image, &CancellationToken::new(), &|_| {})
        .await;
    assert!(
        matches!(&result, Err(RunnerError::ImageNotFound(i)) if i == image),
        "{result:?}"
    );
}
