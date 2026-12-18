use native_docker_desktop::{
    docker::{BollardGatewayFactory, EndpointEnvironment, EndpointSettings, SystemSocketProbe},
    domain::{GatewayErrorKind, NewNetwork, ResourceCategoryKind},
    sync::{InventoryStore, Synchronizer},
};
use std::{process::Command, sync::Arc, time::Duration};

/// Opt in only on a disposable Engine with an unused 10.51.12.0/24.
#[tokio::test]
async fn isolated_network_creation() {
    if std::env::var("RUN_DOCKER_NETWORK_CREATE_INTEGRATION").as_deref() != Ok("1") {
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
    let generation = tokio::time::timeout(
        Duration::from_secs(10),
        store.subscribe().wait_for(|view| {
            view.snapshot
                .category_is_fresh(ResourceCategoryKind::Networks)
        }),
    )
    .await
    .unwrap()
    .unwrap()
    .snapshot
    .generation;
    let before = store.current().snapshot.networks.values;
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).unwrap();
    let name = format!("wr051-{:032x}", u128::from_be_bytes(nonce));
    let request = NewNetwork::parse(
        &name,
        "10.51.12.0/24",
        "10.51.12.128/25",
        "10.51.12.1",
        true,
    )
    .unwrap();
    assert!(
        sync.for_generation(generation.next())
            .create_network(request.clone())
            .await
            .is_err()
    );
    let session = sync.for_generation(generation);
    let id = session.create_network(request.clone()).await.unwrap();
    let duplicate = session.create_network(request.clone()).await;
    let overlap =
        NewNetwork::parse(&format!("{name}-other"), "10.51.12.128/25", "", "", false).unwrap();
    let conflict = session.create_network(overlap).await;
    let after = store.current().snapshot.networks.values;
    let details = session
        .inspect_network(generation, id.clone())
        .await
        .unwrap();
    assert_eq!(details.id, id);
    assert_eq!(details.name, name);
    assert!(before.iter().all(|n| n.id != id));
    assert!(
        Command::new("docker")
            .args(["network", "rm", id.as_str()])
            .status()
            .unwrap()
            .success()
    );
    sync.shutdown().await;
    assert_eq!(after.len(), before.len() + 1);
    assert!(after.iter().any(|n| n.id == id));
    assert_eq!(duplicate.unwrap_err().kind, GatewayErrorKind::Conflict);
    assert_eq!(conflict.unwrap_err().kind, GatewayErrorKind::Conflict);
    assert!(details.labels.is_empty());
    assert!(details.endpoints.unwrap().is_empty());
    assert_eq!(details.internal, Some(true));
    assert_eq!(details.driver.as_deref(), Some("bridge"));
    assert_eq!(
        details.ranges.as_slice(),
        std::slice::from_ref(request.range().unwrap())
    );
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

#[derive(Default)]
struct LinkFixture {
    networks: Vec<String>,
    containers: Vec<String>,
}

impl Drop for LinkFixture {
    fn drop(&mut self) {
        for id in &self.containers {
            let _ = Command::new("docker").args(["rm", "-f", id]).status();
        }
        for id in &self.networks {
            let _ = Command::new("docker").args(["network", "rm", id]).status();
        }
    }
}

/// Disposable Engine only, with wr-fixture:local and unused 10.52.0.0/30.
#[tokio::test]
async fn isolated_network_links() {
    use native_docker_desktop::domain::{NetworkId, NetworkLink};
    if std::env::var("RUN_DOCKER_NETWORK_LINK_INTEGRATION").as_deref() != Ok("1") {
        return;
    }
    let fixture = link_fixture();
    let id = &fixture.containers[0];
    let [target, full] = fixture.networks.as_slice() else {
        unreachable!()
    };
    let peer = || {
        docker(&[
            "inspect",
            "--format",
            "{{json .NetworkSettings.Networks}}",
            &fixture.containers[1],
        ])
    };
    let before = peer();
    let bridge = || {
        docker(&[
            "inspect",
            "--format",
            "{{.NetworkSettings.Networks.bridge.EndpointID}}",
            id,
        ])
    };
    let original = bridge();
    let store = InventoryStore::default();
    let sync = Synchronizer::new(
        store.clone(),
        Arc::new(BollardGatewayFactory::default()),
        EndpointEnvironment::from_process(),
        Arc::new(SystemSocketProbe),
    )
    .start(EndpointSettings::default());
    let generation = tokio::time::timeout(
        Duration::from_secs(10),
        store.subscribe().wait_for(|view| {
            view.snapshot
                .category_is_fresh(ResourceCategoryKind::Networks)
                && view
                    .snapshot
                    .category_is_fresh(ResourceCategoryKind::Containers)
        }),
    )
    .await
    .unwrap()
    .unwrap()
    .snapshot
    .generation;
    let session = sync.for_generation(generation);
    let review = async |net: &str| {
        let n = session
            .inspect_network(generation, NetworkId::new(net).unwrap())
            .await
            .unwrap();
        let snapshot = store.current().snapshot;
        let container = snapshot
            .containers
            .values
            .iter()
            .find(|c| c.id.as_str() == id)
            .unwrap();
        NetworkLink::review(&n, container).unwrap()
    };
    let connect = review(target).await;
    assert!(!connect.disconnecting());
    assert!(
        sync.for_generation(generation.next())
            .change_network_link(connect.clone())
            .await
            .is_err()
    );
    session.change_network_link(connect.clone()).await.unwrap();
    let disconnect = review(target).await;
    assert!(disconnect.disconnecting());
    assert!(session.change_network_link(connect).await.is_err());
    docker(&["network", "disconnect", target, id]);
    docker(&["network", "connect", target, id]);
    let renewed = review(target).await;
    assert_ne!(renewed, disconnect);
    assert!(session.change_network_link(disconnect).await.is_err());
    assert_eq!(review(target).await, renewed);
    session.change_network_link(renewed).await.unwrap();
    assert!(!review(target).await.disconnecting());
    let exhausted = review(full).await;
    assert!(
        session
            .change_network_link(exhausted.clone())
            .await
            .is_err()
    );
    assert_eq!(review(full).await, exhausted);
    assert_eq!(peer(), before);
    assert_eq!(bridge(), original);
    sync.shutdown().await;
}

fn link_fixture() -> LinkFixture {
    let mut fixture = LinkFixture::default();
    let mut nonce = [0; 8];
    getrandom::fill(&mut nonce).unwrap();
    let name = format!("wr052-{:016x}", u64::from_be_bytes(nonce));
    let label = format!("wr052={name}");
    let target = docker(&["network", "create", "--label", &label, &name]);
    fixture.networks.push(target.clone());
    let full = docker(&[
        "network",
        "create",
        "--label",
        &label,
        "--subnet",
        "10.52.0.0/30",
        &format!("{name}-full"),
    ]);
    fixture.networks.push(full.clone());
    for network in ["bridge", full.as_str()] {
        fixture.containers.push(docker(&[
            "run",
            "-d",
            "--pull=never",
            "--network",
            network,
            "--label",
            &label,
            "wr-fixture:local",
        ]));
    }
    docker(&["network", "connect", &target, &fixture.containers[1]]);
    fixture
}
