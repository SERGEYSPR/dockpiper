use native_docker_desktop::{
    docker::{
        BollardGatewayFactory, DockerGatewayFactory, EndpointEnvironment, EndpointSettings,
        SystemSocketProbe, resolve_endpoint,
    },
    domain::{
        ComposeProjectName, ConnectionGeneration, ConnectionState, ContainerState,
        GatewayErrorKind, ProjectDeletionOverall, ResourceCategoryKind, ResourceFreshness,
        VolumeName, build_volume_removal_plan, project_volumes,
    },
    sync::{InventoryStore, Synchronizer},
};
use std::{process::Command, sync::Arc, time::SystemTime};

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn local_engine_volume_projection_removal_race_and_project_preservation() {
    if std::env::var_os("RUN_DOCKER_VOLUME_REMOVAL_INTEGRATION").is_none() {
        eprintln!(
            "set RUN_DOCKER_VOLUME_REMOVAL_INTEGRATION=1 to create and remove isolated volume fixtures"
        );
        return;
    }

    let suffix = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("system time")
        .as_nanos();
    let prefix = format!("native-docker-desktop-vm-{suffix}");
    let image = format!("{prefix}:test");
    let used = format!("{prefix}-used");
    let unused = format!("{prefix}-unused");
    let raced = format!("{prefix}-raced");
    let compose_volume = format!("{prefix}-compose");
    let used_container = format!("{prefix}-used-container");
    let bind_container = format!("{prefix}-bind-container");
    let race_container = format!("{prefix}-race-container");
    let compose_container = format!("{prefix}-compose-container");
    let compose_project = format!("{prefix}-project");
    let fixture = Fixture {
        image: image.clone(),
        volumes: vec![
            used.clone(),
            unused.clone(),
            raced.clone(),
            compose_volume.clone(),
        ],
        containers: vec![
            used_container.clone(),
            bind_container.clone(),
            race_container.clone(),
            compose_container.clone(),
        ],
    };

    let build_context = tempfile::tempdir().expect("temporary build context");
    std::fs::write(
        build_context.path().join("Dockerfile"),
        "FROM scratch\nLABEL io.github.native-docker-desktop.fixture=volume-management\n",
    )
    .expect("fixture Dockerfile");
    docker(&[
        "build",
        "--quiet",
        "--tag",
        &image,
        build_context.path().to_str().expect("UTF-8 path"),
    ]);
    for volume in [&used, &unused, &raced, &compose_volume] {
        docker(&[
            "volume",
            "create",
            "--label",
            "io.github.native-docker-desktop.fixture=volume-management",
            volume,
        ]);
    }
    docker(&[
        "create",
        "--name",
        &used_container,
        "--label",
        &format!("com.docker.compose.project={prefix}-reader"),
        "--mount",
        &format!("type=volume,src={used},dst=/var/lib/data,readonly"),
        &image,
        "/fixture-command",
    ]);
    let bind_source = tempfile::tempdir().expect("bind source");
    docker(&[
        "create",
        "--name",
        &bind_container,
        "--mount",
        &format!(
            "type=bind,src={},dst=/host-data",
            bind_source.path().to_str().expect("UTF-8 path")
        ),
        &image,
        "/fixture-command",
    ]);

    let endpoint = resolve_endpoint(
        &EndpointSettings::default(),
        &EndpointEnvironment::from_process(),
        &SystemSocketProbe,
    )
    .expect("a supported local endpoint");
    let connected = BollardGatewayFactory::default()
        .connect(&endpoint)
        .await
        .expect("connect to local Docker Engine");
    let volumes = connected
        .gateway
        .list_volumes()
        .await
        .expect("volume inventory");
    let containers = connected
        .gateway
        .list_containers()
        .await
        .expect("container inventory");
    let views = project_volumes(&volumes, &containers);
    let used_view = views
        .iter()
        .find(|volume| volume.summary.name.as_str() == used)
        .expect("used named volume");
    assert_eq!(used_view.attachments.len(), 1);
    assert_eq!(used_view.attachments[0].container_name, used_container);
    assert_eq!(
        used_view.attachments[0].destination.as_deref(),
        Some("/var/lib/data")
    );
    assert!(used_view.attachments[0].read_only);
    assert_eq!(used_view.attachments[0].state, ContainerState::Created);
    assert_eq!(
        used_view.attachments[0].project,
        Some(format!("{prefix}-reader"))
    );
    assert!(!used_view.can_remove(ResourceFreshness::Fresh, ResourceFreshness::Fresh, true));
    assert!(
        views
            .iter()
            .all(|volume| volume.summary.name.as_str() != bind_source.path().to_string_lossy())
    );

    let details = connected
        .gateway
        .inspect_volume(&VolumeName::new(used.clone()).expect("name"))
        .await
        .expect("inspect named volume");
    assert_eq!(details.driver.as_deref(), Some("local"));
    assert_eq!(
        details
            .labels
            .get("io.github.native-docker-desktop.fixture"),
        Some(&"volume-management".to_owned())
    );
    let conflict = connected
        .gateway
        .remove_volume(&VolumeName::new(used.clone()).expect("name"))
        .await
        .expect_err("a stopped attachment must block non-forced removal");
    assert_eq!(conflict.kind, GatewayErrorKind::Conflict);

    let race_plan = build_volume_removal_plan(
        ConnectionGeneration::default(),
        SystemTime::now(),
        &VolumeName::new(raced.clone()).expect("name"),
        &volumes,
        ResourceFreshness::Fresh,
        &containers,
        ResourceFreshness::Fresh,
    )
    .expect("unused volume plan");
    assert!(!race_plan.confirmation_matches(&format!("{raced} ")));
    assert!(race_plan.confirmation_matches(&raced));
    docker(&[
        "create",
        "--name",
        &race_container,
        "--mount",
        &format!("type=volume,src={raced},dst=/raced"),
        &image,
        "/fixture-command",
    ]);
    let conflict = connected
        .gateway
        .remove_volume(&race_plan.volume_name)
        .await
        .expect_err("a post-confirmation attachment must remain authoritative");
    assert_eq!(conflict.kind, GatewayErrorKind::Conflict);

    connected
        .gateway
        .remove_volume(&VolumeName::new(unused.clone()).expect("name"))
        .await
        .expect("remove unused volume without force");
    let remaining = connected
        .gateway
        .list_volumes()
        .await
        .expect("volume readback");
    assert!(remaining.iter().any(|v| v.name == race_plan.volume_name));
    assert!(remaining.iter().all(|v| v.name.as_str() != unused));

    docker(&[
        "create",
        "--name",
        &compose_container,
        "--label",
        &format!("com.docker.compose.project={compose_project}"),
        "--label",
        "com.docker.compose.service=fixture",
        "--mount",
        &format!("type=volume,src={compose_volume},dst=/compose-data"),
        &image,
        "/fixture-command",
    ]);
    let store = InventoryStore::default();
    let sync = Synchronizer::new(
        store.clone(),
        Arc::new(BollardGatewayFactory::default()),
        EndpointEnvironment::from_process(),
        Arc::new(SystemSocketProbe),
    )
    .start(EndpointSettings::default());
    wait_for_inventory(&store).await;
    let plan = sync
        .prepare_project_deletion(ComposeProjectName::new(compose_project).expect("project name"))
        .await
        .expect("project deletion plan");
    let result = sync.delete_project(plan).await;
    assert_eq!(result.overall, ProjectDeletionOverall::Succeeded);
    let after_project = connected
        .gateway
        .list_volumes()
        .await
        .expect("post-project volume inventory");
    assert!(
        after_project
            .iter()
            .any(|volume| volume.name.as_str() == compose_volume)
    );
    sync.shutdown().await;

    docker(&["rm", &used_container]);
    docker(&["rm", &bind_container]);
    docker(&["rm", &race_container]);
    for volume in [&used, &raced, &compose_volume] {
        docker(&["volume", "rm", volume]);
    }
    docker(&["image", "rm", &image]);
    std::mem::forget(fixture);
}

