use native_docker_desktop::{
    docker::{BollardGatewayFactory, EndpointEnvironment, EndpointSettings, SystemSocketProbe},
    domain::{
        ActionKind, ActionOutcome, ActionRequest, BatchOverall, ContainerId, ContainerState,
        ContainerTarget, ResourceCategoryKind,
    },
    sync::{InventoryStore, Synchronizer},
};
use std::{process::Command, sync::Arc, time::Duration};

struct Fixtures(Vec<ContainerTarget>);

impl Drop for Fixtures {
    fn drop(&mut self) {
        for target in &self.0 {
            let _ = Command::new("docker")
                .args(["rm", "-f", target.container_id.as_str()])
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
async fn restart_refreshes_after_stopped_and_missing_targets() {
    // Opt in with an existing local image that stays running without arguments.
    let Ok(image) = std::env::var("RUN_DOCKER_RESTART_IMAGE") else {
        return;
    };
    let prefix = format!("wr-restart-{}", std::process::id());
    let mut fixtures = Fixtures(Vec::new());
    for name in ["active", "stopped", "removed"] {
        let display_name = format!("{prefix}-{name}");
        let id = docker(&[
            "run",
            "--pull=never",
            "--network=none",
            "-d",
            "--name",
            &display_name,
            "--label",
            &format!("com.docker.compose.project={prefix}"),
            &image,
        ]);
        fixtures.0.push(ContainerTarget {
            container_id: ContainerId::new(id).unwrap(),
            display_name,
        });
    }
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
                .category_is_fresh(ResourceCategoryKind::Containers)
        }),
    )
    .await
    .unwrap()
    .unwrap()
    .snapshot
    .clone();
    let request = ActionRequest::new(ActionKind::Restart, fixtures.0.clone());
    let active = fixtures.0[0].container_id.as_str();
    let stopped = fixtures.0[1].container_id.as_str();
    let started = || docker(&["inspect", "-f", "{{.State.StartedAt}}", active]);
    let before = started();
    docker(&["stop", "-t", "1", stopped]);
    docker(&["rm", "-f", fixtures.0[2].container_id.as_str()]);
    let result = sync
        .for_generation(snapshot.generation)
        .perform(request)
        .await;
    assert_eq!(
        result.overall,
        BatchOverall::CompletedWithErrors,
        "{result:?}"
    );
    assert_eq!(result.targets.len(), 3);
    for (index, target) in result.targets.iter().enumerate() {
        assert_eq!(target.container_id, fixtures.0[index].container_id);
        assert_eq!(
            target.outcome,
            if index == 0 {
                ActionOutcome::Succeeded
            } else {
                ActionOutcome::Failed
            },
            "{target:?}"
        );
    }
    assert_ne!(before, started());
    let refreshed = store.current().snapshot;
    assert!(refreshed.containers.refreshed_at > snapshot.containers.refreshed_at);
    let state = |index: usize| {
        refreshed
            .containers
            .values
            .iter()
            .find(|c| c.id == fixtures.0[index].container_id)
            .map(|c| &c.state)
    };
    assert_eq!(state(0), Some(&ContainerState::Running));
    assert_eq!(state(1), Some(&ContainerState::Exited));
    assert_eq!(state(2), None);
    sync.shutdown().await;
}
