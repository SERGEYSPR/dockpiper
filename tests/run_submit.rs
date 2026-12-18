use native_docker_desktop::{
    docker::{BollardGatewayFactory, EndpointEnvironment, EndpointSettings, SystemSocketProbe},
    domain::{
        ContainerId, ContainerState, ResourceCategoryKind,
        run::{MountDraft, MountKind, RunDraft, RunNetwork, RunOutcome, RunRequest},
    },
    sync::{InventoryStore, Synchronizer},
};
use std::{process::Command, sync::Arc, time::Duration};

#[derive(Default)]
struct Fixtures(Vec<ContainerId>);

impl Drop for Fixtures {
    fn drop(&mut self) {
        for id in &self.0 {
            let _ = Command::new("docker")
                .args(["rm", "-f", id.as_str()])
                .output();
        }
    }
}

fn docker(args: &[&str]) -> String {
    let output = Command::new("docker").args(args).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

#[tokio::test]
#[allow(clippy::too_many_lines)]
async fn run_once_then_recover_the_created_id() {
    // Requires a disposable local Engine and an image with a long-running /fixture entrypoint.
    let Ok(image) = std::env::var("RUN_DOCKER_RUN_IMAGE") else {
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    let mut fixtures = Fixtures::default();
    let prefix = format!("wr-run-{}", std::process::id());
    let store = InventoryStore::default();
    let sync = Synchronizer::new(
        store.clone(),
        Arc::new(BollardGatewayFactory::default()),
        EndpointEnvironment::from_process(),
        Arc::new(SystemSocketProbe),
    )
    .start(EndpointSettings::default());
    let snapshot = tokio::time::timeout(
        Duration::from_secs(20),
        store.subscribe().wait_for(|view| {
            view.snapshot
                .category_is_fresh(ResourceCategoryKind::Images)
        }),
    )
    .await
    .unwrap()
    .unwrap()
    .snapshot
    .clone();
    let sync = sync.for_generation(snapshot.generation);
    let mut draft = RunDraft {
        image_id: Some(
            snapshot
                .images
                .values
                .iter()
                .find(|im| im.repository_tags.contains(&image))
                .unwrap()
                .id
                .clone(),
        ),
        name: prefix.clone(),
        generation: snapshot.generation,
        environment: vec![("TEST".into(), "unexpanded=$HOME".into())],
        command: vec!["literal $TEST".into()],
        working_dir: "/".into(),
        network: RunNetwork::None,
        ..Default::default()
    };
    let run = draft.validate(&snapshot).unwrap();
    let (a, b) = tokio::join!(
        sync.run_container(RunRequest::Create(Box::new(run.clone()))),
        sync.run_container(RunRequest::Create(Box::new(run))),
    );
    let (RunOutcome::Started(id), RunOutcome::CreateFailed(error)) = (a, b) else {
        panic!("Expected one start and one name conflict");
    };
    fixtures.0.push(id.clone());
    assert!(error.safe_message.contains("name"));
    let state = |id: &ContainerId| {
        store
            .current()
            .snapshot
            .containers
            .values
            .iter()
            .find(|c| &c.id == id)
            .unwrap()
            .state
            .clone()
    };
    assert_eq!(state(&id), ContainerState::Running);
    let config = docker(&["inspect", "-f", "{{json .Config}}", id.as_str()]);
    assert!(config.contains("TEST=unexpanded=$HOME"));
    assert!(config.contains("literal $TEST"));

    // Force the runtime to reject a nonexecutable file, then repair only the bind source.
    let path = folder.path().join("fixture");
    let source = path.to_str().unwrap();
    std::fs::write(&path, "").unwrap();
    draft.name = format!("{prefix}-retry");
    draft.read_only_root = true;
    draft.mounts.push(MountDraft {
        kind: MountKind::Bind,
        source: source.to_owned(),
        target: "/fixture".into(),
        read_only: true,
    });
    let request = draft.validate(&snapshot).unwrap();
    let result = sync
        .run_container(RunRequest::Create(Box::new(request)))
        .await;
    let RunOutcome::StartFailed { id: created, error } = result else {
        panic!("Expected creation followed by failed start: {result:?}");
    };
    fixtures.0.push(created.clone());
    assert!(!format!("{error:?}").contains(source));
    assert_ne!(state(&created), ContainerState::Running);
    std::fs::remove_file(&path).unwrap();
    docker(&["cp", &format!("{id}:/fixture"), source]);
    let result = sync
        .run_container(RunRequest::RetryStart(created.clone()))
        .await;
    assert!(
        matches!(result, RunOutcome::Started(ref id) if *id == created),
        "{result:?}"
    );
    assert_eq!(state(&created), ContainerState::Running);
    assert_eq!(
        docker(&["ps", "-aq", "--filter", &format!("name=^/{prefix}")])
            .lines()
            .count(),
        2
    );
    sync.shutdown().await;
}