async fn wait_for_inventory(store: &InventoryStore) {
    let mut updates = store.subscribe();
    tokio::time::timeout(std::time::Duration::from_secs(20), async {
        loop {
            let view = store.current();
            if matches!(view.connection, ConnectionState::Connected(_))
                && view
                    .snapshot
                    .category_is_fresh(ResourceCategoryKind::Containers)
                && view
                    .snapshot
                    .category_is_fresh(ResourceCategoryKind::Volumes)
            {
                break;
            }
            updates.changed().await.expect("inventory channel open");
        }
    })
    .await
    .expect("current Docker inventory");
}

fn docker(arguments: &[&str]) {
    let output = Command::new("docker")
        .args(arguments)
        .output()
        .expect("run Docker CLI for isolated test fixture");
    assert!(
        output.status.success(),
        "docker {} failed: {}",
        arguments.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
}

struct Fixture {
    image: String,
    volumes: Vec<String>,
    containers: Vec<String>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        for container in &self.containers {
            let _ = Command::new("docker")
                .args(["rm", "--force", container])
                .output();
        }
        for volume in &self.volumes {
            let _ = Command::new("docker")
                .args(["volume", "rm", "--force", volume])
                .output();
        }
        let _ = Command::new("docker")
            .args(["image", "rm", "--force", &self.image])
            .output();
    }
}

