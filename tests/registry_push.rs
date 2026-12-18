use native_docker_desktop::{
    docker::{
        BollardGatewayFactory, EndpointEnvironment, EndpointSettings, SystemSocketProbe,
        registry::{RegistryReference, browse},
    },
    domain::{GatewayErrorKind, ResourceCategoryKind},
    sync::{InventoryStore, Synchronizer},
};
use std::{sync::Arc, time::Duration};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

/// Opt in only with a disposable registry. Prepare two aliases on wr-fixture:local
/// at 127.0.0.1:PORT/team/wr43, tagged 'integration' and 'untouched'.
#[tokio::test]
async fn isolated_engine_push_one_reviewed_tag() {
    let Ok(value) = std::env::var("RUN_DOCKER_PUSH_FIXTURE_PORT") else {
        return;
    };
    let port = value.parse().unwrap();
    let target = RegistryReference::new(port, "team/wr43", "integration").unwrap();
    let other = RegistryReference::new(port, "team/wr43", "untouched").unwrap();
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
    let inventory = store.current();
    let source = &inventory
        .snapshot
        .images
        .values
        .iter()
        .find(|image| {
            ["wr-fixture:local".to_owned(), target.exact(), other.exact()]
                .iter()
                .all(|tag| image.repository_tags.contains(tag))
        })
        .unwrap()
        .id;
    let sync = sync.for_generation(generation);
    let push = |cancel| sync.push_image(source, &target, watch::channel(String::new()).0, cancel);
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    assert_eq!(
        push(cancelled).await.unwrap_err().kind,
        GatewayErrorKind::Cancelled
    );
    let digest = push(CancellationToken::new()).await.unwrap();
    assert!(digest.starts_with("sha256:"));
    assert_eq!(digest.len(), 71);
    let tags = browse(port, Some("team/wr43")).await.unwrap();
    assert!(tags.contains(&"integration".into()));
    assert!(!tags.contains(&"untouched".into()));
    assert_eq!(
        push(CancellationToken::new()).await.unwrap_err().kind,
        GatewayErrorKind::Conflict
    );
    sync.cancel();
}
