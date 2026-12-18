use native_docker_desktop::{
    docker::{
        BollardGatewayFactory, EndpointEnvironment, EndpointSettings, SystemSocketProbe,
        registry::{RegistryReference, browse},
    },
    domain::{GatewayErrorKind, ResourceCategoryKind},
    sync::{InventoryStore, Synchronizer},
};
use std::{
    io::{Read, Write},
    net::TcpListener,
    num::NonZeroU16,
    sync::Arc,
    time::Duration,
};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn unauthenticated_catalog_rejects_challenge_without_leaking_body() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
    let server = std::thread::spawn(move || {
        let (mut client, _) = listener.accept().unwrap();
        let mut bytes = [0; 4096];
        let count = client.read(&mut bytes).unwrap();
        assert!(
            !String::from_utf8_lossy(&bytes[..count])
                .to_lowercase()
                .contains("authorization:")
        );
        client.write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"private-test\"\r\nContent-Length: 12\r\n\r\nprivate-test").unwrap();
    });
    let err = browse(port, None).await.unwrap_err();
    assert_eq!(err.kind, GatewayErrorKind::PermissionDenied);
    assert!(!format!("{err:?}").contains("private-test"));
    server.join().unwrap();
}

#[tokio::test]
async fn isolated_engine_registry_pull() {
    // Requires an isolated local Engine, sharing loopback with a disposable registry.
    let Ok(value) = std::env::var("RUN_DOCKER_PULL_FIXTURE_PORT") else {
        return;
    };
    let port = value.parse().unwrap();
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
                .category_is_fresh(ResourceCategoryKind::Images)
        }),
    )
    .await
    .unwrap()
    .unwrap()
    .snapshot
    .generation;
    let sync = sync.for_generation(generation);
    assert!(
        browse(port, None)
            .await
            .unwrap()
            .contains(&"wr-fixture".to_string())
    );
    assert!(
        browse(port, Some("wr-fixture"))
            .await
            .unwrap()
            .contains(&"local".to_string())
    );
    let missing = RegistryReference::new(port, "wr-fixture", "missing-wr-t041").unwrap();
    let result = sync
        .pull_image(
            &missing,
            watch::channel(String::new()).0,
            CancellationToken::new(),
        )
        .await
        .unwrap_err();
    assert_eq!(result.kind, GatewayErrorKind::NotFound, "{result:?}");
    check_cancellation(&sync, &store).await;
    let target = RegistryReference::new(port, "wr-fixture", "local").unwrap();
    let local = store
        .current()
        .snapshot
        .images
        .values
        .iter()
        .find(|image| {
            image
                .repository_tags
                .contains(&"wr-fixture:local".to_owned())
        })
        .unwrap()
        .id
        .clone();
    let pull = || {
        sync.pull_image(
            &target,
            watch::channel(String::new()).0,
            CancellationToken::new(),
        )
    };
    let already_present = store
        .current()
        .snapshot
        .images
        .values
        .iter()
        .any(|img| img.repository_tags.contains(&target.exact()));
    if !already_present {
        assert_eq!(pull().await.unwrap(), local);
    }
    assert_eq!(pull().await.unwrap_err().kind, GatewayErrorKind::Conflict);
    sync.cancel();
}

async fn check_cancellation(
    sync: &native_docker_desktop::sync::SyncHandle,
    store: &InventoryStore,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let stalled = RegistryReference::new(
        NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap(),
        "wr-fixture",
        "local",
    )
    .unwrap();
    let cancel = CancellationToken::new();
    let (progress, rx) = watch::channel(String::new());
    let pull = sync.pull_image(&stalled, progress, cancel.clone());
    let interrupt = async {
        let (_socket, _) = tokio::time::timeout(Duration::from_secs(8), listener.accept())
            .await
            .unwrap()
            .unwrap();
        assert!(!rx.borrow().is_empty());
        cancel.cancel();
    };
    let (result, ()) = tokio::join!(pull, interrupt);
    assert_eq!(result.unwrap_err().kind, GatewayErrorKind::Cancelled);
    assert!(
        store
            .current()
            .snapshot
            .images
            .values
            .iter()
            .all(|i| !i.repository_tags.contains(&stalled.exact()))
    );
}