#[tokio::test]
async fn local_engine_volume_creation_is_unique_and_verified() {
    use native_docker_desktop::domain::NewVolume;

    if std::env::var_os("RUN_DOCKER_VOLUME_CREATE_INTEGRATION").is_none() {
        return;
    }
    let store = InventoryStore::default();
    let sync = Synchronizer::new(
        store.clone(),
        Arc::new(BollardGatewayFactory::default()),
        EndpointEnvironment::from_process(),
        Arc::new(SystemSocketProbe),
    )
    .start(EndpointSettings::default());
    wait_for_inventory(&store).await;
    let generation = store.current().snapshot.generation;
    let session = sync.for_generation(generation);
    let name = format!("wr049-{:032x}", random_nonce());
    let request = NewVolume::parse(&name).unwrap();
    let stale = sync.for_generation(ConnectionGeneration(generation.0 + 1));
    assert!(stale.create_volume(request.clone()).await.is_err());
    let created = session.create_volume(request.clone()).await.unwrap();
    let (a, b) = tokio::join!(
        session.create_volume(request.clone()),
        session.create_volume(request.clone())
    );
    let details = session
        .inspect_volume(request.name().clone())
        .await
        .unwrap();
    let key = "io.github.native-docker-desktop.creation-id";
    assert_eq!(details.labels.get(key), created.labels.get(key));
    assert_eq!(details.labels[key].len(), 32);
    assert_eq!(details.labels.len(), 1);
    docker(&["volume", "rm", &name]);
    for result in [a, b] {
        assert_eq!(result.unwrap_err().kind, GatewayErrorKind::Conflict);
    }
    assert_eq!(&created.name, request.name());
    assert_eq!(details.driver.as_deref(), Some("local"));
    assert!(details.options.is_empty());

    // Independent clients can both pass the inspect preflight. Only the
    // request whose label was stored may claim the volume.
    let endpoint = resolve_endpoint(
        &EndpointSettings::default(),
        &EndpointEnvironment::from_process(),
        &SystemSocketProbe,
    )
    .unwrap();
    let client = BollardGatewayFactory::default()
        .connect(&endpoint)
        .await
        .unwrap()
        .gateway;
    let (a, b) = tokio::join!(
        client.create_volume(&request),
        client.create_volume(&request)
    );
    let winner = a.as_ref().or(b.as_ref()).unwrap();
    let details = client.inspect_volume(request.name()).await.unwrap();
    assert_eq!(winner.labels, details.labels);
    assert_ne!(winner.labels[key], created.labels[key]);
    docker(&["volume", "rm", &name]);
    assert_ne!(a.is_ok(), b.is_ok());
    assert_eq!(
        a.err().or(b.err()).unwrap().kind,
        GatewayErrorKind::Conflict
    );
    sync.shutdown().await;
}

fn random_nonce() -> u128 {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).unwrap();
    u128::from_be_bytes(bytes)
}
